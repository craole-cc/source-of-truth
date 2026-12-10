#!/usr/bin/env python3
"""Check Rust module entry-point files in rustdoc JSON.

`lib.rs`, `main.rs`, and `mod.rs` are wiring files. They may contain module
declarations, imports/re-exports, and macro invocations that install generated
modules. `main.rs` may additionally define the program's `main` function,
which is the binary orchestration boundary. Procedural-macro functions in
`lib.rs` are also allowed because Rust requires them at the crate root. This
allows only the crate-private `__sot_export_module` helper emitted at a root
`sot_macros::export_tree!` invocation. This checks item kinds and spans; it
cannot determine whether a `main` body contains too much application logic.
The result covers only the cfg set selected by rustdoc; conditionally compiled
items removed by that configuration are absent from rustdoc JSON.
"""

import json
import re
import sys
from pathlib import Path

ENTRYPOINT_FILES = {"lib.rs", "main.rs", "mod.rs"}
PROC_MACRO_KINDS = {"proc_macro", "proc_macro_attribute", "proc_macro_derive"}
IMPLEMENTATION_KINDS = {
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


def is_export_tree_helper(item_id: str, record: dict, root_item_ids: set[str]) -> bool:
    """Recognize only the crate-private macro emitted at a root export_tree! invocation."""
    if (
        item_id not in root_item_ids
        or record.get("name") != "__sot_export_module"
        or record.get("visibility") != "crate"
        or "macro" not in record.get("inner", {})
    ):
        return False

    span = record.get("span") or {}
    filename = span.get("filename")
    begin = (span.get("begin") or [None])[0]
    end = (span.get("end") or [None])[0]
    if (
        not filename
        or not begin
        or not end
        or Path(filename).name not in {"lib.rs", "main.rs"}
    ):
        return False

    source_path = Path(filename)
    if not source_path.is_file():
        source_path = Path(__file__).resolve().parents[1] / source_path
    try:
        source_lines = source_path.read_text().splitlines()
    except OSError:
        return False
    if begin > end or begin > len(source_lines) or end > len(source_lines):
        return False

    invocation_line = source_lines[begin - 1]
    return (
        re.match(r"^\s*sot_macros::export_tree\s*!\s*\{", invocation_line) is not None
    )


def check(path: Path) -> list[str]:
    document = json.loads(path.read_text())
    index = document["index"]
    root_id = str(document["root"])
    root = index[root_id]
    root_crate_id = root["crate_id"]
    root_item_ids = {
        str(item_id)
        for item_id in root.get("inner", {}).get("module", {}).get("items", [])
    }
    root_main_ids = {
        item_id
        for item_id in root_item_ids
        if index[item_id].get("name") == "main"
        and "function" in index[item_id].get("inner", {})
    }
    root_proc_macro_ids = {
        item_id
        for item_id in root_item_ids
        if PROC_MACRO_KINDS.intersection(index[item_id].get("inner", {}))
    }
    problems: list[str] = []

    entrypoint_items: dict[str, list[tuple[str, dict]]] = {}
    for item_id, record in index.items():
        if record.get("crate_id") != root_crate_id:
            continue
        span = record.get("span") or {}
        filename = span.get("filename")
        kind = IMPLEMENTATION_KINDS.intersection(record.get("inner", {}))
        if not filename or not kind:
            continue
        source_path = Path(filename)
        if source_path.name in ENTRYPOINT_FILES:
            entrypoint_items.setdefault(source_path.as_posix(), []).append(
                (str(item_id), record)
            )

    for filename, records in sorted(entrypoint_items.items()):
        basename = Path(filename).name
        for item_id, record in records:
            kind = next(
                iter(IMPLEMENTATION_KINDS.intersection(record.get("inner", {})))
            )
            name = record.get("name") or "<unnamed>"
            if (
                basename == "main.rs"
                and kind == "function"
                and name == "main"
                and item_id in root_main_ids
            ):
                continue
            # Rust procedural macros must be defined at the crate root. Their
            # root-level macro functions are the API wiring required by Rust,
            # not application logic that can move to a child module.
            if basename == "lib.rs" and item_id in root_proc_macro_ids:
                continue
            # export_tree! installs this crate-private dispatcher at its root
            # invocation span; all other root macros remain subject to the rule.
            if is_export_tree_helper(item_id, record, root_item_ids):
                continue
            span = record.get("span") or {}
            line = (span.get("begin") or [None])[0]
            location = f"{filename}:{line}" if line else filename
            problems.append(
                f"{location} defines {kind} {name}; entry-point files may contain only wiring"
            )

    # The Rust error-module rule requires a root-level `error` module whose
    # implementation is in error.rs. Check the declaration item's span, which
    # rustdoc associates with the module source file for an out-of-line module.
    root_modules = [
        index[str(item_id)]
        for item_id in root.get("inner", {}).get("module", {}).get("items", [])
        if index[str(item_id)].get("name") == "error"
        and "module" in index[str(item_id)].get("inner", {})
    ]
    if len(root_modules) != 1:
        problems.append("expected exactly one crate-root error module")
    else:
        error_span = root_modules[0].get("span") or {}
        error_file = error_span.get("filename")
        if not error_file or Path(error_file).name != "error.rs":
            problems.append("crate-root error module must be implemented in error.rs")

    return problems


def main() -> int:
    if len(sys.argv) != 2:
        print("Usage: check-rust-entry-points.py RUSTDOC_JSON", file=sys.stderr)
        return 2
    try:
        problems = check(Path(sys.argv[1]))
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"Cannot inspect rustdoc JSON: {error}", file=sys.stderr)
        return 2
    for problem in problems:
        print(problem, file=sys.stderr)
    return int(bool(problems))


if __name__ == "__main__":
    raise SystemExit(main())
