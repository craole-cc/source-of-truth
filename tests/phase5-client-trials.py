#!/usr/bin/env python3
"""Run bounded, isolated Pi and Codex trials against a synthetic public broker."""

from __future__ import annotations

import json
import hashlib
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

# The PATH entry may be a user wrapper that reads personal environment files.
# Use the reviewed raw client for this host-only synthetic trial instead.
PI = os.environ.get("SOT_PHASE5_PI", "/nix/store/pl6rglmlibsf9dsfzaj4r50418ljimy8-pi-1.6.0/bin/pi")
CODEX = os.environ.get("SOT_PHASE5_CODEX", shutil.which("codex") or "codex")
CLAUDE = os.environ.get("SOT_PHASE5_CLAUDE", shutil.which("claude") or "claude")
MODEL = os.environ.get("SOT_PHASE5_MODEL", "qwen3:4b-instruct")
TIMEOUT = 360


def public_broker_socket(launcher: Path) -> Path:
    """Extract only the synthetic public broker's fixed socket from its generated launcher."""
    text = launcher.read_text(encoding="utf-8")
    match = re.search(r"^path = os\.fsdecode\(bytes\((\[[0-9, ]+\])\)\)$", text, re.MULTILINE)
    if not match:
        raise ValueError("public broker launcher has no fixed byte-encoded socket")
    socket = Path(os.fsdecode(bytes(json.loads(match.group(1)))))
    pattern = rf"/tmp/sot-mcp-{os.geteuid()}-[0-9a-f]{{24}}/broker\.sock"
    if not re.fullmatch(pattern, str(socket)) or not stat.S_ISSOCK(socket.lstat().st_mode):
        raise ValueError("public broker launcher does not name a supported broker socket")
    return socket


def nix_closure(*executables: Path) -> list[Path]:
    """Return the store paths needed by the selected isolated client and its proxy."""
    roots = set()
    for executable in executables:
        resolved = executable.resolve(strict=True)
        parts = resolved.parts
        if len(parts) < 4 or parts[:3] != ("/", "nix", "store"):
            raise ValueError("isolated client executables must resolve into the Nix store")
        roots.add(str(Path(*parts[:4])))
    output = subprocess.check_output(["nix-store", "-qR", *sorted(roots)], text=True, timeout=30)
    paths = sorted({Path(line) for line in output.splitlines()})
    if not paths or any(path.parent != Path("/nix/store") or not path.exists() for path in paths):
        raise ValueError("isolated client runtime closure is invalid")
    return paths


def isolated_codex_command(root: Path, launcher: Path, executable: Path, prompt: str) -> list[str]:
    """Give Codex only synthetic files and the explicitly selected runtime closure."""
    socket = public_broker_socket(launcher)
    python = Path(sys.executable).resolve(strict=True)
    env_tool = Path(shutil.which("env") or "").resolve(strict=True)
    codex = executable.resolve(strict=True)
    closure = nix_closure(codex, python, env_tool)
    command = ["bwrap", "--die-with-parent", "--new-session", "--unshare-pid", "--tmpfs", "/tmp",
               "--proc", "/proc", "--dev", "/dev", "--dir", "/nix", "--dir", "/nix/store",
               "--dir", "/usr", "--dir", "/usr/bin", "--dir", "/etc", "--dir", "/broker", "--dir", str(root),
               "--bind", str(root), str(root), "--dir", str(socket.parent),
               "--ro-bind", str(root / "hosts"), "/etc/hosts",
               "--ro-bind", str(socket), str(socket), "--ro-bind", str(launcher), "/broker/launcher",
               "--symlink", str(python), "/usr/bin/python3", "--symlink", str(env_tool), "/usr/bin/env"]
    for path in closure:
        command.extend(("--ro-bind", str(path), str(path)))
    command.extend(("--chdir", str(root / "codex"), "--setenv", "PATH", "/usr/bin", "--", str(codex),
                    "exec", "--oss", "--local-provider", "ollama", "--model", MODEL,
                    "--sandbox", "danger-full-access", "--disable", "shell_tool", "--disable", "unified_exec",
                    "--disable", "view_image", "--disable", "browser_use", "--disable", "computer_use",
                    "--ephemeral", "--skip-git-repo-check", "--json", prompt))
    return command


