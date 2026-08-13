# crates/

## Purpose

Rust workspace containing all jcode library and binary crates. Each crate is a
Cargo package with its own `Cargo.toml` and `src/`.

## Ownership

Crate authors own their crate's `Cargo.toml`, `src/`, and tests. Cross-crate
contract changes require updating both sides and their tests.

## Local Contracts

- Never add a dependency on `jcode` (the binary crate) from a library crate.
- Library crates must compile with `--all-features`.
- Public API changes that affect the wire protocol or SDK surface require
  parity updates in `crates/jcode-sdk` and `sdk/`.
- Provider crates must implement the `Provider` trait from `jcode-provider-core`.
- TUI crates must not depend on `jcode-app-core`.

## Work Guidance

- Run `cargo check -p <crate>` after editing a single crate.
- Run `just check-fast` before pushing to catch cross-crate breakage.
- Use `cargo test -p <crate> --lib` for targeted crate tests.

## Verification

- `cargo check --all-targets --all-features`
- `cargo clippy -- -D warnings`
- `cargo test -p <crate>`
- `scripts/check_code_size_budget.py` (file-size ratchet)
- `scripts/check_test_size_budget.py` (test-file ratchet)
- `scripts/check_swallowed_error_budget.py` (error-handling ratchet)

## Child DOX Index

- No child AGENTS.md files yet. Crates are grouped by domain prefix:
  `jcode-app-core`, `jcode-base` (core); `jcode-tui*` (TUI);
  `jcode-provider-*` (providers); `jcode-desktop2` (desktop);
  `jcode-sdk`, `jcode-harness-api*` (SDK/harness).
