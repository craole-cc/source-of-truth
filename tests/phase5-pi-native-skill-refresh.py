#!/usr/bin/env python3
"""Exercise native Pi skill refresh with a disposable live owner bundle."""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import pty
import re
import selectors
import shutil
import signal
import struct
import subprocess
import sys
import termios
import tempfile
import time
from pathlib import Path
from typing import Any

CLIENT_TRIALS = Path(__file__).with_name("phase5-client-trials.py")
SPEC = importlib.util.spec_from_file_location("phase5_client_trials", CLIENT_TRIALS)
TRIALS = importlib.util.module_from_spec(SPEC)
assert SPEC is not None and SPEC.loader is not None
SPEC.loader.exec_module(TRIALS)

NATIVE_TRIAL = Path(__file__).with_name("phase5-pi-native-skill-trial.py")
NATIVE_SPEC = importlib.util.spec_from_file_location("phase5_pi_native_skill_trial", NATIVE_TRIAL)
NATIVE = importlib.util.module_from_spec(NATIVE_SPEC)
assert NATIVE_SPEC is not None and NATIVE_SPEC.loader is not None
NATIVE_SPEC.loader.exec_module(NATIVE)

MODEL = os.environ.get("SOT_PHASE5_MODEL", "qwen3:4b-instruct")
STARTUP_TIMEOUT_SECONDS = 20
TURN_TIMEOUT_SECONDS = 180
RELOAD_SETTLE_SECONDS = 2
ANSI_ESCAPE = re.compile(r"\x1b(?:\[[0-?]*[ -/]*[@-~]|\].*?(?:\x07|\x1b\\))")
READY_TEXT = "Press ctrl+o to show full startup help and loaded resources."
RELOAD_TEXT = "Reloaded keybindings, extensions, skills, prompts, themes, and context files"


def session_events(session_dir: Path) -> list[dict[str, Any]]:
    events: list[dict[str, Any]] = []
    for path in session_dir.rglob("*.jsonl"):
        try:
            lines = path.read_text(encoding="utf-8").splitlines()
        except (OSError, UnicodeDecodeError):
            continue
        for line in lines:
            try:
                value = json.loads(line)
            except json.JSONDecodeError:
                continue
            if isinstance(value, dict):
                events.append(value)
    return events


def owner_cli_materialize(cli: Path, launcher: Path, visibility: str, skill: str, destination: Path) -> str:
    command = [
        str(cli),
        "--materialize-owner-skill",
        skill,
        "--visibility",
        visibility,
        "--launcher",
        str(launcher),
        "--destination",
        str(destination),
    ]
    result = subprocess.run(
        ["timeout", "--signal=TERM", "--kill-after=2s", "90s", *command],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=95,
        env={"PATH": os.environ["PATH"], "LANG": "C.UTF-8"},
        check=False,
    )
    if result.returncode != 0:
        raise RuntimeError(f"owner CLI failed ({result.returncode}): {result.stderr[-1200:]}")
    if f"Materialized {visibility} skill {skill}" not in result.stdout:
        raise RuntimeError("owner CLI output did not confirm the requested synthetic skill")
    return result.stdout.strip()


def raw_pi_executable() -> Path:
    pi = Path(TRIALS.PI).resolve(strict=True)
    if (
        pi.parts[:3] != ("/", "nix", "store")
        or len(pi.parts) < 5
        or re.fullmatch(r"[0-9]+(?:\.[0-9]+){1,2}", pi.parts[3].rsplit("-", 2)[-1]) is None
        or pi.parts[3].rsplit("-", 2)[-2] != "pi"
    ):
        raise RuntimeError("Pi must be a raw Nix store executable, not a profile wrapper")
    return pi


def ensure_local_model_is_available(home: Path) -> None:
    ollama = shutil.which("ollama")
    if ollama is None:
        raise RuntimeError("ollama is unavailable; refusing to start a client that might pull a model")
    env = {**os.environ, "HOME": str(home)}
    result = subprocess.run([ollama, "list"], capture_output=True, text=True, timeout=10, env=env, check=False)
    if result.returncode != 0:
        raise RuntimeError("could not inspect the local Ollama model list; no model request was made")
    available = {line.split()[0] for line in result.stdout.splitlines()[1:] if line.split()}
    if MODEL not in available:
        raise RuntimeError(f"local Ollama model {MODEL!r} is not installed; no model request was made")


