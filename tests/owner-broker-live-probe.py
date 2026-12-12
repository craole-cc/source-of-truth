#!/usr/bin/env python3
"""Run the synthetic live owner-vault broker test with disposable state."""

import json
import os
import signal
import subprocess
import sys
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
TEST = "live_owner_broker_selects_and_reads_synthetic_internal_and_private_skills"


def build_cli_binary(env: dict[str, str]) -> Path:
    result = subprocess.run(
        [
            "nix",
            "develop",
            "-c",
            "cargo",
            "build",
            "--locked",
            "-p",
            "sot-cli",
            "--bin",
            "sot-cli",
            "--message-format=json",
        ],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
        timeout=240,
        check=False,
    )
    if result.returncode:
        raise RuntimeError(f"could not build sot-cli: {result.stderr[-2000:]}")
    for line in result.stdout.splitlines():
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        if message.get("reason") == "compiler-artifact" and message.get("target", {}).get("name") == "sot-cli":
            executable = message.get("executable")
            if executable:
                path = Path(executable).resolve(strict=True)
                if path.is_file() and os.access(path, os.X_OK):
                    return path
    raise RuntimeError("cargo build did not report the sot-cli executable")


def main() -> int:
    env = os.environ.copy()
    for name in (
        "SOT_VAULT_ROOT",
        "SOT_CONFIG",
        "SOT_CONFIG_HOME",
        "SOT_AGENT_MIRROR_SCRIPT",
        "SOT_BASIC_MEMORY",
        "SOT_MODEL_CACHE_SEED",
    ):
        env.pop(name, None)

    cli = build_cli_binary(env)

    with tempfile.TemporaryDirectory(prefix="sot-owner-broker-live-", dir="/var/tmp") as fixture:
        state_dir = Path(fixture) / "state"
        state_dir.mkdir(mode=0o700)
        command = [
            "nix",
            "develop",
            "-c",
            "env",
            f"SOT_VAULT_STATE_DIR={state_dir}",
            f"SOT_PHASE5_SOT_CLI={cli}",
            "cargo",
            "test",
            "--locked",
            "-p",
            "sot-controller",
            "--lib",
            TEST,
            "--",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ]
        process = subprocess.Popen(command, cwd=ROOT, env=env, start_new_session=True)
        try:
            return process.wait(timeout=180)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGTERM)
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait()
            print("live owner-broker cargo test exceeded 180 seconds", file=sys.stderr)
            return 124


if __name__ == "__main__":
    raise SystemExit(main())
