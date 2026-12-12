#!/usr/bin/env python3
"""Check crate-root prelude forwarding and nested public re-export aliases.

This inspects rustdoc JSON to check prelude forwarding, function alias naming,
and crate-root prelude imports in code-bearing files. It does not verify
semantic types or whether an exception reason is valid.
Import exceptions are opt-in and require a source path plus a reason. For
example, allow `src/error/core.rs` only when the root prelude would create a
real dependency cycle or require widening private visibility there.
Procedural-macro targets have no ordinary public module prelude; their
implementation imports are still checked against crate or ancestor preludes.
"""

import json
import re
import sys
from pathlib import Path


CODE_ITEM_KINDS = {
    "constant",
    "enum",
    "function",
    "macro",
    "proc_macro",
    "proc_macro_attribute",
    "proc_macro_derive",
    "static",
    "struct",
    "trait",
    "trait_alias",
    "type_alias",
    "union",
}
ENTRYPOINT_FILES = {"lib.rs", "main.rs", "mod.rs"}
PROC_MACRO_KINDS = {"proc_macro", "proc_macro_attribute", "proc_macro_derive"}


def item(index: dict, item_id: int | str) -> dict:
    return index[str(item_id)]


def module_named(index: dict, module: dict, name: str) -> list[dict]:
    return [
        item(index, item_id)
        for item_id in module["inner"]["module"]["items"]
        if item(index, item_id).get("name") == name
        and "module" in item(index, item_id).get("inner", {})
    ]


def is_proc_macro(index: dict, root: dict) -> bool:
    return any(
        PROC_MACRO_KINDS.intersection(item(index, item_id).get("inner", {}))
        for item_id in root["inner"]["module"]["items"]
    )


def is_internal_prelude_glob(use: dict) -> bool:
    source = use.get("source", "")
    if not use.get("is_glob"):
        return False
    if source in {"__internal::prelude", "crate::__internal::prelude", "self::__internal::prelude"}:
        return True
    segments = source.split("::")
    return bool(segments) and all(segment == "super" for segment in segments[:-2]) and segments[-2:] == [
        "__internal",
        "prelude",
    ]


def first_grouped_use_contains(path: Path, line: int) -> bool:
    """Accept a prelude nested in the file's first grouped `use { ... }` statement."""
    try:
        source_lines = path.read_text().splitlines()
    except OSError:
        return False

    start = None
    for number, source_line in enumerate(source_lines, 1):
        content = source_line.partition("//")[0].strip()
        if not content:
            continue
        if content.startswith("#!["):
            continue
        start = number
        if not re.match(r"use\s*\{", content):
            return False
        break
    if start is None or line < start:
        return False

    for number in range(start + 1, min(line, len(source_lines)) + 1):
        content = source_lines[number - 1].partition("//")[0]
        if ";" in content:
            return False
    return True


def check_proc_macro_root_imports(document: dict, root: dict) -> list[str]:
    """Check private root imports in proc-macro lib.rs against its own prelude."""
    index = document["index"]
    root_crate_id = root["crate_id"]
    root_file = (root.get("span") or {}).get("filename")
    if not root_file:
        return ["proc-macro crate root has no source span"]

    errors = []
    for record in index.values():
        if record.get("crate_id") != root_crate_id or record.get("visibility") != "crate":
            continue
        span = record.get("span") or {}
        if span.get("filename") != root_file:
            continue
        use = record.get("inner", {}).get("use")
        if use is None:
            if "extern_crate" in record.get("inner", {}):
                errors.append(f"{root_file} imports an external crate directly; use the crate prelude")
            continue
        if is_internal_prelude_glob(use):
            continue
        line = (span.get("begin") or [None])[0]
        location = f"{root_file}:{line}" if line else root_file
        errors.append(f"{location} imports {use.get('source', '<unknown>')} directly; use the crate prelude")
    return errors


def check_leaf_imports(document: dict, exceptions: dict[str, str] | None = None) -> list[str]:
    exceptions = exceptions or {}
    index = document["index"]
    root_crate_id = item(index, document["root"])["crate_id"]
    code_lines: dict[str, list[int]] = {}
    import_lines: dict[str, list[int]] = {}
    prelude_imports: dict[str, list[int]] = {}

    for record in index.values():
        if record.get("crate_id") != root_crate_id:
            continue
        span = record.get("span") or {}
        filename = span.get("filename")
        begin = span.get("begin")
        if not filename or not begin:
            continue
        if CODE_ITEM_KINDS.intersection(record.get("inner", {})):
            code_lines.setdefault(filename, []).append(begin[0])
        use = record.get("inner", {}).get("use", {})
        # Public `use` items are API wiring/re-exports, not implementation
        # imports governed by the crate-root prelude rule.
        implementation_use = use and record.get("visibility") != "public"
        # Keep rustdoc's records even when their spans point at an attribute
        # macro. Private imports generated by macros still need review.
        if implementation_use:
            import_lines.setdefault(filename, []).append(begin[0])
        if implementation_use and is_internal_prelude_glob(use):
            prelude_imports.setdefault(filename, []).append(begin[0])

    errors: list[str] = []
    for filename, lines in code_lines.items():
        path = Path(filename)
        relative = path.as_posix()
        if path.name in ENTRYPOINT_FILES or relative.startswith(("tests/", "benches/", "examples/")):
            continue
        if relative in exceptions:
            continue
        if not import_lines.get(filename):
            # A code-only generated include (for example, generated constants)
            # has no implementation imports to route through a prelude.
            continue
        if not prelude_imports.get(filename):
            errors.append(f"{filename} contains implementation items but has no crate-root prelude glob import")
            continue
        prelude_line = min(prelude_imports[filename])
        if (
            prelude_line > min(import_lines.get(filename, [prelude_line]))
            and not first_grouped_use_contains(Path(filename), prelude_line)
        ):
            errors.append(f"{filename} does not start its imports with the crate-root prelude glob")
            continue
        if min(prelude_imports[filename]) > min(lines):
            errors.append(f"{filename} does not start with its crate-root prelude glob import")

    for filename, reason in exceptions.items():
        if not reason.strip():
            errors.append(f"import exception for {filename} needs a reason")
        elif filename not in code_lines:
            errors.append(f"import exception path {filename} has no code-bearing source file")
    return errors


