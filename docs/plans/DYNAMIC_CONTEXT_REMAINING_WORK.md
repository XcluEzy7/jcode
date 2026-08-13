# Plan: Dynamic Context — Remaining Work

> Status: Slices 1-3, 5 implemented and shipped. Slices 4, 6, 7, 8, 9 remain.
> This doc covers only what is NOT complete.
>
> Companion: [`DYNAMIC_CONTEXT_CONTROLLER_PLAN.md`](DYNAMIC_CONTEXT_CONTROLLER_PLAN.md)
> (full plan including completed slices).

## What's done

| Slice | Feature | Status |
|-------|---------|--------|
| 1 | Zone policy + config validation | ✅ Shipped |
| 2 | Context Health UI + `/context zones` | ✅ Shipped |
| 3 | Dynamic compaction trigger at 60% | ✅ Shipped |
| 5 | `context_recall` tool + `/context recall` | ✅ Shipped (archive expansion deferred) |

Additional shipped work (not in original slices):
- Dynamic is now the global default (`CompactionMode::Dynamic`)
- Zone-aware widget colors (bar matches zone bands)
- Summary output cap (4096-token generation + 10%-of-budget post-apply guard)
- `CompactionEvent` zone_before/zone_after/action_kind metadata + protocol
- `context_recall` pagination (offset/limit) + term-frequency ranking

## What's NOT done

| Slice | Feature | Depends on | Risk |
|-------|---------|------------|------|
| 4 | Raw-output archive contract | Retention/privacy design | High |
| 6 | Non-destructive ContextProjection | Slice 5 ✅, provider capability matrix | High |
| 7 | Safe automatic pruning (superseded reads, dedup) | Slice 6 | Medium |
| 8 | Manual/rescue shake | Slices 5 ✅ + 6 | Medium |
| 9 | Rollout telemetry + dogfood | All prior | Low |

---

## Slice 4: Raw-output archive contract

**Problem**: Jcode caps tool output at 512KB before persistence
(`cap_tool_output_for_history`, `agent/tools.rs:5`). Content above that is
truncated. `context_recall` can only return what's in `Session.messages`, so
projected-away content that was also capped is unrecoverable.

**Decision needed**: Before enabling projection on capped output, define a
session-private archive that captures pre-cap content.

### Design options

**Option A: Archive only projected content**
- Capture tool output before capping only when a projection candidate is
  selected
- Smaller storage, but can't recover content retroactively after first cap
- Simplest to implement

**Option B: Archive all eligible tool output (selected)**
- Capture every tool result above a size threshold before capping
- Full recovery promise, but storage cost on every session
- Requires quota and retention policy
- **Cleanup script**: automatic session archive cleanup when sessions are deleted
- **Automatic .gitignore**: ensure archive directory is never tracked in git

**Option C: No archive, limit projection to intact content**
- Only project content that is NOT truncated by the 512KB cap
- Check `output.chars().count() <= MAX_TOOL_OUTPUT_CHARS_FOR_HISTORY` before
  selecting as a projection candidate
- No new storage, but large outputs can't be projected

**Recommendation**: Option C for V1 (safest, no storage). Option A later when
recall of capped content is needed.

### Acceptance criteria

- [ ] Existing session history behavior is unchanged when archival is disabled
- [ ] An eligible archived output remains exact after the normal history cap
- [ ] Deleting a session removes its archive
- [ ] Projection refuses to elide data whose archive reference is unavailable

---

## Slice 6: Non-destructive ContextProjection

**Problem**: All compaction in jcode mutates the active message list. There is
no per-request, non-destructive layer that replaces specific tool results with
placeholders before sending to the provider. Session history is the live
context, not a projection of it.

DCP (opencode-dynamic-context-pruning) and oh-my-pi both use non-destructive
projection: the canonical history stays intact, and a provider-only view
substitutes placeholders for pruned content.

### Architecture

```mermaid
flowchart LR
    H[Canonical Session.messages] --> A[Agent::messages_for_provider]
    P[ContextProjection] --> A
    A --> Q[Provider payload with placeholders]
    H --> R[context_recall tool]
    P -->|placeholder| R
```

A `ContextProjection` is an immutable map from canonical message/tool IDs to
decisions: `Keep`, `Placeholder { reason, recall_ref, saved_tokens }`, or
`SummaryReference`.

### Design options

**Option A: DCP-style LLM-callable compress tool**
- Register a `compress` tool the model can invoke during a turn
- Model picks what to compress based on task state and context pressure
- Compress replaces closed/stale content with high-fidelity summaries
- Supports `range` mode (compress spans) and `message` mode (surgical)
- Model-driven, more flexible but less predictable
- Requires nudge system: inject reminders when context exceeds thresholds
- Per-model context limit overrides (8K model vs 200K model)

