#!/usr/bin/env python3
"""Prepare pinned runtime inputs for the ignored Rust public MCP host fixture."""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROBE_PATH = ROOT / "tests/public-session-helper-guarded-probe.py"
SPEC = importlib.util.spec_from_file_location("guarded_public_session_probe", PROBE_PATH)
if SPEC is None or SPEC.loader is None:
    raise RuntimeError("could not load the existing guarded public-session fixture helpers")
PROBE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = PROBE
SPEC.loader.exec_module(PROBE)


def prepare(base: Path, output: Path) -> None:
    if os.geteuid() == 0:
        raise RuntimeError("run the real public-session fixture as an unprivileged user")
    if not os.environ.get("IN_NIX_SHELL"):
        raise RuntimeError("run the real public-session fixture in nix develop")
    nix = PROBE.resolve_executable("nix")
    runtime = PROBE.nix_output(
        ".#packages.x86_64-linux.basic-memory-runtime-prototype.outPath", nix
    )
    model_cache = PROBE.nix_output(
        ".#packages.x86_64-linux.fastembed-model-cache-prototype.outPath", nix
    )
    bubblewrap = PROBE.resolve_executable("bwrap")
    unshare = PROBE.resolve_executable("unshare")
    mount = PROBE.resolve_executable("mount")
    umount = PROBE.resolve_executable("umount")
    git = PROBE.resolve_executable("git")
    PROBE.require_same_package((mount, umount), "util-linux-2.42.2-mount")
    PROBE.require_same_package((unshare,), "util-linux-2.42.2-bin")
    PROBE.require_same_package((nix,), "nix-2.35.6")
    status, stdout, stderr = PROBE.run_bounded([str(bubblewrap), "--version"], timeout=10)
    if status or b"0.11.2" not in stdout + stderr:
        raise RuntimeError("Bubblewrap is not the pinned 0.11.2 executable")

    runtime_python = (runtime / "bin/python").resolve(strict=True)
    basic_memory = (runtime / "bin/basic-memory").resolve(strict=True)
    helper = ROOT / "build/public-session-helper.py"
    supervisor = ROOT / "build/public-session-supervisor.py"
    verifier = ROOT / "build/verify-public-archive.py"
    for path in (runtime_python, basic_memory, helper, supervisor, verifier):
        if not path.is_file():
            raise RuntimeError(f"required fixture executable/resource is missing: {path}")

    closure_status, closure_output, closure_error = PROBE.run_bounded(
        [str(nix), "path-info", "--recursive", str(runtime), str(model_cache), str(bubblewrap.parents[1])],
        timeout=60,
    )
    if closure_status:
        raise RuntimeError(f"could not enumerate pinned runtime closure: {closure_error.decode(errors='replace')}")
    closure = tuple(sorted({Path(line) for line in closure_output.decode().splitlines()}))
    if not closure or any(path.parent != Path("/nix/store") for path in closure):
        raise RuntimeError("pinned closure manifest contains paths outside /nix/store")

    mount_fd, user_fd, operator_uid, operator_gid = PROBE.namespace_fds()
    try:
        if not PROBE.namespace_preflight(
            unshare,
            Path(sys.executable).resolve(strict=True),
            mount_fd,
            user_fd,
            operator_uid,
            operator_gid,
        ):
            raise SystemExit(77)
    finally:
        os.close(mount_fd)
        os.close(user_fd)

    if not base.is_dir() or next(base.iterdir(), None) is not None:
        raise RuntimeError("Rust fixture root must already exist and be empty")
    repository = base / "repository"
    source = base / "source"
    mirror = base / "mirror"
    state = base / "state"
    config_dir = base / "config"
    for directory in (repository, source, mirror, state, config_dir):
        directory.mkdir(mode=0o700)
    public_marker = "RUST_PUBLIC_MCP_CANARY_4d85d86258b744509e90"
    private_marker = "RUST_PRIVATE_COMPANION_CANARY_2509ff78c0d64f7480dd"
    commit = PROBE.create_public_snapshot(
        git, repository, source, mirror, public_marker, private_marker
    )
    closure_manifest = config_dir / "store-paths"
    closure_manifest.write_text("".join(f"{path}\n" for path in closure), encoding="utf-8")
    closure_digest = PROBE.hashlib.sha256(closure_manifest.read_bytes()).hexdigest()
    manifest = config_dir / "public-tree.manifest.json"
    PROBE.verify_public_snapshot(
        Path(sys.executable).resolve(strict=True),
        verifier,
        git,
        repository,
        commit,
        source,
        mirror,
        manifest,
        write_manifest=True,
    )
    manifest_digest = PROBE.hashlib.sha256(manifest.read_bytes()).hexdigest()
    generation = PROBE.hashlib.sha256(
        b"sot-public-generation-v1\0" + bytes.fromhex(manifest_digest)
    ).hexdigest()
    public_mirror = mirror / "public"
    PROBE.prepare_basic_memory(
        bubblewrap,
        runtime_python,
        basic_memory,
        model_cache,
        closure,
        public_mirror,
        state,
    )
    PROBE.verify_public_snapshot(
        Path(sys.executable).resolve(strict=True),
        verifier,
        git,
        repository,
        commit,
        source,
        mirror,
        manifest,
        write_manifest=False,
    )
    mirror_digest = PROBE.helper_public_mirror_digest(public_mirror, generation)
    PROBE.write_state_receipt(state, generation, manifest_digest, mirror_digest, closure_digest)
    state_digest = PROBE.helper_state_digest(state, generation)
    config = config_dir / "public-runtime.json"
    config_values = {
        "mount_executable": str(mount),
        "umount_executable": str(umount),
        "bubblewrap": str(bubblewrap),
        "runtime_python": str(runtime_python),
        "basic_memory": str(basic_memory),
        "model_cache": str(model_cache),
        "public_mirror": str(public_mirror),
        "state_root": str(state),
        "repository": str(repository),
        "public_source": str(source),
        "closure_manifest": str(closure_manifest),
        "closure_manifest_sha256": closure_digest,
        "public_generation": generation,
        "public_manifest_sha256": manifest_digest,
        "public_mirror_sha256": mirror_digest,
        "state_digest": state_digest,
    }
    PROBE.write_config(config, config_values)
    output.write_text(
        json.dumps(
            {
                "supervisor": str(supervisor),
                "unshare": str(unshare),
                "runtime_python": str(runtime_python),
                "helper": str(helper),
                "config": str(config),
                "public_marker": public_marker,
                "private_marker": private_marker,
            },
            sort_keys=True,
        )
        + "\n",
        encoding="utf-8",
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    arguments = parser.parse_args()
    try:
        prepare(arguments.base, arguments.output)
    except SystemExit:
        raise
    except (OSError, RuntimeError, ValueError, PROBE.ProbeError) as error:
        print(f"fixture preparation failed: {error}", file=sys.stderr)
        return 1
    print("PASS: prepared pinned Basic Memory runtime and synthetic public generation")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
