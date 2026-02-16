//! Network configuration for Zcash mainnet and testnet.

use serde::{Deserialize, Serialize};
use zcash_protocol::consensus::{self, BlockHeight, NetworkConstants, Parameters};

/// Supported Zcash networks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ZShieldNetwork {
    Mainnet,
    Testnet,
}

impl ZShieldNetwork {
    /// Default lightwalletd gRPC URL for this network.
    pub fn default_lightwalletd_url(&self) -> &'static str {
        match self {
            Self::Mainnet => "https://mainnet.lightwalletd.com:9067",
            Self::Testnet => "https://lightwalletd.testnet.electriccoin.co:9067",
        }
    }

    /// CAIP-2 network identifier for x402 protocol.
    pub fn caip2_id(&self) -> &'static str {
        match self {
            Self::Mainnet => "zcash:mainnet",
            Self::Testnet => "zcash:testnet",
        }
    }

    /// Human-readable name.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Mainnet => "mainnet",
            Self::Testnet => "testnet",
        }
    }

    /// Convert to zcash_protocol consensus network.
    pub fn to_consensus_network(&self) -> consensus::Network {
        match self {
            Self::Mainnet => consensus::Network::MainNetwork,
            Self::Testnet => consensus::Network::TestNetwork,
        }
    }

    /// Default wallet birthday height (activation height of Orchard / NU5).
    pub fn default_birthday(&self) -> BlockHeight {
        let network = self.to_consensus_network();
        network
            .activation_height(consensus::NetworkUpgrade::Nu5)
            .expect("NU5 activation height should be defined")
    }

    /// Coin type for BIP44 derivation.
    pub fn coin_type(&self) -> u32 {
        self.to_consensus_network().coin_type()
    }
}

impl std::fmt::Display for ZShieldNetwork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl std::str::FromStr for ZShieldNetwork {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "mainnet" | "main" => Ok(Self::Mainnet),
            "testnet" | "test" => Ok(Self::Testnet),
            _ => Err(format!(
                "unknown network: {} (expected mainnet or testnet)",
                s
            )),
        }
    }
}

/// Full network configuration for a ZShield instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkConfig {
    pub network: ZShieldNetwork,
    pub lightwalletd_url: String,
    pub birthday_height: Option<u64>,
}

impl NetworkConfig {
    pub fn new(network: ZShieldNetwork) -> Self {
        Self {
            lightwalletd_url: network.default_lightwalletd_url().to_string(),
            birthday_height: None,
            network,
        }
    }

    pub fn with_lightwalletd_url(mut self, url: impl Into<String>) -> Self {
        self.lightwalletd_url = url.into();
        self
    }

    pub fn with_birthday(mut self, height: u64) -> Self {
        self.birthday_height = Some(height);
        self
    }

    pub fn birthday(&self) -> BlockHeight {
        self.birthday_height
            .map(|h| BlockHeight::from_u32(h as u32))
            .unwrap_or_else(|| self.network.default_birthday())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_network_parse() {
        assert_eq!(
            "mainnet".parse::<ZShieldNetwork>().unwrap(),
            ZShieldNetwork::Mainnet
        );
        assert_eq!(
            "testnet".parse::<ZShieldNetwork>().unwrap(),
            ZShieldNetwork::Testnet
        );
        assert_eq!(
            "main".parse::<ZShieldNetwork>().unwrap(),
            ZShieldNetwork::Mainnet
        );
        assert!("invalid".parse::<ZShieldNetwork>().is_err());
    }

    #[test]
    fn test_default_urls() {
        let mainnet = ZShieldNetwork::Mainnet;
        assert!(mainnet.default_lightwalletd_url().contains("9067"));

        let testnet = ZShieldNetwork::Testnet;
        assert!(testnet.default_lightwalletd_url().contains("testnet"));
    }

    #[test]
    fn test_caip2_id() {
        assert_eq!(ZShieldNetwork::Mainnet.caip2_id(), "zcash:mainnet");
        assert_eq!(ZShieldNetwork::Testnet.caip2_id(), "zcash:testnet");
    }

    #[test]
    fn test_network_config() {
        let config = NetworkConfig::new(ZShieldNetwork::Testnet)
            .with_lightwalletd_url("https://custom:9067")
            .with_birthday(1_900_000);

        assert_eq!(config.lightwalletd_url, "https://custom:9067");
        assert_eq!(config.birthday_height, Some(1_900_000));
    }

    #[test]
    fn test_default_birthday() {
        // NU5 activation heights are defined for both networks
        let _ = ZShieldNetwork::Mainnet.default_birthday();
        let _ = ZShieldNetwork::Testnet.default_birthday();
    }

    #[test]
    fn test_serde_roundtrip() {
        let network = ZShieldNetwork::Mainnet;
        let json = serde_json::to_string(&network).unwrap();
        assert_eq!(json, "\"mainnet\"");
        let parsed: ZShieldNetwork = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, network);
    }
}
