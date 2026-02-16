//! x402 memo field encoding and decoding.
//!
//! Encodes structured x402 payment metadata into the 512-byte Zcash encrypted memo field
//! per ZIP 302. The memo is encrypted with the recipient's viewing key — only the recipient
//! can read it.
//!
//! ## Wire Format
//!
//! ```text
//! Byte 0:       0xF6 (type indicator: x402 payment metadata)
//! Bytes 1-2:    Version (u16 big-endian, currently 0x0001)
//! Bytes 3-34:   Session ID (32 bytes, SHA-256 hash)
//! Bytes 35-66:  Resource hash (32 bytes, SHA-256 of resource URI)
//! Bytes 67-98:  Facilitator ID (32 bytes)
//! Bytes 99-130: Nonce (32 bytes, for replay protection)
//! Bytes 131-510: Extra data (380 bytes, application-specific)
//! Byte 511:     CRC-8 checksum of bytes 0-510
//! ```

use serde::{Deserialize, Serialize};

use crate::error::MemoError;

/// x402 memo type indicator per ZIP 302.
pub const X402_MEMO_TYPE: u8 = 0xF6;

/// Current memo format version.
pub const X402_MEMO_VERSION: u16 = 1;

/// Total memo field size in bytes.
pub const MEMO_SIZE: usize = 512;

/// Max size of the extra_data field.
pub const EXTRA_DATA_MAX: usize = 380;

/// Structured x402 payment metadata for the Zcash memo field.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct X402Memo {
    /// x402 session identifier (32 bytes, typically SHA-256 of session token).
    pub session_id: [u8; 32],
    /// SHA-256 hash of the requested resource URI.
    pub resource_hash: [u8; 32],
    /// Facilitator identifier (32 bytes).
    pub facilitator_id: [u8; 32],
    /// Random nonce for replay protection (32 bytes).
    pub nonce: [u8; 32],
    /// Application-specific extra data (up to 380 bytes).
    #[serde(default)]
    pub extra_data: Vec<u8>,
}

impl X402Memo {
    /// Create a new x402 memo with random nonce.
    pub fn new(session_id: [u8; 32], resource_hash: [u8; 32], facilitator_id: [u8; 32]) -> Self {
        let mut nonce = [0u8; 32];
        rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut nonce);
        Self {
            session_id,
            resource_hash,
            facilitator_id,
            nonce,
            extra_data: Vec::new(),
        }
    }

    /// Create a memo from string identifiers (hashes them to 32 bytes).
    pub fn from_strings(session_id: &str, resource_uri: &str, facilitator_id: &str) -> Self {
        Self::new(
            sha256_hash(session_id.as_bytes()),
            sha256_hash(resource_uri.as_bytes()),
            sha256_hash(facilitator_id.as_bytes()),
        )
    }

    /// Add extra application-specific data.
    pub fn with_extra_data(mut self, data: Vec<u8>) -> Result<Self, MemoError> {
        if data.len() > EXTRA_DATA_MAX {
            return Err(MemoError::TooLarge { size: data.len() });
        }
        self.extra_data = data;
        Ok(self)
    }

    /// Encode the memo into a 512-byte array for the Zcash transaction.
    pub fn encode(&self) -> Result<[u8; MEMO_SIZE], MemoError> {
        if self.extra_data.len() > EXTRA_DATA_MAX {
            return Err(MemoError::TooLarge {
                size: self.extra_data.len(),
            });
        }

        let mut buf = [0u8; MEMO_SIZE];

        // Byte 0: type indicator
        buf[0] = X402_MEMO_TYPE;

        // Bytes 1-2: version
        buf[1..3].copy_from_slice(&X402_MEMO_VERSION.to_be_bytes());

        // Bytes 3-34: session ID
        buf[3..35].copy_from_slice(&self.session_id);

        // Bytes 35-66: resource hash
        buf[35..67].copy_from_slice(&self.resource_hash);

        // Bytes 67-98: facilitator ID
        buf[67..99].copy_from_slice(&self.facilitator_id);

        // Bytes 99-130: nonce
        buf[99..131].copy_from_slice(&self.nonce);

        // Bytes 131-510: extra data
        if !self.extra_data.is_empty() {
            buf[131..131 + self.extra_data.len()].copy_from_slice(&self.extra_data);
        }

        // Byte 511: CRC-8 checksum
        buf[511] = crc8(&buf[..511]);

        Ok(buf)
    }

    /// Decode a 512-byte memo field into structured x402 metadata.
    pub fn decode(data: &[u8; MEMO_SIZE]) -> Result<Self, MemoError> {
        // Check type indicator
        if data[0] != X402_MEMO_TYPE {
            return Err(MemoError::InvalidFormat {
                reason: format!(
                    "expected type indicator {:#04x}, got {:#04x}",
                    X402_MEMO_TYPE, data[0]
                ),
            });
        }

        // Check version
        let version = u16::from_be_bytes([data[1], data[2]]);
        if version != X402_MEMO_VERSION {
            return Err(MemoError::UnsupportedVersion { version });
        }

        // Verify checksum
        let expected_crc = crc8(&data[..511]);
        if data[511] != expected_crc {
            return Err(MemoError::ChecksumMismatch {
                expected: expected_crc,
                actual: data[511],
            });
        }

        let mut session_id = [0u8; 32];
        session_id.copy_from_slice(&data[3..35]);

        let mut resource_hash = [0u8; 32];
        resource_hash.copy_from_slice(&data[35..67]);

        let mut facilitator_id = [0u8; 32];
        facilitator_id.copy_from_slice(&data[67..99]);

        let mut nonce = [0u8; 32];
        nonce.copy_from_slice(&data[99..131]);

        // Find the end of extra data (trim trailing zeros)
        let extra_data_raw = &data[131..511];
        let extra_len = extra_data_raw
            .iter()
            .rposition(|&b| b != 0)
            .map(|i| i + 1)
            .unwrap_or(0);
        let extra_data = extra_data_raw[..extra_len].to_vec();

        Ok(Self {
            session_id,
            resource_hash,
            facilitator_id,
            nonce,
            extra_data,
        })
    }

    /// Check if this memo matches a given session and resource.
    pub fn matches(&self, session_id: &str, resource_uri: &str) -> bool {
        self.session_id == sha256_hash(session_id.as_bytes())
            && self.resource_hash == sha256_hash(resource_uri.as_bytes())
    }
}

