# Lavish-AXI (lavish)

## Overview

Lavish-AXI is an Agent-eXternal Interface (AXI) CLI that creates an interactive
HTML artifact review loop between agent and human. The agent writes an HTML
file, lavish-axi opens it in a local browser with annotation/chat/feedback
controls, the human annotates and queues feedback, and the agent polls to
receive structured responses.

- **Repository**: https://github.com/kunchenguid/lavish-axi
- **License**: MIT
- **Install**: Skill-based CLI via `npx -y lavish-axi <html-file>` (no global
  install required)

## Integration approach: Skill + CLI

Installed as a global jcode skill at `~/.jcode/skills/lavish/SKILL.md`. The
skill teaches the agent to invoke `npx -y lavish-axi` on demand. No native
jcode code changes were needed.

### Why skill + CLI over native

- Lavish is complex and actively maintained (layout detection, Mermaid-to-
  Excalidraw, live reload, export/share, annotation anchoring, session lifecycle)
- Designed for agent ergonomics: TOON output, long-polling, contextual disclosure
- Zero setup: `npx -y lavish-axi` runs on demand
- Complements jcode's existing `browser`, `side_panel`, and `create-artifact` tools

## Network configuration

Lavish binds to loopback (`127.0.0.1`) by default. To make it available on the
tailnet, set these environment variables before launching:

```bash
export LAVISH_AXI_HOST=<your-tailnet-ip>
export LAVISH_AXI_LINK_HOST=<your-tailnet-ip>
export LAVISH_AXI_ALLOWED_HOSTS="<your-tailnet-ip>"
```

- `LAVISH_AXI_HOST`: binds the server to the tailnet IP
- `LAVISH_AXI_LINK_HOST`: ensures generated session links use the tailnet IP
- `LAVISH_AXI_ALLOWED_HOSTS`: allows the Host header check to pass for the
  tailnet IP (defends against DNS rebinding)

Find your tailnet IP with `ip addr show | grep 'inet ' | grep -v '127.0.0.1'`
or `tailscale ip -4`.

### Security note

Binding beyond loopback exposes an unauthenticated server that can read and
serve arbitrary local files. Only bind to a trusted network like a Tailscale
tailnet.

## Usage

The `lavish` wrapper script at `~/.local/bin/lavish` handles tailnet binding
automatically. Always use it instead of calling `npx -y lavish-axi` directly.

```bash
# Agent writes HTML artifact, then opens it for review
lavish artifact.html

# Agent polls for human feedback (long-poll, no timeout)
lavish poll artifact.html

# Agent ends the session
lavish end artifact.html

# Export a portable standalone HTML
lavish export artifact.html

# Share to ht-ml.app
lavish share artifact.html

# Read playbooks and design guidance BEFORE writing HTML
lavish playbook          # list available playbooks
lavish playbook <id>     # show one playbook
lavish design            # show design guidance, CDN and Mermaid snippets
```

## Skill invocation

In jcode, the skill is available as `/lavish`. The agent can also self-trigger
it when it recognizes a task better shown visually (plans, comparisons, diagrams,
reports, code diffs).
