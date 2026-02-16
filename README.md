# ZShield

**Privacy-preserving Zcash wallet for AI agents**

[![CI](https://github.com/metengine/zshield/actions/workflows/ci.yml/badge.svg)](https://github.com/metengine/zshield/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/zshield-cli.svg)](https://crates.io/crates/zshield-cli)
[![docs.rs](https://docs.rs/zshield-core/badge.svg)](https://docs.rs/zshield-core)
[![License: MIT OR Apache-2.0](https://img.shields.io/crates/l/zshield-cli.svg)](https://github.com/metengine/zshield#license)

ZShield is a Rust CLI tool and facilitator server that enables AI agents to send and receive **Zcash shielded transactions** via the [x402 protocol](https://www.x402.org/). An agent can install ZShield, generate a shielded address in one command, and immediately start paying for resources or receiving payments -- all with full Orchard-level privacy.

---

## Quick Start

Install the CLI and create a wallet in under a minute:

```bash
# Install
cargo install zshield-cli

# Create a new shielded wallet (prints your mnemonic and unified address)
zshield init --network testnet

# Show your receiving address (share this to receive ZEC)
zshield receive

# Sync with the Zcash network
zshield sync

# Check your balance
zshield balance

# Send shielded ZEC (--yes skips the confirmation prompt)
zshield send --to <ADDRESS> --amount 0.001 --yes
```

That is the entire workflow. Five commands from zero to a fully shielded payment.

---

## Agent Integration

ZShield is designed to be driven by autonomous agents. Every command is non-interactive when the right environment variables and flags are set.

### Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `ZSHIELD_MNEMONIC` | BIP39 mnemonic phrase (24 words). Required for `init --restore` and `send`. | -- |
| `ZSHIELD_NETWORK` | `mainnet` or `testnet` | `testnet` |
| `ZSHIELD_WALLET_DIR` | Path to wallet data directory | `~/.zshield` |
| `ZSHIELD_LIGHTWALLETD_URL` | Custom lightwalletd gRPC endpoint | Network default |

### Non-Interactive Mode

Pass `--yes` on `send` to skip the confirmation prompt. Combine with environment variables for fully unattended operation:

```bash
export ZSHIELD_MNEMONIC="your twenty four word mnemonic phrase ..."
export ZSHIELD_NETWORK=testnet

zshield send --to <ADDRESS> --amount 0.001 --yes
```

### JSON Output

Every command supports the `--json` flag. This emits structured JSON to stdout, making it straightforward for agents to parse output programmatically:

```bash
# Get address as JSON
zshield receive --json
# {"address": "u1..."}

# Get balance as JSON
zshield balance --json
# {"confirmed": 100000, "unconfirmed": 0, "total": 100000}

# Send and get the result as JSON
zshield send --to <ADDRESS> --amount 0.001 --yes --json
# {"txid": "...", "amount": 100000, "status": "broadcast"}
```

Agents should always use `--json` to avoid parsing human-readable text.

---

## Spending Controls

When giving an agent access to real funds, you need guardrails. ZShield provides three layers of client-side spending controls, enforced before any transaction is constructed:

| Control | CLI Command | What It Does |
|---------|-------------|--------------|
| **Session limit** | `zshield config set-session-limit 1.0` | Max total ZEC the agent can spend in a session |
| **Per-transaction limit** | `zshield config set-tx-limit 0.01` | Max ZEC per individual transaction |
| **Rate limit** | `zshield config set-rate-limit 5 60` | Max 5 transactions per 60-second window |

View the current configuration:

```bash
zshield config show
zshield config show --json
```

All limits are stored in `zshield.toml` inside the wallet directory. A value of 0 means unlimited.

### Example: Production Agent Lockdown

```bash
# Max 0.5 ZEC per session, 0.01 ZEC per transaction, 10 tx per minute
zshield config set-session-limit 0.5
zshield config set-tx-limit 0.01
zshield config set-rate-limit 10 60
```

If any limit is exceeded, the transaction is rejected before it reaches the network.

---

## Architecture

ZShield is a Cargo workspace with three crates:

```
zshield/
  crates/
    zshield-core/           Core library (wallet, sync, transactions, memo, spending)
    zshield-cli/            CLI binary (`zshield`)
    zshield-facilitator/    x402 facilitator HTTP server (`zshield-facilitator`)
```

### zshield-core

The shared library that all other crates depend on. Provides:

- **Wallet management** -- Create and restore wallets from BIP39 mnemonics, derive unified addresses with Orchard receivers
- **Sync** -- Lightweight chain synchronization via lightwalletd gRPC
- **Transactions** -- Construct and broadcast Orchard shielded transactions
- **x402 memo encoding** -- Structured 512-byte memo fields (per ZIP 302) carrying session IDs, resource hashes, and facilitator metadata
- **Spending controls** -- Session limits, per-transaction limits, and rate limiting with a runtime tracker

Built on the official Zcash Rust crates (`librustzcash`): `zcash_client_backend`, `zcash_client_sqlite`, `zcash_primitives`, `zcash_proofs`, and `orchard`.

### zshield-cli

The `zshield` binary. Wraps `zshield-core` with a `clap`-based CLI. Supports all operations (init, sync, balance, receive, send, config) with `--json` output for agent consumption.

### zshield-facilitator

An HTTP server implementing the x402 facilitator role for Zcash shielded payments. Exposes three endpoints:

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/health` | GET | Health check |
| `/verify` | POST | Validate a shielded transaction proof |
| `/settle` | POST | Broadcast a verified transaction to the Zcash network |

The facilitator never holds spending keys. It uses outgoing viewing keys (OVKs) to verify payment amounts without breaking sender privacy.

---

## Facilitator Setup

The facilitator server is the bridge between resource servers and the Zcash network in the x402 protocol. Run it alongside your resource server:

```bash
# Install
cargo install zshield-facilitator

# Run (defaults to 0.0.0.0:3402, testnet)
zshield-facilitator
```

### Configuration

The facilitator is configured via environment variables:

| Variable | Description | Default |
|----------|-------------|---------|
| `ZSHIELD_NETWORK` | `mainnet` or `testnet` | `testnet` |
| `ZSHIELD_LIGHTWALLETD_URL` | lightwalletd gRPC endpoint | Network default |
| `ZSHIELD_BIND` | Bind address for the HTTP server | `0.0.0.0:3402` |
| `RUST_LOG` | Log level (`info`, `debug`, `trace`) | `info` |

### Docker

```bash
docker run -p 3402:3402 \
  -e ZSHIELD_NETWORK=mainnet \
  ghcr.io/metengine/zshield-facilitator:latest
```

### Verify a Payment

```bash
curl -X POST http://localhost:3402/verify \
  -H "Content-Type: application/json" \
  -d '{
    "x402Version": 2,
    "scheme": "exact",
    "network": "zcash:testnet",
    "payload": {
      "shieldedTransaction": "<hex-encoded-raw-tx>",
      "memoHash": "<optional-memo-hash>"
    }
  }'
```

### Settle a Payment

```bash
curl -X POST http://localhost:3402/settle \
  -H "Content-Type: application/json" \
  -d '{"escrowId": "<uuid-from-verify>"}'
```

---

## x402 Protocol Integration

[x402](https://www.x402.org/) is a protocol that lets HTTP servers charge for resources using the `402 Payment Required` status code. ZShield adds Zcash shielded payment support to x402.

### How It Works

```
Agent                    Resource Server           Facilitator          Zcash Network
  |                            |                        |                      |
  |--- GET /api/data --------->|                        |                      |
  |<-- 402 + PaymentRequired --|                        |                      |
  |                            |                        |                      |
  |  (zshield constructs shielded tx with x402 memo)    |                      |
  |                            |                        |                      |
  |--- GET /api/data --------->|                        |                      |
  |    + X-PAYMENT header      |                        |                      |
  |                            |--- POST /verify ------>|                      |
  |                            |<-- {valid, escrowId} --|                      |
  |                            |                        |                      |
  |<-- 200 + data -------------|                        |                      |
  |                            |--- POST /settle ------>|                      |
  |                            |                        |--- broadcast tx ---->|
  |                            |<-- {settled, txHash} --|                      |
```

1. The agent requests a resource and receives a `402 Payment Required` response with payment details (amount, address, network).
2. The agent uses `zshield send` to construct a shielded Orchard transaction. An x402 memo is embedded in the encrypted memo field containing the session ID, resource hash, and facilitator ID.
3. The agent retries the request with the payment payload in the `X-PAYMENT` header.
4. The resource server forwards the payload to the facilitator's `/verify` endpoint.
5. The facilitator validates the transaction structure and records it in escrow.
6. The resource server serves the content, then calls `/settle` to broadcast the transaction.

### x402 Memo Format

ZShield encodes payment metadata into Zcash's 512-byte encrypted memo field (ZIP 302). The memo is encrypted with the recipient's viewing key, so only the intended recipient can read it:

| Bytes | Field | Description |
|-------|-------|-------------|
| 0 | Type | `0xF6` (x402 payment metadata) |
| 1-2 | Version | Format version (big-endian u16) |
| 3-34 | Session ID | SHA-256 of the x402 session token |
| 35-66 | Resource Hash | SHA-256 of the resource URI |
| 67-98 | Facilitator ID | Facilitator identifier |
| 99-130 | Nonce | Random bytes for replay protection |
| 131-510 | Extra Data | Application-specific (up to 380 bytes) |
| 511 | Checksum | CRC-8 of bytes 0-510 |

### Sending with x402 Metadata

```bash
zshield send \
  --to <ADDRESS> \
  --amount 0.001 \
  --x402-session "session-token-abc" \
  --x402-resource "/api/v1/query" \
  --yes
```

---

## Security

ZShield handles cryptographic keys and financial transactions. The design follows these principles:

- **Keys are ephemeral in memory.** Spending keys are derived on-demand from the mnemonic and are not persisted beyond the operation that needs them.
- **The mnemonic is the only secret.** It is provided via the `ZSHIELD_MNEMONIC` environment variable. ZShield never writes the mnemonic to disk.
- **The facilitator is keyless.** It never holds spending keys. It uses outgoing viewing keys (OVKs) to verify payment amounts without accessing the sender's funds.
- **Spending controls are enforced client-side** before transaction construction, not after.
- **All cryptography uses audited libraries** from the official Zcash ecosystem ([librustzcash](https://github.com/zcash/librustzcash)).
- **CI runs `cargo deny`** to audit dependencies for known vulnerabilities and license compliance.

### Reporting Vulnerabilities

Do **not** open a public GitHub issue for security vulnerabilities. Email **security@metengine.ai** with a description, reproduction steps, and potential impact. See [SECURITY.md](SECURITY.md) for full details.

---

## Building from Source

```bash
git clone https://github.com/metengine/zshield.git
cd zshield

# Build all crates
cargo build --workspace

# Run tests
cargo test --workspace

# Run clippy
cargo clippy --workspace --all-targets -- -D warnings

# Format check
cargo fmt --all --check
```

Requires Rust 1.85.1 or later (see `rust-toolchain.toml`).

---

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.

---

## License

Licensed under either of

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT License](LICENSE-MIT)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
# zshield
