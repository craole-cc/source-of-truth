#!/usr/bin/env python3
"""Strict parser and comparator for prepared public Markdown notes."""

from __future__ import annotations

import re
import codecs
from dataclasses import dataclass
from datetime import date, datetime
from pathlib import Path
from typing import Any

from ruamel.yaml import YAML
from ruamel.yaml.events import AliasEvent, MappingStartEvent, SequenceStartEvent
from ruamel.yaml.tokens import (
    AliasToken,
    AnchorToken,
    DirectiveToken,
    DocumentEndToken,
    DocumentStartToken,
    TagToken,
)


MAX_FRONTMATTER_BYTES = 256 * 1024
MAX_YAML_NODES = 10_000
MAX_YAML_DEPTH = 32
PATH_COMPONENT = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*\Z")


class ContractError(ValueError):
    """A Markdown document falls outside the candidate contract."""


@dataclass(frozen=True)
class MarkdownDocument:
    raw: bytes
    frontmatter: dict[str, Any] | None
    separator: bytes
    body: bytes


def fail(message: str) -> None:
    raise ContractError(message)


def _line_ending(line: bytes) -> bytes:
    if line.endswith(b"\r\n"):
        return b"\r\n"
    if line.endswith(b"\n"):
        return b"\n"
    return b""


def _yaml_bounds_and_syntax(source: str) -> None:
    encoded = source.encode("utf-8")
    if len(encoded) > MAX_FRONTMATTER_BYTES:
        fail("frontmatter exceeds the byte limit")

    yaml = YAML(typ="safe", pure=True)
    yaml.version = (1, 2)
    _reject_comments(source)
    depth = 0
    nodes = 0
    try:
        for token in yaml.scan(source):
            if isinstance(
                token,
                (AliasToken, AnchorToken, TagToken, DirectiveToken, DocumentStartToken, DocumentEndToken),
            ):
                fail("frontmatter anchors, aliases, tags, directives, and document markers are unsupported")
        for event in yaml.parse(source):
            if isinstance(event, AliasEvent):
                fail("frontmatter aliases are unsupported")
            if getattr(event, "tag", None) is not None:
                fail("frontmatter explicit tags are unsupported")
            if getattr(event, "value", None) == "<<":
                fail("frontmatter merge keys are unsupported")
            if event.__class__.__name__ in ("ScalarEvent", "MappingStartEvent", "SequenceStartEvent"):
                nodes += 1
                if nodes > MAX_YAML_NODES:
                    fail("frontmatter exceeds the YAML node limit")
            if isinstance(event, (MappingStartEvent, SequenceStartEvent)):
                depth += 1
                if depth > MAX_YAML_DEPTH:
                    fail("frontmatter exceeds the YAML nesting limit")
            elif event.__class__.__name__ in ("MappingEndEvent", "SequenceEndEvent"):
                depth -= 1
    except ContractError:
        raise
    except Exception as error:
        fail(f"frontmatter YAML scan failed: {error}")


def _reject_comments(source: str) -> None:
    """Reject comment syntax conservatively instead of guessing YAML quoting."""
    if "#" in source:
        fail("frontmatter containing comment markers is unsupported")


def _validate_value(value: Any, depth: int = 0) -> None:
    if depth > MAX_YAML_DEPTH:
        fail("frontmatter exceeds the YAML nesting limit")
    if type(value) is dict:
        for key, child in value.items():
            if type(key) is not str:
                fail("frontmatter mapping keys must be strings")
            if key == "<<":
                fail("frontmatter merge keys are unsupported")
            _validate_value(child, depth + 1)
    elif type(value) is list:
        for child in value:
            _validate_value(child, depth + 1)
    elif type(value) in (str, bool, int, type(None), date, datetime):
        return
    else:
        fail(f"unsupported frontmatter scalar type: {type(value).__name__}")


def parse_frontmatter(source: str) -> dict[str, Any]:
    _yaml_bounds_and_syntax(source)
    yaml = YAML(typ="safe", pure=True)
    yaml.version = (1, 2)
    yaml.allow_duplicate_keys = False
    try:
        value = yaml.load(source)
    except Exception as error:
        fail(f"frontmatter YAML parse failed: {error}")
    if type(value) is not dict:
        fail("frontmatter root must be a mapping")
    _validate_value(value)
    return value


