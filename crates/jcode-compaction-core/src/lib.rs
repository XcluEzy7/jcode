#![allow(
    clippy::collapsible_if,
    clippy::collapsible_match,
    clippy::map_entry,
    clippy::unnecessary_sort_by
)]
use jcode_message_types::{ContentBlock, Message, Role};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// Default token budget (200k tokens - matches Claude's actual context limit)
pub const DEFAULT_TOKEN_BUDGET: usize = 200_000;

/// Trigger compaction at this percentage of budget
pub const COMPACTION_THRESHOLD: f32 = 0.80;

/// If context is above this threshold when compaction starts, do a synchronous
/// hard-compact (drop old messages) so the API call doesn't fail.
pub const CRITICAL_THRESHOLD: f32 = 0.95;

/// Minimum threshold for manual compaction (can compact at any time above this)
pub const MANUAL_COMPACT_MIN_THRESHOLD: f32 = 0.10;

/// Keep this many recent turns verbatim (not summarized)
pub const RECENT_TURNS_TO_KEEP: usize = 10;

/// Absolute minimum turns to keep during emergency compaction
pub const MIN_TURNS_TO_KEEP: usize = 2;

/// Max chars for a single tool result during emergency truncation
pub const EMERGENCY_TOOL_RESULT_MAX_CHARS: usize = 4000;

/// Max chars to keep for an inline image payload during emergency recovery.
/// Images are usually base64 screenshots; at hard-threshold time the useful
/// state should be represented by nearby tool text/summary, not by replaying a
/// huge raw image in the recent tail.
pub const EMERGENCY_IMAGE_MAX_CHARS: usize = 1024;

/// Approximate maximum request body size (in base64 characters) we aim to keep
/// the transcript under when recovering from a provider "request too large" /
/// 413 payload error. Anthropic rejects requests whose serialized body exceeds
/// roughly 32 MB; this distinct failure mode is driven almost entirely by inline
/// base64 images, which the normal token-budget accounting deliberately
/// undercounts (see `IMAGE_TOKEN_COST`). We target a conservative budget well
/// under the hard provider cap so a single retry reliably fits.
pub const PAYLOAD_IMAGE_CHAR_BUDGET: usize = 12 * 1024 * 1024;

/// Approximate chars per token for estimation
pub const CHARS_PER_TOKEN: usize = 4;

/// Approximate token cost charged for a single inline image.
///
/// Image content blocks carry base64-encoded payloads that are often hundreds
/// of kilobytes. Counting that raw base64 length as message text (len / 4)
/// massively overestimates the real context cost: providers tokenize images by
/// resolution, not by transport-encoded byte length, and a typical screenshot
/// costs on the order of ~1-2k tokens regardless of base64 size. Using the raw
/// length caused the token estimate to balloon far above the real
/// provider-observed input, spuriously tripping the compaction threshold and
/// driving repeated back-to-back ("triple") compactions that could not bring
/// the estimate down because the images stayed in the recent kept turns.
///
/// We charge a flat, slightly conservative per-image token budget instead.
pub const IMAGE_TOKEN_COST: usize = 1_600;

/// Fixed token overhead for system prompt + tool definitions.
/// These are not counted in message content but do count toward the context limit.
/// Estimated conservatively: ~8k tokens for system prompt + ~10k for 50+ tools.
pub const SYSTEM_OVERHEAD_TOKENS: usize = 18_000;

/// Rolling window size for token history (proactive/semantic modes)
pub const TOKEN_HISTORY_WINDOW: usize = 20;

/// Maximum characters to embed per message (first N chars capture semantic content)
pub const EMBED_MAX_CHARS_PER_MSG: usize = 512;

/// Rolling window of per-turn embeddings used for topic-shift detection
pub const EMBEDDING_HISTORY_WINDOW: usize = 10;

/// Per-manager semantic embedding cache capacity.
pub const SEMANTIC_EMBED_CACHE_CAPACITY: usize = 256;

pub const SUMMARY_PROMPT: &str = r#"Summarize our conversation so you can continue this work later.

Write in natural language with these sections:
- **Context:** What we're working on and why (1-2 sentences)
- **What we did:** Key actions taken, files changed, problems solved
- **Current state:** What works, what's broken, what's next
- **User preferences:** Specific requirements or decisions they made

Be concise but preserve important details. You can search the full conversation later if you need exact error messages or code snippets."#;

/// A completed summary covering turns up to a certain point
#[derive(Debug, Clone)]
pub struct Summary {
    pub text: String,
    pub openai_encrypted_content: Option<String>,
    pub covers_up_to_turn: usize,
    pub original_turn_count: usize,
}

/// Event emitted when compaction is applied
#[derive(Debug, Clone)]
pub struct CompactionEvent {
    pub trigger: String,
    pub pre_tokens: Option<u64>,
    pub post_tokens: Option<u64>,
    pub tokens_saved: Option<u64>,
    pub duration_ms: Option<u64>,
    pub messages_dropped: Option<usize>,
    pub messages_compacted: Option<usize>,
    pub summary_chars: Option<usize>,
    pub active_messages: Option<usize>,
    /// Context-health zone before the action ran (Dynamic mode only).
    pub zone_before: Option<String>,
    /// Context-health zone after the action completed (Dynamic mode only).
    pub zone_after: Option<String>,
    /// Kind of compaction action: "background" for a background summary
    /// applied, "hard_compact" for a synchronous emergency drop.
    pub action_kind: Option<String>,
    /// [Slice 9] Number of projection candidates that were evaluated.
    pub projected_results: Option<usize>,
    /// [Slice 9] Estimated tokens saved by projection.
    pub projected_tokens_saved: Option<u64>,
    /// [Slice 9] Number of recall references created.
    pub recall_refs_created: Option<usize>,
    /// [Slice 9] Reasons candidates were skipped (empty if no pruning occurred).
    pub skip_reasons: Option<Vec<String>>,
}

/// What happened when ensure_context_fits was called
#[derive(Debug, Clone, PartialEq)]
pub enum CompactionAction {
    /// Nothing needed, context is fine.
    None,
    /// Background summarization started.
    BackgroundStarted { trigger: String },
    /// Emergency hard compact performed. Contains number of messages dropped.
    HardCompacted(usize),
}

/// Stats about compaction state
#[derive(Debug, Clone)]
pub struct CompactionStats {
    pub total_turns: usize,
    pub active_messages: usize,
    pub has_summary: bool,
    pub is_compacting: bool,
    pub token_estimate: usize,
    pub effective_tokens: usize,
    pub observed_input_tokens: Option<u64>,
    pub context_usage: f32,
}

/// [Slice 6] Decision for each message in the context projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectionDecision {
    /// Keep the message as-is in the projected context.
    Keep,
    /// Replace the message with a placeholder that references recalled history.
    Placeholder {
        /// Reason for projection (e.g., "protect_tail", "tool_pair", "prune").
        reason: String,
        /// Reference to recall the original message via context_recall tool.
        recall_ref: String,
        /// Estimated tokens saved by this projection.
        saved_tokens: usize,
    },
    /// Reference to a summary that replaces a range of messages.
    SummaryReference {
        /// Index of the summary message in the projected context.
        summary_index: usize,
        /// Number of original messages this summary replaces.
        spans_messages: usize,
        /// Estimated tokens saved by this summary reference.
        saved_tokens: usize,
    },
}

/// [Slice 6] Configuration for context projection behavior.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContextProjectionConfig {
    /// Number of tokens to protect at the tail of the context (never project).
    pub protect_tail_tokens: usize,
    /// Minimum token savings required to apply a projection (default: 64 tokens).
    pub min_prune_savings: usize,
    /// List of tool names that should be protected as pairs (tool use + result).
    pub protected_tools: Vec<String>,
    /// Number of tokens to reserve at the end for cache warming.
    pub cache_warm_suffix_tokens: usize,
    /// Idle flush timeout in milliseconds.
    pub idle_flush_ms: u64,
}

impl ContextProjectionConfig {
    /// Create a new ContextProjectionConfig with default values.
    pub fn new() -> Self {
        Self::default()
    }
}

/// [Slice 6] Result of context projection computation.
#[derive(Debug, Clone)]
pub struct ContextProjection {
    /// Original message indices mapped to their projection decisions.
    pub decisions: Vec<ProjectionDecision>,
    /// Generated summary text (if any SummaryReference decisions exist).
    pub summary_text: Option<String>,
    /// Estimated total tokens saved by this projection.
    pub estimated_tokens_saved: usize,
    /// Number of messages that were kept verbatim.
    pub messages_kept: usize,
    /// Number of messages that were replaced with placeholders.
    pub messages_projected: usize,
    /// Number of summary references created.
    pub summary_references: usize,
}

impl ContextProjection {
    /// Create an empty projection (all messages kept).
    pub fn empty(message_count: usize) -> Self {
        Self {
            decisions: vec![ProjectionDecision::Keep; message_count],
            summary_text: None,
            estimated_tokens_saved: 0,
            messages_kept: message_count,
            messages_projected: 0,
            summary_references: 0,
        }
    }

    /// [Slice 6] Compute a context projection without mutating the original messages.
    ///
    /// This implements the core projection algorithm that decides which messages
    /// to keep, which to replace with placeholders, and which to summarize.
    pub fn compute(
        messages: &[Message],
        config: &ContextProjectionConfig,
        compaction_state: &Option<Summary>,
    ) -> Self {
        if messages.is_empty() {
            return Self::empty(0);
        }

        // Start with all messages marked as Keep
        let mut decisions = vec![ProjectionDecision::Keep; messages.len()];
        let mut estimated_tokens_saved = 0;

        // [Slice 6 wired to Slice 7] Collect prune candidates and convert them
        // into Placeholder projection decisions. Prune candidates already apply
        // the protected-tail, cache-warm-suffix, protected-tool, and
        // minimum-savings guards.
        let candidates = collect_prune_candidates(messages, config, compaction_state);
        for candidate in &candidates {
            if candidate.message_index >= decisions.len() {
                continue;
            }
            decisions[candidate.message_index] = ProjectionDecision::Placeholder {
                reason: candidate.reason.clone(),
                recall_ref: candidate.recall_ref.clone(),
                saved_tokens: candidate.estimated_token_savings,
            };
            estimated_tokens_saved += candidate.estimated_token_savings;
        }

        // Count decisions for statistics
        let mut messages_kept = 0;
        let mut messages_projected = 0;
        let mut summary_references = 0;
        for decision in &decisions {
            match decision {
                ProjectionDecision::Keep => messages_kept += 1,
                ProjectionDecision::Placeholder { .. } => messages_projected += 1,
                ProjectionDecision::SummaryReference { .. } => summary_references += 1,
            }
        }

        Self {
            decisions,
            summary_text: None,
            estimated_tokens_saved,
            messages_kept,
            messages_projected,
            summary_references,
        }
    }
}

