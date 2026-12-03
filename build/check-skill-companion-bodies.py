#!/usr/bin/env python3
"""Reject an exact full private companion body copied into a public skill."""

from __future__ import annotations

import sys
from pathlib import Path
from typing import BinaryIO, Iterator


MIN_COMPANION_BODY_BYTES = 80
MAX_BODY_BYTES = 65_536
MAX_FRONTMATTER_BYTES = 65_536
PUBLIC_SCAN_BYTES = 8_192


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
            overlap = b""
            pending_cr = False
            while chunk := source.read(PUBLIC_SCAN_BYTES):
                normalized, pending_cr = normalized_chunk(chunk, pending_cr)
                window = overlap + normalized
                if needle in window:
                    return True
                overlap = window[-(len(needle) - 1) :]
            if pending_cr and needle in overlap + b"\n":
                return True
            return False
    except OSError as error:
        raise BodyCheckError from error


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
