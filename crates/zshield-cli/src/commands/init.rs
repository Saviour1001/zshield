//! `zshield init` — Create or restore a shielded wallet.

use anyhow::Result;
use zshield_core::{network::ZShieldNetwork, wallet::ZShieldWallet};

pub async fn run(
    wallet_dir: &str,
    network: ZShieldNetwork,
    restore: bool,
    mnemonic: Option<String>,
    birthday: Option<u64>,
    json: bool,
) -> Result<()> {
    if restore {
        // Restore from mnemonic
        let mnemonic_phrase = match mnemonic {
            Some(m) => m,
            None => {
                eprintln!("Enter your 24-word mnemonic phrase:");
                let mut input = String::new();
                std::io::stdin().read_line(&mut input)?;
                input.trim().to_string()
            }
        };

        let wallet = ZShieldWallet::restore(wallet_dir, &mnemonic_phrase, network, birthday)?;
        let address = wallet.unified_address()?;

        if json {
            let output = serde_json::json!({
                "status": "restored",
                "network": network.name(),
                "wallet_dir": wallet_dir,
                "address": address,
            });
            println!("{}", serde_json::to_string_pretty(&output)?);
        } else {
            println!("Wallet restored successfully!");
            println!();
            println!("  Network:  {}", network.name());
            println!("  Wallet:   {wallet_dir}");
            println!("  Address:  {address}");
            println!();
            println!("Run `zshield sync` to scan the blockchain for your transactions.");
        }
    } else {
        // Create new wallet
        let (wallet, mnemonic_phrase) = ZShieldWallet::create(wallet_dir, network)?;
        let address = wallet.unified_address()?;

        if json {
            let output = serde_json::json!({
                "status": "created",
                "network": network.name(),
                "wallet_dir": wallet_dir,
                "mnemonic": mnemonic_phrase,
                "address": address,
            });
            println!("{}", serde_json::to_string_pretty(&output)?);
        } else {
            println!("New shielded wallet created!");
            println!();
            println!("  Network:  {}", network.name());
            println!("  Wallet:   {wallet_dir}");
            println!("  Address:  {address}");
            println!();
            println!("  MNEMONIC (save this securely — it's your only backup):");
            println!("  {mnemonic_phrase}");
            println!();
            println!("For agents: set ZSHIELD_MNEMONIC env var to restore this wallet.");
            println!("Run `zshield sync` to start syncing with the network.");
        }
    }

    Ok(())
}