def parse_markdown(raw: bytes, *, allow_template_placeholders: bool = False) -> MarkdownDocument:
    decoder = codecs.getincrementaldecoder("utf-8")("strict")
    try:
        for offset in range(0, len(raw), 64 * 1024):
            decoder.decode(raw[offset : offset + 64 * 1024])
        decoder.decode(b"", final=True)
    except UnicodeDecodeError as error:
        fail(f"Markdown is not UTF-8: {error}")
    if raw.startswith(b"\xef\xbb\xbf"):
        fail("Markdown UTF-8 BOM is unsupported")

    opening_end = raw.find(b"\n")
    if opening_end < 0 or raw[:opening_end].rstrip(b"\r") != b"---":
        return MarkdownDocument(raw, None, b"", raw)

    front_lines: list[bytes] = []
    front_size = 0
    opening_ending = b"\r\n" if raw[: opening_end + 1].endswith(b"\r\n") else b"\n"
    offset = opening_end + 1
    closing_line: bytes | None = None
    tail_offset = len(raw)
    while offset <= len(raw):
        line_end = raw.find(b"\n", offset)
        if line_end < 0:
            line = raw[offset:]
            next_offset = len(raw)
        else:
            line = raw[offset : line_end + 1]
            next_offset = line_end + 1
        content = line[:-1] if line.endswith(b"\n") else line
        if content.endswith(b"\r"):
            content = content[:-1]
        if content == b"---":
            closing_line = line
            tail_offset = next_offset
            break
        front_size += len(line)
        if front_size > MAX_FRONTMATTER_BYTES:
            fail("frontmatter exceeds the byte limit")
        front_lines.append(line)
        if line_end < 0:
            break
        offset = next_offset
    if closing_line is None:
        fail("frontmatter closing fence is missing")

    if not opening_ending:
        fail("frontmatter opening fence has no line ending")
    frontmatter_source = b"".join(front_lines).decode("utf-8", "strict")
    frontmatter_source = frontmatter_source.replace("\r\n", "\n")
    if allow_template_placeholders:
        if "{{" in frontmatter_source and "permalink" in frontmatter_source.lower():
            fail("template permalinks containing placeholders are unsupported")
        if "{{" in frontmatter_source and "\\" in frontmatter_source:
            fail("escaped template YAML with placeholders is unsupported")
        frontmatter_source = re.sub(
            r"\{\{(date|timestamp|title)\}\}", r"templateplaceholder\1", frontmatter_source
        )
        if "{{" in frontmatter_source or "}}" in frontmatter_source:
            fail("template contains an unsupported placeholder")
    frontmatter = parse_frontmatter(frontmatter_source)

    close_ending = _line_ending(closing_line)
    tail = raw[tail_offset:]
    tail_ending = b"\r\n" if tail.startswith(b"\r\n") else b"\n" if tail.startswith(b"\n") else b""
    if close_ending and tail_ending:
        separator = close_ending + tail_ending
        body = tail[len(tail_ending) :]
    else:
        separator = close_ending
        body = tail
    return MarkdownDocument(raw, frontmatter, separator, body)


def expected_permalink(relative_path: str, project: str = "sot-fixtures") -> str:
    """Return the proposed generated path for the admitted ASCII subset."""
    if not relative_path.startswith("public/") or not relative_path.endswith(".md"):
        fail(f"Markdown path is outside permalink grammar: {relative_path}")
    stem = relative_path[:-3]
    components = stem.split("/")
    if len(components) == 4 and components[:2] == ["public", "skills"] and components[-1] == "SKILL":
        components[-1] = "skill"
    if len(components) > 1 and components[1] == "_templates":
        components[1] = "templates"
    if any(not PATH_COMPONENT.fullmatch(component) for component in components):
        fail(f"Markdown path is outside permalink grammar: {relative_path}")
    if project not in {"sot-fixtures", "sot-public"}:
        fail("unsupported Basic Memory project for generated permalinks")
    return project + "/" + "/".join(components)


