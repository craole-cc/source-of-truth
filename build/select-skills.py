#!/usr/bin/env python3
"""Select bounded summaries for active public skills from a vault snapshot."""

from __future__ import annotations

import argparse
import base64
import importlib.util
import json
import math
import re
import sys
from pathlib import Path


MAX_TREE_ENTRIES = 2_048
MAX_FRONTMATTER_BYTES = 65_536
MAX_RESULTS = 50
MAX_CATALOG_BYTES = 4_000_000
MAX_CATALOG_SOURCE_BYTES = 3_000_000
MAX_DESCRIPTION_BYTES = 512
MAX_ID_BYTES = 256
MAX_PATH_BYTES = 1_024
SKILL_LIST_FIELDS = {"tools", "agents", "secrets"}
FRONTMATTER_LIST_FIELDS = SKILL_LIST_FIELDS | {"tags"}
SECRET_PATTERNS = (
    re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----"),
    re.compile(r"gh[pousr]_[A-Za-z0-9_]{20,}"),
    re.compile(r"glpat-[A-Za-z0-9_-]{20,}"),
)
AREA_CHOICES = ("skills", "rules", "memory")
DEFAULT_AREA = "skills"
_BUNDLE_SCHEMA_VALIDATOR = None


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


def fields(path: Path, captured: bytes | None = None) -> tuple[dict[str, str], dict[str, list[str]], dict[str, str]]:
    if path.is_symlink():
        raise SkillError(f"refusing to read a symlinked skill entry: {path}")
    try:
        if captured is None:
            with path.open("rb") as source_file:
                raw = source_file.read(MAX_FRONTMATTER_BYTES)
        else:
            raw = captured[:MAX_FRONTMATTER_BYTES]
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
    published_block = False
    published_records: list[dict[str, str]] = []
    published_current: dict[str, str] | None = None
    for line in header:
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if published_block and not line[0].isspace():
            if published_current is not None:
                published_records.append(published_current)
            if not published_records:
                raise SkillError("skill published field must contain at least one publication mapping or []")
            raw_values["published"] = encode_publications(published_records)
            published_block = False
            published_current = None
        if line[0].isspace():
            if published_block:
                item = re.fullmatch(r"  -[ \t]+([A-Za-z_][A-Za-z0-9_-]*):[ \t]*(.*)", line)
                member = re.fullmatch(r"    ([A-Za-z_][A-Za-z0-9_-]*):[ \t]*(.*)", line)
                if item:
                    if published_current is not None:
                        published_records.append(published_current)
                    published_current = {}
                    key, value = item.groups()
                elif member and published_current is not None:
                    key, value = member.groups()
                else:
                    raise SkillError("skill published field has an unsupported mapping line")
                if key not in {"target", "url", "published_at", "source_version"} or key in published_current:
                    raise SkillError("skill published field has an invalid or duplicate mapping key")
                published_current[key] = metadata_string(value)
                continue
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
        if key in FRONTMATTER_LIST_FIELDS:
            list_field = key
            if value.startswith("["):
                lists[key] = split_list(value)
            elif not value:
                lists[key] = []
                block_list = key
            else:
                raise SkillError(f"skill {key} must be a string list")
        elif key == "published":
            if value == "[]":
                raw_values[key] = "[]"
            elif not value:
                published_block = True
                published_current = None
            elif value.startswith("["):
                try:
                    publications = json.loads(value)
                except json.JSONDecodeError as error:
                    raise SkillError("skill published field must be a list of publication mappings") from error
                raw_values[key] = encode_publications(publications)
            else:
                raise SkillError("skill published field must be a list of publication mappings")
        else:
            result[key] = metadata_string(value) if key in {"title", "description"} else scalar(value)
            raw_values[key] = value
    if published_block:
        if published_current is not None:
            published_records.append(published_current)
        if not published_records:
            raise SkillError("skill published field must contain at least one publication mapping or []")
        raw_values["published"] = encode_publications(published_records)
    if block_list is not None and not lists[block_list]:
        raise SkillError(f"skill {block_list} block list is empty; use [] for an empty list")
    return result, lists, raw_values


