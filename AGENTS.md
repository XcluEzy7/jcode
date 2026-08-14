# Repository Guidelines

## Development Workflow

- **Stay on your own branch** - Do not take, cherry-pick, merge, or copy code from other
  people's or other agents' branches unless the source branch belongs to a repository
  maintainer and the user explicitly asks you to integrate it. Only work from your branch
  and its base (e.g. `main`) otherwise. Never integrate branches owned by non-maintainers
  or other agents yourself; tell the user and let them decide how to proceed.
- **Use Jujutsu for repository state** - This repository is managed by Jujutsu. Checks and
  scripts must use `jj` for workspace roots, file listings, and repository operations rather
  than assuming a colocated `.git` directory or calling raw Git for repository state.
- `just` is the canonical repository command interface. After editing, run targeted tests,
  then `just check-fast`, and run `just quality` before presenting work as complete.
  See [`just/`](just/AGENTS.md) for the recipe module layout.
- Use `mise install --locked` to install developer tools. Do not add independent copies of
  quality commands to hooks, workflows, or ad hoc scripts. `prek` and GitHub Actions call
  the same `just` recipes.
- For live Jcode runtime changes, continue to use `selfdev build`, `selfdev test`, or
  `selfdev build-reload`. `just` does not replace coordinated self-development activation.
  See [`scripts/`](scripts/AGENTS.md) for build helpers and guardrail scripts.
- When multiple agents work on the same branch, each must use its own
  [workspace](docs/dev/MULTI_AGENT_WORKSPACE_POLICY.md) and include an `Agent:`
  trailer in commit messages to avoid working tree conflicts and ensure
  traceability.

## Install Notes
- `~/.local/bin/jcode` is the launcher symlink used from `PATH`.
- `~/.jcode/builds/current/jcode` is the active local/source-build channel; self-dev builds and [scripts/install_release.sh](scripts/install_release.sh) point the launcher here.
- `~/.jcode/builds/stable/jcode` is the stable release channel; [scripts/install.sh](scripts/install.sh) installs this and points the launcher here.
- `~/.jcode/builds/versions/<version>/jcode` stores immutable binaries.
- `~/.jcode/builds/canary/jcode` still exists for canary/testing flows, but it is not the primary self-dev install path.
- On Windows, the equivalents are `%LOCALAPPDATA%\\jcode\\bin\\jcode.exe` for the launcher, `%LOCALAPPDATA%\\jcode\\builds\\stable\\jcode.exe` for stable, and `%LOCALAPPDATA%\\jcode\\builds\\versions\\<version>\\jcode.exe` for immutable installs; [scripts/install.ps1](scripts/install.ps1) currently installs the stable channel.
- Ensure `~/.local/bin` is **before** `~/.cargo/bin` in `PATH`.

## Verifying a change at runtime

See [`scripts/`](scripts/AGENTS.md) for the build helper and guardrail script reference.

`cargo build` alone proves nothing about behavior. `jcode run` and interactive
sessions are served by the long-lived daemon at
`~/.jcode/builds/shared-server/jcode`, which is a symlink into
`~/.jcode/builds/versions/<version>/`. Until that symlink is repointed and the
daemon restarted (`jcode self-dev --build`), a freshly built binary is inert and
every runtime check silently measures the old code.

To test a change without disturbing the shared daemon or the caller's session,
run your build against its own socket:

```bash
cargo build --profile selfdev
./target/selfdev/jcode run --no-update --socket /run/user/1000/jcode-mytest.sock '<prompt>'
```

Two things that waste time otherwise:

- `crate::logging::info` writes to a log file, not stderr, so instrumenting a
  code path with it produces no visible output under `--trace`. Use `eprintln!`
  for throwaway diagnostics and delete it before committing.
- Confirm which binary you are actually inspecting. `strings` on
  `builds/shared-server/jcode` reads a 70-byte symlink, not a program; resolve it
  with `readlink -f` first.

## Config Portability (Moving Customizations Across Machines)

jcode stores configuration and credentials in two directories. To replicate
your setup on a new machine, copy these files and re-login for OAuth providers.

### Core config files (`~/.jcode/`)

- `config.toml`: all settings: keybindings, display preferences, provider
  options, agents/swarm config, websearch, safety, notifications, compaction,
  ambient, and launch hotkeys.
- `hooks/`: lifecycle hook scripts (e.g. `herdr_agent_state.py` for Herdr
  terminal integration; see [docs/HERDR.md](docs/HERDR.md))
- `mcp.json`: global MCP server definitions
- `memory/`: dense retrieval vectors and memory entries (optional to copy)
- `openai-auth.json`: OpenAI OAuth tokens (machine-bound; re-login instead)
- `auth-refresh-state.json`: token refresh state (machine-bound)

### Credentials and UI state (`~/.config/jcode/`)

- `synthetic.env`: Synthetic API key (created by `jcode login synthetic`)
- `openai-compatible.env`: API keys for OpenAI-compatible providers
- `model_picker_favorites.json`, `model_picker_usage.json`: model picker
  history and favorites
- `keybinding_proficiency.json`, `hotkey_usage.json`: usage telemetry

### Project-local config (`.jcode/` in each repo)

- `mcp.json`: project-specific MCP servers
- `skills/`: project-local skills
- `swarm-prompt.md`: custom swarm routing (if present)

### Synthetic provider setup

Synthetic is a built-in OpenAI-compatible provider. On a new machine:

