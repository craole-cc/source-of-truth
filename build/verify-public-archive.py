#!/usr/bin/env python3
"""Verify extracted public archive trees against the pinned Git tree and blobs."""

from __future__ import annotations

import argparse
import base64
import binascii
import hashlib
import importlib.util
import json
import os
import selectors
import stat
import subprocess
import sys
import tempfile
import time
from collections.abc import Iterator
from pathlib import Path


CHUNK_BYTES = 64 * 1024
DEFAULT_MAX_ENTRIES = 100_000
DEFAULT_MAX_FILE_BYTES = 256 * 1024 * 1024
DEFAULT_MAX_TOTAL_BYTES = 2 * 1024 * 1024 * 1024
DEFAULT_MAX_SHAPE_PATH_BYTES = 64 * 1024 * 1024
DEFAULT_TIMEOUT_SECONDS = 120.0
DEFAULT_MAX_MARKDOWN_CONTRACT_BYTES = 16 * 1024 * 1024
DEFAULT_MAX_MANIFEST_BYTES = 16 * 1024 * 1024
MAX_MANIFEST_BYTES = 32 * 1024 * 1024
MAX_MANIFEST_ENTRIES = 100_000
MAX_PATH_BYTES = 32 * 1024
MAX_DEPTH = 128
MANIFEST_SCHEMA = "sot-public-tree-manifest-v1"


class VerificationError(Exception):
    """The extracted public tree does not match its pinned Git objects."""


def fail(message: str) -> None:
    raise VerificationError(message)


def remaining(deadline: float) -> float:
    value = deadline - time.monotonic()
    if value <= 0:
        fail("public archive verification exceeded its time limit")
    return value


def git_environment() -> dict[str, str]:
    # Repository/object/config selection must come from the explicit -C path and
    # the repository itself, never inherited GIT_* environment overrides.
    environment = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    environment["GIT_NO_REPLACE_OBJECTS"] = "1"
    environment["GIT_TERMINAL_PROMPT"] = "0"
    environment["GIT_NO_LAZY_FETCH"] = "1"
    environment["GIT_ALLOW_PROTOCOL"] = ""
    return environment


def git_output(repository: str, arguments: list[str], deadline: float) -> bytes:
    environment = git_environment()
    try:
        result = subprocess.run(
            ["git", "-C", repository, *arguments],
            env=environment,
            check=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=remaining(deadline),
        )
    except subprocess.TimeoutExpired as error:
        fail(f"Git exceeded the verification time limit: {error.cmd!r}")
    except (OSError, subprocess.CalledProcessError) as error:
        detail = error.stderr.decode("utf-8", "replace").strip() if isinstance(error, subprocess.CalledProcessError) else str(error)
        fail(f"Git verification command failed: {detail}")
    output = result.stdout
    return output[:-1] if output.endswith(b"\n") else output


def git_path_output(output: bytes, label: str) -> str:
    # Git path-producing rev-parse commands are newline terminated. Preserve
    # spaces exactly, but reject embedded line breaks and C-quoted output rather
    # than guessing how to reconstruct a filesystem path.
    if b"\n" in output or b"\r" in output or (output.startswith(b'"') and output.endswith(b'"')):
        fail(f"Git returned ambiguous {label} path output")
    return os.fsdecode(output)


def canonical_json(value: object) -> bytes:
    return (json.dumps(value, ensure_ascii=True, sort_keys=True, separators=(",", ":")) + "\n").encode("ascii")


def nul_records(repository: str, arguments: list[str], deadline: float) -> Iterator[bytes]:
    environment = git_environment()
    try:
        process = subprocess.Popen(
            ["git", "-C", repository, *arguments],
            env=environment,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
    except OSError as error:
        fail(f"could not start Git tree listing: {error}")
    assert process.stdout is not None
    selector = selectors.DefaultSelector()
    selector.register(process.stdout, selectors.EVENT_READ)
    pending = bytearray()
    try:
        while True:
            events = selector.select(remaining(deadline))
            if not events:
                process.kill()
                fail("Git tree listing exceeded the verification time limit")
            chunk = os.read(process.stdout.fileno(), CHUNK_BYTES)
            if not chunk:
                break
            pending.extend(chunk)
            while True:
                end = pending.find(0)
                if end < 0:
                    if len(pending) > MAX_PATH_BYTES + 256:
                        process.kill()
                        fail("Git tree entry exceeds the path limit")
                    break
                record = bytes(pending[:end])
                del pending[: end + 1]
                if len(record) > MAX_PATH_BYTES + 256:
                    process.kill()
                    fail("Git tree entry exceeds the path limit")
                yield record
        if pending:
            fail("Git returned a tree listing without NUL termination")
        try:
            status = process.wait(timeout=remaining(deadline))
        except subprocess.TimeoutExpired:
            process.kill()
            fail("Git tree listing exceeded the verification time limit")
        if status != 0:
            fail("Git could not list the pinned public tree")
    finally:
        selector.close()
        process.stdout.close()
        if process.poll() is None:
            process.kill()
            process.wait()


def open_directory(path: Path) -> int:
    if not path.is_absolute():
        fail(f"snapshot root must be absolute: {path}")
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
    fd = os.open(os.sep, flags)
    try:
        for component in os.fsencode(path).split(b"/"):
            if not component:
                continue
            next_fd = os.open(component, flags, dir_fd=fd)
            os.close(fd)
            fd = next_fd
        return fd
    except BaseException:
        os.close(fd)
        raise


def directory_mount_id(fd: int) -> str:
    try:
        with open(f"/proc/self/fdinfo/{fd}", encoding="ascii") as metadata:
            for line in metadata:
                if line.startswith("mnt_id:"):
                    return line.split(":", 1)[1].strip()
    except OSError as error:
        fail(f"could not establish manifest output mount identity: {error}")
    fail("could not establish manifest output mount identity")


def ensure_output_parent_outside(parent_fd: int, protected_roots: list[str]) -> None:
    current_fd = os.dup(parent_fd)
    protected_fds: list[int] = []
    try:
        protected_ids = set()
        for root in protected_roots:
            fd = open_directory(Path(root).resolve(strict=True))
            protected_fds.append(fd)
            metadata = os.fstat(fd)
            protected_ids.add((metadata.st_dev, metadata.st_ino))

        while True:
            metadata = os.fstat(current_fd)
            if (metadata.st_dev, metadata.st_ino) in protected_ids:
                fail("manifest output must be outside the repository, source, and mirror roots")
            current_mount_id = directory_mount_id(current_fd)
            parent = os.open(b"..", os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC, dir_fd=current_fd)
            try:
                parent_metadata = os.fstat(parent)
                if directory_mount_id(parent) != current_mount_id:
                    fail("manifest output ancestry crosses a mount boundary")
                if (parent_metadata.st_dev, parent_metadata.st_ino) == (metadata.st_dev, metadata.st_ino):
                    break
            except BaseException:
                os.close(parent)
                raise
            os.close(current_fd)
            current_fd = parent
    finally:
        os.close(current_fd)
        for fd in protected_fds:
            os.close(fd)


def manifest_path(path: str) -> tuple[Path, int, bytes]:
    absolute = Path(os.path.abspath(path))
    if absolute.name in ("", ".", ".."):
        fail("manifest path must name a file")
    parent_fd = open_directory(absolute.parent)
    return absolute, parent_fd, os.fsencode(absolute.name)


def read_manifest(path: str, max_bytes: int) -> bytes:
    absolute, parent_fd, name = manifest_path(path)
    try:
        fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK, dir_fd=parent_fd)
    except OSError as error:
        os.close(parent_fd)
        fail(f"could not open manifest {absolute}: {error}")
    try:
        before = os.fstat(fd)
        if not stat.S_ISREG(before.st_mode) or before.st_nlink != 1:
            fail("manifest must be a regular file without hard links")
        if before.st_size < 0 or before.st_size > max_bytes:
            fail("manifest exceeds the byte limit")
        data = bytearray()
        while True:
            chunk = os.read(fd, min(CHUNK_BYTES, max_bytes + 1 - len(data)))
            if not chunk:
                break
            data.extend(chunk)
            if len(data) > max_bytes:
                fail("manifest exceeds the byte limit")
        after = os.fstat(fd)
        if (
            len(data) != before.st_size
            or (before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns, before.st_ctime_ns)
            != (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns, after.st_ctime_ns)
        ):
            fail("manifest changed while being read")
        return bytes(data)
    finally:
        os.close(fd)
        os.close(parent_fd)


