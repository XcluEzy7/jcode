# jcode-lavish MCP Server

Lightweight MCP server that wraps [lavish-axi](https://github.com/kunchenguid/lavish-axi)
and exposes its operations as native jcode tools via the MCP stdio protocol.

## Setup

### 1. Install the MCP server

```bash
# Copy the server to your jcode MCP servers directory
mkdir -p ~/.jcode/mcp-servers/jcode-lavish
cp mcp-servers/jcode-lavish/index.js ~/.jcode/mcp-servers/jcode-lavish/index.js
chmod +x ~/.jcode/mcp-servers/jcode-lavish/index.js
```

### 2. Configure your tailnet IP

Find your tailnet IP:
```bash
tailscale ip -4
# or
ip addr show | grep 'inet ' | grep -v '127.0.0.1'
```

Set it as an environment variable, or hardcode it in the script:
```bash
export LAVISH_TAILNET_IP=<your-tailnet-ip>
```

### 3. Register in jcode MCP config

Add to `~/.jcode/mcp.json`:
```json
{
  "servers": {
    "jcode-lavish": {
      "type": "stdio",
      "command": "node",
      "args": ["~/.jcode/mcp-servers/jcode-lavish/index.js"],
      "env": {
        "LAVISH_TAILNET_IP": "<your-tailnet-ip>"
      },
      "shared": true
    }
  }
}
```

### 4. Install the skill (optional)

Copy `skills/lavish/SKILL.md` to `~/.jcode/skills/lavish/SKILL.md` for the
`/lavish` slash command. Update the tailnet IP in the skill if needed.

### 5. Install the CLI wrapper (optional)

For manual CLI use, install the wrapper script:
```bash
cp scripts/lavish ~/.local/bin/lavish
chmod +x ~/.local/bin/lavish
# Edit the script to set your tailnet IP
```

### 6. Reload MCP

```bash
jcode mcp reload
```

## Tools

| Tool | Purpose |
|---|---|
| `lavish_open` | Open an HTML artifact for review, get the tailnet URL |
| `lavish_poll` | Long-poll for user feedback (annotations, chat, layout fixes) |
| `lavish_reply` | Send agent reply to browser, re-enable human sends |
| `lavish_end` | End the session (agent-initiated) |
| `lavish_export` | Export standalone HTML |
| `lavish_share` | Share to ht-ml.app |
| `lavish_stop` | Stop the background server |
| `lavish_playbook` | List or show playbooks (read before writing HTML) |
| `lavish_design` | Show design guidance, CDN and Mermaid snippets |

## How it works

```
Agent calls lavish_open MCP tool
    ↓
MCP server runs: npx -y lavish-axi <html-file>
    (with LAVISH_AXI_HOST/LINK_HOST/ALLOWED_HOSTS set to tailnet IP)
    ↓
Lavish opens browser on tailnet URL
    ↓
Agent calls lavish_poll MCP tool (blocks until user acts)
    ↓
User annotates, sends chat, or queues layout fixes
    ↓
Poll returns structured feedback to agent
    ↓
Agent applies feedback, calls lavish_poll again with agent_reply
    ↓
Loop continues until lavish_end or user sends "Send & End"
```

## Requirements

- Node.js (any recent version)
- `npx` (comes with Node.js)
- lavish-axi is fetched on-demand by npx (no global install needed)
- A Tailscale tailnet (or any trusted network) for cross-device access
