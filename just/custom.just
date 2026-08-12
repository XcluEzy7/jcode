# Customization checks become active when the portable customization framework is present.

custom-sync:
    @if [ -f customizations/customization.toml ]; then cargo run --quiet --bin jcode -- custom sync; else echo "customization framework is not present; skipping"; fi

custom-check:
    @if [ -f customizations/customization.toml ]; then cargo run --quiet --bin jcode -- custom sync --check; else echo "customization framework is not present; skipping"; fi

custom-doctor:
    @if [ -f customizations/customization.toml ]; then cargo run --quiet --bin jcode -- custom doctor; else echo "customization framework is not present; skipping"; fi

custom-doctor-strict:
    @if [ -f customizations/customization.toml ]; then cargo run --quiet --bin jcode -- custom doctor --strict; else echo "customization framework is not present; skipping"; fi

