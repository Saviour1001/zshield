//! In-memory escrow tracking for verified payments.
//!
//! Records verified payments and tracks their settlement status.
//! MVP implementation uses HashMap; production should use SQLite or Redis.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use uuid::Uuid;

/// TTL for escrow records (10 minutes).
const ESCROW_TTL: Duration = Duration::from_secs(600);

/// Record of a verified payment awaiting settlement.
#[derive(Debug, Clone)]
pub struct EscrowRecord {
    pub id: Uuid,
    /// Hex-encoded raw transaction.
    pub raw_tx: String,
    /// Network identifier.
    pub network: String,
    /// Verification timestamp.
    pub verified_at: Instant,
    /// Whether this payment has been settled.
    pub settled: bool,
    /// Settlement transaction hash (if settled).
    pub tx_hash: Option<String>,
}

/// In-memory escrow store.
pub struct EscrowStore {
    records: HashMap<Uuid, EscrowRecord>,
}

impl EscrowStore {
    pub fn new() -> Self {
        Self {
            records: HashMap::new(),
        }
    }

    /// Record a verified payment. Returns the escrow ID.
    pub fn record_verified(&mut self, raw_tx: String, network: String) -> Uuid {
        self.cleanup_expired();

        let id = Uuid::new_v4();
        let record = EscrowRecord {
            id,
            raw_tx,
            network,
            verified_at: Instant::now(),
            settled: false,
            tx_hash: None,
        };
        self.records.insert(id, record);
        id
    }

    /// Look up a verified payment by escrow ID.
    pub fn get(&self, id: &Uuid) -> Option<&EscrowRecord> {
        self.records.get(id).filter(|r| !self.is_expired(r))
    }

    /// Mark a payment as settled.
    pub fn mark_settled(&mut self, id: &Uuid, tx_hash: String) -> bool {
        if let Some(record) = self.records.get_mut(id) {
            let verified_at = record.verified_at;
            if Instant::now().duration_since(verified_at) < ESCROW_TTL {
                record.settled = true;
                record.tx_hash = Some(tx_hash);
                return true;
            }
        }
        false
    }

    /// Get the number of active (non-expired) records.
    pub fn active_count(&self) -> usize {
        self.records
            .values()
            .filter(|r| !self.is_expired(r))
            .count()
    }

    /// Remove expired records.
    fn cleanup_expired(&mut self) {
        let now = Instant::now();
        self.records
            .retain(|_, r| now.duration_since(r.verified_at) < ESCROW_TTL);
    }

    fn is_expired(&self, record: &EscrowRecord) -> bool {
        self.is_expired_instant(record.verified_at)
    }

    fn is_expired_instant(&self, verified_at: Instant) -> bool {
        Instant::now().duration_since(verified_at) >= ESCROW_TTL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_escrow_record_and_get() {
        let mut store = EscrowStore::new();
        let id = store.record_verified("deadbeef".into(), "zcash:testnet".into());

        let record = store.get(&id).unwrap();
        assert_eq!(record.raw_tx, "deadbeef");
        assert!(!record.settled);
    }

    #[test]
    fn test_escrow_settle() {
        let mut store = EscrowStore::new();
        let id = store.record_verified("deadbeef".into(), "zcash:testnet".into());

        assert!(store.mark_settled(&id, "txhash123".into()));

        let record = store.get(&id).unwrap();
        assert!(record.settled);
        assert_eq!(record.tx_hash.as_deref(), Some("txhash123"));
    }

    #[test]
    fn test_escrow_unknown_id() {
        let store = EscrowStore::new();
        assert!(store.get(&Uuid::new_v4()).is_none());
    }

    #[test]
    fn test_escrow_active_count() {
        let mut store = EscrowStore::new();
        store.record_verified("tx1".into(), "zcash:testnet".into());
        store.record_verified("tx2".into(), "zcash:testnet".into());
        assert_eq!(store.active_count(), 2);
    }

    #[test]
    fn test_escrow_double_settle() {
        let mut store = EscrowStore::new();
        let id = store.record_verified("deadbeef".into(), "zcash:testnet".into());

        assert!(store.mark_settled(&id, "txhash1".into()));
        // Second settlement should still succeed (idempotent)
        assert!(store.mark_settled(&id, "txhash2".into()));

        let record = store.get(&id).unwrap();
        assert!(record.settled);
    }

    #[test]
    fn test_escrow_settle_unknown() {
        let mut store = EscrowStore::new();
        assert!(!store.mark_settled(&Uuid::new_v4(), "txhash".into()));
    }

    #[test]
    fn test_escrow_records_independent() {
        let mut store = EscrowStore::new();
        let id1 = store.record_verified("tx1".into(), "zcash:mainnet".into());
        let id2 = store.record_verified("tx2".into(), "zcash:testnet".into());

        assert_ne!(id1, id2);

        let r1 = store.get(&id1).unwrap();
        let r2 = store.get(&id2).unwrap();
        assert_eq!(r1.raw_tx, "tx1");
        assert_eq!(r1.network, "zcash:mainnet");
        assert_eq!(r2.raw_tx, "tx2");
        assert_eq!(r2.network, "zcash:testnet");
    }

    #[test]
    fn test_escrow_new_is_empty() {
        let store = EscrowStore::new();
        assert_eq!(store.active_count(), 0);
    }
}
