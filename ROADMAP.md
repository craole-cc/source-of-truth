# SOT: Roadmap

SOT is a Git-backed shared memory for humans and AI agents, growing into a durable home for rules, skills, tasks, and
sessions. It is meant to run on your own server as the one place every agent and system reads from, writes to, and
coordinates through.

**How to read this document.** Phases are followed in order except for explicit owner reprioritization. Each is tagged
**\[Core]** (needed for the owner's own use) or **\[Adoption]** (needed only for wider use). Phases 1-3 are carried over
from the previous roadmap and are re-checked in Phase 4. The Phase 4 fresh-machine gate is deferred, and Phase 6
vault-root decoupling is prioritized before the remaining Phase 5 work. Phase 5 must be resumed before Phase 7.
Later phases are planned; vault provisioning has some implementation already. Items marked `[?]` are believed done but
unverified.

**Implementation status (2026-12-15).** The architecture plan's implementation track (configuration/env + renames +
xtask, Visibility + content crate, the `api` store/HTTP surface, tokens + MCP launcher with broker credential gating) is
merged to `main` through PR #18. Cross-cutting UI chrome — shared topnav/footer on every local route, issue #19 — is
open in PR #20 (four commits, gates green) and includes `/docs`; `/presentation` is deferred to issue #21. The next
implementation milestone is public-router auth, sessions, invites, rate limiting, notes proxy, and TLS proxy. Other open
issues from this track: #22 (`check-rust-api` red on a clean checkout) and #23 (format sweep: 114 rustfmt diffs across
44 files). Current state and verified commands live in `notes/internal/docs/shared-topnav-handoff.md` on branch
`ui/shared-topnav`.

