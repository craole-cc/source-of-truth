#!/usr/bin/env python3
"""Run rustdoc-based API checks for every workspace library target.

This driver intentionally has no per-crate skip list. A crate that does not
meet a published Rust rule remains visible as a failure until the rule or its
scope is changed in the published source of truth.
"""

from __future__ import annotations

import json
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Sequence


RUSTDOC_FLAGS = [
    "-Z",
    "unstable-options",
    "--output-format",
    "json",
    "--document-private-items",
]
CHECKERS = (
    "check-rust-entry-points.py",
    "check-error-exports.py",
    "check-rust-public-prelude.py",
)
LIBRARY_TARGET_KINDS = {"lib", "proc-macro", "dylib", "cdylib", "staticlib"}
LIBRARY_CRATE_TYPES = {"lib", "rlib", "proc-macro", "dylib", "cdylib", "staticlib"}


@dataclass(frozen=True)
class LibraryTarget:
    package: str
    target: str
    manifest: str


def workspace_libraries(metadata: dict) -> list[LibraryTarget]:
    """Return workspace targets that produce Rust library crate types."""
    workspace_members = set(metadata["workspace_members"])
    targets = []
    for package in metadata["packages"]:
        if package["id"] not in workspace_members:
            continue
        for target in package["targets"]:
            target_kinds = set(target.get("kind", []))
            crate_types = set(target.get("crate_types", []))
            if target_kinds.intersection(LIBRARY_TARGET_KINDS) or crate_types.intersection(LIBRARY_CRATE_TYPES):
                targets.append(
                    LibraryTarget(
                        package=package["name"],
                        target=target["name"],
                        manifest=package["manifest_path"],
                    )
                )
    return sorted(targets, key=lambda target: (target.package, target.target))


def rustdoc_json_path(metadata: dict, target: LibraryTarget) -> Path:
    return Path(metadata["target_directory"]) / "doc" / f"{target.target}.json"


def rustdoc_command(target: LibraryTarget) -> list[str]:
    return [
        "cargo",
        "rustdoc",
        "--manifest-path",
        target.manifest,
        "--package",
        target.package,
        "--lib",
        "--locked",
        "--",
        *RUSTDOC_FLAGS,
    ]


def run_command(command: Sequence[str], cwd: Path) -> int:
    return subprocess.run(command, cwd=cwd, check=False).returncode


def main(run: Callable[[Sequence[str], Path], int] = run_command) -> int:
    root = Path(__file__).resolve().parent.parent
    metadata_command = ["cargo", "metadata", "--no-deps", "--locked", "--format-version=1"]
    try:
        metadata_result = subprocess.run(
            metadata_command,
            cwd=root,
            check=True,
            capture_output=True,
            text=True,
        )
        metadata = json.loads(metadata_result.stdout)
    except (OSError, subprocess.CalledProcessError, json.JSONDecodeError) as error:
        print(f"Rust API checks: cannot read Cargo workspace metadata: {error}", file=sys.stderr)
        return 2

    libraries = workspace_libraries(metadata)
    if not libraries:
        print("Rust API checks: no workspace library targets found", file=sys.stderr)
        return 2

    failed = False
    for target in libraries:
        label = f"{target.package} ({target.target})"
        rustdoc_json = rustdoc_json_path(metadata, target)
        try:
            rustdoc_json.unlink(missing_ok=True)
        except OSError as error:
            print(f"Rust API checks: cannot remove stale rustdoc JSON {rustdoc_json}: {error}", file=sys.stderr)
            failed = True
            continue
        print(f"Rust API checks: generating rustdoc JSON for {label}", flush=True)
        if run(rustdoc_command(target), root):
            print(f"Rust API checks: rustdoc failed for {label}", file=sys.stderr)
            failed = True
            continue

        if not rustdoc_json.is_file():
            print(f"Rust API checks: rustdoc did not create {rustdoc_json}", file=sys.stderr)
            failed = True
            continue

        for checker in CHECKERS:
            command = [sys.executable, str(root / "build" / checker), str(rustdoc_json)]
            print(f"Rust API checks: {label}: {checker}", flush=True)
            if run(command, root):
                failed = True

    if failed:
        print(
            "Rust API checks failed. Resolve reported crate violations; this driver does not skip crates.",
            file=sys.stderr,
        )
        return 1
    print(f"Rust API checks passed for {len(libraries)} workspace library targets")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
