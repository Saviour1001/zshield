//! Wallet creation, restoration, and management.
//!
//! The [`ZShieldWallet`] type wraps a `zcash_client_sqlite` database and provides
//! high-level operations for AI agents: create a wallet, get a shielded address,
//! check balance, and prepare transactions.

use std::path::{Path, PathBuf};

use rand::rngs::OsRng;
use secrecy::Secret;
use zcash_client_backend::{
    data_api::wallet::ConfirmationsPolicy,
    data_api::{chain::ChainState, Account, AccountBirthday, WalletRead, WalletWrite},
    keys::UnifiedSpendingKey,
};
use zcash_client_sqlite::util::SystemClock;
use zcash_client_sqlite::{AccountUuid, WalletDb};
use zcash_keys::keys::UnifiedAddressRequest;
use zcash_primitives::block::BlockHash;
use zcash_protocol::consensus::BlockHeight;

use crate::error::WalletError;
use crate::network::{NetworkConfig, ZShieldNetwork};

/// Type alias for our concrete WalletDb type.
pub type ZShieldDb =
    WalletDb<rusqlite::Connection, zcash_protocol::consensus::Network, SystemClock, OsRng>;

/// Balance breakdown for a shielded wallet.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WalletBalance {
    /// Confirmed balance in zatoshis (spendable after `min_confirmations`).
    pub confirmed: u64,
    /// Unconfirmed balance in zatoshis (pending transactions).
    pub unconfirmed: u64,
    /// Immediately spendable balance in zatoshis.
    pub spendable: u64,
}

/// A ZShield wallet backed by SQLite.
///
/// Holds the wallet database, network config, and account reference.
/// The spending key is derived on-demand from the seed and never stored in memory
/// longer than needed.
pub struct ZShieldWallet {
    db: ZShieldDb,
    config: NetworkConfig,
    wallet_dir: PathBuf,
    account_uuid: AccountUuid,
}

impl ZShieldWallet {
    /// Create a new wallet with a fresh BIP39 mnemonic.
    ///
    /// Returns the wallet and the mnemonic phrase (display it once, then the agent stores it).
    pub fn create(
        wallet_dir: impl AsRef<Path>,
        network: ZShieldNetwork,
    ) -> Result<(Self, String), WalletError> {
        let wallet_dir = wallet_dir.as_ref().to_path_buf();
        let db_path = wallet_dir.join("wallet.sqlite");

        if db_path.exists() {
            return Err(WalletError::AlreadyExists {
                path: wallet_dir.display().to_string(),
            });
        }

        std::fs::create_dir_all(&wallet_dir)?;

        let mnemonic =
            bip39::Mnemonic::generate(24).map_err(|e| WalletError::KeyDerivation(e.to_string()))?;
        let mnemonic_phrase = mnemonic.to_string();
        let seed = mnemonic.to_seed("");

        let consensus_network = network.to_consensus_network();
        let config = NetworkConfig::new(network);

        let mut db = WalletDb::for_path(&db_path, consensus_network, SystemClock, OsRng)
            .map_err(|e| WalletError::Database(e.to_string()))?;

        zcash_client_sqlite::wallet::init::init_wallet_db(&mut db, None)
            .map_err(|e| WalletError::Database(format!("{e:?}")))?;

        // Use NU5 activation height as default birthday
        let birthday_height = network.default_birthday();
        let birthday = AccountBirthday::from_parts(
            ChainState::empty(birthday_height, BlockHash([0u8; 32])),
            None,
        );

        let seed_vec: Vec<u8> = seed[..32].to_vec();
        let seed_secret: Secret<Vec<u8>> = Secret::new(seed_vec);

        let (account_uuid, _usk) = db
            .create_account(
                "zshield-agent",
                &seed_secret,
                &birthday,
                None, // key_source
            )
            .map_err(|e| WalletError::Database(e.to_string()))?;

        let wallet = Self {
            db,
            config,
            wallet_dir,
            account_uuid,
        };

        Ok((wallet, mnemonic_phrase))
    }

