//! `POST /settle` — Settle (broadcast) a verified shielded payment.

use std::sync::Arc;

use axum::{extract::State, Json};
use serde::Deserialize;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::x402::SettleResponse;
use crate::AppState;

/// Settlement request body.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleRequest {
    /// Escrow ID from the verify response.
    pub escrow_id: Uuid,
}

/// Settle a verified payment by broadcasting to the Zcash network.
pub async fn settle(
    State(state): State<Arc<RwLock<AppState>>>,
    Json(request): Json<SettleRequest>,
) -> Json<SettleResponse> {
    tracing::info!(escrow_id = %request.escrow_id, "settling payment");

    let mut state = state.write().await;

    // Look up the escrow record
    let record = match state.escrow.get(&request.escrow_id) {
        Some(r) => r.clone(),
        None => {
            return Json(SettleResponse {
                settled: false,
                tx_hash: None,
                error: Some("escrow record not found or expired".into()),
            });
        }
    };

    if record.settled {
        return Json(SettleResponse {
            settled: true,
            tx_hash: record.tx_hash,
            error: None,
        });
    }

    // Decode the transaction
    let tx_bytes = match hex::decode(&record.raw_tx) {
        Ok(bytes) => bytes,
        Err(e) => {
            return Json(SettleResponse {
                settled: false,
                tx_hash: None,
                error: Some(format!("failed to decode transaction: {e}")),
            });
        }
    };

    // Broadcast via lightwalletd
    let lightwalletd_url = state.lightwalletd_url.clone();

    match broadcast_transaction(&lightwalletd_url, tx_bytes).await {
        Ok(tx_hash) => {
            state
                .escrow
                .mark_settled(&request.escrow_id, tx_hash.clone());
            tracing::info!(tx_hash = %tx_hash, "payment settled");

            Json(SettleResponse {
                settled: true,
                tx_hash: Some(tx_hash),
                error: None,
            })
        }
        Err(e) => {
            tracing::error!(error = %e, "settlement failed");
            Json(SettleResponse {
                settled: false,
                tx_hash: None,
                error: Some(e.to_string()),
            })
        }
    }
}

/// Broadcast a raw transaction to the Zcash network via lightwalletd.
async fn broadcast_transaction(
    lightwalletd_url: &str,
    tx_bytes: Vec<u8>,
) -> Result<String, anyhow::Error> {
    // Connect to lightwalletd
    let channel = tonic::transport::Endpoint::from_shared(lightwalletd_url.to_string())
        .map_err(|e| anyhow::anyhow!("invalid URL: {e}"))?
        .connect()
        .await?;
    let mut client = zcash_client_backend::proto::service::compact_tx_streamer_client::CompactTxStreamerClient::new(channel);

    let response = client
        .send_transaction(zcash_client_backend::proto::service::RawTransaction {
            data: tx_bytes,
            height: 0,
        })
        .await?;

    let send_response = response.into_inner();
    if send_response.error_code != 0 {
        anyhow::bail!(
            "lightwalletd error {}: {}",
            send_response.error_code,
            send_response.error_message
        );
    }

    // The transaction hash is derived from the transaction itself
    // For now, return the error message field which contains the txid on success
    Ok(send_response.error_message)
}
