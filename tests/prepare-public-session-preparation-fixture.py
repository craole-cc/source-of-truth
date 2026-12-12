#!/usr/bin/env python3
"""Create pinned runtime inputs and an empty-state synthetic archive for Rust preparation tests."""

from __future__ import annotations

import importlib.util
import json
import os
import shutil
import sys
from functools import partial
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROBE_PATH = ROOT / "tests/public-session-helper-guarded-probe.py"
SPEC = importlib.util.spec_from_file_location(
    "guarded_public_session_probe", PROBE_PATH
)
if SPEC is None or SPEC.loader is None:
    raise RuntimeError("could not load guarded fixture helpers")
PROBE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = PROBE
SPEC.loader.exec_module(PROBE)
# The Rust test owns the builder's group and terminates its members on timeout.
PROBE.run_bounded = partial(PROBE.run_bounded, own_process_group=False)


def refresh_inputs(
    base: Path, first: dict[str, str], python: Path, git: Path
) -> dict[str, str]:
    repository = Path(first["repository"])
    public_marker = "REFRESH_PUBLIC_CANARY_f42e194577d65397b12c"
    private_marker = "REFRESH_PRIVATE_CANARY_e35aa666386658235e1d"
    for relative, old, new in (
        (f"public/{PROBE.PUBLIC_NOTE}", first["public_marker"], public_marker),
        (f"private/{PROBE.PRIVATE_NOTE}", first["private_marker"], private_marker),
    ):
        note = repository / "library" / relative
        note.write_text(
            note.read_text(encoding="utf-8").replace(old, new), encoding="utf-8"
        )
    PROBE.run_checked(
        [
            str(git),
            "-C",
            str(repository),
            "-c",
            "user.name=Synthetic Public Probe",
            "-c",
            "user.email=public-probe@example.invalid",
            "commit",
            "--quiet",
            "--all",
            "-m",
            "second synthetic public generation",
        ],
        timeout=20,
    )
    commit = (
        PROBE.run_checked(
            [str(git), "-C", str(repository), "rev-parse", "HEAD"], timeout=20
        )
        .decode("ascii")
        .strip()
    )
    generation = Path(first["snapshot_state"]) / f"source-of-truth-memory.{commit}"
    source = generation / "source" / "library"
    mirror = base / "refresh-mirror"
    state = base / "refresh-state"
    state.mkdir(mode=0o700)
    for tree in (source, mirror):
        shutil.copytree(repository / "library" / "public", tree / "public")
    (generation / "snapshot.commit").write_text(f"{commit}\n", encoding="ascii")
    launcher = generation / "serve-mcp.sh"
    launcher.write_text("#!/bin/sh\nexit 0\n", encoding="ascii")
    launcher.chmod(0o700)
    manifest = Path(first["manifest"]).with_name("refresh-tree.manifest.json")
    PROBE.verify_public_snapshot(
        python,
        ROOT / "build/verify-public-archive.py",
        git,
        repository,
        commit,
        source,
        mirror,
        manifest,
        write_manifest=True,
        prepared_project="sot-public",
    )
    return {
        **first,
        "commit": commit,
        "source": str(source),
        "mirror": str(mirror),
        "state": str(state),
        "manifest": str(manifest),
        "config": str(Path(first["config"]).with_name("refresh-runtime.json")),
        "public_marker": public_marker,
        "private_marker": private_marker,
    }


