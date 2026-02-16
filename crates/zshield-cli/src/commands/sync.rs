//! `zshield sync` — Sync wallet with the Zcash network.

use anyhow::Result;
use indicatif::{ProgressBar, ProgressStyle};
use zshield_core::{
    network::{NetworkConfig, ZShieldNetwork},
    sync::{self, SyncProgress},
    wallet::ZShieldWallet,
};

/// Progress reporter using indicatif.
struct CliProgress {
    bar: Option<ProgressBar>,
    start_height: u64,
}

impl CliProgress {
    fn new() -> Self {
        Self {
            bar: None,
            start_height: 0,
        }
    }
}

impl SyncProgress for CliProgress {
    fn on_start(&mut self, start_height: u64, end_height: u64) {
        self.start_height = start_height;
        let total = end_height.saturating_sub(start_height);
        let bar = ProgressBar::new(total);
        bar.set_style(
            ProgressStyle::with_template(
                "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} blocks ({eta})",
            )
            .unwrap()
            .progress_chars("=>-"),
        );
        bar.set_message("Syncing...");
        self.bar = Some(bar);
    }

    fn on_progress(&mut self, current_height: u64) {
        if let Some(bar) = &self.bar {
            let pos = current_height.saturating_sub(self.start_height);
            bar.set_position(pos);
        }
    }

    fn on_complete(&mut self) {
        if let Some(bar) = self.bar.take() {
            bar.finish_with_message("Sync complete!");
        }
    }

    fn on_error(&mut self, error: &str) {
        if let Some(bar) = self.bar.take() {
            bar.abandon_with_message(format!("Error: {error}"));
        }
    }
}

pub async fn run(
    wallet_dir: &str,
    network: ZShieldNetwork,
    lightwalletd_url: Option<String>,
) -> Result<()> {
    let mut wallet = ZShieldWallet::open(wallet_dir, network)?;

    let mut config = NetworkConfig::new(network);
    if let Some(url) = lightwalletd_url {
        config = config.with_lightwalletd_url(url);
    }

    println!("Connecting to {}...", config.lightwalletd_url);

    let mut progress = CliProgress::new();
    sync::sync_wallet(wallet.db_mut(), &config, &mut progress).await?;

    // Show balance after sync
    let balance = wallet.balance()?;
    println!();
    println!(
        "Balance: {} ZEC (spendable: {} ZEC)",
        zatoshis_to_zec(balance.confirmed),
        zatoshis_to_zec(balance.spendable),
    );

    Ok(())
}

fn zatoshis_to_zec(zatoshis: u64) -> String {
    format!("{:.8}", zatoshis as f64 / 100_000_000.0)
}
