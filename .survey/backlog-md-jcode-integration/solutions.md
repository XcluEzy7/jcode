# Solution Landscape: Backlog.md Integration for Jcode

## Solution List

| Option | Approach | Strengths | Weaknesses | Recommendation |
|---|---|---|---|---|
| Project-local MCP preset | Add `backlog mcp start` to `.jcode/mcp.json` with `shared: false` | Smallest change, uses supported upstream surface, immediately exposes task/milestone/document/DoD tools | Raw tool workflow is verbose; requires the `backlog` binary | Ship first |
| Jcode setup command | `jcode backlog setup` or an integration preset detects install/init state, writes or validates project-local MCP config, reloads the server, and reports readiness | Makes the supported path discoverable and repeatable; avoids hidden network installs | Needs CLI UX, config mutation, and setup verification | Ship first-class |
| Backlog lifecycle bridge | A skill or composite native tool implements attach, start, plan, sync, and finalize by composing Backlog MCP calls | Connects Jcode's agent loop to durable task state; prevents lifecycle drift; keeps Backlog.md as source of truth | Must handle ambiguity, failed verification, and partial updates carefully | Highest-value native feature |
| Task-aware session context | Attach an explicit Backlog task to the Jcode session and surface title, status, AC, DoD, dependencies, and modified files | Reduces repeated lookup and accidental work on the wrong task | Requires session metadata and refresh/invalidation rules | Follow lifecycle bridge |
| Swarm/dependency bridge | Map Backlog dependencies, ready tasks, and subtasks to Jcode swarm/DAG planning while keeping Backlog IDs as references | Enables backlog-driven parallel execution and durable worker notes | Dependency semantics and concurrent status writes need careful conflict rules | Phase two |
| Native side panel | Show task details, AC/DoD, plan, notes, dependencies, and lifecycle actions; link to the Backlog board/browser | Strong human review and approval experience | Duplicates UI surface and adds maintenance cost | Defer until workflow demand is proven |
| Generic MCP protocol upgrade | Add roots, resources, prompts, and server instructions support to Jcode's MCP client | Benefits Backlog.md and other integrations; consumes workflow resources directly | Broad protocol work with cross-server compatibility implications | Separate platform work |
| Direct Backlog.md library/file integration | Import internal TypeScript code or parse/write task Markdown from Jcode | Superficially tight integration | Unsupported upstream boundary, duplicated validation, source-of-truth drift, and upgrade fragility | Do not build |

## Categories

- **Supported protocol reuse:** project-local MCP preset and Jcode setup command.
- **Workflow ergonomics:** lifecycle bridge and task-aware session context.
- **Execution coordination:** swarm/dependency bridge.
- **Human surface:** native side panel and existing Backlog browser/TUI links.
- **Platform foundation:** generic MCP roots/resources/prompts support.
- **Rejected boundary:** direct TypeScript or Markdown-file integration.

## What People Actually Use

The supported upstream workflow is CLI-first: users create, inspect, update, and complete Markdown-backed tasks through Backlog.md. AI clients use the same behavior through MCP. The repeated value for Jcode is not another board, but reliable task identity, lifecycle transitions, acceptance criteria, DoD evidence, and a durable final summary attached to the coding session.

## Frequency Ranking

1. Project-local MCP setup with the correct repository scope.
2. Attach/view/search and start a specific task.
3. Record plans, notes, modified files, references, and verification evidence.
4. Guarded task finalization.
5. Task-aware Jcode context and Backlog-driven swarm execution.
6. Native side panel and broader MCP resource support.

## Key Gaps

- Raw MCP calls are available but verbose for the common attach/start/plan/finalize loop.
- Jcode does not currently consume Backlog.md's workflow resources or MCP roots generically.
- A shared server process can target the wrong repository unless the integration is non-shared or explicitly pinned.
- Backlog.md decisions do not have a dedicated MCP tool in the inspected surface.

## Contradictions

- A native Jcode wrapper can improve safety and ergonomics, but too much caching would create a second source of truth.
- Shared MCP processes reduce startup overhead, but repository-bound Backlog.md state requires project isolation.
- A full embedded board improves visibility, but duplicates an existing human UI and increases maintenance cost.
- `npx` is convenient for setup, but implicit network installation during an agent action is surprising.

## Recommended sequence

1. **MCP preset:** document and generate a project-local configuration like:

   ```json
   {
     "servers": {
       "backlog": {
         "command": "backlog",
         "args": ["mcp", "start"],
         "shared": false
       }
     }
   }
   ```

2. **Setup and readiness:** check whether the Backlog.md binary is installed and whether the repository is initialized. Provide explicit install guidance, write only project-local configuration, reload the MCP server, and verify that expected tools are available. Do not silently fall back to `npx -y backlog.md`.
3. **Lifecycle bridge:** implement explicit operations around an identified task:
   - `attach`: require an exact task ID or a user-confirmed selection.
   - `start`: view the task, check dependencies and eligibility, set In Progress, and assign the current actor.
   - `plan`: record a plan only after Jcode has researched the current code.
   - `sync`: append notes, references, modified files, and verification evidence without replacing unrelated task data.
   - `finalize`: verify objective evidence, update only proven AC/DoD, write a final summary, and set Done.
4. **Session context:** persist the attached task identity in session metadata and refresh task state after relevant tool calls or an explicit command.
5. **Swarm bridge:** use Backlog dependencies and `ready` filtering to seed a Jcode DAG. Keep Jcode responsible for execution and Backlog.md responsible for commitment and durable task records.

## Repeated design patterns

- Use Backlog.md's CLI/MCP contract, not internal modules.
- Keep Markdown and Backlog.md operations authoritative.
- Fail closed on ambiguous task identity.
- Separate planning, execution, and finalization.
- Require objective evidence before marking work Done.
- Do not auto-create follow-up work.
- Keep repository-bound server processes non-shared by default.

## Key Insight

The best “native” integration is a thin Jcode workflow layer over Backlog.md's supported MCP adapter. Jcode should add setup, task identity, session context, and lifecycle ergonomics, not another task database or Markdown parser.

Sources: <https://github.com/MrLesk/Backlog.md>, <https://github.com/MrLesk/Backlog.md/blob/main/MANIFESTO.md>, and local Jcode MCP/tool sources. Provenance: **direct page retrieval and local source inspection**.