def _typed_equal(left: Any, right: Any) -> bool:
    if type(left) is not type(right):
        return False
    if type(left) is dict:
        return left.keys() == right.keys() and all(_typed_equal(left[key], right[key]) for key in left)
    if type(left) is list:
        return len(left) == len(right) and all(_typed_equal(a, b) for a, b in zip(left, right, strict=True))
    if type(left) is datetime:
        return left.isoformat() == right.isoformat() and left.fold == right.fold
    if type(left) is date:
        return left.isoformat() == right.isoformat()
    return left == right


def _same_body(source: bytes, prepared: bytes) -> bool:
    # The observed writer normalizes CRLF to LF. Do not accept the reverse.
    source = source.replace(b"\r\n", b"\n")
    if prepared == source:
        return True
    return source.endswith(b"\n") and prepared == source[:-1]


def compare_markdown(source_raw: bytes, prepared_raw: bytes, relative_path: str, project: str = "sot-fixtures") -> None:
    if source_raw == prepared_raw:
        return
    if relative_path.startswith("public/_templates/"):
        fail(f"changed template Markdown is unsupported: {relative_path}")
    source = parse_markdown(source_raw)
    prepared = parse_markdown(prepared_raw)
    if source.frontmatter is None or prepared.frontmatter is None:
        if source_raw != prepared_raw:
            fail(f"changed Markdown without frontmatter is unsupported: {relative_path}")
        return
    if source.separator.replace(b"\r\n", b"\n") != prepared.separator:
        fail(f"frontmatter/body separator changed: {relative_path}")
    if not _same_body(source.body, prepared.body):
        fail(f"Markdown body changed outside the supported line-ending/final-LF rules: {relative_path}")

    old = source.frontmatter
    new = prepared.frontmatter
    if "permalink" in old:
        if not _typed_equal(old, new):
            fail(f"existing frontmatter fields or permalink changed: {relative_path}")
        return
    expected = expected_permalink(relative_path, project)
    expected_fields = dict(old)
    expected_fields["permalink"] = expected
    if not _typed_equal(expected_fields, new):
        fail(f"prepared frontmatter did not preserve typed values and add only {expected!r}: {relative_path}")


def source_permalink(relative_path: str, source_raw: bytes, project: str = "sot-fixtures") -> str:
    """Classify explicit or path-generated source permalinks."""
    is_template = relative_path.startswith("public/_templates/")
    document = parse_markdown(source_raw, allow_template_placeholders=is_template)
    frontmatter = document.frontmatter
    if frontmatter is not None and "permalink" in frontmatter:
        permalink = frontmatter["permalink"]
        if type(permalink) is not str or not permalink or re.search(
            r"(?m)^\s*permalink\s*:[^\r\n]*\{\{", source_raw.decode("utf-8", "replace")
        ):
            fail(f"permalink is not a classifiable non-empty string: {relative_path}")
        return permalink
    return expected_permalink(relative_path, project)


def register_permalink(owners: dict[str, str], relative_path: str, source_raw: bytes, project: str = "sot-fixtures") -> None:
    permalink = source_permalink(relative_path, source_raw, project)
    previous = owners.get(permalink)
    if previous is not None and previous != relative_path:
        fail(f"permalink collision {permalink!r}: {previous} and {relative_path}")
    owners[permalink] = relative_path


def audit_sample_vault(root: Path) -> tuple[int, list[str], list[str]]:
    """Parse public sample Markdown and report paths excluded by slug rules."""
    public_root = root / "public" if (root / "public").is_dir() else root
    paths = sorted("public/" + path.relative_to(public_root).as_posix() for path in public_root.rglob("*.md"))
    unsupported: list[str] = []
    parse_errors: list[str] = []
    for relative_path in paths:
        raw = (public_root / relative_path.removeprefix("public/")).read_bytes()
        try:
            parse_markdown(raw)
        except ContractError as error:
            parse_errors.append(f"{relative_path}: {error}")
        try:
            expected_permalink(relative_path)
        except ContractError:
            unsupported.append(relative_path)
    return len(paths), unsupported, parse_errors
