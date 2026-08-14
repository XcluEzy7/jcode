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
# jj (colocated repo)
jj workspace create <agent-label> ../jcode-<agent-label>

# plain git equivalent
git worktree add ../jcode-<agent-label> -b solu-jcode-<agent-label>
```

Examples:
```bash
jj workspace create tui-refactor ../jcode-tui-refactor
jj workspace create provider-fix ../jcode-provider-fix
```

The workspace directory should be a sibling of the main repo, not inside it.

## Branch naming

- Parent branch: `solu-jcode`
- Child branches: `solu-jcode-<agent-label>` (e.g. `solu-jcode-tui-refactor`)
- The agent-label should match the workspace name for traceability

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

The coordinator owns the merge:

```bash
# After all agents complete and push their child branches
git checkout solu-jcode
git merge solu-jcode-<agent-label-1>
git merge solu-jcode-<agent-label-2>

# Resolve any conflicts at the coordinator level
# Run full quality gate after all merges
just quality

# Rebaseline ratchets if needed
scripts/check_guardrails.sh --fix
```

### Merge order

1. Merge the smallest, most isolated change first
2. Run `cargo check` after each merge to catch breakage early
3. Run `just quality` after the final merge
4. Push the merged result to `origin/solu-jcode`

## Cleanup

After a child branch is merged:

```bash
# jj
jj workspace forget <agent-label>

# plain git
git worktree remove ../jcode-<agent-label>
git branch -d solu-jcode-<agent-label>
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
- **Auto-merging shared files**: Conflicts in shared files (wire.rs, mod.rs,
  commands.rs) require human or coordinator review.
- **Ratchet updates per agent**: Each agent updating ratchets independently
  causes merge conflicts on budget JSON files. Only the coordinator updates
  ratchets after all merges.
- **Forgetting to clean up**: Stale workspaces consume disk and confuse future
  agents. Remove them after merge.
