#!/usr/bin/env python3
"""Run bounded, isolated Pi and Hermes trials against a synthetic public broker."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

PI = os.environ.get("SOT_PHASE5_PI", "/nix/store/pl6rglmlibsf9dsfzaj4r50418ljimy8-pi-1.6.0/bin/pi")
HERMES = os.environ.get(
    "SOT_PHASE5_HERMES",
    "/nix/store/aw6hnzppf89rjfbxbkhxcsx24rrxw9kx-hermes-agent-0.23.0+unstable.83b889e7d45edebd7470ea4847a4edacef946a7b/bin/hermes",
)
TIMEOUT = 180


def trial(root: Path, client: str, launcher: str, commit: str) -> dict[str, object]:
    home = root / client
    home.mkdir(mode=0o700)
    trace = home / "trace.jsonl"
    proxy = home / "broker-proxy.py"
    proxy.write_text(
        "#!/run/current-system/sw/bin/python3\n"
        "import json, subprocess, sys, threading\n"
        f"child = subprocess.Popen([{launcher!r}], stdin=subprocess.PIPE, stdout=subprocess.PIPE)\n"
        f"trace = open({str(trace)!r}, 'a', encoding='utf-8', buffering=1)\n"
        "def forward_input():\n"
        "    try:\n"
        "        for line in sys.stdin.buffer:\n"
        "            trace.write(json.dumps({'direction':'request','line':line.decode('utf-8')})+'\\n')\n"
        "            child.stdin.write(line); child.stdin.flush()\n"
        "    finally: child.stdin.close()\n"
        "threading.Thread(target=forward_input, daemon=True).start()\n"
        "for line in child.stdout:\n"
        "    trace.write(json.dumps({'direction':'response','line':line.decode('utf-8')})+'\\n')\n"
        "    sys.stdout.buffer.write(line); sys.stdout.buffer.flush()\n"
        "child.wait()\n",
        encoding="utf-8",
    )
    proxy.chmod(0o700)
    env = {
        "HOME": str(home),
        "PATH": "/run/current-system/sw/bin",
        "LANG": "C.UTF-8",
        "OPENAI_API_KEY": "local-ollama-placeholder",
    }
    prompt = (
        "Use only the Source of Truth MCP tools. Call sot_skills_select with id skill-synthetic. "
        "Then call bm_read with identifier public/skills/synthetic.md, exact_source true, and "
        f"expected_snapshot_commit {commit}. Report the synthetic skill body. "
        "Do not discover or read local files."
    )
    if client == "pi":
        agent = home / "agent"
        agent.mkdir()
        (agent / "mcp.json").write_text(json.dumps({"mcpServers": {"sot-fixture": {
            "command": str(proxy), "args": [], "exposure": "direct"
        }}}), encoding="utf-8")
        (agent / "models.json").write_text(json.dumps({"providers": {"ollama": {
            "baseUrl": "http://127.0.0.1:11434/v1", "api": "openai-completions", "apiKey": "ollama",
            "models": [{"id": "qwen3:4b-instruct", "contextWindow": 16384, "maxTokens": 2048}]
        }}}), encoding="utf-8")
        env["PI_CODING_AGENT_DIR"] = str(agent)
        command = [PI, "--provider", "ollama", "--model", "qwen3:4b-instruct", "--no-session",
                   "--no-builtin-tools", "--no-skills", "--no-context-files", "--mode", "json", "-p", prompt]
    else:
        hermes_home = home / "hermes"
        hermes_home.mkdir()
        (hermes_home / "config.yaml").write_text(json.dumps({
            "model": {"default": "qwen3:4b-instruct", "provider": "custom", "base_url": "http://127.0.0.1:11434/v1"},
            "mcp_servers": {"sot-fixture": {"command": str(proxy), "args": []}},
        }), encoding="utf-8")
        env["HERMES_HOME"] = str(hermes_home)
        command = [HERMES, "--toolsets", "skills", "--ignore-rules", "--oneshot", prompt]
    try:
        # Stay in the Rust harness's owned group so cancellation also stops the proxy.
        process = subprocess.Popen(command, cwd=home, env=env, stdin=subprocess.DEVNULL,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except OSError as error:
        return {"client": client, "error": str(error), "retrieved": False}
    try:
        status = process.wait(timeout=TIMEOUT)
        timed_out = False
    except subprocess.TimeoutExpired:
        process.kill()
        status = process.wait(timeout=5)
        timed_out = True
    messages = []
    if trace.exists():
        for line in trace.read_text(encoding="utf-8").splitlines():
            try:
                item = json.loads(line)
                messages.append((item["direction"], json.loads(item["line"])))
            except (ValueError, KeyError, TypeError):
                continue
    requests = {message.get("id"): message for direction, message in messages if direction == "request" and "id" in message}
    responses = {message.get("id"): message for direction, message in messages if direction == "response" and "id" in message}
    selected = False
    retrieved = False
    for request_id, request in requests.items():
        params = request.get("params", {})
        response = responses.get(request_id, {})
        if request.get("method") != "tools/call" or "error" in response:
            continue
        arguments = params.get("arguments", {})
        if (params.get("name") == "sot_skills_select" and arguments.get("id") == "skill-synthetic"
                and "skill-synthetic" in json.dumps(response) and commit in json.dumps(response)):
            selected = True
        if (params.get("name") == "bm_read" and arguments.get("identifier") == "public/skills/synthetic.md"
                and arguments.get("exact_source") is True and arguments.get("expected_snapshot_commit") == commit
                and "Synthetic skill body." in json.dumps(response)):
            retrieved = True
    return {"client": client, "exit_status": status, "timed_out": timed_out,
            "selected": selected, "retrieved": retrieved, "mcp_requests": len(requests)}


def main() -> int:
    if len(sys.argv) != 3 or not Path(sys.argv[1]).is_absolute():
        raise ValueError("expected an absolute synthetic broker launcher and its commit")
    with tempfile.TemporaryDirectory(prefix="sot-phase5-client-trials-") as temporary:
        root = Path(temporary)
        for client in ("pi", "hermes"):
            print(json.dumps(trial(root, client, sys.argv[1], sys.argv[2])), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
