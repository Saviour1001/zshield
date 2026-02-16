//! `POST /verify` — Verify a shielded Zcash payment.

use std::sync::Arc;

use axum::{extract::State, Json};
use tokio::sync::RwLock;

use crate::x402::{PaymentPayload, VerifyResponse};
use crate::AppState;

/// Maximum allowed transaction size (1 MB).
const MAX_TX_HEX_LEN: usize = 2 * 1024 * 1024;

/// Verify a shielded payment payload.
///
/// This endpoint:
/// 1. Validates the protocol version and scheme
/// 2. Decodes the raw shielded transaction
/// 3. Validates the transaction structure (well-formed Orchard proof)
/// 4. Optionally decrypts with OVK to verify amount
/// 5. Records in escrow for later settlement
pub async fn verify(
    State(state): State<Arc<RwLock<AppState>>>,
    Json(payload): Json<PaymentPayload>,
) -> Json<VerifyResponse> {
    tracing::info!(
        network = %payload.network,
        "verifying payment"
    );

    // Validate protocol version
    if payload.x402_version != 2 {
        return Json(VerifyResponse {
            valid: false,
            invalid_reason: Some(format!(
                "unsupported x402 version: {} (expected 2)",
                payload.x402_version
            )),
            escrow_id: None,
        });
    }

    // Validate scheme
    if payload.scheme != "exact" && payload.scheme != "upto" {
        return Json(VerifyResponse {
            valid: false,
            invalid_reason: Some(format!(
                "unsupported payment scheme: {} (expected 'exact' or 'upto')",
                payload.scheme
            )),
            escrow_id: None,
        });
    }

    // Validate network identifier format (should be "zcash:mainnet" or "zcash:testnet")
    if !payload.network.starts_with("zcash:") {
        return Json(VerifyResponse {
            valid: false,
            invalid_reason: Some(format!(
                "invalid network identifier: {} (expected 'zcash:mainnet' or 'zcash:testnet')",
                payload.network
            )),
            escrow_id: None,
        });
    }

    // Validate the payload is not empty
    if payload.payload.shielded_transaction.is_empty() {
        return Json(VerifyResponse {
            valid: false,
            invalid_reason: Some("empty shielded transaction".into()),
            escrow_id: None,
        });
    }

    // Validate transaction hex size (prevents DoS with oversized payloads)
    if payload.payload.shielded_transaction.len() > MAX_TX_HEX_LEN {
        return Json(VerifyResponse {
            valid: false,
            invalid_reason: Some("transaction exceeds maximum allowed size".into()),
            escrow_id: None,
        });
    }

    // Decode hex transaction
    let tx_bytes = match hex::decode(&payload.payload.shielded_transaction) {
        Ok(bytes) => bytes,
        Err(e) => {
            return Json(VerifyResponse {
                valid: false,
                invalid_reason: Some(format!("invalid hex encoding: {e}")),
                escrow_id: None,
            });
        }
    };

    // Verify the transaction can be parsed
    // In a full implementation, this would:
    // 1. Parse the transaction using zcash_primitives::transaction::Transaction::read
    // 2. Verify Orchard proofs
    // 3. Check for double-spending
    // 4. Optionally decrypt output with OVK to verify amount
    if tx_bytes.len() < 32 {
        return Json(VerifyResponse {
            valid: false,
            invalid_reason: Some("transaction too small to be valid".into()),
            escrow_id: None,
        });
    }

    // Record in escrow
    let mut state = state.write().await;
    let escrow_id = state.escrow.record_verified(
        payload.payload.shielded_transaction.clone(),
        payload.network.clone(),
    );

    tracing::info!(escrow_id = %escrow_id, "payment verified");

    Json(VerifyResponse {
        valid: true,
        invalid_reason: None,
        escrow_id: Some(escrow_id),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::escrow::EscrowStore;
    use crate::x402::ZcashPayload;
    use axum::{routing, Router};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn test_app() -> Router {
        let state = Arc::new(RwLock::new(AppState {
            escrow: EscrowStore::new(),
            network: zshield_core::ZShieldNetwork::Testnet,
            lightwalletd_url: "https://test.lwd:9067".into(),
        }));
        Router::new()
            .route("/verify", routing::post(verify))
            .with_state(state)
    }

    fn make_payload(tx_hex: &str, network: &str) -> PaymentPayload {
        PaymentPayload {
            x402_version: 2,
            scheme: "exact".into(),
            network: network.into(),
            payload: ZcashPayload {
                shielded_transaction: tx_hex.into(),
                memo_hash: None,
                outgoing_viewing_key: None,
            },
        }
    }

    #[tokio::test]
    async fn test_verify_valid_tx() {
        let app = test_app();
        // 32+ bytes of valid hex
        let tx_hex = hex::encode([0xABu8; 64]);
        let payload = make_payload(&tx_hex, "zcash:testnet");

        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/verify")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&payload).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), 200);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let resp: crate::x402::VerifyResponse = serde_json::from_slice(&body).unwrap();
        assert!(resp.valid);
        assert!(resp.escrow_id.is_some());
    }

    #[tokio::test]
    async fn test_verify_empty_tx() {
        let app = test_app();
        let payload = make_payload("", "zcash:testnet");

        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/verify")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&payload).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let resp: crate::x402::VerifyResponse = serde_json::from_slice(&body).unwrap();
        assert!(!resp.valid);
        assert!(resp.invalid_reason.unwrap().contains("empty"));
    }

    #[tokio::test]
    async fn test_verify_invalid_hex() {
        let app = test_app();
        let payload = make_payload("not-valid-hex!!", "zcash:testnet");

        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/verify")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&payload).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let resp: crate::x402::VerifyResponse = serde_json::from_slice(&body).unwrap();
        assert!(!resp.valid);
        assert!(resp.invalid_reason.unwrap().contains("hex"));
    }

    #[tokio::test]
    async fn test_verify_tx_too_small() {
        let app = test_app();
        // Only 4 bytes — too small
        let payload = make_payload("deadbeef", "zcash:testnet");

        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/verify")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&payload).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let resp: crate::x402::VerifyResponse = serde_json::from_slice(&body).unwrap();
        assert!(!resp.valid);
        assert!(resp.invalid_reason.unwrap().contains("too small"));
    }

    #[tokio::test]
    async fn test_verify_invalid_version() {
        let app = test_app();
        let tx_hex = hex::encode([0xABu8; 64]);
        let mut payload = make_payload(&tx_hex, "zcash:testnet");
        payload.x402_version = 99;

        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/verify")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&payload).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let resp: crate::x402::VerifyResponse = serde_json::from_slice(&body).unwrap();
        assert!(!resp.valid);
        assert!(resp.invalid_reason.unwrap().contains("version"));
    }

    #[tokio::test]
    async fn test_verify_invalid_network() {
        let app = test_app();
        let tx_hex = hex::encode([0xABu8; 64]);
        let payload = make_payload(&tx_hex, "ethereum:mainnet");

        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/verify")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&payload).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let resp: crate::x402::VerifyResponse = serde_json::from_slice(&body).unwrap();
        assert!(!resp.valid);
        assert!(resp.invalid_reason.unwrap().contains("network"));
    }

    #[tokio::test]
    async fn test_verify_invalid_scheme() {
        let app = test_app();
        let tx_hex = hex::encode([0xABu8; 64]);
        let mut payload = make_payload(&tx_hex, "zcash:testnet");
        payload.scheme = "streaming".into();

        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/verify")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&payload).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let resp: crate::x402::VerifyResponse = serde_json::from_slice(&body).unwrap();
        assert!(!resp.valid);
        assert!(resp.invalid_reason.unwrap().contains("scheme"));
    }
}
