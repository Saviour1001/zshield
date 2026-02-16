//! `zshield config` — Show or modify configuration.

use anyhow::Result;

pub async fn show(wallet_dir: &str, json: bool) -> Result<()> {
    let config = crate::config::ZShieldConfig::load(wallet_dir)?;

    if json {
        println!("{}", serde_json::to_string_pretty(&config)?);
    } else {
        println!("ZShield Configuration:");
        println!("  Network: {}", config.network);
        if let Some(url) = &config.lightwalletd_url {
            println!("  Lightwalletd: {url}");
        } else {
            println!("  Lightwalletd: (default for network)");
        }
        println!();
        println!("Spending Controls:");
        if config.spending.session_limit > 0 {
            println!(
                "  Session limit: {:.8} ZEC",
                config.spending.session_limit as f64 / 100_000_000.0
            );
        } else {
            println!("  Session limit: unlimited");
        }
        if config.spending.per_tx_limit > 0 {
            println!(
                "  Per-tx limit:  {:.8} ZEC",
                config.spending.per_tx_limit as f64 / 100_000_000.0
            );
        } else {
            println!("  Per-tx limit:  unlimited");
        }
        if config.spending.rate_limit_count > 0 {
            println!(
                "  Rate limit:    {} tx / {}s",
                config.spending.rate_limit_count, config.spending.rate_limit_window_secs
            );
        } else {
            println!("  Rate limit:    unlimited");
        }
    }

    Ok(())
}

pub async fn set_session_limit(wallet_dir: &str, amount_zec: f64) -> Result<()> {
    let mut config = crate::config::ZShieldConfig::load(wallet_dir)?;
    config.spending.session_limit = (amount_zec * 100_000_000.0) as u64;
    config.save(wallet_dir)?;
    println!("Session limit set to {amount_zec:.8} ZEC");
    Ok(())
}

pub async fn set_tx_limit(wallet_dir: &str, amount_zec: f64) -> Result<()> {
    let mut config = crate::config::ZShieldConfig::load(wallet_dir)?;
    config.spending.per_tx_limit = (amount_zec * 100_000_000.0) as u64;
    config.save(wallet_dir)?;
    println!("Per-transaction limit set to {amount_zec:.8} ZEC");
    Ok(())
}

pub async fn set_rate_limit(wallet_dir: &str, count: u32, window_secs: u64) -> Result<()> {
    let mut config = crate::config::ZShieldConfig::load(wallet_dir)?;
    config.spending.rate_limit_count = count;
    config.spending.rate_limit_window_secs = window_secs;
    config.save(wallet_dir)?;
    println!("Rate limit set to {count} transactions per {window_secs}s");
    Ok(())
}