def check(path: Path, import_exceptions: dict[str, str] | None = None) -> list[str]:
    document = json.loads(path.read_text())
    index = document["index"]
    root = item(index, document["root"])
    root_module = root["inner"]["module"]
    errors: list[str] = []

    if is_proc_macro(index, root):
        # Proc-macro crates expose macros rather than ordinary public modules.
        # Their annotated `prelude` macro is not a public `prelude` module.
        errors.extend(check_proc_macro_root_imports(document, root))
        errors.extend(check_leaf_imports(document, import_exceptions))
        return errors

    public_preludes = [
        module
        for module in module_named(index, root, "prelude")
        if module.get("visibility") == "public"
    ]
    if len(public_preludes) != 1:
        errors.append("expected exactly one public crate-root prelude module")
        prelude = None
    else:
        prelude = public_preludes[0]

    forwarded = []
    paths = document.get("paths", {})
    for item_id in root_module["items"]:
        exported = item(index, item_id)
        if exported.get("visibility") != "public":
            continue
        use = exported.get("inner", {}).get("use")
        if use and use.get("is_glob") and use.get("source", "").removeprefix("crate::") == "prelude":
            forwarded.append(exported)
    if not forwarded:
        errors.append("expected a public glob re-export of the crate-root prelude")

    if prelude is not None:
        visited: set[int] = set()
        stack = [prelude]
        while stack:
            module = stack.pop()
            module_id = id(module)
            if module_id in visited:
                continue
            visited.add(module_id)
            for child_id in module["inner"]["module"]["items"]:
                child = item(index, child_id)
                if child.get("visibility") != "public":
                    continue
                use = child.get("inner", {}).get("use")
                if not use:
                    continue
                if use.get("is_glob"):
                    target = index.get(str(use.get("id")), {})
                    if "module" in target.get("inner", {}):
                        stack.append(target)
                    continue
                target_path = paths.get(str(use.get("id")), {}).get("path", [])
                target_name = target_path[-1] if target_path else index.get(str(use.get("id")), {}).get("name")
                owner_path = target_path[1:-1]
                alias = use.get("name")
                if owner_path and alias == target_name:
                    errors.append(
                        f"public prelude re-exports {'.'.join(target_path)} as {alias} without a distinct alias"
                    )
                contextual_owners = [owner.lstrip("_").rstrip("_") for owner in owner_path]
                alias_parts = (alias or "").casefold().split("_")
                if paths.get(str(use.get("id")), {}).get("kind") == "function" and any(
                    owner and owner.casefold() not in alias_parts for owner in contextual_owners
                ):
                    errors.append(
                        f"public prelude alias {alias} does not include its function's owning module "
                        f"from {'.'.join(target_path)}"
                    )
                if paths.get(str(use.get("id")), {}).get("kind") == "function" and not re.fullmatch(
                    r"[a-z][a-z0-9]*(?:_[a-z0-9]+)*", alias or ""
                ):
                    errors.append(f"public prelude function alias {alias} is not snake_case")

    errors.extend(check_leaf_imports(document, import_exceptions))
    return errors


def main() -> int:
    if len(sys.argv) < 2:
        print(
            "Usage: check-rust-public-prelude.py RUSTDOC_JSON "
            "[--allow-import-exception SOURCE_FILE=REASON ...]",
            file=sys.stderr,
        )
        return 2
    exceptions: dict[str, str] = {}
    arguments = iter(sys.argv[2:])
    for argument in arguments:
        if argument != "--allow-import-exception":
            print(f"Unknown option: {argument}", file=sys.stderr)
            return 2
        try:
            specification = next(arguments)
        except StopIteration:
            print("Missing SOURCE_FILE=REASON after --allow-import-exception", file=sys.stderr)
            return 2
        filename, separator, reason = specification.partition("=")
        if not separator or not filename or filename in exceptions:
            print("Import exceptions must use unique SOURCE_FILE=REASON values", file=sys.stderr)
            return 2
        exceptions[filename] = reason
    try:
        errors = check(Path(sys.argv[1]), exceptions)
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"Cannot inspect rustdoc JSON: {error}", file=sys.stderr)
        return 2
    for error in errors:
        print(error, file=sys.stderr)
    return int(bool(errors))


if __name__ == "__main__":
    raise SystemExit(main())
