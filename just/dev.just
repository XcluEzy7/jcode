# JCode repository development commands. Live self-development still uses the selfdev tool.

dev-build *ARGS:
    scripts/dev_cargo.sh build --profile selfdev {{ARGS}}

dev-check *ARGS:
    scripts/dev_cargo.sh check --profile selfdev {{ARGS}}

