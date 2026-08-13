# just/

## Purpose

`justfile` recipe modules included by the root `justfile`. Each `.just` file
owns a domain of recipes.

## Ownership

Repository maintainers. All quality commands are defined here and called by
`prek` pre-commit hooks and GitHub Actions.

## Local Contracts

- `dev.just` — development and self-dev recipes.
- `quality.just` — quality guardrail recipes (`check-fast`, `quality`).
- `ci.just` — CI-specific recipes.
- `release.just` — release and publish recipes.
- `custom.just` — optional customization recipes (skipped if absent).
- Do not add independent copies of quality commands elsewhere.

## Work Guidance

- Run `just --list` to see all available recipes.
- Run `just check-fast` for quick validation before pushing.
- Run `just quality` for full guardrail validation.

## Verification

- `just check-fast` and `just quality` exit 0.

## Child DOX Index

- No child AGENTS.md files needed.
