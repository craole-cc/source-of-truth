#!/usr/bin/env python3
"""Validate skill bundle directories without treating sidecars as vault entries."""

from __future__ import annotations

import json
import os
import re
import stat
import sys
import time
import unicodedata
from datetime import datetime
from pathlib import Path
from urllib.parse import urlsplit


MAX_BUNDLE_FILES = 512
MAX_BUNDLE_BYTES = 16 * 1024 * 1024
MAX_PATH_BYTES = 1_024
MAX_PATH_DEPTH = 16
MAX_SCAN_SECONDS = 5
MAX_FRONTMATTER_BYTES = 65_536
SKILL_NAME = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*\Z")
SKILL_ID = re.compile(r"skill-[a-z0-9]+(?:-[a-z0-9]+)*\Z")
SECRET_PATTERNS = (
    re.compile(rb"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----"),
    re.compile(rb"gh[pousr]_[A-Za-z0-9_]{20,}"),
    re.compile(rb"glpat-[A-Za-z0-9_-]{20,}"),
)
AGENT_FIELDS = {
    "name",
    "description",
    "license",
    "compatibility",
    "allowed-tools",
    "argument-hint",
    "user-invocable",
    "disable-model-invocation",
    "context",
    "metadata",
}
REQUIRED_KEYS = {
    "id",
    "type",
    "title",
    "created",
    "modified",
    "author",
    "source_tool",
    "visibility",
    "lifecycle",
    "tags",
    "version",
    "status",
    "tools",
    "agents",
    "secrets",
}
OPTIONAL_KEYS = {
    "supersedes",
    "superseded_by",
    "expires",
    "confidence",
    "published",
}
DATE = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}\Z")
ENTRY_ID = re.compile(r"[a-z][a-z0-9]*(?:-[a-z0-9]+)*\Z")
URL_SCHEME = re.compile(r"[A-Za-z][A-Za-z0-9+.-]*\Z")
RFC3339 = re.compile(
    r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}"
    r"(?:\.[0-9]+)?(?:Z|[+-][0-9]{2}:[0-9]{2})\Z"
)
IDENTIFIERS = {"cursor", "claude-code", "codex", "hermes", "pi", "manual"}


class BundleError(Exception):
    """A skill bundle fails the supported local schema or path policy."""


def valid_url(value: str) -> bool:
    if any(ord(character) <= 32 or ord(character) == 127 for character in value) or re.search(
        r"%(?![0-9A-Fa-f]{2})", value
    ):
        return False
    try:
        parsed = urlsplit(value)
        if not URL_SCHEME.fullmatch(parsed.scheme):
            return False
        if parsed.scheme.lower() in {"http", "https", "ftp"}:
            if not parsed.netloc or not parsed.hostname:
                return False
            _port = parsed.port
            return True
        return bool(parsed.netloc or parsed.path)
    except ValueError:
        return False


def valid_rfc3339(value: str) -> bool:
    if not RFC3339.fullmatch(value):
        return False
    try:
        normalized = value[:-1] + "+00:00" if value.endswith("Z") else value
        # datetime excludes RFC 3339's optional leap-second value of 60.
        if value[17:19] == "60":
            normalized = normalized[:17] + "59" + normalized[19:]
        parsed = datetime.fromisoformat(normalized)
    except ValueError:
        return False
    return parsed.tzinfo is not None


def scalar(value: str) -> str:
    value = value.strip()
    if value.startswith("'"):
        if len(value) < 2 or not value.endswith("'"):
            raise BundleError("invalid single-quoted frontmatter scalar")
        inner = value[1:-1]
        index = 0
        while index < len(inner):
            if inner[index] == "'":
                if index + 1 == len(inner) or inner[index + 1] != "'":
                    raise BundleError("invalid single-quoted frontmatter scalar")
                index += 2
            else:
                index += 1
        return inner.replace("''", "'")
    if value.startswith('"'):
        try:
            decoded = json.loads(value)
        except json.JSONDecodeError as error:
            raise BundleError("invalid double-quoted frontmatter scalar") from error
        if not isinstance(decoded, str):
            raise BundleError("frontmatter scalar must be a string")
        return decoded
    if not value or value[0] in "[>{}|&*!%@`" or ": " in value or " #" in value:
        raise BundleError("unsupported plain frontmatter scalar")
    if value.lower() in {"null", "true", "false", "yes", "no", "on", "off", "~"}:
        raise BundleError("frontmatter scalar must be a string")
    return value


