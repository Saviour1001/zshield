# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Initial project scaffolding with Cargo workspace
- `zshield-core`: Core library with wallet, sync, transaction, memo, and spending controls
- `zshield-cli`: CLI tool with init, sync, balance, receive, send, and config commands
- `zshield-facilitator`: x402 facilitator server with verify/settle endpoints
- x402 memo encoding/decoding (512-byte structured format per ZIP 302)
- Agent spending controls (session limits, per-tx limits, rate limiting)
- JSON output mode for all CLI commands (for agent consumption)
- Environment variable support for agent automation (ZSHIELD_MNEMONIC, ZSHIELD_NETWORK, etc.)