def validate_active_skill(
    path: Path,
    metadata: dict[str, str],
    lists: dict[str, list[str]],
    raw_values: dict[str, str],
    vault: Path,
    visibility: str,
) -> dict[str, str] | None:
    if metadata.get("type") != "skill":
        raise SkillError(f"entry under {visibility}/skills is not a skill: {path.relative_to(vault)}")
    if metadata.get("visibility") != visibility:
        raise SkillError(f"skill visibility does not match {visibility}/skills placement: {path.relative_to(vault)}")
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


def source_record(metadata: dict[str, str], lists: dict[str, list[str]], raw_values: dict[str, str]) -> dict[str, object]:
    required = (
        "id",
        "type",
        "title",
        "created",
        "modified",
        "author",
        "source_tool",
        "visibility",
        "lifecycle",
        "status",
    )
    if any(not metadata.get(field) for field in required):
        raise SkillError("active skill is missing Source of Truth metadata")
    supported_fields = set(required) | {
        "version",
        "description",
        "tags",
        "tools",
        "agents",
        "secrets",
        "companion",
        "supersedes",
        "superseded_by",
        "expires",
        "confidence",
        "published",
    }
    if set(raw_values) - supported_fields:
        raise SkillError("active skill contains unsupported frontmatter fields for portable metadata")
    try:
        version = int(metadata["version"])
    except (KeyError, ValueError) as error:
        raise SkillError("active skill has an invalid version") from error
    tags = lists.get("tags", [])
    record: dict[str, object] = {
        field: metadata[field] for field in required
    }
    record.update({
        "version": version,
        "tags": tags,
        "tools": lists["tools"],
        "agents": lists["agents"],
        "secrets": lists["secrets"],
    })
    for field in ("companion", "superseded_by", "expires"):
        if field in metadata:
            record[field] = metadata[field]
    if "supersedes" in raw_values:
        record["supersedes"] = split_list(raw_values["supersedes"])
    if "confidence" in metadata:
        try:
            confidence = float(metadata["confidence"])
        except ValueError as error:
            raise SkillError("active skill has an invalid confidence") from error
        if not math.isfinite(confidence) or not 0 <= confidence <= 1:
            raise SkillError("active skill has an invalid confidence")
        record["confidence"] = confidence
    if "published" in raw_values:
        record["published"] = json.loads(raw_values["published"])
    validate_source_record(record)
    return record


def validate_source_record(record: dict[str, object]) -> None:
    global _BUNDLE_SCHEMA_VALIDATOR
    if _BUNDLE_SCHEMA_VALIDATOR is None:
        validator_path = Path(__file__).with_name("validate-skill-bundles.py")
        spec = importlib.util.spec_from_file_location("_sot_skill_bundle_schema", validator_path)
        if spec is None or spec.loader is None:
            raise SkillError("the shared skill schema validator is unavailable")
        validator = importlib.util.module_from_spec(spec)
        sys.modules[spec.name] = validator
        try:
            spec.loader.exec_module(validator)
        except Exception as error:
            sys.modules.pop(spec.name, None)
            raise SkillError("the shared skill schema validator could not be loaded") from error
        _BUNDLE_SCHEMA_VALIDATOR = validator
    entry_id = record.get("id")
    if not isinstance(entry_id, str) or not entry_id.startswith("skill-"):
        raise SkillError("active skill metadata does not match the supported SOT schema")
    try:
        _BUNDLE_SCHEMA_VALIDATOR.validate_sot(
            json.dumps(record, ensure_ascii=False, separators=(",", ":")),
            entry_id.removeprefix("skill-"),
            str(record.get("visibility", "")),
        )
    except _BUNDLE_SCHEMA_VALIDATOR.BundleError as error:
        raise SkillError("active skill metadata does not match the supported SOT schema") from error


