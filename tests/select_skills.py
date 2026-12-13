import importlib.util
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("select_skills", ROOT / "build/select-skills.py")
assert SPEC and SPEC.loader
SELECT_SKILLS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SELECT_SKILLS)


def write_skill(
    vault: Path,
    visibility: str,
    name: str,
    status: str = "active",
    extra: str = "",
    declared_visibility: str | None = None,
    lifecycle: str = "active",
) -> Path:
    entry = vault / visibility / "skills" / f"{name}.md"
    entry.parent.mkdir(parents=True, exist_ok=True)
    tags = "" if "tags:" in extra else "tags: []\n"
    entry.write_text(
        "---\n"
        f"id: skill-{name}\n"
        "type: skill\n"
        f"title: {name.title()} Skill\n"
        "created: 2026-12-03\n"
        "modified: 2026-12-03\n"
        "author: manual\n"
        "source_tool: manual\n"
        f"visibility: {declared_visibility or visibility}\n"
        f"lifecycle: {lifecycle}\n"
        f"status: {status}\n"
        "description: Synthetic instructions for a test.\n"
        "tools: [gmail.read]\n"
        "agents: [codex]\n"
        "secrets: [GMAIL_TOKEN]\n"
        "version: 1\n"
        f"{tags}"
        f"{extra}"
        "---\n\nSynthetic body.\n",
        encoding="utf-8",
    )
    return entry