def write_manifest(path: str, data: bytes, protected_roots: list[str]) -> None:
    absolute, parent_fd, name = manifest_path(path)
    fd = -1
    identity: tuple[int, int] | None = None
    complete = False
    try:
        ensure_output_parent_outside(parent_fd, protected_roots)
        fd = os.open(
            name,
            os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW | os.O_CLOEXEC,
            0o600,
            dir_fd=parent_fd,
        )
        metadata = os.fstat(fd)
        identity = (metadata.st_dev, metadata.st_ino)
        if not stat.S_ISREG(metadata.st_mode) or metadata.st_nlink != 1:
            fail("new manifest output is not a regular file")
        offset = 0
        while offset < len(data):
            written = os.write(fd, data[offset:])
            if written <= 0:
                fail("manifest output could not be fully written")
            offset += written
        os.fsync(fd)
        # Recheck through the held parent FD before treating output as complete.
        # This detects observable concurrent relocation during creation; callers
        # must keep the directory tree stable for the duration of the operation.
        ensure_output_parent_outside(parent_fd, protected_roots)
        complete = True
    except FileExistsError:
        fail(f"manifest output already exists: {absolute}")
    except OSError as error:
        fail(f"could not write manifest {absolute}: {error}")
    finally:
        if fd >= 0:
            os.close(fd)
        if not complete and identity is not None:
            try:
                current = os.stat(name, dir_fd=parent_fd, follow_symlinks=False)
                if (current.st_dev, current.st_ino) == identity:
                    os.unlink(name, dir_fd=parent_fd)
            except OSError:
                pass
        os.close(parent_fd)


def relative_components(path: bytes) -> tuple[bytes, ...]:
    if not path or path.startswith(b"/") or b"\0" in path or len(path) > MAX_PATH_BYTES:
        fail("Git tree contains an invalid or overlong relative path")
    components = tuple(path.split(b"/"))
    if any(component in (b"", b".", b"..") for component in components):
        fail("Git tree contains an unsafe path component")
    if len(components) > MAX_DEPTH:
        fail("Git tree path exceeds the depth limit")
    return components


def validate_vault_path(path: str) -> str:
    if path in ("", "."):
        return "."
    encoded = os.fsencode(path)
    if encoded.startswith(b"/") or b"\0" in encoded:
        fail("selected vault path must be repository-relative")
    if any(component in (b"", b".", b"..") for component in encoded.split(b"/")):
        fail("selected vault path contains an unsafe component")
    return path


def open_relative_directory(root_fd: int, components: tuple[bytes, ...]) -> int:
    fd = os.dup(root_fd)
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
    try:
        for component in components:
            next_fd = os.open(component, flags, dir_fd=fd)
            os.close(fd)
            fd = next_fd
        return fd
    except BaseException:
        os.close(fd)
        raise


def open_relative_file(root_fd: int, components: tuple[bytes, ...]) -> tuple[int, os.stat_result]:
    parent_fd = open_relative_directory(root_fd, components[:-1])
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK
    try:
        fd = os.open(components[-1], flags, dir_fd=parent_fd)
    finally:
        os.close(parent_fd)
    metadata = os.fstat(fd)
    if not stat.S_ISREG(metadata.st_mode) or metadata.st_nlink != 1:
        os.close(fd)
        fail("extracted public tree contains a non-regular file or hard link")
    return fd, metadata


def hash_file(fd: int, metadata: os.stat_result, object_format: str, limits: dict[str, int], deadline: float) -> bytes:
    size = metadata.st_size
    if size < 0 or size > limits["max_file_bytes"]:
        fail("extracted public file exceeds the per-file byte limit")
    limits["total_bytes"] += size
    if limits["total_bytes"] > limits["max_total_bytes"]:
        fail("extracted public trees exceed the total byte limit")

    digest = hashlib.new(object_format)
    digest.update(b"blob " + str(size).encode("ascii") + b"\0")
    read_bytes = 0
    while True:
        remaining(deadline)
        chunk = os.read(fd, CHUNK_BYTES)
        if not chunk:
            break
        read_bytes += len(chunk)
        if read_bytes > size or read_bytes > limits["max_file_bytes"]:
            fail("extracted public file changed or exceeded its byte limit while reading")
        digest.update(chunk)
    final_metadata = os.fstat(fd)
    if (
        read_bytes != size
        or final_metadata.st_dev != metadata.st_dev
        or final_metadata.st_ino != metadata.st_ino
        or final_metadata.st_size != metadata.st_size
        or final_metadata.st_mtime_ns != metadata.st_mtime_ns
        or final_metadata.st_ctime_ns != metadata.st_ctime_ns
    ):
        fail("extracted public file changed while being verified")
    return digest.hexdigest().encode("ascii")


