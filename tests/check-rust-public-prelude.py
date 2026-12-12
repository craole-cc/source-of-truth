#!/usr/bin/env python3
"""Exercise public-prelude checks against representative rustdoc records."""

import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path


SCRIPT = Path(__file__).resolve().parents[1] / "build/check-rust-public-prelude.py"
sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location("check_rust_public_prelude", SCRIPT)
CHECKER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECKER)


def public_module(name, items):
    return {"name": name, "crate_id": 0, "visibility": "public", "inner": {"module": {"items": items}}}


def reexport(source, name, target_id, is_glob=False):
    return {
        "name": None,
        "visibility": "public",
        "inner": {"use": {"source": source, "name": name, "id": target_id, "is_glob": is_glob}},
    }


def document(contextual=True, forward=True, direct_root_export=False, leaf_import=True, alias=None, leaf_import_source="crate::__internal::prelude"):
    index = {
        "0": public_module("example", [1, 2, 3]),
        "1": public_module("prelude", [4]),
        "2": public_module("ports", [5]),
        "3": {"name": None, "visibility": "public", "inner": {"use": {"source": "crate::ports::parse_port", "name": "parse_port", "id": 8, "is_glob": False}}},
        "4": reexport("crate::ports::prelude", "prelude", 7, is_glob=True),
        "5": public_module("prelude", [6]),
        "6": reexport("crate::ports::parse_port", alias or ("ports_parse_port" if contextual else "parse_port"), 8),
        "7": public_module("ports::prelude", [6]),
        "8": {"name": "parse_port", "visibility": "public", "inner": {"function": {}}},
        "10": reexport("crate::error::Error", "Error", 20),
        "11": reexport("crate::error::Report", "Report", 21),
        "12": reexport("crate::error::Result", "Result", 22),
        "20": {"name": "Error", "visibility": "public", "inner": {"struct": {}}},
        "21": {"name": "Report", "visibility": "public", "inner": {"struct": {}}},
        "22": {"name": "Result", "visibility": "public", "inner": {"type_alias": {}}},
    }
    index["8"].update({"crate_id": 0, "span": {"filename": "src/ports.rs", "begin": [5, 1]}})
    if leaf_import:
        index["13"] = {
            "crate_id": 0,
            "visibility": "inherited",
            "span": {"filename": "src/ports.rs", "begin": [1, 1]},
            "inner": {"use": {"source": leaf_import_source, "name": "prelude", "id": 14, "is_glob": True}},
        }
    root_items = [1, 2, 10, 11, 12]
    if forward:
        index["9"] = reexport("prelude", "prelude", 1, is_glob=True)
        root_items.append(9)
    if direct_root_export:
        root_items.append(3)
    index["0"]["inner"]["module"]["items"] = root_items
    paths = {
        "8": {"path": ["example", "ports", "parse_port"], "kind": "function"},
        "20": {"path": ["example", "error", "core", "Error"], "kind": "struct"},
        "21": {"path": ["example", "error", "core", "Report"], "kind": "struct"},
        "22": {"path": ["example", "error", "core", "Result"], "kind": "type_alias"},
    }
    index["0"]["crate_id"] = 0
    return {"root": 0, "index": index, "paths": paths}


