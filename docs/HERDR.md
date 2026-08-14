# Herdr integration

Jcode has native Herdr terminal integration. When running inside a Herdr
pane, jcode reports agent state (working/idle) and session identity to
Herdr's socket API so Herdr can track jcode panes alongside codex, omp,
claude, and other supported agents.

## What works today

- **Terminal routing**: headed session launches split the calling Herdr pane
  to the right, focus the new pane, and start the resumed session there.
  `HERDR_BIN_PATH` is honored when present. This covers visible swarm
  spawns, resume-in-new-terminal, self-development launches, and restart
  restores.
- **Env forwarding**: jcode forwards `HERDR_ENV`, `HERDR_SOCKET_PATH`,
  `HERDR_PANE_ID`, `HERDR_TAB_ID`, `HERDR_WORKSPACE_ID`, `HERDR_BIN_PATH`,
  `HERDR_SESSION`, and `HERDR_AGENT` from the requesting client to
  server-side spawn and focus paths.
- **Mermaid detection**: jcode recognizes Herdr as a masking terminal
  multiplexer for Mermaid graphics capability detection.
- **Agent state reporting**: the bundled `scripts/herdr_agent_state.py`
  hook adapter translates jcode lifecycle hooks into Herdr socket messages:
  - `session_start` → `pane.report_agent_session` (registers the session)
  - `turn_start` → `pane.report_agent` with `state=working`
  - `turn_end` → `pane.report_agent` with `state=idle`
  - `session_end` → `pane.release_agent` (releases tracking)
- **Session restore**: Herdr restores a jcode session with
  `jcode --resume <session-id>`. Jcode session IDs are opaque strings that
  fit Herdr's ID-based session reference model.

## Setup

### 1. Copy the hook adapter

```bash
mkdir -p ~/.jcode/hooks
cp scripts/herdr_agent_state.py ~/.jcode/hooks/
chmod +x ~/.jcode/hooks/herdr_agent_state.py
```

### 2. Wire the hooks in config.toml

```toml
[hooks]
session_start = "~/.jcode/hooks/herdr_agent_state.py"
session_end   = "~/.jcode/hooks/herdr_agent_state.py"
turn_start    = "~/.jcode/hooks/herdr_agent_state.py"
turn_end      = "~/.jcode/hooks/herdr_agent_state.py"
```

Or use env overrides (useful for testing without editing config):

```bash
export JCODE_HOOK_SESSION_START=~/.jcode/hooks/herdr_agent_state.py
export JCODE_HOOK_SESSION_END=~/.jcode/hooks/herdr_agent_state.py
export JCODE_HOOK_TURN_START=~/.jcode/hooks/herdr_agent_state.py
export JCODE_HOOK_TURN_END=~/.jcode/hooks/herdr_agent_state.py
```

### 3. Verify

After starting a jcode session inside Herdr, check that Herdr sees it:

```bash
herdr agent list
```

The jcode pane should appear with `agent: "jcode"` and a state of
`working` or `idle`.

## How it works

Jcode fires lifecycle observer hooks at well-defined points. The hooks are
detached, fire-and-forget processes that receive `JCODE_HOOK_*` env vars
describing the event. The adapter script reads these vars and sends one
newline-delimited JSON request to `HERDR_SOCKET_PATH`.

Jcode's `with_client_terminal_env` ensures each hook process inherits the
correct `HERDR_PANE_ID` and `HERDR_SOCKET_PATH` from the client pane, not
the shared server. This means concurrent jcode sessions in different Herdr
panes each report to their own pane.

### Hook event env vars

| Env var | Description |
|---------|-------------|
| `JCODE_HOOK_EVENT` | `turn_start`, `turn_end`, `session_start`, `session_end` |
| `JCODE_HOOK_SESSION_ID` | Session ID (opaque string) |
| `JCODE_HOOK_CWD` | Session working directory |
| `JCODE_HOOK_SOURCE` | `chat`, `create`, `attach`, `resume`, `close` |
| `JCODE_HOOK_STATUS` | `ok` or `error` (turn_end only) |
| `JCODE_HOOK_MODEL` | Provider model name |
| `JCODE_HOOK_ERROR` | Error text (turn_end with status=error only) |
| `JCODE_HOOK_PAYLOAD` | JSON mirror of all fields |

### Herdr socket protocol

The adapter sends these JSON requests over `HERDR_SOCKET_PATH`:

```json
{"id":"herdr:jcode:session:...","method":"pane.report_agent_session","params":{
  "pane_id":"<HERDR_PANE_ID>","source":"herdr:jcode","agent":"jcode",
  "seq":<nanos>,"agent_session_id":"<JCODE_HOOK_SESSION_ID>",
  "session_start_source":"startup"}}
```

```json
{"id":"herdr:jcode:working:...","method":"pane.report_agent","params":{
  "pane_id":"<HERDR_PANE_ID>","source":"herdr:jcode","agent":"jcode",
  "state":"working","seq":<nanos>,"agent_session_id":"<JCODE_HOOK_SESSION_ID>"}}
```

```json
{"id":"herdr:jcode:release:...","method":"pane.release_agent","params":{
  "pane_id":"<HERDR_PANE_ID>","source":"herdr:jcode","agent":"jcode",
  "seq":<nanos>}}
```

The `seq` field is a monotonically increasing nanosecond timestamp. The
`source` field is always `"herdr:jcode"` so Herdr can attribute reports.

### Source mapping

Jcode `session_start` sources map to Herdr `session_start_source` values:

| Jcode source | Herdr session_start_source |
|--------------|---------------------------|
| `create` | `startup` |
| `attach` | `startup` |
| `resume` | `resume` |

## Limitations

The current integration reports `working` and `idle` states. It does not
report `blocked` (e.g. waiting for tool approval or user input) because
jcode's hooks do not yet expose permission/question blocking as discrete
events. Herdr's screen-manifest detection remains authoritative for
`blocked` state until jcode adds explicit blocked/unblocked hooks.

Future hooks that would enable full lifecycle authority:

- Permission approval requested / resolved
- User question asked / answered
- Interrupt / cancellation
- Reconnect / reload transfer
- Abnormal termination

## Config portability

When migrating to a new machine, the hook adapter is part of the repo
(`scripts/herdr_agent_state.py`). Copy it to `~/.jcode/hooks/` and add the
hook entries to `config.toml`. See the [Config Portability](../AGENTS.md)
section in the root AGENTS.md for the full migration checklist.

## References

- [Herdr integrations](https://herdr.dev/docs/integrations/)
- [Herdr socket API](https://herdr.dev/docs/socket-api/)
- [Herdr agents](https://herdr.dev/docs/agents/)
- [Herdr session state](https://herdr.dev/docs/session-state/)
- [Firstmate Herdr backend](https://github.com/kunchenguid/firstmate/blob/main/docs/herdr-backend.md)
