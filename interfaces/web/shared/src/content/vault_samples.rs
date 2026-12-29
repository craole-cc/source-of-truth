// Vault anatomy sample data for the homepage.
//
// Ported from the homepage design (`src/data/vaultFiles.ts` in the design
// bundle). Four entries are verbatim repository files and two are explicitly
// synthetic examples. Repository links resolve through
// `configuration::REPOSITORY_URL` at render time.

#[macros::prelude(prefix = "vault_samples")]
pub mod vault_samples {
  #[derive(Clone, Copy, PartialEq, Eq)]
  pub enum VisibilityLevel {
    Public,
    Internal,
    Private,
  }

  #[derive(Clone, Copy, PartialEq, Eq)]
  pub enum VaultOrigin {
    Repository,
    Synthetic,
  }

  pub struct VaultFile {
    pub key: &'static str,
    pub path: &'static str,
    pub name: &'static str,
    pub group: VisibilityLevel,
    pub subpath: &'static str,
    pub visibility: VisibilityLevel,
    pub origin: VaultOrigin,
    pub origin_label: &'static str,
    pub blurb: &'static str,
    pub content: &'static str,
  }

  impl VaultFile {
    /// Repository entries link to their file on the forge; synthetic
    /// examples have no canonical location and return `None`.
    #[must_use]
    pub fn github_url(self) -> Option<String> {
      match self.origin {
        VaultOrigin::Repository => Some(format!(
          "{}/blob/main/{}",
          configuration::REPOSITORY_URL,
          self.path
        )),
        VaultOrigin::Synthetic => None,
      }
    }
  }

  pub struct MemoryTypeInfo {
    pub kind: &'static str,
    pub definition: &'static str,
    pub folder: &'static str,
    pub real_snippet: &'static str,
    pub real_id: &'static str,
  }

