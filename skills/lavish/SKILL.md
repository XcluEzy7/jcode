---
name: lavish
description: Turn complex or visual agent responses into rich, reviewable HTML artifacts the user can annotate and send feedback on, using the jcode-lavish MCP server. Use when about to give a plan, comparison, diagram, table, code diff, report, or anything easier to grasp visually than as prose.
license: MIT
metadata:
  author: jcode
  argument-hint: <what the artifact should show>
---

# Lavish Editor (jcode-lavish MCP)

Lavish Editor helps agents turn rich HTML artifacts into collaborative human
review surfaces. The jcode-lavish MCP server exposes lavish-axi operations as
native tools, so the agent gets real-time feedback without parsing CLI output.

## How to use

Use the MCP tools prefixed with `mcp__jcode-lavish__`:

| Tool | Purpose |
|---|---|
| `mcp__jcode-lavish__lavish_open` | Open an HTML artifact for review, get the tailnet URL |
| `mcp__jcode-lavish__lavish_poll` | Long-poll for user feedback (annotations, chat, layout fixes) |
| `mcp__jcode-lavish__lavish_reply` | Send agent reply to browser, re-enable human sends |
| `mcp__jcode-lavish__lavish_end` | End the session (agent-initiated) |
| `mcp__jcode-lavish__lavish_export` | Export standalone HTML |
| `mcp__jcode-lavish__lavish_share` | Share to ht-ml.app |
| `mcp__jcode-lavish__lavish_playbook` | List or show playbooks (READ BEFORE writing HTML) |
| `mcp__jcode-lavish__lavish_design` | Show design guidance, CDN and Mermaid snippets |
| `mcp__jcode-lavish__lavish_stop` | Stop the background server |

The MCP server automatically sets tailnet env vars (LAVISH_AXI_HOST,
LAVISH_AXI_LINK_HOST, LAVISH_AXI_ALLOWED_HOSTS). You never need to manage
env vars or call `npx -y lavish-axi` directly.

## Disambiguation: this is NOT other skills

This skill is specifically about the **lavish-axi** interactive HTML artifact
review with human annotation feedback. It is NOT:
- `agentation` (rendered-UI feedback for existing apps)
- `create-artifact` (React component rendering inside the executor)
- `impeccable` (frontend design critique)
- `plannotator` (plan annotation/review in browser)
- `prototype` (throwaway design prototypes)

If the user asks for "review my plan visually" or "show me an HTML artifact",
use Lavish. If they ask for "annotate my PR" or "review my code", do NOT use
Lavish.

## CRITICAL: Polling is how you receive feedback

The browser shows "Your agent is not listening" when no poll is active. You
MUST call `lavish_poll` after `lavish_open`. The poll blocks until the user
sends feedback or ends the session.

**Never leave the user waiting without a poll running.**

## Request

$ARGUMENTS

If the request above is non-empty, the user invoked `/lavish` explicitly.
Build an HTML artifact for that request now. If empty, infer what to visualize
from the conversation.

## When to use

Use Lavish when the user asks for a visual artifact, HTML explainer, interactive
prototype, review surface, product or technical plan, comparison, report, or
browser-based feedback loop.

## Before writing HTML: read the playbooks

Before writing any HTML artifact, call these tools to get guidance:

1. `mcp__jcode-lavish__lavish_playbook` — list available playbooks
2. `mcp__jcode-lavish__lavish_design` — show design guidance and snippets

Open each matching playbook before writing HTML. Known playbook IDs:
`diagram`, `table`, `comparison`, `plan`, `code`, `input`, `slides`.

## Workflow

1. Read playbooks and design guidance:
   - Call `lavish_playbook` (no args) to list playbooks
   - Call `lavish_design` to get design guidance

2. Create the HTML artifact (default location `.lavish/<name>.html` in the
   working directory).

3. Open the review session:
   - Call `lavish_open` with `html_file` path
   - Report the returned tailnet URL to the user so they can access it from
     any device

4. **Immediately** poll for feedback (do NOT skip this step):
   - Call `lavish_poll` with the `html_file` path
   - On the first poll, include `agent_reply` with a one-line summary of what
     you built and what to review first
   - The poll blocks until the user acts — leave it running
   - If it returns feedback, apply the user's prompts and fixes

5. Apply feedback, then call `lavish_poll` again with `agent_reply` to keep
   the conversation going.

6. Call `lavish_end` when the review is finished.

7. After `Send & End` from the browser, stop polling and deliver remaining
   updates in chat. Do not reopen uninvited.

## Visual guidance

- Use visual hierarchy to make the most important decisions, risks,
  tradeoffs, and next actions obvious at a glance
- Use visual structure: sections, cards, tables, diagrams, annotated
  snippets, side-by-side comparisons instead of long prose
- Choose typography, spacing, color, and layout deliberately
- Prevent horizontal overflow: nested grid/flex children need
  minmax(0, 1fr) tracks and min-width: 0
- Show existing UI instead of describing it in prose
