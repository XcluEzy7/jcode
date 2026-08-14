# Context: Backlog.md Integration for Jcode

## Workflow Context

Backlog.md is a local-first Markdown project board and task manager. Its CLI is the canonical interface. The terminal TUI and browser UI are human views, while MCP is an optional adapter over the same shared core. Markdown task files remain the human-readable source of truth.

At scan time, the package published `backlog` as the CLI entry point and documented `backlog mcp start` as a stdio MCP server. Backlog.md's own contributor guidance says external consumers should treat the shipped CLI/MCP binary as the supported boundary, rather than importing internal TypeScript symbols.

The MCP surface includes:

- Tasks: `task_create`, `task_list`, `task_search`, `task_edit`, `task_view`, `task_archive`, and `task_complete`.
- Milestones: `milestone_list`, `milestone_add`, `milestone_rename`, `milestone_remove`, and `milestone_archive`.
- Documents: `document_list`, `document_view`, `document_create`, `document_update`, and `document_search`.
- Definition of Done: `definition_of_done_defaults_get` and `definition_of_done_defaults_upsert`.
- Workflow guidance: `get_backlog_instructions`, plus workflow resources for overview, task creation, execution, and finalization.

The documented lifecycle is explicit: find or create the task, review scope and dependencies, set it In Progress and assign it, research the current code, record a plan, execute, verify objective acceptance criteria and DoD items, write a final summary, and set the task Done. Backlog.md specifically discourages creating follow-up tasks automatically at finalization and distinguishes archive from completion.

Sources: <https://github.com/MrLesk/Backlog.md>, <https://github.com/MrLesk/Backlog.md/blob/main/MANIFESTO.md>, <https://github.com/MrLesk/Backlog.md/tree/main/src/mcp>, and <https://github.com/MrLesk/Backlog.md/blob/main/AGENTS.md>. Provenance: **direct page retrieval**.

## Affected Users

| Role | Responsibility | Skill level |
|---|---|---|
| Jcode coding user | Drives implementation from an agent session while keeping work attached to a durable task | Mixed |
| Backlog.md maintainer | Owns Markdown task records, lifecycle rules, and project configuration | Advanced |
| Jcode integration maintainer | Preserves MCP process scope, session identity, and safe mutation boundaries | Advanced |
| Swarm coordinator | Maps dependencies and worker progress without creating a second task system | Advanced |

## Local Jcode context

Jcode already supports external stdio MCP servers through global and project-local configuration. It proxies discovered MCP tools into the normal tool registry and supports dynamic reload. The project-local configuration boundary is `.jcode/mcp.json`, which is appropriate for a repository-bound Backlog.md server.

Backlog.md is stateful and project-scoped. Jcode's shared MCP pool can launch a shared server without the active session's project directory, while the non-shared path launches with the session directory. Therefore a Backlog.md entry should default to `shared: false` unless it is deliberately pinned to one repository with `--cwd` or `BACKLOG_CWD`.

Jcode currently initializes MCP clients with default, empty client capabilities and consumes tools, but does not expose a general client path for MCP roots discovery or resources/prompts retrieval. Backlog.md's `get_backlog_instructions` tool is consequently more useful to Jcode today than its workflow resources. This is a generic MCP capability gap, not a reason to duplicate Backlog.md's implementation.

Relevant local seams:

- `crates/jcode-base/src/mcp/protocol.rs` — config, stdio transport, initialization, and tool calls.
- `crates/jcode-base/src/mcp/manager.rs` and `crates/jcode-base/src/mcp/pool.rs` — project-scoped versus shared process lifetime.
- `crates/jcode-app-core/src/tool/mod.rs` — native tool registry and MCP proxy registration.
- `crates/jcode-app-core/src/tool/mcp.rs` — MCP management and reload actions.
- `AGENTS.md` — global and project-local MCP configuration contract.

Jcode's workspace guidance also favors external integrations before embedded implementations. Provenance: **local source inspection**.

## Current Workarounds

1. Add a project-local MCP entry and use the raw `mcp__backlog__*` proxy tools.
2. Run `backlog` or `npx backlog.md` manually from a terminal.
3. Re-read task files or board state when a session loses task context.
4. Keep task planning and completion notes in Jcode while separately updating Backlog.md.

## Adjacent Problems

- A shared Backlog.md process can bind to the wrong repository.
- Direct Markdown edits can bypass Backlog.md validation and lifecycle rules.
- Ambiguous task matching can update the wrong task, so attach and start operations must fail closed.
- A native Jcode lifecycle adapter can become a second source of truth if it caches task state instead of querying Backlog.md.
- Network-backed package installation during an agent action is surprising and should require explicit setup.

## User Voices

- Backlog.md's manifesto makes the CLI and Markdown workflow canonical, with MCP as an optional adapter.
- Backlog.md's contributor guidance explicitly warns external consumers not to import internal TypeScript symbols.
- Jcode's repository guidance favors external integrations before embedded replacements.