def parse_frontmatter(data: bytes) -> dict[str, str]:
    if not (data.startswith(b"---\n") or data.startswith(b"---\r\n")):
        raise BundleError("SKILL.md has missing or oversized frontmatter")
    try:
        header = bytearray()
        lines = data.splitlines(keepends=True)
        closed = False
        for line in lines:
            header.extend(line)
            if len(header) > MAX_FRONTMATTER_BYTES:
                raise BundleError("SKILL.md frontmatter exceeds the 65536-byte limit")
            if line.rstrip(b"\r\n") == b"---" and len(header) > len(line):
                closed = True
                break
        if not closed:
            raise BundleError("SKILL.md frontmatter has no closing delimiter")
        text = bytes(header).decode("utf-8")
    except UnicodeDecodeError as error:
        raise BundleError("SKILL.md frontmatter is not UTF-8") from error
    lines = text.splitlines()
    if not lines or lines[0] != "---":
        raise BundleError("SKILL.md has invalid frontmatter")
    fields: dict[str, str] = {}
    metadata_seen = False
    metadata_value: str | None = None
    metadata_closed = False
    closed = False
    for line in lines[1:]:
        if line == "---":
            closed = True
            break
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if line.startswith("  "):
            if not metadata_seen or metadata_closed or not line.startswith("  sot:"):
                raise BundleError("metadata must contain only the SOT string")
            if metadata_value is not None:
                raise BundleError("duplicate metadata.sot field")
            metadata_value = scalar(line[len("  sot:") :])
            metadata_closed = True
            continue
        if line[0].isspace():
            raise BundleError("unsupported frontmatter indentation")
        key, separator, value = line.partition(":")
        if not separator or not re.fullmatch(r"[a-z][a-z0-9-]*", key):
            raise BundleError("invalid frontmatter key")
        if key not in AGENT_FIELDS:
            raise BundleError(f"unsupported Agent Skills frontmatter field: {key}")
        if key in fields or (key == "metadata" and metadata_seen):
            raise BundleError(f"duplicate frontmatter field: {key}")
        if key == "metadata":
            if value.strip():
                raise BundleError("metadata must be a mapping")
            metadata_seen = True
            continue
        fields[key] = scalar(value)
    if not closed:
        raise BundleError("SKILL.md frontmatter has no closing delimiter")
    if not metadata_seen or metadata_value is None:
        raise BundleError("metadata.sot is required")
    fields["metadata.sot"] = metadata_value
    if not fields.get("name") or not fields.get("description"):
        raise BundleError("name and description are required")
    if len(fields["description"].encode("utf-8")) > 1024:
        raise BundleError("description exceeds 1024 UTF-8 bytes")
    if "compatibility" in fields and len(fields["compatibility"].encode("utf-8")) > 500:
        raise BundleError("compatibility exceeds 500 UTF-8 bytes")
    for boolean_field in ("user-invocable", "disable-model-invocation"):
        if boolean_field in fields and fields[boolean_field] not in {"true", "false"}:
            raise BundleError(f"{boolean_field} must be true or false")
    return fields


def reject_duplicate_json_pairs(pairs: list[tuple[str, object]]) -> dict[str, object]:
    result: dict[str, object] = {}
    for key, value in pairs:
        if key in result:
            raise BundleError(f"metadata.sot contains duplicate field: {key}")
        result[key] = value
    return result


