#!/usr/bin/env python3
"""Select bounded summaries for active public skills from a vault snapshot."""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path


MAX_TREE_ENTRIES = 2_048
MAX_FRONTMATTER_BYTES = 65_536
MAX_RESULTS = 50
MAX_DESCRIPTION_BYTES = 512
MAX_ID_BYTES = 256
MAX_PATH_BYTES = 1_024
SKILL_LIST_FIELDS = {"tools", "agents", "secrets"}
SECRET_PATTERNS = (
    re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----"),
    re.compile(r"gh[pousr]_[A-Za-z0-9_]{20,}"),
    re.compile(r"glpat-[A-Za-z0-9_-]{20,}"),
)


class SkillError(Exception):
    """A public skill cannot be safely included in selection results."""


def scalar(value: str) -> str:
    value = value.strip()
    if len(value) >= 2 and value[0] == value[-1] and value[0] in "\"'":
        return value[1:-1]
    return value


def yaml_string(value: str) -> str:
    value = value.strip()
    if len(value) >= 2 and value[0] == value[-1] and value[0] in "\"'":
        if value[0] == '"':
            index = 1
            while index < len(value) - 1:
                if value[index] == "\\":
                    index += 1
                    if index >= len(value) - 1:
                        raise SkillError("skill list contains an invalid double-quoted string")
                    escape = value[index]
                    if escape in '0abtnvfre "/\\N_LP':
                        index += 1
                    elif escape in "xuU":
                        digits = {"x": 2, "u": 4, "U": 8}[escape]
                        end = index + digits + 1
                        if end >= len(value) or not re.fullmatch(r"[0-9A-Fa-f]+", value[index + 1 : end]):
                            raise SkillError("skill list contains an invalid double-quoted string")
                        index = end
                    else:
                        raise SkillError("skill list contains an invalid double-quoted string")
                    continue
                if value[index] == '"':
                    raise SkillError("skill list contains an invalid double-quoted string")
                index += 1
            # The validator checks YAML quoting and escapes lexically; list
            # members are not emitted, so decoding YAML-only escapes is needless.
            return value[1:-1]
        inner = value[1:-1]
        index = 0
        while index < len(inner):
            if inner[index] == "'":
                if index + 1 >= len(inner) or inner[index + 1] != "'":
                    raise SkillError("skill list contains an invalid single-quoted string")
                index += 2
            else:
                index += 1
        return inner.replace("''", "'")
    if not re.fullmatch(r"[A-Za-z0-9_.*?/!+@-]+", value):
        raise SkillError("skill list contains an unsupported unquoted value")
    lower = value.lower()
    if lower in {"null", "true", "false", "yes", "no", "on", "off", "y", "n", "~"}:
        raise SkillError("skill list values that YAML reads as non-strings must be quoted")
    if (
        re.fullmatch(r"[-+]?[0-9][0-9_]*", lower)
        or re.fullmatch(r"[-+]?0[b][01_]+", lower)
        or re.fullmatch(r"[-+]?0[o][0-7_]+", lower)
        or re.fullmatch(r"[-+]?0[x][0-9a-f_]+", lower)
        or re.fullmatch(r"[-+]?([0-9][0-9_]*\.[0-9_]*|\.[0-9][0-9_]*)([eE][-+]?[0-9]+)?", value)
        or re.fullmatch(r"[-+]?[0-9][0-9_]*[eE][-+]?[0-9]+", value)
        or re.fullmatch(r"[-+]?\.(inf|nan)", lower)
    ):
        raise SkillError("skill list values that YAML reads as non-strings must be quoted")
    return value


def split_list(value: str) -> list[str]:
    value = value.strip()
    if not (value.startswith("[") and value.endswith("]")):
        raise SkillError("skill tools, agents, and secrets must be string lists")
    inner = value[1:-1].strip()
    if not inner:
        return []
    items: list[str] = []
    start = 0
    quote: str | None = None
    index = 0
    while index < len(inner):
        character = inner[index]
        if quote == '"' and character == "\\":
            index += 1
        elif quote == "'" and character == "'" and index + 1 < len(inner) and inner[index + 1] == "'":
            index += 1
        elif character in "\"'":
            if quote == character:
                quote = None
            elif quote is None:
                quote = character
        elif character == "," and quote is None:
            items.append(yaml_string(inner[start:index]))
            start = index + 1
        index += 1
    if quote is not None:
        raise SkillError("skill list contains an unterminated quoted value")
    items.append(yaml_string(inner[start:]))
    if any(item == "" for item in items):
        raise SkillError("skill list entries must not be empty")
    return items


