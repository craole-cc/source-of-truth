#!/usr/bin/env python3
"""Reject an exact full private companion body copied into a public skill."""

from __future__ import annotations

import sys
import os
import stat
from pathlib import Path
from typing import BinaryIO, Iterator


MIN_COMPANION_BODY_BYTES = 80
MAX_BODY_BYTES = 65_536
MAX_FRONTMATTER_BYTES = 65_536
PUBLIC_SCAN_BYTES = 8_192
MAX_BUNDLE_FILES = 512
MAX_BUNDLE_BYTES = 16 * 1024 * 1024
MAX_BUNDLE_DEPTH = 16


class BodyCheckError(Exception):
    """A skill body could not be read safely for comparison."""


class BodyTooLarge(Exception):
    """A private body exceeds the bounded exact-comparison size."""


def open_body(path: Path) -> BinaryIO:
    try:
        source = path.open("rb")
    except OSError as error:
        raise BodyCheckError from error
    try:
        first_line = source.readline(MAX_FRONTMATTER_BYTES + 1)
        if first_line not in (b"---\n", b"---\r\n"):
            raise BodyCheckError
        header_bytes = len(first_line)
        while header_bytes <= MAX_FRONTMATTER_BYTES:
            line = source.readline(MAX_FRONTMATTER_BYTES - header_bytes + 1)
            if not line:
                raise BodyCheckError
            header_bytes += len(line)
            if line in (b"---\n", b"---\r\n"):
                return source
    except OSError as error:
        source.close()
        raise BodyCheckError from error
    except BodyCheckError:
        source.close()
        raise
    source.close()
    raise BodyCheckError


def private_body(path: Path) -> bytes:
    try:
        with open_body(path) as source:
            content = source.read(MAX_BODY_BYTES + 1)
    except OSError as error:
        raise BodyCheckError from error
    if len(content) > MAX_BODY_BYTES:
        raise BodyTooLarge
    normalized = content.replace(b"\r\n", b"\n").replace(b"\r", b"\n")
    return normalized.strip(b"\n")


def normalized_chunk(chunk: bytes, pending_cr: bool) -> tuple[bytes, bool]:
    if pending_cr:
        if chunk.startswith(b"\n"):
            chunk = chunk[1:]
        chunk = b"\n" + chunk
    if chunk.endswith(b"\r"):
        chunk = chunk[:-1]
        pending_cr = True
    else:
        pending_cr = False
    return chunk.replace(b"\r\n", b"\n").replace(b"\r", b"\n"), pending_cr


def public_contains(path: Path, needle: bytes) -> bool:
    try:
        with open_body(path) as source:
            return stream_contains(source, needle)
    except OSError as error:
        raise BodyCheckError from error


def stream_contains(source: BinaryIO, needle: bytes, maximum_bytes: int | None = None) -> bool:
    overlap = b""
    pending_cr = False
    bytes_read = 0
    while chunk := source.read(
        min(PUBLIC_SCAN_BYTES, maximum_bytes - bytes_read + 1)
        if maximum_bytes is not None
        else PUBLIC_SCAN_BYTES
    ):
        bytes_read += len(chunk)
        if maximum_bytes is not None and bytes_read > maximum_bytes:
            raise BodyCheckError
        normalized, pending_cr = normalized_chunk(chunk, pending_cr)
        window = overlap + normalized
        if needle in window:
            return True
        overlap = window[-(len(needle) - 1) :]
    if maximum_bytes is not None and bytes_read != maximum_bytes:
        raise BodyCheckError
    return bool(pending_cr and needle in overlap + b"\n")


