---
id: project-engine-port-ledger
type: project
title: Engine port spec working ledger
created: 2026-12-22
modified: 2026-12-29
author: manual
source_tool: codex
visibility: internal
lifecycle: active
tags: [rust, migration]
version: 1
---

# Engine port spec — working ledger (Python → Rust, issue #30)

> Rebuilt 2026-12-22 from the session record after the untracked workspace
> copy (formerly referenced as `docs/engine-port-spec.md`) was lost. It was
> never tracked in git; this copy is committed so it survives on every
> machine. If an older copy surfaces in a backup, merge it here.

Working ledger for the `source-of-truth` engine port: Python `build/` +
`tests/` engine surface → `controller/engine` (Rust). Plan: issue #30
comment `7918172304`. Order: verifier+stager ports → cutover → retire the
5 family .py + 3 bundled .py + `skills.rs:2413/2423/2561` + ledger +

## 30 comment (update `tests/public-mirror-content-contract.sh`) → tests

phase (23 port / 9 retire; `connect.rs:1281`) → VS-Code tail → landing
style → release → #19 → P4 → #22 → #23 → #21.

### Status

- Steps 1–3 committed and pushed (public-session-preparation CLI + 13
  contract tests). Corrections folded in below.
- Step 4–5 ports done: `public_verifier.rs` + `public_stager.rs` in
  `controller/engine/src/vault/`, committed at `dd960e2`; parity fixes at
  `a54d2ed`; fixture mount fix at `1424194`.
- Contracts pinned in-process at `a54d2ed` (12 verifier tests + 8 stager
  tests, `#[cfg(test)]` mods beside the modules).
- TheOracle gate green at `bd669a6`: `cargo test -p engine --lib` =
  **336 passed / 0 failed / 3 ignored** (report
  `test-results/20261222T232341Z.md`, run B skipped).
- Step-6 cutover done: `prepare.rs::run_verifier` now calls the in-process
  `public_verifier` (no Python spawn). The historical process contract
  survives as `verifier_argv`/`verifier_environment` + a thread-local `git`
  environment overlay (`set_git_environment_overlay`) — empty `HOME`, pinned
  Git on `PATH`, `VERIFY_TIMEOUT` outer bound via a bounded join, and the
  same `public snapshot verification failed (…)` text. `index_verified_sources`
  and `index` no longer thread a verifier script path; the broker's
  `run_verifier_process` seam is `#[cfg(test)]`-only and stays until the
  tests phase.
- Next: the retirement wave and tests phase per the order above.

### Bugs found and fixed during the in-process port

Do NOT reintroduce any of these — each is pinned to Python SoT behaviour.

1. **Manifest entry ordering** — `manifest_payload` must globally sort
   entries by raw path bytes (`entries.sort_by(|l, r| l.0.cmp(&r.0))`),
   matching python `sorted(entries, key=entry[0])`, not per-directory
   order.
2. **run() argument pre-check ordering** — `run_with` pre-checks
   `"--verify-entry requires --verify-manifest"` (and batch shape) BEFORE
   touching the repository, matching python `run()` order.
3. **`verify_file` nested ENOTDIR** — `open_relative_file` on a nested
   `--verify-manifest` path must surface the raw OS error ("Not a
   directory"), not a wrapped one.
4. **Test tamper offsets** — commit tamper byte window is `+9`→`+10`,
   vault tamper `+13`→`+14` (digest windows in the fixtures).
5. **`source_budgets()`** — all three prepared-shape limits are sized from
   the SOURCE tree, not the prepared tree.
6. **Missing-file drift message** — accepts the raw
   `"No such file or directory"` alongside the labelled form.
7. **`vault_root_layout` directory manifest** — passing a directory as
   `--verify-manifest` expects `"manifest must be a regular file without
   hard links"`.
8. **rustix API shape** — `Stat` fields (`st_mode` …) are fields, not
   methods; directory fds via `AsFd`, `OwnedFd` threading; no `unsafe` in
   engine (pre-seed `Command` env instead of `CommandExt::pre_exec`).
9. **`thread_local` `Result<u64>`** — the mount-id seam stores plain
   `u64`/fn pointers, not `Result` values.
10. **Fixture placement on tmpfs (found on TheOracle)** —
    `write_manifest` → `ensure_output_parent_outside` fails closed when
    the output's ancestry to `/` crosses a mount boundary (tmpfs `/tmp`
    qualifies). Python behaves identically (its synthetic-mount test pins
    this), so the manifest-writing tests failed under nix-shell `TMPDIR`.
    Fixtures now probe `TMPDIR` → `/var/tmp` → `target/tmp-run` for a
    mount-uniform root (`test_temp_root()`), and
    `rejects_manifest_output_across_a_mount_boundary` pins the rejection
    deterministically via the synthetic mount hook. **The Python suites
    must run with a mount-uniform `TMPDIR` on tmpfs hosts**
    (`TMPDIR=/var/tmp ./tests/verify-public-archive.sh`).

Steps 1–3 corrections (also fixed, keep): entry/path semantics runs,
READDIR + LOCKED-recovery runs added to the contract tests.

