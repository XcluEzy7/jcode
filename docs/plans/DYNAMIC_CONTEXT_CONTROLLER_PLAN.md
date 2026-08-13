# Plan: Built-in Dynamic Context Controller

> Status: V2 in progress. Dynamic mode is now the global default
> (`CompactionMode::Dynamic`). Dynamic-zone scheduling, TUI controls, and
> bounded canonical-history recall are live. Outbound projection,
> deterministic tool-result pruning, and manual shake remain planned
> follow-up work.
>
> Companion docs: [`DYNAMIC_CONTEXT.md`](../DYNAMIC_CONTEXT.md) (user-facing reference).
> Companion research: [`.survey/dynamic-context-management/`](../../.survey/dynamic-context-management/).

## Planning horizon

- **Packet:** feature slice
- **Domain:** developer workflow and TUI
- **Confidence:** medium. The V1 scheduling and recall seams are covered by
  focused tests. Provider-cache behavior, native-compaction compatibility, and
  any output projection need real-session measurements before Dynamic becomes
  the global default or pruning is enabled.

## Decision summary

Build this into Jcode as a **Dynamic Context Controller** rather than embedding pi-vcc or asking the model to decide when to compact.

1. **Default policy inside Dynamic mode:** `prepare = 40%`, `compact = 60%`, `rescue = 80%` of the effective context budget.
2. **Shipped default:** Dynamic mode is the global default
   (`CompactionMode::Dynamic`). Its default compact trigger is **60%**.
   Users can switch to `reactive`, `proactive`, or `semantic` via
   `/compact mode <mode>` or `config.toml`.
3. **Canonical session history remains immutable.** V1 reuses Jcode's existing
   summary projection and adds bounded recall of preserved non-private canonical
   evidence. Recovering tool output beyond Jcode's existing history cap requires
   a separately designed archive before it can be promised.
4. **The controller is deterministic.** It chooses an action at a safe boundary. The agent must not be instructed to call a `vcc` tool to manage its own context.
5. **Recall is model-callable and exact.** Add `context_recall` as the Jcode-native tool name. A `vcc_recall` compatibility alias can be considered later, but it should not drive the controller.
6. **Automatic pruning starts conservative.** Superseded reads, duplicate calls, and explicitly low-value old outputs are candidates. Manual or rescue-only shake comes later, after recall and projection invariants are proven.

The 60% trigger is a product policy, not a claim that every LLM becomes unreliable at exactly 60%. Chroma's Context Rot research supports a model- and task-dependent degradation risk, not a universal cliff.

## Goal

Make long Jcode sessions remain useful before an overflow by reducing active provider context safely, visibly, and reversibly. Users must be able to configure the zone thresholds in the TUI, inspect why an action happened, and recover any elided **preserved** output without rerunning work. Full pre-cap tool-output recovery is gated on an explicit archive design.

## Current reality that can be reused

| Existing surface | Verified role | Reuse in this feature |
|---|---|---|
| `jcode-compaction-core` | Defines current 80% soft and 95% hard compaction constants, safe tool-pair cutoffs, and compaction summary structures | Extract zone policy into a configurable policy layer while retaining safe cutoff behavior |
| `CompactionManager` in `jcode-base` | Tracks effective token use from estimate and observed provider usage, active suffix, compaction state, background work, and summaries | Own dynamic zone evaluation and compact scheduling |
| `Agent::messages_for_provider` | Central request construction path before provider submission | Materialize a non-destructive outbound context projection at the last safe point |
| `Session.messages` | Canonical persisted source history | Back V1 recall for preserved content and prevent automatic destructive pruning |
| `StoredCompactionState` | Persists existing compacted view state and native OpenAI content | Keep separate from new projection metadata in the first implementation |
| `/compact` and TUI context widget | Existing manual action and live context display | Add `/context` controls and turn the display into a zone-aware Context Health widget |
| Config cache and reload generation | Config edits reload without a process restart | Apply persisted zone edits through a single atomic config-write path |
| Protocol `ServerEvent::Compaction` | Carries current compaction metrics to local and remote TUI clients | Add backward-compatible action metadata or a companion event |
| Existing hooks | Observe session and tool lifecycle, with external fail-open behavior | Emit optional observation events after a controller action. Do not use hooks as the core decision maker |

