import importlib.util
import http.server
import json
import os
import sys
import threading
import unittest
from pathlib import Path
from unittest.mock import patch


SCRIPT = Path(__file__).resolve().parents[1] / "build/prompt-cache-probe.py"
SPEC = importlib.util.spec_from_file_location("prompt_cache_probe", SCRIPT)
assert SPEC and SPEC.loader
PROBE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = PROBE
SPEC.loader.exec_module(PROBE)


def sample_payload(cached: int, prompt_count: int = 12) -> dict:
    return {
        "done": True,
        "prompt_eval_count": prompt_count,
        "prompt_eval_cached_count": cached,
        "prompt_eval_duration": 100,
        "load_duration": 50,
    }


class PromptCacheEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.core = b"---\nid: rule-rust-core\n---\nExact published rule bytes.\n"
        self.prompt = PROBE.prompt_bytes(self.core, "synthetic-run-123")
        self.body = PROBE.request_body("fixture:local", self.prompt)

    def test_accepts_identical_request_with_explicit_warm_cache_hit(self):
        cold, warm = PROBE.validate_evidence(
            self.core,
            self.prompt,
            self.body,
            self.body,
            sample_payload(0),
            sample_payload(10),
        )

        self.assertEqual(cold["prompt_eval_cached_count"], 0)
        self.assertEqual(warm["prompt_eval_cached_count"], 10)
        self.assertEqual(json.loads(self.body)["prompt"].encode("utf-8").count(self.core), 1)

    def test_rejects_nonidentical_request_bodies(self):
        with self.assertRaisesRegex(PROBE.EvidenceError, "not byte-identical"):
            PROBE.validate_evidence(
                self.core,
                self.prompt,
                self.body,
                self.body + b" ",
                sample_payload(0),
                sample_payload(10),
            )

    def test_rejects_prompt_that_does_not_embed_exact_source_bytes(self):
        altered_prompt = self.prompt.replace(self.core, self.core.replace(b"Exact", b"Other"))
        altered_body = PROBE.request_body("fixture:local", altered_prompt)
        with self.assertRaisesRegex(PROBE.EvidenceError, "does not contain the exact"):
            PROBE.validate_evidence(
                self.core,
                altered_prompt,
                altered_body,
                altered_body,
                sample_payload(0),
                sample_payload(10),
            )

    def test_rejects_request_body_that_differs_from_the_measured_prompt(self):
        tampered = json.loads(self.body)
        tampered["prompt"] += "changed"
        tampered_body = json.dumps(tampered, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
        with self.assertRaisesRegex(PROBE.EvidenceError, "does not contain the exact probe prompt"):
            PROBE.validate_evidence(
                self.core,
                self.prompt,
                tampered_body,
                tampered_body,
                sample_payload(0),
                sample_payload(10),
            )

    def test_rejects_absent_or_zero_warm_cache_count(self):
        without_count = sample_payload(0)
        del without_count["prompt_eval_cached_count"]
        for payload in (without_count, sample_payload(0)):
            with self.subTest(payload=payload), self.assertRaises(PROBE.EvidenceError):
                PROBE.validate_evidence(
                    self.core,
                    self.prompt,
                    self.body,
                    self.body,
                    sample_payload(0),
                    payload,
                )

    def test_rejects_different_token_counts_and_invalid_metrics(self):
        with self.assertRaisesRegex(PROBE.EvidenceError, "different prompt token counts"):
            PROBE.validate_evidence(
                self.core,
                self.prompt,
                self.body,
                self.body,
                sample_payload(0),
                sample_payload(10, prompt_count=13),
            )
        with self.assertRaisesRegex(PROBE.EvidenceError, "non-negative integer"):
            PROBE.response_metrics(sample_payload(True), "warm")

    def test_model_inventory_requires_an_exact_installed_tag(self):
        names = PROBE.installed_model_names({"models": [{"name": "qwen3:0.6b"}, {"name": "qwen3:4b-instruct"}]})

        self.assertIn("qwen3:0.6b", names)
        self.assertNotIn("qwen3:missing", names)
        with self.assertRaisesRegex(PROBE.EvidenceError, "unexpected response shape"):
            PROBE.installed_model_names({"models": "qwen3:0.6b"})


class PromptCacheTransportTests(unittest.TestCase):
    def test_opener_disables_proxy_configuration(self):
        opener = PROBE._ollama_opener()
        proxy_handlers = [handler for handler in opener.handlers if isinstance(handler, PROBE.DirectProxyHandler)]

        self.assertEqual(len(proxy_handlers), 1)
        self.assertEqual(proxy_handlers[0].proxies, {})

    def test_redirect_is_rejected_before_following_its_location(self):
        hits = []

        class RedirectHandler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                hits.append(self.path)
                self.send_response(302)
                self.send_header("Location", "/redirect-target")
                self.end_headers()

            def log_message(self, _format, *_args):
                pass

        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), RedirectHandler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            local_url = f"http://127.0.0.1:{server.server_port}"
            proxy_env = {
                name: "http://127.0.0.1:1"
                for name in ("HTTP_PROXY", "http_proxy", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy")
            }
            proxy_env.update({"NO_PROXY": "", "no_proxy": ""})
            with patch.dict(os.environ, proxy_env), patch.object(PROBE, "OLLAMA_URL", local_url):
                with self.assertRaisesRegex(PROBE.EvidenceError, "redirects are not allowed"):
                    PROBE.ollama_json("/redirect")
        finally:
            server.shutdown()
            thread.join(timeout=2)
            server.server_close()

        self.assertEqual(hits, ["/redirect"])


if __name__ == "__main__":
    unittest.main()
