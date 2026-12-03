#!/usr/bin/env python3
"""Select active rule entry paths for an explicit project and task context."""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path


SCOPE_KEYS = {"languages", "paths", "tasks", "projects"}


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
    items: list[str] = []
    start = 0
    quote: str | None = None
    for index, character in enumerate(contents):
        if character in "\"'":
            if quote == character:
                quote = None
            elif quote is None:
                quote = character
        elif character == "," and quote is None:
            items.append(scalar(contents[start:index]))
            start = index + 1
    items.append(scalar(contents[start:]))
    if any(not item for item in items):
        raise RuleError("scope values cannot contain empty items")
    raw_items = split_fields(contents)
    for raw in raw_items:
        raw = raw.strip()
        if raw.startswith(("\"", "'")):
            if len(raw) < 2 or raw[-1] != raw[0] or any(character in raw[1:-1] for character in "[]{}"):
                raise RuleError("scope contains an unsupported quoted scalar")
        elif not re.fullmatch(r"[A-Za-z0-9_.*?/!+@-]+", raw):
            raise RuleError("scope contains an unsupported scalar")
    return items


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
    while index < len(lines) and lines[index].startswith("  "):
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
                values.append(string_list(f"[{lines[index][6:]}]")[0])
                index += 1
            if any(not item for item in values):
                raise RuleError("scope values cannot contain empty items")
            if key == "projects" and any(not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", item) for item in values):
                raise RuleError("scope.projects must contain lowercase project slugs")
            scope[key] = values
            continue
        index += 1
    return scope


def frontmatter(path: Path) -> tuple[dict[str, str], list[str]]:
    try:
        if path.is_symlink():
            raise RuleError("refusing to read a symlinked rule entry")
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeError) as error:
        raise RuleError(f"cannot read rule: {error}") from error
    if not text.startswith("---\n"):
        raise RuleError("entry is missing frontmatter")
    lines = text.splitlines()
    try:
        closing = lines.index("---", 1)
    except ValueError as error:
        raise RuleError("entry has unterminated frontmatter") from error
    if closing == 1:
        raise RuleError("entry has unterminated frontmatter")
    header = lines[1:closing]
    fields: dict[str, str] = {}
    for line in header:
        if not line or line[0].isspace():
            continue
        key, delimiter, value = line.partition(":")
        if delimiter:
            fields[key] = scalar(value)
    return fields, header


def rule_matches(
    path: Path,
    project: str,
    language: str | None,
    source_path: str | None,
    task: str | None,
    project_map: dict[str, str],
) -> tuple[bool, dict[str, str]]:
    fields, lines = frontmatter(path)
    if fields.get("type") != "rule" or fields.get("lifecycle") != "active":
        return False, fields
    scope = parse_scope(lines)
    projects = scope.get("projects")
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
) -> list[dict[str, str]]:
    rules: list[dict[str, str]] = []
    if vault.is_symlink():
        raise RuleError("vault root must not be a symlink")
    paths: list[Path] = []
    for visibility in ("public", "internal", "private"):
        base = vault / visibility / "rules"
        if base.is_symlink():
            raise RuleError(f"vault rules directory is a symlink: {visibility}/rules")
        if not base.is_dir():
            continue
        for path in base.rglob("*"):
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
            rules.append({"id": fields.get("id", ""), "path": path.relative_to(vault).as_posix(), "summary": fields.get("summary", "")})
    return rules


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--vault-root", type=Path, required=True, help="root containing public/, internal/, and private/")
    parser.add_argument("--project", required=True, help="explicit project slug; never inferred from a path")
    parser.add_argument(
        "--project-map",
        type=Path,
        default=Path(__file__).with_name("rule-projects.json"),
        help="trusted rule-ID to project map for legacy entries (default: build/rule-projects.json)",
    )
    parser.add_argument("--language", help="language for the current task")
    parser.add_argument("--path", dest="source_path", help="project-relative source path")
    parser.add_argument("--task", help="task type or tag")
    arguments = parser.parse_args()
    if not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", arguments.project):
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
        rules = select_rules(vault, arguments.project, arguments.language, arguments.source_path, arguments.task, project_map)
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
