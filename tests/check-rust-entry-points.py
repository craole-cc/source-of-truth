"""Exercise entry-point exceptions against representative rustdoc records."""

import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "build/check-rust-entry-points.py"
sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location("check_rust_entry_points", SCRIPT)
CHECKER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECKER)


def item(name, visibility, span, inner):
    return {
        "name": name,
        "crate_id": 0,
        "visibility": visibility,
        "span": span,
        "inner": inner,
    }


def document(source_path, source, macro_visibility="crate", extra_item=None):
    Path(source_path).write_text(source)
    Path(source_path).parent.joinpath("error.rs").write_text("pub struct Error;\n")

    root_items = ["1", "2"]
    index = {
        "0": {
            "name": "entry_fixture",
            "crate_id": 0,
            "visibility": "public",
            "inner": {"module": {"items": root_items}},
        },
        "1": item(
            "error",
            "public",
            {"filename": str(Path(source_path).parent / "error.rs"), "begin": [1, 1]},
            {"module": {"items": []}},
        ),
        "2": item(
            "__sot_export_module",
            macro_visibility,
            {"filename": str(source_path), "begin": [1, 1], "end": [3, 1]},
            {"macro": "macro_rules! __sot_export_module { () => {} }"},
        ),
    }
    if extra_item:
        root_items.append("3")
        index["3"] = extra_item
    return {"root": 0, "index": index}


class EntryPointTest(unittest.TestCase):
    def inspect(self, source, macro_visibility="crate", extra_item=None):
        with tempfile.TemporaryDirectory() as directory:
            source_path = Path(directory) / "src" / "lib.rs"
            source_path.parent.mkdir(parents=True)
            doc = document(source_path, source, macro_visibility, extra_item)
            json_path = Path(directory) / "rustdoc.json"
            json_path.write_text(json.dumps(doc))
            return CHECKER.check(json_path)

    def test_accepts_crate_root_export_tree_helper(self):
        self.assertEqual(
            self.inspect('sot_macros::export_tree! {\n  root = "src/lib.rs",\n}\n'),
            [],
        )

    def test_rejects_same_named_handwritten_root_macro(self):
        errors = self.inspect("macro_rules! __sot_export_module { () => {} }\n")
        self.assertTrue(
            any("defines macro __sot_export_module" in error for error in errors)
        )

    def test_rejects_handwritten_helper_with_export_tree_later_in_span(self):
        errors = self.inspect(
            "macro_rules! __sot_export_module { () => {} }\n"
            'sot_macros::export_tree! {\n  root = "src/lib.rs",\n}\n'
        )
        self.assertTrue(
            any("defines macro __sot_export_module" in error for error in errors)
        )

    def test_rejects_non_crate_visible_export_tree_helper(self):
        errors = self.inspect(
            'sot_macros::export_tree! {\n  root = "src/lib.rs",\n}\n',
            macro_visibility="public",
        )
        self.assertTrue(
            any("defines macro __sot_export_module" in error for error in errors)
        )

    def test_rejects_export_tree_named_macro_outside_root_items(self):
        with tempfile.TemporaryDirectory() as directory:
            source_path = Path(directory) / "src" / "lib.rs"
            source_path.parent.mkdir(parents=True)
            doc = document(
                source_path,
                'sot_macros::export_tree! {\n  root = "src/lib.rs",\n}\n',
            )
            doc["index"]["0"]["inner"]["module"]["items"].remove("2")
            json_path = Path(directory) / "rustdoc.json"
            json_path.write_text(json.dumps(doc))
            errors = CHECKER.check(json_path)
        self.assertTrue(
            any("defines macro __sot_export_module" in error for error in errors)
        )

    def test_only_exempts_the_generated_helper(self):
        extra_function = item(
            "accidental_root_logic",
            "inherited",
            {"filename": "src/lib.rs", "begin": [4, 1]},
            {"function": {}},
        )
        errors = self.inspect(
            'sot_macros::export_tree! {\n  root = "src/lib.rs",\n}\nfn accidental_root_logic() {}\n',
            extra_item=extra_function,
        )
        self.assertTrue(
            any("defines function accidental_root_logic" in error for error in errors)
        )


if __name__ == "__main__":
    unittest.main()
