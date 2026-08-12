# JCode repository development commands. Live self-development still uses the selfdev tool.

dev-build:
    scripts/dev_cargo.sh build --profile selfdev

dev-check:
    scripts/dev_cargo.sh check --profile selfdev