def encode_publications(value: object) -> str:
    if not isinstance(value, list):
        raise SkillError("skill published field must be a list of publication mappings")
    required = {"target", "url", "published_at", "source_version"}
    for item in value:
        if (
            not isinstance(item, dict)
            or set(item) != required
            or any(not isinstance(member, str) or not member for member in item.values())
        ):
            raise SkillError("skill published field must contain complete string publication mappings")
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True)


def validate_active_rule(
    path: Path,
    metadata: dict[str, str],
    vault: Path,
    visibility: str,
) -> dict[str, str] | None:
    if metadata.get("type") != "rule":
        raise SkillError(f"entry under {visibility}/rules is not a rule: {path.relative_to(vault)}")
    if metadata.get("visibility") != visibility:
        raise SkillError(f"rule visibility does not match {visibility}/rules placement: {path.relative_to(vault)}")
    if metadata.get("lifecycle") not in {"draft", "active", "superseded", "expired"}:
        raise SkillError(f"rule has an invalid lifecycle: {path.relative_to(vault)}")
    if metadata.get("lifecycle") != "active":
        return None
    rule_id = metadata.get("id", "")
    summary = metadata.get("summary", "")
    version = metadata.get("version", "")
    if not re.fullmatch(r"rule-[a-z0-9]+(?:-[a-z0-9]+)*", rule_id) or len(rule_id.encode("utf-8")) > MAX_ID_BYTES:
        raise SkillError("active rule has an invalid or oversized ID")
    if not summary or len(summary.encode("utf-8")) > MAX_DESCRIPTION_BYTES or "\n" in summary or "\r" in summary:
        raise SkillError(f"active rule {rule_id} has an invalid summary")
    if not re.fullmatch(r"[1-9][0-9]*", version):
        raise SkillError(f"active rule {rule_id} has an invalid version")
    entry_path = path.relative_to(vault).as_posix()
    if "\\" in entry_path:
        raise SkillError(f"active rule {rule_id} path is not a POSIX path")
    if len(entry_path.encode("utf-8")) > MAX_PATH_BYTES:
        raise SkillError(f"active rule {rule_id} path exceeds the 1024-byte limit")
    scope = metadata.get("scope", "")
    always = metadata.get("always", "")
    enforced_by = metadata.get("enforced_by", "")
    return {"id": rule_id, "title": summary, "description": summary, "version": version,
            "path": entry_path, "type": "rule", "scope": scope, "always": always, "enforced_by": enforced_by}


def validate_active_memory_entry(
    path: Path,
    metadata: dict[str, str],
    vault: Path,
    visibility: str,
) -> dict[str, str] | None:
    entry_type = metadata.get("type", "")
    if entry_type not in {"fact", "preference", "decision", "project", "person", "procedure"}:
        raise SkillError(f"entry under {visibility}/memory has an unsupported type: {path.relative_to(vault)}")
    if metadata.get("visibility") != visibility:
        raise SkillError(f"memory entry visibility does not match {visibility}/memory placement: {path.relative_to(vault)}")
    entry_id = metadata.get("id", "")
    summary = metadata.get("summary", "")
    version = metadata.get("version", "1")
    if not entry_id or len(entry_id.encode("utf-8")) > MAX_ID_BYTES:
        raise SkillError(f"active memory entry {path.relative_to(vault)} has an invalid or oversized ID")
    if not summary or len(summary.encode("utf-8")) > MAX_DESCRIPTION_BYTES or "\n" in summary or "\r" in summary:
        raise SkillError(f"active memory entry {entry_id} has an invalid summary")
    entry_path = path.relative_to(vault).as_posix()
    if "\\" in entry_path:
        raise SkillError(f"active memory entry {entry_id} path is not a POSIX path")
    if len(entry_path.encode("utf-8")) > MAX_PATH_BYTES:
        raise SkillError(f"active memory entry {entry_id} path exceeds the 1024-byte limit")
    return {"id": entry_id, "title": summary, "description": summary, "version": version,
            "path": entry_path, "type": entry_type}