def metadata_string(value: str) -> str:
    value = value.strip()
    if value.startswith(("\"", "'")):
        try:
            return yaml_string(value)
        except SkillError as error:
            raise SkillError("skill title and description must be YAML strings") from error
    lower = value.lower()
    if (
        value.startswith(("[", "{"))
        or lower in {"null", "true", "false", "yes", "no", "on", "off", "y", "n", "~"}
        or re.fullmatch(r"[-+]?[0-9][0-9_]*", lower)
        or re.fullmatch(r"[-+]?0[b][01_]+", lower)
        or re.fullmatch(r"[-+]?0[o][0-7_]+", lower)
        or re.fullmatch(r"[-+]?0[x][0-9a-f_]+", lower)
        or re.fullmatch(r"[-+]?([0-9][0-9_]*\.[0-9_]*|\.[0-9][0-9_]*)([eE][-+]?[0-9]+)?", value)
        or re.fullmatch(r"[-+]?[0-9][0-9_]*[eE][-+]?[0-9]+", value)
        or re.fullmatch(r"[-+]?\.(inf|nan)", lower)
    ):
        raise SkillError("skill title and description must be YAML strings")
    return value


def fields(path: Path) -> tuple[dict[str, str], dict[str, list[str]], dict[str, str]]:
    if path.is_symlink():
        raise SkillError(f"refusing to read a symlinked skill entry: {path}")
    try:
        with path.open("rb") as source_file:
            raw = source_file.read(MAX_FRONTMATTER_BYTES)
    except (OSError, UnicodeError) as error:
        raise SkillError(f"cannot read skill entry: {error}") from error
    if not (raw.startswith(b"---\n") or raw.startswith(b"---\r\n")):
        raise SkillError("skill entry is missing frontmatter")
    closing = re.search(rb"\r?\n---\r?\n", raw)
    if closing is None:
        raise SkillError("skill frontmatter is unterminated")
    try:
        header = raw[: closing.start()].decode("utf-8").splitlines()[1:]
    except UnicodeError as error:
        raise SkillError("skill frontmatter is not valid UTF-8") from error

    result: dict[str, str] = {}
    lists: dict[str, list[str]] = {}
    raw_values: dict[str, str] = {}
    seen: set[str] = set()
    block_list: str | None = None
    list_field: str | None = None
    for line in header:
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if line[0].isspace():
            if block_list is not None and re.fullmatch(r"  -[ \t]+[^ \t].*", line):
                item = yaml_string(re.sub(r"^  -[ \t]+", "", line))
                if not item:
                    raise SkillError(f"skill {block_list} list entries must not be empty")
                lists[block_list].append(item)
                continue
            if block_list is not None or list_field is not None:
                field = block_list or list_field
                raise SkillError(f"skill {field} list has an unsupported line")
            continue
        if block_list is not None and not lists[block_list]:
            raise SkillError(f"skill {block_list} block list is empty; use [] for an empty list")
        block_list = None
        list_field = None
        key, separator, value = line.partition(":")
        if not separator or not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_-]*", key):
            raise SkillError("skill frontmatter contains an invalid top-level field")
        if key in seen:
            raise SkillError(f"skill frontmatter contains a duplicate field: {key}")
        seen.add(key)
        value = value.strip()
        if key in SKILL_LIST_FIELDS:
            list_field = key
            if value.startswith("["):
                lists[key] = split_list(value)
            elif not value:
                lists[key] = []
                block_list = key
            else:
                raise SkillError(f"skill {key} must be a string list")
        else:
            result[key] = metadata_string(value) if key in {"title", "description"} else scalar(value)
            raw_values[key] = value
    if block_list is not None and not lists[block_list]:
        raise SkillError(f"skill {block_list} block list is empty; use [] for an empty list")
    return result, lists, raw_values


