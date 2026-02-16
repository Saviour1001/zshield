//! Shielded transaction construction and broadcast.
//!
//! Builds Orchard shielded transactions using `propose_transfer` → `create_proposed_transactions`
//! and broadcasts via lightwalletd gRPC.
//!
//! ## Fee Strategy
//!
//! Uses `StandardFeeRule::Zip317` for standard ZIP 317 fees.
//!
//! ## OVK Policy
//!
//! Uses `OvkPolicy::Sender` so the sender can always decrypt their own outgoing transactions.

use std::str::FromStr;

use zcash_client_backend::{
    data_api::{
        wallet::{
            create_proposed_transactions, input_selection::GreedyInputSelector, propose_transfer,
            ConfirmationsPolicy, SpendingKeys,
        },
        WalletRead,
    },
    fees::{standard::SingleOutputChangeStrategy, DustOutputPolicy, StandardFeeRule},
    keys::UnifiedSpendingKey,
    proto::service::{compact_tx_streamer_client::CompactTxStreamerClient, RawTransaction},
    wallet::OvkPolicy,
};
use zcash_protocol::{
    memo::{Memo, MemoBytes},
    value::Zatoshis,
    ShieldedProtocol,
};

use crate::error::TransactionError;
use crate::memo::X402Memo;
use crate::network::NetworkConfig;
use crate::wallet::ZShieldDb;

/// Result of a successful transaction broadcast.
#[derive(Debug, Clone, serde::Serialize)]
pub struct BroadcastResult {
    /// Transaction ID (hex-encoded).
    pub txid: String,
}

/// Build and broadcast a shielded transaction.
///
/// This is the main entry point for sending ZEC. It:
/// 1. Proposes a transfer with ZIP 317 fees
/// 2. Creates the transaction with Orchard proofs
/// 3. Broadcasts via lightwalletd
pub async fn send_transaction(
    db: &mut ZShieldDb,
    config: &NetworkConfig,
    usk: &UnifiedSpendingKey,
    to_address: &str,
    amount: u64,
    memo: Option<TransactionMemo>,
) -> Result<BroadcastResult, TransactionError> {
    let network = config.network.to_consensus_network();
    let zatoshis =
        Zatoshis::from_u64(amount).map_err(|_| TransactionError::Fee("invalid amount".into()))?;

    // Parse the recipient address
    let address = zcash_address::ZcashAddress::try_from_encoded(to_address)
        .map_err(|e| TransactionError::InvalidAddress(e.to_string()))?;

    // Build the memo bytes
    let memo_bytes: Option<MemoBytes> = match &memo {
        Some(TransactionMemo::X402(x402_memo)) => {
            let encoded = x402_memo
                .encode()
                .map_err(|e| TransactionError::Proposal(e.to_string()))?;
            Some(
                MemoBytes::from_bytes(&encoded)
                    .map_err(|e| TransactionError::Proposal(e.to_string()))?,
            )
        }
        Some(TransactionMemo::Text(text)) => {
            let m = Memo::from_str(text).map_err(|e| TransactionError::Proposal(e.to_string()))?;
            Some(MemoBytes::from(&m))
        }
        None => None,
    };

    // Build payment request
    let payment = zcash_client_backend::zip321::Payment::new(
        address,
        zatoshis,
        memo_bytes,
        None,   // label
        None,   // message
        vec![], // other params
    )
    .ok_or_else(|| TransactionError::Proposal("failed to create payment request".into()))?;

    let request = zcash_client_backend::zip321::TransactionRequest::new(vec![payment])
        .map_err(|e| TransactionError::Proposal(e.to_string()))?;

    // Get the account ID
    let account_id = db
        .get_account_ids()
        .map_err(|e| TransactionError::Proposal(e.to_string()))?
        .into_iter()
        .next()
        .ok_or_else(|| TransactionError::Proposal("no account found".into()))?;

    // Set up fee strategy and input selector
    let fee_rule = StandardFeeRule::Zip317;
    let change_strategy = SingleOutputChangeStrategy::new(
        fee_rule,
        None, // change_memo
        ShieldedProtocol::Orchard,
        DustOutputPolicy::default(),
    );
    let input_selector = GreedyInputSelector::new();

    // Propose the transfer
    let proposal =
        propose_transfer::<_, _, _, _, zcash_client_sqlite::wallet::commitment_tree::Error>(
            db,
            &network,
            account_id,
            &input_selector,
            &change_strategy,
            request,
            ConfirmationsPolicy::default(),
        )
        .map_err(|e| TransactionError::Proposal(format!("{e:?}")))?;

    // Create the transaction
    let prover = zcash_proofs::prover::LocalTxProver::bundled();
    let spending_keys = SpendingKeys::new(usk.clone());

    let txids = create_proposed_transactions::<
        _,
        _,
        std::convert::Infallible,
        _,
        std::convert::Infallible,
        _,
    >(
        db,
        &network,
        &prover,
        &prover,
        &spending_keys,
        OvkPolicy::Sender,
        &proposal,
    )
    .map_err(|e| TransactionError::ProofGeneration(format!("{e:?}")))?;

    // Get the first (and usually only) transaction
    let txid = *txids.first();

    // Broadcast via lightwalletd
    let channel = tonic::transport::Endpoint::from_shared(config.lightwalletd_url.clone())
        .map_err(|e| TransactionError::BroadcastFailed(format!("invalid URL: {e}")))?
        .connect()
        .await
        .map_err(|e| TransactionError::BroadcastFailed(e.to_string()))?;

    let mut client = CompactTxStreamerClient::new(channel);

    // Get the raw transaction bytes from the database
    let raw_tx_opt = db
        .get_transaction(txid)
        .map_err(|e| TransactionError::BroadcastFailed(e.to_string()))?
        .ok_or_else(|| TransactionError::BroadcastFailed("transaction not found in db".into()))?;

    // Serialize the transaction for broadcast
    let mut tx_bytes = Vec::new();
    raw_tx_opt
        .write(&mut tx_bytes)
        .map_err(|e| TransactionError::BroadcastFailed(e.to_string()))?;

    let response = client
        .send_transaction(RawTransaction {
            data: tx_bytes,
            height: 0,
        })
        .await
        .map_err(|e| TransactionError::BroadcastFailed(e.to_string()))?;

    let send_response = response.into_inner();
    if send_response.error_code != 0 {
        return Err(TransactionError::BroadcastFailed(format!(
            "lightwalletd error {}: {}",
            send_response.error_code, send_response.error_message
        )));
    }

    Ok(BroadcastResult {
        txid: format!("{txid}"),
    })
}

/// Memo type for transactions.
pub enum TransactionMemo {
    /// Structured x402 payment metadata.
    X402(X402Memo),
    /// Free-form text memo (UTF-8, up to 511 bytes).
    Text(String),
}
