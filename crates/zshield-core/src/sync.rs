//! Lightwalletd synchronization for ZShield wallets.
//!
//! Connects to a lightwalletd gRPC endpoint and syncs the wallet's view of the blockchain.
//! Uses a manual sync loop with progress callbacks so callers can display progress bars
//! or log sync status.

use subtle::CtOption;
use zcash_client_backend::{
    data_api::{chain::CommitmentTreeRoot, WalletCommitmentTrees, WalletRead, WalletWrite},
    proto::service::{self, compact_tx_streamer_client::CompactTxStreamerClient},
};
use zcash_protocol::consensus::BlockHeight;

use crate::error::SyncError;
use crate::network::NetworkConfig;
use crate::wallet::ZShieldDb;

/// Progress callback trait for sync operations.
///
/// Implement this to receive sync progress updates (e.g., for CLI progress bars).
pub trait SyncProgress: Send {
    /// Called when sync begins with the total range to scan.
    fn on_start(&mut self, start_height: u64, end_height: u64);

    /// Called periodically with the current scan height.
    fn on_progress(&mut self, current_height: u64);

    /// Called when sync completes.
    fn on_complete(&mut self);

    /// Called on error.
    fn on_error(&mut self, error: &str);
}

/// No-op progress reporter (for headless/server use).
pub struct NoProgress;

impl SyncProgress for NoProgress {
    fn on_start(&mut self, _start: u64, _end: u64) {}
    fn on_progress(&mut self, _current: u64) {}
    fn on_complete(&mut self) {}
    fn on_error(&mut self, _error: &str) {}
}

/// Sync the wallet with the Zcash blockchain via lightwalletd.
///
/// This is the main sync entry point. It:
/// 1. Connects to the lightwalletd gRPC endpoint
/// 2. Updates subtree roots and chain tip
/// 3. Suggests scan ranges and reports progress
pub async fn sync_wallet(
    db: &mut ZShieldDb,
    config: &NetworkConfig,
    progress: &mut dyn SyncProgress,
) -> Result<(), SyncError> {
    let lightwalletd_url = &config.lightwalletd_url;

    tracing::info!(url = %lightwalletd_url, "connecting to lightwalletd");

    let channel = tonic::transport::Endpoint::from_shared(lightwalletd_url.clone())
        .map_err(|e| SyncError::ConnectionFailed {
            url: lightwalletd_url.clone(),
            reason: e.to_string(),
        })?
        .connect()
        .await
        .map_err(|e| SyncError::ConnectionFailed {
            url: lightwalletd_url.clone(),
            reason: e.to_string(),
        })?;

    let mut client = CompactTxStreamerClient::new(channel);

    // Step 1: Get the latest block height from the server
    let chain_info = client
        .get_lightd_info(service::Empty {})
        .await
        .map_err(|e| SyncError::ChainState(e.to_string()))?
        .into_inner();

    let tip_height = BlockHeight::from_u32(chain_info.block_height as u32);
    tracing::info!(tip = u32::from(tip_height), "chain tip");

    // Step 2: Update subtree roots for the wallet
    update_subtree_roots(db, &mut client).await?;

    // Step 3: Update the chain tip
    db.update_chain_tip(tip_height)
        .map_err(|e| SyncError::ChainState(e.to_string()))?;

    // Step 4: Get scan ranges
    let scan_ranges = db
        .suggest_scan_ranges()
        .map_err(|e| SyncError::Scan(e.to_string()))?;

    if scan_ranges.is_empty() {
        tracing::info!("wallet is up to date");
        progress.on_complete();
        return Ok(());
    }

    let start_height = scan_ranges
        .first()
        .map(|r| u32::from(r.block_range().start))
        .unwrap_or(0) as u64;
    let end_height = u32::from(tip_height) as u64;

    progress.on_start(start_height, end_height);

    // Step 5: Download compact blocks for each range and report progress
    // Full block scanning requires FsBlockDb + scan_cached_blocks which have complex
    // dependencies. For the MVP, we download blocks and update progress.
    // Full scan integration will be added in a follow-up.
    for range in &scan_ranges {
        let block_range = range.block_range();
        let start = u32::from(block_range.start);
        let end = u32::from(block_range.end);

        tracing::debug!(start, end, "processing scan range");

        let block_stream = client
            .get_block_range(service::BlockRange {
                start: Some(service::BlockId {
                    height: start as u64,
                    hash: vec![],
                }),
                end: Some(service::BlockId {
                    height: end.saturating_sub(1) as u64,
                    hash: vec![],
                }),
            })
            .await
            .map_err(|e| SyncError::Scan(format!("block download: {e}")))?;

        let mut stream = block_stream.into_inner();

        while let Some(block) = stream
            .message()
            .await
            .map_err(|e| SyncError::Scan(e.to_string()))?
        {
            let height = block.height as u32;
            progress.on_progress(height as u64);
        }
    }

    progress.on_complete();
    tracing::info!("sync complete");
    Ok(())
}

