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


def document(exports):
    index = {
        "0": {"name": "example", "inner": {"module": {"items": [1]}}},
        "1": {"name": "error", "inner": {"module": {"items": list(range(2, len(exports) + 2))}}},
    }
    for number, (name, visibility, kind) in enumerate(exports, 2):
        inner = {"use": {"name": name, "is_glob": kind == "glob"}} if kind in {"use", "glob"} else {kind: {}}
        index[str(number)] = {"name": None if kind in {"use", "glob"} else name, "visibility": visibility, "inner": inner}
    return {"root": 0, "index": index}


class ErrorExportsTest(unittest.TestCase):
    def inspect(self, exports):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "rustdoc.json"
            path.write_text(json.dumps(document(exports)))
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


if __name__ == "__main__":
    unittest.main()