def validate_active_skill(
    path: Path,
    metadata: dict[str, str],
    lists: dict[str, list[str]],
    raw_values: dict[str, str],
    vault: Path,
) -> dict[str, str] | None:
    if metadata.get("type") != "skill":
        raise SkillError(f"entry under public/skills is not a skill: {path.relative_to(vault)}")
    if metadata.get("visibility") != "public":
        raise SkillError(f"skill visibility does not match public/skills placement: {path.relative_to(vault)}")
    if metadata.get("status") not in {"draft", "active", "deprecated"}:
        raise SkillError(f"skill has an invalid status: {path.relative_to(vault)}")
    if metadata.get("lifecycle") not in {"draft", "active", "superseded", "expired"}:
        raise SkillError(f"skill has an invalid lifecycle: {path.relative_to(vault)}")
    if any(name not in lists for name in SKILL_LIST_FIELDS):
        raise SkillError(f"skill requires tools, agents, and secrets string lists: {path.relative_to(vault)}")
    if metadata.get("status") != "active" or metadata.get("lifecycle") != "active":
        return None
    skill_id = metadata.get("id", "")
    title = metadata.get("title", "")
    description = metadata.get("description", "")
    version = metadata.get("version", "")
    if not re.fullmatch(r"skill-[a-z0-9]+(?:-[a-z0-9]+)*", skill_id) or len(skill_id.encode("utf-8")) > MAX_ID_BYTES:
        raise SkillError("active skill has an invalid or oversized ID")
    if (
        not title
        or title.startswith((">", "|"))
        or len(title.encode("utf-8")) > MAX_DESCRIPTION_BYTES
        or "\n" in title
        or "\r" in title
    ):
        raise SkillError(f"active skill {skill_id} has an invalid title")
    if (
        not description
        or description.startswith((">", "|"))
        or len(description.encode("utf-8")) > MAX_DESCRIPTION_BYTES
        or "\n" in description
        or "\r" in description
    ):
        raise SkillError(f"active skill {skill_id} has an invalid description")
    if not re.fullmatch(r"[1-9][0-9]*", version):
        raise SkillError(f"active skill {skill_id} has an invalid version")
    for name in ("title", "description"):
        value = metadata.get(name, "")
        raw = raw_values.get(name, "")
        if not value or raw.startswith(("|", ">")):
            raise SkillError(f"active skill {skill_id} has an invalid {name}")
    if any(pattern.search(value) for pattern in SECRET_PATTERNS for value in (title, description)):
        raise SkillError(f"active skill {skill_id} summary contains a disallowed secret-like value")
    entry_path = path.relative_to(vault).as_posix()
    if "\\" in entry_path:
        raise SkillError(f"active skill {skill_id} path is not a POSIX path")
    if len(entry_path.encode("utf-8")) > MAX_PATH_BYTES:
        raise SkillError(f"active skill {skill_id} path exceeds the 1024-byte limit")
    return {"id": skill_id, "title": title, "description": description, "version": version, "path": entry_path}


def select_skills(vault_root: Path) -> list[dict[str, str]]:
    """Return active public skill summaries only, failing closed on malformed entries."""
    if vault_root.is_symlink():
        raise SkillError("vault root must not be a symlink")
    vault = vault_root.resolve(strict=True)
    if not vault.is_dir():
        raise SkillError("vault root must name an existing directory")
    public = vault / "public"
    public_skills = vault / "public/skills"
    if public.is_symlink() or public_skills.is_symlink():
        raise SkillError("public skills path must not contain symlinks")
    if public.exists() and not public.is_dir():
        raise SkillError("public path must be a directory")
    if not public_skills.exists():
        return []
    if not public_skills.is_dir():
        raise SkillError("public skills path must be a directory")

    paths: list[Path] = []
    visited = 0
    # Bundles remain valid vault entries, but this selector serves only the
    # legacy standalone format until the manifest resource API is available.
    for path in public_skills.iterdir():
        visited += 1
        if visited > MAX_TREE_ENTRIES:
            raise SkillError(f"public skills tree exceeds the {MAX_TREE_ENTRIES}-entry scan limit")
        if path.is_symlink():
            raise SkillError(f"refusing to read a symlinked public skill path: {path.relative_to(vault)}")
        if path.is_dir():
            continue
        if not path.is_file() or path.suffix != ".md":
            continue
        if not path.resolve(strict=True).is_relative_to(vault):
            raise SkillError(f"public skill resolves outside the selected vault: {path.relative_to(vault)}")
        paths.append(path)

    results: list[dict[str, str]] = []
    for path in sorted(paths):
        metadata, lists, raw_values = fields(path)
        selected = validate_active_skill(path, metadata, lists, raw_values, vault)
        if selected is None:
            continue
        results.append(selected)
        if len(results) > MAX_RESULTS:
            raise SkillError("more than 50 active public skills match; no partial list was returned")
    return results


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--vault-root", type=Path, required=True, help="root containing visibility directories")
    arguments = parser.parse_args()
    try:
        selected = select_skills(arguments.vault_root)
    except (OSError, UnicodeError, SkillError) as error:
        print(f"select-skills: {error}", file=sys.stderr)
        return 1
    json.dump(selected, sys.stdout, ensure_ascii=False, indent=2)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
