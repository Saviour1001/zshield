//! x402 protocol types for Zcash shielded payments.
//!
//! These types match the x402 V2 specification with Zcash-specific extensions.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// x402 `PaymentRequired` response — sent by the resource server to request payment.
#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentRequired {
    /// Protocol version (2 for V2).
    pub x402_version: u32,

    /// Payment scheme: "exact" or "upto".
    pub scheme: String,

    /// CAIP-2 network identifier (e.g., "zcash:mainnet").
    pub network: String,

    /// Asset identifier ("ZEC" for native Zcash).
    pub asset: String,

    /// Maximum amount required in zatoshis (as string for precision).
    pub max_amount_required: String,

    /// Recipient unified address.
    pub pay_to: String,

    /// Additional metadata.
    #[serde(default)]
    pub extra: PaymentExtra,
}

/// Extra metadata in a `PaymentRequired` response.
#[allow(dead_code)]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentExtra {
    pub description: Option<String>,
    pub mime_type: Option<String>,
    pub max_timeout_seconds: Option<u32>,
    /// If true, only Orchard shielded payments are accepted.
    #[serde(default)]
    pub shielded_required: bool,
}

/// x402 `PaymentPayload` — sent by the client with the payment.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentPayload {
    /// Protocol version.
    pub x402_version: u32,

    /// Payment scheme.
    pub scheme: String,

    /// CAIP-2 network identifier.
    pub network: String,

    /// Zcash-specific payload.
    pub payload: ZcashPayload,
}

/// Zcash-specific payload within `PaymentPayload`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZcashPayload {
    /// Hex-encoded raw shielded transaction.
    pub shielded_transaction: String,

    /// Hash of the encrypted memo (for verification without decryption).
    #[serde(default)]
    pub memo_hash: Option<String>,

    /// Optional outgoing viewing key for amount verification.
    #[serde(default)]
    pub outgoing_viewing_key: Option<String>,
}

/// Response from the `/verify` endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyResponse {
    /// Whether the payment is valid.
    pub valid: bool,

    /// Reason for rejection (if invalid).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalid_reason: Option<String>,

    /// Escrow ID for settlement (if valid).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escrow_id: Option<Uuid>,
}

/// Response from the `/settle` endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleResponse {
    /// Whether settlement was successful.
    pub settled: bool,

    /// Transaction hash (if settled).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tx_hash: Option<String>,

    /// Error message (if failed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_payment_required_serialization() {
        let pr = PaymentRequired {
            x402_version: 2,
            scheme: "exact".into(),
            network: "zcash:mainnet".into(),
            asset: "ZEC".into(),
            max_amount_required: "10000".into(),
            pay_to: "u1testaddress".into(),
            extra: PaymentExtra {
                description: Some("API query".into()),
                shielded_required: true,
                ..Default::default()
            },
        };

        let json = serde_json::to_string(&pr).unwrap();
        let parsed: PaymentRequired = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.x402_version, 2);
        assert_eq!(parsed.network, "zcash:mainnet");
        assert!(parsed.extra.shielded_required);
    }

    #[test]
    fn test_verify_response() {
        let resp = VerifyResponse {
            valid: true,
            invalid_reason: None,
            escrow_id: Some(Uuid::new_v4()),
        };

        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"valid\":true"));
        assert!(!json.contains("invalidReason"));
    }

    #[test]
    fn test_payment_payload_deserialization() {
        let json = r#"{
            "x402Version": 2,
            "scheme": "exact",
            "network": "zcash:testnet",
            "payload": {
                "shieldedTransaction": "deadbeef",
                "memoHash": "abc123",
                "outgoingViewingKey": null
            }
        }"#;

        let payload: PaymentPayload = serde_json::from_str(json).unwrap();
        assert_eq!(payload.payload.shielded_transaction, "deadbeef");
        assert_eq!(payload.payload.memo_hash, Some("abc123".into()));
        assert!(payload.payload.outgoing_viewing_key.is_none());
    }

    #[test]
    fn test_payment_payload_minimal() {
        // Only required fields
        let json = r#"{
            "x402Version": 2,
            "scheme": "exact",
            "network": "zcash:mainnet",
            "payload": {
                "shieldedTransaction": "aabbccdd"
            }
        }"#;

        let payload: PaymentPayload = serde_json::from_str(json).unwrap();
        assert_eq!(payload.x402_version, 2);
        assert!(payload.payload.memo_hash.is_none());
        assert!(payload.payload.outgoing_viewing_key.is_none());
    }

    #[test]
    fn test_verify_response_invalid() {
        let resp = VerifyResponse {
            valid: false,
            invalid_reason: Some("bad tx".into()),
            escrow_id: None,
        };

        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"valid\":false"));
        assert!(json.contains("bad tx"));
        assert!(!json.contains("escrowId"));
    }

    #[test]
    fn test_settle_response_success() {
        let resp = SettleResponse {
            settled: true,
            tx_hash: Some("abc123def456".into()),
            error: None,
        };

        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"settled\":true"));
        assert!(json.contains("abc123def456"));
        assert!(!json.contains("\"error\""));
    }

    #[test]
    fn test_settle_response_failure() {
        let resp = SettleResponse {
            settled: false,
            tx_hash: None,
            error: Some("broadcast failed".into()),
        };

        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"settled\":false"));
        assert!(json.contains("broadcast failed"));
        assert!(!json.contains("txHash"));
    }

    #[test]
    fn test_payment_extra_defaults() {
        let extra = PaymentExtra::default();
        assert!(extra.description.is_none());
        assert!(extra.mime_type.is_none());
        assert!(extra.max_timeout_seconds.is_none());
        assert!(!extra.shielded_required);
    }

    #[test]
    fn test_payment_required_camel_case() {
        let pr = PaymentRequired {
            x402_version: 2,
            scheme: "exact".into(),
            network: "zcash:testnet".into(),
            asset: "ZEC".into(),
            max_amount_required: "50000".into(),
            pay_to: "u1addr".into(),
            extra: PaymentExtra::default(),
        };

        let json = serde_json::to_string(&pr).unwrap();
        // Verify camelCase serialization
        assert!(json.contains("x402Version"));
        assert!(json.contains("maxAmountRequired"));
        assert!(json.contains("payTo"));
    }
}