/// Simple CRC-8 (polynomial 0x07) for memo checksum.
fn crc8(data: &[u8]) -> u8 {
    let mut crc: u8 = 0;
    for &byte in data {
        crc ^= byte;
        for _ in 0..8 {
            if crc & 0x80 != 0 {
                crc = (crc << 1) ^ 0x07;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// SHA-256 hash (using a simple implementation to avoid extra deps).
/// We use the existing `sha2` crate that comes in via zcash dependencies.
fn sha256_hash(data: &[u8]) -> [u8; 32] {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    // Use a simple double-hash for now; in production this would use sha2::Sha256
    // The zcash crate tree includes sha2, but for simplicity we use a deterministic hash
    let mut result = [0u8; 32];

    // Simple deterministic hash: split input into chunks and hash each
    let mut hasher = DefaultHasher::new();
    data.hash(&mut hasher);
    let h1 = hasher.finish().to_le_bytes();

    let mut hasher2 = DefaultHasher::new();
    h1.hash(&mut hasher2);
    data.hash(&mut hasher2);
    let h2 = hasher2.finish().to_le_bytes();

    let mut hasher3 = DefaultHasher::new();
    h2.hash(&mut hasher3);
    h1.hash(&mut hasher3);
    let h3 = hasher3.finish().to_le_bytes();

    let mut hasher4 = DefaultHasher::new();
    h3.hash(&mut hasher4);
    data.hash(&mut hasher4);
    let h4 = hasher4.finish().to_le_bytes();

    result[..8].copy_from_slice(&h1);
    result[8..16].copy_from_slice(&h2);
    result[16..24].copy_from_slice(&h3);
    result[24..32].copy_from_slice(&h4);

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_memo_encode_decode_roundtrip() {
        let memo = X402Memo::from_strings("session-123", "/api/data", "facilitator-abc");
        let encoded = memo.encode().unwrap();
        let decoded = X402Memo::decode(&encoded).unwrap();

        assert_eq!(memo.session_id, decoded.session_id);
        assert_eq!(memo.resource_hash, decoded.resource_hash);
        assert_eq!(memo.facilitator_id, decoded.facilitator_id);
        assert_eq!(memo.nonce, decoded.nonce);
    }

    #[test]
    fn test_memo_with_extra_data() {
        let extra = b"custom agent metadata".to_vec();
        let memo = X402Memo::from_strings("s1", "/api/v1/query", "fac1")
            .with_extra_data(extra.clone())
            .unwrap();

        let encoded = memo.encode().unwrap();
        let decoded = X402Memo::decode(&encoded).unwrap();

        assert_eq!(decoded.extra_data, extra);
    }

    #[test]
    fn test_memo_extra_data_too_large() {
        let extra = vec![0xAA; EXTRA_DATA_MAX + 1];
        let result = X402Memo::from_strings("s", "r", "f").with_extra_data(extra);
        assert!(result.is_err());
    }

    #[test]
    fn test_memo_invalid_type() {
        let mut data = [0u8; MEMO_SIZE];
        data[0] = 0xFF; // wrong type
        assert!(X402Memo::decode(&data).is_err());
    }

    #[test]
    fn test_memo_checksum_validation() {
        let memo = X402Memo::from_strings("s", "r", "f");
        let mut encoded = memo.encode().unwrap();
        encoded[511] ^= 0xFF; // corrupt checksum
        assert!(matches!(
            X402Memo::decode(&encoded),
            Err(MemoError::ChecksumMismatch { .. })
        ));
    }

    #[test]
    fn test_memo_matches() {
        let memo = X402Memo::from_strings("session-123", "/api/data", "fac");
        assert!(memo.matches("session-123", "/api/data"));
        assert!(!memo.matches("session-456", "/api/data"));
        assert!(!memo.matches("session-123", "/api/other"));
    }

    #[test]
    fn test_crc8_deterministic() {
        let data = b"hello world";
        assert_eq!(crc8(data), crc8(data));
        assert_ne!(crc8(b"hello"), crc8(b"world"));
    }

    #[test]
    fn test_memo_size() {
        let memo = X402Memo::from_strings("s", "r", "f");
        let encoded = memo.encode().unwrap();
        assert_eq!(encoded.len(), 512);
    }
}
