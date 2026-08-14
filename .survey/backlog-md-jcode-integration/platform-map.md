# Platform Map: Backlog.md and Jcode

This map normalizes the integration boundary. Backlog.md remains the external task system and Markdown source of truth. Jcode adds project setup, agent-session context, and orchestration ergonomics.

## Settings

- Backlog server command: `backlog mcp start`.
- Project binding: use the active session directory by default.
- Jcode process scope: `shared: false` for repository-bound Backlog.md servers.
- Explicit pinning: allow `--cwd` or `BACKLOG_CWD` only when the user intentionally selects one repository.

## Rules

- Use Backlog.md's CLI/MCP contract, not internal modules.
- Keep Markdown and Backlog.md operations authoritative.
- Fail closed on ambiguous task identity and unmet dependencies.
- Separate planning, execution, verification, and finalization.
- Never mark a task Done without objective evidence.
- Do not auto-create follow-up work.

## Hooks

| Lifecycle | Backlog.md signal | Jcode integration point |
|---|---|---|
| Setup | CLI installed and project initialized | Setup command and MCP readiness check |
| Attach | Exact task ID selected | Session task metadata |
| Start | Task becomes In Progress and assigned | Composite lifecycle action |
| Plan | Plan stored on task | Pre-edit workflow checkpoint |
| Execute | Notes, references, and modified files evolve | Session/tool event sync |
| Finalize | AC/DoD verified, summary written, task Done | Guarded finalization action |

## Capability map

| Capability | Backlog.md CLI | Backlog.md MCP | Jcode today | Proposed Jcode layer |
|---|---|---|---|---|
| Create/list/view/search/edit tasks | Supported | `task_create`, `task_list`, `task_search`, `task_view`, `task_edit` | Generic MCP proxy | Setup plus concise lifecycle wrappers |
| Complete/archive tasks | Supported | `task_complete`, `task_archive` | Generic MCP proxy | Finalization guardrails and explicit action names |
| Dependencies, subtasks, AC, DoD | Supported | Task create/edit/view fields | Generic MCP proxy | Task context and validation evidence mapping |
| Milestones | Supported | Milestone tools | Generic MCP proxy | Optional session filters and swarm grouping |
| Documents | Supported | Document tools | Generic MCP proxy | Link relevant docs during planning/finalization |
| Workflow instructions | CLI instructions and help | `get_backlog_instructions` plus resources | Tool calls only; resources/prompts are not generally consumed | Call instruction tool during setup or add generic MCP resource support |
| Decisions | CLI surface exists | No dedicated decision MCP tools found | No native mapping | Prefer upstream MCP contribution before a Jcode workaround |
| Board/browser | CLI/TUI/browser | Not the primary MCP surface | Existing terminal/browser tools | Open the existing Backlog UI; do not embed initially |
| Project discovery | CLI process cwd / explicit `--cwd` | MCP server cwd / `BACKLOG_CWD` | MCP config and session project directory | Default `shared: false`; expose explicit pinning when needed |
| Parallel execution | Backlog dependencies and ready tasks | Task list filters | Jcode swarm/DAG | Phase-two dependency and worker-status bridge |

## Lifecycle rules

| Stage | Backlog.md contract | Jcode behavior |
|---|---|---|
| Attach | Identity must be unambiguous | Require exact ID or confirmation; never guess |
| Start | Inspect task and dependencies, then set In Progress and assign | Composite action with a dry-run/read-only preview where useful |
| Plan | Research current code and record an implementation plan | Store plan through Backlog MCP before edits when the change is material |
| Execute | Keep notes and scope changes visible | Link Jcode session, modified files, references, and worker context |
| Verify | Check only proven AC/DoD and provide objective evidence | Require verification evidence before finalize |
| Finalize | Write summary and set Done; archive is not completion | Use a guarded finalization action; never create follow-ups automatically |

## Platform Gaps

1. Advertise and consume MCP roots so project-bound servers can discover the active workspace consistently.
2. Consume MCP server instructions, resources, and prompts when available.
3. Preserve server-provided instruction metadata in the Jcode tool/session context.

These are reusable MCP client capabilities. They should not be implemented as Backlog.md-specific exceptions.

## Success criteria

- A new repository can enable Backlog.md without manually editing multiple config files.
- The server process always targets the intended repository.
- An agent can attach, start, plan, update, verify, and finalize one task without raw Markdown edits.
- Ambiguous task identity and unmet dependencies block mutation.
- Backlog.md remains the authoritative record and its CLI/MCP upgrades do not require Jcode internals to change.

Sources: <https://github.com/MrLesk/Backlog.md>, <https://github.com/MrLesk/Backlog.md/tree/main/src/mcp>, and local Jcode MCP/tool sources. Provenance: **direct page retrieval and local source inspection**.