11. **`tests/serve.sh` fixture default-vault drift (found on TheOracle's
    first full gate run, 2026-12-23)** — the fixture created
    `${PRJ_ROOT}/library/public`, a leftover from an ancient
    `DEFAULT_VAULT_ROOT = "library"`; the constant is now `"notes"`
    (`Cargo.toml` `[workspace.metadata.vault]`, renamed content→notes in
    `bcb0f67`, the fixture line never followed). Every sub-test that
    starts the app PLAIN (no `--config`) resolved the vault to
    `${PRJ_ROOT}/notes` → missing → `VaultSetupState::Missing` → the app
    correctly served in first-run mode WITHOUT a notes instance →
    `${PRJ_CACHE}/run/notediscovery.env` never written → `awk: fatal` at
    serve.sh:253 (and latent failures in the reuse / stop-during-startup /
    kill-cleanup sub-tests). It went unnoticed because the fixture also
    never isolated config resolution: on machines with a real
    `~/.config/app/config.toml` the plain app silently used the user's
    REAL vault, masking the bug while leaking state. Fix: fixture creates
    `${PRJ_ROOT}/notes/public` and exports
    `APP_CONFIG_HOME=${test_base}/config-home`, so plain starts always
    resolve the test-local default vault on every machine. The app code
    was correct all along — do not "fix" `start_notes`/`probe_vault_setup`
    for this.

#### Test-infra pitfalls (not semantics, still bite)

- Tests live in in-lib `#[cfg(test)]` mods — `#[path]`-included files are
  rejected by the engine lints.
- mcp-relay resolves from the target dir: run `cargo build -p engine
  --bins` before lib tests that spawn it.
- `APP_CONFIG_HOME` must be set for the app-lock tests.
- `public_broker_deadline_bounds_a_slow_archive_verifier` is a wall-clock
  deadline test under bwrap; it needs real cores (passes on TheOracle,
  can fail in the 2-vCPU sandbox).
- No pasted command output in reports — the machine channel is git itself:
  every test run exports `test-results/<stamp>.md` + `latest.md`, commits
  and pushes by default. `build/test.sh` (`.test`) does this for every run
  (`--no-export` opts out; watch mode implies it; `--export` is the
  explicit default); `./build/collect-test-results.sh` keeps its
  engine-lib collection and `--gate` (full `build/test.sh --all`) and the
  same `--export`/`--no-export` surface. `build/test.sh` pins
  `TMPDIR=${APP_TEST_TMPDIR:-/var/tmp}`, which satisfies the manifest
  mount-walk on tmpfs hosts. The report's `## Failure output` section is
  ±6/±30-line windows around each `FAILED|fatal:|panicked at|error:`
  marker (400-line cap, then `## Full output`) — never "first FAILED to
  EOF", which let cargo warning floods bury the real error.

### Parity rules that are NOT bugs (security contract)