def validate_sot(raw: str, name: str, visibility: str) -> dict[str, object]:
    try:
        metadata = json.loads(raw, object_pairs_hook=reject_duplicate_json_pairs)
    except (json.JSONDecodeError, BundleError) as error:
        raise BundleError("metadata.sot must contain valid JSON") from error
    if not isinstance(metadata, dict):
        raise BundleError("metadata.sot must contain a JSON object")
    keys = set(metadata)
    if not REQUIRED_KEYS <= keys or keys - (REQUIRED_KEYS | OPTIONAL_KEYS | {"companion"}):
        raise BundleError("metadata.sot does not match the skill schema fields")
    if any(not isinstance(metadata[key], str) for key in (REQUIRED_KEYS - {"version", "tags", "tools", "agents", "secrets"})):
        raise BundleError("metadata.sot string fields must be strings")
    if metadata["type"] != "skill" or metadata["visibility"] != visibility:
        raise BundleError("metadata.sot type or visibility does not match bundle placement")
    if metadata["id"] != f"skill-{name}" or not SKILL_ID.fullmatch(metadata["id"]):
        raise BundleError("metadata.sot ID must be skill-<name>")
    if not metadata["title"] or len(metadata["title"].encode("utf-8")) > 512:
        raise BundleError("metadata.sot title must be a non-empty string of at most 512 UTF-8 bytes")
    if not DATE.fullmatch(metadata["created"]) or not DATE.fullmatch(metadata["modified"]):
        raise BundleError("metadata.sot dates must use YYYY-MM-DD")
    if metadata["author"] not in IDENTIFIERS or metadata["source_tool"] not in IDENTIFIERS:
        raise BundleError("metadata.sot author and source_tool must be recognized identifiers")
    if metadata["lifecycle"] not in {"draft", "active", "superseded", "expired"}:
        raise BundleError("metadata.sot lifecycle is invalid")
    if metadata["status"] not in {"draft", "active", "deprecated"}:
        raise BundleError("metadata.sot status is invalid")
    if isinstance(metadata["version"], bool) or not isinstance(metadata["version"], int) or metadata["version"] < 1:
        raise BundleError("metadata.sot version must be a positive integer")
    for field in ("tags", "tools", "agents", "secrets"):
        if not isinstance(metadata[field], list) or any(not isinstance(item, str) or not item for item in metadata[field]):
            raise BundleError(f"metadata.sot {field} must be a list of non-empty strings")
    if "supersedes" in metadata and (
        not isinstance(metadata["supersedes"], list)
        or any(not isinstance(item, str) or not ENTRY_ID.fullmatch(item) for item in metadata["supersedes"])
    ):
        raise BundleError("metadata.sot supersedes must contain valid entry IDs")
    if "superseded_by" in metadata and (
        not isinstance(metadata["superseded_by"], str) or not ENTRY_ID.fullmatch(metadata["superseded_by"])
    ):
        raise BundleError("metadata.sot superseded_by must be a valid entry ID")
    if "expires" in metadata and (not isinstance(metadata["expires"], str) or not DATE.fullmatch(metadata["expires"])):
        raise BundleError("metadata.sot expires must use YYYY-MM-DD")
    if "confidence" in metadata and (
        isinstance(metadata["confidence"], bool)
        or not isinstance(metadata["confidence"], (int, float))
        or not 0 <= metadata["confidence"] <= 1
    ):
        raise BundleError("metadata.sot confidence must be a number from 0 to 1")
    if "published" in metadata and (
        not isinstance(metadata["published"], list)
        or any(
            not isinstance(item, dict)
            or set(item) != {"target", "url", "published_at", "source_version"}
            or any(not isinstance(item[key], str) or not item[key] for key in item)
            or not valid_url(item["url"])
            or not valid_rfc3339(item["published_at"])
            or not re.fullmatch(r"[0-9a-f]{40}", item["source_version"])
            for item in metadata["published"]
        )
    ):
        raise BundleError("metadata.sot published must contain complete publication records")
    if "companion" in metadata and (not isinstance(metadata["companion"], str) or not SKILL_ID.fullmatch(metadata["companion"])):
        raise BundleError("metadata.sot companion must be a skill ID")
    return metadata


