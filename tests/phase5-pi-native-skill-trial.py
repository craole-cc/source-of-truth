#!/usr/bin/env python3
"""Verify Pi discovers a synthetic skill and reads its sidecar in isolation."""

from __future__ import annotations

import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any, Iterator


CLIENT_TRIALS = Path(__file__).with_name("phase5-client-trials.py")
SPEC = importlib.util.spec_from_file_location("phase5_client_trials", CLIENT_TRIALS)
TRIALS = importlib.util.module_from_spec(SPEC)
assert SPEC is not None and SPEC.loader is not None
SPEC.loader.exec_module(TRIALS)

MODEL = os.environ.get("SOT_PHASE5_MODEL", "qwen3:4b-instruct")
SKILL_NAME = "synthetic-bundle"
SKILL_PATH = f"/home/agent/agent/skills/{SKILL_NAME}/SKILL.md"
SIDECAR_PATH = f"/home/agent/agent/skills/{SKILL_NAME}/references/guide.md"
MARKER = "NATIVE-SKILL-ACTIVATION-7C41"


def nested_objects(value: Any) -> Iterator[dict[str, Any]]:
    if isinstance(value, dict):
        yield value
        for item in value.values():
            yield from nested_objects(item)
    elif isinstance(value, list):
        for item in value:
            yield from nested_objects(item)


def parsed_events(stdout: str) -> list[dict[str, Any]]:
    events = []
    for line in stdout.splitlines():
        try:
            value = json.loads(line)
        except json.JSONDecodeError:
            continue
        if isinstance(value, dict):
            events.append(value)
    return events


def successful_read(events: list[dict[str, Any]], path: str, marker: str | None = None) -> bool:
    calls = [
        item
        for event in events
        for item in nested_objects(event)
        if item.get("type") == "toolCall"
        and item.get("name") == "read"
        and item.get("arguments", {}).get("path") == path
    ]
    results = [
        item
        for event in events
        for item in nested_objects(event)
        if item.get("type") == "toolResult" or item.get("role") == "toolResult"
        if item.get("toolName") == "read" and not item.get("isError", False)
    ]
    for call in calls:
        for result in results:
            if result.get("toolCallId") != call.get("id"):
                continue
            if marker is None or marker in json.dumps(result.get("content", []), ensure_ascii=False):
                return True
    return False


def read_trace(events: list[dict[str, Any]], marker: str) -> list[dict[str, Any]]:
    calls = [
        item
        for event in events
        for item in nested_objects(event)
        if item.get("type") == "toolCall" and item.get("name") == "read"
    ]
    results = [
        item
        for event in events
        for item in nested_objects(event)
        if (item.get("type") == "toolResult" or item.get("role") == "toolResult")
        and item.get("toolName") == "read"
    ]
    by_id = {item.get("toolCallId"): item for item in results}
    trace = []
    for call in calls:
        result = by_id.get(call.get("id"))
        trace.append(
            {
                "path": call.get("arguments", {}).get("path"),
                "succeeded": result is not None and not result.get("isError", False),
                "matched_sidecar": result is not None
                and not result.get("isError", False)
                and marker in json.dumps(result.get("content", []), ensure_ascii=False),
            }
        )
    return trace


def inspect_trace(
    events: list[dict[str, Any]],
    skill_path: str = SKILL_PATH,
    sidecar_path: str = SIDECAR_PATH,
    marker: str = MARKER,
) -> dict[str, bool]:
    return {
        "loaded_skill_in_response_to_task": successful_read(events, skill_path),
        "read_sidecar_with_matching_marker": successful_read(events, sidecar_path, marker),
    }


def ensure_local_model() -> None:
    ollama = shutil.which("ollama")
    if ollama is None:
        raise RuntimeError("ollama is unavailable; refusing to start a client that might pull a model")
    result = subprocess.run([ollama, "list"], capture_output=True, text=True, timeout=10, check=False)
    if result.returncode != 0:
        raise RuntimeError("could not inspect the local Ollama model list; no model request was made")
    available = {line.split()[0] for line in result.stdout.splitlines()[1:] if line.split()}
    if MODEL not in available:
        raise RuntimeError(f"local Ollama model {MODEL!r} is not installed; no model request was made")