Primary local sources: `crates/jcode-compaction-core/src/lib.rs`, `crates/jcode-base/src/compaction.rs`, `crates/jcode-app-core/src/agent.rs`, `crates/jcode-base/src/session.rs`, `crates/jcode-session-types/src/lib.rs`, `crates/jcode-config-types/src/lib.rs`, `crates/jcode-protocol/src/wire.rs`, and `crates/jcode-tui/src/tui/info_widget*.rs`.

## Product contract and invariants

### Always true

- Automatic reduction never deletes or rewrites `Session.messages`.
- Jcode's existing tool-history cap remains visible in recalled output. Do not describe recall as raw-output recovery until a session-private archive stores the pre-cap original.
- A tool-use and its result remain structurally paired in every provider payload.
- User messages, tool inputs, error outputs, edits, writes, patches, plans, skills, todos, swarm state, and artifact-recovery outputs are protected by default.
- Existing compaction events remain visible. V2 projection placeholders must
  name the action, estimated tokens saved, and stable recall reference so
  nothing vanishes silently.
- The controller uses `max(estimated tokens, observed provider tokens)` as the effective pressure signal, then handles request-byte pressure separately.
- Projection changes reset or avoid unsafe provider cache/session state according to existing cache and native-compaction contracts.
- Restored sessions retain the existing suppression behavior that prevents immediate compaction before a new user message.
- V1 uses the normal per-registry compaction manager construction. An explicit
  per-subagent Dynamic policy is deferred until its cache and cost behavior is
  measured.

### Never do automatically in version 1

- Prune a user message.
- Prune a tool call without its result.
- Alter OpenAI native encrypted compaction content.
- Prune a warm prefix merely because it saves tokens.
- Cross session or cross lineage recall by default.
- Ask the model to decide whether, what, or when to compact.

## Context zones and actions

| Zone | Default range | User-visible state | Controller action |
|---|---:|---|---|
| Healthy | 0% to <40% | Green, `Healthy` | Observe only |
| Prepare | 40% to <60% | Amber, `Preparing` | Precompute candidates and show the configured compact trigger. Do not mutate projection |
| Compact | 60% to <80% | Orange, `Compacting` | At the next safe request boundary, enqueue or apply the smallest compatible compaction action |
| Rescue | 80% to <100% | Red, `Rescue` | Use existing fit/recovery and hard-compaction compatibility paths when the next request needs them. Projection remains separately capability-gated |
| Overflow | Provider rejects or request cannot fit | Red, `Recovered` or `Blocked` | Preserve existing context-limit recovery, image/request-byte handling, and user-visible failure reporting |

`compact_at = 60%` is deliberately separate from `rescue_at = 80%`. That supplies room for a background operation to finish before the existing emergency behavior is required.

The three values are a new Dynamic-mode policy and display vocabulary. They must not silently redefine existing `proactive_floor`, the current 80% compaction threshold, warning thresholds, tool-output guards, or the 95% critical threshold. Slice 1 includes an explicit migration map that makes the old and new meanings visible in config help and status output.

## Configuration surface

V1 uses Jcode's existing configuration serialization and reload patterns rather
than introducing a second settings subsystem.

```toml
[compaction]
# Dynamic is the global default. It compacts at configurable context-health
# zones (prepare 40% / compact 60% / rescue 80%). Switch to "reactive" for the
# legacy single-threshold behavior.
mode = "dynamic"

[compaction.dynamic]
prepare_at = 0.40
compact_at = 0.60
rescue_at = 0.80
```

`keep_tail_tokens`, `min_prune_savings_tokens`, protected-tool/file lists, and
an `apply_to_subagents` switch are V2 projection/pruning settings. They are
intentionally not accepted by V1 because V1 does not prune tool output.

Validation rules:

- `0 < prepare_at < compact_at < rescue_at < 1`.
- Future token minima must be positive and bounded against the active context
  budget.
- Future user-message protection and tool-pair protection cannot be disabled by
  normal TUI editing.
- Model-specific overrides, if added, are resolved from the same normalized provider/model identity used for context-window overrides.
- Invalid values preserve the last active config and return a field-specific error in the TUI.

### TUI Context Health widget

V1 adds a live zone label to the existing Context widget and makes the zone
settings editable with slash commands:

```text
/compact mode dynamic
/context zones
/context zones 40% 60% 80%
/context zones default
```