def safe_component(component: str) -> str:
    try:
        raw = component.encode("utf-8", "strict")
    except UnicodeEncodeError as error:
        raise BundleError("bundle path is not valid UTF-8") from error
    if not component or component in {".", ".."} or "\\" in component or any(
        unicodedata.category(char) in {"Cc", "Cf", "Zl", "Zp"} for char in component
    ):
        raise BundleError("bundle path contains an unsafe component")
    if len(raw) > MAX_PATH_BYTES:
        raise BundleError("bundle path component exceeds the 1024-byte limit")
    decoded = bytearray()
    index = 0
    while index < len(raw):
        if raw[index] == ord("%") and index + 2 < len(raw) and re.fullmatch(rb"[0-9A-Fa-f]{2}", raw[index + 1 : index + 3]):
            decoded.append(int(raw[index + 1 : index + 3], 16))
            index += 3
        else:
            decoded.append(raw[index])
            index += 1
    try:
        decoded_text = decoded.decode("utf-8")
    except UnicodeDecodeError as error:
        raise BundleError("decoded bundle path is not UTF-8") from error
    if decoded_text in {".", ".."} or "/" in decoded_text or "\\" in decoded_text or any(ord(char) < 32 or ord(char) == 127 for char in decoded_text):
        raise BundleError("bundle path contains an encoded separator or dot segment")
    normalized = unicodedata.normalize("NFC", decoded_text)
    if component != normalized:
        raise BundleError("bundle path component is not canonical NFC text without percent escapes")
    return normalized


def open_child(parent_fd: int, name: str, directory: bool) -> int:
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0)
    if directory:
        flags |= getattr(os, "O_DIRECTORY", 0)
    else:
        flags |= getattr(os, "O_NONBLOCK", 0)
    try:
        fd = os.open(name, flags, dir_fd=parent_fd)
    except OSError as error:
        raise BundleError("bundle path changed or cannot be opened without following links") from error
    mode = os.fstat(fd).st_mode
    if (directory and not stat.S_ISDIR(mode)) or (not directory and not stat.S_ISREG(mode)):
        os.close(fd)
        raise BundleError("bundle contains a non-regular file or directory")
    return fd


def read_file(root_fd: int, parts: tuple[str, ...], limit: int) -> bytes:
    current_fd = os.dup(root_fd)
    try:
        for part in parts[:-1]:
            next_fd = open_child(current_fd, part, True)
            os.close(current_fd)
            current_fd = next_fd
        file_fd = open_child(current_fd, parts[-1], False)
        try:
            chunks = []
            remaining = limit + 1
            while remaining > 0:
                chunk = os.read(file_fd, min(remaining, 65_536))
                if not chunk:
                    break
                chunks.append(chunk)
                remaining -= len(chunk)
            return b"".join(chunks)
        finally:
            os.close(file_fd)
    finally:
        os.close(current_fd)


def list_bundle(root_fd: int, start: float) -> tuple[list[tuple[str, tuple[str, ...]]], int]:
    files: list[tuple[str, tuple[str, ...]]] = []
    total_size = 0
    normalized_paths: set[str] = set()

    def walk(directory_fd: int, prefix: tuple[str, ...]) -> None:
        nonlocal total_size
        if time.monotonic() - start > MAX_SCAN_SECONDS:
            raise BundleError("bundle scan exceeded the five-second limit")
        try:
            names = sorted(os.listdir(directory_fd))
        except OSError as error:
            raise BundleError("bundle directory could not be read") from error
        for name in names:
            normalized_component = safe_component(name)
            parts = prefix + (name,)
            if len(parts) > MAX_PATH_DEPTH:
                raise BundleError("bundle path exceeds the 16-component limit")
            relative = "/".join(parts)
            normalized_path = "/".join((*prefix, normalized_component))
            if normalized_path in normalized_paths:
                raise BundleError("bundle contains duplicate normalized paths")
            normalized_paths.add(normalized_path)
            if len(relative.encode("utf-8")) > MAX_PATH_BYTES:
                raise BundleError("bundle path exceeds the 1024-byte limit")
            try:
                info = os.stat(name, dir_fd=directory_fd, follow_symlinks=False)
            except OSError as error:
                raise BundleError("bundle path changed during validation") from error
            if stat.S_ISLNK(info.st_mode):
                raise BundleError("bundle contains a symlink")
            if stat.S_ISDIR(info.st_mode):
                child_fd = open_child(directory_fd, name, True)
                try:
                    walk(child_fd, parts)
                finally:
                    os.close(child_fd)
                continue
            if not stat.S_ISREG(info.st_mode):
                raise BundleError("bundle contains a non-regular file")
            if info.st_size > MAX_BUNDLE_BYTES or total_size + info.st_size > MAX_BUNDLE_BYTES:
                raise BundleError("bundle exceeds the 16 MiB size limit")
            if len(files) >= MAX_BUNDLE_FILES:
                raise BundleError("bundle exceeds the 512-file limit")
            content = read_file(root_fd, parts, MAX_BUNDLE_BYTES - total_size)
            if len(content) != info.st_size:
                raise BundleError("bundle file changed during validation")
            if any(pattern.search(content) for pattern in SECRET_PATTERNS):
                raise BundleError(f"{relative}: possible private key or provider token")
            total_size += len(content)
            files.append((relative, parts))

    walk(root_fd, ())
    return files, total_size