    /// Restore a wallet from an existing BIP39 mnemonic phrase.
    pub fn restore(
        wallet_dir: impl AsRef<Path>,
        mnemonic_phrase: &str,
        network: ZShieldNetwork,
        birthday_height: Option<u64>,
    ) -> Result<Self, WalletError> {
        let wallet_dir = wallet_dir.as_ref().to_path_buf();
        let db_path = wallet_dir.join("wallet.sqlite");

        if db_path.exists() {
            return Err(WalletError::AlreadyExists {
                path: wallet_dir.display().to_string(),
            });
        }

        std::fs::create_dir_all(&wallet_dir)?;

        let mnemonic =
            bip39::Mnemonic::parse(mnemonic_phrase).map_err(|e| WalletError::InvalidMnemonic {
                reason: e.to_string(),
            })?;
        let seed = mnemonic.to_seed("");

        let consensus_network = network.to_consensus_network();
        let mut config = NetworkConfig::new(network);
        if let Some(h) = birthday_height {
            config = config.with_birthday(h);
        }

        let mut db = WalletDb::for_path(&db_path, consensus_network, SystemClock, OsRng)
            .map_err(|e| WalletError::Database(e.to_string()))?;

        zcash_client_sqlite::wallet::init::init_wallet_db(&mut db, None)
            .map_err(|e| WalletError::Database(format!("{e:?}")))?;

        let bday_height = birthday_height
            .map(|h| BlockHeight::from_u32(h as u32))
            .unwrap_or_else(|| network.default_birthday());

        let birthday =
            AccountBirthday::from_parts(ChainState::empty(bday_height, BlockHash([0u8; 32])), None);

        let seed_vec: Vec<u8> = seed[..32].to_vec();
        let seed_secret: Secret<Vec<u8>> = Secret::new(seed_vec);

        let (account_uuid, _usk) = db
            .create_account("zshield-agent", &seed_secret, &birthday, None)
            .map_err(|e| WalletError::Database(e.to_string()))?;

        Ok(Self {
            db,
            config,
            wallet_dir,
            account_uuid,
        })
    }

    /// Open an existing wallet from disk.
    pub fn open(
        wallet_dir: impl AsRef<Path>,
        network: ZShieldNetwork,
    ) -> Result<Self, WalletError> {
        let wallet_dir = wallet_dir.as_ref().to_path_buf();
        let db_path = wallet_dir.join("wallet.sqlite");

        if !db_path.exists() {
            return Err(WalletError::NotFound {
                path: wallet_dir.display().to_string(),
            });
        }

        let consensus_network = network.to_consensus_network();
        let config = NetworkConfig::new(network);

        let db = WalletDb::for_path(&db_path, consensus_network, SystemClock, OsRng)
            .map_err(|e| WalletError::Database(e.to_string()))?;

        // Find the first account
        let accounts = db
            .get_account_ids()
            .map_err(|e| WalletError::Database(e.to_string()))?;

        let account_uuid = accounts
            .into_iter()
            .next()
            .ok_or_else(|| WalletError::Database("no accounts found in wallet".into()))?;

        Ok(Self {
            db,
            config,
            wallet_dir,
            account_uuid,
        })
    }

    /// Get the default unified address for this wallet.
    ///
    /// This is the address agents should share to receive shielded ZEC.
    pub fn unified_address(&self) -> Result<String, WalletError> {
        let account = self
            .db
            .get_account(self.account_uuid)
            .map_err(|e| WalletError::Database(e.to_string()))?
            .ok_or_else(|| WalletError::Database("account not found".into()))?;

        let ufvk = account
            .ufvk()
            .ok_or_else(|| WalletError::KeyDerivation("no UFVK for account".into()))?;

        let (ua, _) = ufvk
            .default_address(UnifiedAddressRequest::AllAvailableKeys)
            .map_err(|e| WalletError::KeyDerivation(format!("{e:?}")))?;

        Ok(ua.encode(&self.config.network.to_consensus_network()))
    }

    /// Get the wallet balance.
    pub fn balance(&self) -> Result<WalletBalance, WalletError> {
        let summary = self
            .db
            .get_wallet_summary(ConfirmationsPolicy::default())
            .map_err(|e| WalletError::Database(e.to_string()))?;

        match summary {
            Some(summary) => {
                let account_balance = summary.account_balances().get(&self.account_uuid).cloned();

                match account_balance {
                    Some(bal) => {
                        let total = bal.total();
                        let spendable = bal.spendable_value();
                        Ok(WalletBalance {
                            confirmed: u64::from(total),
                            unconfirmed: 0,
                            spendable: u64::from(spendable),
                        })
                    }
                    None => Ok(WalletBalance {
                        confirmed: 0,
                        unconfirmed: 0,
                        spendable: 0,
                    }),
                }
            }
            None => Ok(WalletBalance {
                confirmed: 0,
                unconfirmed: 0,
                spendable: 0,
            }),
        }
    }

