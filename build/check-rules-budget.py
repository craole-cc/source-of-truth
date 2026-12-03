#!/usr/bin/env python3
"""Bound the source size and o200k_base token count of always-on rules."""

from __future__ import annotations

import argparse
import hashlib
import os
import sys
from pathlib import Path


DEFAULT_BUDGET = 2048
DEFAULT_TOKEN_BUDGET = 512
TOKENIZER_URL = "https://openaipublic.blob.core.windows.net/encodings/o200k_base.tiktoken"
TOKENIZER_SHA256 = "446a9538cb6c348e3516120d7c08b09f57c36495e2acfffe59a5bf8b0cfb1a2d"
TOKENIZER_CACHE_KEY = hashlib.sha1(TOKENIZER_URL.encode("utf-8")).hexdigest()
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


def tokenizer_encoding():
    """Load only the pinned local o200k_base vocabulary; never download it here."""
    cache_dir = os.environ.get("TIKTOKEN_CACHE_DIR")
    if not cache_dir:
        raise ValueError("TIKTOKEN_CACHE_DIR is unset; use the pinned Source of Truth development environment")
    try:
        cache_root = Path(cache_dir).resolve(strict=True)
    except OSError as error:
        raise ValueError(f"cannot resolve the pinned o200k_base tokenizer cache: {error}") from error
    if not cache_root.is_dir() or not str(cache_root).startswith("/nix/store/"):
        raise ValueError("the o200k_base tokenizer cache must resolve to an immutable Nix store directory")
    tokenizer_path = cache_root / TOKENIZER_CACHE_KEY
    try:
        resolved_tokenizer_path = tokenizer_path.resolve(strict=True)
        if not str(resolved_tokenizer_path).startswith("/nix/store/"):
            raise ValueError("the o200k_base tokenizer data must resolve into the immutable Nix store")
        digest = hashlib.sha256(resolved_tokenizer_path.read_bytes()).hexdigest()
    except OSError as error:
        raise ValueError(f"cannot read the pinned o200k_base tokenizer cache: {error}") from error
    if digest != TOKENIZER_SHA256:
        raise ValueError("the cached o200k_base tokenizer does not match its pinned SHA-256")

    try:
        import tiktoken

        return tiktoken.get_encoding("o200k_base")
    except Exception as error:
        raise ValueError(f"cannot load tiktoken o200k_base: {error}") from error


def run(library: Path, budget: int, token_budget: int) -> int:
    try:
        encoding = tokenizer_encoding()
    except ValueError as error:
        print(f"rule token budget unavailable: {error}", file=sys.stderr)
        return 1

    always_rules: list[tuple[Path, int, int]] = []
    for path in rule_files(library):
        try:
            if always_value(path):
                source = path.read_bytes()
                token_count = len(encoding.encode(source.decode("utf-8"), disallowed_special=()))
                always_rules.append((path, len(source), token_count))
        except (OSError, ValueError) as error:
            print(f"{path}: {error}", file=sys.stderr)
            return 1

    used_bytes = sum(size for _, size, _ in always_rules)
    if used_bytes > budget:
        details = ", ".join(f"{path}: {size} bytes" for path, size, _ in always_rules)
        print(
            f"always-on rules use {used_bytes} UTF-8 source bytes; maximum is {budget}. {details}",
            file=sys.stderr,
        )
        return 1

    used_tokens = sum(count for _, _, count in always_rules)
    if used_tokens > token_budget:
        details = ", ".join(f"{path}: {count} tokens" for path, _, count in always_rules)
        print(f"always-on rules use {used_tokens} o200k_base tokens; maximum is {token_budget}. {details}", file=sys.stderr)
        return 1

    print(f"always-on rules: {used_bytes}/{budget} UTF-8 source bytes; {used_tokens}/{token_budget} o200k_base tokens")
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
    parser.add_argument(
        "--max-tokens",
        type=int,
        default=DEFAULT_TOKEN_BUDGET,
        help=f"maximum combined o200k_base tokens (default: {DEFAULT_TOKEN_BUDGET})",
    )
    args = parser.parse_args()
    if args.max_bytes < 1:
        parser.error("--max-bytes must be positive")
    if args.max_tokens < 1:
        parser.error("--max-tokens must be positive")
    if not args.library.is_dir():
        parser.error(f"library root is not a directory: {args.library}")
    return run(args.library, args.max_bytes, args.max_tokens)


if __name__ == "__main__":
    raise SystemExit(main())
