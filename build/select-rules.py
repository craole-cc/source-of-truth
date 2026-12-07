#!/usr/bin/env python3
"""Select active rule entry paths for an explicit project and task context."""

from __future__ import annotations

import argparse
import base64
import json
import re
import sys
from pathlib import Path


SCOPE_KEYS = {"languages", "paths", "tasks", "projects"}
MAX_FRONTMATTER_BYTES = 65_536
MAX_RULE_TREE_ENTRIES = 2_048
MAX_RESULTS = 50
MAX_SUMMARY_BYTES = 512
MAX_RULE_ID_BYTES = 256
MAX_CATALOG_SOURCE_BYTES = 3_000_000
SECRET_PATTERNS = (
    re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----"),
    re.compile(r"gh[pousr]_[A-Za-z0-9_]{20,}"),
    re.compile(r"glpat-[A-Za-z0-9_-]{20,}"),
)


class RuleError(Exception):
    """A rule cannot be safely considered for selection."""


def scalar(value: str) -> str:
    value = value.strip()
    if len(value) >= 2 and value[0] == value[-1] and value[0] in "\"'":
        return value[1:-1]
    return value


def string_list(value: str) -> list[str]:
    value = value.strip()
    if not (value.startswith("[") and value.endswith("]")):
        raise RuleError("scope values must be bracketed string lists")
    contents = value[1:-1].strip()
    if not contents:
        return []
    return [scope_item(item) for item in split_fields(contents)]


def scope_item(value: str) -> str:
    raw = value.strip()
    if raw.startswith(("\"", "'")):
        if len(raw) < 3 or raw[-1] != raw[0] or any(character in raw[1:-1] for character in "[]{}" + raw[0]):
            raise RuleError("scope contains an unsupported quoted scalar")
    elif not re.fullmatch(r"[A-Za-z0-9_.*?/!+@,-]+", raw):
        raise RuleError("scope contains an unsupported scalar")
    return scalar(raw)


def split_fields(value: str) -> list[str]:
    fields: list[str] = []
    start = 0
    quote: str | None = None
    bracket_depth = 0
    for index, character in enumerate(value):
        if character in "\"'":
            if quote == character:
                quote = None
            elif quote is None:
                quote = character
        elif quote is None:
            if character == "[":
                bracket_depth += 1
            elif character == "]":
                bracket_depth -= 1
                if bracket_depth < 0:
                    raise RuleError("scope has an unmatched closing bracket")
            elif character == "," and bracket_depth == 0:
                fields.append(value[start:index])
                start = index + 1
    if quote is not None or bracket_depth != 0:
        raise RuleError("scope has an unterminated quoted value or list")
    fields.append(value[start:])
    return fields