    /// Get a reference to the wallet database.
    pub fn db(&self) -> &ZShieldDb {
        &self.db
    }

    /// Get a mutable reference to the wallet database.
    pub fn db_mut(&mut self) -> &mut ZShieldDb {
        &mut self.db
    }

    /// Get the network configuration.
    pub fn config(&self) -> &NetworkConfig {
        &self.config
    }

    /// Get the wallet directory path.
    pub fn wallet_dir(&self) -> &Path {
        &self.wallet_dir
    }

    /// Get the account UUID.
    pub fn account_uuid(&self) -> AccountUuid {
        self.account_uuid
    }

    /// Derive the spending key from a seed (needed for signing transactions).
    ///
    /// The seed should be the 32-byte seed derived from the BIP39 mnemonic.
    /// This is intentionally separate from wallet open/create to minimize
    /// the time the spending key lives in memory.
    pub fn derive_spending_key(&self, seed: &[u8]) -> Result<UnifiedSpendingKey, WalletError> {
        UnifiedSpendingKey::from_seed(
            &self.config.network.to_consensus_network(),
            seed,
            zip32::AccountId::ZERO,
        )
        .map_err(|e| WalletError::KeyDerivation(format!("{e:?}")))
    }

    /// Get the chain tip height from the wallet database.
    pub fn chain_tip(&self) -> Result<Option<BlockHeight>, WalletError> {
        self.db
            .chain_height()
            .map_err(|e| WalletError::Database(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn test_dir() -> TempDir {
        tempfile::tempdir().expect("failed to create temp dir")
    }

    #[test]
    fn test_create_wallet() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");
        let (wallet, mnemonic) =
            ZShieldWallet::create(&wallet_path, ZShieldNetwork::Testnet).unwrap();

        // Mnemonic should be 24 words
        assert_eq!(mnemonic.split_whitespace().count(), 24);

        // Wallet dir should exist
        assert!(wallet_path.exists());
        assert!(wallet_path.join("wallet.sqlite").exists());

        // Should be able to get an address
        let address = wallet.unified_address().unwrap();
        assert!(!address.is_empty());
        // Testnet unified addresses start with "utest"
        assert!(
            address.starts_with("utest"),
            "address should start with utest, got: {}",
            &address[..10]
        );
    }

    #[test]
    fn test_create_wallet_already_exists() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");

        // Create once
        let _ = ZShieldWallet::create(&wallet_path, ZShieldNetwork::Testnet).unwrap();

        // Create again should fail
        let result = ZShieldWallet::create(&wallet_path, ZShieldNetwork::Testnet);
        assert!(result.is_err());
        assert!(
            matches!(result.unwrap_err(), WalletError::AlreadyExists { .. }),
            "expected AlreadyExists error"
        );
    }

    #[test]
    fn test_open_wallet() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");

        // Create
        let (_, _) = ZShieldWallet::create(&wallet_path, ZShieldNetwork::Testnet).unwrap();

        // Open
        let wallet = ZShieldWallet::open(&wallet_path, ZShieldNetwork::Testnet).unwrap();
        let address = wallet.unified_address().unwrap();
        assert!(!address.is_empty());
    }

