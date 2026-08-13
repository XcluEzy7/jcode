# src/

## Purpose

Binary crate `jcode`: CLI entry point, command dispatch, and TUI launch.

## Ownership

CLI maintainers own `src/cli/`, `src/bin/`. Changes to command surface require
updating `src/cli/commands.rs` and `src/cli/commands_tests.rs`.

## Local Contracts

- `src/` depends on `jcode-app-core`, `jcode-base`, and `jcode-tui`.
- Never add business logic here; delegate to library crates.
- New CLI subcommands must register in `src/cli/commands.rs` and add tests in
  `src/cli/commands_tests.rs`.

## Work Guidance

- Run `cargo check -p jcode` after editing.
- Test with `cargo test -p jcode`.

## Verification

- `cargo check --all-targets --all-features`
- `just check-fast`
- `scripts/check_code_size_budget.py`

## Child DOX Index

- `src/cli/AGENTS.md` — CLI command dispatch and argument parsing
- `src/bin/AGENTS.md` — Binary entry points
