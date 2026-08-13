# sdk/

## Purpose

TypeScript SDK for jcode: mirrors the Rust wire protocol and harness API for
external clients and integrations.

## Ownership

SDK maintainers. Surface parity with `crates/jcode-sdk` and
`crates/jcode-protocol` is required.

## Local Contracts

- Every public Rust SDK method in `crates/jcode-sdk/src/client.rs` must have a
  TypeScript equivalent here.
- Wire event types must match `crates/jcode-protocol/src/wire.rs` serde rename
  attributes exactly.
- Versioning follows the jcode release cycle.

## Work Guidance

- Run `pnpm build` to compile the SDK.
- Run `pnpm test` for SDK tests.

## Verification

- `pnpm build` and `pnpm test` pass.
- `just quality` includes SDK parity checks via
  `scripts/check_sdk_parity.py`.

## Child DOX Index

- No child AGENTS.md files needed.