    #[test]
    fn test_open_wallet_not_found() {
        let dir = test_dir();
        let wallet_path = dir.path().join("nonexistent");

        let result = ZShieldWallet::open(&wallet_path, ZShieldNetwork::Testnet);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), WalletError::NotFound { .. }));
    }

    #[test]
    fn test_restore_wallet() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");

        // Create a wallet to get a mnemonic
        let (_, mnemonic) = ZShieldWallet::create(&wallet_path, ZShieldNetwork::Testnet).unwrap();

        // Restore into a different directory
        let restore_path = dir.path().join("restored");
        let restored =
            ZShieldWallet::restore(&restore_path, &mnemonic, ZShieldNetwork::Testnet, None)
                .unwrap();

        let address = restored.unified_address().unwrap();
        assert!(!address.is_empty());
    }

    #[test]
    fn test_restore_invalid_mnemonic() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");

        let result = ZShieldWallet::restore(
            &wallet_path,
            "invalid mnemonic words",
            ZShieldNetwork::Testnet,
            None,
        );
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            WalletError::InvalidMnemonic { .. }
        ));
    }

    #[test]
    fn test_balance_fresh_wallet() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");

        let (wallet, _) = ZShieldWallet::create(&wallet_path, ZShieldNetwork::Testnet).unwrap();
        let balance = wallet.balance().unwrap();

        assert_eq!(balance.confirmed, 0);
        assert_eq!(balance.unconfirmed, 0);
        assert_eq!(balance.spendable, 0);
    }

    #[test]
    fn test_derive_spending_key() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");

        let (wallet, mnemonic) =
            ZShieldWallet::create(&wallet_path, ZShieldNetwork::Testnet).unwrap();

        let parsed = bip39::Mnemonic::parse(&mnemonic).unwrap();
        let seed = parsed.to_seed("");
        let usk = wallet.derive_spending_key(&seed[..32]);
        assert!(usk.is_ok());
    }

    #[test]
    fn test_derive_spending_key_wrong_seed() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");

        let (wallet, _) = ZShieldWallet::create(&wallet_path, ZShieldNetwork::Testnet).unwrap();

        // A different 32-byte seed should still derive *a* key (just not the same one)
        // but a completely random seed will produce a different USK
        let usk = wallet.derive_spending_key(&[0u8; 32]);
        assert!(usk.is_ok());
    }

    #[test]
    fn test_chain_tip_fresh_wallet() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");

        let (wallet, _) = ZShieldWallet::create(&wallet_path, ZShieldNetwork::Testnet).unwrap();
        // chain_tip should succeed (may return birthday height or None)
        let tip = wallet.chain_tip();
        assert!(tip.is_ok());
    }

    #[test]
    fn test_wallet_accessors() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");

        let (wallet, _) = ZShieldWallet::create(&wallet_path, ZShieldNetwork::Testnet).unwrap();

        assert_eq!(wallet.wallet_dir(), wallet_path);
        assert_eq!(wallet.config().network, ZShieldNetwork::Testnet);
        let _ = wallet.db();
        let _ = wallet.account_uuid();
    }

    #[test]
    fn test_wallet_debug() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");

        let (wallet, _) = ZShieldWallet::create(&wallet_path, ZShieldNetwork::Testnet).unwrap();
        let debug = format!("{:?}", wallet);
        assert!(debug.contains("ZShieldWallet"));
        assert!(debug.contains("Testnet"));
    }

    #[test]
    fn test_wallet_balance_serializable() {
        let balance = WalletBalance {
            confirmed: 100_000_000,
            unconfirmed: 50_000,
            spendable: 99_950_000,
        };
        let json = serde_json::to_string(&balance).unwrap();
        assert!(json.contains("100000000"));
        let parsed: WalletBalance = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.confirmed, 100_000_000);
        assert_eq!(parsed.spendable, 99_950_000);
    }

    #[test]
    fn test_restore_with_birthday() {
        let dir = test_dir();
        let create_path = dir.path().join("create");
        let (_, mnemonic) = ZShieldWallet::create(&create_path, ZShieldNetwork::Testnet).unwrap();

        let restore_path = dir.path().join("restore");
        let wallet = ZShieldWallet::restore(
            &restore_path,
            &mnemonic,
            ZShieldNetwork::Testnet,
            Some(2_000_000),
        )
        .unwrap();

        let address = wallet.unified_address().unwrap();
        assert!(!address.is_empty());
    }

    #[test]
    fn test_mainnet_wallet() {
        let dir = test_dir();
        let wallet_path = dir.path().join("wallet");

        let (wallet, _) = ZShieldWallet::create(&wallet_path, ZShieldNetwork::Mainnet).unwrap();
        let address = wallet.unified_address().unwrap();
        // Mainnet unified addresses start with "u1"
        assert!(
            address.starts_with("u1"),
            "mainnet address should start with u1"
        );
    }
}

impl std::fmt::Debug for ZShieldWallet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZShieldWallet")
            .field("wallet_dir", &self.wallet_dir)
            .field("network", &self.config.network)
            .field("account_uuid", &self.account_uuid)
            .finish()
    }
}
