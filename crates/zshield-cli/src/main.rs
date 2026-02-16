//! ZShield CLI — Zcash shielded wallet for AI agents.
//!
//! ## Quick Start
//!
//! ```bash
//! # Create a new wallet (one command, get a shielded address)
//! zshield init --network testnet
//!
//! # Show your address (share this to receive ZEC)
//! zshield receive
//!
//! # Sync with the network
//! zshield sync
//!
//! # Check balance
//! zshield balance
//!
//! # Send shielded ZEC
//! zshield send --to <ADDRESS> --amount 0.001
//! ```

use anyhow::Result;
use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

mod commands;
mod config;

/// ZShield: Zcash shielded wallet for AI agents.
///
/// Create and manage Zcash shielded wallets from the command line.
/// Designed for agents — every command is scriptable and supports JSON output.
#[derive(Parser)]
#[command(name = "zshield", version, about, long_about = None)]
#[command(propagate_version = true)]
pub struct Cli {
    /// Wallet directory (default: ~/.zshield)
    #[arg(long, global = true, env = "ZSHIELD_WALLET_DIR")]
    wallet_dir: Option<String>,

    /// Network: mainnet or testnet
    #[arg(
        long,
        global = true,
        env = "ZSHIELD_NETWORK",
        default_value = "testnet"
    )]
    network: String,

    /// Lightwalletd gRPC URL (overrides network default)
    #[arg(long, global = true, env = "ZSHIELD_LIGHTWALLETD_URL")]
    lightwalletd_url: Option<String>,

    /// Verbose logging (-v, -vv, -vvv)
    #[arg(short, long, global = true, action = clap::ArgAction::Count)]
    verbose: u8,

    /// Output as JSON (for agent consumption)
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new shielded wallet (or restore from mnemonic)
    Init {
        /// Restore from an existing mnemonic phrase
        #[arg(long)]
        restore: bool,

        /// Mnemonic phrase (24 words). Can also use ZSHIELD_MNEMONIC env var
        #[arg(long, env = "ZSHIELD_MNEMONIC")]
        mnemonic: Option<String>,

        /// Wallet birthday height for restore (speeds up initial sync)
        #[arg(long)]
        birthday: Option<u64>,
    },

    /// Sync wallet with the Zcash network
    Sync,

    /// Show wallet balance
    Balance,

    /// Show your receiving address
    Receive,

    /// Send shielded ZEC
    Send {
        /// Recipient unified address
        #[arg(long)]
        to: String,

        /// Amount in ZEC (e.g., 0.001)
        #[arg(long)]
        amount: f64,

        /// Text memo to attach
        #[arg(long)]
        memo: Option<String>,

        /// x402 session ID (creates structured x402 memo)
        #[arg(long)]
        x402_session: Option<String>,

        /// x402 resource URI (used with --x402-session)
        #[arg(long)]
        x402_resource: Option<String>,

        /// Skip confirmation prompt (for agent use)
        #[arg(long)]
        yes: bool,
    },

    /// Show or modify configuration and spending limits
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Show current configuration
    Show,
    /// Set session spending limit (in ZEC)
    SetSessionLimit {
        /// Maximum ZEC per session
        amount: f64,
    },
    /// Set per-transaction spending limit (in ZEC)
    SetTxLimit {
        /// Maximum ZEC per transaction
        amount: f64,
    },
    /// Set rate limit
    SetRateLimit {
        /// Max transactions per window
        count: u32,
        /// Window duration in seconds
        #[arg(default_value = "60")]
        window_secs: u64,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Set up logging
    let filter = match cli.verbose {
        0 => "warn",
        1 => "info",
        2 => "debug",
        _ => "trace",
    };
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(filter)),
        )
        .init();

    // Resolve wallet directory
    let wallet_dir = cli.wallet_dir.unwrap_or_else(dirs_default_wallet_dir);

    // Parse network
    let network: zshield_core::ZShieldNetwork = cli
        .network
        .parse()
        .map_err(|e: String| anyhow::anyhow!(e))?;

    // Execute command
    match cli.command {
        Commands::Init {
            restore,
            mnemonic,
            birthday,
        } => commands::init::run(&wallet_dir, network, restore, mnemonic, birthday, cli.json).await,
        Commands::Sync => commands::sync::run(&wallet_dir, network, cli.lightwalletd_url).await,
        Commands::Balance => commands::balance::run(&wallet_dir, network, cli.json).await,
        Commands::Receive => commands::receive::run(&wallet_dir, network, cli.json).await,
        Commands::Send {
            to,
            amount,
            memo,
            x402_session,
            x402_resource,
            yes,
        } => {
            commands::send::run(
                &wallet_dir,
                network,
                cli.lightwalletd_url,
                &to,
                amount,
                memo,
                x402_session,
                x402_resource,
                yes,
                cli.json,
            )
            .await
        }
        Commands::Config { action } => match action {
            ConfigAction::Show => commands::config::show(&wallet_dir, cli.json).await,
            ConfigAction::SetSessionLimit { amount } => {
                commands::config::set_session_limit(&wallet_dir, amount).await
            }
            ConfigAction::SetTxLimit { amount } => {
                commands::config::set_tx_limit(&wallet_dir, amount).await
            }
            ConfigAction::SetRateLimit { count, window_secs } => {
                commands::config::set_rate_limit(&wallet_dir, count, window_secs).await
            }
        },
    }
}

fn dirs_default_wallet_dir() -> String {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    format!("{home}/.zshield")
}