**Option B: Deterministic real-time pruning (oh-my-pi style)**
- Before each API call, scan messages for:
  - Superseded reads (file re-read → prune old result)
  - Duplicate tool calls (same tool + same args → keep newest)
  - Errored tool inputs after N turns (purge input, keep error message)
- Replace pruned content with `[Output truncated - N tokens. Recall: context_recall { ref: "tool:<id>" }]`
- Fully deterministic, no model judgment needed
- Non-destructive: canonical history unchanged, only provider payload differs
- Cache-aware: skip pruning results in warm provider prefix

**Option C: Both (selected)**
- Deterministic pruning as baseline (Option B)
- LLM-callable compress tool on top (Option A)
- Model can do surgical compression for content deterministic rules miss
- Nudge system informs model when context is high
- Per-model context limits: different thresholds for different models

### Per-model context limit overrides

DCP supports `modelMaxLimits` per provider/model. Jcode should too, since an
8K context model needs to compact at 50% while a 200K model can wait until 80%.

```toml
[compaction.dynamic]
prepare_at = 0.40
compact_at = 0.60
rescue_at = 0.80

# Per-model overrides (future)
[[compaction.dynamic.model_overrides]]
model = "openai/gpt-5.4"
compact_at = 0.70

[[compaction.dynamic.model_overrides]]
model = "synthetic/hf:moonshotai/Kimi-K3"
compact_at = 0.50
```

### Provider capability gate

Start only with Jcode-owned text conversation paths. Exclude:
- OpenAI native encrypted compaction
- Provider-specific reasoning-signature flows
- Providers that don't support arbitrary placeholder text

### Acceptance criteria

- [ ] Canonical session history and UI history unchanged after a projected request
- [ ] Every placeholder contains action reason and recall reference
- [ ] Projection never splits a tool-use/result pair
- [ ] Projected payload is serializable for supported providers, excluded for unsupported
- [ ] Cache reset behavior is explicitly asserted
- [ ] Per-model context limits work when configured

---

## Slice 7: Safe automatic pruning

**Depends on**: Slice 6 (projection engine)

**Problem**: Old tool results waste context. A file read 50 turns ago that was
re-read 5 turns ago still occupies tokens. Duplicate tool calls (same `grep`
with same args) stack up. Errored tool inputs persist long after they're useful.

### Prune candidates (ordered by confidence)

| Candidate | Automatic? | Rule | Source |
|-----------|-----------|------|--------|
| Superseded `read` result | Yes | Newer selector-free read of same path supersedes old read | oh-my-pi `pruning.ts` |
| Exact duplicate tool call | Yes | Same tool name + canonicalized input, newest result wins | DCP deduplication |
| Errored tool input after N turns | Yes | Purge input content, keep error message, default N=4 | DCP `purgeErrors` |
| Explicitly low-value output | Later | Tool metadata opts in (e.g. grep with 0 matches) | oh-my-pi `useless` flag |
| Old ordinary tool output | No | Only in opt-in policy after cache metrics pass | - |
| Error result | No | Preserve (contains diagnostics) | - |
| Tool input or user message | Never | Protected | - |

### Guards

Every candidate is skipped when any of:
- Inside the protected recent tail (default: last 40K tokens)
- Previous compaction already covers it
- Expected savings below minimum floor (default: 20K tokens for age-based, 0 for superseded)
- It is a protected tool (skill, write, edit, task, etc.)
- It is in a warm provider prefix whose invalidation costs more than the saved context
- The content was truncated by the 512KB history cap and no archive exists (Slice 4)

### Cache-aware pruning (from oh-my-pi)

- `cacheWarmSuffixTokens` guard: a tool result whose all-message suffix exceeds
  the warm-cache window sits in the already-sent cached prefix. Mutating it
  forces a cache rewrite (expensive). Skip it; let compaction/shake reclaim it.
- `idleFlushMs`: when context has been idle >30min (cache is cold), flush all
  superseded/useless results at once.

### Acceptance criteria

- [ ] Newer base-file read supersedes older selector and whole-file read
- [ ] No protected tool or output in the recent tail is projected away
- [ ] Pruning fewer than minimum savings has no effect
- [ ] Warm-prefix guard defers an otherwise valid candidate
- [ ] Duplicate detection does not conflate inputs that differ in meaningful fields
- [ ] Error purge removes input but preserves the error message
- [ ] All skips are counted and explainable in the action log

---

## Slice 8: Manual/rescue shake

**Depends on**: Slices 5 ✅ + 6

**Problem**: When context is critically full and background compaction hasn't
finished, the only option is hard compaction (drops old messages entirely).
Shake provides a gentler alternative: surgically replace large fenced code
blocks and XML spans in old tool results with placeholders.

### Design (from oh-my-pi `shake.ts`)

Three configs:

