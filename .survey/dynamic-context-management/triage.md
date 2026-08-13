# Triage
- Problem: Long-running Jcode sessions increasingly carry stale tool output and old reasoning in the provider payload. Existing compaction begins at an 80% threshold, while there is no built-in, reversible way to project away irrelevant tool output or recall it precisely.
- Audience: Jcode users who run long coding, research, swarm, and tool-heavy sessions, plus maintainers who need safe provider, replay, and TUI behavior.
- Why now: The requested feature combines a dynamic context-zone policy, a configurable TUI control surface, deterministic compaction, raw-history recall, and conservative "shake" pruning. Existing external implementations demonstrate pieces of the workflow, and Jcode already has a compaction manager, canonical session history, and a context widget to reuse.

## Bounded research question
What built-in Jcode design can reduce active provider context early and safely, while retaining exact raw history, preserving tool-pair and provider invariants, exposing configurable zones, and enabling audited recall?

## Scope
- In scope: pi-vcc, pi-context-zone, OpenCode DCP, Oh My Pi pruning/shake, Jcode compaction, persistence, provider construction, events, hooks, and TUI configuration surfaces.
- Out of scope: adopting an external runtime dependency, destructive transcript rewriting, cross-session recall by default, or asserting that a universal context-quality threshold is scientifically established.

## Evidence contract
Primary repositories, their source files, the Chroma Context Rot report, and the local Jcode source tree were examined. Provenance: **direct page retrieval**.
