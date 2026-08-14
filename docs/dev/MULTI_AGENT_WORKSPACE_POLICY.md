# Multi-Agent Workspace Policy

## Purpose

When more than one agent works on the same branch simultaneously, each agent
must operate in its own workspace (jj workspace = git worktree). Sharing a
single working tree causes git index locks, pre-push hook failures from mixed
changes, agents reverting each other's work, and unreliable quality gate
results.

## When to use workspaces

- Two or more agents are assigned work on the same branch (`solu-jcode`)
- A coordinator spawns subagents that will make file changes
- Any scenario where two agents might `git add` or `cargo build` at the same time

A single agent working alone does not need a workspace.

## Creating workspaces

Each agent gets its own workspace with a descriptive label:

```bash
# jj (default)
jj workspace create <agent-label> ../jcode-<agent-label>
```

Examples:
```bash
jj workspace create tui-refactor ../jcode-tui-refactor
jj workspace create provider-fix ../jcode-provider-fix
```

The workspace directory should be a sibling of the main repo, not inside it.

## Branch naming

- Parent branch: `solu-jcode`
- Child bookmarks: `solu-jcode-<agent-label>` (e.g. `solu-jcode-tui-refactor`)
- The agent-label should match the workspace name for traceability
- In jj, branches are bookmarks; use `jj bookmark create` not `git branch`

## Commit attribution

Every commit by a subagent must include an `Agent:` trailer so commits are
traceable to the agent that made them. The coordinator does not use the trailer.

### Format

```bash
jj describe -m "feat: add context recall tool

Agent: duckling"
```

### Querying

```bash
# All commits by a specific agent
jj log -r 'description("Agent: duckling")'

# Git equivalent
git log --grep='Agent: duckling'
```

### Rules

- The coordinator (root session) never uses the trailer
- Subagents always include the trailer, even for doc-only changes
- The agent label must match the workspace name
- If an agent makes multiple commits in one session, each gets the trailer

## Commit granularity

One commit per logical change, not per file. The goal is reviewable, revertible
commits that each tell a self-contained story.

### Good

- `feat: add DynamicCompactionConfig type with validation` — one concept
- `test: add protocol roundtrip for dynamic compaction config` — one test group
- `docs: initialize DOX framework hierarchy` — one doc initiative

### Bad

- 15 commits each touching one file of the same feature — noise, not signal
- One giant commit with 31 files — hard to review, hard to revert
- Splitting a struct definition from its impl just to keep commits small

### Rule of thumb

If a reviewer reading the commit message alone can understand what changed and
why, without reading the diff, the commit is the right size. If the message
needs to say "and also..." more than once, split it.

## jj GitOps workflow

This repo uses jj as the default VCS in colocated mode (jj + git interop).

### Subagent workflow

```bash
# 1. Coordinator creates workspace and bookmark
jj workspace create duckling ../jcode-duckling
cd ../jcode-duckling
jj bookmark set solu-jcode-duckling -r @-

# 2. Subagent works and commits with attribution
jj describe -m "feat: add provider metadata struct

Agent: duckling"
jj new -m "test: add provider metadata roundtrip tests

Agent: duckling"

# 3. Subagent pushes
jj bookmark push solu-jcode-duckling

# 4. Coordinator merges back
cd ../jcode  # main workspace
jj bookmark pull solu-jcode-duckling
jj new solu-jcode @-  # new change on top
jj absorb  # or manual squash/rebase as needed

# 5. Coordinator runs quality gate
just quality

# 6. Coordinator pushes merged result
git push origin solu-jcode
```

### Coordinator merge rules

- Use `jj squash` or `jj absorb` to consolidate subagent commits when they are
  too granular (multiple commits for one concept)
- Use `jj split` to break up a subagent commit that mixes concerns
- After all merges, run `just quality` before pushing
- Only the coordinator updates ratchet budgets and pushes to `origin/solu-jode`

## File ownership

DOX boundaries are the ownership contract. Each agent works within the AGENTS.md
subtree that owns its task:

- An agent working on TUI stays in `crates/jcode-tui/`
- An agent working on providers stays in `crates/jcode-provider-*/`
- An agent working on the CLI stays in `src/`

If a task spans multiple subtrees, the coordinator splits it into per-subtree
subtasks and assigns each to an agent scoped to that subtree.

### Shared file conflicts

When two agents must edit the same file (e.g. `crates/jcode-protocol/src/wire.rs`):

1. **Extract first**: The coordinator extracts the new code into a new module
   or file before spawning agents. Agents then edit their own files.
2. **Serialize**: The coordinator assigns the shared-file edit to one agent,
   waits for completion, then assigns dependent work to others.
3. **Never merge blindly**: If two agents edited the same file, the coordinator
   reviews the diff manually before merging. Do not auto-merge conflicting
   changes to shared files.

## Pre-commit hook isolation

Each workspace has its own working tree, so pre-commit hooks (prek) run against
only that agent's changes. This eliminates the failure mode where one agent's
unstaged changes cause another agent's commit to fail formatting or quality
checks.

Ratchet budget updates (`scripts/check_*_budget.py --update`) should be done by
the coordinator after merging all child branches, not by individual agents.

## Merge strategy

The coordinator owns the merge. With jj:

```bash
# After all subagents complete and push their bookmarks
# Pull all subagent bookmarks
jj bookmark pull solu-jcode-duckling
jj bookmark pull solu-jcode-kikazaru

# Merge into main bookmark
jj new solu-jcode @-
jj absorb  # auto-absorb subagent changes into appropriate commits

# Resolve any conflicts at the coordinator level
# Run full quality gate after all merges
just quality

# Rebaseline ratchets if needed
scripts/check_guardrails.sh --fix

# Push merged result
git push origin solu-jcode
```

### Merge order

1. Merge the smallest, most isolated change first
2. Run `cargo check` after each merge to catch breakage early
3. Run `just quality` after the final merge
4. Push the merged result to `origin/solu-jcode`

## Cleanup

After a child bookmark is merged:

```bash
# Forget the workspace
jj workspace forget <agent-label>

# Delete the child bookmark
jj bookmark delete solu-jcode-<agent-label>
```

Do not forget a workspace while an agent is still using it.

## Swarm integration

jcode's swarm can spawn agents into workspaces automatically. When using swarm:

- The coordinator assigns tasks with file-scope constraints
- Each spawned worker operates in its own workspace
- Workers report back via `swarm report`
- The coordinator merges results and cleans up workspaces

If swarm workspace creation is not available, the coordinator creates
workspaces manually before spawning workers.

## Anti-patterns

- **Multiple agents in the same tree**: Causes index locks, hook failures, lost
  work. Always use workspaces.
- **Missing Agent: trailer**: A subagent commit without the trailer is
  untraceable. Always include it.
- **Micro-commits**: Splitting a single concept across multiple commits just
  to keep them small creates noise. One commit per logical change.
- **Mega-commits**: One commit touching 31 files across 5 modules is hard to
  review and revert. Split by concept, not by file.
- **Auto-merging shared files**: Conflicts in shared files (wire.rs, mod.rs,
  commands.rs) require human or coordinator review.
- **Ratchet updates per agent**: Each agent updating ratchets independently
  causes merge conflicts on budget JSON files. Only the coordinator updates
  ratchets after all merges.
- **Forgetting to clean up**: Stale workspaces consume disk and confuse future
  agents. Remove them after merge.
