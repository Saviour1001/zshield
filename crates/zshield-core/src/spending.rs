//! Spending controls for AI agent safety.
//!
//! Provides configurable limits to prevent runaway agent spending:
//! - **Session limits**: Max total ZEC spent in a session
//! - **Per-transaction limits**: Max ZEC per individual transaction
//! - **Rate limiting**: Max transactions per time window
//!
//! These are enforced client-side before transaction construction.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::SpendingControlError;

/// Spending control configuration.
///
/// Set these before deploying an agent to limit its spending authority.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpendingControls {
    /// Maximum total spending per session in zatoshis (0 = unlimited).
    #[serde(default)]
    pub session_limit: u64,

    /// Maximum amount per single transaction in zatoshis (0 = unlimited).
    #[serde(default)]
    pub per_tx_limit: u64,

    /// Maximum number of transactions per time window (0 = unlimited).
    #[serde(default)]
    pub rate_limit_count: u32,

    /// Time window for rate limiting in seconds (default: 60).
    #[serde(default = "default_rate_window")]
    pub rate_limit_window_secs: u64,
}

fn default_rate_window() -> u64 {
    60
}

impl Default for SpendingControls {
    fn default() -> Self {
        Self {
            session_limit: 0,
            per_tx_limit: 0,
            rate_limit_count: 0,
            rate_limit_window_secs: default_rate_window(),
        }
    }
}

impl SpendingControls {
    /// Create controls with a session limit (in zatoshis).
    pub fn with_session_limit(mut self, limit: u64) -> Self {
        self.session_limit = limit;
        self
    }

    /// Create controls with a per-transaction limit (in zatoshis).
    pub fn with_per_tx_limit(mut self, limit: u64) -> Self {
        self.per_tx_limit = limit;
        self
    }

    /// Create controls with rate limiting.
    pub fn with_rate_limit(mut self, max_count: u32, window_secs: u64) -> Self {
        self.rate_limit_count = max_count;
        self.rate_limit_window_secs = window_secs;
        self
    }

    /// Check if any limits are configured.
    pub fn is_enabled(&self) -> bool {
        self.session_limit > 0 || self.per_tx_limit > 0 || self.rate_limit_count > 0
    }
}

/// Runtime spending tracker that enforces [`SpendingControls`].
///
/// Create one per agent session and call [`check`] before each transaction.
pub struct SpendingTracker {
    controls: SpendingControls,
    session_spent: u64,
    tx_timestamps: VecDeque<Instant>,
}

impl SpendingTracker {
    /// Create a new tracker with the given controls.
    pub fn new(controls: SpendingControls) -> Self {
        Self {
            controls,
            session_spent: 0,
            tx_timestamps: VecDeque::new(),
        }
    }

    /// Check if a transaction of the given amount is allowed.
    ///
    /// Returns `Ok(())` if allowed, or an error describing which limit was exceeded.
    pub fn check(&self, amount: u64) -> Result<(), SpendingControlError> {
        // Check per-transaction limit
        if self.controls.per_tx_limit > 0 && amount > self.controls.per_tx_limit {
            return Err(SpendingControlError::PerTxLimitExceeded {
                amount,
                limit: self.controls.per_tx_limit,
            });
        }

        // Check session limit
        if self.controls.session_limit > 0
            && self.session_spent + amount > self.controls.session_limit
        {
            return Err(SpendingControlError::SessionLimitExceeded {
                spent: self.session_spent + amount,
                limit: self.controls.session_limit,
            });
        }

        // Check rate limit
        if self.controls.rate_limit_count > 0 {
            let window = Duration::from_secs(self.controls.rate_limit_window_secs);
            let now = Instant::now();
            let count = self
                .tx_timestamps
                .iter()
                .filter(|&&ts| now.duration_since(ts) < window)
                .count() as u32;

            if count >= self.controls.rate_limit_count {
                return Err(SpendingControlError::RateLimitExceeded {
                    count,
                    window_secs: self.controls.rate_limit_window_secs,
                    max_count: self.controls.rate_limit_count,
                });
            }
        }

        Ok(())
    }

