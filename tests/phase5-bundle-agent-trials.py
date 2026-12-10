#!/usr/bin/env python3
"""Have isolated Pi and Claude read one synthetic materialized skill sidecar."""

import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("client_trials", Path(__file__).with_name("phase5-client-trials.py"))
TRIALS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(TRIALS)
MARKER = "Synthetic sidecar content."
SIDECAR = "/skills/synthetic-bundle/references/guide.md"
MODEL = os.environ.get("SOT_PHASE5_MODEL", "qwen3:4b-instruct")


def objects(value):
    if isinstance(value, dict):
        yield value
        for item in value.values():
            yield from objects(item)
    elif isinstance(value, list):
        for item in value:
            yield from objects(item)


def inspect_trace(client, events):
    if client == "pi":
        calls = [event for event in events if event.get("type") == "tool_execution_start"]
        results = [event for event in events if event.get("type") == "tool_execution_end"]
        call_id, result_id = "toolCallId", "toolCallId"
    else:
        calls = [item for event in events if event.get("type") == "assistant"
                 for item in objects(event) if item.get("type") == "tool_use"]
        results = [item for event in events if event.get("type") == "user"
                   for item in objects(event) if item.get("type") == "tool_result"]
        call_id, result_id = "id", "tool_use_id"
    for call in calls:
        name = call.get("toolName", call.get("name", ""))
        if not isinstance(name, str) or name.lower() != "read":
            continue
        if not any(SIDECAR in value for item in objects(call) for value in item.values() if isinstance(value, str)):
            continue
        identifier = call.get(call_id)
        if identifier is None:
            continue
        for result in results:
            if (result.get(result_id) == identifier and not result.get("isError", result.get("is_error", False))
                    and MARKER in json.dumps(result, ensure_ascii=False)):
                return True
    return False


def run(client, home, bundle):
    executable = Path(TRIALS.PI if client == "pi" else TRIALS.CLAUDE).resolve(strict=True)
    closure = TRIALS.nix_closure(executable)
    (home / "hosts").write_text("127.0.0.1 localhost\n::1 localhost\n", encoding="ascii")
    env = {"HOME": "/home/agent", "PATH": "/nonexistent", "LANG": "C.UTF-8"}
    if client == "pi":
        agent = home / "agent"
        agent.mkdir()
        (agent / "models.json").write_text(json.dumps({"providers":{"ollama":{
            "baseUrl":"http://127.0.0.1:11434/v1", "api":"openai-completions", "apiKey":"ollama",
            "models":[{"id":MODEL,"contextWindow":16384,"maxTokens":2048}]}}}), encoding="utf-8")
        env["PI_CODING_AGENT_DIR"] = "/home/agent/agent"
        args = ["--provider", "ollama", "--model", MODEL, "--no-session", "--no-mcp", "--no-skills",
                "--no-context-files", "--tools", "read", "--mode", "json", "-p"]
    else:
        env.update({"CLAUDE_CONFIG_DIR":"/home/agent", "ANTHROPIC_BASE_URL":"http://127.0.0.1:11434",
                    "ANTHROPIC_API_KEY":"ollama"})
        args = ["--bare", "--strict-mcp-config", "--tools", "Read", "--permission-mode", "bypassPermissions",
                "--model", MODEL, "--max-turns", "4", "--output-format", "stream-json", "--verbose", "--print"]
    command = ["bwrap", "--die-with-parent", "--new-session", "--unshare-pid", "--tmpfs", "/tmp",
               "--proc", "/proc", "--dev", "/dev", "--dir", "/nix", "--dir", "/nix/store",
               "--dir", "/home", "--dir", "/skills", "--dir", "/etc", "--bind", str(home), "/home/agent",
               "--ro-bind", str(home / "hosts"), "/etc/hosts", "--ro-bind", str(bundle), "/skills/synthetic-bundle"]
    for path in closure:
        command.extend(("--ro-bind", str(path), str(path)))
    for key, value in env.items():
        command.extend(("--setenv", key, value))
    prompt = f"Use the read tool to open {SIDECAR}. Then report the contents. Do not guess or read other files."
    command.extend(("--chdir", "/home/agent", "--", str(executable), *args, prompt))
    try:
        result = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=240,
                                env={"PATH": os.environ["PATH"], "LANG": "C.UTF-8"})
    except subprocess.TimeoutExpired:
        return {"client":client, "passed":False, "error":"timed out"}
    events = []
    for line in result.stdout.splitlines():
        try:
            events.append(json.loads(line))
        except ValueError:
            pass
    verified = inspect_trace(client, events)
    return {"client":client, "passed":result.returncode == 0 and verified,
            "verified_read":verified, "exit_status":result.returncode,
            "event_types":sorted({str(event.get("type")) for event in events}),
            "diagnostic":result.stderr[-800:] if result.returncode else ""}


def main():
    if len(sys.argv) != 2:
        raise ValueError("expected materialized synthetic bundle path")
    bundle = Path(sys.argv[1]).resolve(strict=True)
    if not (bundle / "references/guide.md").is_file():
        raise ValueError("synthetic bundle sidecar is missing")
    results = []
    with tempfile.TemporaryDirectory(prefix="sot-bundle-agents-", dir="/var/tmp") as temporary:
        root = Path(temporary)
        for client in ("pi", "claude"):
            home = root / client
            home.mkdir(mode=0o700)
            result = run(client, home, bundle)
            print(json.dumps(result), flush=True)
            results.append(result)
        if os.environ.get("SOT_PHASE5_PI_NATIVE_SKILL") == "1":
            native_trial = Path(__file__).with_name("phase5-pi-native-skill-trial.py")
            result = subprocess.run(
                [sys.executable, "-B", str(native_trial), str(bundle)],
                capture_output=True,
                text=True,
                timeout=240,
                env=os.environ.copy(),
            )
            if result.stdout:
                print(result.stdout, end="", flush=True)
            if result.returncode:
                print(json.dumps({"client": "pi-native", "passed": False, "diagnostic": result.stderr[-1200:]}), flush=True)
                results.append({"client": "pi-native", "passed": False})
            else:
                try:
                    result_value = json.loads(result.stdout.splitlines()[-1])
                except (ValueError, IndexError):
                    result_value = {"client": "pi-native", "passed": False, "error": "invalid native trial result"}
                results.append(result_value)
    return 0 if all(item["passed"] for item in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
