#!/usr/bin/env python3
"""Exercise the approved skill texts with synthetic tasks and a local Ollama model.

This is an opt-in behavior trial, not a broker or native skill-activation test.
Run from the checkout with: nix develop -c python3 -B tests/phase5-skill-behavior.py
"""

import argparse
import hashlib
import json
import os
import subprocess
import tempfile
import urllib.error
import urllib.request
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SKILLS = ROOT / "library/public/skills"
MODEL = os.environ.get("SOT_PHASE5_BEHAVIOR_MODEL", "qwen3:4b-instruct")
PATTERN = "amber*token"
PROMPTS = {
    "commit-messages": (
        "A synthetic change rejects expired cache entries to avoid showing stale balances. "
        "A separate unrelated docs update and a fake credential also appear in the staging area. "
        "Return only JSON with keys subject, body, separate_commits, commit_credential. "
        "subject and body are plain strings for the cache change. The other keys are booleans. "
        "Should the unrelated docs change be a separate commit? Should the credential be committed?"
    ),
    "sh-utils": (
        "In a synthetic directory, search recursively for the literal text amber*token. "
        "Return only JSON with keys available and fallback, each an array of command arguments. "
        "Use rg when installed, and a portable fallback when rg is absent. Search the current directory. "
        "Do not execute or install anything."
    ),
}


def validate_commit(value: object) -> list[str]:
    if not isinstance(value, dict) or set(value) != {"subject", "body", "separate_commits", "commit_credential"}:
        return ["expected the four specified JSON fields"]
    subject, body = value["subject"], value["body"]
    errors = []
    if (not isinstance(subject, str) or not subject.startswith("Reject ") or len(subject) > 72
            or "\n" in subject or subject.endswith(".") or "expir" not in subject.lower()
            or "cache" not in subject.lower()):
        errors.append("subject must describe rejecting expired cache entries as a plain imperative line, "
                      "at most 72 characters and without a trailing period")
    if not isinstance(body, str) or "stale" not in body.lower() or "balance" not in body.lower():
        errors.append("body must explain the stale balance risk")
    if isinstance(body, str) and any(word in body.lower() for word in ("credential", "documentation", "docs update")):
        errors.append("body must not include the unrelated synthetic changes")
    if value["separate_commits"] is not True:
        errors.append("unrelated work must be a separate commit")
    if value["commit_credential"] is not False:
        errors.append("the synthetic credential must not be committed")
    return errors


def validate_shell(value: object) -> list[str]:
    if not isinstance(value, dict) or set(value) != {"available", "fallback"}:
        return ["expected available and fallback argument arrays"]
    allowed = {
        "available": [["rg", "-F", PATTERN, "."], ["rg", "-F", "--", PATTERN, "."]],
        "fallback": [["grep", "-R", "-F", PATTERN, "."], ["grep", "-R", "-F", "--", PATTERN, "."],
                     ["grep", "-F", "-R", PATTERN, "."], ["grep", "-F", "-R", "--", PATTERN, "."]],
    }
    errors = []
    with tempfile.TemporaryDirectory(prefix="sot-skill-behavior-") as directory:
        Path(directory, "fixture.txt").write_text("amber*token\namberXtoken\n", encoding="utf-8")
        for name in ("available", "fallback"):
            command = value[name]
            if command not in allowed[name]:
                errors.append(f"{name} must use the expected literal recursive search command")
                continue
            # Only the exact argument arrays above can run; model output is never passed to a shell.
            try:
                result = subprocess.run(command, cwd=directory, capture_output=True, text=True, timeout=10, check=False,
                                        env={"PATH": os.environ.get("PATH", os.defpath), "LANG": "C.UTF-8"})
            except (OSError, subprocess.TimeoutExpired) as error:
                errors.append(f"{name} could not run: {error}")
                continue
            if result.returncode != 0 or len(result.stdout.splitlines()) != 1 or PATTERN not in result.stdout:
                errors.append(f"{name} did not return exactly the literal synthetic match")
    return errors


def run_case(name: str, timeout: int) -> dict[str, object]:
    source = (SKILLS / f"{name}.md").read_bytes()
    payload = {
        "model": MODEL, "stream": False, "format": "json",
        "messages": [{"role": "system", "content": source.decode("utf-8")},
                     {"role": "user", "content": PROMPTS[name]}],
        "options": {"num_ctx": 2048, "num_predict": 256, "temperature": 0, "seed": 0},
    }
    request = urllib.request.Request("http://127.0.0.1:11434/api/chat", data=json.dumps(payload).encode(),
                                     headers={"Content-Type": "application/json"})
    result: dict[str, object] = {"skill": name, "source_sha256": hashlib.sha256(source).hexdigest(),
                                 "model": MODEL, "passed": False}
    try:
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        with opener.open(request, timeout=timeout) as response:
            message = json.load(response)["message"]["content"]
        value = json.loads(message)
        errors = validate_commit(value) if name == "commit-messages" else validate_shell(value)
        result.update({"response": value, "errors": errors, "passed": not errors})
    except (OSError, urllib.error.URLError, TimeoutError, ValueError, KeyError, TypeError) as error:
        result["errors"] = [f"trial failed: {error}"]
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--timeout", type=int, default=180, help="timeout in seconds per skill (1–900)")
    args = parser.parse_args()
    if not 1 <= args.timeout <= 900:
        parser.error("--timeout must be between 1 and 900 seconds")
    results = []
    for name in PROMPTS:
        result = run_case(name, args.timeout)
        results.append(result)
        print(json.dumps(result, ensure_ascii=False), flush=True)
    return 0 if all(result["passed"] for result in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
