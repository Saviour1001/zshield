//! TOML configuration file handling for the ZShield CLI.

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use zshield_core::spending::SpendingControls;

/// ZShield CLI configuration stored as `zshield.toml` in the wallet directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZShieldConfig {
    /// Network name (mainnet or testnet).
    #[serde(default = "default_network")]
    pub network: String,

    /// Custom lightwalletd URL.
    #[serde(default)]
    pub lightwalletd_url: Option<String>,

    /// Spending controls for agent safety.
    #[serde(default)]
    pub spending: SpendingControls,
}

fn default_network() -> String {
    "testnet".into()
}

impl Default for ZShieldConfig {
    fn default() -> Self {
        Self {
            network: default_network(),
            lightwalletd_url: None,
            spending: SpendingControls::default(),
        }
    }
}

impl ZShieldConfig {
    /// Load config from a wallet directory. Returns default if file doesn't exist.
    pub fn load(wallet_dir: &str) -> Result<Self> {
        let path = Path::new(wallet_dir).join("zshield.toml");
        if path.exists() {
            let content = std::fs::read_to_string(&path)?;
            Ok(toml::from_str(&content)?)
        } else {
            Ok(Self::default())
        }
    }

    /// Save config to the wallet directory.
    pub fn save(&self, wallet_dir: &str) -> Result<()> {
        let path = Path::new(wallet_dir).join("zshield.toml");
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = ZShieldConfig::default();
        assert_eq!(config.network, "testnet");
        assert!(config.lightwalletd_url.is_none());
        assert_eq!(config.spending.session_limit, 0);
        assert_eq!(config.spending.per_tx_limit, 0);
    }

    #[test]
    fn test_config_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let dir_str = dir.path().to_str().unwrap();

        let mut config = ZShieldConfig::default();
        config.network = "mainnet".into();
        config.lightwalletd_url = Some("https://custom.lwd:9067".into());
        config.spending.session_limit = 1_000_000;
        config.spending.per_tx_limit = 500_000;

        config.save(dir_str).unwrap();

        let loaded = ZShieldConfig::load(dir_str).unwrap();
        assert_eq!(loaded.network, "mainnet");
        assert_eq!(
            loaded.lightwalletd_url.as_deref(),
            Some("https://custom.lwd:9067")
        );
        assert_eq!(loaded.spending.session_limit, 1_000_000);
        assert_eq!(loaded.spending.per_tx_limit, 500_000);
    }

    #[test]
    fn test_config_load_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let dir_str = dir.path().to_str().unwrap();

        // Should return default when file doesn't exist
        let config = ZShieldConfig::load(dir_str).unwrap();
        assert_eq!(config.network, "testnet");
    }

    #[test]
    fn test_config_serde_roundtrip() {
        let config = ZShieldConfig {
            network: "mainnet".into(),
            lightwalletd_url: Some("https://lwd.example.com:9067".into()),
            spending: SpendingControls {
                session_limit: 10_000_000,
                per_tx_limit: 1_000_000,
                rate_limit_count: 5,
                rate_limit_window_secs: 120,
            },
        };

        let toml_str = toml::to_string_pretty(&config).unwrap();
        let parsed: ZShieldConfig = toml::from_str(&toml_str).unwrap();
        assert_eq!(parsed.network, "mainnet");
        assert_eq!(parsed.spending.rate_limit_count, 5);
        assert_eq!(parsed.spending.rate_limit_window_secs, 120);
    }

    #[test]
    fn test_config_partial_toml() {
        // Only some fields set; others should get defaults
        let toml_str = r#"
network = "mainnet"
"#;
        let config: ZShieldConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(config.network, "mainnet");
        assert!(config.lightwalletd_url.is_none());
        assert_eq!(config.spending.session_limit, 0);
    }
}
