#!/usr/bin/env python3
"""Check sidecar acceptance requires a correlated successful read result."""

import importlib.util
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("bundle_trials", Path(__file__).with_name("phase5-bundle-agent-trials.py"))
TRIALS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(TRIALS)


class BundleTraceTest(unittest.TestCase):
    def test_pi_result_must_match_read_call(self):
        events = [{"type":"tool_execution_start", "toolName":"read", "toolCallId":"1", "args":{"path":TRIALS.SIDECAR}},
                  {"type":"tool_execution_end", "toolCallId":"1", "result":{"content":[{"text":TRIALS.MARKER}]}}]
        self.assertTrue(TRIALS.inspect_trace("pi", events))
        events[1]["toolCallId"] = "other"
        self.assertFalse(TRIALS.inspect_trace("pi", events))

    def test_claude_result_must_succeed_and_contain_sidecar(self):
        events = [{"type":"assistant", "message":{"content":[{"type":"tool_use", "id":"2", "name":"Read",
                    "input":{"file_path":TRIALS.SIDECAR}}]}},
                  {"type":"user", "message":{"content":[{"type":"tool_result", "tool_use_id":"2", "content":TRIALS.MARKER}]}}]
        self.assertTrue(TRIALS.inspect_trace("claude", events))
        events[1]["message"]["content"][0]["is_error"] = True
        self.assertFalse(TRIALS.inspect_trace("claude", events))


if __name__ == "__main__":
    unittest.main()
