# src/cli/

## Purpose

CLI argument parsing, subcommand dispatch, and login/auth flows for the `jcode`
binary.

## Ownership

CLI maintainers. Command registration lives in `commands.rs`. Auth and provider
login live in `login/` and `provider_init.rs`.

## Local Contracts

- New subcommands must register in `commands.rs` and add tests in
  `commands_tests.rs`.
- ACP adapter logic lives in `acp.rs`.
- Do not import `jcode-tui` from this module; the CLI must launch without TUI
  dependencies for headless modes.

## Work Guidance

- Run `cargo test -p jcode --lib -- commands` after editing commands.
- Use `just check-fast` for quick validation.

## Verification

- `cargo test -p jcode --lib -- commands`
- `scripts/check_code_size_budget.py` (commands.rs and acp.rs are tracked)

## Child DOX Index

- No child AGENTS.md files needed.
