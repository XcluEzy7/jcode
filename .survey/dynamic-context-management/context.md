# Context: Dynamic Context Management for Jcode

## Workflow Context
Jcode keeps canonical `Session.messages` and a compacted view state. Before a provider request, `Agent::messages_for_provider` delegates to `CompactionManager`, which can insert a summary and pass an active suffix. The manager currently uses a soft 80% threshold and a hard 95% threshold from `jcode-compaction-core`; provider-reported usage can override estimates.

Tool results are persisted with a 512 KiB history cap. The current system can compact and restore compacted history in the UI, but it does not yet build a separate non-destructive outbound projection that removes superseded or disposable tool output while retaining exact raw content for recall.

The requested workflow adds a policy layer before the provider call:
1. Measure effective context use from observed provider tokens and local estimate.
2. Classify usage into configured zones.
3. At a safe boundary, prepare or apply the smallest reversible action.
4. Preserve canonical history and tool-call/result integrity.
5. Let the agent or user recover precise historical material through a bounded recall tool.

Sources: Jcode `crates/jcode-base/src/compaction.rs`, `crates/jcode-app-core/src/agent.rs`, `crates/jcode-base/src/session.rs`, and `crates/jcode-session-types/src/lib.rs`. Provenance: **direct page retrieval**.

## Affected Users
| Role | Responsibility | Skill Level |
|------|----------------|-------------|
| Interactive Jcode user | Sustains long coding or research sessions without sudden overflow compaction | Mixed |
| Power user | Tunes zones, protected tools, and model behavior for a workflow | Advanced |
| Agent/provider maintainer | Preserves message ordering, cache semantics, native compaction, replay, and remote protocol behavior | Advanced |
| Tool author | Marks or produces outputs that are safe to supersede or recall | Advanced |

## Current Workarounds
1. Let the fixed compaction policy summarize only after a high context threshold.
2. Manually invoke `/compact` when a session becomes unwieldy.
3. Re-read files or rerun tools when old output is no longer in the active context.
4. Use external plugins such as pi-vcc or DCP in other agent environments.
5. Preserve large tool output in the session even when only the newest read or result is useful.

## Adjacent Problems
- Prompt-cache invalidation can make an otherwise token-saving transformation slower or more expensive.
- Native provider compaction, especially OpenAI encrypted compaction content, has stricter replay and ordering constraints.
- Removing a tool result without its tool call can create invalid conversation structure.
- A model-generated summary can omit a precise detail, so recall must access canonical originals.
- Byte limits for images and attachments are distinct from token pressure.

## User Voices
- "Dynamically the jcode agent will compact." — feature request in this session.
- "It has to be configurable meaning a TUI widget to edit the zones." — feature request in this session.
- "Consider a way for the agent to shake old tool call output that is not needed." — feature request in this session.
- pi-vcc documents deterministic compaction with a `vcc_recall` path over raw session history. Source: <https://github.com/sting8k/pi-vcc>. Provenance: **direct page retrieval**.
- Chroma reports that context degradation is model- and task-dependent rather than proving one universal cutoff. Source: <https://www.trychroma.com/research/context-rot>. Provenance: **direct page retrieval**.
