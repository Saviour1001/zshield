# Security Policy

## Reporting a Vulnerability

ZShield handles cryptographic keys and financial transactions. We take security seriously.

**Do NOT open a public GitHub issue for security vulnerabilities.**

Instead, please email security@metengine.ai with:

1. Description of the vulnerability
2. Steps to reproduce
3. Potential impact
4. Suggested fix (if any)

We will acknowledge receipt within 48 hours and provide a detailed response within 7 days.

## Scope

The following are in scope:

- Key management (mnemonic generation, storage, derivation)
- Transaction construction and signing
- Spending control bypass
- Facilitator verification bypass
- Memo encoding/decoding integrity
- Any issue that could lead to loss of funds

## Supported Versions

| Version | Supported |
|---------|-----------|
| 0.1.x   | Yes       |

## Security Design Principles

- Spending keys are derived on-demand and not stored in memory longer than needed
- The `ZSHIELD_MNEMONIC` env var is the only way to provide the seed for signing
- Spending controls are enforced client-side before transaction construction
- The facilitator never holds spending keys — only outgoing viewing keys for verification
- All cryptographic operations use audited libraries from the Zcash ecosystem (`librustzcash`)