def verify_file(
    root_fd: int,
    path: bytes,
    mode: bytes,
    object_id: bytes,
    object_format: str,
    limits: dict[str, int],
    deadline: float,
) -> None:
    components = relative_components(path)
    fd, metadata = open_relative_file(root_fd, components)
    try:
        executable = bool(metadata.st_mode & 0o111)
        if executable != (mode == b"100755"):
            fail("extracted public file executable mode differs from its Git mode")
        actual_id = hash_file(fd, metadata, object_format, limits, deadline)
        if actual_id != object_id:
            fail("extracted public file bytes differ from the pinned Git blob")
    finally:
        os.close(fd)


def count_tree_entries(root_fd: int, max_entries: int, deadline: float) -> tuple[int, int]:
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
    stack: list[tuple[int, Iterator[os.DirEntry[str]], int]] = []
    file_count = 0
    entry_count = 1
    try:
        first_fd = os.dup(root_fd)
        stack.append((first_fd, os.scandir(first_fd), 1))
        while stack:
            remaining(deadline)
            directory_fd, entries, depth = stack[-1]
            try:
                entry = next(entries)
            except StopIteration:
                entries.close()
                os.close(directory_fd)
                stack.pop()
                continue
            remaining(deadline)
            name_bytes = os.fsencode(entry.name)
            metadata = os.stat(name_bytes, dir_fd=directory_fd, follow_symlinks=False)
            entry_count += 1
            if entry_count > max_entries:
                fail("extracted public tree exceeds the entry limit")
            if stat.S_ISDIR(metadata.st_mode):
                if depth >= MAX_DEPTH:
                    fail("extracted public tree exceeds the depth limit")
                child_fd = os.open(name_bytes, flags, dir_fd=directory_fd)
                stack.append((child_fd, os.scandir(child_fd), depth + 1))
            elif stat.S_ISREG(metadata.st_mode) and metadata.st_nlink == 1:
                file_count += 1
            else:
                fail("extracted public tree contains a symlink, hard link, or non-regular entry")
        return file_count, entry_count
    finally:
        for directory_fd, entries, _ in stack:
            entries.close()
            os.close(directory_fd)


def tree_shape(root: Path, max_entries: int, path_budget: list[int], deadline: float) -> set[tuple[bytes, bytes]]:
    root_fd = open_directory(root)
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
    stack: list[tuple[int, Iterator[os.DirEntry[str]], bytes, int]] = []
    shape: set[tuple[bytes, bytes]] = set()
    try:
        stack.append((root_fd, os.scandir(root_fd), b"", 0))
        while stack:
            remaining(deadline)
            directory_fd, entries, prefix, depth = stack[-1]
            try:
                entry = next(entries)
            except StopIteration:
                entries.close()
                os.close(directory_fd)
                stack.pop()
                continue
            name = os.fsencode(entry.name)
            path = prefix + b"/" + name if prefix else name
            relative_components(path)
            path_budget[0] -= len(path)
            if path_budget[0] < 0:
                fail("prepared public tree exceeds the aggregate path byte limit")
            metadata = os.stat(name, dir_fd=directory_fd, follow_symlinks=False)
            if stat.S_ISDIR(metadata.st_mode):
                kind = b"directory"
                if depth >= MAX_DEPTH:
                    fail("prepared public tree exceeds the depth limit")
                child_fd = os.open(name, flags, dir_fd=directory_fd)
                stack.append((child_fd, os.scandir(child_fd), path, depth + 1))
            elif stat.S_ISREG(metadata.st_mode) and metadata.st_nlink == 1:
                kind = b"file"
            else:
                fail("prepared public tree contains a symlink, hard link, or non-regular entry")
            shape.add((path, kind))
            if len(shape) > max_entries:
                fail("prepared public tree exceeds the entry limit")
        return shape
    finally:
        for directory_fd, entries, _, _ in stack:
            entries.close()
            os.close(directory_fd)


def verify_prepared_assets(
    source_root: Path, mirror_root: Path, shape: set[tuple[bytes, bytes]], limits: dict[str, int], deadline: float
) -> int:
    source_fd = open_directory(source_root)
    try:
        mirror_fd = open_directory(mirror_root)
        try:
            count = 0
            for path, kind in sorted(shape):
                remaining(deadline)
                if kind != b"file" or path.lower().endswith((b".md", b".markdown")):
                    continue
                source_file, source_metadata = open_relative_file(source_fd, relative_components(path))
                try:
                    mirror_file, mirror_metadata = open_relative_file(mirror_fd, relative_components(path))
                    try:
                        for metadata in (source_metadata, mirror_metadata):
                            if metadata.st_size < 0 or metadata.st_size > limits["max_file_bytes"]:
                                fail("prepared asset exceeds the per-file byte limit")
                            limits["total_bytes"] += metadata.st_size
                            if limits["total_bytes"] > limits["max_total_bytes"]:
                                fail("prepared assets exceed the total byte limit")
                        if source_metadata.st_size != mirror_metadata.st_size:
                            fail("prepared non-Markdown file bytes differ from the pristine source")
                        while True:
                            remaining(deadline)
                            original = os.read(source_file, CHUNK_BYTES)
                            prepared = os.read(mirror_file, CHUNK_BYTES)
                            if original != prepared:
                                fail("prepared non-Markdown file bytes differ from the pristine source")
                            if not original:
                                break
                        for fd, before in ((source_file, source_metadata), (mirror_file, mirror_metadata)):
                            after = os.fstat(fd)
                            if (before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns, before.st_ctime_ns) != (
                                after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns, after.st_ctime_ns
                            ):
                                fail("prepared asset changed while being verified")
                        count += 1
                    finally:
                        os.close(mirror_file)
                finally:
                    os.close(source_file)
            return count
        finally:
            os.close(mirror_fd)
    finally:
        os.close(source_fd)


