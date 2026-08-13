# tests/

## Purpose

Integration and end-to-end test suites that span multiple crates.

## Ownership

Test maintainers. These tests exercise the real binary and daemon, not isolated
crate internals.

## Local Contracts

- Tests must not depend on specific provider credentials; use `synthetic` or
  mock providers.
- Tests may start isolated server instances with custom `JCODE_HOME` and
  `XDG_RUNTIME_DIR`.

## Work Guidance

- Run `cargo test --test <name>` for a specific integration test.
- Run `just check-fast` to verify compilation across all test targets.

## Verification

- `cargo test --all-targets --all-features`

## Child DOX Index

- No child AGENTS.md files needed.