def isolated_claude_command(root: Path, launcher: Path, executable: Path, prompt: str) -> list[str]:
    """Run Claude with only synthetic files, the broker socket and runtime closure."""
    socket = public_broker_socket(launcher)
    python = Path(sys.executable).resolve(strict=True)
    env_tool = Path(shutil.which("env") or "").resolve(strict=True)
    claude = executable.resolve(strict=True)
    closure = nix_closure(claude, python, env_tool)
    command = ["bwrap", "--die-with-parent", "--new-session", "--unshare-pid", "--tmpfs", "/tmp",
               "--proc", "/proc", "--dev", "/dev", "--dir", "/nix", "--dir", "/nix/store",
               "--dir", "/usr", "--dir", "/usr/bin", "--dir", "/etc", "--dir", "/broker", "--dir", str(root),
               "--bind", str(root), str(root), "--dir", str(socket.parent),
               "--ro-bind", str(root / "hosts"), "/etc/hosts",
               "--ro-bind", str(socket), str(socket), "--ro-bind", str(launcher), "/broker/launcher",
               "--symlink", str(python), "/usr/bin/python3", "--symlink", str(env_tool), "/usr/bin/env"]
    for path in closure:
        command.extend(("--ro-bind", str(path), str(path)))
    command.extend(("--chdir", str(root / "claude"), "--setenv", "PATH", "/usr/bin", "--", str(claude),
                    "--bare", "--strict-mcp-config", "--mcp-config", str(root / "claude" / "mcp.json"),
                    "--tools", "", "--permission-mode", "bypassPermissions", "--model", MODEL,
                    "--max-turns", "8", "--output-format", "json", "--print", prompt))
    return command


def inspect_messages(messages: list[tuple[str, dict]], commit: str, kind: str = "skill") -> tuple[bool, bool, int]:
    """Verify correlated broker responses, not claims made in the model's answer."""
    requests = {message.get("id"): (index, message) for index, (direction, message) in enumerate(messages)
                if direction == "request" and "id" in message}
    selected_at = None
    retrieved_at = None
    path = f"public/{kind}s/synthetic.md"
    selector = "sot_skills_select" if kind == "skill" else "sot_rules_select"
    selection_args = {"id": "skill-synthetic"} if kind == "skill" else {"project": "source-of-truth", "language": "rust"}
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
        if params.get("name") == selector and arguments == selection_args:
            entries = structured.get(f"{kind}s")
            if (structured.get("snapshot_commit") == commit and isinstance(entries, list)
                    and len(entries) == 1 and isinstance(entries[0], dict)
                    and entries[0].get("id") == f"{kind}-synthetic"
                    and entries[0].get("path") == path):
                selected_at = index
        if (params.get("name") == "bm_read" and arguments.get("identifier") == path
                and arguments.get("exact_source") is True and arguments.get("expected_snapshot_commit") == commit):
            content = result.get("content")
            if (isinstance(content, list) and len(content) == 1 and isinstance(content[0], dict)
                    and content[0].get("type") == "text" and isinstance(content[0].get("text"), str)):
                body = content[0]["text"]
                if (structured.get("snapshot_commit") == commit and f"Synthetic {kind} body." in body
                        and structured.get("source_sha256") == hashlib.sha256(body.encode()).hexdigest()):
                    retrieved_at = request_at
    return selected_at is not None, (selected_at is not None and retrieved_at is not None
                                     and selected_at < retrieved_at), len(requests)


def compact_trace(messages: list[tuple[str, dict]]) -> tuple[list[str], bool]:
    """Keep request/response evidence without emitting setup or full tool lists."""
    ignored = {"initialize", "tools/list", "ping"}
    ids = {message.get("id") for direction, message in messages
           if direction == "request" and "id" in message and message.get("method") not in ignored}
    relevant = [(direction, message) for direction, message in messages
                if (direction == "request" and message.get("method") not in ignored and "id" in message)
                or (direction == "response" and message.get("id") in ids)]
    trace = []
    for direction, message in relevant[-12:]:
        item = json.dumps({"direction": direction, "message": message}, ensure_ascii=True, separators=(",", ":"))
        trace.append(item if len(item) <= 1200 else item[:1200] + "...[truncated]")
    return trace, len(relevant) > len(trace)


def compact_client_output(path: Path) -> str:
    """Extract the last synthetic assistant message or error, without listing tools."""
    candidates = []
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        try:
            event = json.loads(line)
            if not isinstance(event, dict):
                continue
            message = event.get("message", {})
            if event.get("type") == "message_end" and isinstance(message, dict) and message.get("role") == "assistant":
                for content in message.get("content", []):
                    if isinstance(content, dict) and content.get("type") == "text":
                        candidates.append(str(content.get("text", "")))
            item = event.get("item", {})
            if isinstance(item, dict) and item.get("type") == "agent_message":
                candidates.append(str(item.get("text", "")))
            if event.get("type") in {"error", "turn.failed"}:
                candidates.append(json.dumps(event, ensure_ascii=True))
        except (ValueError, TypeError):
            continue
    return candidates[-1][-800:] if candidates else ""


