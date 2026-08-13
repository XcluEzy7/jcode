# Dynamic Context

Jcode's default compaction mode. It keeps long sessions useful by summarizing
old context at configurable health zones instead of waiting for a single
fixed overflow threshold.

## How it works

Dynamic mode divides your context window into four health zones based on
the fraction of the context budget currently in use:

| Zone | Default | What happens |
|------|---------|-------------|
| **Healthy** | below 40% | Context is fine. No action. |
| **Prepare** | 40% | Context is filling up. Shown in the info widget as a heads-up. |
| **Compact** | 60% | Jcode starts a background summary of older messages. The summary replaces those messages in future API calls, freeing context. |
| **Rescue** | 80% | Context is near capacity. The info widget shows an urgent warning. The existing 95% hard-compact guard still applies as a last resort. |

The zones are advisory thresholds, not hard cliffs. The **compact** zone
triggers background summarization; the **rescue** zone is display-only for
now (future work may add automatic recovery policies). The 95% critical
threshold remains the authoritative hard-compaction guard across all modes.

## Configuration

### config.toml

```toml
[compaction]
mode = "dynamic"   # default

[compaction.dynamic]
prepare_at = 0.40   # show prepare zone at 40%
compact_at = 0.60    # start background compaction at 60%
rescue_at   = 0.80   # show rescue zone at 80%
```

Thresholds must satisfy `0 < prepare_at < compact_at < rescue_at < 1`.
You can use decimals (0.4) or percentages (40%).

### Runtime commands

| Command | Effect |
|---------|--------|
| `/compact mode` | Show current compaction mode. |
| `/compact mode dynamic` | Switch to Dynamic mode for this session. |
| `/compact mode reactive` | Switch to Reactive mode (single 80% threshold). |
| `/context zones` | Show current zones and mode. |
| `/context zones 40% 60% 80%` | Set custom zones for this session and save as global default. |
| `/context zones default` | Reset zones to 40% / 60% / 80%. |
| `/context` | Show context health, current zone, and compaction stats. |

Zone changes apply immediately to the live session and persist to the
global config. If the config save fails, the in-memory change is rolled back.

## Other compaction modes

| Mode | Behavior |
|------|----------|
| **Reactive** | Compacts at a fixed 80% threshold. The previous default. |
| **Proactive** | Compacts early based on predicted token growth rate (EWMA). |
| **Semantic** | Compacts based on topic shifts and relevance scoring. |
| **Dynamic** | Compacts at configurable context-health zones. **Default.** |

All modes share the same background summarization engine and the 95%
hard-compaction guard. The difference is when they decide to trigger.

## Info widget

When Dynamic mode is active, the info widget shows the current context
health zone (`healthy`, `prepare`, `compact`, or `rescue`) alongside
compaction stats. Run `/context` for a detailed breakdown including
estimated tokens, observed tokens, usage percentage, and the configured
zone boundaries.

## Design notes

- **Canonical history is immutable.** Compaction summarizes old messages
  for API calls but never deletes them from session history. The
  `context_recall` tool can recover preserved content.
- **Background summarization.** Compaction runs in a background task.
  The session continues working while the summary is generated, then
  applies it when ready.
- **Safe tool-pair cutoff.** Compaction never splits a tool call from
  its result, preventing malformed API payloads.
- **Provider compatibility.** Dynamic mode uses Jcode's built-in
  compaction. Providers with native compaction (e.g. OpenAI encrypted
  content) are handled separately.

See `docs/plans/DYNAMIC_CONTEXT_CONTROLLER_PLAN.md` for the full design
document and future work.
