//! `zshield balance` — Show wallet balance.

use anyhow::Result;
use zshield_core::{network::ZShieldNetwork, wallet::ZShieldWallet};

pub async fn run(wallet_dir: &str, network: ZShieldNetwork, json: bool) -> Result<()> {
    let wallet = ZShieldWallet::open(wallet_dir, network)?;
    let balance = wallet.balance()?;

    if json {
        let output = serde_json::json!({
            "confirmed_zatoshis": balance.confirmed,
            "unconfirmed_zatoshis": balance.unconfirmed,
            "spendable_zatoshis": balance.spendable,
            "confirmed_zec": zatoshis_to_f64(balance.confirmed),
            "unconfirmed_zec": zatoshis_to_f64(balance.unconfirmed),
            "spendable_zec": zatoshis_to_f64(balance.spendable),
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!("Wallet Balance ({}):", network.name());
        println!(
            "  Confirmed:   {:.8} ZEC",
            zatoshis_to_f64(balance.confirmed)
        );
        println!(
            "  Unconfirmed: {:.8} ZEC",
            zatoshis_to_f64(balance.unconfirmed)
        );
        println!(
            "  Spendable:   {:.8} ZEC",
            zatoshis_to_f64(balance.spendable)
        );
    }

    Ok(())
}

fn zatoshis_to_f64(z: u64) -> f64 {
    z as f64 / 100_000_000.0
}
