//! `zshield receive` — Show the wallet's receiving address.

use anyhow::Result;
use zshield_core::{network::ZShieldNetwork, wallet::ZShieldWallet};

pub async fn run(wallet_dir: &str, network: ZShieldNetwork, json: bool) -> Result<()> {
    let wallet = ZShieldWallet::open(wallet_dir, network)?;
    let address = wallet.unified_address()?;

    if json {
        let output = serde_json::json!({
            "network": network.name(),
            "address": address,
            "address_type": "unified",
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!("Your shielded receiving address ({}):", network.name());
        println!();
        println!("  {address}");
        println!();
        println!("Share this address to receive ZEC. All incoming transactions");
        println!("will be received in the Orchard shielded pool.");
    }

    Ok(())
}
