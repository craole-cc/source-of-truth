#!/usr/bin/env python3
"""Stage and verify a public Git generation without starting Basic Memory.

All paths and the full commit are explicit. The verifier supplies the authoritative
Git/tree correspondence check; this tool does not authenticate the repository or
protect its output from another process running as the same user.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import selectors
import signal
import subprocess
import sys
import tarfile
import tempfile
import time
from pathlib import Path, PurePosixPath

MAX_ARCHIVE_BYTES = 2 * 1024 * 1024 * 1024
MAX_FILE_BYTES = 256 * 1024 * 1024
MAX_ENTRIES = 100_000
TIMEOUT = 120


class PreparationError(Exception):
    """The explicit public generation could not be staged and verified."""


def stop(process: subprocess.Popen) -> None:
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    process.wait(timeout=10)


def archive_git(git: Path, repository: Path, commit: str, vault: str, output: Path, environment: dict[str, str]) -> None:
    command = [str(git), "-C", str(repository), "archive", "--format=tar", "--prefix=public/", f"{commit}:{vault}/public"]
    deadline = time.monotonic() + TIMEOUT
    with tempfile.TemporaryFile() as diagnostic, output.open("xb") as target:
        process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=diagnostic, env=environment, start_new_session=True)
        assert process.stdout is not None
        selector = selectors.DefaultSelector()
        selector.register(process.stdout, selectors.EVENT_READ)
        size = 0
        try:
            while True:
                remaining = deadline - time.monotonic()
                if remaining <= 0 or not selector.select(remaining):
                    raise PreparationError("Git archive exceeded its time limit")
                chunk = os.read(process.stdout.fileno(), 65536)
                if not chunk:
                    break
                size += len(chunk)
                if size > MAX_ARCHIVE_BYTES:
                    raise PreparationError("public archive exceeds the byte limit")
                target.write(chunk)
            status = process.wait(timeout=max(0.01, deadline - time.monotonic()))
            if status:
                diagnostic.seek(0)
                raise PreparationError("Git archive failed: " + diagnostic.read(4096).decode("utf-8", "replace"))
        except BaseException:
            if process.poll() is None:
                stop(process)
            raise
        finally:
            selector.close()
            process.stdout.close()


def extract_archive(archive: Path, source: Path, mirror: Path) -> None:
    seen: set[str] = set()
    total = 0
    with tarfile.open(archive, mode="r:") as entries:
        for index, entry in enumerate(entries, 1):
            if index > MAX_ENTRIES:
                raise PreparationError("public archive exceeds the entry limit")
            name = entry.name.rstrip("/")
            path = PurePosixPath(name)
            parts = name.split("/")
            if (not name or path.is_absolute() or parts[0] != "public"
                    or any(part in {"", ".", ".."} for part in parts)
                    or name in seen or len(parts) > 128):
                raise PreparationError("public archive has an invalid or duplicate path")
            seen.add(name)
            if not (entry.isdir() or entry.isfile()):
                raise PreparationError("public archive contains a link or special file")
            if entry.size > MAX_FILE_BYTES:
                raise PreparationError("public archive contains an oversized file")
            total += entry.size
            if total > MAX_ARCHIVE_BYTES:
                raise PreparationError("public archive content exceeds the byte limit")
            destinations = [root.joinpath(*parts) for root in (source, mirror)]
            if entry.isdir():
                for destination in destinations:
                    destination.mkdir(parents=True, exist_ok=True)
                continue
            for destination in destinations:
                destination.parent.mkdir(parents=True, exist_ok=True)
            content = entries.extractfile(entry)
            if content is None:
                raise PreparationError("public archive file has no content")
            with content, destinations[0].open("xb") as first, destinations[1].open("xb") as second:
                while chunk := content.read(65536):
                    first.write(chunk)
                    second.write(chunk)


def prepare(repository: Path, commit: str, vault: str, parent: Path, git: Path, verifier: Path) -> dict[str, str]:
    for name, path in (("repository", repository), ("parent", parent), ("git", git), ("verifier", verifier)):
        if not path.is_absolute():
            raise PreparationError(f"{name} must be an absolute path")
    repository = repository.resolve(strict=True)
    parent = parent.resolve(strict=True)
    git = git.resolve(strict=True)
    verifier = verifier.resolve(strict=True)
    if not repository.is_dir() or not parent.is_dir() or not git.is_file() or not verifier.is_file():
        raise PreparationError("repository, parent, git, or verifier has the wrong type")
    if parent == repository or parent.is_relative_to(repository) or repository.is_relative_to(parent):
        raise PreparationError("generation parent must be separate from the repository")
    if not re.fullmatch(r"(?:[0-9a-f]{40}|[0-9a-f]{64})", commit):
        raise PreparationError("commit must be a full lowercase Git object ID")
    parts = vault.split("/")
    if not vault or any(part in {"", ".", ".."} or ":" in part for part in parts):
        raise PreparationError("vault must be a non-empty repository-relative path")
    generation = Path(tempfile.mkdtemp(prefix="source-of-truth-memory.", dir=parent))
    source = generation / "source/library"
    mirror = generation / "mirror/library"
    source.mkdir(parents=True)
    mirror.mkdir(parents=True)
    home = generation / "home"
    home.mkdir()
    environment = {"HOME": str(home), "PATH": str(git.parent), "LANG": "C", "LC_ALL": "C",
                   "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_NO_REPLACE_OBJECTS": "1",
                   "GIT_NO_LAZY_FETCH": "1", "GIT_TERMINAL_PROMPT": "0", "GIT_ALLOW_PROTOCOL": ""}
    archive = generation / "public.tar"
    try:
        archive_git(git, repository, commit, vault, archive, environment)
        extract_archive(archive, source, mirror)
        archive.unlink()
        manifest = generation / "public-tree.manifest.json"
        command = [sys.executable, str(verifier), str(repository), commit, vault, str(source), str(mirror),
                   "--manifest-out", str(manifest), "--prepared-project", "sot-public", "--timeout-seconds", str(TIMEOUT)]
        with tempfile.TemporaryFile() as diagnostic:
            process = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=diagnostic, stderr=diagnostic,
                                       env=environment, start_new_session=True)
            try:
                status = process.wait(timeout=TIMEOUT + 10)
            except subprocess.TimeoutExpired as error:
                stop(process)
                raise PreparationError("public verifier exceeded its time limit") from error
            if status:
                diagnostic.seek(0)
                raise PreparationError("public archive verification failed: " + diagnostic.read(4096).decode("utf-8", "replace"))
        (generation / "snapshot.commit").write_text(commit + "\n", encoding="ascii")
        # The snapshot abstraction expects a marker at this path. It is deliberately
        # non-executable and is never used as the dedicated public session launcher.
        (generation / "serve-mcp.sh").write_text("public snapshot marker; not a launcher\n", encoding="ascii")
        return {"generation": str(generation), "source": str(source), "mirror": str(mirror),
                "manifest": str(manifest), "commit": commit}
    except (OSError, ValueError, tarfile.TarError, subprocess.SubprocessError, PreparationError) as error:
        raise PreparationError(f"{error}; retained generation: {generation}") from error


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", type=Path, required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--vault", required=True)
    parser.add_argument("--parent", type=Path, required=True)
    parser.add_argument("--git", type=Path, required=True)
    parser.add_argument("--verifier", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(prepare(args.repository, args.commit, args.vault, args.parent, args.git, args.verifier)))
    except (OSError, PreparationError) as error:
        print(f"public generation preparation failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
