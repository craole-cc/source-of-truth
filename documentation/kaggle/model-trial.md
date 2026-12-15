# Kaggle Model Trial — prompt-cache-probe port

**Purpose:** Decide whether the Kaggle worker earns its keep by porting the same small probe (`build/prompt-cache-probe.py` → `xtask/src/bin/prompt_cache_probe.rs`) with both trial models and comparing results.

## Config cell (paste into notebook cell 1)

```python
REPO_URL = "https://github.com/craole-cc/source-of-truth.git"
BASE_BRANCH = "main"
WORK_BRANCH = "kaggle/model-trial-prompt-cache-probe"

TASK_GOAL = "Port build/prompt-cache-probe.py to a single Rust xtask binary (xtask/src/bin/prompt_cache_probe.rs) using only the Rust standard library, preserving the exact prompt-cache evidence behavior and its unit tests."

TASK_SCOPE = "In scope: xtask/src/bin/prompt_cache_probe.rs (new file) plus its unit tests, porting build/prompt-cache-probe.py behavior — two byte-identical loopback HTTP POSTs to a local Ollama server at 127.0.0.1:11434, cache-hit evidence JSON output, redirect/proxy rejection, no prompt or model output printing. Out of scope: any crate beyond std, any path outside ALLOWED_PATHS, any credential or remote call beyond loopback Ollama."

ACCEPTANCE = "git apply --check of changes.patch passes locally; cargo check --workspace and the new prompt_cache_probe tests pass after applying the patch, with no NEW failures beyond the known baseline (see note)."

ALLOWED_PATHS = ["xtask/src/bin/prompt_cache_probe"]

TARGET_FILES = ["build/prompt-cache-probe.py", "tests/test_prompt_cache_probe.py"]

CONTEXT_FILES = ["AGENTS.md", "documentation/kaggle/handoff-plan.md"]

RULE_FILES = ["core.md", "secrets.md", "testing.md"]

USE_GPU_MODEL = True
RUN_SELF_REVIEW = False
MODEL_ID = "Qwen/Qwen3-Coder-30B-A3B-Instruct"
LOAD_IN_4BIT = True
MAX_NEW_TOKENS = 6000
REVIEW_MAX_NEW_TOKENS = 2048
MAX_PROMPT_CHARS = 60000
```

## Run sheet

Run the same brief twice, once per model. Set `MODEL_ID` between runs; everything else unchanged.

| Step | Record |
|------|--------|
| Save Version before fetching output | yes/no |
| `git apply --check kaggle-out/changes.patch` | pass/fail |
| `cargo check --workspace` (local) | pass/fail |
| `cargo test --workspace` (local) | pass/fail |
| Review minutes needed | number |
| FILE block rejected by ALLOWED_PATHS | which path / none |
| FILE block truncated (MAX_NEW_TOKENS) | yes/no |

**Run 1 — Qwen/Qwen3-Coder-30B-A3B-Instruct** (~30B MoE, 4-bit, ~15 GB across both T4s).

**Run 2 — mistralai/Devstral-Small-2-24B-Instruct-2512** (24B dense, 4-bit fits one T4). Caveat: its Mistral docs page is marked deprecated since 2026-02-27; weights remain on Hugging Face.

Per run, note which model produced a compilable, test-passing port in fewer review minutes.

## Decision framing

After both runs, propose which model to keep or whether the worker earns its keep — the owner decides; nothing is decided silently. A first-draft 30B port is not trusted until the local gates (`cargo check --workspace`, `cargo test --workspace`, `nix develop -c ./build/check.sh`) pass.

## Session hygiene

Save Version before fetching output with `kaggle kernels output craole/source-of-truth -p ./kaggle-out`, then stop the session to save GPU quota. Non-model work (inventories, greps, audits) stays local.

**Note on ALLOWED_PATHS and TARGET_FILES:** `ALLOWED_PATHS` uses the prefix without a trailing slash so the notebook's `startswith` check accepts both `xtask/src/bin/prompt_cache_probe.rs` and a `prompt_cache_probe/` subdirectory. `TARGET_FILES` lists only files that exist in the clone (the notebook fails loudly on a missing file); the new `prompt_cache_probe.rs` is created by the model inside the allow-list, not read as input.

**Known baseline:** `cargo test --workspace` is currently red on `main` with 59 `sot-engine` unit-test failures (rename fallout, fix in flight on branch `docs/kaggle-hardening`). Judge the trial against that baseline: the patch must apply, `cargo check --workspace` must pass, the new `prompt_cache_probe` tests must pass, and no new failures may appear. On a healthy main, plain PASS is the bar.