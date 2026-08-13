# Solution Landscape: Dynamic Context Management for Jcode

## Solution List
| Name | Approach | Strengths | Weaknesses | Notes |
|------|----------|-----------|------------|-------|
| pi-vcc | Deterministic structured compaction plus `vcc_recall` over raw session history | Fast, no summarizer model required, structured session brief, exact recall | Environment-specific and needs reliable session-file access | Keeps a recent tail and can replace default compaction behavior |
| pi-context-zone | Visual Smart/Warm/Dumb context bands | Makes capacity visible and actionable | Does not compact, prune, or recall | Fixed 40% and 70% display bands |
| OpenCode DCP | Outbound context transform with reversible model-summary blocks and deterministic strategies | Preserves raw history, supports decompression, protected tools/files, nested summaries | More stateful and model-summary-dependent; prompt-cache churn is a concern | Range/message compression, deduplication, and error-input purge |
| Oh My Pi pruning | Deterministic output pruning with recency and cache guards | Safe candidates such as superseded reads, low-value results, and a large recent-tail protection | Requires original retention for true reversibility | Avoids tiny savings and warm-prefix cache disruption |
| Oh My Pi shake | Conservative manual/rescue removal of old tool output and large fenced/XML regions | Surgical, visible placeholders, configurable safety levels | Mechanical pruning is lossy unless originals remain recallable | Never touches tool-call blocks and ignores ambiguous/unterminated structure |
| Current Jcode | Summary-based compaction with reactive, proactive, and semantic modes | Mature compaction state, history expansion, provider fallback, usage accounting | Fixed policy threshold and no separate outbound pruning projection/recall tool | Strong foundation rather than a complete dynamic-context controller |

Sources: <https://github.com/sting8k/pi-vcc>, <https://github.com/arpagon/pi-context-zone>, <https://github.com/Opencode-DCP/opencode-dynamic-context-pruning>, <https://github.com/can1357/oh-my-pi/blob/main/packages/agent/src/compaction/pruning.ts>, <https://github.com/can1357/oh-my-pi/blob/main/packages/agent/src/compaction/shake.ts>, and local Jcode code. Provenance: **direct page retrieval**.

## Categories
- **Observability only:** pi-context-zone.
- **Deterministic context reduction:** pi-vcc and Oh My Pi pruning/shake.
- **Reversible semantic compression:** DCP range/message blocks.
- **Built-in summary compaction:** current Jcode.

## What People Actually Use
The implementations converge on four repeated ideas:
1. Keep a protected recent tail.
2. Preserve raw originals or exact reversible references.
3. Use explicit placeholders instead of silent deletion.
4. Protect high-risk data such as user messages, tool inputs, skills, todos, edits, plans, and artifacts.

DCP adds model-produced summaries and decompression. Oh My Pi emphasizes cache-aware suffix pruning. pi-vcc emphasizes an algorithmic brief with raw-session recall.

## Frequency Ranking
1. Summary compaction with a recent-tail policy.
2. Non-destructive or reversible history access.
3. Protected tools/files and user-message safeguards.
4. Superseded-read or duplicate-tool-output pruning.
5. Manual/rescue surgical pruning for unusually large historical output.

## Key Gaps
- No external solution proves that 60% is a universal quality cliff across models.
- Most implementations are specific to their host's transcript format and tool lifecycle.
- Prompt-cache economics are often treated as a secondary concern despite changing the practical cost of pruning.
- Mechanical shake without a recall store is destructive.
- Jcode needs provider-aware behavior for native compaction and reasoning/tool-pair preservation.

## Contradictions
- Reducing tokens can improve room for reasoning but can worsen cached-prefix reuse.
- Model summaries improve semantic continuity but can lose exact facts.
- A highly protected context is safer but may save too little to matter.
- A fixed threshold is simple but cannot account for model-specific context windows, task types, or observed token drift.

## Key Insight
Jcode should combine the safest shared pattern: **canonical history stays immutable, an outbound projection is selectively reduced, every transformation is visible and recallable, and compaction policy is driven by configurable zones rather than a single fixed threshold.** Start with deterministic and reversible mechanisms before model-controlled compression.
