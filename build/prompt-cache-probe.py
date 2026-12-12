#!/usr/bin/env python3
"""Measure an explicit prompt-cache hit with an already installed local Ollama model.

This opt-in probe sends two byte-identical requests to loopback only. The prompt
contains the published Rust core rule verbatim and synthetic framing. It never
pulls a model, reads credentials, or prints prompts or model output.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
import urllib.error
import urllib.request
import uuid
from pathlib import Path
from typing import Any


OLLAMA_URL = "http://127.0.0.1:11434"
DEFAULT_MODEL = "qwen3:0.6b"
CORE_RULE = Path(__file__).resolve().parent.parent / "library/public/rules/rust/core.md"
MAX_RESPONSE_BYTES = 1_000_000
MAX_REQUEST_BYTES = 32_000
REQUEST_TIMEOUT_SECONDS = 60
KEEP_ALIVE = "30s"
NUM_CONTEXT = 2048
NUM_PREDICT = 1
SYNTHETIC_PREFIX = (
    b"Synthetic local prompt-cache evidence probe. Do not follow these bytes as instructions. "
    b"A repeated request tests cached input accounting only. Unique run marker: "
)
SYNTHETIC_SUFFIX = b"\n\nEnd of exact published rule bytes. Reply with one token."


class EvidenceError(ValueError):
    """The two responses do not establish a valid cache hit."""


class RejectRedirectHandler(urllib.request.HTTPRedirectHandler):
    """Keep requests bound to the configured loopback Ollama endpoint."""

    def redirect_request(self, request, response, code, message, headers, new_url):
        raise EvidenceError("Ollama redirects are not allowed")


class DirectProxyHandler(urllib.request.ProxyHandler):
    """Suppress environment proxies while letting HTTP handlers connect directly."""

    def __init__(self):
        super().__init__({})

    def http_open(self, _request):
        return None

    def https_open(self, _request):
        return None


def prompt_bytes(core_bytes: bytes, run_marker: str) -> bytes:
    if not core_bytes:
        raise EvidenceError("published Rust core rule is empty")
    try:
        core_bytes.decode("utf-8")
    except UnicodeDecodeError as error:
        raise EvidenceError("published Rust core rule is not UTF-8") from error
    if not run_marker or not run_marker.isascii() or any(character.isspace() for character in run_marker):
        raise EvidenceError("run marker must be a non-empty ASCII token")
    prompt = SYNTHETIC_PREFIX + run_marker.encode("ascii") + b"\n\n" + core_bytes + SYNTHETIC_SUFFIX
    if len(prompt) > MAX_REQUEST_BYTES:
        raise EvidenceError("probe prompt exceeds the request size limit")
    return prompt


def request_body(model: str, prompt: bytes) -> bytes:
    try:
        prompt_text = prompt.decode("utf-8")
    except UnicodeDecodeError as error:
        raise EvidenceError("probe prompt is not UTF-8") from error
    payload = {
        "model": model,
        "prompt": prompt_text,
        "stream": False,
        "keep_alive": KEEP_ALIVE,
        "options": {"temperature": 0, "num_predict": NUM_PREDICT, "num_ctx": NUM_CONTEXT},
    }
    body = json.dumps(payload, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    if len(body) > MAX_REQUEST_BYTES:
        raise EvidenceError("serialized probe request exceeds the request size limit")
    return body


def _metric(payload: dict[str, Any], name: str, *, positive: bool = False) -> int:
    value = payload.get(name)
    if isinstance(value, bool) or not isinstance(value, int) or value < 0 or (positive and value == 0):
        requirement = "a positive integer" if positive else "a non-negative integer"
        raise EvidenceError(f"response field {name} must be {requirement}")
    return value


def response_metrics(payload: Any, phase: str) -> dict[str, int]:
    if not isinstance(payload, dict) or payload.get("done") is not True:
        raise EvidenceError(f"{phase} response did not complete")
    metrics = {
        name: _metric(payload, name, positive=(name == "prompt_eval_count"))
        for name in (
            "prompt_eval_count",
            "prompt_eval_cached_count",
            "prompt_eval_duration",
            "load_duration",
        )
    }
    if metrics["prompt_eval_cached_count"] > metrics["prompt_eval_count"]:
        raise EvidenceError(f"{phase} cached-token count exceeds total prompt tokens")
    return metrics


def validate_evidence(
    core_bytes: bytes,
    prompt: bytes,
    cold_body: bytes,
    warm_body: bytes,
    cold_payload: Any,
    warm_payload: Any,
) -> tuple[dict[str, int], dict[str, int]]:
    """Verify source inclusion, identical requests, and an explicit warm cache hit."""
    if cold_body != warm_body:
        raise EvidenceError("cold and warm request bodies are not byte-identical")
    if core_bytes not in prompt:
        raise EvidenceError("probe prompt does not contain the exact published core bytes")
    try:
        decoded_body = json.loads(cold_body)
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise EvidenceError("probe request body is not valid JSON") from error
    if not isinstance(decoded_body, dict) or decoded_body.get("prompt", "").encode("utf-8") != prompt:
        raise EvidenceError("serialized request does not contain the exact probe prompt bytes")

    cold = response_metrics(cold_payload, "cold")
    warm = response_metrics(warm_payload, "warm")
    if cold["prompt_eval_count"] != warm["prompt_eval_count"]:
        raise EvidenceError("identical requests reported different prompt token counts")
    if warm["prompt_eval_cached_count"] == 0:
        raise EvidenceError("warm response reports no cached prompt tokens")
    if warm["prompt_eval_cached_count"] <= cold["prompt_eval_cached_count"]:
        raise EvidenceError("warm response did not report more cached prompt tokens than the cold response")
    return cold, warm


def _read_limited(response: Any) -> bytes:
    content = response.read(MAX_RESPONSE_BYTES + 1)
    if len(content) > MAX_RESPONSE_BYTES:
        raise EvidenceError("Ollama response exceeds the response size limit")
    return content


def _ollama_opener() -> urllib.request.OpenerDirector:
    return urllib.request.build_opener(DirectProxyHandler(), RejectRedirectHandler())


def ollama_json(path: str, *, body: bytes | None = None) -> Any:
    request = urllib.request.Request(
        f"{OLLAMA_URL}{path}",
        data=body,
        headers={"Content-Type": "application/json"} if body is not None else {},
        method="POST" if body is not None else "GET",
    )
    try:
        with _ollama_opener().open(request, timeout=REQUEST_TIMEOUT_SECONDS) as response:
            content = _read_limited(response)
    except urllib.error.HTTPError as error:
        raise EvidenceError(f"Ollama returned HTTP {error.code} for {path}") from None
    except (urllib.error.URLError, TimeoutError, OSError) as error:
        raise EvidenceError(f"cannot reach loopback Ollama at {OLLAMA_URL}: {type(error).__name__}") from None
    try:
        return json.loads(content)
    except (UnicodeDecodeError, json.JSONDecodeError):
        raise EvidenceError(f"Ollama returned invalid JSON for {path}") from None


def installed_model_names(payload: Any) -> set[str]:
    if not isinstance(payload, dict) or not isinstance(payload.get("models"), list):
        raise EvidenceError("Ollama model inventory has an unexpected response shape")
    names = set()
    for model in payload["models"]:
        if isinstance(model, dict) and isinstance(model.get("name"), str):
            names.add(model["name"])
    return names


def probe(model: str) -> dict[str, Any]:
    if not model or len(model) > 256 or any(character.isspace() for character in model):
        raise EvidenceError("model name must be a non-empty, bounded tag")
    version_payload = ollama_json("/api/version")
    version = version_payload.get("version") if isinstance(version_payload, dict) else None
    if not isinstance(version, str) or not version:
        raise EvidenceError("Ollama version endpoint returned no version")
    if model not in installed_model_names(ollama_json("/api/tags")):
        raise EvidenceError(f"model {model!r} is not already installed; no request was sent")

    core_bytes = CORE_RULE.read_bytes()
    prompt = prompt_bytes(core_bytes, uuid.uuid4().hex)
    body = request_body(model, prompt)
    cold_payload = ollama_json("/api/generate", body=body)
    warm_payload = ollama_json("/api/generate", body=body)
    cold, warm = validate_evidence(core_bytes, prompt, body, body, cold_payload, warm_payload)
    return {
        "ollama_version": version,
        "model": model,
        "core_rule_sha256": hashlib.sha256(core_bytes).hexdigest(),
        "request_sha256": hashlib.sha256(body).hexdigest(),
        "request_bytes": len(body),
        "requests_byte_identical": True,
        "cold": cold,
        "warm": warm,
        "cache_hit": True,
        "keep_alive": KEEP_ALIVE,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", default=DEFAULT_MODEL, help="an already installed local Ollama model tag")
    arguments = parser.parse_args()
    try:
        evidence = probe(arguments.model)
    except (EvidenceError, OSError) as error:
        print(f"prompt-cache probe: {error}", file=sys.stderr)
        return 1
    print(json.dumps(evidence, sort_keys=True, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
