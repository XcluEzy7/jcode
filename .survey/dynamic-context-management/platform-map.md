# Platform Map: Dynamic Context Management for Jcode

This is a portability normalization map, not a claim that the feature should depend on any vendor CLI. Jcode is the implementation target. Direct first-party research into current Claude, Codex, and Gemini runtime internals was outside the bounded scan. Provenance for the external plugin implementations and Jcode seams: **direct page retrieval**.

## Settings
| Concern | Claude | Codex | Gemini | Common Layer |
|---------|--------|-------|--------|--------------|
| Context capacity | Provider/model specific, not assumed here | Provider/model specific, not assumed here | Provider/model specific, not assumed here | Jcode derives budget from provider context window plus configured model override |
| Zone policy | Not used as an implementation dependency | Not used as an implementation dependency | Not used as an implementation dependency | `healthy < prepare < compact < rescue`, validated as percentages of effective budget |
| Protected content | Not used as an implementation dependency | Not used as an implementation dependency | Not used as an implementation dependency | Protected tool names, file patterns, user-message policy, recency tail, provider-native exclusions |
| Recall | Not used as an implementation dependency | Not used as an implementation dependency | Not used as an implementation dependency | Stable message/tool references into Jcode canonical session history |

## Rules
| Concern | Claude / OMC | Codex / OMX | Gemini / OHMG | Common Layer |
|---------|---------------|-------------|---------------|--------------|
| Transcript integrity | No host-specific dependency proposed | No host-specific dependency proposed | No host-specific dependency proposed | Never delete canonical Jcode history for automatic pruning |
| Tool pairing | No host-specific dependency proposed | No host-specific dependency proposed | No host-specific dependency proposed | Preserve tool-use/result order and never prune tool-call blocks independently |
| Cache safety | No host-specific dependency proposed | No host-specific dependency proposed | No host-specific dependency proposed | Avoid automatic transformation of warm prefixes unless an explicit compaction rebuild is already required |
| Compact trigger | No host-specific dependency proposed | No host-specific dependency proposed | No host-specific dependency proposed | Initial Dynamic mode policy: compact at 60%, rescue at 80%, but keep the current mode default until dogfood evidence supports changing it |

## Hooks
| Lifecycle | Claude | Codex | Gemini | Common Layer |
|-----------|--------|-------|--------|--------------|
| Before provider request | Not used as an implementation dependency | Not used as an implementation dependency | Not used as an implementation dependency | `Agent::messages_for_provider` materializes the Jcode projection |
| Context action applied | Not used as an implementation dependency | Not used as an implementation dependency | Not used as an implementation dependency | Jcode protocol event and optional observe-only hook payload |
| Tool completion | Not used as an implementation dependency | Not used as an implementation dependency | Not used as an implementation dependency | Jcode post-tool metadata can identify deterministic prune candidates but cannot be the source of token truth |
| User control | Not used as an implementation dependency | Not used as an implementation dependency | Not used as an implementation dependency | Context Health TUI overlay plus `/context` controls and atomic config update path |

## Platform Gaps
1. The dynamic policy must tolerate provider differences in reported usage and cache behavior.
2. OpenAI-native compaction state needs an explicit compatibility gate before arbitrary outbound projection changes.
3. Existing Jcode shell hooks are suitable for observation, not deterministic core control, because hook execution is external and fail-open.
4. A tool definition added dynamically can disturb prompt-cache stability, so `context_recall` must be registered predictably at session initialization.
5. Subagents require a separate policy and should remain excluded by default in the initial rollout.
