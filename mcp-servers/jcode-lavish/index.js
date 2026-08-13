#!/usr/bin/env node
// jcode-lavish MCP server: wraps lavish-axi and exposes its operations as MCP tools.
//
// Tools provided:
//   lavish_open    — open an HTML artifact for review, return the tailnet URL
//   lavish_poll    — long-poll for user feedback (annotations, chat, layout issues)
//   lavish_reply   — send an agent reply to the browser chat, then re-enable sends
//   lavish_end     — end the session (agent-initiated)
//   lavish_export  — export a portable standalone HTML file
//   lavish_share   — share the artifact to ht-ml.app
//   lavish_stop    — stop the background server
//   lavish_playbook — list or show playbooks
//   lavish_design  — show design guidance for writing HTML artifacts
//
// All commands automatically set the tailnet env vars so the review UI is
// accessible from any device. The agent never needs to manage env vars.
//
// Configuration:
//   LAVISH_TAILNET_IP — override the tailnet IP (default: <your-tailnet-ip>)
//   LAVISH_AXI_PORT   — override the server port (default: 4387)

const { spawn } = require("child_process");

// --- Tailnet config ---
const TAILNET_IP = process.env.LAVISH_TAILNET_IP || "<your-tailnet-ip>";
const TAILNET_PORT = process.env.LAVISH_AXI_PORT || "4387";

const LAVISH_ENV = {
  ...process.env,
  LAVISH_AXI_HOST: TAILNET_IP,
  LAVISH_AXI_LINK_HOST: TAILNET_IP,
  LAVISH_AXI_ALLOWED_HOSTS: TAILNET_IP,
};

// --- MCP stdio protocol (minimal implementation, no SDK needed) ---

const PROTOCOL_VERSION = "2024-11-05";

function send(msg) {
  process.stdout.write(JSON.stringify(msg) + "\n");
}

function sendResult(id, result) {
  send({ jsonrpc: "2.0", id, result });
}

function sendError(id, code, message) {
  send({ jsonrpc: "2.0", id, error: { code, message } });
}

// --- Tool definitions ---

const TOOLS = [
  {
    name: "lavish_open",
    description:
      "Open an HTML artifact for human review in the Lavish Editor browser. " +
      "Returns the full tailnet URL so the user can access it from any device. " +
      "ALWAYS follow this with lavish_poll to listen for feedback. " +
      "The browser shows 'agent not listening' if no poll is running.",
    inputSchema: {
      type: "object",
      properties: {
        html_file: {
          type: "string",
          description: "Path to the HTML artifact file to review.",
        },
      },
      required: ["html_file"],
    },
  },
  {
    name: "lavish_poll",
    description:
      "Long-poll for user feedback from the Lavish Editor. Blocks until the " +
      "user sends annotations, chat messages, or layout issue fixes, or ends " +
      "the session. This is how the agent receives feedback — the browser shows " +
      "'agent not listening' without an active poll. Never kill the poll; re-run " +
      "it if interrupted. Queued feedback is never lost.",
    inputSchema: {
      type: "object",
      properties: {
        html_file: {
          type: "string",
          description: "Path to the HTML artifact file being reviewed.",
        },
        agent_reply: {
          type: "string",
          description:
            "Optional: show an agent reply in the browser chat before polling. " +
            "Use on the first poll to provide context about what to review.",
        },
      },
      required: ["html_file"],
    },
  },
  {
    name: "lavish_reply",
    description:
      "Send an agent reply to the browser chat and re-enable human sends. " +
      "Use between polls to keep the conversation going.",
    inputSchema: {
      type: "object",
      properties: {
        html_file: { type: "string", description: "Path to the HTML artifact file." },
        message: { type: "string", description: "The reply message to show in the browser." },
      },
      required: ["html_file", "message"],
    },
  },
  {
    name: "lavish_end",
    description: "End the Lavish Editor session (agent-initiated). Allows reopening later.",
    inputSchema: {
      type: "object",
      properties: {
        html_file: { type: "string", description: "Path to the HTML artifact file." },
      },
      required: ["html_file"],
    },
  },
  {
    name: "lavish_export",
    description: "Export a portable standalone HTML file with local assets inlined.",
    inputSchema: {
      type: "object",
      properties: {
        html_file: { type: "string", description: "Path to the HTML artifact file." },
        out: { type: "string", description: "Optional: output path for the export." },
      },
      required: ["html_file"],
    },
  },
  {
    name: "lavish_share",
    description: "Share the artifact to ht-ml.app (third-party hosting). Returns a public URL.",
    inputSchema: {
      type: "object",
      properties: {
        html_file: { type: "string", description: "Path to the HTML artifact file." },
        password: { type: "string", description: "Optional: make the share private with a password." },
      },
      required: ["html_file"],
    },
  },
  {
    name: "lavish_stop",
    description: "Stop the Lavish Editor background server.",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "lavish_playbook",
    description:
      "List available Lavish playbooks or show one playbook. " +
      "Agents MUST read playbooks before writing HTML artifacts.",
    inputSchema: {
      type: "object",
      properties: {
        id: {
          type: "string",
          description: "Optional: specific playbook ID to show. If omitted, lists all playbooks.",
        },
      },
    },
  },
  {
    name: "lavish_design",
    description:
      "Show agent-facing design guidance for writing HTML artifacts, including " +
      "CDN and Mermaid snippets. Read before writing HTML.",
    inputSchema: { type: "object", properties: {} },
  },
];

