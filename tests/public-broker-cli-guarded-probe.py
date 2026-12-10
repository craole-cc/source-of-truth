#!/usr/bin/env python3
"""Exercise the opt-in CLI public broker with a disposable synthetic vault.

Run serially in the Nix development shell after building sot-cli. The fixture
retains its directory if startup or confirmed cleanup fails.
"""

import hashlib
import json
import os
import selectors
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main() -> int:
    root = Path(tempfile.mkdtemp(prefix="sot-public-cli-probe-", dir="/var/tmp"))
    fixture_dir = root / "fixture"
    fixture_dir.mkdir()
    fixture_path = root / "fixture.json"
    env = {"HOME": str(root), "PATH": os.environ["PATH"], "LANG": "C.UTF-8",
           "IN_NIX_SHELL": os.environ.get("IN_NIX_SHELL", "pure"), "SOT_PHASE5_ARCHIVE_STAGER": "1"}
    for name in ("SOT_PHASE5_PI_NATIVE_SKILL", "SOT_PHASE5_PI", "SOT_PHASE5_MODEL"):
        if name in os.environ:
            env[name] = os.environ[name]
    owned = None
    cleaned = False
    try:
        builder = subprocess.Popen([sys.executable, "-B", str(ROOT / "tests/prepare-public-session-preparation-fixture.py"),
                                    "--base", str(fixture_dir), "--output", str(fixture_path)],
                                   env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, start_new_session=True)
        try:
            _, builder_error = builder.communicate(timeout=180)
        except subprocess.TimeoutExpired:
            os.killpg(builder.pid, signal.SIGKILL)
            builder.communicate(timeout=10)
            raise RuntimeError("fixture builder timed out")
        if builder.returncode:
            raise RuntimeError(f"fixture builder failed: {builder_error[-2000:]}")
        fixture = json.loads(fixture_path.read_text())
        verifier_home = root / "verifier-home"
        verifier_home.mkdir()
        config = {name: fixture[name] for name in ("repository", "commit", "source", "mirror", "manifest", "broker_state",
                  "verifier_python", "git", "resource_root", "runtime_python", "unshare", "bubblewrap", "basic_memory",
                  "model_cache", "mount", "umount", "closure", "state")}
        config.update({"vault": "library", "verifier_home": str(verifier_home), "runtime_config": fixture["config"]})
        config_path = root / "public-broker.json"
        config_path.write_text(json.dumps(config), encoding="utf-8")
        binary = ROOT / "target/debug/sot-cli"
        with (root / "stderr").open("wb") as diagnostic:
            owned = subprocess.Popen([str(binary), "--public-broker", str(config_path)], stdin=subprocess.DEVNULL,
                                     stdout=subprocess.PIPE, stderr=diagnostic, env=env, start_new_session=True, text=True)
            assert owned.stdout is not None
            selector = selectors.DefaultSelector()
            selector.register(owned.stdout, selectors.EVENT_READ)
            if not selector.select(600):
                raise RuntimeError("public CLI did not become ready")
            line = owned.stdout.readline().strip()
            prefix = "Public broker client: "
            if not line.startswith(prefix):
                raise RuntimeError(f"public CLI did not return its client path: {line!r}; "
                                   f"diagnostic: {(root / 'stderr').read_text()[-2000:]}")
            client = Path(line[len(prefix):])
            commit = fixture["commit"]
            requests = [
                {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"cli-fixture","version":"1"}}},
                {"jsonrpc":"2.0","method":"notifications/initialized"},
                {"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"sot_skills_select","arguments":{"id":"skill-synthetic"}}},
                {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/synthetic.md","exact_source":True,"expected_snapshot_commit":commit}}},
                {"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"private/skills/private-companion.md"}}},
            ]
            response = subprocess.run([str(client)], input="".join(json.dumps(item)+"\n" for item in requests),
                                      capture_output=True, text=True, timeout=60, env=env)
            if response.returncode:
                raise RuntimeError(f"public broker client failed: {response.stderr[-1000:]}")
            messages = {item.get("id"): item for item in map(json.loads, response.stdout.splitlines()) if "id" in item}
            if messages[2]["result"]["structuredContent"]["snapshot_commit"] != commit:
                raise RuntimeError("skill selection was not pinned")
            read_result = messages[3]["result"]
            body = read_result["content"][0]["text"]
            if ("Synthetic skill body." not in body or "error" not in messages[4]
                    or read_result["structuredContent"]["snapshot_commit"] != commit
                    or read_result["structuredContent"]["source_sha256"] != hashlib.sha256(body.encode()).hexdigest()):
                raise RuntimeError("public pinned read, digest, or private denial failed")
            if fixture["private_marker"] in response.stdout:
                raise RuntimeError("private canary leaked in public broker response")
            destination = root / "synthetic-bundle"
            materialized = subprocess.run([str(binary), "--materialize-skill", "synthetic-bundle", "--launcher", str(client),
                                           "--destination", str(destination)], capture_output=True, text=True, timeout=90, env=env)
            if materialized.returncode:
                raise RuntimeError(f"bundle materialization failed: {materialized.stderr[-1000:]}")
            if "Synthetic sidecar content." not in (destination / "references/guide.md").read_text():
                raise RuntimeError("materialized sidecar content is missing")
            if os.environ.get("SOT_PHASE5_BUNDLE_AGENTS") == "1":
                trials = subprocess.run([sys.executable, "-B", str(ROOT / "tests/phase5-bundle-agent-trials.py"), str(destination)],
                                        capture_output=True, text=True, timeout=540, env=env)
                print(trials.stdout, end="", flush=True)
                if trials.returncode:
                    raise RuntimeError(f"bundle agent trial failed: {trials.stderr[-1000:]}")
            owned.send_signal(signal.SIGTERM)
            status = owned.wait(timeout=45)
            if status:
                raise RuntimeError(f"public CLI shutdown failed with status {status}")
            cleaned = True
        print("Synthetic public CLI startup, pinned read, bundle materialization, private denial, and SIGTERM shutdown passed.")
        return 0
    except (KeyError, ValueError, OSError, RuntimeError, subprocess.SubprocessError) as error:
        if owned is not None and owned.poll() is None:
            owned.terminate()
            try:
                owned.wait(timeout=45)
            except subprocess.TimeoutExpired:
                owned.kill()
                owned.wait(timeout=10)
        print(f"public CLI fixture failed: {error}; retained fixture: {root}", file=sys.stderr)
        return 1
    finally:
        if cleaned:
            shutil.rmtree(root)


if __name__ == "__main__":
    raise SystemExit(main())
