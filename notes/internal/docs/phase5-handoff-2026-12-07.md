---
id: procedure-phase5-handoff-2026-12-07
type: procedure
title: "Phase 5 Handoff: 2026-12-07"
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Phase 5 Handoff: 2026-12-07

## Purpose And Starting Point

Phase 5 is **not complete**. This is a handoff for the owner or another agent, not an acceptance claim. The detailed
sequence and evidence remain in [Phase 5 Work Tracking](phase5-work.md);
[the roadmap](../ROADMAP.md#phase-5-rules-and-skills-core) is the acceptance checklist. The backup branch is
`codex/phase5-unfinished-checkpoint`. The last implementation commit before this handoff is `e45f983`; the handoff and
roadmap update follow it on the same branch. Check `git status`, the remote branch, and current files before making
changes.

The owner requested synthetic fixtures and the sample vault only. Do not access personal vault data or TheOracle. Hermes
is uninstalled: do not test or reinstall it. The Phase 4 fresh-machine gate is excluded from this work; Cursor and
collaboration/HTTP 409 checks remain in Phase 16. The sample is currently the only vault; the real vault is planned for
creation through the app. The owner approved the public commit-message and shell-utility skills and accepted the
identity design baseline. Identity authority and secret injection belong to Phases 8–12. Do not claim same-user or
host-secret isolation, crash-safe descendant teardown, or Phase 5 completion without evidence.

## What Changed

- Pi and Claude each selected and read the same synthetic public skill, and separately selected and read a scoped
  synthetic Rust rule, through the real public broker. The trace verifier checked the returned snapshot pin and source
  digest. Complete host fixtures then exercised reconnect, refresh, and confirmed normal shutdown.
- A corrected synthetic public skill references a private skill under `private/skills/`; a separate host run confirmed
  the public broker denies that path and excludes its marker. These are bounded public-data and restricted-client tests,
  not same-user isolation.
- The CLI materialized a synthetic skill bundle through the dedicated public broker. Sandboxed Pi and Claude each issued
  a read-tool call and received a correlated successful result containing the materialized sidecar. They were explicitly
  directed to read it; automatic native skill activation and refresh were not tested.
- The Linux opt-in command `--public-broker <config.json>` owns the dedicated broker from explicit inputs, reports its
  client launcher, watches for accept-task exit, and handles SIGINT/SIGTERM with normal shutdown. The bounded JSON
  reader rejects symlinks and non-regular or oversized files. [The operator guide](public-broker-operator.md) lists all
  inputs. The ordinary application service does not automatically stage or start this endpoint; the CLI does not expose
  refresh or reconnect. Unconfirmed cleanup and forced termination do not prove escaped descendants were reaped.
- `build/prepare-public-generation.py` stages public Git content for an explicit repository, full commit and vault path,
  rejects unsafe archive entries, and runs the Git manifest verifier. Its failed generation is retained for diagnosis. A
  synthetic host fixture passed with its output. The flake exports `public-broker-runtime-closure`; its Nix check and a
  host MCP probe passed. These inputs are operator-selected and do not authenticate repository or runtime provenance.
- The SOT macro rule now contains its own explicit `source-of-truth` project scope; the compatibility map remains. The
  CLI's root dispatch moved to a focused module and its typed argument errors now pass entry-point, error-export and
  public-prelude rustdoc checks.

## Open Work And Risks

1. **Skill scopes and filtering:** the owner-vault `skills_select` and pinned exact skill reads currently support
   public standalone skills only. The public broker must remain fixed to public content. A local attempt to add
   owner-only `internal` and `private` selection was rolled back before this handoff: its Python selector tests passed,
   but four broker tests failed and the synthetic public-policy dispatch needs a deliberate isolation review. Start from
   the clean tree. Add synthetic tests for each visibility, inactive entries, snapshot pinning, and public rejection
   before routing owner-only access. Do not infer per-agent authorization from skill metadata.
2. **Lifecycle and skill behavior:** the lifecycle process is documented but owner acceptance remains open. With
   `qwen3:4b-instruct`, the commit-message case passed; the shell-utility case failed, adding unrequested flags and
   returning command strings instead of argument arrays. An isolated Claude run of that shell task failed too. A
   `qwen2.5-coder:7b-instruct` trial failed both cases, and that temporary model was removed. Two attempted wording
   revisions also failed and were reverted. The test validator now rejects unrelated synthetic material in commit
   bodies. These results concern the tested model/client paths, not every possible agent.
3. **Prompt caching:** exact source bytes and token-budget checks exist. A local Ollama repeat had a much faster second
   evaluation, but the response did not expose an explicit cache-hit field; this is not proof of provider cache hits.
4. **Validator and mechanical enforcement:** the validator detects bounded exact companion copies, long excerpts and
   some secret patterns, but cannot establish that all sensitive names, paraphrases or short quotes are absent. Rustdoc
   checkers are opt-in and configuration-specific; workspace-wide enforcement and remaining unchecked rules need review.
   The CLI checks passed after its crate-local error module was added. Do not mark universal enforcement from that
   result.
5. **Bundles and production lifecycle:** synthetic broker resources, CLI materialization and explicitly directed
   sidecar reads passed. Native automatic activation, CLI refresh/reconnect and default application integration remain
   open. The CLI currently requires an operator to stage a generation and supply explicit runtime paths; do not replace
   those with ambient host selectors or relax fail-closed checks.
6. **Future work:** removal of the old rule guides depends on the Phase 6 global/project review; identity authority,
   per-agent grants and secret delivery belong to Phases 8–12. Do not silently move other open Phase 5 acceptance to a
   later phase merely to mark it complete.

## Verification And Exclusions

The latest serial controller run passed 154 unit tests and two integration tests, with two host tests ignored and the
entire connection-test module plus Hermes-named tests excluded. The CLI suite passed 14 tests; focused broker lifecycle
tests, workspace build, pinned formatter, and CLI rustdoc checks passed. Ordinary Clippy completed with existing
controller warnings; strict `map_err_ignore` had previously been blocked by two procedural-macro diagnostics. The
archive stager's six tests and the bundle trace tests passed. The opt-in CLI host fixture passed pinned read, digest
check, private denial, bundle materialization and SIGTERM shutdown; its optional agent trial passed both correlated
sidecar reads.

A prior `--skip hermes` filter was insufficient: `connection_checks_accept_the_app_broker` exercises the Hermes
launcher-check function despite its name. This agent accidentally ran that synthetic test in an attempted controller
suite and stopped it after discovering the issue. No Hermes application was run or reinstalled. Continue excluding the
entire `vault::connect::tests::` module, or audit and explicitly select individual tests before running them.

## Suggested Next Step

Start with the owner-only skill selection gap in item 1. Keep the public selector and public catalog structurally
restricted to public entries, exercise private/internal paths only with synthetic records, and independently review the
public dispatch before claiming no disclosure. Then address the remaining checklist items with evidence. Keep the
working tree and published branch status explicit; do not present this backup branch as completed or merge-ready.
