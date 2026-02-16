//! Error types for the ZShield core library.

/// Top-level error type for all ZShield operations.
#[derive(Debug, thiserror::Error)]
pub enum ZShieldError {
    #[error("wallet error: {0}")]
    Wallet(#[from] WalletError),

    #[error("sync error: {0}")]
    Sync(#[from] SyncError),

    #[error("transaction error: {0}")]
    Transaction(#[from] TransactionError),

    #[error("memo error: {0}")]
    Memo(#[from] MemoError),

    #[error("spending control error: {0}")]
    SpendingControl(#[from] SpendingControlError),
}

/// Errors related to wallet creation, restoration, and management.
#[derive(Debug, thiserror::Error)]
pub enum WalletError {
    #[error("wallet already exists at {path}")]
    AlreadyExists { path: String },

    #[error("wallet not found at {path}")]
    NotFound { path: String },

    #[error("invalid mnemonic phrase: {reason}")]
    InvalidMnemonic { reason: String },

    #[error("database error: {0}")]
    Database(String),

    #[error("key derivation failed: {0}")]
    KeyDerivation(String),

    #[error("invalid birthday height: {height}")]
    InvalidBirthday { height: u64 },

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Errors related to lightwalletd synchronization.
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("failed to connect to lightwalletd at {url}: {reason}")]
    ConnectionFailed { url: String, reason: String },

    #[error("sync interrupted: {reason}")]
    Interrupted { reason: String },

    #[error("chain state error: {0}")]
    ChainState(String),

    #[error("scan error: {0}")]
    Scan(String),
}

/// Errors related to transaction construction and broadcast.
#[derive(Debug, thiserror::Error)]
pub enum TransactionError {
    #[error("insufficient funds: need {needed} zatoshis, have {available}")]
    InsufficientFunds { needed: u64, available: u64 },

    #[error("invalid recipient address: {0}")]
    InvalidAddress(String),

    #[error("proof generation failed: {0}")]
    ProofGeneration(String),

    #[error("broadcast failed: {0}")]
    BroadcastFailed(String),

    #[error("proposal error: {0}")]
    Proposal(String),

    #[error("fee calculation error: {0}")]
    Fee(String),
}

/// Errors related to x402 memo encoding/decoding.
#[derive(Debug, thiserror::Error)]
pub enum MemoError {
    #[error("memo too large: {size} bytes (max 512)")]
    TooLarge { size: usize },

    #[error("invalid memo format: {reason}")]
    InvalidFormat { reason: String },

    #[error("checksum mismatch: expected {expected:#04x}, got {actual:#04x}")]
    ChecksumMismatch { expected: u8, actual: u8 },

    #[error("unsupported memo version: {version}")]
    UnsupportedVersion { version: u16 },
}

/// Errors related to spending controls and rate limiting.
#[derive(Debug, thiserror::Error)]
pub enum SpendingControlError {
    #[error("session limit exceeded: spent {spent} of {limit} zatoshis")]
    SessionLimitExceeded { spent: u64, limit: u64 },

    #[error("per-transaction limit exceeded: amount {amount} exceeds limit {limit} zatoshis")]
    PerTxLimitExceeded { amount: u64, limit: u64 },

    #[error("rate limit exceeded: {count} transactions in {window_secs}s (max {max_count})")]
    RateLimitExceeded {
        count: u32,
        window_secs: u64,
        max_count: u32,
    },
}

/// Result type alias for ZShield operations.
pub type Result<T> = std::result::Result<T, ZShieldError>;

/// Convenience display for zatoshi amounts as ZEC.
pub fn format_zec(zatoshis: u64) -> String {
    let zec = zatoshis as f64 / 100_000_000.0;
    format!("{:.8} ZEC", zec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_zec() {
        assert_eq!(format_zec(100_000_000), "1.00000000 ZEC");
        assert_eq!(format_zec(1_000), "0.00001000 ZEC");
        assert_eq!(format_zec(0), "0.00000000 ZEC");
    }

    #[test]
    fn test_error_display() {
        let err = WalletError::AlreadyExists {
            path: "/tmp/wallet".into(),
        };
        assert_eq!(err.to_string(), "wallet already exists at /tmp/wallet");

        let err = TransactionError::InsufficientFunds {
            needed: 1000,
            available: 500,
        };
        assert_eq!(
            err.to_string(),
            "insufficient funds: need 1000 zatoshis, have 500"
        );
    }

    #[test]
    fn test_memo_error_display() {
        let err = MemoError::ChecksumMismatch {
            expected: 0xAB,
            actual: 0xCD,
        };
        assert!(err.to_string().contains("0xab"));
        assert!(err.to_string().contains("0xcd"));
    }
}
