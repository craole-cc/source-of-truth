#!/usr/bin/env python3
"""Reject exact full bodies and substantial excerpts copied from private companions."""

from __future__ import annotations

import sys
import os
import stat
from pathlib import Path
from typing import BinaryIO, Iterator


MIN_COMPANION_BODY_BYTES = 80
MIN_COMPANION_EXCERPT_BYTES = 160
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


class PrivateExcerptMatcher:
    """Match any substring of a private body using a bounded suffix automaton."""

    def __init__(self, private_content: bytes) -> None:
        self.transitions: list[dict[int, int]] = [{}]
        self.links = [-1]
        self.lengths = [0]
        self.last = 0
        for byte in private_content:
            self._extend(byte)

    def _extend(self, byte: int) -> None:
        current = len(self.transitions)
        self.transitions.append({})
        self.links.append(0)
        self.lengths.append(self.lengths[self.last] + 1)
        previous = self.last
        while previous >= 0 and byte not in self.transitions[previous]:
            self.transitions[previous][byte] = current
            previous = self.links[previous]
        if previous < 0:
            self.links[current] = 0
        else:
            target = self.transitions[previous][byte]
            if self.lengths[previous] + 1 == self.lengths[target]:
                self.links[current] = target
            else:
                clone = len(self.transitions)
                self.transitions.append(self.transitions[target].copy())
                self.links.append(self.links[target])
                self.lengths.append(self.lengths[previous] + 1)
                while previous >= 0 and self.transitions[previous].get(byte) == target:
                    self.transitions[previous][byte] = clone
                    previous = self.links[previous]
                self.links[target] = clone
                self.links[current] = clone
        self.last = current

    def advance(self, state: int, length: int, chunk: bytes) -> tuple[int, int, bool]:
        for byte in chunk:
            while state and byte not in self.transitions[state]:
                state = self.links[state]
                length = self.lengths[state]
            target = self.transitions[state].get(byte)
            if target is None:
                state = 0
                length = 0
            else:
                state = target
                length += 1
            if length >= MIN_COMPANION_EXCERPT_BYTES:
                return state, length, True
        return state, length, False


def public_match(path: Path, needle: bytes, matcher: PrivateExcerptMatcher) -> str | None:
    try:
        with open_body(path) as source:
            return stream_companion_match(source, needle, matcher)
    except OSError as error:
        raise BodyCheckError from error


def stream_companion_match(
    source: BinaryIO,
    needle: bytes,
    matcher: PrivateExcerptMatcher,
    maximum_bytes: int | None = None,
) -> str | None:
    overlap = b""
    pending_cr = False
    bytes_read = 0
    state = 0
    match_length = 0
    found_excerpt = False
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
            return "full"
        overlap = window[-(len(needle) - 1) :]
        state, match_length, found = matcher.advance(state, match_length, normalized)
        found_excerpt = found_excerpt or found
    if maximum_bytes is not None and bytes_read != maximum_bytes:
        raise BodyCheckError
    if pending_cr:
        if needle in overlap + b"\n":
            return "full"
        _, _, found = matcher.advance(state, match_length, b"\n")
        found_excerpt = found_excerpt or found
    return "excerpt" if found_excerpt else None


def bundle_sidecars_match(skill_path: Path, needle: bytes, matcher: PrivateExcerptMatcher) -> str | None:
    if skill_path.name != "SKILL.md" or skill_path.parent.parent.name != "skills":
        return None
    try:
        root_fd = os.open(
            skill_path.parent,
            os.O_RDONLY | getattr(os, "O_DIRECTORY", 0) | getattr(os, "O_NOFOLLOW", 0),
        )
    except OSError as error:
        raise BodyCheckError from error

    total_bytes = 0
    file_count = 0

    def walk(directory_fd: int, depth: int, is_root: bool = False) -> str | None:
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
                    match = walk(child_fd, depth + 1)
                    if match:
                        return match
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
                    match = stream_companion_match(source, needle, matcher, info.st_size)
                    if match:
                        return match
                    total_bytes += info.st_size
            except OSError as error:
                raise BodyCheckError from error
            finally:
                os.close(file_fd)
        return None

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
        matcher = PrivateExcerptMatcher(private_content)

        try:
            match = public_match(public_path, private_content, matcher)
            if not match:
                match = bundle_sidecars_match(public_path, private_content, matcher)
        except BodyCheckError:
            print(f"{public_path}: companion: could not safely inspect the public body")
            continue
        if match == "full":
            print(f"{public_path}: companion: body contains a full private companion body")
        elif match == "excerpt":
            print(
                f"{public_path}: companion: possible exact private companion excerpt of at least "
                f"{MIN_COMPANION_EXCERPT_BYTES} bytes; owner review required"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
