 still does a full Session::load per call (spec wanted session_search index reuse); no post-compaction reminder about the tool; Provider::complete still lacks a native max_tokens parameter (architecture note).

Validation:
cargo test --profile selfdev -p jcode-base --lib -- compaction (46 passed); -p jcode-app-core --lib -- context_recall (8 passed); -p jcode-tui --lib -- usage_pill (4 passed) and context_usage_line (3 passed); -p jcode-protocol --lib -- compaction (4 passed). Full diff of 7 commits read against docs/specs/20261308_feat_context_spec.md.

This happens when the user presses the up key and trys to see the last user message they sent

---
plan the implementation to adapt this 1:1 but for jcode, we need to plan out replacements for all "cursor" specific utilities,tools,cloud, and etc https://github.com/cursor/plugins/tree/main/pstack. use this tool to show me the plan artifact using
