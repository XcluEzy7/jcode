#!/usr/bin/env python3
"""Jcode lifecycle hook adapter for Herdr agent state.

Translates jcode [hooks] events into Herdr socket messages so Herdr can
track jcode agent panes natively (working/idle/blocked), matching the
protocol used by Herdr's built-in codex, omp, and claude integrations.

Wire it in config.toml:

    [hooks]
    session_start = "~/.jcode/hooks/herdr_agent_state.py"
    session_end   = "~/.jcode/hooks/herdr_agent_state.py"
    turn_start    = "~/.jcode/hooks/herdr_agent_state.py"
    turn_end      = "~/.jcode/hooks/herdr_agent_state.py"

Or use env overrides:
    JCODE_HOOK_SESSION_START=~/.jcode/hooks/herdr_agent_state.py
    JCODE_HOOK_TURN_START=~/.jcode/hooks/herdr_agent_state.py
    ...

When jcode runs inside a Herdr pane, the following env vars are available
(injected by Herdr and forwarded by jcode's client terminal env):

    HERDR_ENV          - "1" when inside Herdr
    HERDR_SOCKET_PATH  - unix socket to the Herdr server
    HERDR_PANE_ID      - the pane hosting this jcode session

Jcode passes hook metadata via JCODE_HOOK_* env vars:
    JCODE_HOOK_EVENT       - "turn_start" | "turn_end" | "session_start" | "session_end"
    JCODE_HOOK_SESSION_ID  - session id
    JCODE_HOOK_SOURCE      - "chat" | "create" | "attach" | "resume" | "close"
    JCODE_HOOK_STATUS      - "ok" | "error" (turn_end only)
    JCODE_HOOK_MODEL       - provider model name
    JCODE_HOOK_ERROR       - error text (turn_end with status=error only)

Event mapping:
    session_start → pane.report_agent_session (registers the jcode session)
    turn_start    → pane.report_agent (state=working)
    turn_end      → pane.report_agent (state=idle)
    session_end   → pane.release_agent (releases Herdr's agent tracking)

The script is a fire-and-forget observer: it exits immediately after
sending the socket message and never blocks the agent. If Herdr is not
running or the socket is unavailable, it silently exits 0.

See docs/HERDR.md for the full integration contract and protocol details.
"""

from __future__ import annotations

import json
import os
import random
import socket
import sys
import time

SOURCE = "herdr:jcode"
AGENT_NAME = "jcode"
SOCKET_TIMEOUT_S = 1.0


def enabled() -> bool:
    """True only when running inside a Herdr-managed pane."""
    return (
        os.environ.get("HERDR_ENV") == "1"
        and bool(os.environ.get("HERDR_SOCKET_PATH"))
        and bool(os.environ.get("HERDR_PANE_ID"))
    )


def next_seq() -> int:
    """Monotonically increasing sequence number (nanosecond timestamp)."""
    return time.time_ns()


def request_id(tag: str) -> str:
    """Unique request ID for the Herdr socket protocol."""
    return f"{SOURCE}:{tag}:{int(time.time() * 1000)}:{random.randrange(1_000_000):06d}"


def send_request(request: dict) -> None:
    """Send one newline-delimited JSON request to the Herdr socket."""
    socket_path = os.environ["HERDR_SOCKET_PATH"]
    try:
        client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        client.settimeout(SOCKET_TIMEOUT_S)
        client.connect(socket_path)
        client.sendall((json.dumps(request) + "\n").encode())
        try:
            client.recv(4096)
        except Exception:
            pass
        client.close()
    except Exception:
        pass


def report_agent(state: str, message: str | None = None) -> None:
    """Report agent working/idle state to Herdr."""
    pane_id = os.environ["HERDR_PANE_ID"]
    session_id = os.environ.get("JCODE_HOOK_SESSION_ID")
    params: dict = {
        "pane_id": pane_id,
        "source": SOURCE,
        "agent": AGENT_NAME,
        "state": state,
        "seq": next_seq(),
    }
    if message:
        params["message"] = message
    if session_id:
        params["agent_session_id"] = session_id
    send_request({
        "id": request_id(state),
        "method": "pane.report_agent",
        "params": params,
    })


def report_agent_session(session_start_source: str | None = None) -> None:
    """Register a jcode session with Herdr for restore and tracking."""
    pane_id = os.environ["HERDR_PANE_ID"]
    session_id = os.environ.get("JCODE_HOOK_SESSION_ID")
    if not session_id:
        return
    params: dict = {
        "pane_id": pane_id,
        "source": SOURCE,
        "agent": AGENT_NAME,
        "seq": next_seq(),
        "agent_session_id": session_id,
    }
    if session_start_source:
        params["session_start_source"] = session_start_source
    send_request({
        "id": request_id("session"),
        "method": "pane.report_agent_session",
        "params": params,
    })


def release_agent() -> None:
    """Release Herdr's agent tracking for this pane."""
    pane_id = os.environ["HERDR_PANE_ID"]
    send_request({
        "id": request_id("release"),
        "method": "pane.release_agent",
        "params": {
            "pane_id": pane_id,
            "source": SOURCE,
            "agent": AGENT_NAME,
            "seq": next_seq(),
        },
    })


# Map jcode session_start source values to Herdr session_start_source values.
SESSION_SOURCE_MAP = {
    "create": "startup",
    "attach": "startup",
    "resume": "resume",
}


def main() -> None:
    if not enabled():
        sys.exit(0)

    event = os.environ.get("JCODE_HOOK_EVENT", "")
    source = os.environ.get("JCODE_HOOK_SOURCE", "")

    if event == "session_start":
        herdr_source = SESSION_SOURCE_MAP.get(source, "startup")
        report_agent_session(session_start_source=herdr_source)
    elif event == "turn_start":
        report_agent("working")
    elif event == "turn_end":
        status = os.environ.get("JCODE_HOOK_STATUS", "ok")
        error = os.environ.get("JCODE_HOOK_ERROR", "")
        if status == "error" and error:
            report_agent("idle", error[:200])
        else:
            report_agent("idle")
    elif event == "session_end":
        release_agent()
    else:
        sys.exit(0)


if __name__ == "__main__":
    main()