- **Fail-closed mount walk** — manifest output ancestry to `/` must share
  one mount identity; any boundary rejects ("manifest output ancestry
  crosses a mount boundary"). Pinned by the shell suite's synthetic-mount
  case and the Rust `rejects_manifest_output_across_a_mount_boundary`.
- **Protected roots** — manifest output must be outside repository,
  source, and mirror roots (dev/ino identity, nofollow).
- **Fail-closed prefixes** — `public/skills/**` ≥ 4 parts byte-equal
  (sot-public bundle rule); `skills/*.md` 2-part `@standalone-skills`
  virtual prefix (SKILL.md + sidecar); `rules/` `.md`-only; `skills/`
  3-part SKILL.md bundles. Inventory covers all 5 prefixes.
- **Prepared-shape tolerances only** — permalink-gain and final-LF-loss
  pass in prepared shape; nothing else drifts.
- **Manifest schema** `sot-public-tree-manifest-v1`; canonical JSON =
  `json.dumps(ensure_ascii=True, sort_keys=True, separators=(",", ":"))`
  - `\n`; digest = sha256(canonical_json(payload)).
- **Limits** — chunk 64K / entries 100K / file 256M / total 2G /
  shape-path 64M / markdown 16M / manifest 16M (32M hard) / MAX_DEPTH
  128. Markdown over-limit label: "source/prepared Markdown exceeds the
  per-file byte limit".
- **State receipt** `sot-basic-memory-state-v2`: 9-key canonical JSON +
  `\n`, `O_EXCL|O_NOFOLLOW` 0600.
- **Error prefix** "public archive verification failed: "; verifier exit
  1 on failure; stager errors carry "+ retained generation: {gen}".
- **Stager contract cases** — excludes private + uncommitted; hostile
  `GIT_DIR` tolerated; tracked symlink → "tracked symlinks exist in the
  committed public/ tree"; export-ignore/export-subst → "export-ignore or
  export-subst affects the committed public tree"; hostile tar
  `public/../escape` → `PreparationError`, no write; short commit →
  "full lowercase Git object ID"; empty selection → "selected vault has
  no public entries by visibility flag".
- **Extraction** — ustar+pax+GNU-L, `public/`-prefixed only, ≤128 parts,
  256M/file 2G total 100K entries, create with `xb`.

### API surfaces (current)

- `public_verifier.rs` (1366-line python = `build/verify-public-archive.py`
  refs 152–1215): `verifier_main(argv) -> i32`,
  `verifier_main_with(argv, &mut dyn Read)`; `parse_args`, `run_with`,
  `read_manifest`, `write_manifest`, `base64_encode`, `git_environment`
  `pub(crate)`; `mount_uniform_ancestry`; `set_directory_mount_id` test
  seam; `hash_blob_with(object_format)` (sha1/sha256).
- `public_stager.rs`: `stager_main(argv) -> i32` → JSON
  {generation, source, mirror, manifest, commit};
  `prepare(&PrepareOptions{repository, commit, vault, parent, git,
  verifier}) -> Result<Generation, PreparationError>`; mkdtemp
  `source-of-truth-memory.{pid}`.
- `prepare.rs` step-6 cutover map: `run_verifier:845`, `read_config:345`
  (64K / 21 fields; NON_PATH_FIELDS = {schema, commit, vault_path,
  manifest_sha256, verifier_timeout_seconds}), `read_manifest:435` (32M
  nofollow), `write_state_receipt:897`, `run_bounded:499`,
  `supervise_preparation:1276`, `run_main:1321`.

### Test baselines

- Engine lib (TheOracle): **336 / 0 / 3** at `bd669a6`
  (`test-results/20261222T232341Z.md`).
- Engine lib (sandbox, 2 vCPU): 335 / 1 / 3 — the 1 is the bwrap
  deadline test, environmental.
- Content: 89. Xtask: 2/2.
- Shell contract `tests/verify-public-archive.sh` (598 ln) and
  `tests/test_prepare_public_generation.py` (111 ln) remain the SoT
  contracts until the retirement wave replaces their runners; fixture
  names include space / `line\nbreak` / `-leading` / `colon:name` /
  `café` / `alternate.MARKDOWN`, plus the skills/example bundle,
  skills/standalone (md + SKILL.md + sidecar.txt), rules/example.md and
  an executable .md (755).

### Phase-3 cutover state map (2026-12-23, verified by reading the code)

The "step-6 cutover" commit `94fe159` covered **only the archive-verifier
seam** (`run_verifier` → `run_verifier_in_process`). The live Python
surface still standing after `94fe159`, each with its Rust port already
in-tree but UNWIRED:

| Live Python site | Rust port (exists, unwired) | Cutover needed |
| --- | --- | --- |
| ~~`public_session_prepare.rs::prepare()` spawns `python3 build/public-session-prepare.py --supervise <unshare>`~~ **CUT OVER (C1)**: `prepare()` now spawns the Rust pipeline itself — the app binary re-enters through the hidden cli route `--public-session-preparation` (same self-exec pattern as `--mcp-relay`; standalone `public-session-prepare` bin added for tests/operator), and `run_main` threads the route marker through both internal re-execs (`supervise_preparation` → `--unshare`, `enter_namespace` → `unshare ... --namespaced`). Live chain verified end-to-end (route → supervise → user-namespace unshare → config read → attested exit 74). Lease/deadline/output bounds/cleanup attestation unchanged. `build/public-session-prepare.py` no longer required to exist at runtime. DELETION of the .py deferred until the ignored `public_session_prepare_e2e` passes on TheOracle against the Rust chain | `run_preparation(config)` in the same file (full topology validation + in-process verifier + `index_verified_sources`) | done (C1); e2e on TheOracle pending |
| `public_session_owner.rs::fixed_command` spawns `runtime_python build/public-session-supervisor.py --helper build/public-session-helper.py ...` | `public_session_supervisor.rs` (`supervisor_main`, bin `public-session-supervisor`) + `public_session_helper.rs` (`_launch` etc.) | wire owner launch onto the Rust supervisor/helper transport |
| `public_session_prepare.rs::prepare_skill_catalog` seals `build/{select-skills,select-rules,validate-skill-bundles}.py` + `rule-projects.json` into memfds and runs the three selectors **inside bwrap** | Decision-A `controller/selectors::{skills,rules}` + `content::bundles` (all byte-pinned by parity suites) | replace the in-bwrap python runs with in-process catalog generation (same call as the verifier cutover: memory safety replaces the sandbox for parser-level risk; every other invariant stays) |
| `public_generation.rs::run_verifier` spawns `python3 build/verify-public-archive.py` — but the module is `expect(dead_code)` ("intentionally unwired until topology is supported"); its callers are broker `mod tests` parity helpers | `public_verifier::verifier_main_with` | switch the dead-code module + broker test helpers to the in-process verifier, then the python can retire |
| `build/agent-mirror.sh:364,375,425,433` runs `python3 verify-public-archive.py` (+ ruamel gate :235) | `verifier_main` (needs a standalone bin/launcher like `prepare-public-generation`) | ship a verifier entry, repoint the 4 sites, retire the python |

Retired already (2026-12-23 wave): the owner broker's
`build/select-skills.py` trusted-resource pin (`a032f94`) and
`build/prepare-public-generation.py` + `tests/test_prepare_public_generation.py`
(`3895380`; operator route = `build/prepare-public-generation.sh` →
`prepare-public-generation` engine bin, verified end-to-end).

Remaining of the "5 family + 3 bundled" retire list after this wave:
`public-session-{helper,prepare,supervisor}.py`, `verify-public-archive.py`,
`public-mirror-content-contract.py` (imported by the python verifier),
`select-rules.py`, `select-skills.py`, `validate-skill-bundles.py` — all
gated on the four cutovers above. Dormant python test fixtures
(`tests/*.py`) that load them retire in the recorded tests wave, not
before. Test-infra notes from the C1 e2e provisioning (2026-12-23, TheOracle =
aarch64 Ubuntu 26.04.1, Oracle Cloud ARM): pinned Nix outputs are now
resolved per-architecture via `pinned_output()` in
`tests/public-session-helper-guarded-probe.py` (a hardcoded
`x86_64-linux` pin can never be realized on aarch64); the host grants
mapped user namespaces to exactly the nix-store `unshare`/`bwrap`
binaries via AppArmor profiles (`/etc/apparmor.d/sot-userns-*`,
`flags=(unconfined)` + `userns,`) because
`kernel.apparmor_restrict_unprivileged_userns=1` denies uid_map writes
to unconfined processes and the whole public-session subsystem is built
on `unshare --user --map-root-user`. `build/verify-public-archive.py`
`compute_selection` now prefers a prebuilt
`target/{debug,release}/public-files` binary (override: `SOT_PUBLIC_FILES`)
over `cargo run` — the probe runs the verifier under a PATH without cargo,
and a nested `cargo run` inside `cargo test` would block on the build
directory lock. KNOWN STALE BRANCH for the tests wave:
`tests/prepare-public-session-preparation-fixture.py` still references the
deleted `build/prepare-public-generation.py` under the opt-in
`APP_PHASE5_ARCHIVE_STAGER=1` branch (default off) — repoint to
`build/prepare-public-generation.sh` or remove. SECURITY INVARIANT REFINEMENT (user-approved Option 2, 2026-12-23):
`parse_mountinfo` no longer rejects a stacked mountpoint anywhere in the
whole namespace table — that rule, inherited byte-for-byte from the
Python helper, made the preparation chain unable to run on ANY stock
systemd host, because systemd's binfmt_misc automount stacks the real
filesystem over its autofs trigger at `/proc/sys/fs/binfmt_misc` from
boot (observed on TheOracle, Ubuntu 26.04.1). The invariant now guards
exactly what it was defending: `assert_chain_unstacked` rejects any
stacked mountpoint on the resolved ancestry chain of each guarded path —
every source path (via `validate_original_sources`) and the private
scratch root (via `capture_topology`) — while stacks elsewhere in the
table are tolerated. Structural parsing stays strict (unique namespace
root, missing parents, escapes, parent cycles); the per-source
at-point stacked check and nested/shadowing check are unchanged; the
byte-identical mountinfo snapshot comparison
(`assert_captured_topology`) is unchanged. Covered by four new unit
tests (binfmt-style off-chain stack tolerated; stack at a source
mountpoint rejected; stack on an ancestry chain rejected; stacked /tmp
scratch chain rejected). DOCUMENTED DIVERGENCE from the retired Python
helper, whose whole-table rejection is not preserved. PORT BUG FIXED via the C1 e2e (2026-12-23): the ported archive
verifier (public_verifier.rs) computed the manifest sha256 over the
canonical payload WITHOUT its trailing newline, while both the retired
Python verifier (`canonical_json` appends "\n") and the Rust stager
(public_manifest.rs `canonical_json` pushes '\n') include it. The
verifier was therefore self-consistent but rejected every manifest
written by the Python verifier or the stager — meaning the live
in-process verification chain would have failed against every real
archive. The digest scope now uses `canonical_json_document` in both
`manifest_document` and `parse_manifest`; a cross-codec regression test
(`manifest_codec_matches_the_stager_and_the_python_digest_scope`) pins
stager-written and Python-written manifests as acceptable. This was a
latent defect of the verifier port itself (present since a54d2ed),
invisible until the e2e crossed a Python-written fixture manifest with
the in-process Rust verifier. SECOND PORT BUG FIXED via the C1 e2e (2026-12-23): `selected_tree_id`
in public_verifier.rs attached every TOP-LEVEL child directory to itself
instead of the root (`None => (&child[..], &child[..])` versus Python's
`child.rpartition(b"/")` yielding an empty parent), so the synthesized
mktree input for the root omitted the rules/skills tree entries and the
verifier computed a wrong `public_tree_id` for EVERY archive with
top-level public directories — i.e. every real archive — and rejected
every genuine manifest as "does not match the trusted Git commit and
complete public tree". Fixed to the rpartition semantics; a regression
test (`selected_tree_id_synthesizes_top_level_directories_into_the_root`)
pins the synthesized root against real Git's own subtree id and was
verified to fail with the bug reinstated. Cross-implementation
verification re-proven in-sandbox: the Rust verifier accepts the
Python-written fixture manifest end-to-end. Debugging note: a stdin-
logging git wrapper poisoned one intermediate fixture manifest with
empty-tree ids (command substitution in the wrapper consumed stdin);
any future mktree interception must keep stdin intact. The python supervisor is also spawned as a test peer by
`mcp.rs:611`, `public_session_client(_e2e).rs`, `public_session_owner.rs:785`,
`public_session_transport.rs:329` — those parity fixtures need a Rust
peer before `public-session-supervisor.py` can be deleted.

12. **Stale private-session record + live registry (found live on
    TheOracle, 2026-12-23)** — `cli --open` against a registered app
    printed the URL from a stale `session.env` and failed with a bare
    `engine::io … Connection refused` when the registered process was not
    actually listening on the recorded private address (a headless
    instance had kept the app registry and its notes service alive for
    four days without a bound desktop listener). The failure was state,
    not code — the running process predated the current tree. `open_local`
    now probes the recorded address first and returns the typed
    `engine::private_session_unreachable` error with the address, the
    source, and an actionable help line ("Retry, or use --restart (or
    --stop) to reset it"). `session.env` is intentionally persistent
    (stable address/token resume across restarts) — do not "fix" that by
    deleting it on stop.

13. **C2 cutover: the public-session pipeline is now Python-free (2026-12-24,
    owner directive "get rid of all local python code")** —
    `build/public-session-supervisor.py`, `build/public-session-helper.py`,
    `build/public-session-prepare.py` and their three Python test ports
    (`tests/test_public_session_{prepare,supervisor,helper}.py`) are DELETED.
    The owner now re-enters the running app binary through hidden CLI routes
    (`--public-session-supervisor`, `--public-session-helper`; the same
    self-exec pattern as `--public-session-preparation`; in the lib test
    profile the standalone bins resolve beside the test executable via
    `process_entry::locate_sibling_bin` with the staleness guard). The
    supervisor's fixed argv dropped `--runtime-python` (the helper reads the
    pinned runtime python from the config JSON, where it remains part of the
    runtime closure); after `--helper <path>` the supervisor inserts the
    route marker `--public-session-helper`, which `helper_main` strips —
    an internal argv evolution between two Rust processes, no compatibility
    surface (the Python helper is deleted). All inline-Python test fixtures
    (fake unshare shims, MCP responder helpers, flooding/sleeping children)
    are replaced by `sot-supervisor-fixtures` roles, including a
    `helper-mcp-canary` whose call record reproduces Python
    `json.dumps(sort_keys=True)` spacing byte-for-byte for the broker
    assertions. The bin staleness tolerance widened 60s -> 30min: a
    same-session workflow links bins first and the lib-test executable
    afterwards, and a full test-profile compile legitimately lands many
    minutes later. Gates: engine lib 343/0/3, supervisor process tests
    17/0, CLI crate clean. Remaining Python: 40 tracked files (selectors,
    verifier/stager pair for agent-mirror.sh, fixture builders, probes,
    the Kaggle notebook) — deletion wave continues per #30.