def open_relative_directory(root_fd: int, parts: tuple[str, ...]) -> int:
    current_fd = os.dup(root_fd)
    try:
        for part in parts:
            next_fd = open_child(current_fd, part, True)
            os.close(current_fd)
            current_fd = next_fd
        return current_fd
    except BaseException:
        os.close(current_fd)
        raise


def scan(
    vault: Path,
    visibilities: tuple[str, ...] = ("public", "internal", "private"),
) -> tuple[list[tuple[str, str, str, str, str]], list[str]]:
    start = time.monotonic()
    records: list[tuple[str, str, str, str, str]] = []
    problems: list[str] = []
    existing_names: set[str] = set()
    bundle_candidates: list[tuple[str, Path, str, tuple[str, ...]]] = []

    for visibility in visibilities:
        skills_path = vault / visibility / "skills"
        try:
            skills_info = skills_path.lstat()
        except FileNotFoundError:
            continue
        except OSError:
            problems.append(f"{visibility}/skills: skills directory could not be inspected safely")
            continue
        if stat.S_ISLNK(skills_info.st_mode) or not stat.S_ISDIR(skills_info.st_mode):
            problems.append(f"{visibility}/skills: skills path must be a real directory")
            continue
        try:
            root_fd = os.open(vault, os.O_RDONLY | getattr(os, "O_DIRECTORY", 0) | getattr(os, "O_NOFOLLOW", 0))
            try:
                skills_fd = open_relative_directory(root_fd, (visibility, "skills"))
            finally:
                os.close(root_fd)
        except (OSError, BundleError):
            problems.append(f"{visibility}/skills: skills directory could not be opened safely")
            continue
        try:
            for name in sorted(os.listdir(skills_fd)):
                safe_component(name)
                info = os.stat(name, dir_fd=skills_fd, follow_symlinks=False)
                if name == ".gitkeep" and stat.S_ISREG(info.st_mode) and info.st_size == 0:
                    continue
                if stat.S_ISREG(info.st_mode) and name.endswith(".md"):
                    existing_names.add(name[:-3])
                    continue
                if stat.S_ISLNK(info.st_mode):
                    problems.append(f"{visibility}/skills/{name}: symlink is not allowed")
                    continue
                if not stat.S_ISDIR(info.st_mode):
                    problems.append(f"{visibility}/skills/{name}: expected a skill bundle directory")
                    continue
                relative_root = Path(visibility) / "skills" / name
                bundle_candidates.append((visibility, relative_root, name, (visibility, "skills", name)))
        except (OSError, BundleError):
            problems.append(f"{visibility}/skills: directory contains an unsafe path")
        finally:
            os.close(skills_fd)

    for visibility, relative_root, name, components in bundle_candidates:
        display = relative_root.as_posix()
        if not SKILL_NAME.fullmatch(name) or len(name) > 64 or "--" in name:
            problems.append(f"{display}: bundle directory name is not a valid Agent Skills name")
            continue
        if name in existing_names:
            problems.append(f"{display}: name collides with a standalone skill")
            continue
        root_fd = -1
        try:
            vault_fd = os.open(vault, os.O_RDONLY | getattr(os, "O_DIRECTORY", 0) | getattr(os, "O_NOFOLLOW", 0))
            try:
                root_fd = open_relative_directory(vault_fd, components)
            finally:
                os.close(vault_fd)
            files, _ = list_bundle(root_fd, start)
            if not any(path == "SKILL.md" for path, _ in files):
                raise BundleError("bundle requires one root SKILL.md")
            if sum(1 for path, _ in files if path.endswith("/SKILL.md")):
                raise BundleError("nested SKILL.md files are not supported in this validation slice")
            skill_content = read_file(root_fd, ("SKILL.md",), MAX_BUNDLE_BYTES)
            frontmatter = parse_frontmatter(skill_content)
            if frontmatter["name"] != name:
                raise BundleError("SKILL.md name must match its directory")
            metadata = validate_sot(frontmatter["metadata.sot"], name, visibility)
            standalone_id = f"skill-{name}"
            if metadata.get("companion"):
                companion = str(metadata["companion"])
            else:
                companion = ""
            records.append((standalone_id, "skill", visibility, companion, (vault / relative_root / "SKILL.md").as_posix()))
        except BundleError as error:
            problems.append(f"{display}: {error}")
        except OSError:
            problems.append(f"{display}: bundle could not be read safely")
        finally:
            if root_fd >= 0:
                os.close(root_fd)

    return records, problems


