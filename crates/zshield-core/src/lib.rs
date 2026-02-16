//! # zshield-core
//!
//! Core library for ZShield — Zcash shielded wallet operations for AI agents.
//!
//! This crate provides:
//! - **Wallet management**: Create, restore, and open Zcash wallets with BIP39 mnemonics
//! - **Sync**: Lightweight synchronization via lightwalletd gRPC
//! - **Transactions**: Construct and broadcast Orchard shielded transactions
//! - **x402 memo encoding**: Structured memo fields for the x402 payment protocol
//! - **Spending controls**: Session limits, per-tx limits, and rate limiting for agent safety
//!
//! ## Quick Start
//!
//! ```rust,no_run
//! use zshield_core::{wallet::ZShieldWallet, network::ZShieldNetwork};
//!
//! # async fn example() -> anyhow::Result<()> {
//! // Create a new wallet
//! let (wallet, mnemonic) = ZShieldWallet::create("/tmp/zshield-wallet", ZShieldNetwork::Testnet)?;
//! println!("Mnemonic: {}", mnemonic);
//! println!("Address: {}", wallet.unified_address()?);
//! # Ok(())
//! # }
//! ```

pub mod error;
pub mod memo;
pub mod network;
pub mod spending;
pub mod sync;
pub mod transaction;
pub mod wallet;

pub use error::ZShieldError;
pub use network::ZShieldNetwork;