14. **C4 cutover: the archive verifier and fixture builders run in Rust
    (2026-12-24, continuing the "get rid of all local python code" order)** —
    `build/verify-public-archive.py`, `tests/prepare-public-session-
    preparation-fixture.py`, `tests/prepare-public-session-client-
    fixture.py`, `tests/public-session-helper-guarded-probe.py`,
    `tests/basic-memory-owned-launch-probe.py`,
    `tests/basic-memory-owned-topology-integration-probe.py`, and
    `tests/verify-public-archive.sh` are DELETED (34 tracked Python files
    remain). The archive verifier is now a Rust process: hidden route
    `--public-verifier` (standalone `public-verifier` bin in the lib test
    profile, same self-exec pattern as the rest of the pipeline) with an
    argv contract 1:1 with the historical Python invocation, reading entry/
    batch bodies from stdin. `PublicVerifierRuntime::explicit` dropped its
    interpreter parameter — the resource root remains as the pinned fixed
    code-resource binding (listener resources and the serving-config
    cross-check still depend on it), never as a script location. The
    broker's own test-side verifier runner, slow-verifier deadline case
    (now a slow-git shell adapter), hanging-verifier process-group case
    (now `sot-supervisor-fixtures` `verifier-hang`/`verifier-late-marker`
    roles injected through a thread-local test hook), and its synthetic MCP
    generation peer (role `mcp-generation`) are all Python-free. The
    ignored e2e fixture builders were ported in-process as
    `vault/public_session_fixture.rs`: same synthetic vault bytes, markers,
    Git history, closure enumeration, namespace preflight (fixtures role
    `namespace-preflight` under `unshare(1)`), Basic Memory preparation,
    state receipt, and bound tree digests. The verifier-home isolation
    invariant caught one porting bug during this wave (a test-installed MCP
    role had polluted the isolated home; it now installs beside it).
    `build/agent-mirror.sh` now resolves/builds the `public-verifier` engine
    binary instead of `python3 verify-public-archive.py`. The preparation
    config schema dropped `verifier_python` from both writer and strict
    reader. Gates: engine lib 343/0/3, supervisor process tests 17/0,
    lifecycle/relay green, CLI crate clean. Remaining Python: the three
    bwrap'd selector scripts still sealed into preparation (C3 cut to
    in-process Rust selectors is next), the `agent-mirror.sh` ruamel
    content-contract gate, `prompt-cache-probe.py`, assorted probes and
    phase5 trials, and the Kaggle notebook.