    /// Record a completed transaction (call after successful broadcast).
    pub fn record(&mut self, amount: u64) {
        self.session_spent += amount;
        self.tx_timestamps.push_back(Instant::now());

        // Prune old timestamps outside the rate limit window
        let window = Duration::from_secs(self.controls.rate_limit_window_secs);
        let now = Instant::now();
        while let Some(&front) = self.tx_timestamps.front() {
            if now.duration_since(front) >= window {
                self.tx_timestamps.pop_front();
            } else {
                break;
            }
        }
    }

    /// Get total amount spent this session in zatoshis.
    pub fn session_spent(&self) -> u64 {
        self.session_spent
    }

    /// Get remaining session budget in zatoshis (0 if unlimited).
    pub fn session_remaining(&self) -> Option<u64> {
        if self.controls.session_limit > 0 {
            Some(
                self.controls
                    .session_limit
                    .saturating_sub(self.session_spent),
            )
        } else {
            None
        }
    }

    /// Get the spending controls configuration.
    pub fn controls(&self) -> &SpendingControls {
        &self.controls
    }

    /// Reset the session tracker (e.g., for a new agent session).
    pub fn reset(&mut self) {
        self.session_spent = 0;
        self.tx_timestamps.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unlimited_controls() {
        let tracker = SpendingTracker::new(SpendingControls::default());
        assert!(tracker.check(1_000_000).is_ok());
        assert!(!tracker.controls().is_enabled());
    }

    #[test]
    fn test_per_tx_limit() {
        let controls = SpendingControls::default().with_per_tx_limit(1000);
        let tracker = SpendingTracker::new(controls);

        assert!(tracker.check(999).is_ok());
        assert!(tracker.check(1000).is_ok());
        assert!(tracker.check(1001).is_err());
    }

    #[test]
    fn test_session_limit() {
        let controls = SpendingControls::default().with_session_limit(5000);
        let mut tracker = SpendingTracker::new(controls);

        assert!(tracker.check(3000).is_ok());
        tracker.record(3000);

        assert!(tracker.check(2000).is_ok());
        assert!(tracker.check(2001).is_err());

        tracker.record(2000);
        assert_eq!(tracker.session_spent(), 5000);
        assert_eq!(tracker.session_remaining(), Some(0));
    }

    #[test]
    fn test_rate_limit() {
        let controls = SpendingControls::default().with_rate_limit(3, 60);
        let mut tracker = SpendingTracker::new(controls);

        for _ in 0..3 {
            assert!(tracker.check(100).is_ok());
            tracker.record(100);
        }

        assert!(tracker.check(100).is_err());
    }

    #[test]
    fn test_reset() {
        let controls = SpendingControls::default().with_session_limit(1000);
        let mut tracker = SpendingTracker::new(controls);

        tracker.record(500);
        assert_eq!(tracker.session_spent(), 500);

        tracker.reset();
        assert_eq!(tracker.session_spent(), 0);
        assert_eq!(tracker.session_remaining(), Some(1000));
    }

    #[test]
    fn test_combined_limits() {
        let controls = SpendingControls::default()
            .with_session_limit(10_000)
            .with_per_tx_limit(5_000)
            .with_rate_limit(10, 60);

        let tracker = SpendingTracker::new(controls);
        assert!(tracker.controls().is_enabled());

        // Per-tx limit kicks in first
        assert!(tracker.check(6_000).is_err());
        assert!(tracker.check(5_000).is_ok());
    }

    #[test]
    fn test_serde_roundtrip() {
        let controls = SpendingControls::default()
            .with_session_limit(100_000)
            .with_per_tx_limit(10_000);

        let json = serde_json::to_string(&controls).unwrap();
        let parsed: SpendingControls = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.session_limit, 100_000);
        assert_eq!(parsed.per_tx_limit, 10_000);
    }
}