def read_prepared_markdown(
    source_root: Path,
    mirror_root: Path,
    shape: set[tuple[bytes, bytes]],
    limits: dict[str, int],
    deadline: float,
    max_markdown_bytes: int,
    project: str = "sot-fixtures",
) -> int:
    """Compare stable bounded source/prepared Markdown and check snapshot permalinks."""
    module_path = Path(__file__).with_name("public-mirror-content-contract.py")
    spec = importlib.util.spec_from_file_location("public_mirror_content_contract", module_path)
    if spec is None or spec.loader is None:
        fail("could not load the prepared Markdown contract")
    contract = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = contract
    try:
        spec.loader.exec_module(contract)
    except ImportError as error:
        fail(f"prepared Markdown contract dependency is unavailable: {error}")

    source_fd = open_directory(source_root)
    mirror_fd = open_directory(mirror_root)
    count = 0
    owners: dict[str, str] = {}
    try:
        for path, kind in sorted(shape):
            remaining(deadline)
            if kind != b"file" or not path.lower().endswith((b".md", b".markdown")):
                continue
            source_file, source_metadata = open_relative_file(source_fd, relative_components(path))
            try:
                mirror_file, mirror_metadata = open_relative_file(mirror_fd, relative_components(path))
                try:
                    source_raw = read_stable_file(
                        source_file, source_metadata, "source Markdown", limits, deadline, max_markdown_bytes
                    )
                    prepared_raw = read_stable_file(
                        mirror_file, mirror_metadata, "prepared Markdown", limits, deadline, max_markdown_bytes
                    )
                finally:
                    os.close(mirror_file)
            finally:
                os.close(source_file)
            relative_path = os.fsdecode(path)
            parts = relative_path.split("/")
            if project == "sot-public" and len(parts) >= 4 and parts[:2] == ["public", "skills"]:
                if source_raw != prepared_raw:
                    fail(f"prepared public bundle resource changed: {relative_path}")
                remaining(deadline)
                count += 1
                continue
            try:
                contract.compare_markdown(source_raw, prepared_raw, relative_path, project)
                contract.register_permalink(owners, relative_path, source_raw, project)
            except contract.ContractError as error:
                fail(str(error))
            remaining(deadline)
            count += 1
    finally:
        os.close(mirror_fd)
        os.close(source_fd)
    return count


def read_stable_file(
    fd: int,
    metadata: os.stat_result,
    label: str,
    limits: dict[str, int],
    deadline: float,
    max_bytes: int,
) -> bytes:
    size = metadata.st_size
    if size < 0 or size > limits["max_file_bytes"]:
        fail(f"{label} exceeds the per-file byte limit")
    if size > max_bytes:
        fail(f"{label} exceeds the Markdown contract byte limit")
    limits["total_bytes"] += size
    if limits["total_bytes"] > limits["max_total_bytes"]:
        fail(f"{label} trees exceed the total byte limit")

    data = bytearray()
    while True:
        remaining(deadline)
        chunk = os.read(fd, CHUNK_BYTES)
        if not chunk:
            break
        data.extend(chunk)
        if len(data) > size or len(data) > max_bytes:
            fail(f"{label} changed or exceeded its byte limit while reading")
    final = os.fstat(fd)
    if (
        len(data) != size
        or final.st_dev != metadata.st_dev
        or final.st_ino != metadata.st_ino
        or final.st_size != metadata.st_size
        or final.st_mtime_ns != metadata.st_mtime_ns
        or final.st_ctime_ns != metadata.st_ctime_ns
    ):
        fail(f"{label} changed while being verified")
    return bytes(data)


def read_selection(path: str) -> list[tuple[bytes, bytes]]:
    """Read repository/staged path pairs emitted by the content crate."""
    with open(path, "rb") as handle:
        stream = handle.read()
    parts = [part for part in stream.split(b"\0") if part]
    if len(parts) % 2:
        fail("selection pathlist is malformed")
    pairs = list(zip(parts[0::2], parts[1::2]))
    if len({repo for repo, _ in pairs}) != len(pairs):
        fail("selection pathlist contains duplicate repository paths")
    return pairs


def selection_command(workspace: Path, git_repository: str, commit: str, prefix: str, pathlist: str) -> list[str]:
    """The command that emits the flag-selected projection path pairs.

    A prebuilt `public-files` binary is preferred: verification often runs
    under a minimal PATH (probe fixtures) or from inside a running
    `cargo test`, where a nested `cargo run` would block on the build
    directory lock until its deadline. The cargo fallback keeps standalone
    script usage working in a development shell.
    """
    arguments = [
        "--repository", git_repository,
        "--revision", commit,
        "--vault-prefix", prefix,
        "--public-area", "public",
        "--pathlist", pathlist,
    ]
    override = os.environ.get("SOT_PUBLIC_FILES")
    candidates = [Path(override)] if override else []
    candidates += [
        workspace / "target" / "debug" / "public-files",
        workspace / "target" / "release" / "public-files",
    ]
    for candidate in candidates:
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return [str(candidate), *arguments]
    return [
        "cargo", "run", "--quiet",
        "--manifest-path", str(workspace / "Cargo.toml"),
        "-p", "content", "--bin", "public-files", "--",
        *arguments,
    ]


def compute_selection(git_repository: str, commit: str, vault_path: str, deadline: float) -> list[tuple[bytes, bytes]]:
    """Ask the content crate for the flag-selected projection pairs."""
    workspace = Path(__file__).resolve().parent.parent
    prefix = "" if vault_path == "." else vault_path.rstrip("/")
    handle = tempfile.NamedTemporaryFile(prefix="public-paths-", suffix=".bin", delete=False)
    pathlist = handle.name
    handle.close()
    try:
        command = selection_command(workspace, git_repository, commit, prefix, pathlist)
        try:
            result = subprocess.run(
                command,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
                timeout=max(1.0, remaining(deadline)),
            )
        except subprocess.TimeoutExpired:
            remaining(deadline)
            fail("public selection helper exceeded the time limit")
        except OSError as error:
            fail(f"could not run the public selection helper: {error}")
        if result.returncode != 0:
            detail = result.stderr.decode("utf-8", "replace").strip()
            fail("public selection failed: " + detail)
        return read_selection(pathlist)
    finally:
        try:
            os.unlink(pathlist)
        except OSError:
            pass


def git_records(
    repository: str,
    commit: str,
    paths: list[bytes],
    deadline: float,
) -> dict[bytes, tuple[bytes, bytes, bytes]]:
    """Resolve selected repository paths to (mode, kind, object id) at the commit."""
    resolved: dict[bytes, tuple[bytes, bytes, bytes]] = {}
    for start in range(0, len(paths), 512):
        chunk = paths[start : start + 512]
        wanted = {os.fsdecode(path) for path in chunk}
        arguments = [
            "ls-tree",
            "-r",
            "-t",
            "-z",
            "--full-tree",
            commit,
            "--",
            *(f":(literal){path}" for path in sorted(wanted)),
        ]
        seen: set[bytes] = set()
        for record in nul_records(repository, arguments, deadline):
            try:
                header, path = record.split(b"\t", 1)
                mode, kind, object_id = header.split(b" ", 2)
            except ValueError:
                fail("Git returned a malformed tree entry")
            if path in resolved:
                fail("Git returned a duplicate tree entry")
            resolved[path] = (mode, kind, object_id)
            seen.add(path)
        missing = wanted - {os.fsdecode(path) for path in seen}
        if missing:
            fail("selected path is missing from the pinned commit: " + sorted(missing)[0])
    return resolved