15. **Rust fixture builder confirmed on TheOracle; canonical resource root
    porting bug fixed (2026-12-24)** — the first host run of the in-process
    Rust fixture builder succeeded end-to-end on the aarch64 host (pinned
    Nix outputs, namespace preflight role, synthetic vault + Git history,
    Rust-verifier manifest writing, archive verification in 4.35s). The run
    then failed with `resource root path must be canonical`: the Python
    builder stored `ROOT` resolved while the port stored the raw
    `CARGO_MANIFEST_DIR/../..` path. The builder now canonicalizes the
    resource root before writing the fixture, matching the Python behavior
    and the preparation chain's canonical-path requirement.

16. **Private tmpfs scratch invariant refined — user-approved divergence
    (2026-12-24)** — the e2e chain on TheOracle had reached
    `prepare_tmpfs_scratch`, which failed closed with "private scratch
    layout requires /tmp not to be a mountpoint": stock Ubuntu 26.04 mounts
    /tmp by default, so the retired Python helper's invariant rejected
    unmodified hosts. Owner approved the refinement explicitly (same class
    as the Option-2 divergence). The helper now mounts its private tmpfs
    over /tmp regardless of whether the host had already mounted there —
    the stacking is confined to the private mount namespace, the sandboxed
    server still never sees the host /tmp, and the post-mount check pins
    the operated-path guarantee exactly: exactly one new mount at /tmp and
    the topmost /tmp claim must be this tmpfs (mount-id ordered). The
    scratch-root chain check (`assert_scratch_chain`) correspondingly
    tolerates the helper's own /tmp stack — only when the topmost /tmp
    claim is the private tmpfs — while still rejecting stacked mountpoints
    anywhere else on the chain. Regression tests pin: stacked host /tmp
    accepted, non-tmpfs topmost /tmp rejected, stacked non-/tmp chain point
    rejected. Note: the engine lib suite shows intermittent timing-sensitive
    flakes in unrelated broker stream tests under parallel load (each
    passes in isolation; full-suite runs are green).