The local TUI updates the live manager and persisted default atomically from
the user's perspective. A remote client sends the same request to the shared
server, which is authoritative for both active-session and persisted settings.

A future modal or focused panel should include:

- a live bar labeled `Healthy`, `Prepare`, `Compact`, or `Rescue` using effective provider usage when available;
- editable percentage fields for prepare, compact, and rescue thresholds;
- editable protected-tail and minimum-savings values;
- read-only observed tokens, estimated tokens, budget, active messages, current summary size, cache status, and next scheduled action;
- global config versus session-preview scope, with model-specific overrides deferred until a stable global flow exists;
- `Apply`, `Save`, `Reset`, and `Cancel` actions. `Cancel` makes no change.

It must not rewrite `config.toml` ad hoc from the renderer. Existing `/config edit` remains available as the expert escape hatch.

## Architecture

```mermaid
flowchart LR
    H[Canonical Session.messages\nraw history] --> M[CompactionManager\neffective token accounting]
    M --> P[Dynamic Context Policy\nzone + safe action selection]
    P -->|none / prepare| A[Agent::messages_for_provider]
    P -->|compact| C[Existing summary or deterministic brief]
    P -->|projection candidates| X[ContextProjection]
    C --> A
    X --> A
    A --> Q[Provider payload]
    H --> R[context_recall tool]
    X --> E[Event / Context Health widget]
    P --> E
```

### 1. Server-owned dynamic policy

Keep the policy in a dependency-light core type and invoke it from the server-side compaction/request boundary. `CompactionManager` continues to track compaction state and summaries. It must not become an owner of session messages, TUI state, or provider-specific payloads.

Add `Dynamic` as a compaction mode, or a config-gated policy adjacent to the existing mode enum. The policy receives the effective token count, context budget, recent turn boundaries, provider capability flags, and cache conditions. It returns an explicit action enum such as:

```rust
// Proposal, not existing code.
enum ContextAction {
    Observe,
    Prepare,
    StartBackgroundCompaction,
    ApplyProjection,
    RescueCompact,
    Defer { reason: ContextDeferReason },
}
```

This makes every action measurable and testable without relying on a prompt.

### 2. Deterministic brief and existing summary compatibility

pi-vcc demonstrates a structured algorithmic brief built from session facts. Jcode already has robust provider and fallback summary generation. Do not replace that machinery wholesale.

Implement in two layers:

1. **V1:** Dynamic mode schedules the existing `CompactionManager` background compaction at the zone trigger. It reports the zone and reason separately from current reactive/proactive reasons.
2. **V2:** Add a deterministic `ContextBrief` sidecar with bounded sections: Session Goal, Files and Changes, Commits, Outstanding Context, User Preferences, and a short recent-transcript bridge. It is derived only from identifiable session records. It supplements or validates the normal summary path and can be used as the fallback where a model summary is unavailable.

A deterministic brief must state unknowns explicitly rather than inventing semantic facts. It never replaces raw history as the recall source.

### 3. Non-destructive `ContextProjection`

Construct a provider-only `ContextProjection` after the existing compaction summary and before provider serialization. It references canonical message IDs and tool-use IDs rather than copying an independent transcript. It is a server-owned artifact, never a TUI-managed transcript.

A projected placeholder resembles:

```text
[Context output elided: superseded file read, about 3,420 tokens saved.
Recall: context_recall { ref: "tool:<tool_use_id>" }]
```

The initial projection state is recomputed deterministically for every request. Do not persist pruning masks in V1. This keeps session migration, replay, and config-change semantics simple because the canonical history remains the source of truth. Persist only additive audit telemetry if it survives session reload. Do not enable a candidate whose original content is already irretrievably truncated by history capping until the archive contract below exists.

### 4. Exact `context_recall`

Add a stable built-in tool registered at agent/session initialization, not late in a turn, to avoid tool-list cache churn. It is a bounded model tool result, not an unbounded system injection.

V1 parameters:

```text
query?: string
start?: integer
end?: integer
max_chars?: integer
```

Behavior:

- Searches the current session's canonical history by bounded lexical query or
  selects a zero-based message range.
- Returns only non-private persisted text and tool results, omitting reasoning,
  images, native OpenAI compaction state, and tool-call inputs.
- Limits response size so recall itself does not recreate the context pressure
  it solved. A recall response participates in ordinary provider context
  accounting.