def selected_tree_id(
    repository: str,
    entries: list[tuple[bytes, bytes, bytes]],
    deadline: float,
) -> dict[bytes, bytes]:
    """Synthesize the git tree id of the staged projection (§2.3)."""
    files: dict[bytes, list[tuple[bytes, bytes, bytes]]] = {}
    dirs: set[bytes] = {b""}
    for path, mode, object_id in entries:
        parent, _separator, name = path.rpartition(b"/")
        files.setdefault(parent, []).append((name, mode, object_id))
        parts = path.split(b"/")[:-1]
        for index in range(len(parts)):
            dirs.add(b"/".join(parts[: index + 1]))
    tree_ids: dict[bytes, bytes] = {}
    for directory in sorted(dirs, key=lambda item: (item.count(b"/"), item), reverse=True):
        records: list[tuple[bytes, bytes, bytes]] = []
        for name, mode, object_id in files.get(directory, []):
            records.append((name, name, mode + b" blob " + object_id))
        for child in dirs:
            if child == directory:
                continue
            parent, _separator, name = child.rpartition(b"/")
            if parent == directory:
                records.append((name + b"/", name, b"040000 tree " + tree_ids[child]))
        records.sort(key=lambda item: item[0])
        payload = b"".join(body + b"\t" + name + b"\0" for _key, name, body in records)
        environment = git_environment()
        try:
            result = subprocess.run(
                ["git", "-C", repository, "mktree", "-z"],
                input=payload,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                env=environment,
                timeout=max(1.0, remaining(deadline)),
            )
        except (OSError, subprocess.TimeoutExpired) as error:
            fail(f"could not synthesize the public tree id: {error}")
        if result.returncode != 0:
            fail("could not synthesize the public tree id: " + result.stderr.decode("utf-8", "replace").strip())
        tree_id = result.stdout.split()
        if not tree_id:
            fail("could not synthesize the public tree id")
        tree_ids[directory] = tree_id[0]
    return tree_ids


def verify_root(
    root: Path,
    git_repository: str,
    commit: str,
    vault_path: str,
    object_format: str,
    limits: dict[str, int],
    deadline: float,
    manifest_entries: list[tuple[bytes, bytes, bytes, bytes]] | None = None,
    selections: list[tuple[bytes, bytes]] | None = None,
) -> tuple[int, int, bytes | None]:
    if selections is None:
        fail("public selection is required")
    root_fd = open_directory(root)
    try:
        names: list[bytes] = []
        with os.scandir(root_fd) as entries:
            for entry in entries:
                names.append(os.fsencode(entry.name))
                if len(names) > 1:
                    break
        if names != [b"public"]:
            fail(f"{root} must contain only the public/ directory")
        public_fd = os.open(
            b"public",
            os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC,
            dir_fd=root_fd,
        )
    finally:
        os.close(root_fd)

    vault_path = validate_vault_path(vault_path)
    if not selections:
        fail("the pinned commit has no selected public tree")
    repository_paths = [repo for repo, _ in selections]
    records = git_records(git_repository, commit, repository_paths, deadline)
    staged = sorted(staged for _, staged in selections)
    if len(set(staged)) != len(staged):
        fail("selection pathlist contains duplicate staged paths")

    parents: set[bytes] = set()
    for path in staged:
        parent, separator, _name = path.rpartition(b"/")
        del separator, _name
        if parent:
            parents.add(parent)
    expected_files = len(selections)
    expected_directories = 1 + len(parents)
    if expected_files + expected_directories > limits["max_entries"]:
        fail("pinned public tree exceeds the entry limit")
    for parent in sorted(parents, key=lambda item: (item.count(b"/"), item)):
        directory_fd = open_relative_directory(public_fd, relative_components(parent))
        os.close(directory_fd)

    manifest_estimated_bytes = 0
    tree_ids: dict[bytes, bytes] = {}
    if manifest_entries is not None:
        tree_ids = selected_tree_id(
            git_repository,
            [(path, mode, object_id) for path, (mode, _kind, object_id) in
             ((staged_path, records[repo]) for repo, staged_path in selections)],
            deadline,
        )
        for directory in sorted(parents):
            directory_id = tree_ids.get(directory)
            if directory_id is None:
                fail("selected public directory is missing from the synthesized tree")
            limits["entries"] += 1
            if limits["entries"] > limits["max_entries"]:
                fail("pinned public tree exceeds the entry limit")
            mode, kind = b"040000", b"tree"
            manifest_estimated_bytes += len(base64.b64encode(directory)) + len(mode) + len(kind) + len(directory_id) + 64
            if len(manifest_entries) >= MAX_MANIFEST_ENTRIES:
                fail("public manifest exceeds the hard entry limit")
            if manifest_estimated_bytes > limits["max_manifest_bytes"]:
                fail("public manifest exceeds the byte limit")
            manifest_entries.append((directory, mode, kind, directory_id))
    try:
        for repo, path in sorted(selections, key=lambda pair: pair[1]):
            remaining(deadline)
            mode, kind, object_id = records[repo]
            if kind != b"blob" or mode not in (b"100644", b"100755"):
                fail(f"pinned public tree contains unsupported Git mode {mode.decode('ascii', 'replace')}")
            limits["entries"] += 1
            if limits["entries"] > limits["max_entries"]:
                fail("pinned public tree exceeds the entry limit")
            verify_file(public_fd, path, mode, object_id, object_format, limits, deadline)
            if manifest_entries is not None:
                manifest_estimated_bytes += len(base64.b64encode(path)) + len(mode) + len(kind) + len(object_id) + 64
                if len(manifest_entries) >= MAX_MANIFEST_ENTRIES:
                    fail("public manifest exceeds the hard entry limit")
                if manifest_estimated_bytes > limits["max_manifest_bytes"]:
                    fail("public manifest exceeds the byte limit")
                manifest_entries.append((path, mode, kind, object_id))
    finally:
        os.close(public_fd)

    public_fd = open_directory(root / "public")
    try:
        actual_files, actual_entries = count_tree_entries(public_fd, limits["max_entries"], deadline)
    finally:
        os.close(public_fd)
    if actual_files != expected_files:
        fail(f"{root} contains missing or extra files")
    if actual_entries != expected_files + expected_directories:
        fail(f"{root} contains missing or extra directories")
    public_tree_id = tree_ids.get(b"")
    if manifest_entries is not None and public_tree_id is None:
        fail("selected public tree could not be synthesized")
    return expected_files, actual_entries, public_tree_id


def manifest_payload(
    commit: str,
    vault_path: str,
    object_format: str,
    public_tree_id: bytes,
    entries: list[tuple[bytes, bytes, bytes, bytes]],
) -> dict[str, object]:
    serialized_entries = [
        {
            "path_base64": base64.b64encode(path).decode("ascii"),
            "mode": mode.decode("ascii"),
            "kind": kind.decode("ascii"),
            "object_id": object_id.decode("ascii"),
        }
        for path, mode, kind, object_id in sorted(entries, key=lambda entry: entry[0])
    ]
    return {
        "schema": MANIFEST_SCHEMA,
        "object_format": object_format,
        "commit": commit,
        "vault_path": vault_path,
        "public_tree_id": public_tree_id.decode("ascii"),
        "entries": serialized_entries,
    }