/// [Slice 7] Represents a candidate for pruning (non-destructive replacement with placeholder)
#[derive(Debug, Clone)]
pub struct PruneCandidate {
    /// Index of the message in the original messages array
    pub message_index: usize,
    /// Reason for pruning (e.g., "superseded_read", "duplicate_tool", "errored_input")
    pub reason: String,
    /// Reference to recall the original message via context_recall tool
    pub recall_ref: String,
    /// Estimated token savings from pruning this message
    pub estimated_token_savings: usize,
}

/// [Slice 7] Collect prune candidates from messages
///
/// This function identifies:
/// 1. Superseded read results: when a newer selector-free read of the same file path arrives
/// 2. Duplicate tool calls: same tool name + same canonicalized input, keep newest result only
/// 3. Errored tool inputs after N turns (default N=4): purge the input content, keep the error message
pub fn collect_prune_candidates(
    messages: &[Message],
    config: &ContextProjectionConfig,
    compaction_state: &Option<Summary>,
) -> Vec<PruneCandidate> {
    let mut candidates = Vec::new();

    // Track reads by file path for superseded detection
    // Key: file path, Value: (message_index, turn_index)
    let mut read_tracker: HashMap<String, (usize, usize)> = HashMap::new();

    // Track tool calls for duplicate detection
    // Key: (tool_name, canonicalized_input), Value: (message_index, turn_index)
    let mut tool_tracker: HashMap<(String, String), (usize, usize)> = HashMap::new();

    // Track errored tool use ids so each one produces at most one candidate.
    let mut errored_tool_uses: HashSet<String> = HashSet::new();

    // Calculate protected ranges
    let protect_tail_chars = config.protect_tail_tokens * CHARS_PER_TOKEN;
    let cache_warm_chars = config.cache_warm_suffix_tokens * CHARS_PER_TOKEN;
    let protected_suffix_chars = protect_tail_chars + cache_warm_chars;

    // Process messages in reverse order (newest first) to properly handle superseding
    for (msg_idx, msg) in messages.iter().enumerate().rev() {
        let turn_idx = messages.len() - 1 - msg_idx; // 0 = newest turn

        // Check if this message is in the protected recent tail
        let chars_from_end: usize = messages[msg_idx + 1..]
            .iter()
            .map(|m| content_char_count(&m.content))
            .sum();

        let in_protected_tail = chars_from_end < protect_tail_chars;

        // Skip if in protected recent tail
        if in_protected_tail {
            continue;
        }

        // Process content blocks
        for block in &msg.content {
            match block {
                ContentBlock::ToolUse {
                    id, name, input, ..
                } => {
                    // [Slice 7] Superseded read detection: track read/agentgrep
                    // operations by normalized file path. Iterating newest-first,
                    // when we see an older read of a path that a newer
                    // selector-free read already covered, the older read's
                    // content is superseded and becomes a prune candidate.
                    if name == "read" || name == "agentgrep" {
                        if let Some(path) = extract_read_file_path(input) {
                            if let Some(&(_newer_msg_idx, _newer_turn_idx)) =
                                read_tracker.get(&path)
                            {
                                // A newer selector-free read of this same path
                                // exists; this older read is superseded.
                                if !is_message_protected(messages, msg_idx, config) {
                                    let result_idx = find_tool_result_index(messages, id);
                                    let use_chars = content_char_count(&msg.content);
                                    let result_chars = result_idx
                                        .and_then(|ri| messages.get(ri))
                                        .map(|m| content_char_count(&m.content))
                                        .unwrap_or(0);
                                    let savings = (use_chars + result_chars) / CHARS_PER_TOKEN;

                                    if savings >= config.min_prune_savings {
                                        // Target the content-bearing tool result
                                        // message when found, else the tool use.
                                        let target_idx = result_idx.unwrap_or(msg_idx);
                                        let recall_ref = format!("read:{}", target_idx);
                                        candidates.push(PruneCandidate {
                                            message_index: target_idx,
                                            reason: "superseded_read".to_string(),
                                            recall_ref,
                                            estimated_token_savings: savings,
                                        });
                                    }
                                }
                            }
                            // Selector-free reads (whole-file reads, no line
                            // window) fully cover older reads of the same path.
                            if is_selector_free_read(input) {
                                read_tracker.insert(path, (msg_idx, turn_idx));
                            }
                        }
                    }

                    // Create a canonicalized key for duplicate detection
                    let canonical_input = stabilize_tool_input(input);
                    let tool_key = (name.clone(), canonical_input);

                    // Check for duplicates
                    if tool_tracker.contains_key(&tool_key) {
                        // Iteration proceeds newest-first, so the tracker already
                        // holds the NEWER occurrence. The current message (msg_idx)
                        // is the OLDER duplicate and is the one we prune, keeping
                        // the newest result visible in context.
                        if !is_tool_pair_protected(messages, msg_idx, config) {
                            let old_chars = content_char_count(&msg.content);

                            // Only consider if savings exceed minimum threshold
                            if old_chars / CHARS_PER_TOKEN >= config.min_prune_savings {
                                // Create recall reference for the older message
                                let recall_ref = format!("tool:{}", msg_idx);

                                candidates.push(PruneCandidate {
                                    message_index: msg_idx,
                                    reason: "duplicate_tool".to_string(),
                                    recall_ref,
                                    estimated_token_savings: old_chars / CHARS_PER_TOKEN,
                                });
                            }
                        }
                    } else {
                        // First time seeing this tool call - track it
                        tool_tracker.insert(tool_key, (msg_idx, turn_idx));
                    }

                    // Track for errored input purging
                    // We'll check the corresponding ToolResult in the next iteration
                }
                ContentBlock::ToolResult {
                    tool_use_id,
                    is_error,
                    ..
                } => {
                    // Check if this is an errored tool result
                    if *is_error == Some(true) && errored_tool_uses.insert(tool_use_id.clone()) {
                        // Number of turns that came AFTER the errored tool result.
                        let turns_after = messages.len().saturating_sub(1 + msg_idx);

                        // Default N=4 turns before purging errored inputs
                        const ERROR_PURGE_TURNS: usize = 4;

                        if turns_after >= ERROR_PURGE_TURNS {
                            // Target the originating ToolUse message: purge its
                            // INPUT content, keeping this ToolResult (with the
                            // error message) intact so the model retains the
                            // failure signal.
                            if let Some(use_idx) = find_tool_use_index(messages, tool_use_id) {
                                if !is_tool_pair_protected(messages, use_idx, config) {
                                    let input_chars = messages
                                        .get(use_idx)
                                        .and_then(|m| m.content.first())
                                        .map(|b| match b {
                                            ContentBlock::ToolUse { input, .. } => {
                                                input.to_string().len()
                                            }
                                            _ => 0,
                                        })
                                        .unwrap_or(0);

                                    // Keep ~40 chars to identify the tool/action,
                                    // purge the rest of the input.
                                    let estimated_savings =
                                        input_chars.saturating_sub(40) / CHARS_PER_TOKEN;

                                    if estimated_savings >= config.min_prune_savings {
                                        let recall_ref = format!("tool:{}", use_idx);

                                        candidates.push(PruneCandidate {
                                            message_index: use_idx,
                                            reason: "errored_input".to_string(),
                                            recall_ref,
                                            estimated_token_savings: estimated_savings,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // Filter out candidates that don't meet guards
    candidates.retain(|candidate| {
        // Check if still in protected tail (might have changed due to other pruning)
        let chars_from_end: usize = messages[candidate.message_index + 1..]
            .iter()
            .map(|m| content_char_count(&m.content))
            .sum();

        let in_cache_warm_suffix = chars_from_end < protected_suffix_chars;

        // [Slice 6 guard] Skip any candidate whose content lies inside the
        // cache-warm suffix: it belongs to the warm cached prefix and pruning
        // it would bust the provider prompt cache for little savings.
        if in_cache_warm_suffix {
            return false;
        }

        // Skip if previous compaction already covers it (simplified check)
        // In a full implementation, we'd check against compaction_state
        if let Some(summary) = compaction_state {
            // If the summary covers up to or beyond this message, skip
            if summary.covers_up_to_turn > candidate.message_index {
                return false;
            }
        }

        true
    });

    candidates
}

/// Helper function to stabilize tool input for duplicate detection
fn stabilize_tool_input(input: &serde_json::Value) -> String {
    // Create a deterministic string representation of the input
    // For simplicity in this implementation, we'll use a basic approach
    // In a full implementation, we'd sort keys and normalize values
    input.to_string()
}

/// Extract the target file path from a read/agentgrep tool input.
///
/// Path normalization: trim whitespace, strip a leading "./", reject empties.
fn extract_read_file_path(input: &serde_json::Value) -> Option<String> {
    let raw = input
        .get("file_path")
        .or_else(|| input.get("path"))
        .and_then(|v| v.as_str())?;
    let normalized = raw.trim();
    let normalized = normalized
        .strip_prefix("./")
        .unwrap_or(normalized)
        .to_string();
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

/// Whether a read/agentgrep input is "selector-free" — i.e. a whole-file read
/// with no line window or offset. Only selector-free newer reads fully cover
/// (supersede) older reads of the same path.
fn is_selector_free_read(input: &serde_json::Value) -> bool {
    const SELECTOR_KEYS: [&str; 4] = ["start_line", "end_line", "limit", "offset"];
    !SELECTOR_KEYS
        .iter()
        .any(|key| input.get(key).map(|v| !v.is_null()).unwrap_or(false))
}

/// Find the index of the message holding the ToolResult for `tool_use_id`.
fn find_tool_result_index(messages: &[Message], tool_use_id: &str) -> Option<usize> {
    for (idx, msg) in messages.iter().enumerate() {
        for block in &msg.content {
            if let ContentBlock::ToolResult {
                tool_use_id: id, ..
            } = block
            {
                if id == tool_use_id {
                    return Some(idx);
                }
            }
        }
    }
    None
}

/// Helper function to check if a tool pair is protected
fn is_tool_pair_protected(
    messages: &[Message],
    msg_idx: usize,
    config: &ContextProjectionConfig,
) -> bool {
    // Check if the message at msg_idx is a tool use that should be protected
    if let Some(msg) = messages.get(msg_idx) {
        for block in &msg.content {
            if let ContentBlock::ToolUse { name, .. } = block {
                return config.protected_tools.contains(name);
            }
        }
    }
    false
}

/// Helper function to check if a tool result is protected
fn is_tool_result_protected(
    messages: &[Message],
    msg_idx: usize,
    config: &ContextProjectionConfig,
) -> bool {
    // Check if the message at msg_idx is a tool result that should be protected
    if let Some(msg) = messages.get(msg_idx) {
        for block in &msg.content {
            if let ContentBlock::ToolResult { tool_use_id, .. } = block {
                // Find the corresponding tool use
                if let Some(tool_use_idx) = find_tool_use_index(messages, tool_use_id) {
                    if let Some(tool_use_msg) = messages.get(tool_use_idx) {
                        for block in &tool_use_msg.content {
                            if let ContentBlock::ToolUse { name, .. } = block {
                                return config.protected_tools.contains(name);
                            }
                        }
                    }
                }
            }
        }
    }
    false
}

/// Helper function to find tool use index by ID
fn find_tool_use_index(messages: &[Message], tool_use_id: &str) -> Option<usize> {
    for (idx, msg) in messages.iter().enumerate() {
        for block in &msg.content {
            if let ContentBlock::ToolUse { id, .. } = block {
                if id == tool_use_id {
                    return Some(idx);
                }
            }
        }
    }
    None
}

/// Helper function to check if a message is protected (either tool use or result)
fn is_message_protected(
    messages: &[Message],
    msg_idx: usize,
    config: &ContextProjectionConfig,
) -> bool {
    is_tool_pair_protected(messages, msg_idx, config)
        || is_tool_result_protected(messages, msg_idx, config)
}

/// [Slice 8] A region of tool-result content eligible to be "shaken" out.
///
/// Shaking removes large, re-derivable spans (complete fenced code blocks and
/// top-level XML elements) from tool output while leaving a short placeholder.
#[derive(Debug, Clone)]
pub struct ShakeRegion {
    /// The exact content of the region within the tool result text.
    pub content: String,
    /// Byte range of the region within the tool result text.
    pub range: std::ops::Range<usize>,
    /// Estimated token count of the region.
    pub estimated_tokens: usize,
    /// Tool use id of the ToolResult block this region was found in.
    pub tool_use_id: Option<String>,
}

/// [Slice 8] Configuration for shake behavior.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShakeConfig {
    /// Tokens protected at the recent tail of the context (never shaken).
    pub protect_tokens: usize,
    /// Minimum per-region token savings required (the 400-token scanner floor
    /// always applies, even when this is 0).
    pub min_savings: usize,
    /// Tools whose outputs are never shaken.
    pub protected_tools: Vec<String>,
}

impl ShakeConfig {
    /// Automatic shake during normal compaction: conservative tail protection,
    /// significant-savings-only, protects skill + recovery tools.
    pub fn default_auto() -> Self {
        Self {
            protect_tokens: 16_000,
            min_savings: 4_000,
            protected_tools: vec![
                "skill".to_string(),
                "skill_read".to_string(),
                "artifact_recovery".to_string(),
            ],
        }
    }

    /// Manual (user-triggered) shake: small tail protection, shakes any
    /// eligible region, protects skill surfaces only.
    pub fn aggressive_manual() -> Self {
        Self {
            protect_tokens: 4_000,
            min_savings: 0,
            protected_tools: vec!["skill".to_string(), "skill_read".to_string()],
        }
    }

    /// Emergency rescue shake: nothing protected by tail, everything eligible.
    pub fn rescue() -> Self {
        Self {
            protect_tokens: 0,
            min_savings: 0,
            protected_tools: vec![
                "skill".to_string(),
                "skill_read".to_string(),
                "artifact_recovery".to_string(),
            ],
        }
    }
}

/// Minimum size (tokens) for a shake region to be eligible: 400 tokens.
pub const SHAKE_MIN_REGION_TOKENS: usize = 400;

/// Minimum size (chars) for a shake region to be eligible: 1600 chars.
pub const SHAKE_MIN_REGION_CHARS: usize = SHAKE_MIN_REGION_TOKENS * CHARS_PER_TOKEN;

/// [Slice 8] Scan tool results for shakeable regions.
///
/// Finds complete fenced code blocks (``` ... ```) and top-level XML elements
/// (`<tag>` ... `</tag>`) inside tool result text that are large enough to be
/// worth removing. Unterminated blocks are ignored, and regions inside fenced
/// code blocks are not scanned for XML. Tool outputs in the protected recent
/// tail or from protected tools are skipped.
pub fn collect_shake_regions(messages: &[Message], config: &ShakeConfig) -> Vec<ShakeRegion> {
    let mut regions = Vec::new();

    let protect_tail_chars = config.protect_tokens * CHARS_PER_TOKEN;
    let mut chars_from_end: usize = messages
        .iter()
        .map(|msg| content_char_count(&msg.content))
        .sum();

    for msg in messages.iter() {
        chars_from_end = chars_from_end.saturating_sub(content_char_count(&msg.content));
        // In the protected recent tail: never shake.
        if chars_from_end < protect_tail_chars {
            continue;
        }

        for block in &msg.content {
            if let ContentBlock::ToolResult {
                tool_use_id,
                content,
                ..
            } = block
            {
                // Never shake protected tool outputs.
                if let Some(use_idx) = find_tool_use_index(messages, tool_use_id) {
                    if let Some(use_msg) = messages.get(use_idx) {
                        let protected = use_msg.content.iter().any(|b| {
                            matches!(b, ContentBlock::ToolUse { name, .. }
                                if config.protected_tools.contains(name))
                        });
                        if protected {
                            continue;
                        }
                    }
                }
                for range in scan_shakeable_spans(content) {
                    let region_text = &content[range.clone()];
                    let estimated_tokens = region_text.len() / CHARS_PER_TOKEN;
                    if estimated_tokens < SHAKE_MIN_REGION_TOKENS {
                        continue;
                    }
                    if config.min_savings > 0 && estimated_tokens < config.min_savings {
                        continue;
                    }
                    regions.push(ShakeRegion {
                        content: region_text.to_string(),
                        range,
                        estimated_tokens,
                        tool_use_id: Some(tool_use_id.clone()),
                    });
                }
            }
        }
    }

    regions
}

/// Scan `text` for complete shakeable spans: fenced code blocks and top-level
/// XML elements. Returns byte ranges (start of opening line through end of
/// closing line). Conservative: unterminated constructs produce no span.
fn scan_shakeable_spans(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut spans = Vec::new();

    let mut in_fence = false;
    let mut fence_start = 0usize;
    // Stack of open XML tags (name, byte offset of opening line). A stack
    // handles nesting; only lowercase tag names are recognized.
    let mut xml_stack: Vec<(String, usize)> = Vec::new();

    let mut offset = 0usize;
    for line in text.split('\n') {
        let line_start = offset;
        let line_end = offset + line.len();
        offset = line_end + 1; // account for the '\n'

        let trimmed = line.trim();

        if in_fence {
            if trimmed.starts_with("```") {
                spans.push(fence_start..line_end);
                in_fence = false;
            }
            continue;
        }

        if trimmed.starts_with("```") {
            in_fence = true;
            fence_start = line_start;
            continue;
        }

        // XML detection (lowercase tags only, conservative).
        let closes_top = matches!(
            trimmed
                .strip_prefix("</")
                .and_then(|s| s.strip_suffix('>')),
            Some(close_tag) if xml_stack.last().is_some_and(|(t, _)| t == close_tag)
        );
        if closes_top {
            if let Some((_, open_start)) = xml_stack.pop() {
                if xml_stack.is_empty() {
                    spans.push(open_start..line_end);
                }
            }
            continue;
        }
        if let Some(tag) = parse_xml_open_tag(trimmed) {
            xml_stack.push((tag, line_start));
        }
    }

    spans
}

/// Parse a standalone `<tag>` line into its tag name, or None. Only simple
/// lowercase tag names are accepted (no attributes, no self-closing tags).
fn parse_xml_open_tag(line: &str) -> Option<String> {
    let inner = line.strip_prefix('<')?.strip_suffix('>')?;
    if inner.is_empty() || inner.starts_with('/') || inner.ends_with('/') || inner.starts_with('!')
    {
        return None;
    }
    if inner
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        Some(inner.to_string())
    } else {
        None
    }
}

/// [Slice 8] Apply shake regions to messages, returning a NEW message vector.
///
/// Regions are applied to each tool result in descending offset order so that
/// earlier ranges in the same text remain valid. Replaced spans are swapped for
/// a short placeholder noting how many tokens were removed. The input messages
/// and regions are not modified; unresolvable regions are skipped.
pub fn apply_shake_regions(messages: &[Message], regions: &[ShakeRegion]) -> Vec<Message> {
    use std::collections::HashMap as Map;

    // Group regions by tool use id.
    let mut by_tool: Map<&str, Vec<&ShakeRegion>> = Map::new();
    for region in regions {
        if let Some(id) = &region.tool_use_id {
            by_tool.entry(id.as_str()).or_default().push(region);
        }
    }

    if by_tool.is_empty() {
        return messages.to_vec();
    }

    let mut result = messages.to_vec();
    for msg in result.iter_mut() {
        for block in msg.content.iter_mut() {
            if let ContentBlock::ToolResult {
                tool_use_id,
                content,
                ..
            } = block
            {
                let Some(regs) = by_tool.get(tool_use_id.as_str()) else {
                    continue;
                };
                // Descending offset order keeps earlier ranges valid.
                let mut regs = regs.clone();
                regs.sort_by(|a, b| b.range.start.cmp(&a.range.start));
                for region in regs {
                    let start_ok = region.range.start <= content.len()
                        && content.is_char_boundary(region.range.start);
                    let end_ok = region.range.end <= content.len()
                        && content.is_char_boundary(region.range.end);
                    if !start_ok || !end_ok {
                        continue;
                    }
                    // Only substitute if the target text still matches what was
                    // scanned (guards against stale regions).
                    if &content[region.range.clone()] != region.content.as_str() {
                        continue;
                    }
                    let placeholder = format!(
                        "[shake: {} tokens re-derived out of tool output; re-run or re-read to restore]",
                        region.estimated_tokens
                    );
                    content.replace_range(region.range.clone(), &placeholder);
                }
            }
        }
    }
    result
}

/// [Slice 6] Compute a context projection without mutating the original messages.
///
/// This function takes the original messages and a projection, and returns a NEW
/// vector of messages suitable for sending to the provider. It does NOT mutate
/// the original messages.
pub fn apply_context_projection(
    original_messages: &[Message],
    projection: &ContextProjection,
) -> Vec<Message> {
    if original_messages.is_empty() {
        return vec![];
    }

    let mut result = Vec::with_capacity(original_messages.len());
    let mut summary_added = false;

    for (idx, decision) in projection.decisions.iter().enumerate() {
        match decision {
            ProjectionDecision::Keep => {
                // Keep the original message
                result.push(original_messages[idx].clone());
            }
            ProjectionDecision::Placeholder {
                reason, recall_ref, ..
            } => {
                // Create a placeholder message that references the recalled content
                let placeholder_content = format!(
                    "<!-- Context projection: {} -->\n<context_recall ref=\"{}\"/>",
                    reason, recall_ref
                );

                result.push(Message {
                    role: Role::User,
                    content: vec![ContentBlock::Text {
                        text: placeholder_content,
                        cache_control: None,
                    }],
                    timestamp: None,
                    tool_duration_ms: None,
                });
            }
            ProjectionDecision::SummaryReference { .. } => {
                // Add the summary message (only once)
                if !summary_added {
                    if let Some(summary_text) = &projection.summary_text {
                        result.push(Message {
                            role: Role::User,
                            content: vec![ContentBlock::Text {
                                text: format!(
                                    "## Previous Conversation Summary\n\n{}\n\n---\n\n",
                                    summary_text
                                ),
                                cache_control: None,
                            }],
                            timestamp: None,
                            tool_duration_ms: None,
                        });
                        summary_added = true;
                    }
                }
                // Skip the original messages that are covered by this summary
                // (we've already accounted for them in the loop via spans_messages)
                // For Slice 6, we don't actually skip any messages since we don't create summaries yet
            }
        }
    }

    result
}

pub fn compacted_summary_text_block(summary: &str) -> String {
    format!("## Previous Conversation Summary\n\n{}\n\n---\n\n", summary)
}

pub fn build_compaction_prompt(
    messages: &[Message],
    existing_summary: Option<&Summary>,
    max_prompt_chars: usize,
) -> String {
    let mut conversation_text = build_compaction_conversation_text(messages, existing_summary);
    let overhead = SUMMARY_PROMPT.len() + 50;
    if conversation_text.len() + overhead > max_prompt_chars && max_prompt_chars > overhead {
        let budget = max_prompt_chars - overhead;
        conversation_text = truncate_str_boundary(&conversation_text, budget).to_string();
        conversation_text
            .push_str("\n\n... [earlier conversation truncated to fit context window]\n");
    }
    format!("{}\n\n---\n\n{}", conversation_text, SUMMARY_PROMPT)
}

pub fn build_compaction_conversation_text(
    messages: &[Message],
    existing_summary: Option<&Summary>,
) -> String {
    let mut conversation_text = String::new();
    if let Some(summary) = existing_summary {
        conversation_text.push_str("## Previous Summary\n\n");
        conversation_text.push_str(&summary.text);
        conversation_text.push_str("\n\n## New Conversation\n\n");
    }

    for msg in messages {
        let role_str = match msg.role {
            Role::User => "User",
            Role::Assistant => "Assistant",
        };
        conversation_text.push_str(&format!("**{}:**\n", role_str));
        for block in &msg.content {
            match block {
                ContentBlock::Text { text, .. } => {
                    conversation_text.push_str(text);
                    conversation_text.push('\n');
                }
                ContentBlock::ToolUse { name, input, .. } => {
                    conversation_text.push_str(&format!("[Tool: {} - {}]\n", name, input));
                }
                ContentBlock::ToolResult { content, .. } => {
                    let truncated = if content.len() > 500 {
                        format!("{}... (truncated)", truncate_str_boundary(content, 500))
                    } else {
                        content.clone()
                    };
                    conversation_text.push_str(&format!("[Result: {}]\n", truncated));
                }
                ContentBlock::Reasoning { .. }
                | ContentBlock::ReasoningTrace { .. }
                | ContentBlock::AnthropicThinking { .. }
                | ContentBlock::OpenAIReasoning { .. } => {}
                ContentBlock::Image { .. } => conversation_text.push_str("[Image]\n"),
                ContentBlock::OpenAICompaction { .. } => {
                    conversation_text.push_str("[OpenAI native compaction]\n")
                }
            }
        }
        conversation_text.push('\n');
    }
    conversation_text
}

pub fn truncate_str_boundary(value: &str, max_bytes: usize) -> &str {
    if value.len() <= max_bytes {
        return value;
    }
    let mut end = max_bytes.min(value.len());
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

pub fn mean_embedding(embeddings: &[&Vec<f32>], dim: usize) -> Vec<f32> {
    let mut mean = vec![0f32; dim];
    for emb in embeddings {
        for (i, v) in emb.iter().enumerate() {
            if i < dim {
                mean[i] += v;
            }
        }
    }
    let n = embeddings.len().max(1) as f32;
    for v in &mut mean {
        *v /= n;
    }
    let norm: f32 = mean.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for v in &mut mean {
            *v /= norm;
        }
    }
    mean
}

/// Find a safe compaction cutoff that does not leave kept tool results without
/// their corresponding tool calls.
pub fn safe_compaction_cutoff(messages: &[Message], initial_cutoff: usize) -> usize {
    let mut cutoff = initial_cutoff.min(messages.len());

    // Track tool call/result ids in the kept portion.
    let mut available_tool_ids = HashSet::new();
    let mut missing_tool_ids = HashSet::new();

    for msg in &messages[cutoff..] {
        for block in &msg.content {
            match block {
                ContentBlock::ToolUse { id, .. } => {
                    available_tool_ids.insert(id.clone());
                    missing_tool_ids.remove(id);
                }
                ContentBlock::ToolResult { tool_use_id, .. }
                    if !available_tool_ids.contains(tool_use_id) =>
                {
                    missing_tool_ids.insert(tool_use_id.clone());
                }
                _ => {}
            }
        }
    }

    if missing_tool_ids.is_empty() {
        return cutoff;
    }

    // Walk backward once, progressively growing the kept suffix until every
    // kept tool result has its matching tool use in the same suffix.
    for (idx, msg) in messages[..cutoff].iter().enumerate().rev() {
        for block in &msg.content {
            match block {
                ContentBlock::ToolUse { id, .. } => {
                    available_tool_ids.insert(id.clone());
                    missing_tool_ids.remove(id);
                }
                ContentBlock::ToolResult { tool_use_id, .. }
                    if !available_tool_ids.contains(tool_use_id) =>
                {
                    missing_tool_ids.insert(tool_use_id.clone());
                }
                _ => {}
            }
        }
        if missing_tool_ids.is_empty() {
            cutoff = idx;
            return cutoff;
        }
    }

    // If we couldn't find every matching tool call, don't compact at all.
    0
}

pub fn message_char_count(msg: &Message) -> usize {
    content_char_count(&msg.content)
}

pub fn content_char_count(content: &[ContentBlock]) -> usize {
    content
        .iter()
        .map(|block| match block {
            ContentBlock::Text { text, .. } => text.len(),
            ContentBlock::Reasoning { text } => text.len(),
            ContentBlock::ReasoningTrace { text } => text.len(),
            ContentBlock::AnthropicThinking {
                thinking,
                signature,
            } => thinking.len() + signature.len(),
            ContentBlock::OpenAIReasoning {
                id,
                summary,
                encrypted_content,
                status,
            } => {
                id.len()
                    + summary.iter().map(String::len).sum::<usize>()
                    + encrypted_content.as_ref().map(String::len).unwrap_or(0)
                    + status.as_ref().map(String::len).unwrap_or(0)
            }
            ContentBlock::ToolUse { input, .. } => input.to_string().len() + 50,
            ContentBlock::ToolResult { content, .. } => content.len() + 20,
            // Charge a flat token cost for images instead of the raw base64
            // payload length. See IMAGE_TOKEN_COST: counting base64 length here
            // overestimates context by ~100x and triggers spurious repeated
            // compactions.
            ContentBlock::Image { .. } => IMAGE_TOKEN_COST * CHARS_PER_TOKEN,
            ContentBlock::OpenAICompaction { encrypted_content } => encrypted_content.len(),
        })
        .sum()
}

pub fn summary_payload_char_count(summary: &Summary) -> usize {
    summary
        .openai_encrypted_content
        .as_ref()
        .map(|value| value.len())
        .unwrap_or_else(|| summary.text.len())
}

pub fn estimate_compaction_tokens(
    summary: Option<&Summary>,
    active_message_chars: usize,
    token_budget: usize,
) -> usize {
    let summary_chars = summary.map(summary_payload_char_count).unwrap_or(0);
    estimate_compaction_tokens_from_chars(summary_chars + active_message_chars, token_budget)
}

/// Best-effort context size (tokens) from a provider usage report.
///
/// Providers disagree on what `input_tokens` means:
/// - **Split accounting** (Anthropic-style): `input_tokens` is only the
///   *uncached* remainder; cache reads/writes are separate counters, so the
///   real context size is `input + cache_read + cache_creation`.
/// - **Subset accounting** (OpenAI-style): `input_tokens` (`prompt_tokens`)
///   already includes cached tokens; `cached_tokens` is a subset and must NOT
///   be added again.
///
/// This is the single source of truth for that heuristic. Both the sidebar
/// context figure and the compaction manager's observed-token feed must use it
/// so the two never disagree (issue #441). When in doubt, avoid over-counting
/// unless there is strong evidence of split accounting.
pub fn effective_context_tokens_from_usage(
    provider_name: &str,
    input_tokens: u64,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
) -> u64 {
    if input_tokens == 0 {
        return 0;
    }
    let cache_read = cache_read_input_tokens.unwrap_or(0);
    let cache_creation = cache_creation_input_tokens.unwrap_or(0);
    let provider_name = provider_name.to_lowercase();

    let split_cache_accounting = provider_name.contains("anthropic")
        || provider_name.contains("claude")
        || cache_creation > 0
        || cache_read > input_tokens;

    if split_cache_accounting {
        input_tokens
            .saturating_add(cache_read)
            .saturating_add(cache_creation)
    } else {
        input_tokens
    }
}

pub fn estimate_compaction_tokens_from_chars(total_chars: usize, token_budget: usize) -> usize {
    let msg_tokens = total_chars / CHARS_PER_TOKEN;
    // Add overhead for system prompt + tool definitions, which are not in the
    // message list but do count toward the context limit. Scale the overhead to
    // the budget so tests with tiny budgets aren't affected.
    let overhead = if token_budget >= DEFAULT_TOKEN_BUDGET / 2 {
        SYSTEM_OVERHEAD_TOKENS
    } else {
        0
    };
    msg_tokens + overhead
}

pub fn semantic_goal_text(messages: &[Message]) -> String {
    let mut text = String::new();
    for msg in messages {
        for block in &msg.content {
            match block {
                ContentBlock::Text {
                    text: block_text, ..
                } => push_semantic_excerpt(&mut text, block_text, 200),
                ContentBlock::ToolResult { content, .. } => {
                    push_semantic_excerpt(&mut text, content, 100)
                }
                _ => {}
            }
        }
    }
    text
}

pub fn semantic_message_text(msg: &Message) -> String {
    let mut text = String::new();
    for block in &msg.content {
        if let ContentBlock::Text {
            text: block_text, ..
        } = block
        {
            push_semantic_excerpt(&mut text, block_text, EMBED_MAX_CHARS_PER_MSG);
        }
    }
    text
}

pub fn push_semantic_excerpt(target: &mut String, source: &str, max_chars: usize) {
    if source.is_empty() {
        return;
    }
    if !target.is_empty() {
        target.push(' ');
    }
    target.extend(source.chars().take(max_chars));
}

pub fn semantic_cache_key(text: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

pub fn build_emergency_summary_text(
    existing_summary: Option<&str>,
    dropped_count: usize,
    pre_tokens: u64,
    token_budget: usize,
    dropped_messages: &[Message],
) -> String {
    let mut summary_parts: Vec<String> = Vec::new();

    if let Some(existing) = existing_summary
        && !existing.is_empty()
    {
        summary_parts.push(existing.to_string());
    }

    summary_parts.push(format!(
        "**[Emergency compaction]**: {} messages were dropped to recover from context overflow. \
         The conversation had ~{}k tokens which exceeded the {}k limit.",
        dropped_count,
        pre_tokens / 1000,
        token_budget / 1000,
    ));

    let mut file_mentions = Vec::new();
    let mut tool_names = HashSet::new();
    for msg in dropped_messages {
        collect_emergency_summary_hints(msg, &mut tool_names, &mut file_mentions);
    }

    if !tool_names.is_empty() {
        let mut tools: Vec<_> = tool_names.into_iter().collect();
        tools.sort();
        summary_parts.push(format!("Tools used: {}", tools.join(", ")));
    }

    file_mentions.sort();
    file_mentions.dedup();
    if !file_mentions.is_empty() {
        file_mentions.truncate(30);
        summary_parts.push(format!("Files referenced: {}", file_mentions.join(", ")));
    }

    summary_parts.join("\n\n")
}

fn collect_emergency_summary_hints(
    msg: &Message,
    tool_names: &mut HashSet<String>,
    file_mentions: &mut Vec<String>,
) {
    for block in &msg.content {
        match block {
            ContentBlock::ToolUse { name, .. } => {
                tool_names.insert(name.clone());
            }
            ContentBlock::Text { text, .. } => {
                extract_file_mentions(text, file_mentions);
            }
            _ => {}
        }
    }
}

pub fn extract_file_mentions(text: &str, file_mentions: &mut Vec<String>) {
    for word in text.split_whitespace() {
        if looks_like_file_reference(word) {
            let cleaned = clean_file_reference(word);
            if !cleaned.is_empty() {
                file_mentions.push(cleaned.to_string());
            }
        }
    }
}

pub fn looks_like_file_reference(word: &str) -> bool {
    (word.contains('/') || word.contains('.'))
        && word.len() > 3
        && word.len() < 120
        && !word.starts_with("http")
        && (word.contains(".rs")
            || word.contains(".ts")
            || word.contains(".py")
            || word.contains(".toml")
            || word.contains(".json")
            || word.starts_with("src/")
            || word.starts_with("./"))
}

pub fn clean_file_reference(word: &str) -> &str {
    word.trim_matches(|c: char| {
        !c.is_alphanumeric() && c != '/' && c != '.' && c != '_' && c != '-'
    })
}

pub fn emergency_truncate_tool_results(messages: &mut [Message], max_chars: usize) -> usize {
    let mut truncated = 0;

    for msg in messages.iter_mut() {
        for block in msg.content.iter_mut() {
            match block {
                ContentBlock::ToolResult { content, .. } if content.len() > max_chars => {
                    *content = emergency_truncated_tool_result(content, max_chars);
                    truncated += 1;
                }
                _ => {}
            }
        }
    }

    truncated
}

pub fn emergency_truncate_large_payloads(
    messages: &mut [Message],
    max_tool_result_chars: usize,
    max_image_chars: usize,
) -> usize {
    let mut truncated = 0;

    for msg in messages.iter_mut() {
        for block in msg.content.iter_mut() {
            match block {
                ContentBlock::ToolResult { content, .. }
                    if content.len() > max_tool_result_chars =>
                {
                    *content = emergency_truncated_tool_result(content, max_tool_result_chars);
                    truncated += 1;
                }
                ContentBlock::Image { media_type, data } if data.len() > max_image_chars => {
                    let original_len = data.len();
                    let media_type = media_type.clone();
                    *block = ContentBlock::Text {
                        text: format!(
                            "[Image omitted during emergency context recovery: media_type={media_type}, original_base64_chars={original_len}. Rely on adjacent browser/tool text, screenshots saved to disk, or re-open/re-screenshot if visual details are needed.]"
                        ),
                        cache_control: None,
                    };
                    truncated += 1;
                }
                _ => {}
            }
        }
    }

    truncated
}

/// Whether a provider error indicates the *serialized request body* was too
/// large (HTTP 413), as distinct from exceeding the model's token context
/// window. Anthropic surfaces this as `request_too_large` / "Request exceeds the
/// maximum size" / "413 Payload Too Large"; OpenAI and gateways use similar
/// wording. This failure mode is dominated by inline base64 images, which the
/// token-budget accounting deliberately undercounts, so it needs a dedicated
/// byte-size recovery rather than ordinary context compaction.
pub fn is_request_payload_too_large_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("request_too_large")
        || lower.contains("request too large")
        || lower.contains("payload too large")
        || lower.contains("request entity too large")
        || lower.contains("request exceeds the maximum size")
        || lower.contains("exceeds the maximum size")
        || contains_independent_status_code(&lower, "413")
}

/// Whether `haystack` contains `code` as a standalone status code rather than as
/// a fragment of a longer number (so "413" matches but "4130"/"version 4131"
/// does not). Mirrors the failover classifier's guard.
fn contains_independent_status_code(haystack: &str, code: &str) -> bool {
    let bytes = haystack.as_bytes();
    haystack.match_indices(code).any(|(start, _)| {
        let before_ok = start == 0 || !bytes[start - 1].is_ascii_digit();
        let end = start + code.len();
        let after_ok = end == bytes.len() || !bytes[end].is_ascii_digit();
        before_ok && after_ok
    })
}

/// Strip oversized inline images from `messages`, oldest-first, until the total
/// remaining base64 image payload fits within `target_total_chars`.
///
/// Unlike [`emergency_truncate_large_payloads`] (which is driven by the token
/// budget and replaces *every* image past a tiny per-image cap), this is the
/// byte-size recovery path for HTTP 413 "request too large" errors: it preserves
/// as many of the most recent images as the request size budget allows and only
/// drops the older ones. Each stripped image is replaced with a text marker so
/// the model still knows an image existed and where to recover it from.
///
/// Returns the number of images that were replaced with text markers.
pub fn emergency_strip_large_images(messages: &mut [Message], target_total_chars: usize) -> usize {
    let mut contents: Vec<&mut Vec<ContentBlock>> =
        messages.iter_mut().map(|m| &mut m.content).collect();
    strip_large_images_in_contents(&mut contents, target_total_chars)
}

/// Core of [`emergency_strip_large_images`], operating directly on a slice of
/// content-block vectors so it can be reused for both provider `Message`s and
/// the session's stored-message representation (which share `ContentBlock`).
pub fn strip_large_images_in_contents(
    contents: &mut [&mut Vec<ContentBlock>],
    target_total_chars: usize,
) -> usize {
    // Collect (content_index, block_index, payload_len) for every inline image,
    // in transcript order (oldest first).
    let mut images: Vec<(usize, usize, usize)> = Vec::new();
    let mut total: usize = 0;
    for (ci, content) in contents.iter().enumerate() {
        for (bi, block) in content.iter().enumerate() {
            if let ContentBlock::Image { data, .. } = block {
                images.push((ci, bi, data.len()));
                total = total.saturating_add(data.len());
            }
        }
    }

    if total <= target_total_chars {
        return 0;
    }

    let mut stripped = 0;
    // Drop oldest images first until we're under budget (always keep trying even
    // if a single huge recent image alone exceeds the budget — better to ship a
    // request the provider might still trim than to give up entirely).
    for (ci, bi, payload_len) in images {
        if total <= target_total_chars {
            break;
        }
        let block = &mut contents[ci][bi];
        if let ContentBlock::Image { media_type, data } = block {
            let original_len = data.len();
            let media_type = media_type.clone();
            *block = ContentBlock::Text {
                text: format!(
                    "[Image omitted during request-size recovery: media_type={media_type}, original_base64_chars={original_len}. The request body exceeded the provider size limit; older images were dropped. Rely on adjacent browser/tool text, screenshots saved to disk, or re-open/re-screenshot if visual details are needed.]"
                ),
                cache_control: None,
            };
            total = total.saturating_sub(payload_len);
            stripped += 1;
        }
    }

    stripped
}

pub fn emergency_truncated_tool_result(content: &str, max_chars: usize) -> String {
    let original_len = content.len();
    let keep_head = max_chars / 2;
    let keep_tail = max_chars / 4;
    let head = truncate_str_boundary(content, keep_head);
    let tail = tail_str_boundary(content, keep_tail);
    let truncated_len = original_len.saturating_sub(head.len() + tail.len());
    format!(
        "{}\n\n... [{} chars truncated for context recovery] ...\n\n{}",
        head, truncated_len, tail,
    )
}

pub fn tail_str_boundary(value: &str, max_bytes: usize) -> &str {
    if value.len() <= max_bytes {
        return value;
    }
    let mut start = value.len().saturating_sub(max_bytes);
    while start < value.len() && !value.is_char_boundary(start) {
        start += 1;
    }
    &value[start..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_context_split_accounting_adds_cache_counters() {
        // Anthropic-style: input is the uncached remainder.
        assert_eq!(
            effective_context_tokens_from_usage("anthropic", 10_000, Some(300_000), Some(5_000)),
            315_000
        );
        assert_eq!(
            effective_context_tokens_from_usage("Claude", 10_000, Some(300_000), None),
            310_000
        );
    }

    #[test]
    fn effective_context_subset_accounting_does_not_double_count() {
        // OpenAI-style: prompt_tokens already includes cached tokens.
        assert_eq!(
            effective_context_tokens_from_usage("openai", 400_000, Some(390_000), None),
            400_000
        );
        // No cache info at all: pass through.
        assert_eq!(
            effective_context_tokens_from_usage("opencode-go", 396_000, None, None),
            396_000
        );
    }

    #[test]
    fn effective_context_infers_split_accounting_from_counter_shape() {
        // cache_read > input implies input can't already contain it.
        assert_eq!(
            effective_context_tokens_from_usage("unknown", 10_000, Some(500_000), None),
            510_000
        );
        // Any cache_creation implies split accounting.
        assert_eq!(
            effective_context_tokens_from_usage("unknown", 10_000, Some(2_000), Some(1_000)),
            13_000
        );
    }

    #[test]
    fn effective_context_zero_input_reports_zero() {
        assert_eq!(
            effective_context_tokens_from_usage("anthropic", 0, Some(300_000), Some(5_000)),
            0
        );
    }

    #[test]
    fn builds_compaction_prompt_with_summary_and_truncated_tool_result() {
        let summary = Summary {
            text: "prior work".to_string(),
            openai_encrypted_content: None,
            covers_up_to_turn: 1,
            original_turn_count: 1,
        };
        let message = Message::user("hello");
        let prompt = build_compaction_prompt(&[message], Some(&summary), 10_000);
        assert!(prompt.contains("## Previous Summary"));
        assert!(prompt.contains("prior work"));
        assert!(prompt.contains("**User:**"));
        assert!(prompt.contains(SUMMARY_PROMPT));
    }

    #[test]
    fn truncates_on_utf8_boundary() {
        assert_eq!(truncate_str_boundary("éabc", 1), "");
        assert_eq!(truncate_str_boundary("éabc", 2), "é");
    }

    #[test]
    fn mean_embedding_is_normalized() {
        let a = vec![1.0, 0.0];
        let b = vec![0.0, 1.0];
        let mean = mean_embedding(&[&a, &b], 2);
        let norm = (mean[0] * mean[0] + mean[1] * mean[1]).sqrt();
        assert!((norm - 1.0).abs() < 0.0001);
    }

    #[test]
    fn safe_cutoff_keeps_tool_use_with_tool_result() {
        let tool_use = Message {
            role: Role::Assistant,
            content: vec![ContentBlock::ToolUse {
                id: "call_1".to_string(),
                name: "read".to_string(),
                input: serde_json::json!({"file":"src/lib.rs"}),
                thought_signature: None,
            }],
            timestamp: None,
            tool_duration_ms: None,
        };
        let tool_result = Message {
            role: Role::User,
            content: vec![ContentBlock::ToolResult {
                tool_use_id: "call_1".to_string(),
                content: "ok".to_string(),
                is_error: None,
            }],
            timestamp: None,
            tool_duration_ms: None,
        };
        let messages = vec![
            Message::user("old"),
            tool_use,
            tool_result,
            Message::user("new"),
        ];

        assert_eq!(safe_compaction_cutoff(&messages, 2), 1);
    }

    #[test]
    fn estimates_tokens_with_large_budget_overhead() {
        let summary = Summary {
            text: "abcd".repeat(100),
            openai_encrypted_content: None,
            covers_up_to_turn: 1,
            original_turn_count: 1,
        };

        assert_eq!(estimate_compaction_tokens(Some(&summary), 0, 1000), 100);
        assert_eq!(
            estimate_compaction_tokens(Some(&summary), 0, DEFAULT_TOKEN_BUDGET),
            100 + SYSTEM_OVERHEAD_TOKENS
        );
    }

    #[test]
    fn image_token_cost_is_bounded_not_base64_length() {
        // Regression: a large base64 image payload must not be counted as ~len/4
        // tokens. Doing so inflated the estimate ~100x and caused repeated
        // back-to-back compactions.
        let huge_base64 = "A".repeat(1_400_000);
        let mut image_msg = Message::user("");
        image_msg.content = vec![ContentBlock::Image {
            media_type: "image/png".to_string(),
            data: huge_base64.clone(),
        }];

        let chars = message_char_count(&image_msg);
        // Flat per-image cost in char-equivalents, far below the raw payload.
        assert_eq!(chars, IMAGE_TOKEN_COST * CHARS_PER_TOKEN);
        assert!(
            chars < huge_base64.len() / 10,
            "image should not be charged anywhere near its base64 length"
        );

        // The token estimate for four such images stays small.
        let tokens = estimate_compaction_tokens_from_chars(chars * 4, DEFAULT_TOKEN_BUDGET);
        assert!(
            tokens < SYSTEM_OVERHEAD_TOKENS + 4 * IMAGE_TOKEN_COST + 10,
            "four images should cost ~{} tokens, got {}",
            SYSTEM_OVERHEAD_TOKENS + 4 * IMAGE_TOKEN_COST,
            tokens
        );
    }

    #[test]
    fn builds_semantic_text_from_relevant_content() {
        let message = Message {
            role: Role::User,
            content: vec![
                ContentBlock::Text {
                    text: "hello world".to_string(),
                    cache_control: None,
                },
                ContentBlock::ToolResult {
                    tool_use_id: "call_1".to_string(),
                    content: "tool output".to_string(),
                    is_error: None,
                },
            ],
            timestamp: None,
            tool_duration_ms: None,
        };

        assert_eq!(semantic_message_text(&message), "hello world");
        assert_eq!(semantic_goal_text(&[message]), "hello world tool output");
        assert_eq!(semantic_cache_key("stable"), semantic_cache_key("stable"));
    }

    #[test]
    fn builds_emergency_summary_with_tools_and_files() {
        let messages = vec![
            Message {
                role: Role::Assistant,
                content: vec![ContentBlock::ToolUse {
                    id: "call_1".to_string(),
                    name: "read".to_string(),
                    input: serde_json::json!({"file":"src/lib.rs"}),
                    thought_signature: None,
                }],
                timestamp: None,
                tool_duration_ms: None,
            },
            Message::user("Edited src/compaction.rs and Cargo.toml, ignored https://example.com"),
        ];

        let summary =
            build_emergency_summary_text(Some("previous"), 2, 201_000, 200_000, &messages);
        assert!(summary.contains("previous"));
        assert!(summary.contains("2 messages were dropped"));
        assert!(summary.contains("Tools used: read"));
        assert!(summary.contains("Files referenced: Cargo.toml, src/compaction.rs"));
        assert!(!summary.contains("https://example.com"));
    }

    #[test]
    fn emergency_truncation_is_utf8_safe() {
        let original = format!("{}middle{}", "é".repeat(20), "尾".repeat(20));
        let truncated = emergency_truncated_tool_result(&original, 25);
        assert!(truncated.contains("chars truncated for context recovery"));
        assert!(truncated.is_char_boundary(truncated.len()));
    }

    #[test]
    fn emergency_truncation_replaces_large_images_with_text_marker() {
        let mut messages = vec![Message {
            role: Role::User,
            content: vec![ContentBlock::Image {
                media_type: "image/png".to_string(),
                data: "a".repeat(2048),
            }],
            timestamp: None,
            tool_duration_ms: None,
        }];

        let truncated = emergency_truncate_large_payloads(&mut messages, 4000, 1024);
        assert_eq!(truncated, 1);
        match &messages[0].content[0] {
            ContentBlock::Text { text, .. } => {
                assert!(text.contains("Image omitted during emergency context recovery"));
                assert!(text.contains("original_base64_chars=2048"));
            }
            other => panic!("expected image to be replaced with text marker, got {other:?}"),
        }
    }

    #[test]
    fn detects_request_payload_too_large_errors() {
        assert!(is_request_payload_too_large_error(
            "Anthropic API error (413 Payload Too Large): {\"error\":{\"type\":\"request_too_large\",\"message\":\"Request exceeds the maximum size\"}}"
        ));
        assert!(is_request_payload_too_large_error(
            "413 Request Entity Too Large"
        ));
        assert!(is_request_payload_too_large_error("request too large"));
        // Not a payload error — should not match.
        assert!(!is_request_payload_too_large_error(
            "rate limit exceeded, retry after 20s"
        ));
        // Embedded digits must not trip the standalone 413 check.
        assert!(!is_request_payload_too_large_error(
            "model version 4130 is unavailable"
        ));
    }

    fn image_msg(data_len: usize) -> Message {
        Message {
            role: Role::User,
            content: vec![ContentBlock::Image {
                media_type: "image/png".to_string(),
                data: "a".repeat(data_len),
            }],
            timestamp: None,
            tool_duration_ms: None,
        }
    }

    #[test]
    fn strip_large_images_drops_oldest_until_under_budget() {
        // Four 1000-char images = 4000 total; budget 2500 should drop the two
        // oldest (leaving 2000 <= 2500), keeping the two most recent.
        let mut messages = vec![
            image_msg(1000),
            image_msg(1000),
            image_msg(1000),
            image_msg(1000),
        ];

        let stripped = emergency_strip_large_images(&mut messages, 2500);
        assert_eq!(stripped, 2);
        // Oldest two replaced with text markers.
        assert!(matches!(messages[0].content[0], ContentBlock::Text { .. }));
        assert!(matches!(messages[1].content[0], ContentBlock::Text { .. }));
        // Most recent two preserved as images.
        assert!(matches!(messages[2].content[0], ContentBlock::Image { .. }));
        assert!(matches!(messages[3].content[0], ContentBlock::Image { .. }));
        if let ContentBlock::Text { text, .. } = &messages[0].content[0] {
            assert!(text.contains("Image omitted during request-size recovery"));
            assert!(text.contains("original_base64_chars=1000"));
        }
    }

    #[test]
    fn strip_large_images_noop_when_under_budget() {
        let mut messages = vec![image_msg(500), image_msg(500)];
        let stripped = emergency_strip_large_images(&mut messages, 4000);
        assert_eq!(stripped, 0);
        assert!(matches!(messages[0].content[0], ContentBlock::Image { .. }));
        assert!(matches!(messages[1].content[0], ContentBlock::Image { .. }));
    }

    #[test]
    fn strip_large_images_strips_all_when_single_image_exceeds_budget() {
        // Even a lone over-budget image is stripped (better than re-sending an
        // oversized request that the provider will reject again).
        let mut messages = vec![image_msg(8000)];
        let stripped = emergency_strip_large_images(&mut messages, 2000);
        assert_eq!(stripped, 1);
        assert!(matches!(messages[0].content[0], ContentBlock::Text { .. }));
    }

    // [Slice 6] Tests for ContextProjection
    #[test]
    fn test_context_projection_empty() {
        let config = ContextProjectionConfig::new();
        let projection = ContextProjection::compute(&[], &config, &None);
        assert_eq!(projection.decisions.len(), 0);
        assert_eq!(projection.messages_kept, 0);
        assert_eq!(projection.messages_projected, 0);
        assert_eq!(projection.summary_references, 0);
    }

    #[test]
    fn test_context_projection_no_messages() {
        let config = ContextProjectionConfig::new();
        let projection = ContextProjection::compute(&[Message::user("test")], &config, &None);
        assert_eq!(projection.decisions.len(), 1);
        assert_eq!(projection.decisions[0], ProjectionDecision::Keep);
        assert_eq!(projection.messages_kept, 1);
        assert_eq!(projection.messages_projected, 0);
        assert_eq!(projection.summary_references, 0);
    }

    #[test]
    fn test_context_projection_apply() {
        let config = ContextProjectionConfig::new();
        let original_messages = vec![Message::user("Hello"), Message::user("World")];
        let projection = ContextProjection::compute(&original_messages, &config, &None);
        let projected = apply_context_projection(&original_messages, &projection);

        assert_eq!(projected.len(), 2);
        assert!(
            matches!(&projected[0].content[0], ContentBlock::Text { text, .. } if text == "Hello")
        );
        assert!(
            matches!(&projected[1].content[0], ContentBlock::Text { text, .. } if text == "World")
        );
    }

    #[test]
    fn test_context_projection_apply_with_placeholder() {
        let config = ContextProjectionConfig::new();
        // For Slice 6, we don't actually create placeholders yet, but we can test the structure
        let original_messages = vec![Message::user("Hello"), Message::user("World")];
        let projection = ContextProjection::compute(&original_messages, &config, &None);
        let projected = apply_context_projection(&original_messages, &projection);

        // Should be identical since no projections are made in Slice 6
        assert_eq!(projected.len(), original_messages.len());
        for i in 0..original_messages.len() {
            assert_eq!(
                projected[i].content.len(),
                original_messages[i].content.len()
            );
        }
    }

    // [Slice 7] Tests for superseded read detection
    fn read_tool_use(id: &str, path: &str, selector: Option<(&str, u64)>) -> Message {
        let mut input = serde_json::json!({"file_path": path});
        if let Some((key, value)) = selector {
            input[key] = serde_json::json!(value);
        }
        Message {
            role: Role::Assistant,
            content: vec![ContentBlock::ToolUse {
                id: id.to_string(),
                name: "read".to_string(),
                input,
                thought_signature: None,
            }],
            timestamp: None,
            tool_duration_ms: None,
        }
    }

    fn tool_result_msg(id: &str, content: &str) -> Message {
        Message {
            role: Role::User,
            content: vec![ContentBlock::ToolResult {
                tool_use_id: id.to_string(),
                content: content.to_string(),
                is_error: None,
            }],
            timestamp: None,
            tool_duration_ms: None,
        }
    }

    #[test]
    fn test_superseded_read_marks_older_read_of_same_path() {
        // Zero-protection config so every message is eligible.
        let config = ContextProjectionConfig::default();
        let content_v1 = "fn old() {}".repeat(100);
        let content_v2 = "fn new() {}".repeat(100);
        let messages = vec![
            Message::user("start"),
            read_tool_use("r1", "src/lib.rs", None),
            tool_result_msg("r1", &content_v1),
            read_tool_use("r2", "src/lib.rs", None),
            tool_result_msg("r2", &content_v2),
        ];

        let candidates = collect_prune_candidates(&messages, &config, &None);
        let superseded: Vec<_> = candidates
            .iter()
            .filter(|c| c.reason == "superseded_read")
            .collect();
        assert_eq!(superseded.len(), 1, "expected one superseded read");
        // The older read's content-bearing result message (index 2) is the target.
        assert_eq!(superseded[0].message_index, 2);
        assert!(superseded[0].estimated_token_savings > 0);
    }

    #[test]
    fn test_superseded_read_requires_selector_free_newer_read() {
        let config = ContextProjectionConfig::default();
        let big = "x".repeat(2000);
        let messages = vec![
            read_tool_use("r1", "src/lib.rs", None),
            tool_result_msg("r1", &big),
            // Newer read has a line selector, so it does NOT supersede.
            read_tool_use("r2", "src/lib.rs", Some(("start_line", 10))),
            tool_result_msg("r2", &big),
        ];

        let candidates = collect_prune_candidates(&messages, &config, &None);
        assert!(
            candidates.iter().all(|c| c.reason != "superseded_read"),
            "selector-based newer read must not supersede the older whole-file read"
        );
    }

    #[test]
    fn test_superseded_read_respects_below_min_savings() {
        let mut config = ContextProjectionConfig::default();
        config.min_prune_savings = 1_000_000;
        let messages = vec![
            read_tool_use("r1", "src/lib.rs", None),
            tool_result_msg("r1", "small"),
            read_tool_use("r2", "src/lib.rs", None),
            tool_result_msg("r2", "small"),
        ];
        let candidates = collect_prune_candidates(&messages, &config, &None);
        assert!(candidates.iter().all(|c| c.reason != "superseded_read"));
    }

    fn bash_tool_use(id: &str, command: &str) -> Message {
        Message {
            role: Role::Assistant,
            content: vec![ContentBlock::ToolUse {
                id: id.to_string(),
                name: "bash".to_string(),
                input: serde_json::json!({"command": command}),
                thought_signature: None,
            }],
            timestamp: None,
            tool_duration_ms: None,
        }
    }

    fn error_result_msg(id: &str, content: &str) -> Message {
        Message {
            role: Role::User,
            content: vec![ContentBlock::ToolResult {
                tool_use_id: id.to_string(),
                content: content.to_string(),
                is_error: Some(true),
            }],
            timestamp: None,
            tool_duration_ms: None,
        }
    }

    // [Block 1] Duplicate-tool pruning must prune the OLDER occurrence,
    // keeping the newest result in context.
    #[test]
    fn test_duplicate_tool_prunes_older_keeps_newer() {
        let config = ContextProjectionConfig::default();
        let big = "x".repeat(400);
        let messages = vec![
            bash_tool_use("old", "ls -la"),
            tool_result_msg("old", &big),
            bash_tool_use("new", "ls -la"),
            tool_result_msg("new", &big),
        ];

        let candidates = collect_prune_candidates(&messages, &config, &None);
        let dups: Vec<_> = candidates
            .iter()
            .filter(|c| c.reason == "duplicate_tool")
            .collect();
        assert_eq!(dups.len(), 1, "expected one duplicate-tool candidate");
        // Index 0 is the OLDER tool use; the newer one (index 2) must be kept.
        assert_eq!(dups[0].message_index, 0);
    }

    // [Block 2] Errored tool inputs are purged after 4 subsequent turns; the
    // candidate targets the ToolUse message (input), not the ToolResult.
    #[test]
    fn test_errored_input_purged_after_four_turns() {
        let config = ContextProjectionConfig::default();
        let long_cmd = "echo ".to_string() + &"y".repeat(400);
        let mut messages = vec![
            bash_tool_use("e1", &long_cmd),
            error_result_msg("e1", "permission denied"),
        ];
        for i in 0..4 {
            messages.push(Message::user(&format!("turn {i}")));
        }

        let candidates = collect_prune_candidates(&messages, &config, &None);
        let errored: Vec<_> = candidates
            .iter()
            .filter(|c| c.reason == "errored_input")
            .collect();
        assert_eq!(errored.len(), 1, "expected one errored-input candidate");
        // Index 0 is the ToolUse whose INPUT is purged; the error ToolResult
        // (index 1) stays intact.
        assert_eq!(errored[0].message_index, 0);
        assert!(errored[0].estimated_token_savings > 0);
    }

    #[test]
    fn test_errored_input_not_purged_before_four_turns() {
        let config = ContextProjectionConfig::default();
        let long_cmd = "echo ".to_string() + &"y".repeat(400);
        let messages = vec![
            bash_tool_use("e1", &long_cmd),
            error_result_msg("e1", "permission denied"),
            Message::user("turn 0"),
            Message::user("turn 1"),
        ];

        let candidates = collect_prune_candidates(&messages, &config, &None);
        assert!(candidates.iter().all(|c| c.reason != "errored_input"));
    }

    // [Block 7] Projection compute emits Placeholder decisions for prune
    // candidates instead of keeping everything.
    #[test]
    fn test_context_projection_emits_placeholders_for_prune_candidates() {
        let config = ContextProjectionConfig::default();
        let content_v1 = "fn old() {}".repeat(100);
        let content_v2 = "fn new() {}".repeat(100);
        let messages = vec![
            Message::user("start"),
            read_tool_use("r1", "src/lib.rs", None),
            tool_result_msg("r1", &content_v1),
            read_tool_use("r2", "src/lib.rs", None),
            tool_result_msg("r2", &content_v2),
        ];

        let projection = ContextProjection::compute(&messages, &config, &None);
        // The superseded read's content-bearing result (index 2) is projected.
        assert!(matches!(
            projection.decisions[2],
            ProjectionDecision::Placeholder { .. }
        ));
        assert!(projection.messages_projected >= 1);
        assert!(projection.estimated_tokens_saved > 0);
        // Newer content is kept.
        assert!(matches!(projection.decisions[4], ProjectionDecision::Keep));
    }

    // [Block 6] Candidates inside the cache-warm suffix are skipped.
    #[test]
    fn test_cache_warm_suffix_guard_skips_candidates() {
        let mut config = ContextProjectionConfig::default();
        // Protect a huge suffix: every message sits in the warm prefix.
        config.protect_tail_tokens = 0;
        config.cache_warm_suffix_tokens = 10_000_000;
        let big = "x".repeat(400);
        let messages = vec![
            bash_tool_use("old", "ls -la"),
            tool_result_msg("old", &big),
            bash_tool_use("new", "ls -la"),
            tool_result_msg("new", &big),
        ];

        let candidates = collect_prune_candidates(&messages, &config, &None);
        assert!(candidates.is_empty());
    }

    // [Slice 8] Tests for shake
    fn shake_result_msg(id: &str, body: String) -> Message {
        Message {
            role: Role::User,
            content: vec![ContentBlock::ToolResult {
                tool_use_id: id.to_string(),
                content: body,
                is_error: None,
            }],
            timestamp: None,
            tool_duration_ms: None,
        }
    }

    fn big_fenced_block(fill: &str) -> String {
        format!("```rust\n{}\n```", fill)
    }

    #[test]
    fn test_shake_config_presets() {
        let auto = ShakeConfig::default_auto();
        assert_eq!(auto.protect_tokens, 16_000);
        assert_eq!(auto.min_savings, 4_000);
        assert!(auto.protected_tools.contains(&"skill".to_string()));
        assert!(auto.protected_tools.contains(&"skill_read".to_string()));
        assert!(
            auto.protected_tools
                .contains(&"artifact_recovery".to_string())
        );

        let manual = ShakeConfig::aggressive_manual();
        assert_eq!(manual.protect_tokens, 4_000);
        assert_eq!(manual.min_savings, 0);
        assert!(manual.protected_tools.contains(&"skill".to_string()));
        assert!(manual.protected_tools.contains(&"skill_read".to_string()));
        assert!(
            !manual
                .protected_tools
                .contains(&"artifact_recovery".to_string())
        );

        let rescue = ShakeConfig::rescue();
        assert_eq!(rescue.protect_tokens, 0);
        assert_eq!(rescue.min_savings, 0);
        assert!(
            rescue
                .protected_tools
                .contains(&"artifact_recovery".to_string())
        );
    }

    #[test]
    fn test_shake_detects_fenced_code_block() {
        let fill = "let x = 1;\n".repeat(200); // >1600 chars
        let block = big_fenced_block(&fill);
        let body = format!("header\n{block}\ntrailer");
        let messages = vec![shake_result_msg("t1", body)];

        let regions = collect_shake_regions(&messages, &ShakeConfig::rescue());
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].content, block);
        assert_eq!(regions[0].estimated_tokens, block.len() / CHARS_PER_TOKEN);
        assert_eq!(regions[0].tool_use_id.as_deref(), Some("t1"));
        // Byte range must slice exactly the detected block.
        let ContentBlock::ToolResult { content, .. } = &messages[0].content[0] else {
            panic!("expected tool result");
        };
        assert_eq!(&content[regions[0].range.clone()], &block);
    }

    #[test]
    fn test_shake_rejects_unterminated_fenced_block() {
        let fill = "let x = 1;\n".repeat(200);
        let body = format!("```rust\n{fill}\n(no closing fence)");
        let messages = vec![shake_result_msg("t1", body)];
        let regions = collect_shake_regions(&messages, &ShakeConfig::rescue());
        assert!(regions.is_empty());
    }

    #[test]
    fn test_shake_detects_top_level_xml() {
        let fill = "<item>data</item>\n".repeat(200);
        let body = format!("pre\n<output>\n{fill}</output>\npost");
        let messages = vec![shake_result_msg("t1", body.clone())];
        let regions = collect_shake_regions(&messages, &ShakeConfig::rescue());
        assert_eq!(regions.len(), 1);
        assert!(regions[0].content.starts_with("<output>"));
        assert!(regions[0].content.ends_with("</output>"));
        // Byte range must match the content.
        assert_eq!(&body[regions[0].range.clone()], regions[0].content);
    }

    #[test]
    fn test_shake_ignores_uppercase_and_attribute_tags() {
        let fill = "data\n".repeat(400);
        let body = format!("<Output>\n{fill}</Output>");
        let messages = vec![shake_result_msg("t1", body)];
        let regions = collect_shake_regions(&messages, &ShakeConfig::rescue());
        assert!(regions.is_empty());
    }

    #[test]
    fn test_shake_minimum_size_floor() {
        let body = big_fenced_block("tiny");
        let messages = vec![shake_result_msg("t1", body)];
        let regions = collect_shake_regions(&messages, &ShakeConfig::rescue());
        assert!(regions.is_empty(), "sub-1600-char blocks are ineligible");
    }

    #[test]
    fn test_shake_respects_protected_tail_and_tools() {
        let fill = "let x = 1;\n".repeat(200);
        let body = big_fenced_block(&fill);
        let messages = vec![shake_result_msg("t1", body)];

        // Protected tail: huge protect_tokens keeps everything.
        let mut cfg = ShakeConfig::rescue();
        cfg.protect_tokens = 10_000_000;
        assert!(collect_shake_regions(&messages, &cfg).is_empty());

        // Protected tool: pair the result with a protected tool use.
        let mut msgs = vec![
            Message {
                role: Role::Assistant,
                content: vec![ContentBlock::ToolUse {
                    id: "t1".to_string(),
                    name: "skill".to_string(),
                    input: serde_json::json!({}),
                    thought_signature: None,
                }],
                timestamp: None,
                tool_duration_ms: None,
            },
            shake_result_msg("t1", big_fenced_block(&fill)),
        ];
        assert!(collect_shake_regions(&msgs, &ShakeConfig::rescue()).is_empty());
        let _ = &mut msgs;
    }

    #[test]
    fn test_apply_shake_regions_descending_offsets_non_destructive() {
        let fill_a = "a".repeat(1700);
        let fill_b = "b".repeat(1700);
        let block_a = big_fenced_block(&fill_a);
        let block_b = big_fenced_block(&fill_b);
        let body = format!("intro\n{block_a}\nmiddle\n{block_b}\noutro");
        let content_before = body.clone();
        let messages = vec![shake_result_msg("t1", body)];

        let regions = collect_shake_regions(&messages, &ShakeConfig::rescue());
        assert_eq!(regions.len(), 2);

        let shaken = apply_shake_regions(&messages, &regions);
        let ContentBlock::ToolResult { content, .. } = &shaken[0].content[0] else {
            panic!("expected tool result");
        };
        assert!(content.contains("intro"));
        assert!(content.contains("middle"));
        assert!(content.contains("outro"));
        assert!(content.contains("[shake:"));
        assert!(!content.contains(&fill_a));
        assert!(!content.contains(&fill_b));
        assert_eq!(content.matches("[shake:").count(), 2);

        // Original messages untouched (non-destructive).
        let ContentBlock::ToolResult {
            content: original, ..
        } = &messages[0].content[0]
        else {
            panic!("expected tool result");
        };
        assert_eq!(*original, content_before);
    }
}