def resize_terminal(fd: int) -> None:
    import fcntl

    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 140, 0, 0))


def terminal_text(output: bytearray) -> str:
    return ANSI_ESCAPE.sub("", output.decode("utf-8", errors="replace"))


def run_refresh(cli: Path, launcher: Path, visibility: str, skill: str, timeout_seconds: int) -> dict[str, Any]:
    pi = raw_pi_executable()
    closure = TRIALS.nix_closure(pi)
    bwrap = shutil.which("bwrap")
    if bwrap is None:
        raise RuntimeError("Bubblewrap is unavailable")
    cli = cli.resolve(strict=True)
    launcher = launcher.resolve(strict=True)
    if not cli.is_file() or not os.access(cli, os.X_OK) or not launcher.is_file() or not os.access(launcher, os.X_OK):
        raise RuntimeError("owner CLI and launcher must be executable regular files")

    with tempfile.TemporaryDirectory(prefix="sot-pi-refresh-", dir="/var/tmp") as temporary:
        root = Path(temporary)
        home = root / "home"
        home.mkdir(mode=0o700)
        ensure_local_model_is_available(home)
        agent_dir = home / "agent"
        skills_root = agent_dir / "skills"
        skills_root.mkdir(parents=True, mode=0o700)
        destination = skills_root / skill
        session_dir = agent_dir / "sessions"
        session_dir.mkdir(mode=0o700)
        models = agent_dir / "models.json"
        models.write_text(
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
        hosts = root / "hosts"
        hosts.write_text("127.0.0.1 localhost\n::1 localhost\n", encoding="ascii")

        if destination.exists() or destination.is_symlink():
            raise RuntimeError("native skill destination must be absent before Pi starts")
        env = {
            "HOME": "/home/agent",
            "PATH": "/nonexistent",
            "LANG": "C.UTF-8",
            "TERM": "xterm-256color",
            "PI_CODING_AGENT_DIR": "/home/agent/agent",
            "PI_CODING_AGENT_SESSION_DIR": "/home/agent/agent/sessions",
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
            str(hosts),
            "/etc/hosts",
        ]
        for path in closure:
            command.extend(("--ro-bind", str(path), str(path)))
        for key, value in env.items():
            command.extend(("--setenv", key, value))
        command.extend(
            (
                "--chdir",
                "/home/agent",
                "--",
                str(pi),
                "--agent-dir",
                "/home/agent/agent",
                "--session-dir",
                "/home/agent/agent/sessions",
                "--provider",
                "ollama",
                "--model",
                MODEL,
                "--offline",
                "--no-mcp",
                "--no-context-files",
                "--tools",
                "read",
                "--tui-mode",
                "regular",
            )
        )

        master, slave = pty.openpty()
        resize_terminal(slave)
        os.set_blocking(master, False)
        process = subprocess.Popen(
            command,
            stdin=slave,
            stdout=slave,
            stderr=slave,
            start_new_session=True,
            env={"PATH": os.environ["PATH"], "LANG": "C.UTF-8"},
            close_fds=True,
        )
        os.close(slave)
        output = bytearray()
        selector = selectors.DefaultSelector()
        selector.register(master, selectors.EVENT_READ)

        def drain(duration: float) -> None:
            deadline = time.monotonic() + duration
            while time.monotonic() < deadline:
                if process.poll() is not None:
                    break
                ready = selector.select(min(0.25, max(0.0, deadline - time.monotonic())))
                for key, _ in ready:
                    try:
                        chunk = os.read(key.fd, 8192)
                    except OSError:
                        return
                    if not chunk:
                        return
                    output.extend(chunk)

        try:
            startup_deadline = time.monotonic() + STARTUP_TIMEOUT_SECONDS
            while time.monotonic() < startup_deadline and READY_TEXT not in terminal_text(output):
                drain(0.25)
            if process.poll() is not None:
                raise RuntimeError(f"Pi exited during startup ({process.returncode})")
            if READY_TEXT not in terminal_text(output):
                raise RuntimeError("Pi did not reach the ready prompt before startup timeout")
            before_materialization = session_events(session_dir)
            if any(
                item.get("type") == "toolCall"
                for event in before_materialization
                for item in NATIVE.nested_objects(event)
            ):
                raise RuntimeError("Pi made a tool call before owner materialization")

            materializer_output = owner_cli_materialize(cli, launcher, visibility, skill, destination)
            skill_file = destination / "SKILL.md"
            sidecar_file = destination / "references" / "guide.md"
            for path in (skill_file, sidecar_file):
                if path.is_symlink() or not path.is_file():
                    raise RuntimeError(f"owner materializer did not publish a regular resource: {path.name}")
            skill_text = skill_file.read_text(encoding="utf-8")
            sidecar_text = sidecar_file.read_text(encoding="utf-8")
            if not sidecar_text.strip():
                raise RuntimeError("owner materializer published an empty sidecar")
            marker_match = re.search(r"Synthetic .* bundle sidecar\.", sidecar_text)
            if marker_match is None:
                raise RuntimeError("synthetic owner sidecar marker does not match the acceptance fixture")
            marker = marker_match.group(0)

            os.write(master, b"/reload\r")
            drain(RELOAD_SETTLE_SECONDS)
            if process.poll() is not None:
                raise RuntimeError("Pi exited after the literal /reload command")
            if RELOAD_TEXT not in terminal_text(output):
                raise RuntimeError("Pi did not confirm that the literal /reload command completed")
            prompt = (
                f"How can I verify delivery of a synthetic {visibility} bundle? "
                "Follow the relevant workflow instructions and report its sidecar marker."
            )
            os.write(master, prompt.encode("utf-8") + b"\r")

            deadline = time.monotonic() + timeout_seconds
            trace_ok = False
            while time.monotonic() < deadline and process.poll() is None:
                drain(0.5)
                events = session_events(session_dir)
                checks = NATIVE.inspect_trace(
                    events,
                    skill_path=f"/home/agent/agent/skills/{skill}/SKILL.md",
                    sidecar_path=f"/home/agent/agent/skills/{skill}/references/guide.md",
                    marker=marker,
                )
                if all(checks.values()):
                    trace_ok = True
                    break
            events = session_events(session_dir)
            checks = NATIVE.inspect_trace(
                events,
                skill_path=f"/home/agent/agent/skills/{skill}/SKILL.md",
                sidecar_path=f"/home/agent/agent/skills/{skill}/references/guide.md",
                marker=marker,
            )
            os.write(master, b"/exit\r")
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGTERM)
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    os.killpg(process.pid, signal.SIGKILL)
                    process.wait()

            return {
                "client": "pi",
                "model": MODEL,
                "visibility": visibility,
                "skill": skill,
                "same_session_refresh": True,
                "literal_reload_confirmed": True,
                "owner_cli_output": materializer_output,
                **checks,
                "read_trace": NATIVE.read_trace(events, marker),
                "passed": trace_ok and all(checks.values()),
                "terminal_tail": output.decode("utf-8", errors="replace")[-1800:],
            }
        finally:
            selector.close()
            os.close(master)
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGTERM)
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    os.killpg(process.pid, signal.SIGKILL)
                    process.wait()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--launcher", type=Path, required=True)
    parser.add_argument("--visibility", choices=("internal", "private"), required=True)
    parser.add_argument("--skill", required=True)
    parser.add_argument("--timeout", type=int, default=TURN_TIMEOUT_SECONDS)
    args = parser.parse_args()
    if not 1 <= args.timeout <= 300:
        parser.error("--timeout must be between 1 and 300 seconds")
    try:
        result = run_refresh(args.cli, args.launcher, args.visibility, args.skill, args.timeout)
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        result = {"client": "pi", "model": MODEL, "passed": False, "error": str(error)}
    print(json.dumps(result, ensure_ascii=False), flush=True)
    return 0 if result.get("passed") else 1


if __name__ == "__main__":
    raise SystemExit(main())