def manifest_document(payload: dict[str, object], max_bytes: int) -> bytes:
    # This checksum detects serialization changes; the supplied Git inputs establish the expected content.
    payload_bytes = canonical_json(payload)
    document = {"payload": payload, "sha256": hashlib.sha256(payload_bytes).hexdigest()}
    data = canonical_json(document)
    if len(data) > max_bytes:
        fail("public manifest exceeds the byte limit")
    return data


def _unique_object(pairs: list[tuple[str, object]]) -> dict[str, object]:
    result: dict[str, object] = {}
    for key, value in pairs:
        if key in result:
            fail("manifest contains a duplicate JSON key")
        result[key] = value
    return result


def parse_manifest(data: bytes, max_bytes: int, max_entries: int) -> dict[str, object]:
    if len(data) > min(max_bytes, MAX_MANIFEST_BYTES):
        fail("manifest exceeds the byte limit")
    # Count JSON structure before json.loads materializes arrays, scalars, or
    # objects. Quotes and escaped quotes are tracked so delimiter characters in
    # strings do not affect the bound. Valid canonical entries use fewer than 16
    # structural tokens each; false positives fail closed.
    entry_limit = min(max_entries, MAX_MANIFEST_ENTRIES)
    structural_tokens = 0
    in_string = False
    escaped = False
    for byte in data:
        if in_string:
            if escaped:
                escaped = False
            elif byte == ord("\\"):
                escaped = True
            elif byte == ord('"'):
                in_string = False
        elif byte == ord('"'):
            in_string = True
        elif byte in b"{}[],:":
            structural_tokens += 1
            if structural_tokens > entry_limit * 16 + 64:
                fail("manifest exceeds the entry or value limit")
    if data.count(b'"path_base64"') > entry_limit:
        fail("manifest exceeds the entry limit")
    try:
        document = json.loads(
            data,
            object_pairs_hook=_unique_object,
            parse_constant=lambda _: fail("manifest contains a non-JSON numeric value"),
        )
    except VerificationError:
        raise
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError, ValueError) as error:
        fail(f"manifest is not valid bounded JSON: {error}")
    if type(document) is not dict or set(document) != {"payload", "sha256"}:
        fail("manifest envelope has an invalid shape")
    payload = document["payload"]
    digest = document["sha256"]
    if type(payload) is not dict or type(digest) is not str or len(digest) != 64:
        fail("manifest envelope has invalid fields")
    if set(payload) != {"schema", "object_format", "commit", "vault_path", "public_tree_id", "entries"}:
        fail("manifest payload has an invalid shape")
    for name in ("schema", "object_format", "commit", "vault_path", "public_tree_id"):
        if type(payload.get(name)) is not str:
            fail(f"manifest {name} must be a string")
    entries = payload["entries"]
    if type(entries) is not list or len(entries) > min(max_entries, MAX_MANIFEST_ENTRIES):
        fail("manifest entries are invalid or exceed the entry limit")
    if any(character not in "0123456789abcdef" for character in digest):
        fail("manifest digest is malformed")
    if hashlib.sha256(canonical_json(payload)).hexdigest() != digest:
        fail("manifest digest does not match its canonical payload")
    if canonical_json(document) != data:
        fail("manifest is not in canonical JSON form")
    previous_path: bytes | None = None
    for entry in entries:
        if type(entry) is not dict or set(entry) != {"path_base64", "mode", "kind", "object_id"}:
            fail("manifest entry has an invalid shape")
        if any(type(entry.get(name)) is not str for name in ("path_base64", "mode", "kind", "object_id")):
            fail("manifest entry fields must be strings")
        try:
            path = base64.b64decode(entry["path_base64"], validate=True)
        except (ValueError, binascii.Error):
            fail("manifest path is not valid base64")
        if base64.b64encode(path).decode("ascii") != entry["path_base64"]:
            fail("manifest path base64 is not canonical")
        relative_components(path)
        if previous_path is not None and path <= previous_path:
            fail("manifest entries are not uniquely sorted by raw path bytes")
        previous_path = path
    return document


def verify_manifest(
    path: str,
    expected_payload: dict[str, object],
    max_bytes: int,
    max_entries: int,
    deadline: float,
) -> None:
    remaining(deadline)
    document = parse_manifest(read_manifest(path, max_bytes), max_bytes, max_entries)
    remaining(deadline)
    if document["payload"] != expected_payload:
        fail("manifest does not match the trusted Git commit and complete public tree")
    remaining(deadline)


def verify_served_entry(
    path: bytes,
    data: bytes,
    expected_payload: dict[str, object],
    max_file_bytes: int,
) -> None:
    relative_components(path)
    if len(data) > max_file_bytes:
        fail("served public entry exceeds the per-file byte limit")
    entries = expected_payload.get("entries")
    if type(entries) is not list:
        fail("verified manifest entries are unavailable")
    encoded_path = base64.b64encode(path).decode("ascii")
    matches = [
        entry
        for entry in entries
        if type(entry) is dict and entry.get("path_base64") == encoded_path
    ]
    if len(matches) != 1:
        fail("served path is not one unique entry in the verified public manifest")
    entry = matches[0]
    if entry.get("kind") != "blob" or entry.get("mode") not in ("100644", "100755"):
        fail("served path is not a regular file in the verified public manifest")
    object_format = expected_payload.get("object_format")
    if object_format not in ("sha1", "sha256"):
        fail("verified manifest has an unsupported Git object format")
    digest = hashlib.new(object_format)
    digest.update(b"blob " + str(len(data)).encode("ascii") + b"\0")
    digest.update(data)
    if digest.hexdigest() != entry.get("object_id"):
        fail("served public entry bytes differ from the pinned Git blob")


