#!/usr/bin/env python3
"""Check that client acceptance requires correlated broker exchanges."""

import hashlib
import importlib.util
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("phase5_client_trials", Path(__file__).with_name("phase5-client-trials.py"))
TRIALS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(TRIALS)


class ClientTraceTest(unittest.TestCase):
    def setUp(self):
        self.commit = "a" * 40
        body = "Synthetic skill body."
        self.selection = ("request", {"id": 1, "method": "tools/call", "params": {
            "name": "sot_skills_select", "arguments": {"id": "skill-synthetic"}}})
        self.selection_response = ("response", {"id": 1, "result": {"structuredContent": {
            "snapshot_commit": self.commit, "skills": [{"id": "skill-synthetic", "path": "public/skills/synthetic.md"}]}}})
        self.read = ("request", {"id": 2, "method": "tools/call", "params": {"name": "bm_read", "arguments": {
            "identifier": "public/skills/synthetic.md", "exact_source": True, "expected_snapshot_commit": self.commit}}})
        self.read_response = ("response", {"id": 2, "result": {"content": [{"type": "text", "text": body}],
            "structuredContent": {"snapshot_commit": self.commit, "source_sha256": hashlib.sha256(body.encode()).hexdigest()}}})

    def test_matching_exchanges_succeed(self):
        messages = [self.selection, self.selection_response, self.read, self.read_response]
        self.assertEqual(TRIALS.inspect_messages(messages, self.commit), (True, True, 2))

    def test_read_before_selection_response_is_not_acceptance(self):
        messages = [self.selection, self.read, self.selection_response, self.read_response]
        self.assertEqual(TRIALS.inspect_messages(messages, self.commit), (True, False, 2))

    def test_tampered_read_digest_is_rejected(self):
        self.read_response[1]["result"]["structuredContent"]["source_sha256"] = "0" * 64
        messages = [self.selection, self.selection_response, self.read, self.read_response]
        self.assertEqual(TRIALS.inspect_messages(messages, self.commit), (True, False, 2))

    def test_unmatched_or_error_responses_are_rejected(self):
        self.selection_response[1]["id"] = 3
        self.read_response[1]["result"]["isError"] = True
        messages = [self.selection, self.selection_response, self.read, self.read_response]
        self.assertEqual(TRIALS.inspect_messages(messages, self.commit), (False, False, 2))


if __name__ == "__main__":
    unittest.main()