// --- Command execution ---

function runLavish(args) {
  return new Promise((resolve, reject) => {
    const cmd = spawn("npx", ["-y", "lavish-axi", ...args], {
      env: LAVISH_ENV,
      stdio: ["pipe", "pipe", "pipe"],
    });

    let stdout = "";
    let stderr = "";

    cmd.stdout.on("data", (d) => { stdout += d; });
    cmd.stderr.on("data", (d) => { stderr += d; });

    cmd.on("close", (code) => {
      if (code === 0) {
        resolve({ stdout: stdout.trim(), stderr: stderr.trim() });
      } else {
        reject(new Error(`lavish-axi exited with code ${code}: ${stderr || stdout}`));
      }
    });

    cmd.on("error", (err) => reject(err));
  });
}

// --- Tool handlers ---

async function handleOpen(params) {
  const { html_file } = params;
  const { stdout } = await runLavish([html_file]);
  const url = `http://${TAILNET_IP}:${TAILNET_PORT}/`;
  return {
    content: [
      {
        type: "text",
        text:
          `Lavish session opened.\n\n` +
          `URL: ${url}\n` +
          `Share this URL with the user so they can access it from any device on the tailnet.\n\n` +
          `IMPORTANT: Run lavish_poll now to listen for feedback. The browser will show ` +
          `'agent not listening' until you poll.\n\n` +
          `Output:\n${stdout}`,
      },
    ],
  };
}

async function handlePoll(params) {
  const { html_file, agent_reply } = params;
  const args = ["poll", html_file];
  if (agent_reply) {
    args.push("--agent-reply", agent_reply);
  }
  const { stdout } = await runLavish(args);
  return {
    content: [{ type: "text", text: stdout }],
  };
}

async function handleReply(params) {
  const { html_file, message } = params;
  const args = ["poll", html_file, "--agent-reply", message];
  const { stdout } = await runLavish(args);
  return {
    content: [{ type: "text", text: stdout }],
  };
}

async function handleEnd(params) {
  const { html_file } = params;
  const { stdout } = await runLavish(["end", html_file]);
  return {
    content: [{ type: "text", text: stdout || "Session ended." }],
  };
}

async function handleExport(params) {
  const { html_file, out } = params;
  const args = ["export", html_file];
  if (out) args.push("--out", out);
  const { stdout } = await runLavish(args);
  return {
    content: [{ type: "text", text: stdout }],
  };
}

async function handleShare(params) {
  const { html_file, password } = params;
  const args = ["share", html_file];
  if (password) args.push("--password", password);
  const { stdout } = await runLavish(args);
  return {
    content: [{ type: "text", text: stdout }],
  };
}

async function handleStop() {
  const { stdout } = await runLavish(["stop"]);
  return {
    content: [{ type: "text", text: stdout || "Server stopped." }],
  };
}

async function handlePlaybook(params) {
  const { id } = params;
  const args = ["playbook"];
  if (id) args.push(id);
  const { stdout } = await runLavish(args);
  return {
    content: [{ type: "text", text: stdout }],
  };
}

async function handleDesign() {
  const { stdout } = await runLavish(["design"]);
  return {
    content: [{ type: "text", text: stdout }],
  };
}

const HANDLERS = {
  lavish_open: handleOpen,
  lavish_poll: handlePoll,
  lavish_reply: handleReply,
  lavish_end: handleEnd,
  lavish_export: handleExport,
  lavish_share: handleShare,
  lavish_stop: handleStop,
  lavish_playbook: handlePlaybook,
  lavish_design: handleDesign,
};

// --- MCP server loop ---

let buffer = "";

process.stdin.on("data", (chunk) => {
  buffer += chunk;
  let idx;
  while ((idx = buffer.indexOf("\n")) >= 0) {
    const line = buffer.slice(0, idx).trim();
    buffer = buffer.slice(idx + 1);
    if (!line) continue;

    let msg;
    try {
      msg = JSON.parse(line);
    } catch {
      continue;
    }

    handleMessage(msg);
  }
});

async function handleMessage(msg) {
  const { id, method, params } = msg;

  try {
    switch (method) {
      case "initialize":
        sendResult(id, {
          protocolVersion: PROTOCOL_VERSION,
          capabilities: { tools: {} },
          serverInfo: { name: "jcode-lavish", version: "1.0.0" },
        });
        break;

      case "notifications/initialized":
        break;

      case "tools/list":
        sendResult(id, { tools: TOOLS });
        break;

      case "tools/call": {
        const { name, arguments: args } = params;
        const handler = HANDLERS[name];
        if (!handler) {
          sendError(id, -32601, `Unknown tool: ${name}`);
          break;
        }
        const result = await handler(args || {});
        sendResult(id, result);
        break;
      }

      case "ping":
        sendResult(id, {});
        break;

      default:
        sendError(id, -32601, `Unknown method: ${method}`);
    }
  } catch (err) {
    sendError(id, -32603, err.message || String(err));
  }
}

process.stderr.write("jcode-lavish MCP server ready\n");