def prepare(base: Path, output: Path, *, include_refresh: bool) -> None:
    if os.getpgrp() != os.getpid():
        raise RuntimeError("fixture builder requires a dedicated process group")
    if os.geteuid() == 0 or not os.environ.get("IN_NIX_SHELL"):
        raise RuntimeError("run as an unprivileged user inside nix develop")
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
    if not base.is_dir() or next(base.iterdir(), None) is not None:
        raise RuntimeError("fixture root must exist and be empty")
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
    python = runtime / "bin/python"
    basic_memory = runtime / "bin/basic-memory"
    (
        repository,
        source_staging,
        mirror,
        state,
        config_dir,
        snapshot_state,
        broker_state,
    ) = (
        base / name
        for name in (
            "repository",
            "source-staging",
            "mirror",
            "state",
            "config",
            "snapshot-state",
            "broker-state",
        )
    )
    for directory in (
        repository,
        source_staging,
        mirror,
        state,
        config_dir,
        snapshot_state,
    ):
        directory.mkdir(mode=0o700)
    public_marker = "PREP_PUBLIC_CANARY_46fb37a1409a48bb9ff0"
    private_marker = "PREP_PRIVATE_CANARY_343d3a98cce2485999e2"
    commit = PROBE.create_public_snapshot(
        git, repository, source_staging, mirror, public_marker, private_marker, include_skill=True
    )
    if os.environ.get("SOT_PHASE5_ARCHIVE_STAGER") == "1":
        status, stdout, stderr = PROBE.run_bounded(
            [str(Path(sys.executable).resolve(strict=True)), str(ROOT / "build/prepare-public-generation.py"),
             "--repository", str(repository), "--commit", commit, "--vault", "library",
             "--parent", str(snapshot_state), "--git", str(git),
             "--verifier", str(ROOT / "build/verify-public-archive.py")], timeout=180,
        )
        if status:
            raise RuntimeError(f"public archive stager failed: {stderr.decode(errors='replace')}")
        staged = json.loads(stdout)
        source = Path(staged["source"])
        mirror = Path(staged["mirror"])
        manifest = Path(staged["manifest"])
    else:
        generation = snapshot_state / f"source-of-truth-memory.{commit}"
        source = generation / "source" / "library"
        source.parent.mkdir(parents=True)
        shutil.move(str(source_staging), str(source))
        (generation / "snapshot.commit").write_text(f"{commit}\n", encoding="ascii")
        launcher = generation / "serve-mcp.sh"
        launcher.write_text("#!/bin/sh\nexit 0\n", encoding="ascii")
        launcher.chmod(0o700)
        manifest = config_dir / "public-tree.manifest.json"
        PROBE.verify_public_snapshot(
            python,
            ROOT / "build/verify-public-archive.py",
            git,
            repository,
            commit,
            source,
            mirror,
            manifest,
            write_manifest=True,
            prepared_project="sot-public",
        )
    closure = config_dir / "store-paths"
    status, stdout, stderr = PROBE.run_bounded(
        [
            str(nix),
            "path-info",
            "--recursive",
            str(runtime),
            str(model_cache),
            str(bubblewrap.parents[1]),
        ],
        timeout=60,
    )
    if status:
        raise RuntimeError(
            f"could not enumerate pinned runtime closure: {stderr.decode(errors='replace')}"
        )
    closure_paths = tuple(sorted({Path(line) for line in stdout.decode().splitlines()}))
    if not closure_paths or any(
        path.parent != Path("/nix/store") for path in closure_paths
    ):
        raise RuntimeError("runtime closure has paths outside /nix/store")
    closure.write_text("".join(f"{path}\n" for path in closure_paths), encoding="utf-8")
    config_path = config_dir / "public-runtime.json"
    first = {
        "repository": str(repository),
        "source": str(source),
        "mirror": str(mirror),
        "manifest": str(manifest),
        "commit": commit,
        "state": str(state),
        "resource_root": str(ROOT),
        "runtime_python": str(python.resolve(strict=True)),
        "verifier_python": str(Path(sys.executable).resolve(strict=True)),
        "git": str(git),
        "unshare": str(unshare),
        "bubblewrap": str(bubblewrap),
        "basic_memory": str(basic_memory.resolve(strict=True)),
        "model_cache": str(model_cache),
        "mount": str(mount),
        "umount": str(umount),
        "closure": str(closure),
        "config": str(config_path),
        "snapshot_state": str(snapshot_state),
        "broker_state": str(broker_state),
        "public_marker": public_marker,
        "private_marker": private_marker,
    }
    fixture: dict[str, object] = dict(first)
    if include_refresh:
        fixture["refresh"] = refresh_inputs(base, first, python, git)
    output.write_text(json.dumps(fixture, sort_keys=True) + "\n", encoding="utf-8")


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser()
    parser.add_argument("--base", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--include-refresh", action="store_true")
    args = parser.parse_args()
    prepare(args.base, args.output, include_refresh=args.include_refresh)