- Defaults to the active lineage. Cross-lineage or cross-session search is a future opt-in with explicit privacy and persistence design.

Do not make compacting a tool. The controller runs automatically. A direct
`/context recall` command and a post-compaction system reminder are future UX
improvements:

```text
Context was compacted or projected at 61% of the configured budget.
Preserved canonical history remains available through context_recall.
```

### 4a. Raw-output archive gate

Current Jcode tool-history capping can mutate output before it becomes session history. That means `Session.messages` is sufficient for V1 recall of preserved content, but not for a pi-vcc-style promise to recover every original tool result.

Before enabling projection or shake for output that may be capped, define a session-private archive:

- Capture eligible pre-cap tool output before history capping.
- Persist a session-owned reference containing a content hash, byte length, content kind, tool-use ID, and access scope.
- Keep canonical history as the main transcript and store only archive references there or in additive session sidecar state.
- Apply the normal session retention, privacy, encryption, deletion, and export contracts. Do not silently create a global cross-session corpus.
- Make archive availability explicit in placeholders and recall output.

This is a design gate, not a request to add an unbounded second transcript store. If the archive contract is deferred, all automatic projection candidates must be limited to content known to be intact in canonical history.

### 5. Deterministic prune candidates

Start only with candidates that have a narrow, explainable proof:

| Candidate | Automatic in V1? | Rule |
|---|---:|---|
| Superseded `read` result | Yes, after verification | A newer selector-free read of the same normalized path supersedes an older path or selector read |
| Exact duplicate tool call/result | Yes, after verification | Same protected-safe tool name and canonicalized input, newest result wins |
| Explicitly low-value successful output | Later | Tool metadata must opt in. Do not infer from natural language in V1 |
| Old ordinary tool output | No | Consider only in a later opt-in policy after cache metrics and recall behavior pass |
| Error result | No | Preserve by default because it often contains diagnostics |
| Tool input or user message | Never | Protected |

Candidates are skipped when any of these apply: the output is inside the protected recent tail, previous compaction already covers it, expected savings are below the configured floor, it is a protected tool/file/artifact, or it is in a warm provider prefix whose invalidation costs more than the saved context.

### 6. Manual/rescue `shake`

Model this after Oh My Pi's conservative mechanics, not as a generic auto-delete:

- `manual` protects a smaller recent tail and requires no minimum savings only when the user explicitly invokes it.
- `rescue` may scan older tool result text for complete large fenced code blocks or well-formed top-level XML spans.
- Ignore unterminated or ambiguous regions.
- Replace from end to start so offsets stay valid.
- Store only projection placeholders and raw references, never destructive text edits.
- Never target tool-call blocks.

Do not enable automatic partial-block shake until manual/rescue use has enough test and dogfood evidence.

### 7. Events, hooks, and telemetry

Introduce a typed internal event and an additive protocol representation with fields such as:

- zone before and after;
- action kind and trigger reason;
- effective, observed, and estimated token counts;
- projected results, estimated tokens saved, and recall references created;
- candidates skipped by protection, cache guard, low savings, native provider guard, or tool-pair guard;
- duration and whether a provider cache/session reset occurred.

Existing `ServerEvent::Compaction` can gain optional fields, or a new `ContextAction` event can prevent overloading its meaning. Use server events for local and remote TUI parity.

Add optional observe-only hook events after action completion, with a small structured payload. External shell hooks must not determine the policy or mutate the projection because their failure and timing behavior are outside Jcode's correctness boundary.

## Work slices

| Slice | Outcome | Owner role | Dependencies | Ready? |
|---|---|---|---|---|
| 1. Data and policy foundation | Configurable zones and Dynamic mode policy evaluator | Core Rust | Existing compaction accounting | Implemented |
| 2. Diagnostics and Context Health UI | Zone-aware context widget and local/remote `/context zones` edits | TUI and protocol | Slice 1, atomic config writer | Implemented |
| 3. Dynamic compaction trigger | Existing background compaction activates at configured 60% policy point | Core and agent | Slices 1 and 2 | Implemented |
| 4. Raw-output archive contract | Decide and test how pre-cap output is retained, scoped, exported, and deleted | Session and security | Retention/privacy design | No, explicit design gate |
| 5. Exact recall | Stable `context_recall` tool over bounded non-private canonical history | Agent and session | Stable message/tool refs, tool registration | Implemented, archive expansion deferred |
| 6. Projection engine | Provider-only placeholders and audited candidate selection | Core, agent, provider | Slice 5, cache capability review | No, native-provider design gate |
| 7. Safe automatic pruning | Superseded-read and duplicate-call rules with cache/recency guards | Core and tools | Slice 6, metadata normalization | No, needs evaluation harness |
| 8. Manual/rescue shake | Conservative partial-output projection with recall refs | Core and TUI | Slices 5 and 6 | No, needs UX and parser tests |
| 9. Rollout and default decision | Beta telemetry, dogfood, docs, and default-mode decision | Maintainer | All prior slices | No |

