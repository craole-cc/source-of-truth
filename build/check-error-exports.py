#!/usr/bin/env python3
"""Check public export names in rustdoc JSON with private items included.

This checks names only. It does not verify their types, origins, or diagnostic
behavior. Public items below a private error module are not externally
reachable. A proc-macro target's private error module is implementation detail,
since its external API is its procedural macros.
"""

import json
import sys
from pathlib import Path


PROC_MACRO_KINDS = {"proc_macro", "proc_macro_attribute", "proc_macro_derive"}


def is_proc_macro(index: dict, root: dict) -> bool:
    return any(
        PROC_MACRO_KINDS.intersection(index[str(item_id)].get("inner", {}))
        for item_id in root["inner"]["module"]["items"]
    )


def check(path: Path) -> list[str]:
    document = json.loads(path.read_text())
    index = document["index"]
    root = index[str(document["root"])]
    root_items = root["inner"]["module"]["items"]
    modules = [index[str(item)] for item in root_items if index[str(item)]["name"] == "error"]
    if len(modules) != 1 or "module" not in modules[0]["inner"]:
        return ["expected exactly one crate-root error module"]

    # A `pub` child of a private module is not an externally reachable export.
    # Proc-macro crates also cannot expose ordinary public items, so their
    # private error module is an implementation detail, not this export gate's
    # public API surface.
    if modules[0]["visibility"] != "public":
        if is_proc_macro(index, root):
            return []
        return ["crate-root error module is not publicly visible"]

    exports = []
    for item_id in modules[0]["inner"]["module"]["items"]:
        item = index[str(item_id)]
        if item["visibility"] != "public":
            continue
        reexport = item["inner"].get("use")
        if reexport and reexport["is_glob"]:
            return ["error module has a public glob re-export; use explicit exports"]
        exports.append(reexport["name"] if reexport else item["name"])

    expected = {"Error", "Report", "Result"}
    if len(exports) != len(expected) or set(exports) != expected:
        return [f"error module exports {sorted(exports, key=str)}; expected {sorted(expected)}"]
    return []


def main() -> int:
    if len(sys.argv) != 2:
        print("Usage: check-error-exports.py RUSTDOC_JSON", file=sys.stderr)
        return 2
    try:
        errors = check(Path(sys.argv[1]))
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"Cannot inspect rustdoc JSON: {error}", file=sys.stderr)
        return 2
    for error in errors:
        print(error, file=sys.stderr)
    return int(bool(errors))


if __name__ == "__main__":
    raise SystemExit(main())