def main() -> int:
    if len(sys.argv) == 3 and sys.argv[1] == "--public-records":
        try:
            vault = Path(sys.argv[2]).resolve(strict=True)
            records, problems = scan(vault, ("public",))
            for problem in problems:
                print(f"{problem}: bundle validation failed", file=sys.stderr)
            if problems:
                return 1
            for entry_id, entry_type, visibility, companion, path in records:
                relative = Path(path).relative_to(vault).as_posix()
                print(f"{entry_id}\t{entry_type}\t{visibility}\t{companion}\t{relative}")
            return 0
        except (OSError, UnicodeError, BundleError, ValueError):
            print("public bundle validation failed", file=sys.stderr)
            return 1
    if len(sys.argv) == 4 and sys.argv[1] == "--owner-records":
        visibility = sys.argv[2]
        if visibility not in {"internal", "private"}:
            print("owner bundle visibility must be internal or private", file=sys.stderr)
            return 2
        try:
            vault = Path(sys.argv[3]).resolve(strict=True)
            records, problems = scan(vault, (visibility,))
            for problem in problems:
                print(f"{problem}: bundle validation failed", file=sys.stderr)
            if problems:
                return 1
            for entry_id, entry_type, record_visibility, companion, path in records:
                relative = Path(path).relative_to(vault).as_posix()
                print(f"{entry_id}\t{entry_type}\t{record_visibility}\t{companion}\t{relative}")
            return 0
        except (OSError, UnicodeError, BundleError, ValueError):
            print("owner bundle validation failed", file=sys.stderr)
            return 1
    if len(sys.argv) != 3:
        print(
            "Usage: validate-skill-bundles.py [--public-records | --owner-records internal|private] VAULT_ROOT"
            " [BUNDLE_RECORDS]",
            file=sys.stderr,
        )
        return 2
    vault = Path(sys.argv[1]).resolve(strict=True)
    output = Path(sys.argv[2])
    try:
        records, problems = scan(vault)
        with output.open("w", encoding="utf-8") as result:
            for entry_id, entry_type, visibility, companion, path in records:
                result.write(f"{entry_id}\t{entry_type}\t{visibility}\t{companion}\t{path}\n")
        for problem in problems:
            print(f"{problem}: bundle validation failed")
        return 0
    except (OSError, UnicodeError, BundleError) as error:
        print(f"skill bundle validation failed: {error}")
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