## Slice details

### 1. Data and policy foundation

**Inputs required**

- A single source for effective token pressure from current `CompactionManager` accounting.
- A capability representation for provider/native compaction and cache behavior.

**Implementation**

- Add a validated dynamic settings structure below existing compaction config.
- Add a pure zone classifier and action selector in `jcode-compaction-core` or the smallest dependency-free layer already used by compaction.
- Keep current `Reactive`, `Proactive`, and `Semantic` behavior byte-for-byte compatible when Dynamic is not selected.
- Emit debug/status values without performing projection.

**Acceptance criteria**

- [ ] Every boundary behaves correctly at 0%, 40%, 60%, 80%, 95%, and a provider context-limit error.
- [ ] Invalid ordering and invalid numeric values fail configuration validation without replacing the active config.
- [ ] Observed usage takes precedence over a lower estimate.
- [ ] Existing reactive/proactive/semantic tests remain unchanged and passing.

**Risk**

Token estimates are imperfect. The test oracle must distinguish observed usage, estimated usage, and provider request-byte limits.

### 2. Diagnostics and Context Health UI

**Inputs required**

- Slice 1 policy result and current effective usage.
- A config-write API that preserves comments/independent concurrent changes as far as current config conventions allow.

**Implementation**

- Recolor the existing context meter based on configured zone bands instead of fixed display thresholds.
- Add `/context` status and configuration modal/panel with staged edit state.
- Add remote request/event handling so remote TUI mirrors local behavior.
- Use existing config reload listeners and change reports for success/failure feedback.

**Acceptance criteria**

- [ ] UI shows current zone and the next automatic action.
- [ ] Editing values validates constraints before writing.
- [ ] Cancel is side-effect free.
- [ ] A valid save reloads configuration and updates the active widget without restart.
- [ ] Local and remote TUI snapshots match for each zone.

**Risk**

No current general modal config writer was confirmed. Build a small focused configuration transaction rather than a broad settings framework.

### 3. Dynamic compaction trigger

**Implementation**

- Thread the policy decision through `ensure_context_fits` and its background-compaction path.
- Start existing background compaction at `compact_at` when Dynamic mode is active and the safe cooldown/turn rules permit it.
- Use current hard compaction and recovery only in Rescue/Overflow paths.
- Reset provider cache/session only through existing compaction reset paths.

**Acceptance criteria**

- [ ] A simulated 61% session triggers exactly one background dynamic compaction at a safe boundary.
- [ ] A 79% session does not use rescue behavior.
- [ ] A 81% session does use the existing fit/recovery path when the request cannot fit.
- [ ] A restored session does not compact until a new user message.
- [ ] OpenAI native compaction replay/fallback tests remain passing.

### 5. Exact recall

**Implementation**

- Build a bounded index/view over `Session.messages` with stable stored-message and tool-use references.
- Register `context_recall` with the initial tool registry, including a strict response-size limit.
- Implement `/context recall` for direct user access.
- Include a tool help sentence in compaction/projection reminders.

**Acceptance criteria**

- [ ] A reference returned from a projection resolves to byte-identical original persisted content, subject only to the existing history cap notice.
- [ ] Search is session-scoped by default and pagination limits payload size.
- [ ] The tool is available after reload without a late tool-list mutation.
- [ ] Tool calls and results remain valid after a recall round trip.

### 4. Raw-output archive contract

**Implementation and design work**

- Decide whether archival is all tool output, only configured eligible outputs, or only outputs selected for projection.
- Specify lifecycle ownership, quota, encryption/at-rest policy, session deletion, export, and recovery semantics before storing full pre-cap content.
- Add a small session-scoped manifest with stable references and integrity hashes. Never scan it globally by default.
- Test archive failure handling. A failed archive write must leave an output unprunable rather than silently make it unrecoverable.

