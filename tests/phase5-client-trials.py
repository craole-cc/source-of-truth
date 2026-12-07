#!/usr/bin/env python3
"""Run bounded, isolated Pi and Codex trials against a synthetic public broker."""

from __future__ import annotations

import json
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

PI = os.environ.get("SOT_PHASE5_PI", shutil.which("pi") or "pi")
CODEX = os.environ.get("SOT_PHASE5_CODEX", shutil.which("codex") or "codex")
TIMEOUT = 180


def inspect_messages(messages: list[tuple[str, dict]], commit: str) -> tuple[bool, bool, int]:
    """Verify correlated broker responses, not claims made in the model's answer."""
    requests = {message.get("id"): (index, message) for index, (direction, message) in enumerate(messages)
                if direction == "request" and "id" in message}
    selected_at = None
    retrieved_at = None
    for index, (direction, response) in enumerate(messages):
        if direction != "response" or response.get("id") not in requests or "error" in response:
            continue
        request_at, request = requests[response["id"]]
        result = response.get("result")
        if request_at >= index or request.get("method") != "tools/call" or not isinstance(result, dict):
            continue
        if result.get("isError", False) is not False:
            continue
        params = request.get("params", {})
        if not isinstance(params, dict):
            continue
        arguments = params.get("arguments", {})
        structured = result.get("structuredContent", {})
        if not all(isinstance(value, dict) for value in (params, arguments, structured)):
            continue
        if params.get("name") == "sot_skills_select" and arguments == {"id": "skill-synthetic"}:
            skills = structured.get("skills")
            if (structured.get("snapshot_commit") == commit and isinstance(skills, list)
                    and len(skills) == 1 and isinstance(skills[0], dict)
                    and skills[0].get("id") == "skill-synthetic"
                    and skills[0].get("path") == "public/skills/synthetic.md"):
                selected_at = index
        if (params.get("name") == "bm_read" and arguments.get("identifier") == "public/skills/synthetic.md"
                and arguments.get("exact_source") is True and arguments.get("expected_snapshot_commit") == commit):
            content = result.get("content")
            if (isinstance(content, list) and len(content) == 1 and isinstance(content[0], dict)
                    and content[0].get("type") == "text" and isinstance(content[0].get("text"), str)):
                body = content[0]["text"]
                if (structured.get("snapshot_commit") == commit and "Synthetic skill body." in body
                        and structured.get("source_sha256") == hashlib.sha256(body.encode()).hexdigest()):
                    retrieved_at = request_at
    return selected_at is not None, (selected_at is not None and retrieved_at is not None
                                     and selected_at < retrieved_at), len(requests)


def trial(root: Path, client: str, launcher: str, commit: str) -> dict[str, object]:
    home = root / client
    home.mkdir(mode=0o700)
    trace = home / "trace.jsonl"
    diagnostic = home / "stderr.txt"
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
        "Then call bm_read with the identifier path and snapshot_commit returned by that selection, "
        "using exact_source true and expected_snapshot_commit. Report the synthetic skill body. "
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
        codex_home = home / "codex"
        codex_home.mkdir()
        (codex_home / "config.toml").write_text(
            f'[mcp_servers.sot-fixture]\ncommand = {json.dumps(str(proxy))}\nargs = []\n',
            encoding="utf-8",
        )
        env["CODEX_HOME"] = str(codex_home)
        command = [CODEX, "exec", "--oss", "--local-provider", "ollama", "--model", "qwen3:4b-instruct",
                   "--sandbox", "read-only", "--ephemeral", "--skip-git-repo-check", "--json", prompt]
    try:
        # Stay in the Rust harness's owned group so cancellation also stops the proxy.
        with diagnostic.open("wb") as stderr:
            process = subprocess.Popen(command, cwd=home, env=env, stdin=subprocess.DEVNULL,
                                       stdout=subprocess.DEVNULL, stderr=stderr)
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
    selected, retrieved, request_count = inspect_messages(messages, commit)
    return {"client": client, "exit_status": status, "timed_out": timed_out,
            "selected": selected, "retrieved": retrieved, "mcp_requests": request_count,
            "diagnostic": diagnostic.read_text(encoding="utf-8", errors="replace")[-2048:] if status else ""}


def main() -> int:
    if len(sys.argv) != 3 or not Path(sys.argv[1]).is_absolute():
        raise ValueError("expected an absolute synthetic broker launcher and its commit")
    with tempfile.TemporaryDirectory(prefix="sot-phase5-client-trials-") as temporary:
        root = Path(temporary)
        succeeded = True
        for client in ("pi", "codex"):
            result = trial(root, client, sys.argv[1], sys.argv[2])
            print(json.dumps(result), flush=True)
            succeeded = succeeded and result.get("selected") is True and result.get("retrieved") is True
    return 0 if succeeded else 1


if __name__ == "__main__":
    raise SystemExit(main())
