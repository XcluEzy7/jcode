Correctness gaps in the new Dynamic context work
a) Compaction summary output is unbounded — no max_tokens, no post-apply size guard.
generate_compaction_artifact (crates/jcode-base/src/compaction.rs:1717) calls provider.complete_simple(&prompt, ...) with no output cap, and the Provider trait's complete() (crates/jcode-provider-core/src/lib.rs:79) has no max_tokens parameter at all. On apply, check_and_apply_compaction_with (compaction.rs:1156) never checks summary_payload_char_count against the budget — it's only used for stats. Since build_compaction_prompt feeds the previous summary back in (jcode-compaction-core/src/lib.rs:154), summaries can grow on every merge, and a bloated summary is re-sent as the first message on every request. A pathological summary can defeat the compaction entirely. Fix: add max_tokens to the trait (or a bounded complete_simple variant), and reject/truncate on apply if the summary exceeds a budget fraction.

b) Context widget colors ignore the configured zone bands.
render_usage_pill / render_context_usage_line (crates/jcode-tui/src/tui/info_widget_usage.rs:343, 388) color by fixed left_pct <= 20/50 — i.e. red at 80%, amber at 50%. In Dynamic mode with 40/60/80 zones, the bar can show green at 55% while the label says "compact" (zone label comes from context_widget_label, info_widget.rs:2226). The plan's own acceptance criteria said "Recolor the existing context meter based on configured zone bands." The zone thresholds need to flow into the color logic.

c) CompactionEvent carries no zone/action metadata. (1/3)
CompactionEvent (jcode-compaction-core/src/lib.rs:98) has trigger/tokens/duration/counts but no zone-before/after or action kind. The plan called for "backward-compatible action metadata or a companion event" so remote TUIs can show why an action happened. Right now the trigger string is just "dynamic" — no zone transition info.

context_recall tool — the weakest link in the new feature
a) Full session load from disk on every call. Session::load (context_recall.rs:111) → load_from_path (session/persistence.rs:232) reads the whole snapshot and replays the journal, then converts all messages to Message (117–121) before selecting. This runs inside the agent turn — for a long session this is the slowest tool in the box. Meanwhile session_search already has a binary token-hash index with background warmup (spawn_recent_index_warmup, session_search.rs:142). Recall should reuse that machinery (or a per-session index) instead of a cold full load.

b) Substring search, no ranking, no pagination. to_lowercase().contains(query) (context_recall.rs:184) in chronological order, cut off by max_chars — the most relevant older turn can be truncated away by earlier noise. Add term-frequency/recency ranking, top-K turns, and an offset param.

c) Missing discoverability. No /context recall command and no post-compaction reminder mentioning the tool (both were listed as future UX in the plan — they're the natural next step). Also the tool is registered unconditionally in all 28 base tools (tool/mod.rs:273) with a static description; the plan's "advertise only when there is a recallable action" isn't implemented.

Architecture
 (2/3)
a) CompactionManager is a god-object. 1,832 lines, ~60 methods, five responsibilities: token accounting, four trigger policies, background task lifecycle, emergency hard-compact, persistence/stats. The Dynamic policy is inline in should_compact_with (compaction.rs:863). Extracting a pure DynamicContextPolicy (zone classification + action selection + cooldown) into jcode-compaction-core — as the plan's own architecture section describes — would make Slices 6/7 (projection, pruning) testable without the manager.

b) The Provider trait can't bound outputs (no max_tokens anywhere) — this blocks the summary cap above and any future internal completion that needs a budget.

Plan follow-through (already gated, worth sequencing)
Slice 4 — raw-output archive: cap_tool_output_for_history truncates at 512KB before persistence (agent/tools.rs:5), so recall can only ever return capped output. The archive contract is the gate for the real token savings.
Slices 6/7 — projection + pruning: the big win; needs the provider capability matrix + cache telemetry first.
