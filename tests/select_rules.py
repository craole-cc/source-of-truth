import importlib.util
import json
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("select_rules", ROOT / "build/select-rules.py")
assert SPEC and SPEC.loader
SELECT_RULES = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SELECT_RULES)


def write_rule(vault: Path, name: str, scope: str, path: str = "src/main.rs") -> Path:
    entry = vault / "public/rules/rust" / f"{name}.md"
    entry.parent.mkdir(parents=True, exist_ok=True)
    entry.write_text(
        "---\n"
        f"id: rule-{name}\n"
        "type: rule\n"
        "lifecycle: active\n"
        f"scope: {scope}\n"
        "summary: Test rule\n"
        "---\n\nBody.\n",
        encoding="utf-8",
    )
    return entry


class RuleSelectionTests(unittest.TestCase):
    def test_public_catalog_bounds_aggregate_source_bytes(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            first = write_rule(vault, "first", "{languages: [rust]}")
            second = write_rule(vault, "second", "{languages: [rust]}")
            total = first.stat().st_size + second.stat().st_size
            original = SELECT_RULES.MAX_CATALOG_SOURCE_BYTES
            try:
                SELECT_RULES.MAX_CATALOG_SOURCE_BYTES = total
                self.assertEqual(len(SELECT_RULES.public_catalog(vault, {})), 2)
                SELECT_RULES.MAX_CATALOG_SOURCE_BYTES = total - 1
                with self.assertRaisesRegex(SELECT_RULES.RuleError, "aggregate source byte limit"):
                    SELECT_RULES.public_catalog(vault, {})
            finally:
                SELECT_RULES.MAX_CATALOG_SOURCE_BYTES = original

    def test_public_catalog_captures_scope_and_all_note_bytes(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            rule = write_rule(vault, "fixture", "{languages: [rust], paths: [src/**/*.rs]}")
            inactive = write_rule(vault, "inactive", "{languages: [rust]}")
            inactive.write_text(inactive.read_text().replace("lifecycle: active", "lifecycle: deprecated"))
            catalog = SELECT_RULES.public_catalog(vault, {"rule-fixture": "source-of-truth"})
            self.assertEqual(len(catalog), 2)
            active = next(item for item in catalog if item["active"])
            import base64
            self.assertEqual(base64.b64decode(active["source"]), rule.read_bytes())
            self.assertEqual(active["scope"]["paths"], ["src/**/*.rs"])
            self.assertEqual(active["mapped_project"], "source-of-truth")
            self.assertTrue(any(not item["active"] for item in catalog))

    def test_public_guides_follow_their_published_scopes(self) -> None:
        vault = ROOT / "content"
        for path, scoped_rule in (
            ("Libraries/nix/example.nix", "rule-nix-libraries"),
            ("Modules/nix/default.nix", "rule-nix-modules"),
            ("API/nix/lib.nix", "rule-nix-api"),
        ):
            with self.subTest(path=path):
                selected = SELECT_RULES.select_rules(vault, "example-project", "nix", path, None, {})
                unrelated = SELECT_RULES.select_rules(vault, "example-project", "nix", "other/file.nix", None, {})
                self.assertIn(scoped_rule, [rule["id"] for rule in selected])
                self.assertNotIn(scoped_rule, [rule["id"] for rule in unrelated])
                self.assertIn("rule-nix-shared", [rule["id"] for rule in selected])
        shell = SELECT_RULES.select_rules(vault, "example-project", "shell", "build/check.sh", None, {})
        self.assertIn("rule-shell-style", [rule["id"] for rule in shell])

    def test_project_scoped_path_rule_requires_exact_project(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "private", "{languages: [rust], paths: [macros/**/*.rs], projects: [source-of-truth]}")

            selected = SELECT_RULES.select_rules(vault, "source-of-truth", "rust", "macros/tree.rs", None, {})
            other = SELECT_RULES.select_rules(vault, "other-project", "rust", "macros/tree.rs", None, {})

            self.assertEqual([rule["id"] for rule in selected], ["rule-private"])
            self.assertEqual(other, [])

    def test_path_rule_without_project_restriction_is_generic(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "generic", "{languages: [rust], paths: [src/**/*.rs]}")

            selected = SELECT_RULES.select_rules(vault, "other-project", "rust", "src/main.rs", None, {})

            self.assertEqual([rule["id"] for rule in selected], ["rule-generic"])

    def test_legacy_path_rule_uses_explicit_project_map(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "legacy", "{languages: [rust], paths: [macros/**/*.rs]}")

            mapping = {"rule-legacy": "source-of-truth"}
            selected = SELECT_RULES.select_rules(vault, "source-of-truth", "rust", "macros/tree.rs", None, mapping)
            other = SELECT_RULES.select_rules(vault, "other-project", "rust", "macros/tree.rs", None, mapping)

            self.assertEqual([rule["id"] for rule in selected], ["rule-legacy"])
            self.assertEqual(other, [])

    def test_missing_context_does_not_match_scoped_dimensions(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "language", "{languages: [rust]}")

            selected = SELECT_RULES.select_rules(vault, "project", None, None, None, {})

            self.assertEqual(selected, [])

    def test_project_map_conflict_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "conflict", "{projects: [project]}")

            with self.assertRaisesRegex(SELECT_RULES.RuleError, "conflicts with scope.projects"):
                SELECT_RULES.select_rules(vault, "project", None, None, None, {"rule-conflict": "another-project"})

    def test_project_map_narrows_a_multi_project_scope(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "mapped", "{projects: [source-of-truth, other-project]}")

            mapped = SELECT_RULES.select_rules(vault, "source-of-truth", None, None, None, {"rule-mapped": "source-of-truth"})
            other = SELECT_RULES.select_rules(vault, "other-project", None, None, None, {"rule-mapped": "source-of-truth"})

            self.assertEqual([rule["id"] for rule in mapped], ["rule-mapped"])
            self.assertEqual(other, [])

    def test_quoted_and_multi_item_inline_lists_are_supported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "multiple", "{languages: ['rust', nix], paths: ['src/**/main.rs', 'bin/*.rs']}")

            selected = SELECT_RULES.select_rules(vault, "project", "rust", "src/a/main.rs", None, {})

            self.assertEqual([rule["id"] for rule in selected], ["rule-multiple"])

    def test_block_lists_are_supported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            entry = write_rule(vault, "block", "{}")
            entry.write_text(entry.read_text().replace("scope: {}", "scope:\n  languages:\n    - rust\n  projects:\n    - source-of-truth"))

            selected = SELECT_RULES.select_rules(vault, "source-of-truth", "rust", None, None, {})

            self.assertEqual([rule["id"] for rule in selected], ["rule-block"])

    def test_blank_lines_preserve_block_scope_and_list_items(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "spaced", "\n  languages: [rust]\n\n  projects:\n    - source-of-truth\n\n    - another-project")

            for project in ("source-of-truth", "another-project"):
                selected = SELECT_RULES.select_rules(vault, project, "rust", None, None, {})
                self.assertEqual([rule["id"] for rule in selected], ["rule-spaced"])
            unrelated = SELECT_RULES.select_rules(vault, "unrelated-project", "rust", None, None, {})
            self.assertEqual(unrelated, [])

    def test_duplicate_top_level_scope_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "duplicate", "{languages: [rust]}\nscope: {projects: [source-of-truth]}")

            with self.assertRaisesRegex(SELECT_RULES.RuleError, "duplicate frontmatter key: scope"):
                SELECT_RULES.select_rules(vault, "unrelated-project", "rust", None, None, {})

    def test_commas_in_block_list_items_are_literal(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "comma", "\n  paths:\n    - src/example,local.rs")

            selected = SELECT_RULES.select_rules(vault, "project", None, "src/example,local.rs", None, {})
            self.assertEqual([rule["id"] for rule in selected], ["rule-comma"])
            prefix = SELECT_RULES.select_rules(vault, "project", None, "src/example", None, {})
            self.assertEqual(prefix, [])

    def test_malformed_block_scope_fails_closed(self) -> None:
        for scope in ("", "\n projects: [source-of-truth]"):
            with self.subTest(scope=scope), tempfile.TemporaryDirectory() as directory:
                vault = Path(directory)
                write_rule(vault, "invalid", scope)

                with self.assertRaises(SELECT_RULES.RuleError):
                    SELECT_RULES.select_rules(vault, "unrelated-project", "rust", None, None, {})

    def test_invalid_project_slug_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "invalid", "{projects: [SourceOfTruth]}")

            with self.assertRaisesRegex(SELECT_RULES.RuleError, "lowercase project slugs"):
                SELECT_RULES.select_rules(vault, "source-of-truth", None, None, None, {})

    def test_secret_like_summary_is_not_delivered(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            entry = write_rule(vault, "secret", "{languages: [rust]}")
            entry.write_text(entry.read_text().replace("summary: Test rule", "summary: ghp_ABCDEFGHIJKLMNOPQRSTUVWX"))

            with self.assertRaisesRegex(SELECT_RULES.RuleError, "secret-like"):
                SELECT_RULES.select_rules(vault, "project", "rust", None, None, {})

    def test_single_star_does_not_cross_a_path_separator(self) -> None:
        self.assertTrue(SELECT_RULES.path_glob_matches("src/main.rs", "src/*.rs"))
        self.assertFalse(SELECT_RULES.path_glob_matches("src/nested/main.rs", "src/*.rs"))
        self.assertTrue(SELECT_RULES.path_glob_matches("src/nested/main.rs", "src/**/*.rs"))

    def test_current_macro_rule_is_not_selected_for_other_projects(self) -> None:
        project_map = json.loads((ROOT / "build/rule-projects.json").read_text(encoding="utf-8"))
        selected = SELECT_RULES.select_rules(ROOT / "content", "other-project", "rust", "macros/tree.rs", None, project_map)

        self.assertNotIn("rule-rust-prelude-macros", [rule["id"] for rule in selected])

    def test_current_macro_rule_scope_is_self_contained(self) -> None:
        selected = SELECT_RULES.select_rules(ROOT / "content", "source-of-truth", "rust", "macros/procedural/src/lib.rs", None, {})
        other = SELECT_RULES.select_rules(ROOT / "content", "other-project", "rust", "macros/procedural/src/lib.rs", None, {})
        self.assertIn("rule-rust-prelude-macros", [rule["id"] for rule in selected])
        self.assertNotIn("rule-rust-prelude-macros", [rule["id"] for rule in other])

    def test_macro_rule_is_selected_for_mapped_project(self) -> None:
        project_map = json.loads((ROOT / "build/rule-projects.json").read_text(encoding="utf-8"))
        selected = SELECT_RULES.select_rules(ROOT / "content", "source-of-truth", "rust", "macros/procedural/src/lib.rs", None, project_map)

        self.assertIn("rule-rust-prelude-macros", [rule["id"] for rule in selected])

    def test_selector_rejects_symlinked_rule_files(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            outside = write_rule(Path(directory) / "outside", "outside", "{languages: [rust]}")
            rules_dir = vault / "public/rules/rust"
            rules_dir.mkdir(parents=True)
            (rules_dir / "linked.md").symlink_to(outside)

            with self.assertRaisesRegex(SELECT_RULES.RuleError, "symlinked vault entry"):
                SELECT_RULES.select_rules(vault, "project", "rust", None, None, {})

    def test_selector_ignores_malformed_memory_entries(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_rule(vault, "valid", "{languages: [rust]}")
            memory = vault / "public/memory/facts/malformed.md"
            memory.parent.mkdir(parents=True)
            memory.write_text("malformed non-rule content\n", encoding="utf-8")

            selected = SELECT_RULES.select_rules(vault, "project", "rust", None, None, {})

            self.assertEqual([rule["id"] for rule in selected], ["rule-valid"])

    def test_selector_rejects_symlinked_rules_directory(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            vault = root / "vault"
            external_rules = root / "external-rules"
            external_rules.mkdir(parents=True)
            (vault / "public").mkdir(parents=True)
            (vault / "public/rules").symlink_to(external_rules, target_is_directory=True)

            with self.assertRaisesRegex(SELECT_RULES.RuleError, "rules directory is a symlink"):
                SELECT_RULES.select_rules(vault, "project", "rust", None, None, {})


if __name__ == "__main__":
    unittest.main()
