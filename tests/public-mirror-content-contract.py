#!/usr/bin/env python3
"""Synthetic checks for the unintegrated public Markdown contract candidate."""

from __future__ import annotations

import importlib.util
from datetime import date
from pathlib import Path
import sys
import unittest


ROOT = Path(__file__).resolve().parents[1]
sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    "public_mirror_content_contract", ROOT / "build/public-mirror-content-contract.py"
)
assert SPEC is not None and SPEC.loader is not None
CONTRACT = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = CONTRACT
SPEC.loader.exec_module(CONTRACT)


class ParserTests(unittest.TestCase):
    def test_typed_values_and_date_policy(self) -> None:
        value = CONTRACT.parse_frontmatter(
            "enabled: true\ncount: 1\ncreated: 2026-12-04\nnested: {label: note}\n"
        )
        self.assertIs(value["enabled"], True)
        self.assertIs(type(value["count"]), int)
        self.assertEqual(value["created"], date(2026, 12, 4))
        self.assertFalse(CONTRACT._typed_equal(True, 1))
        self.assertTrue(CONTRACT._typed_equal(date(2026, 12, 4), value["created"]))

    def test_duplicate_keys_are_rejected_at_every_depth(self) -> None:
        for source in (
            "key: first\nkey: second\n",
            "nested:\n  key: first\n  key: second\n",
        ):
            with self.subTest(source=source), self.assertRaises(CONTRACT.ContractError):
                CONTRACT.parse_frontmatter(source)

    def test_alias_merge_explicit_tag_non_string_key_and_float_rejected(self) -> None:
        cases = (
            "base: &base {label: note}\ncopy: *base\n",
            "unused: &anchor text\n",
            "base: {label: note}\ncopy: {<<: base}\n",
            "value: !!str 12\n",
            "%YAML 1.2\n---\nvalue: text\n",
            "---\nvalue: text\n...\n",
            "1: integer key\n",
            "value: 1.5\n",
        )
        for source in cases:
            with self.subTest(source=source), self.assertRaises(CONTRACT.ContractError):
                CONTRACT.parse_frontmatter(source)

    def test_comments_are_rejected(self) -> None:
        for source in (
            "# leading note\nkey: value\n",
            "key: value # inline note\n",
            "title: it's fine # hidden comment\n",
            'key: "literal # text"\n',
        ):
            with self.subTest(source=source), self.assertRaises(CONTRACT.ContractError):
                CONTRACT.parse_frontmatter(source)

    def test_frontmatter_bytes_node_and_depth_limits(self) -> None:
        oversized = "value: " + ("x" * (CONTRACT.MAX_FRONTMATTER_BYTES + 1))
        with self.assertRaisesRegex(CONTRACT.ContractError, "byte limit"):
            CONTRACT.parse_frontmatter(oversized)
        with self.assertRaisesRegex(CONTRACT.ContractError, "node limit"):
            CONTRACT.parse_frontmatter("items: [" + ",".join("x" for _ in range(10_001)) + "]\n")
        nested = "value: " + "[" * (CONTRACT.MAX_YAML_DEPTH + 1) + "x" + "]" * (CONTRACT.MAX_YAML_DEPTH + 1)
        with self.assertRaisesRegex(CONTRACT.ContractError, "nesting limit"):
            CONTRACT.parse_frontmatter(nested)

    def test_encoding_and_frontmatter_shape_are_strict(self) -> None:
        for raw in (b"\xff", b"\xef\xbb\xbftext", b"---\nkey: value\n"):
            with self.subTest(raw=raw), self.assertRaises(CONTRACT.ContractError):
                CONTRACT.parse_markdown(raw)
        with self.assertRaisesRegex(CONTRACT.ContractError, "root must be a mapping"):
            CONTRACT.parse_markdown(b"---\n- item\n---\n\nBody")