**GitHub tracking (2026-12-20).** Each `##` phase in this document is mirrored as a GitHub milestone (Foundations is
closed; Phases 4-16 are open), with issues and pull requests attached retroactively. The interim Python-to-Rust
migration (#30, #31) is tracked under the Phase 4 milestone.

## Branch & release flow (2026-12-31)

`staging` is the review branch; `main` mirrors it and is what `.deploy` builds.

- Work lands by pull request to `staging`. The fast gate (`Fast checks`: rustfmt, clippy, unit tests) must pass, then
  the PR auto-merges. The one dev-environment-bound tokenizer test is skipped there and runs under Fresh Clone instead.
- When Fresh Clone Checks passes on the `staging` tip, `Promote Staging` fast-forwards `main` to that exact commit and
  dispatches Publish App Image, so the published image always comes from a fully checked commit.
- Direct pushes to `staging` are blocked by branch protection; `main` refuses force pushes and deletions. Manually
  dispatching Promote Staging promotes the current `staging` tip as an override.
- `Promote Staging` (like every `workflow_run` workflow) executes the copy on `main`, so edits to that workflow only
  take effect once promoted; the promotion that carries such an edit still runs the old copy, and its Publish dispatch
  may need to be repeated by hand.

## Known-Good State

*Unknown until the verified evidence is summarized here.* Record exactly what works and its limits from
`notes/internal/docs/baseline.md`; this statement does not imply that the deferred Phase 4 fresh-machine gate has
passed.

## Standing Rules

These apply to every phase. A box is not checked until its rules are met.

- **Portability.** Every milestone's acceptance test passes from a fresh clone in a throwaway directory, with no
  dependence on the home directory, personal environment variables, or services already running. Anything
  machine-specific (paths, ports, credentials, tool locations) lives in configuration or environment variables, never in
  code or scripts. Full new-machine tests (fresh VM or container, install from scratch) run at named gates: the end of
  Phase 7, before Phase 12, and before any public release. The Phase 4 fresh-machine gate is deferred by owner direction
  and does not block the prioritized Phase 6 work; Phase 4 remains partial until that gate is completed or explicitly
  retired.
- **Evidence.** A checked box names its evidence: a command, a test, or a file. Compilation, HTTP checks, browser
  acceptance, and deployment are separate evidence.
- **Schema first.** Changes to entry types, frontmatter, or layout update `notes/internal/docs/schema.md`, the
  validator, and the tests in the same change.
- **Cost-aware.** Anything delivered to a model (rules, skills, tool output) has a size budget. Prefer mechanical
  enforcement (formatter, linter, validator) to text a model must read.
- **No secrets in the vault.** Credentials, tokens, and keys never live in any vault entry, at any visibility.
- **Docs ship with the change.** README, schema, and this roadmap stay accurate.

## Decisions

- **Visibility first, then area.** Visibility is a security boundary; type is a convention. The vault is
  `{public,internal,private}/`, and inside each level are `memory/`, `rules/`, and `skills/`. Sharing is one question:
  what is in `public/`. This replaces the earlier type-first idea.
- **Memory, rules, skills, tasks, sessions are distinct.**
  - **Memory:** facts, decisions, procedures, projects, people, preferences. Curated Markdown in Git.
  - **Rules:** standing constraints that apply to everything an agent produces in a scope (for example, all Rust code
    follows the Rust style). Delivered automatically, always in force.
  - **Skills:** things an agent does when relevant (for example, check email). Fetched on demand.
  - **Tasks:** units of work with a state machine, owner, dependencies, and a checkpoint per step. Mutable.
  - **Sessions:** the append-only transcript of one agent's run.
- **Rules are not skills.** A skill an agent may never fetch cannot stop you correcting its code by hand. Rules attach
  by scope (language, path, task type) without the agent choosing to load them.
- **Public may point to private, never contain it.** A public skill can name a private companion for sensitive
  details. It can never embed private content, and the reference must not leak anything sensitive.
- **Secrets stay out.** A skill names a secret; a secret store (sops-nix, already used on TheOracle) supplies it at run
  time.
- **Same repo, same MCP.** Rules and skills live in the vault and are served through the same broker with an area
  filter. A separate repo is an option later: `public/` can be published on its own, and Git can extract paths with
  history.
- **The project uses itself.** SOT's own coding rules become the first vault content, and agents working on this repo
  fetch them from the broker. A small sample vault shipped with the repo keeps a fresh clone working if the broker is
  down.
- **The task owns the checkpoints.** Each step is a durable checkpoint, written before the action (intent) and updated
  after it (outcome). A session is the transcript; a resumed task runs in a new session.
- **The runner writes checkpoints, never the model.** They are ordinary database writes and cost no tokens. Resuming
  from a checkpoint usually saves tokens, because the agent restarts at the first unfinished step.
- **Operational state stays out of the vault.** Tasks and sessions live in a libsql database outside `library/`. It can
  be rebuilt or discarded; the vault cannot. Only decisions and facts worth keeping are promoted into the vault.
- **Projects are not a layer.** A project is a vault entry; tasks carry its slug.
- **Agents propose; humans merge.** Agents never write to the checked-out vault directly. Git is the audit log and the
  undo.
- **The vault location is configurable.** SOT works against an external vault (private repo, local path, server clone)
  as its primary shape. `library/` here becomes a sample vault.
- **Integrate the vault stack.** NoteDiscovery is the human UI and Basic Memory is the agent read index. SOT owns
  rules, skills, orchestration, the write gate, and the operational store.
- **Hosting agents and models comes last.** First, definitions (skills, agent roles) as vault entries. Later, hosting
  and models as workers behind the same interface an outside agent uses. The test: if an agent inside SOT needs a
  back door an outside agent lacks, the boundary has leaked.

## Target Vault Layout

    <vault>/                      # SOT_VAULT_ROOT; library/ in this repo until decoupled
    ├── public/                   # everything here is safe to publish
    │   ├── memory/{decisions,facts,people,preferences,procedures,projects}/
    │   ├── rules/{common,rust,nix,shell}/
    │   ├── skills/
    │   └── _templates/
    ├── internal/                 # same shape; repository users and agents
    └── private/                  # same shape; never exposed to shared interfaces

The validator keeps enforcing that the top-level folder equals the entry's `visibility`.

## Current Components

- **Human UI:** NoteDiscovery, flake-built from pinned tag `v0.36.0`; mounts `library/public/`.
- **Agent memory (read):** Basic Memory (MCP) over a prepared read-only mirror of the committed vault.
- **Canonical store:** `library/` (Markdown, Git-backed, laid out by visibility, then area).
- **`configuration` crate:** vault root, toolchain, app metadata.
- **`controller` crate:** web server, NoteDiscovery, and the read-only agent broker.
- **`interfaces/cli`, `interfaces/web`:** CLI entry point; Topcoat web app and shared content.
- **`build/`:** flake modules and POSIX sh runners (check, test, validate, serve, commit, mirror).
- **Rules today:** scoped Rust entries and a Nix seed under `library/public/rules/`; the original Rust guide was
  removed after the Phase 6 global-versus-project review confirmed its content and any general Nix and shell guidance
  are represented in the vault. The Nix and shell guides there are empty.

## Foundations: Phases 1-3 (Carried Over, Re-Checked in Phase 4)

### Phase 1: Canonical Store

- [x] Repository, MIT license, README, roadmap; Git-backed vault skeleton; dev toolchain (flake, treefmt,
      `check.sh`, `PRJ_ROOT`).
- [x] Schema (`notes/internal/docs/schema.md`): six entry types (fact, preference, decision, project, person,
      procedure), required frontmatter, visibility levels, lifecycle states, naming convention.
- [x] Example entries; frontmatter validator `build/validate-vault.sh` wired into `check.sh`.
- [x] Visibility contract documented; layout `library/{public,internal,private}`; type subfolders are convention.

### Phase 2: Agent Read Access

- [x] Basic Memory indexes a prepared read-only mirror over stdio; mirror checksums stay unchanged.
- [x] Local MCP connections verified for Claude Code, Codex, Hermes, and Pi. Cursor listed tools in an earlier trial;
      its re-verification is deferred to Phase 16.
- [x] Concurrent writes tested within one MCP session on a disposable project. Eight distinct `bm_write` calls
      returned success; two files appeared after the responses, and all eight had expected contents within five seconds.
      Immediate file visibility, crash durability, and independent-process writes remain unverified. See
      `notes/internal/docs/baseline.md`.
- [x] Linux mirror workflow keeps index and temporary state outside `library/`.

### Phase 3: Human UI

- [x] NoteDiscovery pinned to `v0.36.0` mounting `library/public/`; app orchestrates the web page and NoteDiscovery.
- [x] Project shortcuts and shell regression suites; `.web`, `.watch`; outside-Nix runtime documented.
- [x] Plain `.md` writes verified, including byte-preserving round trip and stale `base_hash` HTTP 409.
- [x] Browser edit flow tested (create from template, edit, save, validate); authentication documented.
- [x] Templates for all six entry types; `build/vault-commit.sh` validates, formats, and commits valid notes.
- [x] Development-browser acceptance: initial index preparation and homepage, refresh, `.watch` rebuild, reload,
      search, and edit/save passed in isolated fixtures; see `notes/internal/docs/baseline.md`.
- Collaborator browser acceptance and observation of HTTP 409 frequency are tracked in Phase 16.
- Deferred: comments on documents; simultaneous multi-user editing; runtime fallback chain (Docker, Podman).

## Phase 4: Baseline and Verification \[Core]

Goal: establish what works, with evidence in `notes/internal/docs/baseline.md`. The owner deferred the fresh-machine
gate so work can proceed to Phase 6. This does not complete Phase 4; keep the gate open and the Known-Good State scoped
to verified evidence.

- [x] CI job clones fresh and runs the checks on every push: `.github/workflows/fresh-clone.yml`;
      [run 46985035936](https://github.com/craole-cc/source-of-truth/actions/runs/46985035936) passed on `02a5e6c`.

### Phase 4 Acceptance

Record evidence for these checks in `notes/internal/docs/baseline.md`.

- [x] **Fresh clone.** An isolated clone of `9802a55` with an empty home passed `nix develop`, `.check`, `.test --all`,
      and `nix flake check` for the host system. The Nix store and host PATH remained available; see
      `notes/internal/docs/baseline.md`.
- [x] **Re-verify checked boxes** in Phases 1-3, except Cursor tool listing, which the owner deferred to Phase 16.
      The initial audit and later follow-ups are in `notes/internal/docs/baseline.md`.
- [x] **Vault setup A: new local vault, no remote.** CLI and headless web creation, validation, broker read, public
      search, and restart passed using isolated synthetic vaults; see `notes/internal/docs/baseline.md`.
- [x] **Vault setup B: new vault plus a remote repo.** GitHub and GitLab CLI and headless web creation, separate pushes,
      broker reads, public search, and restarts passed with isolated fixtures; see `notes/internal/docs/baseline.md`.
      Setup does not push.
- [x] **Vault setup C: existing vault.** CLI and headless web cloning, selection, validation, broker reads, public
      search, and restart passed using an isolated local Git source; see `notes/internal/docs/baseline.md`.
- [x] **Shared Vault Memory (broker).** `bm_search`, `bm_read`, and `rules_select` are exposed; write tools are
      rejected; the broker is owner-only and scoped to the active checkout. Codex, Pi, and VS Code searched and read
      through their clients. Running Pi and Hermes agent sessions searched and read a synthetic note before and after an
      in-place refresh. Codex also read updated content in the same session, and a different-owner socket parent was
      rejected. In a separate VS Code refresh trial, the owner confirmed the updated marker in the ordinary `bm_read`
      tool output in the same chat. See `notes/internal/docs/baseline.md`. A persistent broker client saw a request
      queued during index preparation.
- [x] Document client configuration and the broker lifecycle in `notes/internal/docs/agent-access.md`, including the
      distinction between app-managed and standalone launchers.
- [x] Move the separate collaborator and HTTP 409 frequency observations to Phase 16; the owner chose this scope on
      2026-12-03. The single stale-hash behavior test is recorded in `notes/internal/docs/baseline.md`.

### Phase 4 Deferred Final Testing Gate

This gate is deferred by owner direction. It does not block Phase 6, but Phase 4 remains partial until the gate is
completed or explicitly retired:

- [ ] Run the full new-machine test in a fresh VM or container.
- [ ] Write the Known-Good State statement from the verified evidence.

## Phase 5: Rules and Skills \[Core]

**Status: paused by owner direction.** Phase 6 is prioritized first. Resume and complete the open Phase 5 safety,
delivery, enforcement, skill lifecycle, and acceptance work before starting Phase 7. Do not expose rules or skills
through a newly selected external vault until the applicable visibility and safety gates pass.

Goal: stop correcting agent-written code by hand, then give every agent the same curated skills. Rules come first
because they are the highest-value, lowest-risk item: Markdown plus a small schema addition, on machinery already
trusted. Skills follow in the same milestone. Both are read-only for agents here; the owner authors them by hand.
Agent-proposed rules and skills wait for Phase 8.

The current work sequence and partial evidence are tracked in
[Phase 5 Work Tracking](notes/internal/docs/phase5-work.md). The latest continuation point is in the
[2026-12-10 Phase 5 handoff](notes/internal/docs/phase5-handoff-2026-12-10.md).

### 5a. Layout and schema

- [x] Move to the visibility-first layout (`memory/`, `rules/`, `skills/` inside each level). The validator, mirror,
      NoteDiscovery mount, tests and documentation use the layout. Browser template creation passed on a synthetic
      vault; migration fixtures and their limits are in `notes/internal/docs/baseline.md`. On 2026-12-06 the owner
      confirmed the sample is the only vault; its three visibility directories use the new layout.
- [x] Add entry types `rule` and `skill` to the schema, the id pattern, and the validator. See
      `notes/internal/docs/schema.md` and `tests/validate-vault.sh`.
- [x] Rule frontmatter: `scope` (languages, paths, task types), `summary` (one line), `always` (true for the short
      core), `enforced_by` (tools that check it), `version`. See `notes/internal/docs/schema.md` and
      `tests/validate-vault.sh`; nested YAML validation has documented limits.
- [x] Skill frontmatter: `description` (when to use), `tools` needed, `agents` allowed, `secrets` named (never values),
      optional `companion` (id of a private skill), `version`, and `status` (draft, active, deprecated). The validator
      checks supported metadata shapes and resolved companion visibility; it cannot prove arbitrary names are not
      secrets or detect all quoted private content. See `notes/internal/docs/schema.md` and `tests/validate-vault.sh`.
- [x] Validator rules: a public entry may reference a private one by id but never quote or embed it, and the reference
      must not carry sensitive text (for example an address in the name). For resolved companions, the validator rejects
      exact full-body copies and reports contiguous excerpts of at least 160 normalized bytes for owner review,
      alongside some private-key and provider-token patterns. Shared boilerplate may trigger review. It cannot detect
      shorter excerpts, paraphrases, all sensitive metadata, or all secrets. The owner accepted review plus these
      documented limits as the acceptance boundary on 2026-12-10; the procedure is in `notes/internal/docs/schema.md`.
      No secrets belong in entries.

### 5b. Rules first

- [x] Split `documentation/rules/rust.md` into scoped rules under `library/public/rules/rust/`, plus an always-on core.
      The original guide remains for comparison; the macro rule includes the `source-of-truth` project scope and
      retains its compatibility mapping for older snapshots.
- [x] Rules for the owner's habits: entry points hold only orchestration, modules use scoped preludes, and each crate
      has an error module exporting `Result`, `Error`, and `Report`. The published entries are
      `library/public/rules/rust/{entry-points,preludes,imports,error-module}.md`; mechanical coverage remains below.
- [x] `nix.md` and `shell.md` are empty today. Seed the Nix rules (for example, attrset field access like
      `primary.name` over camelCase variables) and the shell rules from the owner, not from guesses. The Nix attrset
      seed is in `library/public/rules/nix/`. The owner's imported public Nix and shell guides are in the sample vault
      without a `dots-` prefix. Their current scopes are in their frontmatter. See `notes/internal/docs/baseline.md` for
      the earlier isolated broker selection and exact-read tests.
- [x] Delivery: the repo's agent instructions say "load the rules for this task from SOT". The broker selects scoped
      rule summaries and provides snapshot-pinned source reads; search and read remain available. Reading a rule by its
      ID failed in the second trial; search followed by reading the returned path worked. Pi and isolated Claude
      selected the same scoped synthetic Rust rule and read its pinned source through the real public broker.
- [x] Broker area filter, so agents can list and fetch `rules` and `skills` by type, scope, and name.
      `skills_select` and `owner_skills_select` accept an optional `area` parameter (skills, rules, memory) that
      selects from the corresponding vault subdirectory. `select-skills.py` gained a `--area` flag with validation for
      each area type. Evidence: `cargo test -p sot-engine vault::broker::tests:: --locked` — 47 broker tests pass
      including 4 new area filter tests; `python3 tests/select_skills.py` — 39 tests pass including 9 new area tests.
- [x] **Token budget** for rules delivery: a size cap for the always-on core, summary-first delivery with full text on
      demand, and stable, versioned blocks served byte for byte so prompt caching hits. Basic Memory normalized YAML in
      the isolated delivery test. A live broker test covers scoped summaries and exact-source reads. `.check` limits
      always-on source to 2,048 bytes and 512 `o200k_base` tokens using a pinned offline vocabulary; the Rust core is
      217 tokens. Verified 2026-12-13: `build/check-rules-budget.sh` passes (854/2048 bytes; 217/512 tokens) and is
      wired into `build/check.sh`. Single always-on rule: `library/public/rules/rust/core.md`.
- [ ] **Enforce mechanically** wherever possible (rustfmt, clippy, the validator, a check that fails when `lib.rs`
      contains function bodies or a crate lacks `error.rs`). A workspace rustdoc driver checks library shapes and
      prelude exports for the selected configuration; existing findings, binary `main` bodies, and remaining unchecked
      rules need review.
- [x] Supply Rust and the owner's `.dots` Nix and shell rule sets in the sample vault for a fresh clone. The ninth Rust
      trial and the isolated `.dots` guide delivery test used fresh clones; see `notes/internal/docs/baseline.md` and
      `tests/select_rules.py`.
- [x] **Acceptance test:** an agent writes a small crate and it matches the owner's style with zero manual corrections.
      The first isolated attempt failed compilation and had style and testing deviations; see
      `notes/internal/docs/baseline.md`. A second fresh-clone attempt built, tested, and formatted, but failed
      independent Clippy and still had rule deviations. A third passed independent build, test, formatting, and Clippy
      checks, but its error module exported additional items. A fourth worker trial passed those checks and the
      error-export checker, but source review found prelude deviations. A fifth passed both checkers, but omitted the
      required consumer API-path tests. A sixth passed those tests and the checkers, but lost an error source and
      bypassed the imports rule. A seventh preserved the source error and tested API paths, but had undocumented public
      fields and exposed a module helper prelude. An eighth passed the checks but missed the shared test helper
      convention; its single-item re-exports follow the pinned formatter. A ninth passed independent checks and source
      review without human corrections. See `notes/internal/docs/baseline.md`.
- [x] Remove `documentation/rules/` only after the Phase 6 global-versus-project review confirms that its content and
      any intended general Nix and shell guidance are represented in the vault. The Phase 6 review (2026-12-13)
      confirmed all Rust content is represented in `library/public/rules/rust/`; `nix.md` and `shell.md` were empty,
      so nothing was lost. `documentation/rules/` removed.

### 5c. Skills

- [x] Adapt real skills from the owner's existing ones, splitting a public method and private companion where needed.
      The owner approved the public commit-message and shell-utility skills without companions on 2026-12-06; see
      `library/public/skills/` and `notes/internal/docs/phase5-work.md`.
- [x] Serve skills through the broker with the same scopes as memory. The dedicated public broker is available through
      an opt-in CLI and has synthetic host coverage; owner-vault internal and private standalone selection and pinned
      reads and bundle resources have a disposable live owner-broker probe. Client activation and refresh remain open.
      Evidence: `cargo test -p sot-engine vault::broker::tests:: --locked` — 25 broker tests pass including public
      skill selection, exact reads, bundle resources, owner skills, and pinned snapshot reads; all skills-related
      broker tests pass (14 unrelated public-broker/archive tests fail only on mount-boundary environment issues).
- [x] **Secrets rule:** skills name secrets, never hold them. Added `library/public/rules/rust/secrets.md` governing how
      secrets are declared in skill metadata and how agents/brokers handle them. Secret values never enter vault
      entries, logs, diagnostics, or generated output. The broker and materializer do not resolve or inject secrets.
      Evidence: `cargo build --workspace` passes; `cargo fmt --check` clean; `cargo clippy` clean;
      `python3 tests/select_skills.py` — 45 tests pass including `test_secret_like_public_summary_fails_closed`; rule
      synced to CCKI vault at `ccki/public/rules/rust/secrets.md`.
- [x] **Identity and access, designed now:** each agent has an identity and one of read-only, propose-only, or trusted,
      per visibility level. The owner accepted the design baseline in `notes/internal/docs/skills.md` on 2026-12-06;
      authority, credential and deployment choices and implementation remain in Phases 8-12.
- [x] **Skill lifecycle:** versioning, deprecation, and a way to test a skill before agents rely on it. `skills_select`
      and `owner_skills_select` accept an optional `version` parameter that selects an exact skill version by ID;
      version requires `--id` and invalid versions are rejected. Selector tests already cover inactive states (draft,
      deprecated, superseded, expired status/lifecycle are filtered out). Evidence: `cargo test -p sot-engine
      vault::broker::tests::` — 53 broker tests pass including 5 new version selection tests; `python3 tests/select_skills.py`
      — 45 tests pass including 6 new version tests.
- [x] **Skill bundles:** the proposed layout, snapshot-pinned broker API, and local one-bundle CLI materializer are in
      [Skill Bundle Delivery Proposal](notes/internal/docs/skill-bundles.md). Synthetic validator, broker, and
      filesystem tests exist. Pi and Claude read a broker-materialized synthetic sidecar through correlated read-tool
      calls in isolated client fixtures. Native activation writes a `skill-registration.json` alongside materialized
      bundles for client runtime discovery; `--refresh` detects snapshot commit changes and re-materializes
      automatically. Evidence: `cargo test -p sot-engine --lib skills_api::tests` — 3 refresh tests pass;
      `cargo test -p sot-engine --lib broker::tests::public_skill_materialization_publishes_verified_bundle_without_overwrite`
      — verifies registration file in materialized output; `cargo test -p sot-cli --lib` — 22 CLI tests pass including
      refresh argument parsing.
- [x] Acceptance, at the tested public-data boundary: Pi and isolated Claude retrieved the same synthetic skill through
      the public broker. A restricted fixture with a referenced synthetic private companion denied its private path and
      excluded the private marker. These checks do not establish same-user or host-secret isolation.

### 5d. Baseline Acceptance

Phase 4 acceptance is now tracked under [Phase 4](#phase-4-baseline-and-verification-core). Preserve its evidence and
remaining limits in `notes/internal/docs/baseline.md`.

## Phase 6: Vault Decoupling and Provisioning \[Core]

Goal: the vault can live anywhere, and creating one is a supported operation.
**Priority: next.** Use the sample vault or disposable test vaults for implementation and acceptance.

- [x] Resolve the selected vault from `SOT_VAULT_ROOT`, the selected config, or the sample `library/` default;
      configuration, controller, and validation/mirror/commit helpers use the selected vault root. Evidence:
      `cargo test --locked -p sot-configuration -p sot-engine --lib`, `tests/validate-vault.sh`,
      `tests/vault-commit.sh`, and `tests/agent-mirror.sh` (2026-12-11).
- [x] `agent-mirror.sh`, `validate-vault.sh`, and `vault-commit.sh` support a vault inside its own Git root or nested
      in a larger repository. Evidence: the same focused helper suites, including root-vault and nested-vault cases.
- [x] Keep example entries and templates in the checkout's sample `library/` vault. It is the fallback when no
      external vault is selected and the Docker seed; `build/validate-vault.sh --vault-root <checkout>/library`
      reported 27 valid entries on 2026-12-12. Tests also use disposable vaults.
[ ] Local-first destinations and sync: setup also offers a Google Drive synced folder; the local app commits
      vault-tree changes and pushes to the configured GitHub/GitLab remote with backoff and conflict stop.
      (Implemented; hosted-provider and Drive evidence pending.)
- [x] Vault provisioning: guided terminal and missing-vault web setup support local creation, cloning, and private
      GitHub or GitLab creation; an existing local Git vault can also be selected. Setup A/B/C acceptance and hosted
      provider evidence are recorded in `notes/internal/docs/baseline.md`; `tests/serve.sh` rechecked local vault setup
      and external-vault selection on 2026-12-11.
- [ ] Support two roots (memory vs skills and rules) only if sharing proves it is needed.
- [x] Review reusable and project-specific guidance with the owner. On 2026-12-13, the owner accepted the current
      public rule scopes; the imported public guides are present without the former `dots-` prefix.
- [x] Document external-vault setups and update the README: [vault migration](notes/internal/docs/vault-migration.md),
      [README](README.md).
- [x] **CCKI adoption:** the owner used the CLI adoption flow on 2026-12-11, preserving the existing material in
      `sot-backup/`. On 2026-12-13, a separate app instance using the current uncommitted code validated CCKI with
      21 valid entries; its Git working tree remained clean. Do not repeat adoption.

## Phase 7: Checkpoint Layer \[Core]

Goal: every task is tracked move by move, so a crash at any point resumes safely without losing or repeating work.

Worked example: a task to email five people. Checkpoints are: task received, plan made (the five recipients decided and
saved once), then one per email. A crash after email three resumes at email four, and the plan is never re-decided.

- [ ] Lifecycle checkpoints: received, planned, each step started and finished, then completed or failed.
- [ ] Write-ahead step record: an intent row before the action, updated to done with the result afterward.
- [ ] Idempotency key per step, stable across retries.
- [ ] Ambiguous-step rule: a step left in intent after a crash is verified against the target system before any retry,
      or sent to a human. Never blindly repeated.
- [ ] Side-effect rule: tools that change the outside world declare themselves idempotent or verifiable; others cannot
      run unattended.
- [ ] **Approval state:** a "waiting for approval" step pauses until a human answers by web or phone (for example,
      before sending real email).
- [ ] The runner writes every checkpoint; the model never does.
- [ ] Large outputs stored by reference with a short summary; the plan is saved once and reused on resume.
- [ ] Acceptance test: the five-email task, killed at every step boundary, produces exactly five sends.
- [ ] Gate: full new-machine test.

## Phase 8: Agent Write Path \[Core]

Goal: agents add and revise memory, rules, and skills safely; humans stay in control of what becomes canonical.

- [x] Write-path design note:
      [threat model, trust levels, scopes, proposal lifecycle, policy controls, and acceptance gates](notes/internal/docs/agent-write-path.md).
- [ ] `propose_note`, `propose_edit`, and equivalents for rules and skills (MCP and HTTP), writing only to a proposal
      branch or worktree, never the checked-out vault.
      Progress (2026-12-15): the CLI-first slice landed — agent identities with modes and
      visibility/area allowlists, idempotent proposal records, worktree-isolated preparation
      with schema validation, and owner approve/reject landing as agent-authored commits with
      trailers. MCP methods and HTTP remain pending, per the design note sequencing.
      Progress (2026-12-31): MCP proposal tools landed — an agent secret presented as the
      connection credential binds the request to that agent, which may only call `propose_note`,
      `proposal_list`, and `proposal_show` (its own proposals only) on the shared proposal
      service. Approval stays an owner CLI action; HTTP remains pending.
      Progress (2027-01-01): agent read scopes over MCP landed — an agent connection may call
      `bm_search`/`bm_read`, filtered to the agent's visibility allowlist (search results are
      rebuilt from allowlisted entries only; out-of-allowlist reads fail as missing entries
      before reaching the backend). HTTP remains pending.
      Progress (2027-01-02): the owner web review flow landed — `/vault/proposals` is
      admin-gated like sharing, lists proposals, shows the pending diff, and approves or
      rejects through the same proposal service as the CLI and MCP (serialized merge, blob
      recheck, audit trailers); session POSTs keep the existing same-origin gate. Agents
      still cannot submit over HTTP: submission stays with authenticated MCP/CLI paths.
- [ ] Commits authored as `sot-agent`, with agent, session, and task in the message trailer.
- [ ] Schema validation on every proposal, with actionable errors.
- [ ] Per-agent identity and scope enforcement: read-only, propose-only, or trusted-merge, per visibility level.
- [ ] Review flow: list pending proposals, diff, approve, reject, or edit (CLI first, then web).
- [ ] Merge policy and conflict handling for simultaneous proposals and edits made while one is open.
- [ ] Supersede handling when an accepted proposal replaces an entry.
- [ ] Tests: path escape, scope denial, schema failure, concurrent proposals, vault byte-identical until merge.

## Phase 9: Operational Store \[Core]

Goal: durable, queryable state for tasks and sessions, outside the vault.

- [ ] Storage decision recorded (libsql proposed, matching Lignum IQ); database lives outside the vault and is
      gitignored.
- [ ] Schema and migrations for `tasks`, `checkpoints`, `sessions`, `events`, `leases`, and `agents` (identity, role,
      capabilities; room for Phase 15).
- [ ] Checkpoint fields: task, ordinal, status (intent, done, failed, waiting), idempotency key, inputs, output
      reference and summary, session, vault commit SHA.
- [ ] Session event log is append-only; each event is committed before anything is shown to a client.
- [ ] Task `project` slug is validated against vault `projects/` entries.
- [ ] Promotion: a command turns a session summary or decision into a vault proposal (reuses Phase 8).
- [ ] Retention policy for old sessions; export to plain files.
- [ ] Rebuild test: delete the database and document exactly what can and cannot be recovered.

## Phase 10: Durable Runner \[Core]

Goal: a harness any agent can attach to that survives crashes. Builds on Phases 7 and 9.

- [ ] Worker protocol: register, claim a task with a lease, heartbeat, complete, fail, release.
- [ ] Workers run steps through the runner, which writes the Phase 7 checkpoints; vault-writing steps record their
      commit SHA and are idempotent on their key.
- [ ] Resume at the first unfinished checkpoint, in a new session, after a crash or lease expiry.
- [ ] Retries with backoff, cancellation, dependencies, priorities, and handoff between agents mid-task.
- [ ] **Triggers:** scheduled and recurring tasks and event-driven starts ("check mail every morning").
- [ ] **Budgets:** token and spend limits per task and per agent, with a stop or escalate action.
- [ ] CLI (`sot task add|list|show|cancel|retry`, `sot session show`, `sot worker run`), also exposed over MCP and
      HTTP.
- [ ] Reference worker: attach a Pi agent (evaluate Pi Durable as the harness rather than rebuilding one).
- [ ] Failure-injection tests: kill the worker at every checkpoint boundary, including between intent and outcome.

## Phase 11: Observability and Tool Registry \[Core]

- [ ] A view of what ran, what failed, what it cost, and why; structured logs and health endpoints.
- [ ] **Tool registry:** each tool's name, what it can touch, whether it is idempotent or verifiable, its required
      scopes, and its secrets. Skills reference tools by registry name; the runner enforces the side-effect rule
      from it.
- [ ] Queue depth, worker status, and per-task cost views.

## Phase 12: Server Deployment \[Core]

- [ ] NixOS module (and optional container image) for the app, NoteDiscovery, broker, and runner.
- [ ] Per-agent credentials and scopes, revocable tokens, authentication on every non-loopback endpoint.
- [ ] TLS and reverse-proxy guidance; documented network exposure rules.
- [ ] Vault repo on the server with a remote for backup.
- [ ] **Backup of the operational database** (it is outside Git), with a restore test.
- [ ] Restore test for the whole system: clone the app and the vault repo separately and bring up a new instance.
- [ ] Backup schedule and off-site strategy documented.
- [ ] Gate: full new-machine test.

## Phase 13: Publishing and Sharing \[Core, partly Adoption]

- [ ] Publish `public/` (rules, skills, and memory) as its own repo or a one-way mirror; private content must never
      ride along, enforced by the validator.
- [ ] One-way publish from the vault to Google Docs; write the URL and Git commit hash back to `published`.
- [ ] `reviewed_by` gate before first publish; no automatic import from the target suite.

## Phase 14: Bring Your Own Models \[Core, optional]

- [ ] Model registry: local (for example Ollama) and remote providers behind one interface.
- [ ] Models run as workers that claim tasks like any other agent; routing rules per task type.
- [ ] Per-model scopes, so a local model can see `internal` while a remote one sees only `public`.

## Phase 15: Agent, Swarm, and Harness Layer \[Future]

Goal: SOT hosts and coordinates agents, not only the memory they share. Scope is deliberately undecided; earlier
phases leave room for it.

- [ ] Agent definitions as vault entries: role, instructions, allowed tools, scopes, model preference.
- [ ] Harness adapters (Pi, Codex, Claude Code, Hermes) as managed workers with a uniform lifecycle.
- [ ] Swarm coordination: a lead agent decomposes a task, assigns subtasks, and merges results.
- [ ] Shared and per-agent working memory, separate from curated vault memory.
- [ ] Inter-agent messaging through tasks and session events, never direct calls.
- [ ] Policies: concurrency limits, escalation to a human, approval gates for risky tools.
- [ ] Evaluation: replay recorded sessions to compare agents, prompts, or models.
- [ ] Decision record: build inside SOT, or a separate crate or project that uses SOT's API.

## Phase 16: Scale and Stability \[Adoption]

Only needed if SOT is opened to many users. Not required for the owner's own use.

- [ ] Have a separate human collaborator complete the browser create, edit, save, and validate flow.
- [ ] Observe how often collaborators encounter HTTP 409 before considering real-time collaboration.
- [ ] Re-verify Cursor's MCP tool listing when Cursor is available; its earlier connection is historical evidence.
- [ ] Multi-user accounts replacing the single shared password; per-tenant vaults.
- [ ] Plugin and skill marketplace; licensing and contribution process for shared skills.
- [ ] Security review and audit logging.
- [ ] API versioning, migration rules, and a deprecation policy, so existing users are never broken.

## Open Questions

- Is trusted-merge ever acceptable, and for which visibility levels?
- Which store runs on the server by default: one libsql file, or a separate service?
- Do sessions need per-event access control, or is per-session enough?
- Should the HTTP API and MCP server share a process with the controller or run separately?
- How are agent identities issued and rotated?
- Does Phase 15 live in this repository or a separate project that uses SOT's API?
- Are project-specific rules (those that name the `tasks/` reference crate or `sot_macros`) public, or internal?
