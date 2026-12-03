#!/usr/bin/env python3
"""Bound the UTF-8 source size of always-on rules."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path


DEFAULT_BUDGET = 2048
VISIBILITIES = {"public", "internal", "private"}


def always_value(path: Path) -> bool:
    """Read the canonical YAML boolean from a rule's frontmatter."""
    try:
        lines = path.read_text(encoding="utf-8").splitlines()
    except (OSError, UnicodeError) as error:
        raise ValueError(f"cannot read UTF-8 rule source: {error}") from error

    if not lines or lines[0].strip() != "---":
        raise ValueError("missing YAML frontmatter opener")
    try:
        end = lines.index("---", 1)
    except ValueError as error:
        raise ValueError("missing YAML frontmatter closer") from error

    values = [line.partition(":")[2].strip() for line in lines[1:end] if line.startswith("always:")]
    if not values:
        return False
    if len(values) != 1 or values[0] not in {"true", "false"}:
        raise ValueError("frontmatter `always` must be one canonical `true` or `false` value")
    return values[0] == "true"


def rule_files(library: Path) -> list[Path]:
    return sorted(
        path
        for path in library.rglob("*.md")
        if len(path.relative_to(library).parts) >= 3
        and path.relative_to(library).parts[0] in VISIBILITIES
        and path.relative_to(library).parts[1] == "rules"
    )


def run(library: Path, budget: int) -> int:
    always_rules: list[tuple[Path, int]] = []
    for path in rule_files(library):
        try:
            if always_value(path):
                always_rules.append((path, len(path.read_bytes())))
        except (OSError, ValueError) as error:
            print(f"{path}: {error}", file=sys.stderr)
            return 1

    used = sum(size for _, size in always_rules)
    if used > budget:
        details = ", ".join(f"{path}: {size} bytes" for path, size in always_rules)
        print(
            f"always-on rules use {used} UTF-8 source bytes; maximum is {budget}. {details}",
            file=sys.stderr,
        )
        return 1

    print(
        f"always-on rules: {used}/{budget} UTF-8 source bytes"
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--library",
        type=Path,
        default=Path(__file__).resolve().parent.parent / "library",
        help="vault library root (default: repository library/)",
    )
    parser.add_argument(
        "--max-bytes",
        type=int,
        default=DEFAULT_BUDGET,
        help=f"maximum combined UTF-8 source bytes (default: {DEFAULT_BUDGET})",
    )
    args = parser.parse_args()
    if args.max_bytes < 1:
        parser.error("--max-bytes must be positive")
    if not args.library.is_dir():
        parser.error(f"library root is not a directory: {args.library}")
    return run(args.library, args.max_bytes)


if __name__ == "__main__":
    raise SystemExit(main())