| Config | protectTokens | minSavings | protectedTools | Use case |
|--------|--------------|------------|-----------------|----------|
| DEFAULT (auto) | 16,000 | 4,000 | skill, skill-read, artifact-recovery | Automatic, conservative |
| AGGRESSIVE (manual) | 4,000 | 0 | skill, skill-read | User-invoked `/context shake` |
| RESCUE | 0 | 0 | skill, skill-read, artifact-recovery | Dead-end recovery at 95%+ |

### Block scanner

Port `scanTextForBlockRanges` from oh-my-pi to Rust:
- Detect complete fenced code blocks (` ``` ` ... ` ``` `)
- Detect top-level XML element spans (lowercase tags only, conservative)
- Ignore unterminated or ambiguous regions
- Merge overlapping ranges (outermost span wins)
- Minimum token threshold for eligibility (default: 400 tokens)

### Application

- Apply substitutions in descending source offset order (so earlier offsets stay valid)
- Replace with: `[Content elided: <label>, ~N tokens saved. Recall: context_recall { ref: "tool:<id>" }]`
- Route through ContextProjection (non-destructive)
- `/context shake` shows dry-run preview with candidate count and savings estimate
- `Apply` confirmation required for manual mode
- Rescue mode applies automatically at 95%+ when hard compaction would otherwise fire

### Acceptance criteria

- [ ] Unterminated fences/XML are not selected
- [ ] Every elided region has a resolving recall reference or is refused
- [ ] Rescue behavior never applies to tool-call inputs, artifacts, or protected tools
- [ ] Preview and apply use the same candidate selection result
- [ ] `/context shake` dry-run shows candidates before applying

---

## Slice 9: Rollout and telemetry

**Depends on**: All prior slices

### Per-model context limits

Different models have different context windows. A 60% threshold that works
for a 200K-token model is catastrophic for an 8K-token model.

```toml
[compaction.dynamic]
# Global defaults
prepare_at = 0.40
compact_at = 0.60
rescue_at = 0.80

# Per-model overrides (future config)
[compaction.dynamic.overrides]
"openai/gpt-5.4" = { compact_at = 0.70 }
"synthetic/hf:moonshotai/Kimi-K3" = { compact_at = 0.50 }
```

### Telemetry

Measure per compaction/pruning action:
- Zone before and after
- Action kind and trigger reason
- Effective, observed, and estimated token counts
- Projected results, estimated tokens saved, recall references created
- Candidates skipped (by protection, cache guard, low savings, native guard, tool-pair guard)
- Duration and whether a provider cache/session reset occurred
- Model and provider identity (for per-model threshold tuning)

### Dogfood criteria

- [ ] No provider/replay regression in targeted integration tests
- [ ] Long coding sessions (2+ hours) stay useful without manual intervention
- [ ] Tool-heavy sessions (50+ tool calls) don't waste context on stale reads
- [ ] Small-context models (8K) compact early enough to avoid hard compaction
- [ ] Large-context models (200K) don't compact too aggressively
- [ ] Cache hit rate with pruning > 85% (DCP benchmark)
- [ ] Recall is used and returns correct content

---

## Implementation priority

```mermaid
flowchart LR
    C[Slice 4: Archive gate\nOption C: no archive, limit to intact content] --> F
    F[Slice 6: ContextProjection\nOption C: deterministic + compress tool] --> G
    G[Slice 7: Automatic pruning\nsuperseded reads, dedup, error purge] --> H
    H[Slice 8: Shake\nmanual + rescue] --> I
    I[Slice 9: Telemetry + per-model limits + dogfood]
```

### Recommended order

1. **Slice 6 (projection)**: Start with Option C (deterministic + compress).
   This is the foundation — without non-destructive projection, pruning and
   shake can't work safely.

2. **Slice 7 (pruning)**: Superseded reads + dedup + error purge. Immediate
   token savings in tool-heavy sessions. Deterministic, no model judgment.

3. **Slice 8 (shake)**: Manual `/context shake` first, then rescue mode.
   Lower priority but valuable for dead-end recovery.

4. **Slice 9 (telemetry)**: Per-model limits + dogfood measurements. Needed
   before declaring projection stable for all providers.

5. **Slice 4 (archive)**: Option B (archive all eligible tool output) with
   cleanup script and automatic .gitignore update. Needed for full recovery
   promise with projection.

---

## Evidence sources

- DCP: <https://github.com/Opencode-DCP/opencode-dynamic-context-pruning>
- pi-vcc: <https://github.com/sting8k/pi-vcc>
- Oh My Pi shake: <https://github.com/can1357/oh-my-pi/blob/main/packages/agent/src/compaction/shake.ts>
- Oh My Pi pruning: <https://github.com/can1357/oh-my-pi/blob/main/packages/agent/src/compaction/pruning.ts>
- Chroma Context Rot research: <https://www.trychroma.com/research/context-rot>
- Spec: [`docs/specs/20261308_feat_context_spec.md`](../specs/20261308_feat_context_spec.md)