class SkillSelectionTests(unittest.TestCase):
    def test_catalog_bounds_aggregate_active_and_inactive_source_bytes(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            first = write_skill(vault, "public", "alpha")
            second = write_skill(vault, "public", "beta", status="draft")
            total = first.stat().st_size + second.stat().st_size
            original = SELECT_SKILLS.MAX_CATALOG_SOURCE_BYTES
            try:
                SELECT_SKILLS.MAX_CATALOG_SOURCE_BYTES = total
                self.assertEqual(len(json.loads(SELECT_SKILLS.catalog_bytes(vault))), 2)
                SELECT_SKILLS.MAX_CATALOG_SOURCE_BYTES = total - 1
                with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "aggregate source byte limit"):
                    SELECT_SKILLS.catalog_bytes(vault)
            finally:
                SELECT_SKILLS.MAX_CATALOG_SOURCE_BYTES = original

    def test_catalog_captures_inactive_source_without_selecting_it(self) -> None:
        import base64

        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            entry = write_skill(vault, "public", "draft", status="draft")
            records = json.loads(SELECT_SKILLS.catalog_bytes(vault))
            self.assertEqual(len(records), 1)
            self.assertFalse(records[0]["active"])
            self.assertEqual(base64.b64decode(records[0]["source_bytes"]), entry.read_bytes())
            self.assertEqual(SELECT_SKILLS.select_skills(vault), [])

    def test_catalog_is_complete_over_listing_limit_and_validates_all_entries(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            for index in range(55):
                write_skill(vault, "public", f"item-{index:03}")
            records = json.loads(SELECT_SKILLS.catalog_bytes(vault))
            self.assertEqual(len(records), 55)
            self.assertEqual(records[2]["source_record"]["id"], "skill-item-002")
            broken = vault / "public/skills/item-054.md"
            broken.write_text(broken.read_text().replace("version: 1", "version: 0"))
            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "invalid version"):
                SELECT_SKILLS.catalog_bytes(vault)

    def test_catalog_size_limit_returns_no_partial_output(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "alpha")
            original = SELECT_SKILLS.MAX_CATALOG_BYTES
            try:
                SELECT_SKILLS.MAX_CATALOG_BYTES = 10
                with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "byte limit"):
                    SELECT_SKILLS.catalog_bytes(vault)
            finally:
                SELECT_SKILLS.MAX_CATALOG_BYTES = original

    def test_unfiltered_listing_retains_duplicate_ids(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "alpha")
            second = write_skill(vault, "public", "bravo")
            second.write_text(second.read_text().replace("skill-bravo", "skill-alpha"))
            self.assertEqual([item["id"] for item in SELECT_SKILLS.select_skills(vault)], ["skill-alpha", "skill-alpha"])
            for kwargs in ({"skill_id": "skill-alpha"}, {"skill_path": "public/skills/alpha.md"}):
                with self.subTest(kwargs=kwargs), self.assertRaisesRegex(SELECT_SKILLS.SkillError, "multiple active"):
                    SELECT_SKILLS.select_skills(vault, **kwargs)

    def test_exact_id_scans_all_entries_and_rejects_duplicate_matches(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            for index in range(55):
                write_skill(vault, "public", f"item-{index:03}")
            result = SELECT_SKILLS.select_skills(vault, skill_id="skill-item-002")
            self.assertEqual([skill["id"] for skill in result], ["skill-item-002"])
            by_path = SELECT_SKILLS.select_skills(vault, skill_path="public/skills/item-002.md")
            self.assertEqual([skill["id"] for skill in by_path], ["skill-item-002"])
            self.assertEqual(SELECT_SKILLS.select_skills(vault, skill_path="public/skills/missing.md"), [])
            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "more than 50"):
                SELECT_SKILLS.select_skills(vault)
            self.assertEqual(SELECT_SKILLS.select_skills(vault, skill_id="skill-absent"), [])
            unrelated = vault / "public/skills/item-054.md"
            unrelated.write_text(unrelated.read_text().replace("version: 1", "version: 0"))
            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "invalid version"):
                SELECT_SKILLS.select_skills(vault, skill_id="skill-item-002")
            unrelated.write_text(unrelated.read_text().replace("version: 0", "version: 1").replace("skill-item-054", "skill-item-002"))
            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "multiple active"):
                SELECT_SKILLS.select_skills(vault, skill_id="skill-item-002")
            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "multiple active"):
                SELECT_SKILLS.select_skills(vault, skill_path="public/skills/item-002.md")
            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "cannot be combined"):
                SELECT_SKILLS.select_skills(vault, skill_id="skill-item-002", skill_path="public/skills/item-002.md")

    def test_exact_id_rejects_invalid_identifiers_and_inactive_skills(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "draft", status="draft")
            self.assertEqual(SELECT_SKILLS.select_skills(vault, skill_id="skill-draft"), [])
            for invalid in ("", "skill-", "skill-X", "skill-a--b", "skill-a/../b", "skill-" + "a" * 257):
                with self.subTest(invalid=invalid), self.assertRaises(SELECT_SKILLS.SkillError):
                    SELECT_SKILLS.select_skills(vault, skill_id=invalid)
            for invalid in ("public/skills/../private.md", "public/skills/nested/item.md", "public/skills/.md"):
                with self.subTest(path=invalid), self.assertRaises(SELECT_SKILLS.SkillError):
                    SELECT_SKILLS.select_skills(vault, skill_path=invalid)

    def test_returns_only_sorted_active_public_summaries(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "zebra")
            write_skill(vault, "public", "draft", status="draft")
            write_skill(vault, "public", "deprecated", status="deprecated")
            write_skill(vault, "public", "superseded", lifecycle="superseded")
            write_skill(vault, "public", "expired", lifecycle="expired")
            write_skill(vault, "public", "alpha", extra="companion: skill-private-account\n")
            bundle = vault / "public" / "skills" / "beta-bundle"
            (bundle / "references").mkdir(parents=True)
            (bundle / "SKILL.md").write_text("not a standalone SOT entry\n", encoding="utf-8")
            (bundle / "references" / "index.md").write_text("sidecar Markdown\n", encoding="utf-8")
            write_skill(vault, "internal", "staff")
            write_skill(vault, "private", "account")

            selected = SELECT_SKILLS.select_skills(vault)

            self.assertEqual([skill["id"] for skill in selected], ["skill-alpha", "skill-zebra"])
            self.assertEqual([skill["path"] for skill in selected], [
                "public/skills/alpha.md",
                "public/skills/zebra.md",
            ])
            self.assertNotIn("companion", selected[0])
            self.assertNotIn("Synthetic body", str(selected))
            self.assertFalse(any("beta-bundle" in skill["path"] for skill in selected))
            self.assertFalse(any("staff" in skill["path"] or "account" in skill["path"] for skill in selected))

    def test_owner_visibility_selects_only_active_skills_at_requested_level(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "public-only")
            write_skill(vault, "internal", "staff")
            write_skill(vault, "internal", "draft", status="draft")
            write_skill(vault, "private", "account")

            internal = SELECT_SKILLS.select_skills(vault, visibility="internal")
            private = SELECT_SKILLS.select_skills(vault, visibility="private")

            self.assertEqual([skill["id"] for skill in internal], ["skill-staff"])
            self.assertEqual([skill["path"] for skill in internal], ["internal/skills/staff.md"])
            self.assertEqual([skill["id"] for skill in private], ["skill-account"])
            self.assertEqual(
                SELECT_SKILLS.select_skills(
                    vault,
                    skill_path="private/skills/account.md",
                    visibility="private",
                )[0]["id"],
                "skill-account",
            )
            for invalid in ("", "owner", "PRIVATE"):
                with self.subTest(visibility=invalid), self.assertRaisesRegex(
                    SELECT_SKILLS.SkillError, "visibility must be public, internal, or private"
                ):
                    SELECT_SKILLS.select_skills(vault, visibility=invalid)

    def test_active_summary_tracks_version_revisions(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            entry = write_skill(vault, "public", "versioned")

            first_summary = SELECT_SKILLS.select_skills(vault)[0]
            entry.write_text(
                entry.read_text(encoding="utf-8").replace("version: 1", "version: 2"),
                encoding="utf-8",
            )
            second_summary = SELECT_SKILLS.select_skills(vault)[0]

            self.assertEqual(first_summary["id"], second_summary["id"])
            self.assertEqual(first_summary["path"], second_summary["path"])
            self.assertEqual(first_summary["version"], "1")
            self.assertEqual(second_summary["version"], "2")
            self.assertNotEqual(first_summary, second_summary)

    def test_malformed_active_metadata_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            entry = write_skill(vault, "public", "invalid")
            entry.write_text(entry.read_text(encoding="utf-8").replace("version: 1", "version: 0"), encoding="utf-8")

            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "invalid version"):
                SELECT_SKILLS.select_skills(vault)

    def test_unknown_lifecycle_or_status_fails_closed(self) -> None:
        for field, value in (("status", "ready"), ("lifecycle", "current")):
            with self.subTest(field=field), tempfile.TemporaryDirectory() as directory:
                vault = Path(directory)
                entry = write_skill(vault, "public", "invalid")
                entry.write_text(
                    entry.read_text(encoding="utf-8").replace(f"{field}: active", f"{field}: {value}"),
                    encoding="utf-8",
                )

                with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "invalid status|invalid lifecycle"):
                    SELECT_SKILLS.select_skills(vault)

    def test_required_skill_lists_and_string_types_are_checked(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            missing = write_skill(vault, "public", "missing")
            missing.write_text(missing.read_text(encoding="utf-8").replace("tools: [gmail.read]\n", ""), encoding="utf-8")
            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "requires tools, agents, and secrets"):
                SELECT_SKILLS.select_skills(vault)

    def test_non_string_summary_metadata_is_rejected_by_selector_and_validator(self) -> None:
        for field in ("title", "description"):
            for value in ("0x10", "1e2", ".inf", "null", "[one, two]", "{name: value}"):
                with self.subTest(field=field, value=value), tempfile.TemporaryDirectory() as directory:
                    vault = Path(directory)
                    entry = write_skill(vault, "public", "numeric")
                    original = "Numeric Skill" if field == "title" else "Synthetic instructions for a test."
                    entry.write_text(
                        entry.read_text(encoding="utf-8").replace(f"{field}: {original}", f"{field}: {value}"),
                        encoding="utf-8",
                    )

                    with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "YAML strings"):
                        SELECT_SKILLS.select_skills(vault)

                    validated = subprocess.run(
                        ["sh", str(ROOT / "build/validate-vault.sh"), "--vault-root", str(vault)],
                        env={**os.environ, "PRJ_ROOT": str(ROOT)},
                        capture_output=True,
                        check=False,
                        text=True,
                    )
                    self.assertNotEqual(validated.returncode, 0, validated.stdout + validated.stderr)
                    self.assertIn(f"{field}:", validated.stdout + validated.stderr)

    def test_malformed_quoted_summaries_are_rejected_by_both_parsers(self) -> None:
        for field in ("title", "description"):
            malformed = (
                '"Synthetic title" "suffix"',
                "'Synthetic title' 'suffix'",
                '"Unclosed summary',
                '"Unknown \\q escape"',
                '"Terminal escape\\',
                "'owner'''s method'",
                "'Check mail''",
            )
            for value in malformed:
                with self.subTest(field=field, value=value), tempfile.TemporaryDirectory() as directory:
                    vault = Path(directory)
                    entry = write_skill(vault, "public", "malformed-summary")
                    valid = "Malformed-Summary Skill" if field == "title" else "Synthetic instructions for a test."
                    entry.write_text(
                        entry.read_text(encoding="utf-8").replace(f"{field}: {valid}", f"{field}: {value}"),
                        encoding="utf-8",
                    )

                    with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "must be YAML strings"):
                        SELECT_SKILLS.select_skills(vault)

                    validated = subprocess.run(
                        ["sh", str(ROOT / "build/validate-vault.sh"), "--vault-root", str(vault)],
                        env={**os.environ, "PRJ_ROOT": str(ROOT)},
                        capture_output=True,
                        check=False,
                        text=True,
                    )
                    self.assertNotEqual(validated.returncode, 0, validated.stdout + validated.stderr)
                    self.assertIn(f"{field}:", validated.stdout + validated.stderr)

    def test_plain_summary_may_end_with_a_quote_character(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            entry = write_skill(vault, "public", "quoted-prose")
            entry.write_text(
                entry.read_text(encoding="utf-8").replace(
                    "Synthetic instructions for a test.", 'Read the page called "Inbox"'
                ),
                encoding="utf-8",
            )

            selected = SELECT_SKILLS.select_skills(vault)
            self.assertEqual(selected[0]["description"], 'Read the page called "Inbox"')

            validated = subprocess.run(
                ["sh", str(ROOT / "build/validate-vault.sh"), "--vault-root", str(vault)],
                env={**os.environ, "PRJ_ROOT": str(ROOT)},
                capture_output=True,
                check=False,
                text=True,
            )
            self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)

    def test_empty_quoted_skill_list_items_are_rejected_in_flow_and_block_forms(self) -> None:
        for value in ('tools: [""]\n', "tools:\n  - ''\n"):
            with self.subTest(value=value), tempfile.TemporaryDirectory() as directory:
                vault = Path(directory)
                entry = write_skill(vault, "public", "empty-item")
                entry.write_text(
                    entry.read_text(encoding="utf-8").replace("tools: [gmail.read]\n", value),
                    encoding="utf-8",
                )

                with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "must not be empty"):
                    SELECT_SKILLS.select_skills(vault)

                validated = subprocess.run(
                    ["sh", str(ROOT / "build/validate-vault.sh"), "--vault-root", str(vault)],
                    env={**os.environ, "PRJ_ROOT": str(ROOT)},
                    capture_output=True,
                    check=False,
                    text=True,
                )
                self.assertNotEqual(validated.returncode, 0, validated.stdout + validated.stderr)
                self.assertIn("tools:", validated.stdout + validated.stderr)

    def test_indented_continuation_after_inline_skill_list_is_rejected_by_both_parsers(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            entry = write_skill(vault, "public", "continued-list")
            entry.write_text(
                entry.read_text(encoding="utf-8").replace(
                    "tools: [gmail.read]\n", "tools: [gmail.read]\n  - browser.shell\n"
                ),
                encoding="utf-8",
            )

            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "list has an unsupported line"):
                SELECT_SKILLS.select_skills(vault)

            validated = subprocess.run(
                ["sh", str(ROOT / "build/validate-vault.sh"), "--vault-root", str(vault)],
                env={**os.environ, "PRJ_ROOT": str(ROOT)},
                capture_output=True,
                check=False,
                text=True,
            )
            self.assertNotEqual(validated.returncode, 0, validated.stdout + validated.stderr)
            self.assertIn("tools:", validated.stdout + validated.stderr)

    def test_yaml_hex_escapes_in_quoted_lists_match_validator(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            entry = write_skill(vault, "public", "escaped")
            entry.write_text(
                entry.read_text(encoding="utf-8").replace("tools: [gmail.read]", 'tools: ["browser\\x2Eshell"]'),
                encoding="utf-8",
            )

            validated = subprocess.run(
                ["sh", str(ROOT / "build/validate-vault.sh"), "--vault-root", str(vault)],
                env={**os.environ, "PRJ_ROOT": str(ROOT)},
                capture_output=True,
                check=False,
                text=True,
            )
            self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
            self.assertEqual(
                [skill["id"] for skill in SELECT_SKILLS.select_skills(vault)],
                ["skill-escaped"],
            )

    def test_adjacent_double_quoted_list_strings_are_rejected_by_both_parsers(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            entry = write_skill(vault, "public", "malformed-quotes")
            entry.write_text(
                entry.read_text(encoding="utf-8").replace(
                    "tools: [gmail.read]", 'tools: ["browser""shell"]'
                ),
                encoding="utf-8",
            )

            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "invalid double-quoted string"):
                SELECT_SKILLS.select_skills(vault)

            validated = subprocess.run(
                ["sh", str(ROOT / "build/validate-vault.sh"), "--vault-root", str(vault)],
                env={**os.environ, "PRJ_ROOT": str(ROOT)},
                capture_output=True,
                check=False,
                text=True,
            )
            self.assertNotEqual(validated.returncode, 0, validated.stdout + validated.stderr)
            self.assertIn("tools: skill requires a string list", validated.stdout + validated.stderr)

    def test_yaml_numeric_list_values_are_rejected_like_the_validator(self) -> None:
        for value in ("0x10", "1e2", ".inf"):
            with self.subTest(value=value), tempfile.TemporaryDirectory() as directory:
                vault = Path(directory)
                entry = write_skill(vault, "public", "numeric")
                entry.write_text(
                    entry.read_text(encoding="utf-8").replace("tools: [gmail.read]", f"tools: [{value}]"),
                    encoding="utf-8",
                )

                with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "must be quoted"):
                    SELECT_SKILLS.select_skills(vault)

    def test_tags_publications_and_optional_sot_fields_are_preserved(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(
                vault,
                "public",
                "with-blocks",
                extra=(
                    "published:\n"
                    "  - target: docs\n"
                    "    url: https://example.invalid/skill\n"
                    "    published_at: 2026-12-03T00:00:00Z\n"
                    f"    source_version: {'a' * 40}\n"
                    "supersedes: [skill-previous]\n"
                    "expires: 2027-12-31\n"
                    "confidence: 0.9\n"
                    "tags:\n"
                    "  - rust\n"
                ),
            )

            validated = subprocess.run(
                ["sh", str(ROOT / "build/validate-vault.sh"), "--vault-root", str(vault)],
                env={**os.environ, "PRJ_ROOT": str(ROOT)},
                capture_output=True,
                check=False,
                text=True,
            )
            self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
            selected = SELECT_SKILLS.select_skills(vault)
            selected_with_records = SELECT_SKILLS.select_skills(vault, include_record=True)

            self.assertEqual([skill["id"] for skill in selected], ["skill-with-blocks"])
            record = selected_with_records[0]["source_record"]
            self.assertEqual(record["tags"], ["rust"])
            self.assertEqual(record["published"], [{
                "target": "docs",
                "url": "https://example.invalid/skill",
                "published_at": "2026-12-03T00:00:00Z",
                "source_version": "a" * 40,
            }])
            self.assertEqual(record["supersedes"], ["skill-previous"])
            self.assertEqual(record["expires"], "2027-12-31")
            self.assertEqual(record["confidence"], 0.9)

    def test_unrepresentable_published_metadata_fails_closed_for_record_delivery(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "bad-publication", extra="published: not-a-list\n")

            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "published field"):
                SELECT_SKILLS.select_skills(vault, include_record=True)

    def test_unknown_frontmatter_fails_closed_for_portable_record_delivery(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "unknown-field", extra="custom_record_field: preserve-me\n")

            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "unsupported frontmatter fields"):
                SELECT_SKILLS.select_skills(vault, include_record=True)

    def test_optional_metadata_uses_the_shared_bundle_schema_validator(self) -> None:
        invalid_publications = (
            ("url", "ftp:/invalid"),
            ("published_at", "yesterday"),
            ("source_version", "a" * 39),
        )
        for field, value in invalid_publications:
            with self.subTest(field=field), tempfile.TemporaryDirectory() as directory:
                vault = Path(directory)
                publication = {
                    "target": "docs",
                    "url": "https://example.invalid/skill",
                    "published_at": "2026-12-03T00:00:00Z",
                    "source_version": "a" * 40,
                }
                publication[field] = value
                extra = (
                    "published:\n"
                    f"  - target: {publication['target']}\n"
                    f"    url: {publication['url']}\n"
                    f"    published_at: {publication['published_at']}\n"
                    f"    source_version: {publication['source_version']}\n"
                )
                write_skill(vault, "public", "bad-publication", extra=extra)

                with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "supported SOT schema"):
                    SELECT_SKILLS.select_skills(vault, include_record=True)

        for field, value in (("expires", "not-a-date"), ("supersedes", "[INVALID-ID]")):
            with self.subTest(field=field), tempfile.TemporaryDirectory() as directory:
                vault = Path(directory)
                write_skill(vault, "public", "bad-optional", extra=f"{field}: {value}\n")

                with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "supported SOT schema"):
                    SELECT_SKILLS.select_skills(vault, include_record=True)

    def test_visibility_must_match_the_public_skill_path(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "mismatch", declared_visibility="private")

            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "does not match public/skills placement"):
                SELECT_SKILLS.select_skills(vault)

    def test_large_skill_body_does_not_exceed_the_frontmatter_limit(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            entry = write_skill(vault, "public", "large-body")
            with entry.open("a", encoding="utf-8") as source_file:
                source_file.write("x" * 70_000)

            selected = SELECT_SKILLS.select_skills(vault)

            self.assertEqual([skill["id"] for skill in selected], ["skill-large-body"])

    def test_secret_like_public_summary_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            entry = write_skill(vault, "public", "invalid")
            entry.write_text(
                entry.read_text(encoding="utf-8").replace(
                    "Synthetic instructions for a test.", "ghp_" + "x" * 24
                ),
                encoding="utf-8",
            )

            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "secret-like"):
                SELECT_SKILLS.select_skills(vault)

    def test_symlinked_skill_path_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            outside = Path(directory).parent / f"{Path(directory).name}-outside.md"
            outside.write_text("---\nid: skill-outside\ntype: skill\n---\n", encoding="utf-8")
            linked = vault / "public/skills/linked.md"
            linked.parent.mkdir(parents=True)
            linked.symlink_to(outside)
            try:
                with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "symlink"):
                    SELECT_SKILLS.select_skills(vault)
            finally:
                outside.unlink(missing_ok=True)

    def test_more_than_fifty_entries_returns_no_partial_list(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            for index in range(51):
                write_skill(vault, "public", f"skill-{index:02}")

            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "no partial list"):
                SELECT_SKILLS.select_skills(vault)

    def write_rule(
        self,
        vault: Path,
        visibility: str,
        name: str,
        lifecycle: str = "active",
        extra: str = "",
    ) -> Path:
        entry = vault / visibility / "rules" / f"{name}.md"
        entry.parent.mkdir(parents=True, exist_ok=True)
        entry.write_text(
            "---\n"
            f"id: rule-{name}\n"
            "type: rule\n"
            f"title: {name.title()} Rule\n"
            "summary: Synthetic rule summary for testing.\n"
            "scope:\n"
            "  languages: [rust]\n"
            "  paths: [src/]\n"
            "created: 2026-12-03\n"
            "modified: 2026-12-03\n"
            "author: manual\n"
            "source_tool: manual\n"
            f"visibility: {visibility}\n"
            f"lifecycle: {lifecycle}\n"
            "always: true\n"
            "enforced_by: [rustfmt, clippy]\n"
            "version: 1\n"
            f"{extra}"
            "---\n\nSynthetic rule body.\n",
            encoding="utf-8",
        )
        return entry

    def write_memory_entry(
        self,
        vault: Path,
        visibility: str,
        name: str,
        entry_type: str = "fact",
        extra: str = "",
    ) -> Path:
        entry = vault / visibility / "memory" / f"{name}.md"
        entry.parent.mkdir(parents=True, exist_ok=True)
        entry.write_text(
            "---\n"
            f"id: {entry_type}-{name}\n"
            f"type: {entry_type}\n"
            f"title: {name.title()} {entry_type.title()}\n"
            "summary: Synthetic memory entry summary for testing.\n"
            "created: 2026-12-03\n"
            "modified: 2026-12-03\n"
            "author: manual\n"
            "source_tool: manual\n"
            f"visibility: {visibility}\n"
            "version: 1\n"
            f"{extra}"
            "---\n\nSynthetic memory body.\n",
            encoding="utf-8",
        )
        return entry

    def test_area_rules_selects_active_rules(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            self.write_rule(vault, "public", "check-email")
            self.write_rule(vault, "public", "format-code")
            self.write_rule(vault, "public", "draft-rule", lifecycle="draft")

            selected = SELECT_SKILLS.select_skills(vault, area="rules")

            ids = {rule["id"] for rule in selected}
            self.assertEqual(ids, {"rule-check-email", "rule-format-code"})
            for rule in selected:
                self.assertEqual(rule["type"], "rule")
                self.assertIn("scope", rule)
                self.assertEqual(rule["path"].split("/")[1], "rules")

    def test_area_rules_rejects_inactive_rules(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            self.write_rule(vault, "public", "check-email")
            self.write_rule(vault, "public", "deprecated-rule", lifecycle="superseded")

            selected = SELECT_SKILLS.select_skills(vault, area="rules")

            ids = {rule["id"] for rule in selected}
            self.assertEqual(ids, {"rule-check-email"})
            self.assertNotIn("rule-deprecated-rule", ids)

    def test_area_memory_selects_active_entries(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            self.write_memory_entry(vault, "public", "project-decision", entry_type="decision")
            self.write_memory_entry(vault, "public", "team-preference", entry_type="preference")
            self.write_memory_entry(vault, "private", "private-fact", entry_type="fact")

            selected = SELECT_SKILLS.select_skills(vault, area="memory")

            ids = {entry["id"] for entry in selected}
            self.assertEqual(ids, {"decision-project-decision", "preference-team-preference"})
            self.assertNotIn("fact-private-fact", ids)

    def test_area_skills_defaults_to_skills(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "check-email")

            selected_default = SELECT_SKILLS.select_skills(vault)
            selected_explicit = SELECT_SKILLS.select_skills(vault, area="skills")

            self.assertEqual(selected_default, selected_explicit)
            self.assertEqual(len(selected_default), 1)
            self.assertEqual(selected_default[0]["id"], "skill-check-email")

    def test_area_visibility_mismatch_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            self.write_rule(vault, "private", "private-rule")
            self.write_rule(vault, "public", "public-rule")

            selected = SELECT_SKILLS.select_skills(vault, visibility="public", area="rules")

            ids = {rule["id"] for rule in selected}
            self.assertEqual(ids, {"rule-public-rule"})
            self.assertNotIn("rule-private-rule", ids)

    def test_area_id_filter(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            self.write_rule(vault, "public", "check-email")
            self.write_rule(vault, "public", "format-code")

            selected = SELECT_SKILLS.select_skills(vault, area="rules", skill_id="rule-format-code")

            self.assertEqual(len(selected), 1)
            self.assertEqual(selected[0]["id"], "rule-format-code")

    def test_area_path_filter(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            self.write_rule(vault, "public", "check-email")

            selected = SELECT_SKILLS.select_skills(
                vault, area="rules", skill_path="public/rules/check-email.md"
            )

            self.assertEqual(len(selected), 1)
            self.assertEqual(selected[0]["id"], "rule-check-email")

    def test_nonexistent_area_returns_empty(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "check-email")

            selected = SELECT_SKILLS.select_skills(vault, area="rules")

            self.assertEqual(selected, [])

    def test_invalid_id_for_rules_area_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            self.write_rule(vault, "public", "check-email")

            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "skill id must start with rule-"):
                SELECT_SKILLS.select_skills(vault, area="rules", skill_id="skill-check-email")

    def test_version_without_id_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "check-email")

            with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "version requires an exact skill id"):
                SELECT_SKILLS.select_skills(vault, version="1")

    def test_invalid_version_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "check-email")

            for bad_version in ("0", "01", "", "abc", "1.0"):
                with self.subTest(version=bad_version):
                    with self.assertRaisesRegex(SELECT_SKILLS.SkillError, "version must be a positive integer"):
                        SELECT_SKILLS.select_skills(vault, skill_id="skill-check-email", version=bad_version)

    def test_version_selects_matching_skill(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "check-email")

            selected = SELECT_SKILLS.select_skills(vault, skill_id="skill-check-email", version="1")
            self.assertEqual(len(selected), 1)
            self.assertEqual(selected[0]["id"], "skill-check-email")
            self.assertEqual(selected[0]["version"], "1")

    def test_version_does_not_match_different_version(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "check-email")
            entry = vault / "public/skills/check-email.md"
            entry.write_text(
                entry.read_text(encoding="utf-8").replace("version: 1", "version: 2"),
                encoding="utf-8",
            )

            selected = SELECT_SKILLS.select_skills(vault, skill_id="skill-check-email", version="1")
            self.assertEqual(selected, [])

            selected = SELECT_SKILLS.select_skills(vault, skill_id="skill-check-email", version="2")
            self.assertEqual(len(selected), 1)
            self.assertEqual(selected[0]["version"], "2")

    def test_same_id_different_versions_without_version_filter_errors(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "check-email")
            second = vault / "public/skills/check-email-v2.md"
            second.write_text(
                "---\n"
                "id: skill-check-email\n"
                "type: skill\n"
                "title: Check Email Skill v2\n"
                "created: 2026-12-03\n"
                "modified: 2026-12-03\n"
                "author: manual\n"
                "source_tool: manual\n"
                "visibility: public\n"
                "lifecycle: active\n"
                "status: active\n"
                "description: Synthetic instructions for a test.\n"
                "tools: [gmail.read]\n"
                "agents: [codex]\n"
                "secrets: [GMAIL_TOKEN]\n"
                "version: 2\n"
                "tags: []\n"
                "---\n\nSynthetic body v2.\n",
                encoding="utf-8",
            )

            with self.assertRaisesRegex(
                SELECT_SKILLS.SkillError,
                "multiple active public skills entries have the requested id",
            ):
                SELECT_SKILLS.select_skills(vault, skill_id="skill-check-email")

    def test_version_selects_only_matching_version(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            vault = Path(directory)
            write_skill(vault, "public", "check-email")
            entry = vault / "public/skills/check-email.md"
            entry.write_text(
                entry.read_text(encoding="utf-8").replace("version: 1", "version: 2"),
                encoding="utf-8",
            )

            selected = SELECT_SKILLS.select_skills(vault, skill_id="skill-check-email", version="2")
            self.assertEqual(len(selected), 1)
            self.assertEqual(selected[0]["version"], "2")


if __name__ == "__main__":
    unittest.main()