```bash
# Option A: environment variable
export SYNTHETIC_API_KEY=your-key

# Option B: saved credential (persists across sessions)
jcode login synthetic   # creates ~/.config/jcode/synthetic.env
```

To use Synthetic for memory embeddings, add to `config.toml` under `[agents]`:

```toml
memory_embedding_backend = "synthetic"
```

### Quick migration checklist

```bash
# Copy core config and MCP servers
cp ~/.jcode/config.toml newmachine:~/.jcode/config.toml
cp ~/.jcode/mcp.json   newmachine:~/.jcode/mcp.json
cp -r ~/.jcode/hooks/  newmachine:~/.jcode/hooks/
cp -r ~/.config/jcode/ newmachine:~/.config/jcode/

# Copy memory vectors if desired
cp -r ~/.jcode/memory/ newmachine:~/.jcode/memory/

# Re-login for OAuth providers (tokens are machine-bound)
jcode login openai
jcode login synthetic   # or set SYNTHETIC_API_KEY
```

**Note:** OAuth tokens (`openai-auth.json`) are machine/session-bound and will
not transfer directly. Re-run `jcode login` for OAuth providers on the new
machine. API-key-based providers (like Synthetic via `synthetic.env`) work
if you copy the file or set the env var.

# DOX framework

- DOX is highly performant AGENTS.md hierarchy installed here
- Agent must follow DOX instructions across any edits

## Core Contract

- AGENTS.md files are binding work contracts for their subtrees
- Work products, source materials, instructions, records, assets, and durable docs must stay understandable from the nearest applicable AGENTS.md plus every parent AGENTS.md above it

## Read Before Editing

1. Read the root AGENTS.md
2. Identify every file or folder you expect to touch
3. Walk from the repository root to each target path
4. Read every AGENTS.md found along each route
5. If a parent AGENTS.md lists a child AGENTS.md whose scope contains the path, read that child and continue from there
6. Use the nearest AGENTS.md as the local contract and parent docs for repo-wide rules
7. If docs conflict, the closer doc controls local work details, but no child doc may weaken DOX

Do not rely on memory. Re-read the applicable DOX chain in the current session before editing.

## Update After Editing

Every meaningful change requires a DOX pass before the task is done.

Update the closest owning AGENTS.md when a change affects:

- purpose, scope, ownership, or responsibilities
- durable structure, contracts, workflows, or operating rules
- required inputs, outputs, permissions, constraints, side effects, or artifacts
- user preferences about behavior, communication, process, organization, or quality
- AGENTS.md creation, deletion, move, rename, or index contents

Update parent docs when parent-level structure, ownership, workflow, or child index changes. Update child docs when parent changes alter local rules. Remove stale or contradictory text immediately. Small edits that do not change behavior or contracts may leave docs unchanged, but the DOX pass still must happen.

## Hierarchy

- Root AGENTS.md is the DOX rail: project-wide instructions, global preferences, durable workflow rules, and the top-level Child DOX Index
- Child AGENTS.md files own domain-specific instructions and their own Child DOX Index
- Each parent explains what its direct children cover and what stays owned by the parent
- The closer a doc is to the work, the more specific and practical it must be

## Child Doc Shape

- Create a child AGENTS.md when a folder becomes a durable boundary with its own purpose, rules, responsibilities, workflow, materials, or quality standards
- Work Guidance must reflect the current standards of the project or user instructions; if there are no specific standards or instructions yet, leave it empty
- Verification must reflect an existing check; if no verification framework exists yet, leave it empty and update it when one exists

Default section order:
- Purpose
- Ownership
- Local Contracts
- Work Guidance
- Verification
- Child DOX Index

## Style

- Keep docs concise, current, and operational
- Document stable contracts, not diary entries
- Put broad rules in parent docs and concrete details in child docs
- Prefer direct bullets with explicit names
- Do not duplicate rules across many files unless each scope needs a local version
- Delete stale notes instead of explaining history
- Trim obvious statements, repeated rules, misplaced detail, and warnings for risks that no longer exist

## Closeout

1. Re-check changed paths against the DOX chain
2. Update nearest owning docs and any affected parents or children
3. Refresh every affected Child DOX Index
4. Remove stale or contradictory text
5. Run existing verification when relevant
6. Report any docs intentionally left unchanged and why

## User Preferences

When the user requests a durable behavior change, record it here or in the relevant child AGENTS.md

- **Never commit real personal info** (IPs, hostnames, credentials, account IDs,
  email addresses) into any tracked repo file. Always use placeholders like
  `<your-tailnet-ip>` or `user@example.com`. This applies to docs, config
  examples, comments, and test fixtures. The only exception is info that is
  external to the repo being worked on and already public.

## Child DOX Index

- [`crates/`](crates/AGENTS.md) — Rust workspace: all library and binary crates
- [`src/`](src/AGENTS.md) — Binary crate `jcode`: CLI entry point and TUI launch
- [`scripts/`](scripts/AGENTS.md) — Build helpers, quality guardrails, install scripts
- [`docs/`](docs/AGENTS.md) — Architecture docs, design RFCs, plans, audits
- [`sdk/`](sdk/AGENTS.md) — TypeScript SDK mirroring the Rust wire protocol
- [`just/`](just/AGENTS.md) — `justfile` recipe modules for all repository commands
- [`tests/`](tests/AGENTS.md) — Integration and end-to-end test suites
- Root-owned files: [README.md](README.md), [LICENSE](LICENSE), [banner.jpg](banner.jpg), [video-thumbnail.jpg](video-thumbnail.jpg), and root-level project documentation.
