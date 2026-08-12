# Test commands. Specialized PTY and daemon cohorts remain on their existing runners.

test:
    mise exec --locked -- cargo nextest run --workspace

test-unit:
    mise exec --locked -- cargo nextest run --workspace --lib

test-doc:
    cargo test --workspace --doc

test-custom:
    @if [ -d crates/jcode-customization-types ] && [ -d crates/jcode-customization-core ]; then mise exec --locked -- cargo nextest run -p jcode-customization-types -p jcode-customization-core; else echo "customization crates are not present; skipping"; fi

coverage:
    mise exec --locked -- cargo llvm-cov nextest --workspace

feature-check:
    mise exec --locked -- cargo hack check --workspace --feature-powerset