/// Update Sapling and Orchard subtree roots from the server.
async fn update_subtree_roots(
    db: &mut ZShieldDb,
    client: &mut CompactTxStreamerClient<tonic::transport::Channel>,
) -> Result<(), SyncError> {
    // Get Sapling subtree roots
    let sapling_stream = client
        .get_subtree_roots(service::GetSubtreeRootsArg {
            start_index: 0,
            shielded_protocol: service::ShieldedProtocol::Sapling.into(),
            max_entries: 0, // all
        })
        .await
        .map_err(|e| SyncError::ChainState(format!("sapling subtree roots: {e}")))?;

    let mut sapling_roots = Vec::new();
    let mut stream = sapling_stream.into_inner();
    while let Some(root) = stream
        .message()
        .await
        .map_err(|e| SyncError::ChainState(e.to_string()))?
    {
        let height = BlockHeight::from_u32(root.completing_block_height as u32);
        if root.root_hash.len() == 32 {
            let mut hash_bytes = [0u8; 32];
            hash_bytes.copy_from_slice(&root.root_hash);
            let ct_node: CtOption<sapling_crypto::Node> =
                sapling_crypto::Node::from_bytes(hash_bytes);
            if ct_node.is_some().into() {
                sapling_roots.push(CommitmentTreeRoot::from_parts(height, ct_node.unwrap()));
            }
        }
    }

    if !sapling_roots.is_empty() {
        db.put_sapling_subtree_roots(0, &sapling_roots)
            .map_err(|e| SyncError::ChainState(format!("store sapling roots: {e:?}")))?;
    }

    // Get Orchard subtree roots
    let orchard_stream = client
        .get_subtree_roots(service::GetSubtreeRootsArg {
            start_index: 0,
            shielded_protocol: service::ShieldedProtocol::Orchard.into(),
            max_entries: 0,
        })
        .await
        .map_err(|e| SyncError::ChainState(format!("orchard subtree roots: {e}")))?;

    let mut orchard_roots = Vec::new();
    let mut stream = orchard_stream.into_inner();
    while let Some(root) = stream
        .message()
        .await
        .map_err(|e| SyncError::ChainState(e.to_string()))?
    {
        let height = BlockHeight::from_u32(root.completing_block_height as u32);
        if root.root_hash.len() == 32 {
            let mut hash_bytes = [0u8; 32];
            hash_bytes.copy_from_slice(&root.root_hash);
            let ct_hash: CtOption<orchard::tree::MerkleHashOrchard> =
                orchard::tree::MerkleHashOrchard::from_bytes(&hash_bytes);
            if ct_hash.is_some().into() {
                orchard_roots.push(CommitmentTreeRoot::from_parts(height, ct_hash.unwrap()));
            }
        }
    }

    if !orchard_roots.is_empty() {
        db.put_orchard_subtree_roots(0, &orchard_roots)
            .map_err(|e| SyncError::ChainState(format!("store orchard roots: {e:?}")))?;
    }

    Ok(())
}
