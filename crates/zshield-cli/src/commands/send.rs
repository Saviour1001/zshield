//! `zshield send` — Send shielded ZEC.

use anyhow::Result;
use zshield_core::{
    memo::X402Memo,
    network::{NetworkConfig, ZShieldNetwork},
    transaction::{self, TransactionMemo},
    wallet::ZShieldWallet,
};

#[allow(clippy::too_many_arguments)]
pub async fn run(
    wallet_dir: &str,
    network: ZShieldNetwork,
    lightwalletd_url: Option<String>,
    to: &str,
    amount_zec: f64,
    memo_text: Option<String>,
    x402_session: Option<String>,
    x402_resource: Option<String>,
    yes: bool,
    json: bool,
) -> Result<()> {
    let mut wallet = ZShieldWallet::open(wallet_dir, network)?;

    // Convert ZEC to zatoshis
    let amount_zatoshis = (amount_zec * 100_000_000.0) as u64;

    // Build the memo
    let memo = if let Some(session) = &x402_session {
        let resource = x402_resource.as_deref().unwrap_or("unknown");
        Some(TransactionMemo::X402(X402Memo::from_strings(
            session, resource, "cli", // facilitator ID
        )))
    } else {
        memo_text
            .as_ref()
            .map(|text| TransactionMemo::Text(text.clone()))
    };

    // Check spending controls
    let config = crate::config::ZShieldConfig::load(wallet_dir)?;
    if config.spending.is_enabled() {
        let tracker = zshield_core::spending::SpendingTracker::new(config.spending.clone());
        tracker.check(amount_zatoshis)?;
    }

    // Confirmation prompt (skip with --yes for agents)
    if !yes {
        println!("Send {:.8} ZEC to:", amount_zec);
        println!("  {to}");
        if let Some(text) = &memo_text {
            println!("  Memo: {text}");
        }
        if x402_session.is_some() {
            println!("  x402 session: {}", x402_session.as_deref().unwrap());
        }
        println!();
        eprint!("Confirm? [y/N] ");
        let mut input = String::new();
        std::io::stdin().read_line(&mut input)?;
        if !input.trim().eq_ignore_ascii_case("y") {
            println!("Cancelled.");
            return Ok(());
        }
    }

    // Get the seed for signing
    let seed_phrase = std::env::var("ZSHIELD_MNEMONIC").map_err(|_| {
        anyhow::anyhow!(
            "ZSHIELD_MNEMONIC env var required for sending.\n\
             Set it to your 24-word mnemonic phrase."
        )
    })?;
    let mnemonic = bip39::Mnemonic::parse(&seed_phrase)?;
    let seed = mnemonic.to_seed("");
    let usk = wallet.derive_spending_key(&seed[..32])?;

    let mut net_config = NetworkConfig::new(network);
    if let Some(url) = lightwalletd_url {
        net_config = net_config.with_lightwalletd_url(url);
    }

    if !json {
        println!("Constructing shielded transaction...");
    }

    let result = transaction::send_transaction(
        wallet.db_mut(),
        &net_config,
        &usk,
        to,
        amount_zatoshis,
        memo,
    )
    .await?;

    if json {
        let output = serde_json::json!({
            "status": "sent",
            "txid": result.txid,
            "amount_zatoshis": amount_zatoshis,
            "amount_zec": amount_zec,
            "to": to,
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!("Transaction sent!");
        println!("  TxID: {}", result.txid);
        println!("  Amount: {:.8} ZEC", amount_zec);
    }

    Ok(())
}
