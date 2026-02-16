//! ZShield Facilitator — x402 payment verification and settlement server.
//!
//! Implements the x402 facilitator protocol for Zcash shielded transactions:
//! - `POST /verify` — Validate a shielded transaction proof and memo
//! - `POST /settle` — Broadcast a verified transaction to the Zcash network
//! - `GET /health` — Health check endpoint

use std::sync::Arc;

use anyhow::Result;
use axum::{routing, Router};
use tokio::sync::RwLock;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

mod escrow;
mod routes;
mod x402;

use escrow::EscrowStore;

/// Shared application state.
pub struct AppState {
    pub escrow: EscrowStore,
    pub network: zshield_core::ZShieldNetwork,
    pub lightwalletd_url: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let network_str = std::env::var("ZSHIELD_NETWORK").unwrap_or_else(|_| "testnet".into());
    let network: zshield_core::ZShieldNetwork = network_str
        .parse()
        .map_err(|e: String| anyhow::anyhow!(e))?;

    let lightwalletd_url = std::env::var("ZSHIELD_LIGHTWALLETD_URL")
        .unwrap_or_else(|_| network.default_lightwalletd_url().to_string());

    let bind_addr = std::env::var("ZSHIELD_BIND").unwrap_or_else(|_| "0.0.0.0:3402".into());

    let state = Arc::new(RwLock::new(AppState {
        escrow: EscrowStore::new(),
        network,
        lightwalletd_url,
    }));

    let app = Router::new()
        .route("/health", routing::get(routes::health))
        .route("/verify", routing::post(routes::verify::verify))
        .route("/settle", routing::post(routes::settle::settle))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    tracing::info!(
        bind = %bind_addr,
        network = %network.name(),
        "ZShield facilitator starting"
    );

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    tokio::signal::ctrl_c()
        .await
        .expect("failed to listen for ctrl+c");
    tracing::info!("shutting down");
}