17. **Synthetic fixture bundle now conforms to the Agent Skills schema
    (2026-12-24)** — the first TheOracle run to reach the strict skill
    catalog step failed with "unsupported Agent Skills frontmatter field:
    id": the synthetic bundle's SKILL.md, inherited byte-for-byte from the
    retired guarded-probe script, predated the bundle schema and carried
    id/type/visibility in the frontmatter — which both the historical
    Python validator and the in-process Rust validator have always
    rejected. No earlier run had ever exposed this content to the strict
    validator: the Python chain computed its own digests without bundle
    validation, and every Rust-chain run until now died earlier (or was an
    ignored sandbox test). The fixture bundle now writes the documented
    Agent Skills subset (name, description, metadata.sot — vault fields
    live inside the mapping, where they already were), and a regression
    test runs the real `content::bundles::public_records` entry point over
    the exact bundle content so this class fails in the sandbox, not on the
    host. All three sealed selectors (select-skills, validate-skill-bundles
    --public-records, select-rules --catalog) were verified green against
    the full synthetic vault before shipping. The byte-identical legacy
    vault copy inside the helper digest tests is deliberately untouched: it
    pins cross-codec tree digests and never meets the Agent Skills
    validator.

18. **The projection selector now reads bundle `metadata.sot` records —
    documented schema implemented, contradiction resolved (2026-12-24)** —
    the TheOracle run exposed a genuine deadlock in the current system, not
    a fixture bug: the archive projection selects Markdown by top-level
    `visibility` flag (content/src/projection.rs), while the strict Agent
    Skills validator rejects any bundle `SKILL.md` carrying top-level
    `id`/`type`/`visibility` — and the prepare chain runs BOTH over the
    same snapshot file, so no bundle content could ever satisfy both. The
    legacy fixture (top-level flags everywhere, inherited from the retired
    guarded probe) satisfied the projection and was rejected by the
    validator the first time the Rust catalog step actually ran it. The
    resolution implements what schema.md already documents: a bundle's
    frontmatter is the Agent Skills subset with the vault fields inside the
    `metadata.sot` JSON record, whose required entry fields include
    `visibility`. `content::frontmatter` now parses that record when — and
    only when — no top-level `visibility` is present and the file is
    Agent-Skills shaped (`name` + `description` + `metadata.sot`); a
    top-level flag always wins and historical note semantics are unchanged.
    The projection grants record-derived visibility ONLY from the exact
    documented placement `<area>/skills/<name>/SKILL.md` with the record's
    visibility agreeing with the area; a misplaced record fails the whole
    selection closed (new `BundlePlacement` error, same message as the
    validator's placement check), and malformed records (bad JSON, missing
    string id/type/visibility, unknown visibility value) fail closed when
    the route applies. Security note, recorded deliberately: this grants no
    new capability to any party — whoever can write a bundle record can
    already write a top-level visibility flag — it narrows the record route
    to one path-pinned shape and adds a loud misplacement failure where the
    old code silently ignored sot. Gates: content crate green (93 lib, 10
    projection, 43 validator, goldens), engine lib 347/0/3, supervisor
    17/0, lifecycle/relay green, CLI clean. Also removed a stray 16 GiB
    build target directory at the repository root (untracked, from a run
    without the shared CARGO_TARGET_DIR) that had filled the sandbox disk.

