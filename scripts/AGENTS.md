# scripts/

## Purpose

Repository automation: build helpers, quality guardrails, CI scripts, and
install scripts. The canonical command interface is `just` recipes, which call
these scripts.

## Ownership

Repository maintainers. Do not add independent copies of quality commands to
hooks, workflows, or ad hoc scripts. `prek` and GitHub Actions call the same
`just` recipes.

## Local Contracts

- `dev_cargo.sh` — shared Cargo wrapper with memory-aware job limiting and
  optional sccache. Used by `selfdev build` and `just` recipes.
- `check_guardrails.sh` — runs all quality gates (format, clippy, ratchets,
  zizmor). Use `--fix` to rebaseline ratchets after intentional growth.
- `check_code_size_budget.py` / `check_test_size_budget.py` /
  `check_swallowed_error_budget.py` — ratcheting budget scripts. Each accepts
  `--update` to rebaseline.
- `check_module_files.py` — fast Rust module-resolution guardrail. It uses Jujutsu
  (`jj root` and `jj file list`) because this repository is not Git-colocated.
- `install.sh` / `install_release.sh` / `install.ps1` — channel install scripts.
- `herdr_agent_state.py` — Herdr agent state hook adapter. Translates jcode
  lifecycle hooks (`session_start`, `turn_start`, `turn_end`, `session_end`)
  into Herdr socket messages (`pane.report_agent_session`,
  `pane.report_agent`, `pane.release_agent`). Users copy this to
  `~/.jcode/hooks/` and wire it in `[hooks]` in config.toml. See
  [docs/HERDR.md](../docs/HERDR.md).
- Do not duplicate quality commands in CI workflows; reference `just` recipes.

## Work Guidance

- After adding a new ratchet or budget, add it to `check_guardrails.sh` and
  the `just quality` recipe.
- Run `scripts/check_guardrails.sh --fix` after intentional ratchet growth.

## Verification

- `scripts/check_guardrails.sh` exits 0.
- `just check-fast` and `just quality` pass.

## Child DOX Index

- No child AGENTS.md files needed.