def parse_scope(lines: list[str]) -> dict[str, object]:
    lines = [line for line in lines if line.strip() and not line.lstrip().startswith("#")]
    scope_line = next((line for line in lines if line.startswith("scope:")), None)
    if scope_line is None:
        raise RuleError("rule has no scope")
    value = scope_line[len("scope:") :].strip()
    scope: dict[str, object] = {}
    if value.startswith("{") and value.endswith("}"):
        inner = value[1:-1].strip()
        if inner:
            for field in split_fields(inner):
                key, separator, item = field.partition(":")
                key = key.strip()
                if not separator or key not in SCOPE_KEYS or key in scope:
                    raise RuleError("scope has an unknown or duplicate field")
                values = string_list(item)
                if key == "projects" and any(not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", value) for value in values):
                    raise RuleError("scope.projects must contain lowercase project slugs")
                scope[key] = values
        return scope
    if value:
        raise RuleError("scope must be an inline mapping or an indented mapping")
    index = lines.index(scope_line) + 1
    while index < len(lines) and lines[index][0].isspace():
        line = lines[index]
        match = re.fullmatch(r"  ([a-z_]+):(?:[ \t]*(.*))?", line)
        if not match:
            raise RuleError("scope contains an unsupported YAML line")
        key, item = match.group(1), match.group(2) or ""
        if key not in SCOPE_KEYS or key in scope:
            raise RuleError("scope has an unknown or duplicate field")
        if item:
            values = string_list(item)
            if key == "projects" and any(not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", value) for value in values):
                raise RuleError("scope.projects must contain lowercase project slugs")
            scope[key] = values
        else:
            values: list[str] = []
            index += 1
            while index < len(lines) and lines[index].startswith("    - "):
                values.append(scope_item(lines[index][6:]))
                index += 1
            if not values:
                raise RuleError("scope dimension is missing its list")
            if key == "projects" and any(not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", item) for item in values):
                raise RuleError("scope.projects must contain lowercase project slugs")
            scope[key] = values
            continue
        index += 1
    if not scope:
        raise RuleError("scope is missing its mapping")
    return scope


def frontmatter(path: Path, captured: bytes | None = None) -> tuple[dict[str, str], list[str]]:
    try:
        if path.is_symlink():
            raise RuleError("refusing to read a symlinked rule entry")
        if captured is None:
            with path.open("rb") as source_file:
                raw = source_file.read(MAX_FRONTMATTER_BYTES)
        else:
            raw = captured[:MAX_FRONTMATTER_BYTES]
    except (OSError, UnicodeError) as error:
        raise RuleError(f"cannot read rule: {error}") from error
    if not (raw.startswith(b"---\n") or raw.startswith(b"---\r\n")):
        raise RuleError("entry is missing frontmatter")
    closing = re.search(rb"\r?\n---\r?\n", raw)
    if closing is None:
        raise RuleError("frontmatter exceeds the 65536-byte limit or is unterminated")
    try:
        text = raw[: closing.start()].decode("utf-8")
    except UnicodeError as error:
        raise RuleError("rule frontmatter is not valid UTF-8") from error
    header = text.splitlines()[1:]
    fields: dict[str, str] = {}
    for line in header:
        if not line.strip() or line.lstrip().startswith("#") or line[0].isspace():
            continue
        key, delimiter, value = line.partition(":")
        if not delimiter or not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_-]*", key):
            raise RuleError("invalid top-level frontmatter key")
        if key in fields:
            raise RuleError(f"duplicate frontmatter key: {key}")
        fields[key] = scalar(value)
    return fields, header


def rule_matches(
    path: Path,
    project: str,
    language: str | None,
    source_path: str | None,
    task: str | None,
    project_map: dict[str, str],
    captured: bytes | None = None,
) -> tuple[bool, dict[str, str]]:
    fields, lines = frontmatter(path, captured)
    if fields.get("type") != "rule" or fields.get("lifecycle") != "active":
        return False, fields
    scope = parse_scope(lines)
    projects = scope.get("projects")
    rule_id = fields.get("id", "")
    if not re.fullmatch(r"rule-[a-z0-9-]+", rule_id) or len(rule_id.encode("utf-8")) > MAX_RULE_ID_BYTES:
        raise RuleError("active rule has an invalid or oversized ID")
    summary = fields.get("summary", "")
    if not summary or "\n" in summary or "\r" in summary or any(ord(character) < 32 for character in summary):
        raise RuleError("active rule has a missing or invalid summary")
    if len(summary.encode("utf-8")) > MAX_SUMMARY_BYTES:
        raise RuleError("active rule summary exceeds the 512-byte delivery limit")
    if any(pattern.search(summary) for pattern in SECRET_PATTERNS):
        raise RuleError("active rule summary contains a disallowed secret-like value")
    mapped_project = project_map.get(fields.get("id", ""))
    if projects is not None and mapped_project is not None and mapped_project not in projects:
        raise RuleError(f"project map conflicts with scope.projects for {fields.get('id', '(unknown rule)')}")
    if mapped_project is not None and mapped_project != project:
        return False, fields
    if projects is not None and project not in projects:
        return False, fields
    dimensions = (("languages", language), ("paths", source_path), ("tasks", task))
    for name, actual in dimensions:
        values = scope.get(name)
        if values is None:
            continue
        if actual is None:
            return False, fields
        if not any(path_glob_matches(actual, pattern) for pattern in values):
            return False, fields
    return True, fields


def path_glob_matches(path: str, pattern: str) -> bool:
    """Match `*` within one path component and `**` across components."""
    expression = ""
    index = 0
    while index < len(pattern):
        character = pattern[index]
        if character == "*":
            if index + 1 < len(pattern) and pattern[index + 1] == "*":
                index += 2
                if index < len(pattern) and pattern[index] == "/":
                    expression += "(?:.*/)?"
                    index += 1
                    continue
                expression += ".*"
                continue
            expression += "[^/]*"
        elif character == "?":
            expression += "[^/]"
        else:
            expression += re.escape(character)
        index += 1
    return re.fullmatch(expression, path) is not None


def select_rules(
    vault: Path,
    project: str,
    language: str | None,
    source_path: str | None,
    task: str | None,
    project_map: dict[str, str],
    limit: int = MAX_RESULTS,
) -> list[dict[str, str]]:
    rules: list[dict[str, str]] = []
    if vault.is_symlink():
        raise RuleError("vault root must not be a symlink")
    paths: list[Path] = []
    visited = 0
    for visibility in ("public", "internal", "private"):
        base = vault / visibility / "rules"
        if base.is_symlink():
            raise RuleError(f"vault rules directory is a symlink: {visibility}/rules")
        if not base.is_dir():
            continue
        for path in base.rglob("*"):
            visited += 1
            if visited > MAX_RULE_TREE_ENTRIES:
                raise RuleError(f"rules tree exceeds the {MAX_RULE_TREE_ENTRIES}-entry scan limit")
            if path.is_symlink():
                raise RuleError(f"refusing to read a symlinked vault entry: {path.relative_to(vault)}")
            if not path.is_file() or path.suffix != ".md":
                continue
            if not path.resolve(strict=True).is_relative_to(vault.resolve(strict=True)):
                raise RuleError(f"vault entry resolves outside the selected vault: {path.relative_to(vault)}")
            paths.append(path)
    for path in sorted(paths):
        matches, fields = rule_matches(path, project, language, source_path, task, project_map)
        if matches:
            entry_path = path.relative_to(vault).as_posix()
            if len(entry_path.encode("utf-8")) > 1024:
                raise RuleError("rule path exceeds the 1024-byte limit")
            rules.append({"id": fields["id"], "path": entry_path, "summary": fields["summary"]})
            if len(rules) > limit:
                break
    return rules[:limit]


def public_catalog(vault: Path, project_map: dict[str, str]) -> list[dict[str, object]]:
    """Capture validated public rule metadata for later scoped selection."""
    base = vault / "public" / "rules"
    if base.is_symlink():
        raise RuleError("vault rules directory is a symlink")
    if not base.is_dir():
        return []
    paths = []
    for path in base.rglob("*"):
        paths.append(path)
        if len(paths) > MAX_RULE_TREE_ENTRIES:
            raise RuleError("public rules tree exceeds its entry limit")
        if path.is_symlink():
            raise RuleError("refusing to read a symlinked public rule")
    catalog = []
    source_bytes = 0
    for path in sorted(paths):
        if not path.is_file() or path.suffix != ".md":
            continue
        if not path.resolve(strict=True).is_relative_to(vault.resolve(strict=True)):
            raise RuleError("public rule resolves outside the selected vault")
        with path.open("rb") as source:
            raw = source.read(min(2_000_000, MAX_CATALOG_SOURCE_BYTES - source_bytes) + 1)
        if len(raw) > 2_000_000:
            raise RuleError("public rule exceeds the source byte limit")
        source_bytes += len(raw)
        if source_bytes > MAX_CATALOG_SOURCE_BYTES:
            raise RuleError("public rule catalog exceeds its aggregate source byte limit")
        _, fields = rule_matches(path, "catalog-validation", None, None, None, project_map, raw)
        entry_path = path.relative_to(vault).as_posix()
        if len(entry_path.encode("utf-8")) > 1024:
            raise RuleError("rule path exceeds the 1024-byte limit")
        active = fields.get("type") == "rule" and fields.get("lifecycle") == "active"
        record = {"path": entry_path, "source": base64.b64encode(raw).decode("ascii"), "active": active}
        if active:
            _, header = frontmatter(path, raw)
            record.update({"id": fields["id"], "summary": fields["summary"],
                           "scope": parse_scope(header), "mapped_project": project_map.get(fields["id"])})
        catalog.append(record)
        if len(catalog) > 512:
            raise RuleError("public rule catalog exceeds its 512-entry verification limit")
    return catalog


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--vault-root", type=Path, required=True, help="root containing public/, internal/, and private/")
    parser.add_argument("--project", help="explicit project slug; never inferred from a path")
    parser.add_argument("--catalog", action="store_true", help="capture active public rule scopes for a bound session")
    parser.add_argument(
        "--project-map",
        type=Path,
        default=Path(__file__).with_name("rule-projects.json"),
        help="trusted rule-ID to project map for legacy entries (default: build/rule-projects.json)",
    )
    parser.add_argument("--language", help="language for the current task")
    parser.add_argument("--path", dest="source_path", help="project-relative source path")
    parser.add_argument("--task", help="task type or tag")
    parser.add_argument("--limit", type=int, default=MAX_RESULTS, help="maximum matching summaries (1-51)")
    arguments = parser.parse_args()
    if not 1 <= arguments.limit <= MAX_RESULTS + 1:
        parser.error("--limit must be between 1 and 51")
    if not arguments.catalog and (arguments.project is None or not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", arguments.project)):
        parser.error("--project must be a lowercase hyphen-separated slug")
    if arguments.vault_root.is_symlink():
        parser.error("--vault-root must not be a symlink")
    if arguments.source_path is not None and (
        Path(arguments.source_path).is_absolute()
        or "\\" in arguments.source_path
        or ".." in Path(arguments.source_path).parts
    ):
        parser.error("--path must be a project-relative POSIX path without '..'")
    vault = arguments.vault_root.resolve()
    if not vault.is_dir():
        parser.error("--vault-root must name an existing directory")
    try:
        if arguments.project_map.is_symlink():
            raise RuleError("project map must not be a symlink")
        project_map = json.loads(arguments.project_map.read_text(encoding="utf-8"))
        if not isinstance(project_map, dict) or any(
            not isinstance(rule_id, str)
            or not re.fullmatch(r"rule-[a-z0-9-]+", rule_id)
            or not isinstance(project_slug, str)
            or not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", project_slug)
            for rule_id, project_slug in project_map.items()
        ):
            raise RuleError("project map must map rule IDs to lowercase project slugs")
        if arguments.catalog:
            rules = public_catalog(vault, project_map)
        else:
            rules = select_rules(
                vault,
                arguments.project,
                arguments.language,
                arguments.source_path,
                arguments.task,
                project_map,
                arguments.limit,
            )
    except (OSError, UnicodeError, json.JSONDecodeError) as error:
        print(f"select-rules: cannot read project map: {error}", file=sys.stderr)
        return 1
    except RuleError as error:
        print(f"select-rules: {error}", file=sys.stderr)
        return 1
    json.dump(rules, sys.stdout, ensure_ascii=False, indent=2)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
