---
id: fact-python-to-rust-inventory
type: fact
title: Python to Rust Inventory
created: 2026-12-15
modified: 2026-12-20
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Python to Rust Inventory

## Status (2026-12-15)

- Source snapshot: `docs/python-to-rust-inventory` at `2504cff` (planning baseline), produced in the source-of-truth
  checkout.
- Purpose: the migration map required by `documentation/python-to-rust-interim-phase.md` and P0 of
  `documentation/kaggle/handoff-plan.md`. Every project-owned Python file is listed with its callers, inputs and
  outputs, platform and security properties, intended Rust replacement, parity needs, and disposition, so ports have no
  drift and no missed caller.
- Method: `git ls-files` for the file set, whole-repo searches for each filename in `.sh`, `.rs`, `.nix`, `.toml`, and
  `.md` files, and a read of every file. No Python was executed and no Python baseline was created. Recorded
  user-reported evidence from `documentation/python-to-rust-interim-phase.md` and `documentation/phase5-work.md` is
  cited as historical evidence only.

## Decisions recorded

- **Decision A (locked):** one shared Rust selector library owns rules and skills selection, used by both the controller
  and `xtask`. No second selector implementation is allowed. Implemented as `controller/selectors` (Phases 1b–2d);
  the `xtask` `select-{skills,rules}` binaries drive that library and the engine calls it in-process.
- **File-count reconciliation:** the Kaggle handoff plan and `python-to-rust-interim-phase.md` describe 16 `build/*.py`
  plus 43 `tests/*.py` (59 files). That count is stale: commits `9edcaab` (port of the rustdoc drivers) and `2504cff`
  (rules-budget and companion ports) deleted 6 `build/*.py` and 4 `tests/*.py`. The current tree tracks
  **50 project Python files: 11 under `build/`, 39 under `tests/`**. The nine retired files are recorded below with
  their Rust replacements; they are not gaps.
- **Third-party runtime evidence:** probes that only exercise the pinned third-party runtimes (Basic Memory, FastEmbed,
  the Pi and Claude agents) are marked `exclude`, following the plan's rule that third-party Python is not ours to port.
  They remain valuable recorded evidence until those integrations are replaced.

## Existing Rust code

Five `build/` files already have Rust code: `check-skill-companion-bodies` (now cut over — companion checks run
in-process via `content::companions`, Python retired) and `public-mirror-content-contract` are
complete, `validate-skill-bundles` is cut over (Rust `content::bundles` + xtask CLI wrapper; the Python file
survives only as Phase-3 public-session payload), and `select-skills`/`select-rules` are folded into the Decision A
library `controller/selectors` with the engine's last selector spawn (`select_manifest_summaries`) cut over
in-process at 2d; their Python files survive only as Phase-3 public-session payload. The controller already carries
the public-session family (`public_session_config`,
`public_session_prepare`, `public_session_transport`, `public_session_owner`, `public_session_client`, and their e2e
tests), which is the counterpart for the Python session helper, supervisor, and relay suites described below.

## Disposition summary

```chart
type: bar
title: Project Python files by disposition
unit: files
Disposition,Build,Tests
Port,10,23
Retire,0,9
Owner decision,1,1
Doc-only,0,1
Exclude,0,5
```

## Rules applied

- `AGENTS.md`: Rust-first scripting, no Python in project code, thin shell launchers, secrets never in repo or logs,
  stage explicit paths, agent-owned git management including pushes.
- Rust rule chain from `notes/public/rules/rust/core.md`: `rule-rust-entry-points`, `rule-rust-error-module`,
  `rule-rust-diagnostics`, `rule-rust-imports`, `rule-rust-preludes`, `rule-rust-readable-code`,
  `rule-rust-code-organization`, `rule-rust-record-integrity`, `rule-rust-testing`, `rule-rust-documentation`,
  `rule-rust-formatting-and-checks`.
- The checkout's sample vault (`notes/public/rules/`) contains `nix`, `rust`, and `shell` rules only; no owner
  documentation-writing rule exists there, so this document follows existing repository documentation conventions and
  ordinary practice.

## `build/` inventory (11 files)