**Acceptance criteria**

- [ ] Existing session history behavior is unchanged when archival is disabled.
- [ ] An eligible archived output remains exact after the normal history cap would have truncated it.
- [ ] Deleting a session removes or makes unreachable its archive according to the documented retention contract.
- [ ] Projection refuses to elide data whose archive reference is unavailable or corrupt.

### 6. Projection engine

**Implementation**

- Define an immutable `ContextProjection` output that maps canonical message/tool identifiers to `Keep`, `Placeholder`, or `SummaryReference` decisions.
- Materialize it in `Agent::messages_for_provider` after standard compaction but before provider serialization.
- Add an explicit provider capability gate. Start only with Jcode-owned text conversation paths, not native encrypted compaction or provider-specific reasoning-signature flows.
- Record a typed action event and invalidate cache only when the payload actually changes.

**Acceptance criteria**

- [ ] Canonical session history and normal UI history are byte-for-byte unchanged after a projected request.
- [ ] Every placeholder contains an action reason and recall reference.
- [ ] Projection never splits a tool-use/result pair.
- [ ] Projected payload is serializable for supported providers and excluded for unsupported native paths.
- [ ] Cache reset behavior is explicitly asserted.

### 7. Safe automatic pruning

**Implementation**

- Normalize read path and selector keys for proven supersession.
- Canonicalize safe tool inputs for duplicate detection.
- Enforce recent-tail, protected-tool, protected-file, minimum-savings, previous-summary, tool-pair, and cache-suffix guards.
- Emit candidate and skip counters so a lack of savings is explainable.

**Acceptance criteria**

- [ ] Newer base-file read supersedes older selector and whole-file read only when path/selector semantics prove it.
- [ ] No protected tool or output in the recent tail is projected away.
- [ ] Pruning fewer than the minimum savings has no effect.
- [ ] Warm-prefix guard defers an otherwise valid candidate.
- [ ] Duplicate detection does not conflate inputs that differ only in semantically meaningful fields.

### 8. Manual/rescue shake

**Implementation**

- Add `/context shake` with a dry-run preview, candidate count, savings estimate, and `Apply` confirmation.
- Parse only complete fenced blocks and unambiguous lowercase top-level XML from eligible old tool results.
- Apply substitutions in descending source offsets to protect rendering correctness.
- Route all removals through `ContextProjection`, retaining exact recall references.

**Acceptance criteria**

- [ ] Unterminated fences/XML are not selected.
- [ ] A manual shake is visible in the Context Health action log and every elided region has a resolving recall reference or is refused.
- [ ] Rescue behavior never applies to tool-call inputs, artifacts, or protected tools.
- [ ] Preview and apply use the same candidate selection result.

### 9. Rollout and default decision

**Implementation**

- Add opt-in documentation, metrics, and a debug action log.
- Dogfood against long coding, tool-heavy, image-containing, OpenAI-native, and remote TUI sessions.
- Measure compaction timing, saved tokens, recall use, context-limit recoveries, cache resets, provider failures, and user reversals.

**Acceptance criteria**

- [ ] No provider/replay regression in targeted integration tests.
- [ ] Measurements identify whether dynamic 60% compaction reduces recoveries without unacceptable cache cost.
- [ ] Default-mode change has an explicit evidence-based decision record.

## Sequencing

```mermaid
flowchart LR
    A[Policy + config validation] --> B[Diagnostics + Context Health UI]
    A --> C[Dynamic trigger using existing compaction]
    B --> D[Raw-output archive contract]
    B --> E[Exact context_recall]
    C --> P[Provider capability matrix]
    D --> E
    E --> F[Non-destructive projection]
    P --> F
    F --> G[Superseded/duplicate pruning]
    G --> H[Manual/rescue shake]
    H --> I[Dogfood + default decision]
```

Slices 1, 2, and 3 can be developed in parallel after configuration design is agreed. Projection must wait for recall and provider capability work. The archive gate applies only to candidates whose canonical content is capped. Automatic shake must not precede projection and recall.

## Verification strategy

### Unit and property tests

- Zone thresholds, cooldowns, observed-versus-estimated input, and rescue decisions.
- Config deserialization, validation, reload, model override selection, and invalid-edit rollback.
- Tool-pair preservation, protected content, canonical history immutability, and stable recall refs.
- Supersession/duplicate rules including selector path edge cases.
- Fenced/XML parser conservatism and descending-offset substitution.
- Placeholder token accounting and no-op behavior below the savings floor.