def parse_served_batch(raw: bytes) -> list[tuple[bytes, bytes]]:
    """Decode a bounded batch without accepting duplicate paths or JSON keys."""
    if len(raw) > 24_000_000:
        fail("served public batch exceeds its encoded byte limit")
    structures = 0
    in_string = False
    escaped = False
    for byte in raw:
        if in_string:
            if escaped:
                escaped = False
            elif byte == ord("\\"):
                escaped = True
            elif byte == ord('"'):
                in_string = False
        elif byte == ord('"'):
            in_string = True
        elif byte in b"{}[],:":
            structures += 1
            if structures > 512 * 8 + 2:
                fail("served public batch exceeds its structural limit")
    try:
        records = json.loads(raw, object_pairs_hook=_unique_object,
                             parse_constant=lambda _: fail("batch contains a non-JSON numeric value"))
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError, ValueError) as error:
        fail(f"served public batch is invalid JSON: {error}")
    if type(records) is not list or len(records) > 512:
        fail("served public batch exceeds its entry limit")
    result: list[tuple[bytes, bytes]] = []
    seen: set[bytes] = set()
    total = 0
    for record in records:
        if type(record) is not dict or set(record) != {"path", "data"}:
            fail("served public batch contains an invalid record")
        if type(record["path"]) is not str or type(record["data"]) is not str:
            fail("served public batch fields must be strings")
        try:
            path = os.fsencode(record["path"])
        except UnicodeError:
            fail("served public batch path is not encodable")
        relative_components(path)
        if len(path) > 1024 or path in seen:
            fail("served public batch contains a duplicate or oversized path")
        seen.add(path)
        try:
            data = base64.b64decode(record["data"], validate=True)
        except (ValueError, binascii.Error):
            fail("served public batch contains invalid base64")
        if base64.b64encode(data).decode("ascii") != record["data"]:
            fail("served public batch contains noncanonical base64")
        total += len(data)
        if total > 16 * 1024 * 1024:
            fail("served public batch exceeds its decoded byte limit")
        result.append((path, data))
    return result


def verify_served_batch(
    batch: list[tuple[bytes, bytes]], expected_payload: dict[str, object], max_file_bytes: int, deadline: float,
    complete_prefixes: list[str],
) -> None:
    entries = expected_payload.get("entries")
    if type(entries) is not list:
        fail("verified manifest entries are unavailable")
    by_path = {entry["path_base64"]: entry for entry in entries if type(entry) is dict and "path_base64" in entry}
    for path, data in batch:
        remaining(deadline)
        entry = by_path.get(base64.b64encode(path).decode("ascii"))
        verify_served_entry(path, data, {"entries": [] if entry is None else [entry],
                                        "object_format": expected_payload.get("object_format")}, max_file_bytes)
    captured = {path for path, _ in batch}
    for prefix in complete_prefixes:
        try:
            raw_prefix = prefix.encode("utf-8")
        except UnicodeError:
            fail("served public inventory prefix is not encodable")
        if raw_prefix != b"@standalone-skills":
            if not prefix.endswith("/") or len(raw_prefix) > 1024:
                fail("served public inventory prefix is invalid")
            relative_components(raw_prefix[:-1])
            if not (raw_prefix == b"rules/" or raw_prefix.startswith(b"skills/")):
                fail("served public inventory prefix is out of scope")
        def included(path: bytes) -> bool:
            if raw_prefix == b"@standalone-skills":
                parts = path.split(b"/")
                return len(parts) == 2 and parts[0] == b"skills" and parts[1].endswith(b".md")
            if not path.startswith(raw_prefix):
                return False
            if raw_prefix == b"rules/":
                return path.endswith(b".md")
            if raw_prefix == b"skills/":
                parts = path.split(b"/")
                return len(parts) == 3 and parts[-1] == b"SKILL.md"
            return True
        expected = set()
        for encoded, entry in by_path.items():
            if entry.get("kind") != "blob":
                continue
            try:
                path = base64.b64decode(encoded, validate=True)
            except (ValueError, binascii.Error):
                fail("verified manifest contains an invalid path")
            if included(path):
                expected.add(path)
        actual = {path for path in captured if included(path)}
        if actual != expected:
            fail("served public inventory differs from the pinned Git tree")