| File | Role | Callers (verified) | Inputs / outputs | Platform / security notes | Rust replacement | Tests / parity needed | Disposition |
|---|---|---|---|---|---|---|---|
| `build/check-skill-companion-bodies.py` | Rejects exact full bodies and substantial excerpts copied from private companions | `content/src/validate.rs`; `tests/vault-commit.sh` | Reads entries TSV and bundle files; writes violations to stdout | Byte bounds (80/160/65,536; 512 files; 16 MiB; depth 16); companion bodies must never reach public output | `content::companions` + xtask `check-skill-companion-bodies` bin (done) | Companion matcher tests in `xtask/tests/companion_matcher.rs`; parity on each rejection case | DONE — cut over in `content::companions`; Python retired |
| `build/prepare-public-generation.py` | Stages and verifies a public Git generation without starting Basic Memory | No code caller; documented operator entry (`documentation/public-broker-operator.md:10`, `documentation/phase5-handoff-2026-12-07.md:35`) | Reads repo, commit, vault path; writes staged mirror and verification result | Bounded (2 GiB archive, 256 MiB file, 100,000 entries, 120 s); does not authenticate the repo or protect output from a same-user process | `engine` `public_stager` (in-process, verifies via `verifier_main_with`) | Tar staging, timeout, and rejection cases in Rust tests | **Retired 2026-12-23** — `build/prepare-public-generation.sh` launcher → `prepare-public-generation` engine bin; all 6 python cases live in `public_stager_tests`; operator guide updated |
| `build/prompt-cache-probe.py` | Opt-in probe measuring a prompt-cache hit against a local Ollama model | Manual opt-in only (historical evidence: `documentation/phase5-work.md:238`) | Reads the published `notes/public/rules/rust/core.md`; two loopback HTTP requests; prints evidence JSON | Loopback only, redirects rejected, no model pull, no credentials, no prompt or model output | None | Cache-hit assertions and HTTP boundary tests | Owner decision: port or retire with approval after equivalent Rust coverage |
| `build/public-mirror-content-contract.py` | Strict parser and comparator for prepared public Markdown | Imported at runtime by `build/verify-public-archive.py:552` via `importlib` | Reads Markdown plus frontmatter; pass/fail per entry | Bounded (256 KiB frontmatter, 10,000 nodes, depth 32); typed YAML values; duplicate keys and unsupported forms fail closed | `xtask` `public-mirror-content-contract` (done; cases ported; `xtask/tests/public_mirror_content_contract.rs`) | Enumerated sample-vault invariant replaces the fixed count | Port; retire only after the verifier cutover |
| `build/public-session-helper.py` | Unrouted draft of a descriptor-backed Basic Memory launcher | `controller/engine/src/vault/public_session_config.rs:239,641`; loaded by `build/public-session-prepare.py:270` | Fixed-argv protocol; mount and user-namespace descriptors; generation and state digests | Linux-only (mount model, Bubblewrap, `unshare`); explicitly not an accepted process boundary or host-secret sandbox; not production | None | Guarded probe (`tests/public-session-helper-guarded-probe.py`) as the specification | Port (P2) with full security parity; highest-risk item |
| `build/public-session-prepare.py` | Prepares one disposable offline Basic Memory index for an explicit public archive | `controller/engine/src/vault/public_session_config.rs:111` | Reads prepared mirror and caller-selected Bubblewrap runtime; writes digests and state receipt | Linux-only; digests bind bytes, they do not authenticate origin or prevent same-user mutation | None | Preparation fixtures and rejection cases | Port (P2) with the public-session family |
| `build/public-session-supervisor.py` | Single-threaded, unrouted process supervisor for the session helper | `controller/engine/src/vault/public_session_client.rs:232`, `public_session_client_e2e.rs:110`, `public_session_owner.rs:785`, `public_session_transport.rs:329`, `vault/mcp.rs:608` | Captures namespace descriptors; passes them to the helper; no shell invocation | Linux-only (`prctl`, `PDEATHSIG`, `CLONE_NEWNS`); process transport only, no isolation guarantee | None | Lifecycle, EOF grace, and cleanup tests; the thread-lifetime PDEATHSIG caveat must carry over | Port (P2) with the public-session family |
| `build/select-rules.py` | Selects active rule entry paths for an explicit project and task context | Retired callers: was `controller/engine/src/vault/broker.rs:1376,1404,9381`; `controller/engine/src/vault/service.rs:1548` | Reads vault rule tree and frontmatter; emits bounded JSON | Secret-pattern guards on rule text; 50-result, byte, and entry bounds; path traversal rejected | `controller/selectors::rules` (Decision A library) | `xtask/tests/select_rules.rs` (10) + `select_rules_parity.rs` (24 case-for-case ports of `tests/select_rules.py`) | Engine cut over 2d; file retained only until Phase 3 (bundled by `public-session-prepare.py`), then retire |
| `build/select-skills.py` | Selects bounded summaries for active public skills | Retired callers: was `controller/engine/src/vault/broker.rs:1377,1405,8606,9382`; `controller/engine/src/vault/service.rs:1549`; loads `validate-skill-bundles.py` at `:404` | Reads skill entries; emits bounded JSON summaries | Secret-pattern guards; area validation; 50-result and byte bounds | `controller/selectors::skills` (Decision A library; `xtask` `select-skills` drives it) | `xtask/tests/select_skills.rs` (8) + `select_skills_parity.rs` (45 case-for-case ports of `tests/select_skills.py`) | Engine cut over 2d (`select_manifest_summaries` now in-process); file retained only until Phase 3 (bundled by `public-session-prepare.py`), then retire |
| `build/validate-skill-bundles.py` | Validates skill bundle directories without treating sidecars as vault entries | `content/src/validate.rs`; `controller/engine/src/vault/skills.rs:1444`; `tests/vault-commit.sh`; `content/tests/validate_vault.rs`; imported by `select-skills.py` | Reads bundle tree; emits violations | Secret-pattern scan; byte, file-count, depth, and time bounds; URL, RFC 3339, JSON, and path checks | `content::bundles` + xtask `validate-skill-bundles` wrapper (done: callers in-process) | Differential goldens vs the Python in `content/tests/bundle_golden.rs` (byte-exact stdout/stderr/exits); message-level suites in the module tests | Port DONE; the Python file survives only as Phase-3 public-session payload (`public-session-prepare.py` bundles it), then retires |
| `build/verify-public-archive.py` | Verifies extracted public archive trees against the pinned Git tree and blobs | Runtime: `controller/engine/src/vault/public_generation.rs:480,597`; shell runner: `build/agent-mirror.sh:436,446,495,502`; test helper: `controller/engine/src/vault/broker.rs:4078`; shell suite: `tests/verify-public-archive.sh:12` | Reads archive tree and manifest; pass/fail with digests | Ancestry, manifest schema, depth, and mount-boundary checks; bounded sizes and timeouts; spawned with a hardened environment (no object replacement, no lazy fetch, no protocol fetch, no terminal prompt); imports the mirror contract at `:552` | None | Archive, manifest, and rejection cases; the runtime import makes this the cutover gate for the contract | Port (P2); unblocks mirror contract and selector runtime ports |