class PublicPreludeTest(unittest.TestCase):
    def inspect(self, doc):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "rustdoc.json"
            path.write_text(json.dumps(doc))
            return CHECKER.check(path)

    def test_accepts_contextual_exports_and_additional_root_reexports(self):
        self.assertEqual(self.inspect(document()), [])

    def test_rejects_unnamed_nested_export(self):
        self.assertTrue(any("without a distinct alias" in error for error in self.inspect(document(contextual=False))))

    def test_rejects_function_alias_that_is_not_snake_case(self):
        self.assertTrue(any("is not snake_case" in error for error in self.inspect(document(alias="PORTS_PARSE_PORT"))))

    def test_allows_additional_direct_root_exports(self):
        self.assertEqual(self.inspect(document(direct_root_export=True)), [])

    def test_requires_root_prelude_forwarding(self):
        self.assertTrue(any("glob re-export" in error for error in self.inspect(document(forward=False))))

    def test_rejects_leaf_without_root_prelude_import(self):
        doc = document(leaf_import=False)
        doc["index"]["13"] = {
            "crate_id": 0,
            "visibility": "inherited",
            "span": {"filename": "src/ports.rs", "begin": [1, 1]},
            "inner": {"use": {"source": "std::path::Path", "name": "Path", "id": 14, "is_glob": False}},
        }
        self.assertTrue(
            any(
                "no crate-root prelude glob import" in error
                for error in CHECKER.check_leaf_imports(doc)
            )
        )

    def test_does_not_require_implementation_prelude_for_public_reexports_only(self):
        self.assertEqual(CHECKER.check_leaf_imports(document(leaf_import=False)), [])

    def test_allows_documented_leaf_import_exception(self):
        self.assertEqual(
            CHECKER.check_leaf_imports(document(leaf_import=False), {"src/ports.rs": "private import cycle"}),
            [],
        )

    def test_rejects_unrelated_module_with_internal_prelude_suffix(self):
        errors = CHECKER.check_leaf_imports(document(leaf_import_source="dependency::__internal::prelude"))
        self.assertTrue(any("no crate-root prelude glob import" in error for error in errors))

    def test_accepts_parent_module_internal_prelude(self):
        self.assertEqual(CHECKER.check_leaf_imports(document(leaf_import_source="super::__internal::prelude")), [])

    def test_accepts_crate_prelude_inside_first_grouped_import(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "ports.rs"
            path.write_text("use {\n  super::ports::Item,\n  crate::__internal::prelude::*,\n};\n")
            self.assertTrue(CHECKER.first_grouped_use_contains(path, 3))

    def test_rejects_crate_prelude_after_an_earlier_import_statement(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "ports.rs"
            path.write_text("use super::ports::Item;\nuse crate::__internal::prelude::*;\n")
            self.assertFalse(CHECKER.first_grouped_use_contains(path, 2))

    def test_checks_private_macro_generated_imports(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "ports.rs"
            path.write_text(
                "#[sot_macros::prelude]\npub mod ports {\n"
                "use std::fmt::Debug;\nuse crate::__internal::prelude::*;\n}\n"
            )
            doc = document()
            doc["index"]["13"]["span"] = {"filename": str(path), "begin": [4, 1]}
            doc["index"]["14"] = {
                "crate_id": 0,
                "visibility": "inherited",
                "span": {"filename": str(path), "begin": [1, 1]},
                "inner": {"use": {"source": "std::fmt::Debug", "name": "Debug", "id": 15, "is_glob": False}},
            }
            doc["index"]["8"]["span"] = {"filename": str(path), "begin": [5, 1]}
            errors = CHECKER.check_leaf_imports(doc)
            self.assertTrue(any("does not start its imports" in error for error in errors))

    def test_checks_comment_prefixed_source_import_order(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "ports.rs"
            path.write_text(
                "/* comment */ use std::fmt::Debug;\n"
                "use crate::__internal::prelude::*;\n"
                "pub fn parse_port() {}\n"
            )
            doc = document()
            doc["index"]["13"]["span"] = {"filename": str(path), "begin": [2, 1]}
            doc["index"]["14"] = {
                "crate_id": 0,
                "visibility": "inherited",
                "span": {"filename": str(path), "begin": [1, 1]},
                "inner": {"use": {"source": "std::fmt::Debug", "name": "Debug", "id": 15, "is_glob": False}},
            }
            doc["index"]["8"]["span"] = {"filename": str(path), "begin": [3, 1]}
            errors = CHECKER.check_leaf_imports(doc)
            self.assertTrue(any("does not start its imports" in error for error in errors))

    def test_accepts_contextual_alias_for_double_underscore_owner_module(self):
        doc = document(alias="configuration_resolved_port")
        paths = doc["paths"]
        doc["index"]["1"]["inner"]["module"]["items"] = [6]
        doc["index"]["6"]["inner"]["use"]["name"] = "configuration_resolved_port"
        paths["8"]["path"] = ["example", "__resolved", "port"]
        self.assertFalse(any("owning module" in error for error in self.inspect(doc)))

    def test_rejects_alias_with_owner_name_only_as_substring(self):
        doc = document(alias="configuration_offsets_find")
        doc["index"]["1"]["inner"]["module"]["items"] = [6]
        doc["index"]["6"]["inner"]["use"]["name"] = "configuration_offsets_find"
        doc["paths"]["8"]["path"] = ["example", "set", "find"]
        self.assertTrue(any("owning module" in error for error in self.inspect(doc)))


if __name__ == "__main__":
    unittest.main()