class ComparisonTests(unittest.TestCase):
    source = b"---\ntitle: Example\nactive: true\nnested: {label: note}\n---\n\n  body\n"
    expected = "sot-fixtures/public/example"

    def prepared(self, permalink: str | None = None) -> bytes:
        field = f"permalink: {permalink or self.expected}\n"
        return (
            b"---\ntitle: Example\nactive: true\nnested:\n  label: note\n"
            + field.encode()
            + b"---\n\n  body"
        )

    def test_accepts_only_generated_permalink_and_layout_reformat(self) -> None:
        CONTRACT.compare_markdown(self.source, self.prepared(), "public/example.md")

    def test_generated_permalink_is_bound_to_the_index_project(self) -> None:
        public = self.prepared("sot-public/public/example")
        CONTRACT.compare_markdown(self.source, public, "public/example.md", "sot-public")
        with self.assertRaises(CONTRACT.ContractError):
            CONTRACT.compare_markdown(self.source, public, "public/example.md", "sot-fixtures")
        owners: dict[str, str] = {}
        CONTRACT.register_permalink(owners, "public/example.md", self.source, "sot-public")
        explicit = b"---\npermalink: sot-public/public/example\n---\n\nBody\n"
        with self.assertRaisesRegex(CONTRACT.ContractError, "collision"):
            CONTRACT.register_permalink(owners, "public/other.md", explicit, "sot-public")

    def test_rejects_typed_value_change(self) -> None:
        changed = self.prepared().replace(b"active: true", b"active: 1")
        with self.assertRaisesRegex(CONTRACT.ContractError, "preserve typed values"):
            CONTRACT.compare_markdown(self.source, changed, "public/example.md")

    def test_comment_addition_is_rejected_even_if_values_match(self) -> None:
        changed = self.prepared().replace(b"title: Example", b"title: Example # unverified")
        with self.assertRaisesRegex(CONTRACT.ContractError, "comment"):
            CONTRACT.compare_markdown(self.source, changed, "public/example.md")
        commented_source = self.source.replace(b"title: Example", b"title: Example # source note")
        with self.assertRaisesRegex(CONTRACT.ContractError, "comment"):
            CONTRACT.compare_markdown(commented_source, self.prepared(), "public/example.md")

    def test_body_normalization_preserves_whitespace_except_crlf_and_one_final_lf(self) -> None:
        crlf_source = self.source.replace(b"\n", b"\r\n")
        CONTRACT.compare_markdown(crlf_source, self.prepared(), "public/example.md")
        for body_change in (
            b"  body\r\n",
            b" body",
            b"  body ",
            b"\n  body",
            b"  body\n\n",
        ):
            changed = self.prepared().replace(b"  body", body_change)
            with self.subTest(body_change=body_change), self.assertRaisesRegex(
                CONTRACT.ContractError, "body changed"
            ):
                CONTRACT.compare_markdown(self.source, changed, "public/example.md")

    def test_separator_is_separate_from_body(self) -> None:
        changed = self.prepared().replace(b"---\n\n  body", b"---\n  body")
        with self.assertRaisesRegex(CONTRACT.ContractError, "separator changed"):
            CONTRACT.compare_markdown(self.source, changed, "public/example.md")

    def test_existing_permalink_is_not_replaced(self) -> None:
        source = self.source.replace(b"nested: {label: note}\n", b"permalink: custom/name\nnested: {label: note}\n")
        CONTRACT.compare_markdown(source, source, "public/example.md")
        changed = source.replace(b"custom/name", b"sot-fixtures/public/example")
        with self.assertRaisesRegex(CONTRACT.ContractError, "existing.*changed"):
            CONTRACT.compare_markdown(source, changed, "public/example.md")

    def test_no_frontmatter_must_remain_byte_identical(self) -> None:
        raw = b"Plain note\n"
        CONTRACT.compare_markdown(raw, raw, "public/plain.md")
        with self.assertRaisesRegex(CONTRACT.ContractError, "without frontmatter"):
            CONTRACT.compare_markdown(raw, raw + b"permalink\n", "public/plain.md")

    def test_permalink_grammar_and_explicit_generated_collision(self) -> None:
        for path in ("public/a b.md", "public/A.md", "public/a.markdown", "_templates/person.md"):
            with self.subTest(path=path), self.assertRaises(CONTRACT.ContractError):
                CONTRACT.expected_permalink(path)
        self.assertEqual(CONTRACT.expected_permalink("public/_templates/person.md"), "sot-fixtures/public/templates/person")

        owners = {}
        CONTRACT.register_permalink(owners, "public/a.md", b"---\ntitle: A\n---\n\nA")
        with self.assertRaisesRegex(CONTRACT.ContractError, "collision"):
            CONTRACT.register_permalink(
                owners,
                "public/custom.md",
                b"---\ntitle: Custom\npermalink: sot-fixtures/public/a\n---\n\nCustom",
            )

        owners = {}
        template = b"---\ntitle: Person\npermalink: sot-fixtures/public/plain\n---\n\nTemplate"
        CONTRACT.register_permalink(owners, "public/_templates/person.md", template)
        with self.assertRaisesRegex(CONTRACT.ContractError, "collision"):
            CONTRACT.register_permalink(
                owners, "public/plain.md", b"---\ntitle: Plain\n---\n\nPlain"
            )

    def test_template_placeholders_are_classified_and_changed_templates_fail(self) -> None:
        source = (
            b"---\nid: person-{{timestamp}}\ntype: person\ntitle: \"{{title}}\"\n"
            b"created: {{date}}\nmodified: {{date}}\ntags: []\n---\n\n# {{title}}"
        )
        self.assertEqual(
            CONTRACT.source_permalink("public/_templates/person.md", source),
            "sot-fixtures/public/templates/person",
        )
        CONTRACT.compare_markdown(source, source, "public/_templates/person.md")
        changed = source.replace(b"tags: []", b"permalink: sot-fixtures/public/templates/person\ntags: []")
        with self.assertRaisesRegex(CONTRACT.ContractError, "changed template"):
            CONTRACT.compare_markdown(source, changed, "public/_templates/person.md")
        owners = {}
        CONTRACT.register_permalink(owners, "public/_templates/person.md", source)
        collision = b"---\ntitle: Another\npermalink: sot-fixtures/public/templates/person\n---\n\nBody"
        with self.assertRaisesRegex(CONTRACT.ContractError, "collision"):
            CONTRACT.register_permalink(owners, "public/another.md", collision)
        cases = (
            "---\ntitle: Person\npermalink: {{date}}\ncreated: {{date}}\n---\n\nTemplate",
            "---\ntitle: Person\npermalink: prefix-{{title}}\ncreated: {{date}}\n---\n\nTemplate",
            '---\n{permalink: "prefix-{{title}}", title: "{{title}}"}\n---\n\nTemplate',
            '---\n{"perma\\u006cink": "prefix-{{title}}", "title": "{{title}}"}\n---\n\nTemplate',
            '---\npermalink: "{{timestamp}}"\ntitle: "{{title}}"\n---\n\nTemplate',
        )
        for raw in cases:
            with self.subTest(raw=raw), self.assertRaises(CONTRACT.ContractError):
                CONTRACT.source_permalink("public/_templates/person.md", raw.encode())

    def test_normalized_path_collision_is_rejected_by_grammar(self) -> None:
        for path in ("public/a b.md", "public/a--b.md", "public/A.md"):
            with self.subTest(path=path), self.assertRaises(CONTRACT.ContractError):
                CONTRACT.expected_permalink(path)
        self.assertEqual(
            CONTRACT.expected_permalink("public/skills/sample-bundle/SKILL.md", "sot-public"),
            "sot-public/public/skills/sample-bundle/skill",
        )
        with self.assertRaises(CONTRACT.ContractError):
            CONTRACT.expected_permalink("public/other/SKILL.md", "sot-public")


class SampleVaultTests(unittest.TestCase):
    def test_sample_vault_frontmatter_and_path_compatibility(self) -> None:
        count, unsupported, parse_errors = CONTRACT.audit_sample_vault(ROOT / "library" / "public")
        self.assertEqual(count, 27)
        self.assertEqual(unsupported, [])
        self.assertEqual(
            [entry.split(": ", 1)[0] for entry in parse_errors],
            [
                "public/_templates/decision.md",
                "public/_templates/fact.md",
                "public/_templates/person.md",
                "public/_templates/preference.md",
                "public/_templates/procedure.md",
                "public/_templates/project.md",
            ],
        )
        self.assertEqual(len(parse_errors), 6)
        public_root = ROOT / "library" / "public"
        for path in unsupported + [
            "public/_templates/decision.md",
            "public/_templates/fact.md",
            "public/_templates/person.md",
            "public/_templates/preference.md",
            "public/_templates/procedure.md",
            "public/_templates/project.md",
        ]:
            raw = (public_root / path.removeprefix("public/")).read_bytes()
            self.assertEqual(CONTRACT.source_permalink(path, raw), CONTRACT.expected_permalink(path))


if __name__ == "__main__":
    unittest.main()
