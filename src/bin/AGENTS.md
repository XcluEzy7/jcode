# src/bin/

## Purpose

Binary entry points: the main `jcode` binary (in `src/main.rs`), the harness
API bridge, benchmark tools, and test utilities.

## Ownership

Repository maintainers. These are thin entry points that delegate to library
crates.

## Local Contracts

- `harness.rs` — serves the stable harness API on a Unix socket for SDK clients.
- `tui_bench.rs` / `memory_recall_bench.rs` — benchmarking tools, not shipped.
- `test_api.rs` / `mermaid_side_panel_probe.rs` — test utilities, not shipped.
- Do not add business logic here; delegate to library crates.

## Work Guidance

- Run `cargo build -p jcode` to compile all binaries.

## Verification

- `cargo check --all-targets --all-features`
- `scripts/check_code_size_budget.py` (tui_bench.rs and memory_recall_bench.rs are tracked)

## Child DOX Index

- No child AGENTS.md files needed.