19. **Closure-manifest drift diagnostic, stage-instrumented (2026-12-24)** —
    the TheOracle run cleared every earlier layer (fixture builder,
    verification, catalogs including the now-conformant and now-projected
    bundle, Basic Memory project add/index) and then failed with "Nix
    closure manifest changed during index preparation": the store-paths
    file's SHA-256 differs between the prepare chain's first read and its
    post-index re-read. The file is written exactly once by the fixture
    builder, the bwrap'd Basic Memory steps cannot see the config directory
    (HOME=/state/home, BASIC_MEMORY_CONFIG_DIR=/state/config, only /workspace
    and /state are bound), and the bounded reader is deterministic — so the
    writer is not yet identified. The check is now instrumented with
    per-stage fingerprints: the chain asserts the pinned digest before
    project add, after each Basic Memory command, after skill-catalog
    preparation, during index verification, and after the archive verifier,
    and any mismatch reports the stage, both digests, the byte length, and
    the file mtime, so the next host run names the mutating step exactly.

20. **Root cause of the closure-manifest drift found: a digest bug in the
    port, not host behavior (2026-12-24)** — the stage instrumentation added
    in §19 paid off immediately: the TheOracle diagnostic printed the "now"
    value as `2f6e69782f73746f72652f…`, which is the store-paths file
    CONTENT hex-encoded (`/nix/store/…-annotated-doc-0.0.4`), not a
    digest. The original post-index check compared
    `hex_digest(raw_file_bytes)` against the SHA-256 that
    `closure_from_bytes` pins — a comparison that is true for every file on
    every host, so "Nix closure manifest changed during index preparation"
    fired unconditionally the first time any run ever reached the line.
    No run before 2026-12-24 had ever gotten that deep, which is why the
    bug survived C1 and every earlier wave. The fingerprint helper now
    hashes the content before hex-encoding it, matching every other digest
    site in the file (all audited; no other raw-bytes misuse exists), the
    per-stage checks from §19 are kept (they are correct and cheap), and a
    regression test pins the fingerprint to the same SHA-256 the closure
    parser computes and proves a real content change is still detected.

21. **State receipt canonical-JSON bug fixed; first real MCP session
    reached (2026-12-24)** — the TheOracle run completed the ENTIRE
    preparation chain for the first time: fixture builder, archive
    verification, catalogs, Basic Memory project add/index, closure
    checks, state receipt, config binding — and then failed at public MCP
    session startup: the serving helper rejected the generation-bound
    state receipt as "not canonical JSON". Cause: `canonical_json` already
    terminates its output with exactly one newline (matching the
    historical `json.dumps(...) + "\n"` receipt bytes), and the ported
    `write_state_receipt` appended a second one, so the helper's strict
    canonical re-encode never matched the file. The same double-newline
    existed in the prepare bin's stdout result (benign there — the parser
    tolerates trailing whitespace — but byte-parity is restored anyway).
    Both sites now write exactly what Python wrote, and a round-trip
    regression test writes a receipt and reads it back through the helper's
    strict reader, asserting exactly one trailing newline. This shared
    writer also serves the client fixture, so both e2e paths were affected.

