---
id: fact-kaggle-gpu-worker
type: fact
title: Kaggle GPU Worker (SOT)
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Kaggle GPU Worker (SOT)

Use a Kaggle GPU notebook as a free, high-power coding worker for Source of Truth. Kaggle does the drafting/review with
a strong model; this machine (orchestrator) applies the real checks, commits, and PRs.

## What you get

- GPU: `GPU T4 x2` (2× NVIDIA T4, 16 GB each, separate cards), ~30 hrs/week shared quota (resets Sat 00:00 UTC).
- Session: up to 12 hrs; interactive sessions idle out (~20 min). There is no pause.

## Roles

- **Kaggle worker (GPU model):** clone/pull repo, read the task + SOT rules, draft code/docs changes, run lightweight
  self-review, produce a patch/diff.
- **Orchestrator (local, this agent):** pick the task, write the brief, review the result, run
  `cargo check --workspace`, `cargo test --workspace`, `nix develop -c ./build/check.sh`, commit, push, open PR.

> `notes/` is public demo/seed content in this repo (renamed from `library/`). Do not put secrets or credentials
> anywhere in the repo or notebook output.

## One-time setup

1. Kaggle account phone-verified; GPU/internet enabled.
2. Create a notebook from `documentation/kaggle/sot-worker.ipynb` (or upload it).
3. Settings: **Accelerator = GPU T4 x2**, **Internet = On**.
4. (Only if the worker will push) Add a Kaggle Secret `GITHUB_TOKEN` with a fine-grained token scoped to
   `craole-cc/source-of-truth` contents read/write. Never print it.

## Per-session flow

1. **Start** the notebook session (GPU on).

2. Set the task brief in the config cell (goal, scope, acceptance).

3. Set `USE_GPU_MODEL = False` for non-model tasks (inventory, audit, docs). Model cells skip; no GPU quota is burned.

4. Run cells in order: GPU check -> clone/pull (branch cut from `main`) -> load rules/context -> load model -> generate
   changes -> diff review.

5. Copy the patch/result back (or let the worker push a branch `kaggle/<task>`).

6. **Local gate (orchestrator):** apply/verify, then run:

   ```sh
   nix develop -c ./build/check.sh
   ```

   plus `cargo check --workspace` / `cargo test --workspace` (or the `cargo xtask` equivalent once ported).

7. **Stop** the session when done. Save Version first. (Stopping saves quota; closing the tab may not.)

## Quota habits

- Turn GPU on only while the model is running; stop the session between work blocks. Non-model tasks set
  `USE_GPU_MODEL = False`.
- Batch questions into one session (reload cost is a few minutes).
- Check remaining quota in Kaggle settings / `kaggle quota`.
- Use Kaggle for model thinking/review/drafting; compile/test locally.

## Task brief template

- **Goal / why:** (ROADMAP item or problem)
- **Scope:** files/areas in, files/areas out
- **Done when:** acceptance + command that must pass
- **Context to load:** relevant files + SOT rules
- **Risks/notes:** style constraints, API/behavior to preserve

## Safety / limits

- No secrets in repo, prompts, logs, or commits. `GITHUB_TOKEN` only via Kaggle Secret.
- Push to a branch, never `main`.
- Model output is untrusted until local checks pass.
- Kaggle free compute is for personal ML/data-science notebook work (no hosted service/endpoint).