def select_skills(
    vault_root: Path,
    include_record: bool = False,
    skill_id: str | None = None,
    skill_path: str | None = None,
    *,
    catalog: bool = False,
    visibility: str = "public",
    area: str = DEFAULT_AREA,
    version: str | None = None,
) -> list[dict[str, object]]:
    """Return active standalone entries for one visibility level and area."""
    if visibility not in {"public", "internal", "private"}:
        raise SkillError("skill visibility must be public, internal, or private")
    if area not in AREA_CHOICES:
        raise SkillError(f"area must be one of {', '.join(AREA_CHOICES)}")
    if skill_id is not None and skill_path is not None:
        raise SkillError("skill id and path filters cannot be combined")
    if version is not None and skill_id is None:
        raise SkillError("version requires an exact skill id")
    if skill_id is not None and (
        len(skill_id.encode("utf-8")) > MAX_ID_BYTES
        or not re.fullmatch(r"(?:skill|rule)-[a-z0-9]+(?:-[a-z0-9]+)*", skill_id)
    ):
        raise SkillError("skill id must be a bounded lowercase skill or rule identifier")
    if version is not None and (
        not re.fullmatch(r"[1-9][0-9]*", version)
        or len(version.encode("utf-8")) > MAX_ID_BYTES
    ):
        raise SkillError("version must be a positive integer")
    if skill_id is not None and area is not None:
        if area == "skills" and not skill_id.startswith("skill-"):
            raise SkillError("skill id must start with skill- for area skills")
        if area == "rules" and not skill_id.startswith("rule-"):
            raise SkillError("skill id must start with rule- for area rules")
        if area == "memory" and not any(
            skill_id.startswith(prefix) for prefix in ("fact-", "preference-", "decision-", "project-", "person-", "procedure-")
        ):
            raise SkillError("skill id must start with a memory entry type prefix for area memory")
    if skill_path is not None:
        prefix = f"{visibility}/{area}/"
        name = skill_path.removeprefix(prefix)
        if (
            not skill_path.startswith(prefix)
            or not name.endswith(".md")
            or "/" in name
            or name in {".md", "..md"}
        ):
            raise SkillError(f"skill path must name a standalone {visibility}/{area} entry")
    if vault_root.is_symlink():
        raise SkillError("vault root must not be a symlink")
    vault = vault_root.resolve(strict=True)
    if not vault.is_dir():
        raise SkillError("vault root must name an existing directory")
    visibility_root = vault / visibility
    area_root = vault / visibility / area
    if visibility_root.is_symlink() or area_root.is_symlink():
        raise SkillError(f"{visibility} {area} path must not contain symlinks")
    if visibility_root.exists() and not visibility_root.is_dir():
        raise SkillError(f"{visibility} path must be a directory")
    if not area_root.exists():
        return []
    if not area_root.is_dir():
        raise SkillError(f"{visibility} {area} path must be a directory")

    paths: list[Path] = []
    visited = 0
    for path in area_root.iterdir():
        visited += 1
        if visited > MAX_TREE_ENTRIES:
            raise SkillError(f"{visibility} {area} tree exceeds the {MAX_TREE_ENTRIES}-entry scan limit")
        if path.is_symlink():
            raise SkillError(f"refusing to read a symlinked {visibility} {area} path: {path.relative_to(vault)}")
        if path.is_dir():
            continue
        if not path.is_file() or path.suffix != ".md":
            continue
        if not path.resolve(strict=True).is_relative_to(vault):
            raise SkillError(f"{visibility} {area} entry resolves outside the selected vault: {path.relative_to(vault)}")
        paths.append(path)

    results: list[dict[str, str]] = []
    id_counts: dict[str, int] = {}
    catalog_source_bytes = 0
    for path in sorted(paths):
        raw = None
        if catalog:
            with path.open("rb") as source_file:
                raw = source_file.read(min(2_000_000, MAX_CATALOG_SOURCE_BYTES - catalog_source_bytes) + 1)
            if len(raw) > 2_000_000:
                raise SkillError(f"public {area} entry exceeds the source byte limit")
            catalog_source_bytes += len(raw)
            if catalog_source_bytes > MAX_CATALOG_SOURCE_BYTES:
                raise SkillError(f"public {area} catalog exceeds its aggregate source byte limit")
        metadata, lists, raw_values = fields(path, raw)
        if area == "skills":
            selected = validate_active_skill(path, metadata, lists, raw_values, vault, visibility)
        elif area == "rules":
            selected = validate_active_rule(path, metadata, vault, visibility)
        else:
            selected = validate_active_memory_entry(path, metadata, vault, visibility)
        if selected is None:
            if catalog:
                results.append({"path": path.relative_to(vault).as_posix(), "active": False,
                                "source_bytes": base64.b64encode(raw).decode("ascii")})
            continue
        id_key = (selected["id"], selected["version"]) if version is not None else selected["id"]
        id_counts[id_key] = id_counts.get(id_key, 0) + 1
        if skill_id is not None and selected["id"] != skill_id:
            continue
        if version is not None and selected["version"] != version:
            continue
        if skill_path is not None and selected["path"] != skill_path:
            continue
        if include_record and area == "skills":
            selected["source_record"] = source_record(metadata, lists, raw_values)
        if catalog:
            selected["active"] = True
            selected["source_bytes"] = base64.b64encode(raw).decode("ascii")
        results.append(selected)
        if not catalog and len(results) > MAX_RESULTS:
            raise SkillError(f"more than 50 active {visibility} {area} entries match; no partial list was returned")
    target_id = skill_id if skill_id is not None else (results[0]["id"] if skill_path is not None and results else None)
    target_version = version
    if target_id is not None:
        if target_version is not None:
            key = (target_id, target_version)
        else:
            key = target_id
        if id_counts.get(key, 0) > 1:
            raise SkillError(f"multiple active {visibility} {area} entries have the requested id")
    return results