### Integration tests

- `Agent::messages_for_provider` with a 61% Dynamic session emits one scheduled compaction action and correct protocol event.
- A projected tool result remains visible in canonical/session history and is retrieved exactly by `context_recall` when preserved or archived.
- Restart/replay reconstitutes the same projection decision from canonical history.
- Native OpenAI compaction, reasoned/tool calls, image payloads, and provider context-limit recovery retain their existing behavior.
- Remote server event and TUI reload tests prove local and remote zone displays agree.

### End-user acceptance path

1. Start a disposable Jcode session with Dynamic mode selected.
2. Feed enough deterministic fixture/tool output to reach 61% of the model budget.
3. Observe the Context Health widget transition to Compact and one background compact action.
4. Confirm the conversation continues and the action log reports saved tokens/recall availability.
5. Invoke `context_recall` with the displayed ref and verify the exact preserved or archived output page returns.
6. Configure a higher threshold in the TUI, save, and observe that the next action uses the reloaded policy.
7. Repeat on a remote TUI session and a native compaction provider path.

A custom harness is useful, but this real Jcode session flow is the acceptance gate before changing defaults.

## Blockers and deliberate deferrals

| Bucket | Item | Next action |
|---|---|---|
| missing-design | Exact config editing transaction and modal state ownership | Design during Slice 2 using existing config-file/change-report APIs |
| external-dependency | Provider cache semantics and native encrypted compaction behavior | Build a provider capability matrix and test before enabling projection |
| missing-data | Whether 60% improves quality/cost for Jcode's supported models | Dogfood and collect controller telemetry before defaulting it on |
| missing-design | Session-private pre-cap tool-output archive | Decide retention and privacy contract before promising raw-output recall |
| missing-scope | Cross-session/cross-lineage recall privacy contract | Defer from V1 |
| missing-design | General user-controlled destructive transcript mutation | Do not add it. Keep projection-only in V1 |
| cross-team-handoff | Tool metadata for explicit low-value outputs | Start with proven read/duplicate rules, then define opt-in metadata later |

## Non-goals

- Vendoring or invoking the pi-vcc, DCP, or Oh My Pi runtime.
- Claiming 60% is a universal model-quality cutoff.
- Replacing all existing compaction modes immediately.
- Model-authored selection of pruning targets in V1.
- Hiding actions from the user or making raw content irrecoverable.

## Decisions still needed before projection implementation

1. Which provider capabilities are safe for `ContextProjection` in the first release, and which must remain summary-only?
2. Does the archive keep every eligible tool output or only data selected for projection? The latter reduces storage but cannot recover pre-cap output after the fact.
3. Is `context_recall` available in all sessions from the start, or only when Dynamic mode is enabled? The initial recommendation is always register it, but advertise it only when there is a recallable action.
4. Which identity is the primary recall key: stored message ID, tool-use ID, or a composite reference with a content hash and byte range? The recommendation is a human-readable stable ref backed by message/tool IDs plus an integrity hash.
5. What cache telemetry can determine whether projection is an economic win for each provider/model pair?

## Recommended next move

Approve **Slices 1 through 3 as the first tracer bullet**: introduce a disabled-by-default Dynamic policy with 40/60/80 zone diagnostics, the Context Health widget, config validation/reload, and an existing-engine background compaction trigger at 60%. This delivers the requested configurable dynamic behavior without risking projection, provider cache, or recall correctness. Then implement `context_recall` and use it to gate pruning work.

## Evidence sources

- pi-vcc: <https://github.com/sting8k/pi-vcc>
- pi-context-zone: <https://github.com/arpagon/pi-context-zone>
- OpenCode Dynamic Context Pruning: <https://github.com/Opencode-DCP/opencode-dynamic-context-pruning>
- Oh My Pi shake: <https://github.com/can1357/oh-my-pi/blob/main/packages/agent/src/compaction/shake.ts>
- Oh My Pi pruning: <https://github.com/can1357/oh-my-pi/blob/main/packages/agent/src/compaction/pruning.ts>
- Chroma Context Rot research: <https://www.trychroma.com/research/context-rot>
- Source evidence is recorded in [the companion survey](../../.survey/dynamic-context-management/).
