# Canonical formatting, compilation, lint, and quality commands.

fmt:
    cargo fmt --all

fmt-check:
    python3 scripts/test_check_module_files.py
    python3 scripts/check_module_files.py
    cargo fmt --all -- --check

check:
    cargo check --all-targets --all-features

clippy:
    cargo clippy --all-targets --all-features -- -D warnings

lock-check:
    cargo metadata --locked --format-version 1 >/dev/null

toml-check:
    mise exec --locked -- taplo check mise.toml prek.toml deny.toml .config/nextest.toml

deny:
    mise exec --locked -- cargo deny check

deps:
    mise exec --locked -- cargo machete

actions-check:
    mise exec --locked -- zizmor .github/workflows

# Fast enough for normal edit loops. The established script remains the owner
# of JCode-specific guardrails rather than duplicating them here.
check-fast:
    just fmt-check
    just lock-check
    cargo check --workspace --lib --bins
    just custom-check

quality:
    scripts/check_guardrails.sh
    just deps
    just toml-check
    just deny
    just actions-check
    just custom-check
    just custom-doctor-strict

prepush: quality