def catalog_bytes(vault_root: Path) -> bytes:
    """Build a bounded complete catalog for a trusted preparation process."""
    records = select_skills(vault_root, include_record=True, catalog=True)
    encoded = json.dumps(records, ensure_ascii=True, separators=(",", ":")).encode("ascii") + b"\n"
    if len(encoded) > MAX_CATALOG_BYTES:
        raise SkillError("public skill catalog exceeds its byte limit")
    return encoded


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--vault-root", type=Path, required=True, help="root containing visibility directories")
    parser.add_argument("--include-record", action="store_true", help="include the complete skill metadata for broker manifests")
    parser.add_argument("--id", help="exact active standalone skill ID")
    parser.add_argument("--version", help="exact active standalone skill version (requires --id)")
    parser.add_argument("--path", help="exact active standalone skill path")
    parser.add_argument("--visibility", choices=("public", "internal", "private"), default="public")
    parser.add_argument("--area", choices=AREA_CHOICES, default=DEFAULT_AREA, help="vault area subdirectory to select from")
    parser.add_argument("--catalog", action="store_true", help="emit a complete bounded preparation catalog")
    arguments = parser.parse_args()
    try:
        if arguments.catalog:
            if arguments.include_record or arguments.id is not None or arguments.path is not None or arguments.visibility != "public" or arguments.area != DEFAULT_AREA:
                raise SkillError("catalog cannot be combined with selection options")
            sys.stdout.buffer.write(catalog_bytes(arguments.vault_root))
            return 0
        selected = select_skills(
            arguments.vault_root,
            arguments.include_record,
            arguments.id,
            arguments.path,
            visibility=arguments.visibility,
            area=arguments.area,
            version=arguments.version,
        )
    except (OSError, UnicodeError, SkillError) as error:
        print(f"select-skills: {error}", file=sys.stderr)
        return 1
    json.dump(selected, sys.stdout, ensure_ascii=False, indent=2)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