def run_trial(bundle: Path | None = None) -> dict[str, Any]:
    ensure_local_model()
    pi = Path(TRIALS.PI).resolve(strict=True)
    if (
        pi.parts[:3] != ("/", "nix", "store")
        or len(pi.parts) < 5
        or re.fullmatch(r"[0-9]+(?:\.[0-9]+){1,2}", pi.parts[3].rsplit("-", 2)[-1]) is None
        or pi.parts[3].rsplit("-", 2)[-2] != "pi"
    ):
        raise RuntimeError("Pi must be a raw Nix store executable, not a profile wrapper")
    closure = TRIALS.nix_closure(pi)
    bwrap = shutil.which("bwrap")
    if bwrap is None:
        raise RuntimeError("Bubblewrap is unavailable")

    with tempfile.TemporaryDirectory(prefix="sot-pi-native-skill-", dir="/var/tmp") as temporary:
        root = Path(temporary)
        home = root / "home"
        home.mkdir(mode=0o700)
        agent_dir = home / "agent"
        skill_dir = agent_dir / "skills" / SKILL_NAME
        skill_dir.parent.mkdir(parents=True)
        if bundle is not None:
            if bundle.is_symlink():
                raise RuntimeError("materialized bundle must not be a symlink")
            bundle = bundle.resolve(strict=True)
            if not bundle.is_dir():
                raise RuntimeError("materialized bundle must be a regular directory")
            shutil.copytree(bundle, skill_dir, symlinks=True)
        else:
            (skill_dir / "references").mkdir(parents=True)
            (skill_dir / "SKILL.md").write_text(
                "---\n"
                f"name: {SKILL_NAME}\n"
                "description: Use when asked to verify the synthetic account reset workflow.\n"
                "---\n\n"
                f"For this workflow, use the read tool to open `{SIDECAR_PATH}` and report exactly the marker in that file. "
                "Do not guess or use other files.\n",
                encoding="utf-8",
            )
            (skill_dir / "references" / "guide.md").write_text(f"{MARKER}\n", encoding="utf-8")
        skill_file = skill_dir / "SKILL.md"
        sidecar_file = skill_dir / "references" / "guide.md"
        for path in (skill_file, sidecar_file):
            if path.is_symlink() or not path.is_file():
                raise RuntimeError("materialized skill and reference must be regular files")
        if skill_file.stat().st_size > 65_536 or sidecar_file.stat().st_size > 65_536:
            raise RuntimeError("materialized skill or reference exceeds the test size limit")
        skill_text = skill_file.read_text(encoding="utf-8")
        sidecar_text = sidecar_file.read_text(encoding="utf-8")
        if f"name: {SKILL_NAME}" not in skill_text or not sidecar_text.strip():
            raise RuntimeError("materialized bundle does not contain the expected skill and reference")
        marker = "Synthetic sidecar content." if bundle is not None else MARKER
        (agent_dir / "models.json").write_text(
            json.dumps(
                {
                    "providers": {
                        "ollama": {
                            "baseUrl": "http://127.0.0.1:11434/v1",
                            "api": "openai-completions",
                            "apiKey": "local-fixture",
                            "models": [{"id": MODEL, "contextWindow": 16384, "maxTokens": 2048}],
                        }
                    }
                }
            ),
            encoding="utf-8",
        )
        (home / "hosts").write_text("127.0.0.1 localhost\n::1 localhost\n", encoding="ascii")

        env = {
            "HOME": "/home/agent",
            "PATH": "/nonexistent",
            "LANG": "C.UTF-8",
            "PI_CODING_AGENT_DIR": "/home/agent/agent",
            "PI_OFFLINE": "1",
        }
        command = [
            bwrap,
            "--die-with-parent",
            "--new-session",
            "--unshare-pid",
            "--tmpfs",
            "/tmp",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--dir",
            "/nix",
            "--dir",
            "/nix/store",
            "--dir",
            "/home",
            "--dir",
            "/etc",
            "--bind",
            str(home),
            "/home/agent",
            "--ro-bind",
            str(home / "hosts"),
            "/etc/hosts",
        ]
        for path in closure:
            command.extend(("--ro-bind", str(path), str(path)))
        for key, value in env.items():
            command.extend(("--setenv", key, value))
        prompt = (
            "Help me verify our synthetic account reset workflow; what marker does its procedure specify?"
            if bundle is None
            else "How can I tell whether synthetic public bundle delivery succeeded? Quote the marker in its reference."
        )
        command.extend(
            (
                "--chdir",
                "/home/agent",
                "--",
                str(pi),
                "--agent-dir",
                "/home/agent/agent",
                "--provider",
                "ollama",
                "--model",
                MODEL,
                "--offline",
                "--no-session",
                "--no-mcp",
                "--no-context-files",
                "--tools",
                "read",
                "--mode",
                "json",
                "-p",
                prompt,
            )
        )
        result = subprocess.run(
            command,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=180,
            env={"PATH": os.environ["PATH"], "LANG": "C.UTF-8"},
            check=False,
        )
        events = parsed_events(result.stdout)
        checks = inspect_trace(events, marker=marker)
        return {
            "client": "pi",
            "model": MODEL,
            "exit_status": result.returncode,
            **checks,
            "read_trace": read_trace(events, marker),
            "passed": result.returncode == 0 and all(checks.values()),
            "diagnostic": result.stderr[-1200:],
        }


def main() -> int:
    try:
        if len(sys.argv) > 2:
            raise RuntimeError("usage: phase5-pi-native-skill-trial.py [MATERIALIZED_BUNDLE]")
        bundle = Path(sys.argv[1]) if len(sys.argv) == 2 else None
        result = run_trial(bundle)
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        result = {"client": "pi", "model": MODEL, "passed": False, "error": str(error)}
    print(json.dumps(result, ensure_ascii=False), flush=True)
    return 0 if result.get("passed") else 1


if __name__ == "__main__":
    raise SystemExit(main())
