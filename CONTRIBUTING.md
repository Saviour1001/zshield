# Contributing to ZShield

Thank you for your interest in contributing to ZShield! This project brings privacy-preserving payments to AI agents via Zcash shielded transactions.

## Getting Started

1. **Fork and clone** the repository
2. **Install Rust** 1.85.1+ via [rustup](https://rustup.rs/)
3. **Build**: `cargo build --workspace`
4. **Test**: `cargo test --workspace`
5. **Lint**: `cargo clippy --workspace -- -D warnings`

## Development Workflow

1. Create a branch from `main`
2. Make your changes
3. Add tests for new functionality
4. Run the full check suite: `cargo test && cargo clippy -- -D warnings && cargo fmt --check`
5. Open a PR against `main`

## Architecture

- `crates/zshield-core/` — Core library: wallet, sync, transactions, memo encoding
- `crates/zshield-cli/` — CLI binary: agent-friendly command interface
- `crates/zshield-facilitator/` — x402 facilitator server: verify and settle payments

## Code Style

- Follow existing patterns in the codebase
- Use `thiserror` for error types, `anyhow` for CLI/binary error handling
- Document all public API items with rustdoc
- Keep unsafe code to zero (the zcash crates handle all cryptography)

## Security

If you discover a security vulnerability, please report it responsibly. See [SECURITY.md](SECURITY.md).

## License

By contributing, you agree that your contributions will be dual-licensed under MIT and Apache 2.0.
