# Triage

- Problem: Integrate Backlog.md into Jcode without duplicating its Markdown storage, task lifecycle, or unsupported internal TypeScript API.
- Audience: Jcode users who manage coding work from an agent session, Backlog.md users who want durable task records, and maintainers who need a safe project-scoped integration boundary.
- Why now: Backlog.md already ships a stable CLI and stdio MCP adapter. Jcode has dynamic MCP loading, native tools, session context, and swarm orchestration, but needs a project-aware bridge that respects Backlog.md's local workspace semantics.

## Bounded research question

What should Jcode build on top of Backlog.md's supported CLI/MCP surface to make task-aware agent work reliable, while keeping Backlog.md's Markdown files as the source of truth?

## Scope

- **In scope:** Backlog.md's shipped CLI, MCP tools/resources, task lifecycle, milestones, documents, Definition of Done, workflow guidance, Jcode's MCP configuration and process scope, task-aware session context, and future swarm/UI adapters.
- **Out of scope:** Importing Backlog.md's internal TypeScript modules, directly mutating its Markdown files, embedding a replacement Kanban board, or silently installing packages from the network during a tool call.

## Evidence contract

The Backlog.md repository README, manifesto, MCP implementation and package metadata were inspected alongside the local Jcode MCP, tool registry, session, and workspace configuration code. Provenance: **direct page retrieval and local source inspection**.
