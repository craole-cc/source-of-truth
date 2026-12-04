#!/usr/bin/env python3
"""Verify extracted public archive trees against the pinned Git tree and blobs."""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import os
import selectors
import stat
import subprocess
import sys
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
MAX_PATH_BYTES = 32 * 1024
MAX_DEPTH = 128


class VerificationError(Exception):
    """The extracted public tree does not match its pinned Git objects."""


def fail(message: str) -> None:
    raise VerificationError(message)


def remaining(deadline: float) -> float:
    value = deadline - time.monotonic()
    if value <= 0:
        fail("public archive verification exceeded its time limit")
    return value


def git_output(repository: str, arguments: list[str], deadline: float) -> bytes:
    environment = os.environ.copy()
    environment["GIT_NO_REPLACE_OBJECTS"] = "1"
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
    return result.stdout.strip()


def nul_records(repository: str, arguments: list[str], deadline: float) -> Iterator[bytes]:
    environment = os.environ.copy()
    environment["GIT_NO_REPLACE_OBJECTS"] = "1"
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
            try:
                contract.compare_markdown(source_raw, prepared_raw, relative_path)
                contract.register_permalink(owners, relative_path, source_raw)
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


def verify_root(
    root: Path,
    git_repository: str,
    commit: str,
    vault_path: str,
    object_format: str,
    limits: dict[str, int],
    deadline: float,
) -> tuple[int, int]:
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
    public_path = "public" if vault_path == "." else f"{vault_path.rstrip('/')}/public"
    pathspec = ":(literal)" + public_path
    public_tree_records = nul_records(
        git_repository,
        ["ls-tree", "-d", "-z", "--full-tree", commit, "--", pathspec],
        deadline,
    )
    public_tree_id: bytes | None = None
    for record in public_tree_records:
        try:
            header, path = record.split(b"\t", 1)
            mode, kind, object_id = header.split(b" ", 2)
        except ValueError:
            fail("Git returned a malformed public tree entry")
        if mode != b"040000" or kind != b"tree" or path != os.fsencode(public_path) or public_tree_id is not None:
            fail("Git did not return exactly one selected public tree")
        public_tree_id = object_id
    if public_tree_id is None:
        fail("the pinned commit has no selected public tree")

    records = nul_records(git_repository, ["ls-tree", "-r", "-t", "-z", public_tree_id.decode("ascii")], deadline)
    expected_files = 0
    expected_directories = 1
    try:
        for record in records:
            remaining(deadline)
            try:
                header, path = record.split(b"\t", 1)
                mode, kind, object_id = header.split(b" ", 2)
            except ValueError:
                fail("Git returned a malformed NUL-delimited tree entry")
            components = relative_components(path)
            limits["entries"] += 1
            if limits["entries"] > limits["max_entries"]:
                fail("pinned public tree exceeds the entry limit")
            if kind == b"tree" and mode == b"040000":
                expected_directories += 1
                directory_fd = open_relative_directory(public_fd, components)
                os.close(directory_fd)
                continue
            if kind != b"blob" or mode not in (b"100644", b"100755"):
                fail(f"pinned public tree contains unsupported Git mode {mode.decode('ascii', 'replace')}")
            expected_files += 1
            if expected_files > limits["max_entries"]:
                fail("pinned public tree exceeds the file entry limit")
            verify_file(public_fd, path, mode, object_id, object_format, limits, deadline)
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
    return expected_files, actual_entries


def run(args: argparse.Namespace) -> None:
    if (args.max_entries < 1 or args.max_file_bytes < 1 or args.max_total_bytes < 1
            or args.max_markdown_contract_bytes < 1
            or args.max_shape_path_bytes < 1 or args.timeout_seconds <= 0):
        fail("verification limits must be positive")
    if not Path(args.source_root).is_absolute() or not Path(args.mirror_root).is_absolute():
        fail("source and mirror roots must be absolute paths")
    start = time.monotonic()
    deadline = start + args.timeout_seconds
    repository = str(Path(args.repository).resolve(strict=True))
    object_format = git_output(repository, ["rev-parse", "--show-object-format"], deadline).decode("ascii")
    if object_format not in ("sha1", "sha256"):
        fail(f"unsupported Git object format: {object_format}")
    expected_oid_hex_length = 40 if object_format == "sha1" else 64
    if len(args.commit) != expected_oid_hex_length or any(char not in "0123456789abcdef" for char in args.commit):
        fail("commit must be a lowercase object ID for the repository's Git object format")
    git_output(repository, ["cat-file", "-e", f"{args.commit}^{{commit}}"], deadline)
    limits: dict[str, int] = {
        "entries": 0,
        "total_bytes": 0,
        "max_entries": args.max_entries,
        "max_file_bytes": args.max_file_bytes,
        "max_total_bytes": args.max_total_bytes,
    }
    source_files, source_entries = verify_root(
        Path(args.source_root), repository, args.commit, args.vault_path, object_format, limits, deadline
    )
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
        )
        print(f"verified prepared mirror shape, {assets} non-Markdown files, and {markdown} Markdown contents against {source_files} pinned public files")
        return
    mirror_files, mirror_entries = verify_root(
        Path(args.mirror_root), repository, args.commit, args.vault_path, object_format, limits, deadline
    )
    if source_files != mirror_files or source_entries != mirror_entries:
        fail("source and mirror public trees differ")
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
    parser.add_argument("--max-entries", type=int, default=DEFAULT_MAX_ENTRIES)
    parser.add_argument("--max-file-bytes", type=int, default=DEFAULT_MAX_FILE_BYTES)
    parser.add_argument("--max-total-bytes", type=int, default=DEFAULT_MAX_TOTAL_BYTES)
    parser.add_argument("--max-shape-path-bytes", type=int, default=DEFAULT_MAX_SHAPE_PATH_BYTES)
    parser.add_argument("--max-markdown-contract-bytes", type=int, default=DEFAULT_MAX_MARKDOWN_CONTRACT_BYTES)
    parser.add_argument("--timeout-seconds", type=float, default=DEFAULT_TIMEOUT_SECONDS)
    args = parser.parse_args()
    try:
        run(args)
    except (OSError, VerificationError) as error:
        print(f"public archive verification failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