def trial(root: Path, client: str, launcher: str, commit: str) -> dict[str, object]:
    home = root / client
    home.mkdir(mode=0o700)
    trace = home / "trace.jsonl"
    diagnostic = home / "stderr.txt"
    output = home / "stdout.txt"
    proxy = home / "broker-proxy.py"
    proxy.write_text(
        f"#!{Path(sys.executable).resolve()}\n"
        "import json, subprocess, sys, threading\n"
        f"child = subprocess.Popen([{('/broker/launcher' if client in ('codex', 'claude') else launcher)!r}], stdin=subprocess.PIPE, stdout=subprocess.PIPE)\n"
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
    kind = os.environ.get("SOT_PHASE5_TRIAL_KIND", "skill")
    if kind == "rule":
        prompt = ("Use only the Source of Truth MCP tools. Call sot_rules_select with project source-of-truth "
                  "and language rust. Then call bm_read using the selected rule path, exact_source true and "
                  "expected_snapshot_commit from the selection. Report the synthetic rule body. "
                  "Do not discover or read local files.")
    elif kind != "skill":
        raise ValueError("unsupported trial kind")
    if client == "pi":
        agent = home / "agent"
        agent.mkdir()
        (agent / "mcp.json").write_text(json.dumps({"mcpServers": {"sot-fixture": {
            "command": str(proxy), "args": [], "exposure": "direct"
        }}}), encoding="utf-8")
        (agent / "models.json").write_text(json.dumps({"providers": {"ollama": {
            "baseUrl": "http://127.0.0.1:11434/v1", "api": "openai-completions", "apiKey": "ollama",
            "models": [{"id": MODEL, "contextWindow": 16384, "maxTokens": 2048}]
        }}}), encoding="utf-8")
        env["PI_CODING_AGENT_DIR"] = str(agent)
        command = [PI, "--provider", "ollama", "--model", MODEL, "--no-session",
                   "--no-builtin-tools", "--no-skills", "--no-context-files", "--mode", "json", "-p", prompt]
    elif client == "claude":
        (root / "hosts").write_text("127.0.0.1 localhost\n::1 localhost\n", encoding="ascii")
        (home / "mcp.json").write_text(json.dumps({"mcpServers": {"sot-fixture": {
            "command": str(proxy), "args": []
        }}}), encoding="utf-8")
        env.update({"CLAUDE_CONFIG_DIR": str(home), "ANTHROPIC_BASE_URL": "http://127.0.0.1:11434",
                    "ANTHROPIC_API_KEY": "ollama"})
        command = isolated_claude_command(root, Path(launcher), Path(CLAUDE), prompt)
    else:
        codex_home = home / "codex"
        codex_home.mkdir()
        (codex_home / "config.toml").write_text(
            f'[mcp_servers.sot-fixture]\ncommand = {json.dumps(str(proxy))}\nargs = []\n',
            encoding="utf-8",
        )
        (root / "hosts").write_text("127.0.0.1 localhost\n::1 localhost\n", encoding="ascii")
        env["CODEX_HOME"] = str(codex_home)
        command = isolated_codex_command(root, Path(launcher), Path(CODEX), prompt)
    try:
        # Stay in the Rust harness's owned group so cancellation also stops the proxy.
        with diagnostic.open("wb") as stderr, output.open("wb") as stdout:
            process = subprocess.Popen(command, cwd=home, env=env, stdin=subprocess.DEVNULL,
                                       stdout=stdout, stderr=stderr)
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
    selected, retrieved, request_count = inspect_messages(messages, commit, kind)
    result = {"client": client, "exit_status": status, "timed_out": timed_out,
              "selected": selected, "retrieved": retrieved, "mcp_requests": request_count,
              "diagnostic": diagnostic.read_text(encoding="utf-8", errors="replace")[-2048:] if status else ""}
    if not selected or not retrieved:
        result["trace"], result["trace_truncated"] = compact_trace(messages)
        result["client_output"] = compact_client_output(output)
    return result


def main() -> int:
    if len(sys.argv) != 3 or not Path(sys.argv[1]).is_absolute():
        raise ValueError("expected an absolute synthetic broker launcher and its commit")
    with tempfile.TemporaryDirectory(prefix="sot-phase5-client-trials-") as temporary:
        root = Path(temporary)
        succeeded = True
        clients = os.environ.get("SOT_PHASE5_CLIENTS", "pi,codex").split(",")
        if len(clients) != 2 or len(set(clients)) != 2 or any(c not in {"pi", "codex", "claude"} for c in clients):
            raise ValueError("select two distinct supported clients")
        for client in clients:
            result = trial(root, client, sys.argv[1], sys.argv[2])
            print(json.dumps(result), flush=True)
            succeeded = succeeded and result.get("selected") is True and result.get("retrieved") is True
    return 0 if succeeded else 1


if __name__ == "__main__":
    raise SystemExit(main())