def bundle_sidecars_contain(skill_path: Path, needle: bytes) -> bool:
    if skill_path.name != "SKILL.md" or skill_path.parent.parent.name != "skills":
        return False
    try:
        root_fd = os.open(
            skill_path.parent,
            os.O_RDONLY | getattr(os, "O_DIRECTORY", 0) | getattr(os, "O_NOFOLLOW", 0),
        )
    except OSError as error:
        raise BodyCheckError from error

    total_bytes = 0
    file_count = 0

    def walk(directory_fd: int, depth: int, is_root: bool = False) -> bool:
        nonlocal total_bytes, file_count
        if depth > MAX_BUNDLE_DEPTH:
            raise BodyCheckError
        try:
            names = sorted(os.listdir(directory_fd))
        except OSError as error:
            raise BodyCheckError from error
        for name in names:
            if is_root and name == "SKILL.md":
                continue
            try:
                info = os.stat(name, dir_fd=directory_fd, follow_symlinks=False)
            except OSError as error:
                raise BodyCheckError from error
            if stat.S_ISLNK(info.st_mode):
                raise BodyCheckError
            if stat.S_ISDIR(info.st_mode):
                try:
                    child_fd = os.open(
                        name,
                        os.O_RDONLY | getattr(os, "O_DIRECTORY", 0) | getattr(os, "O_NOFOLLOW", 0),
                        dir_fd=directory_fd,
                    )
                except OSError as error:
                    raise BodyCheckError from error
                try:
                    if walk(child_fd, depth + 1):
                        return True
                finally:
                    os.close(child_fd)
                continue
            if not stat.S_ISREG(info.st_mode):
                raise BodyCheckError
            file_count += 1
            if file_count > MAX_BUNDLE_FILES or info.st_size > MAX_BUNDLE_BYTES - total_bytes:
                raise BodyCheckError
            try:
                file_fd = os.open(
                    name,
                    os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0),
                    dir_fd=directory_fd,
                )
            except OSError as error:
                raise BodyCheckError from error
            try:
                if not stat.S_ISREG(os.fstat(file_fd).st_mode):
                    raise BodyCheckError
                with os.fdopen(file_fd, "rb", closefd=False) as source:
                    if stream_contains(source, needle, info.st_size):
                        return True
                    total_bytes += info.st_size
            except OSError as error:
                raise BodyCheckError from error
            finally:
                os.close(file_fd)
        return False

    try:
        return walk(root_fd, 0, True)
    finally:
        os.close(root_fd)


def entry_records(path: Path) -> Iterator[tuple[str, str, str, str, Path]]:
    with path.open(encoding="utf-8") as entries_file:
        for line in entries_file:
            fields = line.rstrip("\n").split("\t")
            if len(fields) >= 5:
                entry_id, entry_type, visibility, companion, entry_path = fields[:5]
                yield entry_id, entry_type, visibility, companion, Path(entry_path)


def main() -> int:
    if len(sys.argv) != 2:
        print("Usage: check-skill-companion-bodies.py ENTRIES_TSV", file=sys.stderr)
        return 2

    try:
        entries = {}
        public_companions = []
        for entry_id, entry_type, visibility, companion, path in entry_records(Path(sys.argv[1])):
            entries.setdefault(entry_id, (entry_type, visibility, path))
            if entry_type == "skill" and visibility == "public" and companion:
                public_companions.append((companion, path))
    except (OSError, UnicodeError) as error:
        print(f"Cannot inspect skill companion metadata: {error}", file=sys.stderr)
        return 2

    for companion, public_path in public_companions:
        target = entries.get(companion)
        if target is None or target[0] != "skill" or target[1] != "private":
            continue

        try:
            private_content = private_body(target[2])
        except BodyTooLarge:
            print(f"{public_path}: companion: private body exceeds the {MAX_BODY_BYTES}-byte exact-copy check limit")
            continue
        except BodyCheckError:
            print(f"{public_path}: companion: could not safely inspect the private body")
            continue
        if len(private_content) < MIN_COMPANION_BODY_BYTES:
            continue

        try:
            found = public_contains(public_path, private_content)
            if not found:
                found = bundle_sidecars_contain(public_path, private_content)
        except BodyCheckError:
            print(f"{public_path}: companion: could not safely inspect the public body")
            continue
        if found:
            print(
                f"{public_path}: companion: body contains a full private companion body"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
