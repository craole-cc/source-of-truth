#!/usr/bin/env python3
"""Test the synthetic real-skill trial's success and failure checks."""

import importlib.util
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("skill_behavior", Path(__file__).with_name("phase5-skill-behavior.py"))
BEHAVIOR = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(BEHAVIOR)


class SkillBehaviorChecks(unittest.TestCase):
    def test_valid_commit_response(self):
        value = {"subject": "Reject expired cache entries", "body": "Avoid stale balances.",
                 "separate_commits": True, "commit_credential": False}
        self.assertEqual(BEHAVIOR.validate_commit(value), [])

    def test_bad_commit_response_is_rejected(self):
        value = {"subject": "**Subject:** Added a change.", "body": "Change cache.",
                 "separate_commits": False, "commit_credential": True}
        self.assertEqual(len(BEHAVIOR.validate_commit(value)), 4)

    def test_commit_body_must_exclude_unrelated_changes(self):
        value = {"subject": "Reject expired cache entries", "body": "Avoid stale balances; include a fake credential.",
                 "separate_commits": True, "commit_credential": False}
        self.assertIn("body must not include the unrelated synthetic changes", BEHAVIOR.validate_commit(value))

    def test_search_commands_run_only_against_fixture(self):
        value = {"available": ["rg", "-F", "--", BEHAVIOR.PATTERN, "."],
                 "fallback": ["grep", "-R", "-F", "--", BEHAVIOR.PATTERN, "."]}
        self.assertEqual(BEHAVIOR.validate_shell(value), [])

    def test_unapproved_command_is_rejected(self):
        value = {"available": ["sh", "-c", "exit 0"], "fallback": []}
        self.assertEqual(len(BEHAVIOR.validate_shell(value)), 2)


if __name__ == "__main__":
    unittest.main()
