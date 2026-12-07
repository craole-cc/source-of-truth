#!/usr/bin/env python3
"""Check that client acceptance requires correlated broker exchanges."""

import hashlib
import importlib.util
import json
import os
import stat
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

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

    def test_scoped_rule_exchange_requires_matching_source(self):
        body = "Synthetic rule body."
        selection = ("request", {"id": 1, "method": "tools/call", "params": {
            "name": "sot_rules_select", "arguments": {"project": "source-of-truth", "language": "rust"}}})
        selected = ("response", {"id": 1, "result": {"structuredContent": {
            "snapshot_commit": self.commit, "rules": [{"id": "rule-synthetic", "path": "public/rules/synthetic.md"}]}}})
        read = ("request", {"id": 2, "method": "tools/call", "params": {"name": "bm_read", "arguments": {
            "identifier": "public/rules/synthetic.md", "exact_source": True, "expected_snapshot_commit": self.commit}}})
        response = ("response", {"id": 2, "result": {"content": [{"type": "text", "text": body}],
            "structuredContent": {"snapshot_commit": self.commit, "source_sha256": hashlib.sha256(body.encode()).hexdigest()}}})
        self.assertEqual(TRIALS.inspect_messages([selection, selected, read, response], self.commit, "rule"), (True, True, 2))
        read[1]["params"]["arguments"]["expected_snapshot_commit"] = "stale"
        self.assertEqual(TRIALS.inspect_messages([selection, selected, read, response], self.commit, "rule"), (True, False, 2))

    def test_failure_trace_omits_setup_and_bounds_relevant_calls(self):
        messages = [("request", {"id": 100, "method": "tools/list"}),
                    ("response", {"id": 100, "result": {"tools": ["long-list"]}})]
        messages.extend(("request", {"id": i, "method": "tools/call", "text": "x" * 2000}) for i in range(30))
        trace, truncated = TRIALS.compact_trace(messages)
        self.assertTrue(truncated)
        self.assertEqual(len(trace), 12)
        self.assertTrue(all(len(item) < 1220 for item in trace))
        self.assertNotIn("long-list", json.dumps(trace))
        self.assertIn('"id":29', trace[-1])


class ClientIsolationTest(unittest.TestCase):
    def test_socket_is_extracted_from_the_generated_launcher(self):
        socket = f"/tmp/sot-mcp-{os.geteuid()}-{'a' * 24}/broker.sock"
        with tempfile.TemporaryDirectory() as directory:
            launcher = Path(directory) / "launcher"
            launcher.write_text(f"path = os.fsdecode(bytes({list(socket.encode())}))\n", encoding="utf-8")
            with patch.object(Path, "lstat", return_value=SimpleNamespace(st_mode=stat.S_IFSOCK)):
                self.assertEqual(TRIALS.public_broker_socket(launcher), Path(socket))
            launcher.write_text("path = os.fsdecode(bytes([47, 101, 116, 99]))\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                TRIALS.public_broker_socket(launcher)

    def test_codex_mounts_only_synthetic_files_and_runtime_closure(self):
        root = Path("/tmp/sot-synthetic")
        launcher = Path("/var/tmp/synthetic-launcher")
        socket = Path(f"/tmp/sot-mcp-{os.geteuid()}-{'a' * 24}/broker.sock")
        closure = [Path("/nix/store/synthetic-runtime")]
        with patch.object(TRIALS, "public_broker_socket", return_value=socket), \
                patch.object(TRIALS, "nix_closure", return_value=closure), \
                patch.object(Path, "resolve", lambda self, strict=False: self):
            command = TRIALS.isolated_codex_command(root, launcher, Path("/nix/store/codex/bin/codex"), "prompt")
        self.assertIn("--unshare-pid", command)
        self.assertIn("--tmpfs", command)
        self.assertNotIn("/home", command)
        self.assertNotIn("/nix/store", [command[i + 1] for i, value in enumerate(command[:-1]) if value == "--ro-bind"])
        self.assertIn(str(socket), command)
        self.assertIn("/broker/launcher", command)
        self.assertIn("/etc/hosts", command)


    def test_claude_mounts_only_synthetic_files_and_runtime_closure(self):
        root = Path("/tmp/sot-synthetic")
        launcher = Path("/var/tmp/synthetic-launcher")
        socket = Path(f"/tmp/sot-mcp-{os.geteuid()}-{'a' * 24}/broker.sock")
        with patch.object(TRIALS, "public_broker_socket", return_value=socket), \
                patch.object(TRIALS, "nix_closure", return_value=[Path("/nix/store/synthetic-runtime")]), \
                patch.object(Path, "resolve", lambda self, strict=False: self):
            command = TRIALS.isolated_claude_command(root, launcher, Path("/nix/store/claude/bin/claude"), "prompt")
        self.assertIn("--unshare-pid", command)
        self.assertNotIn("/home", command)
        self.assertNotIn("/nix/store", [command[i + 1] for i, value in enumerate(command[:-1]) if value == "--ro-bind"])
        self.assertIn(str(socket), command)
        self.assertIn("--bare", command)
        self.assertIn("--strict-mcp-config", command)
        self.assertEqual(command[command.index("--tools") + 1], "")


if __name__ == "__main__":
    unittest.main()
