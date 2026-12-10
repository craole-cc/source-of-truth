#!/usr/bin/env python3
"""Validate that Pi's discovered skill and sidecar reads are trace-correlated."""

import importlib.util
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("native_skill_trial", Path(__file__).with_name("phase5-pi-native-skill-trial.py"))
TRIAL = importlib.util.module_from_spec(SPEC)
assert SPEC is not None and SPEC.loader is not None
SPEC.loader.exec_module(TRIAL)


class NativeSkillTraceTest(unittest.TestCase):
    def events(self):
        return [
            {
                "type": "message_end",
                "message": {
                    "role": "assistant",
                    "content": [
                        {"type": "toolCall", "id": "load", "name": "read", "arguments": {"path": TRIAL.SKILL_PATH}},
                        {"type": "toolCall", "id": "sidecar", "name": "read", "arguments": {"path": TRIAL.SIDECAR_PATH}},
                    ],
                },
            },
            {
                "type": "message_end",
                "message": {
                    "role": "toolResult",
                    "toolCallId": "load",
                    "toolName": "read",
                    "content": [{"type": "text", "text": "synthetic SKILL.md contents"}],
                    "isError": False,
                },
            },
            {
                "type": "message_end",
                "message": {
                    "role": "toolResult",
                    "toolCallId": "sidecar",
                    "toolName": "read",
                    "content": [{"type": "text", "text": TRIAL.MARKER}],
                    "isError": False,
                },
            },
        ]

    def test_automatic_skill_load_and_sidecar_read_require_correlated_success(self):
        self.assertEqual(
            TRIAL.inspect_trace(self.events()),
            {"loaded_skill_in_response_to_task": True, "read_sidecar_with_matching_marker": True},
        )

    def test_sidecar_marker_in_unrelated_tool_result_does_not_pass(self):
        events = self.events()
        events[2]["message"]["toolCallId"] = "unrelated"
        self.assertFalse(TRIAL.inspect_trace(events)["read_sidecar_with_matching_marker"])

    def test_materialized_bundle_marker_must_be_returned_from_its_reference(self):
        events = self.events()
        events[2]["message"]["content"][0]["text"] = "Synthetic sidecar content."
        self.assertTrue(
            TRIAL.inspect_trace(events, marker="Synthetic sidecar content.")
            ["read_sidecar_with_matching_marker"]
        )
        self.assertFalse(
            TRIAL.inspect_trace(events, marker="different materialized content")
            ["read_sidecar_with_matching_marker"]
        )

    def test_failed_or_wrong_path_reads_do_not_pass(self):
        events = self.events()
        events[0]["message"]["content"][0]["arguments"]["path"] = "/outside/SKILL.md"
        events[2]["message"]["isError"] = True
        checks = TRIAL.inspect_trace(events)
        self.assertFalse(checks["loaded_skill_in_response_to_task"])
        self.assertFalse(checks["read_sidecar_with_matching_marker"])


if __name__ == "__main__":
    unittest.main()