def run(args: argparse.Namespace) -> None:
    if args.verify_entry and not args.verify_manifest:
        fail("--verify-entry requires --verify-manifest")
    manifest_mode = bool(args.manifest_out or args.verify_manifest)
    if manifest_mode and (args.max_manifest_bytes > MAX_MANIFEST_BYTES or args.max_entries > MAX_MANIFEST_ENTRIES):
        fail("manifest limits exceed the supported hard cap")
    if (args.max_entries < 1 or args.max_file_bytes < 1 or args.max_total_bytes < 1
            or args.max_markdown_contract_bytes < 1
            or args.max_shape_path_bytes < 1 or args.max_manifest_bytes < 1 or args.timeout_seconds <= 0):
        fail("verification limits must be positive")
    if args.manifest_out and args.verify_manifest:
        fail("--manifest-out and --verify-manifest are mutually exclusive")
    if not Path(args.source_root).is_absolute() or not Path(args.mirror_root).is_absolute():
        fail("source and mirror roots must be absolute paths")
    start = time.monotonic()
    deadline = start + args.timeout_seconds
    repository = str(Path(args.repository).resolve(strict=True))
    object_format = git_output(repository, ["rev-parse", "--show-object-format"], deadline).decode("ascii")
    manifest_protected_roots = [repository, args.source_root, args.mirror_root]
    if args.manifest_out:
        try:
            worktree_root = git_path_output(
                git_output(repository, ["rev-parse", "--show-toplevel"], deadline), "work-tree root"
            )
        except VerificationError:
            fail("manifest output requires a non-bare Git work tree")
        git_dir = git_path_output(
            git_output(repository, ["rev-parse", "--absolute-git-dir"], deadline), "Git directory"
        )
        common_dir = git_path_output(
            git_output(repository, ["rev-parse", "--path-format=absolute", "--git-common-dir"], deadline),
            "Git common directory",
        )
        manifest_protected_roots.extend([worktree_root, git_dir, common_dir])
    if object_format not in ("sha1", "sha256"):
        fail(f"unsupported Git object format: {object_format}")
    expected_oid_hex_length = 40 if object_format == "sha1" else 64
    if len(args.commit) != expected_oid_hex_length or any(char not in "0123456789abcdef" for char in args.commit):
        fail("commit must be a lowercase object ID for the repository's Git object format")
    git_output(repository, ["cat-file", "-e", f"{args.commit}^{{commit}}"], deadline)
    if args.public_paths:
        selections = read_selection(args.public_paths)
    else:
        selections = compute_selection(repository, args.commit, args.vault_path, deadline)
    limits: dict[str, int] = {
        "entries": 0,
        "total_bytes": 0,
        "max_entries": args.max_entries,
        "max_file_bytes": args.max_file_bytes,
        "max_total_bytes": args.max_total_bytes,
        "max_manifest_bytes": args.max_manifest_bytes,
    }
    manifest_entries: list[tuple[bytes, bytes, bytes, bytes]] | None = (
        [] if args.manifest_out or args.verify_manifest else None
    )
    source_files, source_entries, public_tree_id = verify_root(
        Path(args.source_root), repository, args.commit, args.vault_path, object_format, limits, deadline,
        manifest_entries, selections,
    )
    if manifest_entries is not None:
        remaining(deadline)
        expected_manifest = manifest_payload(args.commit, args.vault_path, object_format, public_tree_id, manifest_entries)
        remaining(deadline)
    if args.prepared_shape:
        path_budget = [args.max_shape_path_bytes]
        source_shape = tree_shape(Path(args.source_root), args.max_entries, path_budget, deadline)
        mirror_shape = tree_shape(Path(args.mirror_root), args.max_entries, path_budget, deadline)
        if source_shape != mirror_shape:
            fail("prepared mirror paths and entry types differ from the pristine source")
        assets = verify_prepared_assets(Path(args.source_root), Path(args.mirror_root), source_shape, limits, deadline)
        markdown = read_prepared_markdown(
            Path(args.source_root), Path(args.mirror_root), source_shape, limits, deadline,
            min(args.max_markdown_contract_bytes, args.max_file_bytes),
            args.prepared_project,
        )
        if args.verify_manifest:
            verify_manifest(args.verify_manifest, expected_manifest, args.max_manifest_bytes, args.max_entries, deadline)
        if args.verify_entry:
            verify_served_entry(
                args.verify_entry_path,
                args.verify_entry_data,
                expected_manifest,
                args.max_file_bytes,
            )
        if args.verify_batch_size:
            verify_served_batch(args.verify_batch_data, expected_manifest, args.max_file_bytes, deadline, args.verify_complete_prefix)
        if args.manifest_out:
            remaining(deadline)
            manifest_bytes = manifest_document(expected_manifest, args.max_manifest_bytes)
            remaining(deadline)
            write_manifest(args.manifest_out, manifest_bytes, manifest_protected_roots)
            remaining(deadline)
        print(f"verified prepared mirror shape, {assets} non-Markdown files, and {markdown} Markdown contents against {source_files} pinned public files")
        return
    mirror_files, mirror_entries, _ = verify_root(
        Path(args.mirror_root), repository, args.commit, args.vault_path, object_format, limits, deadline,
        None, selections,
    )
    if source_files != mirror_files or source_entries != mirror_entries:
        fail("source and mirror public trees differ")
    if args.verify_manifest:
        verify_manifest(args.verify_manifest, expected_manifest, args.max_manifest_bytes, args.max_entries, deadline)
    if args.verify_entry:
        verify_served_entry(
            args.verify_entry_path,
            args.verify_entry_data,
            expected_manifest,
            args.max_file_bytes,
        )
    if args.verify_batch_size:
        verify_served_batch(args.verify_batch_data, expected_manifest, args.max_file_bytes, deadline, args.verify_complete_prefix)
    if args.manifest_out:
        remaining(deadline)
        manifest_bytes = manifest_document(expected_manifest, args.max_manifest_bytes)
        remaining(deadline)
        write_manifest(args.manifest_out, manifest_bytes, manifest_protected_roots)
        remaining(deadline)
    print(
        f"verified {source_files} public files in source and mirror for {args.commit} "
        f"({limits['total_bytes']} bytes checked)"
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repository", help="Git repository containing the pinned commit")
    parser.add_argument("commit", help="pinned commit object ID")
    parser.add_argument("vault_path", help="repository-relative selected vault path; use '.' for repository root")
    parser.add_argument("source_root", help="absolute pristine source/library directory")
    parser.add_argument("mirror_root", help="absolute mirror/library directory")
    parser.add_argument("--prepared-shape", action="store_true", help="verify prepared paths, types and non-Markdown bytes")
    parser.add_argument(
        "--public-paths",
        help=(
            "NUL-delimited repository/staged path pairs from the content crate's public-files "
            "--pathlist; when omitted the selection is computed with the content crate"
        ),
    )
    parser.add_argument("--prepared-project", choices=("sot-fixtures", "sot-public"), default="sot-fixtures")
    manifest_group = parser.add_mutually_exclusive_group()
    manifest_group.add_argument(
        "--manifest-out",
        help=(
            "write with exclusive create outside the repository, Git metadata, source, and mirror; "
            "symlink components and mount-boundary ancestry fail closed (Linux /proc fdinfo required)"
        ),
    )
    manifest_group.add_argument("--verify-manifest", help="re-verify an untrusted manifest against the supplied Git repository, commit and vault path")
    parser.add_argument("--verify-entry", help="check stdin bytes against one path in the verified public Git manifest")
    parser.add_argument("--verify-entry-size", type=int, default=0)
    parser.add_argument("--verify-batch-size", type=int, default=0)
    parser.add_argument("--verify-complete-prefix", action="append", default=[])
    parser.add_argument("--max-entries", type=int, default=DEFAULT_MAX_ENTRIES)
    parser.add_argument("--max-file-bytes", type=int, default=DEFAULT_MAX_FILE_BYTES)
    parser.add_argument("--max-total-bytes", type=int, default=DEFAULT_MAX_TOTAL_BYTES)
    parser.add_argument("--max-shape-path-bytes", type=int, default=DEFAULT_MAX_SHAPE_PATH_BYTES)
    parser.add_argument("--max-markdown-contract-bytes", type=int, default=DEFAULT_MAX_MARKDOWN_CONTRACT_BYTES)
    parser.add_argument("--max-manifest-bytes", type=int, default=DEFAULT_MAX_MANIFEST_BYTES)
    parser.add_argument("--timeout-seconds", type=float, default=DEFAULT_TIMEOUT_SECONDS)
    args = parser.parse_args()
    try:
        args.verify_entry_data = b""
        args.verify_entry_path = b""
        args.verify_batch_data = []
        if args.verify_complete_prefix and (not args.verify_batch_size or len(args.verify_complete_prefix) > 51):
            fail("inventory prefixes require a bounded batch and at most 51 prefixes")
        if args.verify_batch_size:
            if not args.verify_manifest or args.verify_entry or not 0 < args.verify_batch_size <= 24_000_000:
                fail("--verify-batch-size requires a manifest and a bounded batch without --verify-entry")
            batch = sys.stdin.buffer.read(args.verify_batch_size + 1)
            if len(batch) != args.verify_batch_size:
                fail("served public batch input length differs from its declared size")
            args.verify_batch_data = parse_served_batch(batch)
        if args.verify_entry:
            if not args.verify_manifest:
                fail("--verify-entry requires --verify-manifest")
            args.verify_entry_path = os.fsencode(args.verify_entry)
            if args.verify_entry_size < 0 or args.verify_entry_size > args.max_file_bytes:
                fail("served public entry exceeds the per-file byte limit")
            args.verify_entry_data = sys.stdin.buffer.read(args.verify_entry_size + 1)
            if len(args.verify_entry_data) != args.verify_entry_size:
                fail("served public entry input length differs from its declared size")
        run(args)
    except (OSError, VerificationError) as error:
        print(f"public archive verification failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
