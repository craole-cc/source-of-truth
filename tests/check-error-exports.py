#!/usr/bin/env python3
"""Exercise error-module export checks against representative rustdoc records."""

import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path


SCRIPT = Path(__file__).resolve().parents[1] / "build/check-error-exports.py"
sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location("check_error_exports", SCRIPT)
CHECKER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECKER)


def document(exports, error_visibility="public", proc_macro=False):
    root_items = [1]
    index = {
        "0": {"name": "example", "visibility": "public", "crate_id": 0, "inner": {"module": {"items": root_items}}},
        "1": {"name": "error", "visibility": error_visibility, "inner": {"module": {"items": list(range(2, len(exports) + 2))}}},
    }
    for number, (name, visibility, kind) in enumerate(exports, 2):
        inner = {"use": {"name": name, "is_glob": kind == "glob"}} if kind in {"use", "glob"} else {kind: {}}
        index[str(number)] = {"name": None if kind in {"use", "glob"} else name, "visibility": visibility, "inner": inner}
    if proc_macro:
        index[str(len(exports) + 2)] = {"name": "sample", "visibility": "public", "inner": {"proc_macro": {}}}
        root_items.append(len(exports) + 2)
    return {"root": 0, "index": index}


class ErrorExportsTest(unittest.TestCase):
    def inspect(self, exports, **options):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "rustdoc.json"
            path.write_text(json.dumps(document(exports, **options)))
            return CHECKER.check(path)

    def test_allows_expected_names_and_private_helpers(self):
        exports = [(name, "public", "use") for name in ("Error", "Result", "Report")]
        exports.append(("prelude", "crate", "module"))
        self.assertEqual(self.inspect(exports), [])

    def test_rejects_extra_public_module_and_missing_name(self):
        exports = [("Error", "public", "use"), ("Result", "public", "use"), ("prelude", "public", "module")]
        self.assertTrue(self.inspect(exports))

    def test_rejects_public_glob_even_with_expected_names(self):
        exports = [(name, "public", "use") for name in ("Error", "Result", "Report")]
        exports.append(("*", "public", "glob"))
        self.assertIn("glob", self.inspect(exports)[0])

    def test_private_parent_is_not_treated_as_a_public_error_api(self):
        exports = [(name, "public", "use") for name in ("Error", "Result", "Report")]
        exports.append(("internal_helper", "public", "function"))
        self.assertEqual(self.inspect(exports, error_visibility="crate"), ["crate-root error module is not publicly visible"])

    def test_proc_macro_private_error_module_is_not_an_external_error_api(self):
        exports = [(name, "public", "use") for name in ("Error", "Result", "Report")]
        exports.extend((("ParseResult", "public", "type_alias"), ("emit", "public", "function")))
        self.assertEqual(self.inspect(exports, error_visibility="crate", proc_macro=True), [])


if __name__ == "__main__":
    unittest.main()