  pub const VAULT_FILES: [VaultFile; 6] = [
    VaultFile {
      key: "rust-core",
      path: "notes/public/rules/rust/core.md",
      name: "core.md",
      group: VisibilityLevel::Public,
      subpath: "rules/rust/",
      visibility: VisibilityLevel::Public,
      origin: VaultOrigin::Repository,
      origin_label: "Real file in repository",
      blurb: "The always-on Rust rule core. Notice scope.languages, always: true, version, and summaries pointing to other rule IDs.",
      content: "---
id: rule-rust-core
type: rule
title: Rust Core Rules
created: 2026-12-01
modified: 2026-12-15
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Load scoped rules for all Rust work.
always: true
version: 4
---

Keep entry points focused on orchestration: rule-rust-entry-points.

Rule IDs identify entries. Search for each ID and use the matching result's path when reading through the broker.

Use one typed error module: rule-rust-error-module.

Carry causes, codes, and source spans in errors: rule-rust-diagnostics.

Route imports through the crate prelude: rule-rust-imports.

Keep scoped preludes and contextual exports: rule-rust-preludes.",
    },
    VaultFile {
      key: "skill-commit",
      path: "notes/public/skills/commit-messages.md",
      name: "commit-messages.md",
      group: VisibilityLevel::Public,
      subpath: "skills/",
      visibility: VisibilityLevel::Public,
      origin: VaultOrigin::Repository,
      origin_label: "Real file in repository",
      blurb: "A public skill fetched on demand. Its secrets list is empty, and status is active rather than draft or deprecated.",
      content: r#"---
id: "skill-commit-messages"
type: "skill"
title: "commit-messages"
created: "2026-12-03"
modified: "2026-12-06"
author: "manual"
source_tool: "manual"
visibility: "public"
lifecycle: "active"
tags: []
description: "Conventions for git commit messages. Use when creating or amending commits."
tools: []
agents: []
secrets: []
version: 1
status: "active"
---

# Commit messages

- **Subject line:** Use the imperative mood ("Add feature" not "Added feature"), maximum 72 characters, no trailing period.
- **Body:** Focus on _why_ the change was made and the context, rather than summarising what the diff shows.
- **Granularity:** Keep commits atomic (one logical change per commit).
- **Security:** Never commit secrets, tokens, private keys, or generated credentials."#,
    },
    VaultFile {
      key: "decision-markdown",
      path: "notes/internal/memory/decisions/2026-11-28-use-markdown-for-the-vault.md",
      name: "2026-11-28-use-markdown-for-the-vault.md",
      group: VisibilityLevel::Internal,
      subpath: "memory/decisions/",
      visibility: VisibilityLevel::Internal,
      origin: VaultOrigin::Repository,
      origin_label: "Real dogfooded file",
      blurb: concat!(env!("CFG_BRAND_SHORT"), "’s own recorded decision to use Markdown and Git — stored as a decision entry inside notes/internal/memory/decisions/."),
      content: concat!(r#"---
id: decision-use-markdown-for-the-vault
type: decision
title: Use Markdown for the vault
created: 2026-11-28
modified: 2026-11-28
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [storage, architecture]
---

- [decision] Use Markdown with YAML frontmatter for the vault.
- [decision] Keep files as the single source of truth and use Git for history.
- relates_to [[2026-11-28-"#, env!("CFG_BRAND_SLUG"), r#"]]"#),
    },
    VaultFile {
      key: "preference-terse",
      path: "notes/internal/memory/preferences/2026-11-28-terse-documentation.md",
      name: "2026-11-28-terse-documentation.md",
      group: VisibilityLevel::Internal,
      subpath: "memory/preferences/",
      visibility: VisibilityLevel::Internal,
      origin: VaultOrigin::Repository,
      origin_label: "Real dogfooded file",
      blurb: "A recorded working preference, not a hard rule. Rules carry scope and enforcement metadata; preferences record how you like things done.",
      content: "---
id: preference-terse-documentation
type: preference
title: Terse documentation
created: 2026-11-28
modified: 2026-11-28
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

- [preference] Keep documentation terse and precise.
- relates_to [[2026-11-28-use-markdown-for-the-vault]]",
    },
    VaultFile {
      key: "release-day",
      path: "notes/internal/memory/decisions/release-day.md",
      name: "release-day.md",
      group: VisibilityLevel::Internal,
      subpath: "memory/decisions/",
      visibility: VisibilityLevel::Internal,
      origin: VaultOrigin::Synthetic,
      origin_label: "Synthetic · live-site example",
      blurb: concat!("The fictional release decision from ", env!("CFG_BRAND_SHORT"), "’s existing homepage. Kept verbatim and explicitly labeled synthetic — like ", env!("CFG_BRAND_SHORT"), " labels its own examples."),
      content: "---
id: decision-release-day
type: decision
title: Release day
created: 2026-12-03
modified: 2026-12-03
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [release, database]
---

We ship on Tuesdays. Postgres, not Mongo.",
    },
    VaultFile {
      key: "private-reminder",
      path: "notes/private/memory/preferences/personal-reminder.md",
      name: "personal-reminder.md",
      group: VisibilityLevel::Private,
      subpath: "memory/preferences/",
      visibility: VisibilityLevel::Private,
      origin: VaultOrigin::Synthetic,
      origin_label: "Synthetic · fixture",
      blurb: "An illustrative private entry. Git collaborators and owner-broker clients can still read committed private files in their planes — Public Notes does not serve them.",
      content: "---
id: preference-personal-reminder
type: preference
title: Personal reminder
created: 2026-12-03
modified: 2026-12-03
author: manual
source_tool: manual
visibility: private
lifecycle: active
tags: [schedule]
---

Personal reminder: Thursday at 3pm.
Do not publish this note to shared interfaces.",
    },
  ];

  pub const MEMORY_TYPES: [MemoryTypeInfo; 6] = [
    MemoryTypeInfo {
      kind: "fact",
      definition: "A recorded assertion about the world.",
      folder: "memory/facts/",
      real_snippet: "[fact] Markdown files are plain text and can be compared with Git diffs.",
      real_id: "fact-markdown-is-plain-text",
    },
    MemoryTypeInfo {
      kind: "preference",
      definition: "A recorded choice or preferred way of working.",
      folder: "memory/preferences/",
      real_snippet: "[preference] Keep documentation terse and precise.",
      real_id: "preference-terse-documentation",
    },
    MemoryTypeInfo {
      kind: "decision",
      definition: "A choice made with its context and rationale.",
      folder: "memory/decisions/",
      real_snippet: "[decision] Use Markdown with YAML frontmatter for the vault.",
      real_id: "decision-use-markdown-for-the-vault",
    },
    MemoryTypeInfo {
      kind: "project",
      definition: "A body of work tracked as a project.",
      folder: "memory/projects/",
      real_snippet: concat!("[project] ", env!("CFG_BRAND_SHORT"), " is a Git-backed Markdown vault for canonical knowledge."),
      real_id: concat!("project-", env!("CFG_BRAND_SLUG")),
    },
    MemoryTypeInfo {
      kind: "person",
      definition: "A record about a person.",
      folder: "memory/people/",
      real_snippet: "[person] Rowan Example is a fictional collaborator used as an example.",
      real_id: "person-example-collaborator",
    },
    MemoryTypeInfo {
      kind: "procedure",
      definition: "Steps for carrying out a task.",
      folder: "memory/procedures/",
      real_snippet: "[procedure] Clone the repository to restore the vault files.",
      real_id: "procedure-restore-the-vault",
    },
  ];
}
