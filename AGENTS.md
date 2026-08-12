# Repository Guidelines

## Development Workflow

- **Stay on your own branch** - Do not take, cherry-pick, merge, or copy code from other
  people's or other agents' branches unless the source branch belongs to a repository
  maintainer and the user explicitly asks you to integrate it. Only work from your branch
  and its base (e.g. `main`) otherwise. Never integrate branches owned by non-maintainers
  or other agents yourself; tell the user and let them decide how to proceed.
- `just` is the canonical repository command interface. After editing, run targeted tests,
  then `just check-fast`, and run `just quality` before presenting work as complete.
- Use `mise install --locked` to install developer tools. Do not add independent copies of
  quality commands to hooks, workflows, or ad hoc scripts. `prek` and GitHub Actions call
  the same `just` recipes.
- For live Jcode runtime changes, continue to use `selfdev build`, `selfdev test`, or
  `selfdev build-reload`. `just` does not replace coordinated self-development activation.

## Install Notes
- `~/.local/bin/jcode` is the launcher symlink used from `PATH`.
- `~/.jcode/builds/current/jcode` is the active local/source-build channel; self-dev builds and `scripts/install_release.sh` point the launcher here.
- `~/.jcode/builds/stable/jcode` is the stable release channel; `scripts/install.sh` installs this and points the launcher here.
- `~/.jcode/builds/versions/<version>/jcode` stores immutable binaries.
- `~/.jcode/builds/canary/jcode` still exists for canary/testing flows, but it is not the primary self-dev install path.
- On Windows, the equivalents are `%LOCALAPPDATA%\\jcode\\bin\\jcode.exe` for the launcher, `%LOCALAPPDATA%\\jcode\\builds\\stable\\jcode.exe` for stable, and `%LOCALAPPDATA%\\jcode\\builds\\versions\\<version>\\jcode.exe` for immutable installs; `scripts/install.ps1` currently installs the stable channel.
- Ensure `~/.local/bin` is **before** `~/.cargo/bin` in `PATH`.

## Verifying a change at runtime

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