22. **All project Python deleted; catalog preparation in-process (2026-12-25)**
    — executing the standing order to remove every local Python file and
    every python3 invocation from build/ and tests/. What changed, in
    security terms:

    - `prepare_skill_catalog` no longer spawns three sealed interpreter
      scripts (`select-skills.py`, `select-rules.py`,
      `validate-skill-bundles.py`) through bwrap with a 30s
      `CATALOG_TIMEOUT`. It now calls the Rust replacements **in-process**
      over the same verified snapshot: `selectors::skills::select::catalog_bytes`,
      `content::bundles::public_records`, and `selectors::rules::select::run`
      with the fixed `build/rule-projects.json` map (still validated as a
      canonical regular file under the resource root). This is strictly
      stronger than the sealed-script design: the catalog code is compiled
      into the already-verified binary instead of being interpreted from
      disk at run time, and the same state files are created (create_new,
      0600, catalog size limit, per-run SHA-256 pins computed fresh from
      the produced bytes). Byte-parity was verified before cutover on a
      synthetic vault: bundle records identical; skill and rule catalogs
      differ only in JSON object key order (Python preserved insertion
      order, serde_json sorts keys; all data values and array order are
      identical, and no consumer compares historical bytes — digests are
      per-run pins and serving already emitted Rust key order). Rust
      output is canonical going forward.
    - Every tracked `*.py` and `*.ipynb` is deleted (33 files: the five
      build/ scripts, 28 tests/ suite files, the phase5 wrapper script,
      and the unreferenced Kaggle notebook). `git ls-files '*.py' '*.ipynb'`
      is empty.
    - The shell suites were rewritten free of inline python3: new xtask
      bins `serve-static` (static HTTP responder replacing the fixture
      `python3 -m http.server`) and `manifest-tamper` (canonical-JSON
      tamper for the mirror regression case); `sed`/`find` replacements
      elsewhere; the agent-mirror manifest-failure injection now intercepts
      the Rust `public-verifier` binary via `SOT_PUBLIC_VERIFIER` instead
      of a fake python3 (the old injection had silently stopped working
      when the verifier flipped to Rust — caught and repaired here).
      The Python-vs-Rust bundle golden test was deleted (its Python
      counterpart no longer exists). The fastembed model-cache Nix file
      dropped its offline-probe app/check, which executed a deleted
      tests/ file; the `package`/`seed` derivations are untouched, so all
      pinned store paths keep their hashes.
    - The inline python3 stub strings were then converted as well, on
      the owner's explicit instruction ("NO python, not even inline"):
      every fake-helper process in the engine and CLI test modules is
      now a `/bin/sh` script — the JSON-lines MCP fixtures in broker,
      connect, mcp, skills, and service; the stalled and slow launchers;
      the CLI synthetic owner broker (its SHA-256 digests computed with
      `sha256sum`, output diffed semantically against the retired
      Python stub before cutover); and the public-generation /
      preparation child fixtures via `sh -c` plus coreutils. The one
      `python3 -c` timestamp restore became `File::set_times`. Two
      stubs precompute their response payloads in Rust test code and
      serve them from data files, so the shell only extracts fields by
      first match (`grep -m 1 -o`). The engine lib suite remains 349
      passed / 0 failed / 3 ignored and the CLI materializer test passes
      against the shell broker. Stale user-facing text claiming the
      validator "requires Python" was reworded: the validator is
      in-process Rust, and its unavailable error now reports that the
      validator did not complete.
    - The python3 that remains is the external-application boundary,
      deliberately: `build/notediscovery.sh`, `docker/Dockerfile` +
      `docker/entrypoint.sh`, and `build/notediscovery.nix` run and
      package the third-party NoteDiscovery Python app (including
      executing the app's own `vendor_assets.py`; its frontend-template
      patch and the Docker entrypoint's package lookup are shell,
      converted from inline python heredocs — the template patch keeps
      the fail-closed exactly-one-block-site guard (an awk three-line
      block count plus a first-occurrence splice; the patched call
      substring also appears at a second, unrelated site upstream, so
      a plain line count would be wrong), with the release-host Nix
      build as its verification);
      `notes/server.rs` defaults `NOTEDISCOVERY_PYTHON` to `python3` for
      the same reason; `build/python.nix` is the pinned tiktoken
      contract for the rules-budget tokenizer check; and the
      public-session config's `runtime_python` field pins the
      interpreter that runs the external basic-memory MCP server in live
      sessions. None of it is project-authored runtime logic. Historical
      comments and the design-patch archive still mention the retired
      scripts by name.
    - The two Basic Memory prototype probes were converted from the
      deleted Python suites to Rust xtask bins
      (`basic-memory-offline-mcp-probe`,
      `basic-memory-enumerated-closure-probe`, sharing
      `basic_memory_probe/common.rs`: sandbox construction, bounded
      capture, and a stdio JSON-RPC MCP client). They are built by Nix
      (`build/basic-memory-probes.nix`, `cargoSetupHook` + vendored
      `cargoHash`) rather than host cargo because the enumerated probe
      re-execs itself inside the closure sandbox — its derivation joins
      the enumerated closure (the exported
      `public-broker-runtime-closure` is unchanged) — and the offline
      probe's namespace child likewise re-execs the probe binary under
      the read-only `/nix/store` bind instead of `python -c`. The former
      `python -c` introspection snippets are gone; the pinned runtime
      Python remains only as the subject executable (`--runtime-python`
      locates the `basic-memory` CLI and anchors the omission test).
      Sandbox-verified: both bins build, unit tests pass (MCP client
      round-trip against a shell stub server, structured-results
      extraction, marker shape), and the namespace-id hidden mode
      matches the host inode values; the full probe runs are Nix checks
      on the release host. The third former probe in
      `fastembed-model-cache.nix` was dropped with the deletion wave and
      is not recreated.
    - Two latent shell bugs were found and fixed while proving the gate:
      `build/serve.sh` signalled process groups with `kill -TERM -- -PGID`,
      which dash's builtin kill rejects ("Illegal number: -") and the
      `|| :` swallowed — on any dash-/bin/sh host `serve_stop` silently
      never killed a managed server, hanging the launcher and every suite
      built on it; the portable form without `--` works under both dash
      and bash. `tests/vault-commit.sh` copied its freshly built
      `validate-vault` from `${source_dir}/target/` regardless of
      `CARGO_TARGET_DIR`, so any environment that relocates the build
      directory (including this sandbox's disk-fill guard) failed the
      suite and re-created a repo-local `target/`; it now honors the
      variable. Verification in the sandbox: 15 of 17 `tests/*.sh` suites
      pass end-to-end; `check-rules-budget` and `dev-shell` require the
      pinned Nix environment (tiktoken cache, nix eval) and can only be
      exercised on the release host.