## `tests/` inventory (39 files)

Roles and security properties come from each file's own docstring. "No caller found" means no repository text references
the file; those suites run ad hoc from the checkout. Recorded evidence lives in `documentation/phase5-work.md` only
where cited.

| File | Role | Callers (verified) | Inputs / outputs | Platform / security notes | Rust replacement | Tests / parity needed | Disposition |
|---|---|---|---|---|---|---|---|
| `tests/basic-memory-enumerated-closure-probe.py` | Exercise Basic Memory with only explicitly enumerated Nix store objects | `build/basic-memory-runtime-prototype.nix:51-52` (app and check) | Reads runtime, bubblewrap, model cache, closure manifest; writes synthetic mirror, canaries, and state in temp | Live: pinned Basic Memory plus Nix store closure; bwrap unshares net and pid; long timeouts | None (third-party runtime evidence) | Closure enumeration, indexing, and MCP read evidence | Exclude: third-party runtime evidence, no project-owned Rust behavior |
| `tests/basic-memory-offline-mcp-probe.py` | Exercise Basic Memory indexing and MCP reads with a pinned offline model | `build/basic-memory-runtime-prototype.nix:45-46` | Reads runtime, bubblewrap, model cache; synthetic public and private notes | Live: pinned runtime and model; namespace boundary checks; private canary must never surface | None (third-party runtime evidence) | Indexing and read parity plus private-canary denial | Exclude: third-party runtime evidence |
| `tests/basic-memory-owned-launch-probe.py` | Draft: run Basic Memory through a test-only descriptor-owning Bubblewrap helper | No code caller; documented evidence `documentation/phase5-work.md:262`; imports `tests/mcp_stdio_relay.py:798` | Descriptor handoff, bounded output, canaries | Linux-only; draft, not an accepted launcher; manifest verification races descriptor opening | None; the Rust family is the `controller/engine/src/vault/public_session_*` modules | Descriptor identity, read-only failure, canary checks | Retire with the Rust session family; keep as recorded evidence |
| `tests/basic-memory-owned-topology-integration-probe.py` | Test-only descriptor and topology check before synthetic Basic Memory MCP | No code caller; documented evidence `documentation/phase5-work.md:262`; loads `tests/owned_launch_topology.py:30` and the owned-launch probe | Namespace descriptors, mount topology, MCP result | Linux-only; composes the draft owned-launch fixture; not a production boundary | None; Rust counterpart is `public_session_config.rs` and `public_session_owner.rs` | Topology acceptance and rejection cases | Retire with the Rust session family |
| `tests/bubblewrap-fd-probe.py` | Exercise descriptor-backed mounts on a disposable Linux/Nix fixture | No code caller; documented evidence `documentation/phase5-work.md:259`, `documentation/baseline.md:304` | No arguments; temp dirs, child descriptor inheritance | Linux-only kernel semantics (`pass_fds`, CLOEXEC); no network; offline on a Linux host | None; Rust home would be a `tests/` integration test using `rustix` | Replacement descriptor object, missing-inheritance `EBADF`, bind aliases | Port (small, self-contained kernel-semantics test) |
| `tests/bubblewrap-owned-fd-probe.py` | Exercise a single-threaded Python-to-Bubblewrap descriptor handoff | No code caller; documented evidence `documentation/phase5-work.md:261` | One argument (bwrap path); descriptor identity checks | Linux-only; the `preexec_fn` deadlock caveat is CPython-specific | None; Rust home would be a `tests/` integration test using `rustix` | FD identity recheck, replacement rejection, child closure | Port (needed to guarantee the Rust launcher's descriptor closure) |
| `tests/fastembed-offline-model-probe.py` | Verify the pinned FastEmbed cache with no network in the embedding process | `build/fastembed-model-cache.nix:80-81` | Reads model cache, runtime, bubblewrap; re-execs under bwrap; loopback canary listener | Live: pinned model cache; no-network enforcement in the child | None (third-party model evidence) | Exact file set and byte sizes, offline load failure string | Exclude: third-party model evidence |
| `tests/mcp_stdio_relay.py` | Test-only bounded relay for newline-framed MCP stdio subprocesses | Imported by `tests/test_mcp_stdio_relay.py:12` and `tests/basic-memory-owned-launch-probe.py:798` | In-process `relay_mcp_stdio`; bounded frame and session capture | Relies on CPython private subprocess transport APIs; process-group cleanup | `controller/engine/src/vault/public_session_transport.rs` (frame, exchange, and deadline limits) | Frame, session, stderr, deadline, and blocked-writer cases | Retire after the Rust transport tests cover each case |
| `tests/mount-topology-probe.py` | Observe synthetic directory descriptor mount IDs in a disposable namespace | No code caller; documented evidence `documentation/phase5-work.md:271,272` | No arguments; re-execs itself under `unshare` | Linux-only; reports missing prerequisites as skip (77) | None; Rust home would read `/proc/self/fdinfo` and mountinfo | Alias, replaced-source, and overmount observations | Port (kernel semantics for the Rust topology adapter) |
| `tests/owned_launch_topology.py` | Conservative test-only validation for opened directory and file sources | Imported by `tests/test_owned_launch_topology.py:13`, `tests/topology-owned-launch-namespace-probe.py:22`, `tests/topology-real-runtime-namespace-probe.py:28`, `tests/basic-memory-owned-topology-integration-probe.py:30`; loads `tests/test_topology_model.py:17` | Reads `/proc/self/fd`, fdinfo, mountinfo; returns mount map or raises | Linux procfs dependent; rejects forged paths and device mismatches; point-in-time metadata only | None; real destination is `controller/engine/src/vault/public_session_config.rs` | Capture, rename, FD-reuse, alias, nested, and overlap rejection | Port (reusable; needs a Rust home before the importing probes retire) |
| `tests/owner-broker-live-probe.py` | Run the synthetic live owner-vault broker test with disposable state | `controller/engine/src/vault/service.rs:1844` (`#[ignore]` message names this probe); documented evidence `documentation/phase5-work.md:23,83` | Builds `sot-cli`, creates isolated state dir, runs one ignored cargo test | Live broker; scrubbed `SOT_VAULT_*` and `SOT_CONFIG*` env; 0700 state dir under `/var/tmp` | None; the probe itself launches Rust code | Env scrubbing, isolated state, timeout, and exit propagation | Port (the harness should become a Rust entry point) |
| `tests/phase5-bundle-agent-trials.py` | Have isolated Pi and Claude read one synthetic materialized skill sidecar | `tests/phase5-bundle-agent-trials.sh:4` through its suite; loads `tests/phase5-client-trials.py:13` | Materialized bundle path; one JSON result per client | Live third-party agents (Pi, Claude) plus a local model; bwrap isolation | None (third-party agent evidence) | Correlated sidecar read with a matching successful result | Exclude: third-party agent evidence |
| `tests/phase5-client-trials.py` | Run bounded, isolated Pi and Codex trials against a synthetic public broker | `controller/engine/src/vault/public_session_prepare_e2e.rs:235` (env-gated `SOT_PHASE5_CLIENT_TRIALS`); loaded by `tests/phase5-bundle-agent-trials.py:13`, `tests/phase5-pi-native-skill-refresh.py:25`, `tests/phase5-pi-native-skill-trial.py:19`, `tests/test_phase5_client_trials.py:15` | Launcher and commit argv; JSON trial records | Live agents plus broker; socket validation, bounded traces | None; the Rust counterpart is the gated e2e path | Correlated `skills_select` and `bm_read` exchanges pinned to the commit | Retire (its gated invocation already lives in a Rust e2e test) |
| `tests/phase5-pi-native-skill-refresh.py` | Exercise native Pi skill refresh with a disposable live owner bundle | `controller/engine/src/vault/service.rs:1811-1837` (env-gated `SOT_PHASE5_PI`, `SOT_PHASE5_MODEL`); loads `tests/phase5-client-trials.py` and `tests/phase5-pi-native-skill-trial.py` | PTY session, refresh transcript, JSON result | Live Pi process; pty and timeout bounds | None; the ignored controller test at `service.rs:1843` is the Rust path | Discovery and sidecar read evidence | Retire (the Rust equivalent path already exists) |
| `tests/phase5-pi-native-skill-trial.py` | Verify Pi discovers a synthetic skill and reads its sidecar in isolation | Loaded by `tests/phase5-bundle-agent-trials.py:121-128` (env-gated), `tests/phase5-pi-native-skill-refresh.py:31`, `tests/test_phase5_pi_native_skill_trial.py:8`; documented evidence `documentation/phase5-work.md:55` | Optional bundle path; isolated Pi run; JSON result | Live third-party Pi agent with a local model; bwrap isolation | None (third-party agent evidence) | Trace-correlated discovery and sidecar read | Exclude: third-party agent evidence |
| `tests/phase5-skill-behavior.py` | Exercise the approved skill texts with synthetic tasks and a local Ollama model | No code caller; self-documented command; loaded by `tests/test_phase5_skill_behavior.py:8`; documented evidence `documentation/phase5-work.md:174` | Reads `notes/public/skills`; loopback HTTP to Ollama; JSON per case | Opt-in; local model only; loopback with proxies disabled | None | The pure `validate_commit` and `validate_shell` checks are portable | Doc-only for the live-model driver |
| `tests/prepare-public-session-client-fixture.py` | Prepare pinned runtime inputs for the ignored Rust public MCP host fixture | `controller/engine/src/vault/public_session_client_e2e.rs:205`; loads `tests/public-session-helper-guarded-probe.py:15` | Builds the Nix runtime and model cache; writes `fixture-inputs.json` | Linux-only; requires an unprivileged user, Nix shell, and namespace preflight; exit 77 is the Rust skip signal | None; consumed by the Rust e2e host fixture | Exact key set the Rust test consumes; fail-closed preparation | Port (the Rust e2e host should own fixture building) |
| `tests/prepare-public-session-preparation-fixture.py` | Create pinned runtime inputs and an empty-state synthetic archive for Rust preparation tests | `controller/engine/src/vault/public_session_prepare_e2e.rs:522`; run by `tests/public-broker-cli-guarded-probe.py:36-41`; loads `tests/public-session-helper-guarded-probe.py:16` | Builds runtime inputs; writes `fixture.json` with a refresh generation | Linux-only; dedicated process group and unprivileged guards; SystemExit(77) skip | None; consumed by the Rust preparation e2e test | Key set the Rust test consumes; refresh generation with new canaries | Port (the Rust preparation tests should own fixture building) |
| `tests/public-broker-cli-guarded-probe.py` | Exercise the opt-in CLI public broker with a disposable synthetic vault | No code caller; documented evidence `documentation/public-broker-operator.md:50`, `documentation/phase5-work.md:62`; runs `tests/prepare-public-session-preparation-fixture.py` | Starts `sot-cli --public-broker`; JSON-RPC exchange; retained fixture on failure | Live built CLI and broker; private companion denial checks; synthetic vault only | The product under test is the Rust `sot-cli` broker | Startup, pinned read, denial, materialization, and shutdown behavior | Retire (replace with a Rust integration test for the CLI broker) |
| `tests/public-mirror-content-contract.py` | Synthetic checks for the unintegrated public Markdown contract candidate | `tests/public-mirror-content-contract.sh` (repointed to `cargo test`); loads `build/public-mirror-content-contract.py:15` | Synthetic Markdown cases plus sample-vault enumeration | Bounded; fails closed; no OS or network surface | `xtask` `public-mirror-content-contract` with `xtask/tests/public_mirror_content_contract.rs` | Cases are ported; the enumerated invariant replaces the fixed count | Retire (cases ported; file retained as the specification record) |
| `tests/public-session-helper-guarded-probe.py` | Run the internal public-session helper with synthetic data in private namespaces | Loaded by `tests/prepare-public-session-client-fixture.py:15`, `tests/prepare-public-session-preparation-fixture.py:16`, `tests/test_public_session_helper.py:27`; loads `build/public-session-helper.py:37`; documented evidence `documentation/phase5-work.md:242,244` | Nix-built runtime and model cache; MCP exchange; PASS output | Linux-only; skips only when the namespace preflight is unavailable; pinned package versions; digests are point-in-time | None; the Rust family is the `public_session_*` controller modules | Version pins, closure manifest, tree digests, MCP canaries, bounded capture | Port (its security properties are the specification for the Rust controller code) |
| `tests/select_rules.py` | Unittest suite for `build/select-rules.py` | Was `tests/select-rules.sh:6`; referenced in `ROADMAP.md:256` (historical log) | Loads the Python selector by path; synthetic rule trees | Secret-like summary suppression; symlink rejection; byte bounds | `xtask/tests/select_rules_parity.rs` (24 cases) + `select_rules.rs` (10) | Scope capture, fail-closed parsing, symlink and bound rejections | **Retired 2d** — all 24 cases ported case-for-case (`fn` names mirror the Python names minus `test_`); wrapper `tests/select-rules.sh` retired with it |
| `tests/select_skills.py` | Unittest suite for `build/select-skills.py` | Was `tests/select-skills.sh:6`; documented evidence `documentation/phase5-work.md:239` | Loads the Python selector by path; synthetic skill entries | Secret-like summary fails closed; 50-entry and byte bounds; visibility must match path | `xtask/tests/select_skills_parity.rs` (45 cases) + `select_skills.rs` (8) | Secret-like, bounds, visibility, quoting, both-parsers cross-checks | **Retired 2d** — all 45 cases ported case-for-case (`fn` names mirror the Python names minus `test_`); wrapper `tests/select-skills.sh` retired with it |
| `tests/serving-runtime-probe.py` | Probe an explicitly enumerated synthetic Bubblewrap serving runtime | No code caller; documented evidence `documentation/phase5-work.md:257` | Enumerates a 41-path Python closure; re-exec probes; PASS or skip (77) | Linux-only; unshares net and pid; passed descriptor closed in the child | None; the Rust launcher is `public_session_owner.rs` | Enumeration, read-only bind, cleared environment, closure checks | Retire (one synthetic Python invocation; the Rust launcher needs the equivalent guarantee) |
| `tests/test_mcp_stdio_relay.py` | Behavior tests for the test-only bounded MCP stdio relay | No shell wrapper; documented evidence `documentation/phase5-work.md:263`; imports `tests/mcp_stdio_relay.py` | Real temp child processes; blocked-writer fakes; 12 async tests | Warnings-as-errors on pinned CPython; process groups and pipe flags | `controller/engine/src/vault/public_session_transport.rs` | Frame, deadline, cleanup, and rejection cases | Retire after each case is translated to Rust transport tests |
| `tests/test_owned_launch_topology.py` | Tests for actual-FD capture and conservative topology validation | No shell wrapper; documented evidence `documentation/phase5-work.md:269`; loads `tests/test_topology_model.py:12` and `tests/owned_launch_topology.py:13` | Real temp FDs plus synthetic mount tables; 15 tests | Linux procfs; forged path and device rejection | None | Forged paths, device records, alias, nested, and overlap rejection | Port (the regression set for the Rust topology adapter) |
| `tests/test_phase5_bundle_agent_trials.py` | Check sidecar acceptance requires a correlated successful read result | `tests/phase5-bundle-agent-trials.sh:4`; loads `tests/phase5-bundle-agent-trials.py` | Synthetic event lists; two trace-correlation tests | Pure validation; no live agent or network | None | Pi and Claude trace correlation rules | Port (tiny, pure, project-owned rule) |
| `tests/test_phase5_client_trials.py` | Check that client acceptance requires correlated broker exchanges | No shell wrapper; loads `tests/phase5-client-trials.py` | Fake broker exchanges; mocked trial function | Offline fakes only | None | Correlated read and selection exchanges; isolation assertions | Port (pure correlation contract) |
| `tests/test_phase5_pi_native_skill_trial.py` | Validate that Pi's discovered skill and sidecar reads are trace-correlated | No shell wrapper; loads `tests/phase5-pi-native-skill-trial.py`; documented evidence `documentation/phase5-work.md:55` | Synthetic `message_end` events | Offline validation only | None | Discovery plus correlated sidecar read rules | Port (pure validation logic) |
| `tests/test_phase5_skill_behavior.py` | Test the synthetic real-skill trial's success and failure checks | No shell wrapper; loads `tests/phase5-skill-behavior.py`; documented evidence `documentation/phase5-work.md:174` | Synthetic JSON model outputs | Offline validators only | None | Valid and rejected commit responses; shell response rules | Port (validators only; the live-model driver is doc-only) |
| `tests/test_prepare_public_generation.py` | Exercise explicit public archive staging with disposable Git repositories | `tests/prepare-public-generation.sh:4`; loads `build/prepare-public-generation.py` and `build/verify-public-archive.py` | Disposable Git repos, tar staging output | Hardened Git environment; traversal and `export-ignore` rejection; no network | None; target is the Rust public-generation family | Verified generation, inherited-env rejection, symlink rejection, abbreviated-commit rejection | Port (P2) with the public-generation family |
| `tests/test_prompt_cache_probe.py` | Validator and HTTP-boundary tests for the prompt-cache probe | No shell wrapper; documented evidence `documentation/phase5-work.md:238`; loads `build/prompt-cache-probe.py` | Local HTTP server; byte-identical requests | Loopback only; redirect rejected; no credentials or output | None | Warm-cache acceptance, body identity, redirect rejection | Follows the `prompt-cache-probe` owner decision |
| `tests/test_public_session_helper.py` | Pure contract and cleanup checks for the unrouted public-session helper | No shell wrapper; loads `build/public-session-helper.py` and `tests/public-session-helper-guarded-probe.py` | Mock namespace descriptors; temp state trees; 30 tests | Linux fd and mount checks; synthetic data only | Counterpart exists: `controller/engine/src/vault/public_session_config.rs`, `public_session_client.rs`, `public_session_transport.rs`, `public_session_owner.rs` | Config strictness, receipts, closure manifest, tree digests, launch cleanup, fixed argv | Port (the parity checklist for the Rust controller code) |
| `tests/test_public_session_prepare.py` | Focused unit tests for bounded public-session preparation primitives | No shell wrapper; loads `build/public-session-prepare.py` | Temp dirs, fds, fake processes | Linux fd and namespace primitives; symlink rejection | Counterpart exists: `controller/engine/src/vault/public_session_prepare.rs` and `public_session_prepare_e2e.rs` | Sealed resources, receipts, reaping, cancellation, manifest reader | Port (the parity checklist for the Rust preparation module) |
| `tests/test_public_session_supervisor.py` | Synthetic transport and process-lifecycle tests for the unrouted supervisor | No shell wrapper; loads `build/public-session-supervisor.py`; documented evidence `documentation/phase5-work.md:243,245` | Fake `unshare` and `mount`; pipes; 17 tests | Linux process groups, signal escalation, spawning-thread lifetime | Counterpart exists: `public_session_transport.rs` and the test `public_supervisor_stops_when_its_rust_spawning_thread_exits` | EOF grace, signal deadlines, cleanup attestation, oversized frames | Port (keep the spawning-thread lifetime test; note the frame and stderr differences) |
| `tests/test_topology_model.py` | Synthetic, test-only checks for descriptor-to-mount topology mapping | Loaded by `tests/owned_launch_topology.py:17`, `tests/test_owned_launch_topology.py:12`, `tests/topology-kernel-probe.py:15`, `tests/topology-real-runtime-namespace-probe.py:27`; documented evidence `documentation/phase5-work.md:265,267` | Synthetic mount table strings; 22 fixtures | Mountinfo parsing with escape handling; no kernel access | None | Every fixture as a Rust unit test | Port (pure model; the first target for a Rust topology module) |
| `tests/topology-kernel-probe.py` | Exercise the synthetic mount model against a disposable private namespace | No code caller; documented evidence `documentation/phase5-work.md:268`; loads `tests/test_topology_model.py:15` | Temp bind sources; complete mountinfo capture | Linux-only; capability failures report as skip | None | Sibling binds accepted; alias, nested, and unsupported filesystems rejected | Port (the kernel-level check for the Rust topology module) |
| `tests/topology-owned-launch-namespace-probe.py` | Probe synthetic source, state, and closure mounts against the live topology model | No code caller; documented evidence `documentation/phase5-work.md:270`; loads `tests/owned_launch_topology.py:22` | Disposable user and mount namespace; bind roots | Linux-only; outer namespace descriptor passed through `pass_fds` | None | First-bind skip versus later failure; alias, nested, and overlap rejection | Port (kernel evidence for the Rust topology adapter) |
| `tests/topology-real-runtime-namespace-probe.py` | Exercise actual checkout and Nix closure roots with the live topology model | No code caller; loads `tests/test_topology_model.py:27` and `tests/owned_launch_topology.py:28` | Real checkout and closure roots; JSON plan; re-exec under `unshare` | Linux-only; does not inventory hard links or aliases inside roots | None | Closure link resolution, destination validation, real-root bind cases | Port (or doc-only until a Rust topology adapter exists) |

## Retired record (10 files, evidence in git history)

| File | Former role | Replaced by | Retired in |
|---|---|---|---|
| `build/check-skill-companion-bodies.py` | private-companion disclosure check | `content::companions` (in-process) + xtask bin | companion-body cutover (2b) |
| `build/check-error-exports.py` | rustdoc JSON error-export checker | `xtask` `check-error-exports` | `9edcaab` |
| `build/check-rules-budget.py` | token and byte budget for always-on rules | `xtask` `check-rules-budget` | `2504cff` |
| `build/check-rust-api.py` | public API shape checker | `xtask` `check-rust-api` | `9edcaab` |
| `build/check-rust-entry-points.py` | entry-point shape checker | `xtask` `check-rust-entry-points` | `9edcaab` |
| `build/check-rust-public-prelude.py` | public prelude checker | `xtask` `check-rust-public-prelude` | `9edcaab` |
| `tests/check-error-exports.py` | error-export suite | `tests/check-error-exports.sh` repointed to `cargo test` | `9edcaab` |
| `tests/check-rust-api.py` | API shape suite | `tests/check-rust-api.sh` repointed to `cargo test` | `9edcaab` |
| `tests/check-rust-entry-points.py` | entry-point suite | `tests/check-rust-entry-points.sh` repointed to `cargo test` | `9edcaab` |
| `tests/check-rust-public-prelude.py` | prelude suite | `tests/check-rust-public-prelude.sh` repointed to `cargo test` | `9edcaab` |

## Python outside `*.py` files (follow-up defects)

These are not part of the 50-file scope but violate the Rust-first and thin-launcher rules:

- `controller/engine/src/vault/broker.rs` (`write_client`) generated a Python stdio-to-socket relay
  ("mcp-client") that every installed client executed; **resolved** by the in-binary Rust relay
  `controller/engine/src/vault/relay.rs` behind the `mcp-relay` bin (`controller/engine/src/bin/mcp-relay.rs`),
  reached through the launcher's `#!<app-binary> --mcp-relay` shebang. Client configs stay unchanged
  (`command=<state>/mcp-client`, `args=[]`, token via env). Parity: 3 MiB frame bound, skip invalid
  or `id`-less frames, bearer `authorization` injection, per-frame 600 s reply deadline with retries,
  replies streamed until `\n`, partial replies forwarded as read.
- `build/serve.sh:23-33` ran an inline `python3` port probe; **resolved** by the `xtask` `port-check` bin
  (`cargo run -p xtask --bin port-check -- <port>`), keeping the `ss` → `nc` → probe fallback order and the
  "assuming ports are free" degradation.
- `build/env.sh:46` reported an unqualified `python` toolchain row; **resolved** by relabeling it
  `notediscovery-python`: it queries the pinned third-party NoteDiscovery interpreter only, the same carve-out as
  `build/notediscovery.sh` (`NOTEDISCOVERY_PYTHON` is not ours to port).
- `build/agent-mirror.sh` keeps `python3` for the public-archive verifier surface only: the `ruamel.yaml` version
  gate (`:235`) and the `verify-public-archive.py` call sites (`:364,375,425,433`). All clear when the verifier
  ports with the public-generation family; the earlier `:301` snapshot-handling heredoc is no longer in the tree.

## Verification of this document

- File set: `git ls-files` counted 11 `build/*.py` and 39 `tests/*.py` at the snapshot; the 59-to-50 delta is explained
  by commits `9edcaab` and `2504cff` recorded above.
- Callers: every caller was located by repository text search and cited with file and line, including Nix builder
  scripts and ignored Rust tests. `build/test.sh` discovers only suites with a `tests/*.sh` wrapper; the other Python
  suites run ad hoc and are marked so.
- Limits: this inventory was produced by reading files and history; no Python, shell suite, or cargo command was run for
  it. Gate runs for code ports remain `nix develop -c ./build/check.sh` plus task-specific cargo checks, per the handoff
  plan.
