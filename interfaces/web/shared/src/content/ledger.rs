// Honest-status ledger content for the homepage.
// 
// Ported from the homepage design (`src/data/ledger.ts` in the design
// bundle). Every row states what exists and where the claim stops; source
// links resolve through `configuration::REPOSITORY_URL` so the repository
// location stays derived from workspace metadata.

#[allow(unused_imports)]
use crate::__internal::prelude::*;

#[macros::prelude(prefix = "ledger")]
pub mod ledger {
  #[derive(Clone, Copy, PartialEq, Eq)]
  pub enum LedgerBucket {
    Working,
    Fixture,
    NotShipped,
  }

  #[derive(Clone, Copy, PartialEq, Eq)]
  pub enum LedgerCategory {
    Memory,
    Access,
    Rules,
    Platform,
    Future,
  }

  #[derive(Clone, Copy, PartialEq, Eq)]
  pub enum SourceKey {
    Readme,
    Roadmap,
    Baseline,
    Schema,
    AgentAccess,
    SkillsDoc,
    License,
    Issues22,
    LiveSite,
    LiveDocs,
  }

  pub struct LedgerItem {
    pub reference: &'static str,
    pub bucket: LedgerBucket,
    pub sublabel: &'static str,
    pub category: LedgerCategory,
    pub title: &'static str,
    pub summary: &'static str,
    pub boundary: &'static str,
    pub keywords: &'static [&'static str],
    pub sources: &'static [SourceKey],
  }

  impl LedgerBucket {
    #[must_use]
    pub const fn label(self) -> &'static str {
      match self {
        Self::Working => "Working today",
        Self::Fixture => "Synthetic / fixture-tested",
        Self::NotShipped => "Next, open & not shipped",
      }
    }

    #[must_use]
    pub const fn short_label(self) -> &'static str {
      match self {
        Self::Working => "Working today",
        Self::Fixture => "Fixture-tested",
        Self::NotShipped => "Next / not shipped",
      }
    }

    #[must_use]
    pub const fn definition(self) -> &'static str {
      match self {
        Self::Working => {
          "Exists in the repo and local workflow now. Scope is stated plainly — local use is not multi-tenant isolation."
        }
        Self::Fixture => {
          "Verified on specific synthetic vaults, isolated profiles, or client trials. Evidence for that test — not universal acceptance."
        }
        Self::NotShipped => {
          "Roadmap phases not built yet, paused or deferred gates, and experimental paths that have not passed verification."
        }
      }
    }
  }

  impl LedgerCategory {
    #[must_use]
    pub const fn label(self) -> &'static str {
      match self {
        Self::Memory => "Memory & Git",
        Self::Access => "Access & clients",
        Self::Rules => "Rules & skills",
        Self::Platform => "Platform & setup",
        Self::Future => "Roadmap & ops",
      }
    }
  }

  pub const CATEGORY_ALL_LABEL: &str = "All topics";

  #[must_use]
  pub const fn source_label(key: SourceKey) -> &'static str {
    match key {
      SourceKey::Readme => "README.md",
      SourceKey::Roadmap => "ROADMAP.md",
      SourceKey::Baseline => "baseline.md",
      SourceKey::Schema => "schema.md",
      SourceKey::AgentAccess => "agent-access.md",
      SourceKey::SkillsDoc => "skills.md",
      SourceKey::License => "MIT License",
      SourceKey::Issues22 => "Issue #22",
      SourceKey::LiveSite => "Live baseline page",
      SourceKey::LiveDocs => "Developer Docs",
    }
  }

  /// Absolute URLs for the hosted references; repository references are
  /// resolved against the workspace's repository metadata at render time.
  pub const LIVE_SITE_URL: &str = "https://sot.craole.cc/";
  pub const LIVE_DOCS_URL: &str = "https://sot.craole.cc/docs";

  #[must_use]
  pub fn source_href(key: SourceKey) -> String {
    let repository = configuration::REPOSITORY_URL;
    match key {
      SourceKey::Readme => format!("{repository}/blob/main/README.md"),
      SourceKey::Roadmap => format!("{repository}/blob/main/ROADMAP.md"),
      SourceKey::Baseline => format!("{repository}/blob/main/notes/internal/docs/baseline.md"),
      SourceKey::Schema => format!("{repository}/blob/main/notes/internal/docs/schema.md"),
      SourceKey::AgentAccess => {
        format!("{repository}/blob/main/notes/internal/docs/agent-access.md")
      }
      SourceKey::SkillsDoc => format!("{repository}/blob/main/notes/internal/docs/skills.md"),
      SourceKey::License => format!("{repository}/blob/main/LICENSE"),
      SourceKey::Issues22 => format!("{repository}/issues/22"),
      SourceKey::LiveSite => LIVE_SITE_URL.to_string(),
      SourceKey::LiveDocs => LIVE_DOCS_URL.to_string(),
    }
  }

  use SourceKey::{
    AgentAccess,
    Baseline,
    Issues22,
    LiveDocs,
    LiveSite,
    Readme,
    Roadmap,
    Schema,
    SkillsDoc,
  };

  pub const LEDGER_ITEMS: [LedgerItem; 27] = [
    // ─── WORKING TODAY ───────────────────────────────────────────────────────
    LedgerItem {
      reference: "L-01",
      bucket: LedgerBucket::Working,
      sublabel: "CANONICAL STORE",
      category: LedgerCategory::Memory,
      title: "Plain Markdown + YAML frontmatter in Git",
      summary: "Markdown files are the canonical store (sample vault in notes/, external vault selectable via VAULT_ROOT or config). Everything else is derived.",
      boundary: "Repository access = reading every committed folder (public, internal, private); labels don’t redact a clone. Indexes and web views are derived and replaceable.",
      keywords: &["markdown", "git", "vault", "yaml", "frontmatter", "notes", "VAULT_ROOT", "MIT"],
      sources: &[Readme, Schema],
    },
    LedgerItem {
      reference: "L-02",
      bucket: LedgerBucket::Working,
      sublabel: "IN-PROCESS RUST",
      category: LedgerCategory::Memory,
      title: "Rust schema & entry validator",
      summary: "`cargo run -p xtask --bin validate-vault` validates frontmatter schema in-process in Rust — required fields, types, lifecycle states, and documented rule/skill shapes.",
      boundary: "Checks supported schema shapes and known credential patterns — not arbitrary YAML and not every secret. Never put secrets in entries at any visibility.",
      keywords: &["rust", "validator", "schema", "validate-vault", "xtask", "secrets"],
      sources: &[Readme, Schema],
    },
    LedgerItem {
      reference: "L-03",
      bucket: LedgerBucket::Working,
      sublabel: "LOCAL WORKFLOW",
      category: LedgerCategory::Memory,
      title: "Local Vault Search & browser editing",
      summary: "Local app (default http://127.0.0.1:4261) opens Vault Search in the browser. Search includes working-copy Markdown edits; Save updates the working file and preserves frontmatter.",
      boundary: "Broker clients read a prepared snapshot of committed files — commit and Refresh index to move committed changes to them. Actual connections are managed inside local Vault Search, not on the public homepage.",
      keywords: &["vault search", "browser", "edit", "working copy", "frontmatter", "127.0.0.1", "topcoat"],
      sources: &[AgentAccess, Readme, LiveDocs],
    },
    LedgerItem {
      reference: "L-04",
      bucket: LedgerBucket::Working,
      sublabel: "READ-ONLY SURFACE",
      category: LedgerCategory::Access,
      title: "Read-only owner broker & write rejection",
      summary: "Owner-vault broker on a local Unix socket exposes bm_search, bm_read, rules_select, skills_select, and owner_skills_select. Write calls such as bm_write are rejected.",
      boundary: "Read-only ≠ isolated per agent. The broker runs as the owning user and can read committed entries across visibility levels. File modes (0600/0700) are accidental-write guards, not boundaries against the same OS user or root.",
      keywords: &["broker", "mcp", "bm_search", "bm_read", "read-only", "socket", "owner"],
      sources: &[AgentAccess, Baseline],
    },
    LedgerItem {
      reference: "L-05",
      bucket: LedgerBucket::Working,
      sublabel: "SCHEMA DEFINED",
      category: LedgerCategory::Rules,
      title: "6 memory types + rule & skill entry types",
      summary: "Memory types: fact, preference, decision, project, person, procedure. Rule and skill types are also in schema.md and the validator, arranged visibility-first (public, internal, private → memory, rules, skills).",
      boundary: "Lifecycle values are draft, active, superseded, and expired. Schema support exists; full Phase 5 acceptance is a separate, paused milestone (see L-23).",
      keywords: &["types", "fact", "decision", "preference", "rule", "skill", "lifecycle", "visibility"],
      sources: &[Schema, Roadmap],
    },
    LedgerItem {
      reference: "L-06",
      bucket: LedgerBucket::Working,
      sublabel: "HISTORY & UNDO",
      category: LedgerCategory::Memory,
      title: "Git audit log, undo & public-note commit script",
      summary: "Every committed change is a Git commit. build/vault-commit.sh validates and commits changed public notes in the selected vault’s own Git repository.",
      boundary: "vault-commit.sh never pushes. A public entry may point to a private entry by ID, never embed it — and committing a file locally does not make it public.",
      keywords: &["git", "commit", "vault-commit", "history", "undo", "public"],
      sources: &[Readme, Schema],
    },
    LedgerItem {
      reference: "L-07",
      bucket: LedgerBucket::Working,
      sublabel: "BUDGET ENFORCED IN .check",
      category: LedgerCategory::Rules,
      title: "Real rule & skill entries + always-on budget check",
      summary: "The sample vault ships scoped Rust rules, Nix/shell rules, and skills (e.g. commit-messages, sh-utils). build/check-rules-budget.sh wired into .check enforces the always-on source budget.",
      boundary: "Budget applies to always-on sources combined — not the entire prompt or model context. Having files and a budget gate in the repo is separate from cross-client delivery acceptance.",
      keywords: &["rules", "skills", "budget", "512", "2048", "tokens", "rust", "nix", "shell", "commit-messages"],
      sources: &[Roadmap, Readme],
    },
    // ─── SYNTHETIC / FIXTURE-TESTED ──────────────────────────────────────────
    LedgerItem {
      reference: "L-08",
      bucket: LedgerBucket::Fixture,
      sublabel: "FIXTURE VERIFIED",
      category: LedgerCategory::Access,
      title: "Codex read-only search & read",
      summary: "In an isolated session against a synthetic vault, Codex searched and read entries through the broker — and read updated content after a commit and snapshot refresh in the same session.",
      boundary: "Synthetic fixture evidence with a specific configuration. Does not establish broad production acceptance, per-agent isolation, or a fresh-machine pass.",
      keywords: &["codex", "client", "synthetic", "fixture", "refresh"],
      sources: &[Baseline, LiveSite],
    },
    LedgerItem {
      reference: "L-09",
      bucket: LedgerBucket::Fixture,
      sublabel: "FIXTURE VERIFIED",
      category: LedgerCategory::Access,
      title: "Pi read-only search & read after refresh",
      summary: "Isolated Pi (1.6.0 in the recorded trial) called bm_search and bm_read for a synthetic note and retrieved updated generation-two content after refresh without restarting the session.",
      boundary: "Verified for that client version, fixture vault, and refresh case. Synthetic trials do not establish broad or permanent compatibility.",
      keywords: &["pi", "client", "synthetic", "fixture", "refresh"],
      sources: &[Baseline],
    },
    LedgerItem {
      reference: "L-10",
      bucket: LedgerBucket::Fixture,
      sublabel: "FIXTURE VERIFIED",
      category: LedgerCategory::Access,
      title: "Hermes read-only search & read after refresh",
      summary: "Hermes (0.23.0 in the recorded trial) searched and read a synthetic canary before and after an in-place broker refresh. Earlier local-model attempts made no tool calls before a configured-model trial ran.",
      boundary: "Evidence is specific to the tested model setup and disposable profiles. The repo’s baseline deliberately keeps that distinction in writing.",
      keywords: &["hermes", "client", "synthetic", "fixture", "model"],
      sources: &[Baseline],
    },
    LedgerItem {
      reference: "L-11",
      bucket: LedgerBucket::Fixture,
      sublabel: "PARTIAL · ACCEPTANCE OPEN",
      category: LedgerCategory::Access,
      title: "VS Code Copilot Agent chat — isolated synthetic read",
      summary: "In an isolated VS Code 1.147.0 profile, Copilot Agent chat searched and read a synthetic entry, then reported an updated marker after broker refresh in the same chat.",
      boundary: "Broader connector acceptance remains open. The screenshot did not itself show the scrolled tool-output body; that detail rested on owner confirmation. exact_source is rejected for ordinary memory entries by design.",
      keywords: &["vscode", "vs code", "copilot", "editor", "acceptance", "open"],
      sources: &[Baseline, LiveSite],
    },
    LedgerItem {
      reference: "L-12",
      bucket: LedgerBucket::Fixture,
      sublabel: "FIXTURE VERIFIED",
      category: LedgerCategory::Memory,
      title: "Read-only Basic Memory mirror & public-only mode",
      summary: "Basic Memory normalized permalinks on a writable mirror copy while original fixture files stayed byte-identical; a separate read-only index served searches without changing prepared checksums. Public-only mode excluded synthetic private canaries in run state.",
      boundary: "Standalone helper trial on disposable vaults with Bubblewrap on Linux. Point-in-time checks do not establish immutable snapshots against same-user processes or host-secret isolation.",
      keywords: &["basic memory", "mirror", "permalink", "bubblewrap", "sha256", "checksum", "public-only"],
      sources: &[Baseline, AgentAccess],
    },
    LedgerItem {
      reference: "L-13",
      bucket: LedgerBucket::Fixture,
      sublabel: "ISOLATED TRIALS",
      category: LedgerCategory::Rules,
      title: "Scoped rule selection & ninth worker trial",
      summary: "Pi and isolated Claude selected and read a synthetic Rust rule via rules_select and snapshot-pinned exact-source reads. A ninth isolated worker trial wrote a Rust crate matching checks and review with zero human corrections.",
      boundary: "Trials one through eight failed on specific compilation, Clippy, error-export, import, prelude, or test deviations (all recorded in baseline.md). One passing isolated run is not universal enforcement.",
      keywords: &["rules", "scope", "rust", "worker", "ninth", "rules_select", "exact_source", "clippy"],
      sources: &[Roadmap, Baseline],
    },
    LedgerItem {
      reference: "L-14",
      bucket: LedgerBucket::Fixture,
      sublabel: "ACCEPTANCE OPEN",
      category: LedgerCategory::Rules,
      title: "Skills broker paths & public-boundary trials",
      summary: "Rust broker tests and selector tests cover skills_select, owner_skills_select, area filters (memory, rules, skills), version filtering, and snapshot-pinned reads. Pi and isolated Claude retrieved a synthetic public skill in isolated fixtures.",
      boundary: "Cross-client skill acceptance remains open. Client activation and refresh across apps are not established, and broker skill reads do not inject secret values.",
      keywords: &["skills", "skills_select", "companion", "version", "acceptance", "open"],
      sources: &[AgentAccess, Roadmap, LiveSite],
    },
    LedgerItem {
      reference: "L-15",
      bucket: LedgerBucket::Fixture,
      sublabel: "FIXTURE & HOSTED TRIALS",
      category: LedgerCategory::Platform,
      title: "Guided vault setup, cloning & external roots",
      summary: "Guided terminal and missing-vault web flows support local creation, cloning, existing-repo selection/adoption, and private GitHub or GitLab creation. External-root checks and Setup A/B/C acceptance are recorded in baseline.md.",
      boundary: "Setup adds a remote but never pushes content. Setup A/B/C acceptance used disposable/synthetic repos. Per ROADMAP, owner CCKI adoption used the CLI flow (Dec 11) and a later uncommitted build validated 21 entries cleanly (Dec 13) — not the browser flow.",
      keywords: &["setup", "github", "gitlab", "clone", "provisioning", "external", "VAULT_ROOT"],
      sources: &[Readme, Baseline],
    },
    LedgerItem {
      reference: "L-16",
      bucket: LedgerBucket::Fixture,
      sublabel: "ISOLATED FIXTURES",
      category: LedgerCategory::Platform,
      title: "Browser edit flows & HTTP 409 conflict guard",
      summary: "Isolated development-browser runs passed template creation, edit, save, validate, refresh, and watch reload. A loopback test confirmed a stale base_hash save returns HTTP 409 and leaves newer bytes unchanged.",
      boundary: "One deliberate conflict does not measure real-world conflict frequency. Separate human collaborator browser trial and HTTP 409 frequency observation are deferred to Phase 16.",
      keywords: &["browser", "409", "conflict", "base_hash", "collaborator", "notediscovery"],
      sources: &[Baseline, Roadmap],
    },
    // ─── NEXT, OPEN & NOT SHIPPED ────────────────────────────────────────────
    LedgerItem {
      reference: "L-17",
      bucket: LedgerBucket::NotShipped,
      sublabel: "NEXT · NOT SHIPPED",
      category: LedgerCategory::Future,
      title: "Agent write proposals & human merge flow",
      summary: "Phase 8 plans propose_note, propose_edit, branch/worktree isolation, schema-checked diffs, and human approve / reject / edit review. A threat-model design note exists.",
      boundary: "Not shipped. Proposal controls shown anywhere on a website are illustrations only. Agents have read-only broker tools today; people edit working files in local Vault Search.",
      keywords: &["write", "propose", "proposal", "merge", "branch", "phase 8", "next", "not shipped"],
      sources: &[Roadmap, LiveSite],
    },
    LedgerItem {
      reference: "L-18",
      bucket: LedgerBucket::NotShipped,
      sublabel: "PLANNED · PHASE 7",
      category: LedgerCategory::Future,
      title: "Checkpoint layer (write-ahead intent & outcome)",
      summary: "Planned lifecycle checkpoints, write-ahead records before each action, idempotency keys, ambiguous-step verification, and human approval pauses for side-effecting steps.",
      boundary: "Not shipped. ROADMAP keeps checkpoint work behind resumed Phase 5 completion; the runner — not the model — is meant to write checkpoints when built.",
      keywords: &["checkpoint", "idempotency", "crash", "phase 7", "approval", "not shipped"],
      sources: &[Roadmap],
    },
    LedgerItem {
      reference: "L-19",
      bucket: LedgerBucket::NotShipped,
      sublabel: "PLANNED · PHASE 9",
      category: LedgerCategory::Future,
      title: "Task & session operational store",
      summary: "Planned mutable task queue and append-only session transcript in a libsql database outside the vault, with only reviewed summaries promoted back into Git entries.",
      boundary: "Not shipped. Conversation transcripts and operational task state do not belong in the canonical Markdown vault today.",
      keywords: &["tasks", "sessions", "libsql", "queue", "transcript", "phase 9"],
      sources: &[Roadmap, Schema],
    },
    LedgerItem {
      reference: "L-20",
      bucket: LedgerBucket::NotShipped,
      sublabel: "PLANNED · PHASES 10–11",
      category: LedgerCategory::Future,
      title: "Durable runner, triggers, budgets & tool registry",
      summary: "Planned worker leases, heartbeats, resume at first unfinished checkpoint, cron/event triggers, token and spend limits, side-effect declarations, and run/cost observability.",
      boundary: concat!("Not shipped. ", env!("CFG_BRAND_SHORT"), " today is a shared memory layer for humans and tools — not a background job runner hosting agent swarms."),
      keywords: &["runner", "worker", "leases", "triggers", "budget", "observability", "swarm"],
      sources: &[Roadmap],
    },
    LedgerItem {
      reference: "L-21",
      bucket: LedgerBucket::NotShipped,
      sublabel: "NOT SHIPPED · PER-AGENT ISOLATION",
      category: LedgerCategory::Access,
      title: "Hosted deployment, per-agent identities & credentials",
      summary: "Phase 12 plans NixOS server deployment, per-agent credentials and scopes, revocable tokens, TLS/reverse-proxy rules, and backup/restore tests. ROADMAP also notes an API/token track merged to main through PR #18 (Dec 15).",
      boundary: "Per-agent isolation and general server deployment are not established today — the owner broker still runs as its owner. ROADMAP’s Dec 15 note also lists public-router auth, sessions, rate limiting, and TLS as next, with checks #22/#23 open on main.",
      keywords: &["identity", "isolation", "hosted", "server", "nixos", "tokens", "tls", "multi-user", "private"],
      sources: &[Roadmap, Issues22, AgentAccess],
    },
    LedgerItem {
      reference: "L-22",
      bucket: LedgerBucket::NotShipped,
      sublabel: "OPEN GATE · PHASE 4",
      category: LedgerCategory::Platform,
      title: "Full fresh-machine acceptance & Known-Good State",
      summary: "An isolated fresh clone with an empty HOME passed checks using the host Nix store and PATH. Full install-from-scratch verification in a fresh VM or container remains the deferred Phase 4 gate.",
      boundary: "Still open. ROADMAP’s Known-Good State section explicitly reads “Unknown until the verified evidence is summarized here” and warns not to imply the fresh-machine gate passed.",
      keywords: &["fresh machine", "vm", "gate", "phase 4", "known-good", "open", "portability"],
      sources: &[Roadmap, Baseline],
    },
    LedgerItem {
      reference: "L-23",
      bucket: LedgerBucket::NotShipped,
      sublabel: "PAUSED · PHASE 5",
      category: LedgerCategory::Rules,
      title: "Phase 5 completion & mechanical rule enforcement",
      summary: "Phase 5 (Rules & Skills) is paused by owner direction while Phase 6 vault-root decoupling is prioritized. Mechanical enforcement via rustfmt, clippy, and validators is only partly implemented.",
      boundary: "Paused, not absent — layout, schemas, selectors, and budget checks exist (L-05, L-07, L-13). But remaining safety, enforcement, and client-acceptance boxes are unchecked and Phase 5 must resume before Phase 7.",
      keywords: &["paused", "phase 5", "enforced_by", "clippy", "rustfmt", "mechanical"],
      sources: &[Roadmap],
    },
    LedgerItem {
      reference: "L-24",
      bucket: LedgerBucket::NotShipped,
      sublabel: "DEFERRED · PHASE 16",
      category: LedgerCategory::Access,
      title: "Cursor MCP re-verification",
      summary: "Cursor listed tools in an earlier historical trial, but was not installed in the later audit environment. The owner deferred re-verification to Phase 16.",
      boundary: concat!("Not currently verified. MCP support in an app alone does not establish compatibility or acceptance with ", env!("CFG_BRAND_SHORT"), " — each client’s evidence is tracked separately."),
      keywords: &["cursor", "deferred", "mcp", "client"],
      sources: &[Baseline, Roadmap, LiveSite],
    },
    LedgerItem {
      reference: "L-25",
      bucket: LedgerBucket::NotShipped,
      sublabel: "EXPERIMENTAL",
      category: LedgerCategory::Platform,
      title: "Docker workflow & non-Linux desktop support",
      summary: "Experimental Docker Compose runs two services on loopback ports (4261 public, 4262 intended private). Vault Search sandboxing needs Linux user namespaces and /dev/fuse (Bubblewrap).",
      boundary: "Image startup, private access, Vault Search, and persistence still need end-to-end verification. Private Vault Search is unavailable on Docker Desktop, Windows, and macOS. Linux is the primary target.",
      keywords: &["docker", "compose", "windows", "macos", "desktop", "linux", "experimental", "bubblewrap", "fuse"],
      sources: &[Readme],
    },
    LedgerItem {
      reference: "L-26",
      bucket: LedgerBucket::NotShipped,
      sublabel: "NOT IMPLEMENTED",
      category: LedgerCategory::Rules,
      title: "Runtime secret resolution for skills",
      summary: "Skill frontmatter secrets: lists secret-store keys or environment variable names only (for example SMTP_TOKEN). The broker retrieves skill source and metadata.",
      boundary: "Runtime secret resolution and injection are not implemented. A skill names a secret; it never holds the value. sops-nix is named as a design direction, not a running broker feature.",
      keywords: &["secrets", "tokens", "sops-nix", "environment", "keys", "credentials"],
      sources: &[Schema, SkillsDoc],
    },
    LedgerItem {
      reference: "L-27",
      bucket: LedgerBucket::NotShipped,
      sublabel: "PLANNED · PHASES 13–16",
      category: LedgerCategory::Future,
      title: "One-way publishing, own models & agent swarms",
      summary: "Later phases cover publishing public/ with reviewed_by gates (Phase 13), optional bring-your-own-model routing (Phase 14), and future agent/swarm/harness definitions (Phase 15).",
      boundary: "Planned or future — not shipped. Comments on documents, simultaneous multi-user editing, multi-tenant accounts, and skill marketplaces are deferred.",
      keywords: &["publish", "google docs", "models", "ollama", "swarm", "marketplace", "future", "collaboration"],
      sources: &[Roadmap],
    },
  ];
}
