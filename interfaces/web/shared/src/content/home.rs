#[macros::prelude(prefix = "home")]
pub mod home {
  use crate::__internal::prelude::*;

  pub const TITLE: &str = app_content::TITLE;
  pub const LABEL: &str = "Home";
  pub const BRAND: &str = configuration::APP_NAME;
  pub const DOCS_PAGE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../documentation/presentation/docs.html"
  ));
  pub const PRESENTATION_PAGE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../documentation/presentation/index.html"
  ));
  pub const PRESENTATION_PDF: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../documentation/presentation/presentation.pdf"
  ));
  pub const REPOSITORY_URL: &str = configuration::REPOSITORY_URL;
  pub const REPOSITORY_ISSUES_URL: &str = concat!(env!("CFG_REPOSITORY_URL"), "/issues");
  pub const AGENT_WRITE_PATH_URL: &str =
    concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/agent-write-path.md");
  pub const LICENSE_URL: &str = configuration::LICENSE_URL;
  pub const LICENSE_NAME: &str = "MIT License";

  pub const SKIP_LINK_LABEL: &str = "Skip to content";
  pub const NAV_LABEL_OPEN: &str = "Open navigation menu";
  pub const NAV_LABEL_CLOSE: &str = "Close navigation menu";
  pub const NAV_TOGGLE_OPEN: &str = "Menu";
  pub const NAV_TOGGLE_CLOSE: &str = "Close";
  pub const DESKTOP_NAV_LABEL: &str = "Primary navigation";
  pub const DRAWER_NAV_LABEL: &str = "Mobile primary navigation";
  pub const TOPBAR_SEARCH_LABEL: &str = "Search";
  pub const TOPBAR_MEMORY_LABEL: &str = "Memory";
  pub const TOPBAR_CREATE_LABEL: &str = "Create your vault";
  pub const TOPBAR_DOCS_LABEL: &str = "Docs";
  pub const TOPBAR_GITHUB_LABEL: &str = "GitHub";
  pub const TOPBAR_ACCOUNT_LABEL: &str = "Account or sign in";
  pub const TOPBAR_SIGN_OUT_LABEL: &str = "Sign out";
  pub const FOOTER_NAV_LABEL: &str = "Footer links";
  pub const FOOTER_BRAND_TAGLINE: &str = "The memory layer for tools and teams.";
  pub const FOOTER_BRAND_META: &str = "MIT License · Written in Rust";
  pub const FOOTER_EXPLORE: [(&str, &str); 3] = [
    ("/create-your-vault", "Create your vault"),
    ("/docs", "Docs"),
    ("#status", "Honest status"),
  ];
  pub const FOOTER_PROJECT: [(&str, &str); 3] = [
    ("/docs", "Architecture"),
    ("/docs", "Connectors"),
    ("https://opensource.org/licenses/MIT", "License"),
  ];
  pub const FOOTER_FORM_NAME: &str = "Name";
  pub const FOOTER_FORM_EMAIL: &str = "Your email";
  pub const FOOTER_FORM_MESSAGE: &str = "Message";
  pub const FOOTER_FORM_SUBMIT: &str = "Send email";
  pub const FOOTER_FORM_SUBJECT: &str = "Question about connectors, local setup, or self-hosting";
  pub const FOOTER_CONTACT_NOTE: &str = "Questions about connectors, local setup, or self-hosting?";
  pub const FOOTER_EMAIL_LINK: &str = "mailto:hello@sourceoftruth.dev";
  pub const FOOTER_EXPLORE_LABEL: &str = "Explore";
  pub const FOOTER_PROJECT_LABEL: &str = "Project";
  pub const FOOTER_CONTACT_LABEL: &str = "Contact";
  pub const FOOTER_GITHUB_LABEL: &str = "GitHub";
  pub const FOOTER_DISCUSSIONS_ICON_LABEL: &str = "Discussions";
  pub const FOOTER_ISSUES_ICON_LABEL: &str = "Report an issue";
  pub const FOOTER_SOCIAL_LABEL: &str = "Social links";
  pub const FOOTER_DISCUSSIONS_URL: &str = configuration::FOOTER_DISCUSSIONS_URL;
  pub const FOOTER_ISSUES_URL: &str = configuration::FOOTER_ISSUES_URL;
  pub const FOOTER_DESKTOP_LEGAL: &str = configuration::FOOTER_LEGAL;
  pub const FOOTER_MOBILE_LEGAL: &str = configuration::FOOTER_LEGAL_TAGLINE;
  pub const FOOTER_REVISION: &str = configuration::BUILD_REVISION_SHORT;
  pub const FOOTER_REVISION_URL: &str = configuration::REPOSITORY_COMMIT_URL;
  pub const FOOTER_REVISION_LABEL: &str = "Build revision";
  pub const HERO_TAGLINE: &str = "Say it once.";
  pub const HERO_COPY: &str = "The memory layer for tools and teams.";
  pub const HERO_PRIMARY_LINK: &str = "/create-your-vault";
  pub const HERO_PRIMARY_ACTION: &str = "Create your vault";
  pub const HERO_SECONDARY_LINK: &str = "#ledger-results";
  pub const HERO_SECONDARY_ACTION: &str = "What’s real today?";
  pub const HERO_TOOLS: &str = "Works with Codex, Pi, Hermes, VS Code and more.";
  pub const HERO_CLOSING_ACTION: &str = "Try it on your machine";
  pub const HERO_DOCS_LABEL: &str = "Docs";
  pub const HERO_PDF_LABEL: &str = "Presentation PDF";
  pub const HERO_CHAT_NOTE: &str = "I never told it this.";
  pub const HERO_CARD_LABEL: &str = "Team";
  pub const HERO_EXAMPLE: &str = "We ship on Tuesdays. Postgres, not Mongo.";
  pub const HERO_EDITOR_LABEL: &str = "Editor";
  pub const HERO_EDITOR_META: &str = "release.ts";
  pub const HERO_EDITOR_COMMENT: &str = "// We ship on Tuesdays. Postgres, not Mongo.";
  pub const HERO_EDITOR_CODE: &str = "export const releaseDay = \"Tuesday\";";
  pub const HERO_AGENT_LABEL: &str = "Local Agent";
  pub const HERO_AGENT_ECHO: &str = "We ship on Tuesdays. Postgres, not Mongo.";
  pub const HERO_CHAT_LABEL: &str = "Chat";
  pub const HERO_CHAT_META: &str = "New session";
  pub const HERO_CHAT_USER: &str = "Ready to cut the release?";
  pub const HERO_CHAT_REPLY: &str =
    "Picked up where we left off: Tuesday releases, Postgres. Want me to draft the migration?";
  pub const HERO_DESK_LABEL: &str = "Crafted desk showing Editor and Local Agent strips, a large Chat window that already knows the decision, and a handwritten Team index card at the lower left";

  pub const SECTION_OLD_WAY_COPY: &str = "Every new chat starts from zero, so people repeat the same context.";
  pub const SECTION_ROOMS_COPY: &str = "Visibility labels are meaningful, but Git repository access can read every folder. Public Notes serves public entries only; it does not redact a shared vault by viewer.";
  pub const SECTION_SPECIMEN_COPY: &str =
    "Each entry is a Markdown file with YAML frontmatter. The folder name must match its visibility label.";
  pub const SECTION_ROUTE_COPY: &str = "Write and validate the Markdown, commit it, prepare a derived mirror, then expose the mirror to connected tools through read-only access.";
  pub const SECTION_KNOWING_COPY: &str =
    "Facts and decisions, short always-on rules, and on-demand skills use separate entry types and retrieval paths.";
  pub const SECTION_CONNECT_COPY: &str = "Connect only clients you trust with all committed vault entries, including private ones. The broker runs as the owning user and does not provide per-agent isolation.";
  pub const SECTION_PROPOSAL_COPY: &str = "NEXT: agent write proposals are not shipped. A future review flow would keep suggestions separate until a person accepts them. People can already edit working files in local Vault Search.";
  pub const SECTION_TOOLS_COPY: &str = "Client verification is specific to each app and fixture. MCP support alone does not establish compatibility or acceptance.";
  pub const SECTION_STATUS_COPY: &str = "Evidence reflects the recorded baseline and follow-up trials. Synthetic access tests do not establish broad client acceptance or a fresh-machine pass.";
  pub const SECTION_CLOSING_COPY: &str = "Clone the repository, enter its directory, then use direnv or Nix to load the development environment. Linux is the primary target; Docker is experimental.";

  pub const HOME_REPEAT_LINES: [&str; 14] = [
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
    "We ship on Tuesdays. Postgres, not Mongo.",
  ];
  pub const OLD_WAY_TALLY: &str = "||||/ ||||/ ||||";
  pub const OLD_WAY_TALLY_CAPTION: &str = "14 times · this week";
  pub const OLD_WAY_EXAMPLE_LABEL: &str = "Synthetic example: ";

  pub const HOME_NAV: [(&str, &str); 7] = [
    ("#old-way", "The old way"),
    ("#rooms", "Rooms & keys"),
    ("#tools", "Tools"),
    ("#status", "Status"),
    ("/docs", "Docs"),
    ("/presentation.pdf", "Presentation PDF"),
    (REPOSITORY_URL, "GitHub"),
  ];

  pub const HOME_ROOMS_COLUMNS: [(&str, &str, &str, &str); 3] = [
    (
      "PUBLIC",
      "Team release notes",
      "Public Notes serves this area only",
      "shared",
    ),
    (
      "INTERNAL",
      "Architecture review",
      "Repository collaborators can read it",
      "shared",
    ),
    (
      "PRIVATE",
      "Personal reminder: Thursday at 3pm",
      "Owner broker clients can read committed entries",
      "ask-first",
    ),
  ];
  pub const ROOMS_TALLY: &str = "||||/ ||||/ ||||/ ||||";

  pub const HOME_ROUTE_STATIONS: [(&str, &str, &str, &str); 5] = [
    ("01", "Write", "Original Markdown", "canonical"),
    ("02", "Validate", "Labels and fields", "canonical"),
    ("03", "Commit", "Git history", "committed"),
    ("04", "Prepare", "Derived mirror", "derived"),
    ("05", "Tools read", "Read-only access", "derived"),
  ];

  pub const HOME_KNOWING: [(&str, &str, &str, &str); 3] = [
    ("Remember", "Facts and decisions", "Memory entries", "01"),
    (
      "Always do",
      "Scoped standing rules",
      "Always-on source budget: 512 tokens and 2,048 bytes combined",
      "02",
    ),
    (
      "Know how",
      "Skills selected on demand",
      "Cross-client skill acceptance remains open",
      "03",
    ),
  ];

  pub const HOME_CONNECT_CLIENTS: [(&str, &str); 4] = [
    ("Codex", "read-only search/read tested"),
    ("Pi", "read-only search/read tested"),
    ("Hermes", "read-only search/read tested"),
    (
      "VS Code Copilot Agent chat",
      "isolated synthetic read tested; connector acceptance open",
    ),
  ];

  pub const HOME_TOOL_ROWS: [(&str, &str); 3] = [
    ("Local agents", "Codex, Pi, Hermes"),
    ("Editor", "VS Code Copilot Agent chat (isolated synthetic read test)"),
    ("Deferred", "Cursor re-verification remains open"),
  ];

  pub const HOME_LEDGER_ROWS: [(&str, &str, &str); 9] = [
    (
      "Git-backed Markdown vault and visibility validation",
      "Working today",
      "available",
    ),
    ("Local Vault Search and browser editing", "Working today", "available"),
    (
      "Codex, Pi, and Hermes synthetic read-only search/read",
      "Verified in fixtures",
      "verified",
    ),
    (
      "VS Code Copilot Agent chat isolated synthetic read",
      "Broader connector acceptance open",
      "open",
    ),
    ("Fresh-machine acceptance", "Still open", "open"),
    ("Cursor re-verification", "Deferred", "deferred"),
    ("Agent write proposals", "Next", "next"),
    ("Task and session store", "Next", "next"),
    ("Hosted deployment with per-agent identities", "Next", "next"),
  ];

  pub const HOME_COPY_COMMANDS: [(&str, &str); 4] = [
    (configuration::CLONE_COMMAND, "Copy clone command"),
    (configuration::CLONE_DIR, "Copy directory command"),
    ("direnv allow", "Copy direnv command"),
    (".web", "Copy app command"),
  ];

  pub const HOME_FONTS: [(&str, &[u8]); 7] = [
    (
      "fraunces-normal.woff2",
      include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/fonts/fraunces-normal.woff2"
      )),
    ),
    (
      "fraunces-italic.woff2",
      include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/fonts/fraunces-italic.woff2"
      )),
    ),
    (
      "inter-normal.woff2",
      include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/fonts/inter-normal.woff2"
      )),
    ),
    (
      "plus-jakarta-sans-normal.woff2",
      include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/fonts/plus-jakarta-sans-normal.woff2"
      )),
    ),
    (
      "lilex-normal.woff2",
      include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/fonts/lilex-normal.woff2"
      )),
    ),
    (
      "space-grotesk-normal.woff2",
      include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/fonts/space-grotesk-normal.woff2"
      )),
    ),
    (
      "instrument-serif-italic.woff2",
      include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/fonts/instrument-serif-italic.woff2"
      )),
    ),
  ];

  pub const STAMP_SYNTHETIC: &str = "SYNTHETIC";
  pub const STAMP_READ_ONLY: &str = "READ ONLY";
  pub const STAMP_NEXT: &str = "NEXT · NOT SHIPPED";
  pub const STAMP_ASK_FIRST: &str = "ASK FIRST";

  pub const OLD_WAY_NOTE: &str = "Explained 14 times this week.";
  pub const OLD_WAY_TITLE: &str = "Every conversation starts from zero.";
  pub const ROOMS_NOTE: &str = "Same vault. Different visibility labels.";
  pub const ROOMS_TITLE: &str = "A label describes visibility. It doesn’t hide a shared folder.";
  pub const ROOMS_FINE_PRINT: &str = "Separate synthetic notes, not filtered views. Repository access and connected owner clients can read committed private entries; Public Notes serves public entries only.";
  pub const ROOMS_SECTION_LABEL: &str = "Separate entries per visibility label. Repository access reads all folders; Public Notes serves public entries only.";

  pub const SPECIMEN_ROWS: [(&str, &str); 4] = [
    ("Type", "decision"),
    ("Written by", "manual (example metadata)"),
    ("Kept in", "notes/internal/memory/decisions/"),
    ("Status", "active"),
  ];
  pub const SPECIMEN_NOTE: &str = "Readable files, useful labels.";
  pub const SPECIMEN_TITLE: &str = "Plain Markdown carries the context.";
  pub const SPECIMEN_EXAMPLE: &str = "---\nid: decision-release-day\ntype: decision\ntitle: Release day\ncreated: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\nvisibility: internal\nlifecycle: active\ntags: [release, database]\n---\nWe ship on Tuesdays. Postgres, not Mongo.";
  pub const SPECIMEN_HOOD: &str = "Folder sets visibility; it does not override repository access. Keep secrets out. Validation catches known patterns but cannot guarantee all secrets. Lifecycle values: draft, active, superseded, expired.";

  pub const ROUTE_NOTE: &str = "Ink is canonical. The search copy can be rebuilt.";
  pub const ROUTE_TITLE: &str = "A short route from source to search.";
  pub const ROUTE_HOOD: &str = "Basic Memory is a prepared mirror used for search. Preparation may normalize that mirror; serving and broker access are read-only. Local Vault Search includes working-copy edits; broker reads use a prepared committed snapshot, including private entries.";
  pub const ROUTE_HOOD_BROKER: &str =
    "The broker runs with the owner’s identity. It is read-only, but does not isolate connected clients.";

  pub const KNOWING_NOTE: &str = "Different context, different retrieval.";
  pub const KNOWING_TITLE: &str = "Memory, rules, and skills each have a place.";
  pub const KNOWING_HOOD: &str = "The 512 o200k_base tokens and 2,048 UTF-8 bytes limits apply together to always-on sources, not the entire prompt or runtime budget. Skills are selected on demand; cross-client acceptance remains open.";

  pub const CONNECT_NOTE: &str = "Connect only clients you trust.";
  pub const CONNECT_TITLE: &str = "The broker shares its owner’s access.";
  pub const CONNECT_PANEL_TITLE: &str = "Connect an app";
  pub const CONNECT_PANEL_EYEBROW: &str = "CLIENT ACCESS · SYNTHETIC TESTS";
  pub const CONNECT_PANEL_NOTE: &str = "Illustrative panel only; this page does not connect or verify a client. Actual connections are managed in local Vault Search.";
  pub const CONNECT_PANEL_LINK: &str = "Open local Vault Search →";
  pub const CONNECT_SCOPE: &str = "Connected clients run as the owner and can read all committed entries, including private. Per-agent isolation is not available.";
  pub const CONNECT_HOOD: &str = "Codex, Pi, and Hermes have synthetic read-only search/read evidence after refresh. VS Code Copilot Agent chat has an isolated synthetic read; broader connector acceptance remains open. These tests do not establish general acceptance.";

  pub const PROPOSAL_NOTE: &str = "A future proposal waits for a person.";
  pub const PROPOSAL_TITLE: &str = "Keep future changes reviewable.";
  pub const PROPOSAL_SLIP_LABEL: &str = "Example proposal";
  pub const PROPOSAL_SLIP_SOURCE: &str = "Suggested change from Pi: add ‘Rollbacks need approval’";
  pub const PROPOSAL_SLIP_DIFF: &str = "+ Rollbacks need approval.";
  pub const PROPOSAL_SLIP_STATIC: &str = "Static illustration only. Proposal controls are not live.";
  pub const PROPOSAL_ACTIONS: [&str; 3] = ["Approve", "Decline", "Edit"];
  pub const PROPOSAL_HOOD: &str = "Agent write proposals are a future roadmap item. People can already edit local working files in Vault Search; agents currently have read-only broker tools.";

  pub const TOOLS_NOTE: &str = "Support is something to verify.";
  pub const TOOLS_TITLE: &str = "Different clients, separate evidence.";
  pub const TOOLS_FINE_PRINT: &str = "No universal MCP compatibility is implied. Repository collaborators and connected owner clients can read committed private files; Public Notes is public-only.";
  pub const TOOLS_TABLE_LABEL: &str = "One protocol, many seats.";
  pub const TOOLS_INVITE: &str = "Connect a supported MCP client and verify its access.";

  pub const STATUS_NOTE: &str = "Read-access evidence · Dec 3, 2026";
  pub const STATUS_TITLE: &str = "Working software, with open gates.";
  pub const STATUS_FINE_PRINT: &str = "Fresh-machine acceptance remains open. Synthetic fixture tests do not establish broad acceptance, per-agent isolation, or production readiness.";
  pub const LEDGER_TITLE: &str = "Project ledger";
  pub const LEDGER_DATE: &str = "EVIDENCE SNAPSHOT · DEC 3, 2026";
  pub const LEDGER_GROUP: &str = "Available and evidence-specific work";

  pub const CLOSING_EYEBROW: &str = "§ 11 · START HERE";
  pub const CLOSING_HEADLINE: &str = "Say it once.";
  pub const CLOSING_FINE_PRINT: &str = "Use direnv allow when direnv is installed, or enter the flake with nix develop. .web opens a browser on first use. Linux is the primary target; Docker is experimental. The documented Docker Desktop, Windows, and macOS workflow does not provide private Vault Search.";
  pub const CLOSING_ACTIONS: [(&str, &str); 2] = [
    ("/docs", "Read developer docs"),
    ("/presentation.pdf", "Download presentation PDF"),
  ];

  pub const FOOTER_TAGLINE: &str = "Plain files. Reviewable history.";
  pub const FOOTER_LINKS: [(&str, &str); 4] = [
    ("/docs", "Docs"),
    ("/presentation.pdf", "Presentation PDF"),
    (REPOSITORY_URL, "GitHub"),
    (LICENSE_URL, LICENSE_NAME),
  ];

  pub const HOOD_LABEL: &str = "Under the hood";
  pub const HOOD_DOCS_LINK: &str = "Read more in the docs →";

  // Section eyebrows
  pub const SECTION_OLD_WAY_EYEBROW: &str = "THE OLD WAY";
  pub const SECTION_ROOMS_EYEBROW: &str = "RIGHT KEYS, RIGHT ROOMS";
  pub const SECTION_SPECIMEN_EYEBROW: &str = "A NOTE, UP CLOSE";
  pub const SECTION_ROUTE_EYEBROW: &str = "FROM NOTE TO TOOL";
  pub const SECTION_KNOWING_EYEBROW: &str = "WHAT YOUR TOOLS LEARN";
  pub const SECTION_CONNECT_EYEBROW: &str = "CONNECT IN A MINUTE";
  pub const SECTION_PROPOSAL_EYEBROW: &str = "NEXT: TOOLS PROPOSE, YOU DECIDE";
  pub const SECTION_TOOLS_EYEBROW: &str = "WHO'S AT THE TABLE";
  pub const SECTION_STATUS_EYEBROW: &str = "HONEST STATUS";
  pub const ROUTE_STATIONS_LABEL: &str = "Five station route";
  pub const KNOWING_CATALOGUE_LABEL: &str = "Three kinds of context";

  // Copy button label
  pub const COPY_BUTTON_LABEL: &str = "Copy";

  pub const ROUTE: &str = "/";
  pub const STYLESHEET: &str = include_str!(concat!(env!("APP_STYLES_DIR"), "home.css"));
  pub const NAV_SCRIPT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/scripts/home-nav.js"
  ));

  pub const NOTES_LINK: &str = "Public notes";
  pub const NOTES_TITLE: &str = "Public notes";
  pub const NOTES_BACK: &str = configuration::NOTES_BACK_LABEL;

  // Homepage redesign (adapted from .docs/design): hero instrument + ribbon.
  pub const HERO_BADGE: &str = "Rust-driven · Git-backed · MIT";
  pub const HERO_BADGE_META: &str = "Early-stage, in active dev";
  pub const HERO_SUB_1: &str = "The memory layer";
  pub const HERO_SUB_2: &str = "for tools and teams.";
  pub const HERO_LEAD_A: &str = concat!("Tell one app how you like things done, and the next one starts from zero. ", env!("CFG_BRAND_NAME"), " keeps what you’ve said in");
  pub const HERO_LEAD_STRONG: &str = "plain Markdown files with YAML frontmatter in Git";
  pub const HERO_LEAD_B: &str = "— where people, tools, and agents read from one record you own.";
  pub const HERO_CLONE_CMD: &str = concat!("git clone ", env!("CFG_REPOSITORY_URL"), ".git");
  pub const HERO_COPY_LABEL: &str = "Copy git clone command";
  pub const HERO_COPIED_LABEL: &str = "Copied git clone command";
  pub const HERO_COPIED_LIVE: &str = "Copied git clone command to clipboard";
  pub const HERO_INSPECT_INTRO: &str = "Three lines this homepage refuses to blur";
  pub const HERO_INSPECT_WORKING: &str = "Working today";
  pub const HERO_INSPECT_FIXTURE: &str = "Fixture-tested";
  pub const HERO_INSPECT_NEXT: &str = "Next / not shipped";
  pub const HERO_FIELD_LABEL: &str = "Field view 01";
  pub const HERO_FIELD_TITLE: &str = "One record, many seats";
  pub const HERO_MODE_GROUP_LABEL: &str = concat!("Compare chat memory without and with ", env!("CFG_BRAND_SHORT"));
  pub const HERO_MODE_ZERO: &str = "Every chat at zero";
  pub const HERO_MODE_APP: &str = concat!("With ", env!("CFG_BRAND_SHORT"));
  pub const HERO_SOURCE_FILE: &str = "release-day.md";
  pub const HERO_SOURCE_BADGE: &str = "internal";
  pub const HERO_SOURCE_META_1: &str = "type: decision";
  pub const HERO_SOURCE_META_2: &str = "lifecycle: active";
  pub const HERO_SOURCE_COMMITTED: &str = "Committed in Git";
  pub const HERO_SOURCE_PATH: &str = "notes/internal/memory/decisions/";
  pub const HERO_ZERO_LABEL: &str = "No shared file";
  pub const HERO_ZERO_COMMITS: &str = "0 commits";
  pub const HERO_ZERO_QUOTE: &str = "“I already told the other chat this.”";
  pub const HERO_ZERO_BODY: &str =
    "The decision exists in someone’s head or an old thread — nowhere your next tool reads.";
  pub const HERO_ZERO_FOOT: &str = "context: chat history only · uncommitted";
  pub const HERO_READONLY_LABEL: &str = "Read-only access";
  pub const HERO_ISOLATED_LABEL: &str = "isolated";
  pub const HERO_MOBILE_APP: &str = "read-only · committed snapshot";
  pub const HERO_MOBILE_ZERO: &str = "four separate chat histories";
  pub const HERO_FOOT_BROKER: &str = "read-only broker";
  pub const HERO_FOOT_PATH: &str = "notes/internal/memory/decisions/…";
  pub const HERO_FOOT_WRITES: &str = "writes rejected";
  pub const HERO_FOOT_ZERO: &str = "Same prompt, four chats — context repeated by hand.";
  pub const HERO_FLIP_LABEL: &str = "Flip view";
  pub const HERO_CAPTION: &str = concat!("SYNTHETIC ILLUSTRATION — Tuesday/Postgres example from ", env!("CFG_BRAND_SHORT"), "’s homepage");
  pub const HERO_CAPTION_META: &str = "Diagram · no live link";
  pub const HOME_PRINCIPLES: [&str; 6] = [
    "Files are authoritative",
    "Git provides history",
    "Tools are replaceable",
    "Humans stay in control",
    "No secrets in the vault",
    "Start simple",
  ];
  pub const RIBBON_LABEL: &str = "Design principles from README.md";

  // Homepage redesign §01 anatomy: demo vault files (adapted from
  // .docs/design data/vaultFiles.ts; four verbatim repository files,
  // two explicitly synthetic site examples).
  pub struct VaultFileSample {
    pub key: &'static str,
    pub path: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub subpath: &'static str,
    pub visibility: &'static str,
    pub synthetic: bool,
    pub origin_label: &'static str,
    pub blurb: &'static str,
    pub github_url: &'static str,
    pub content: &'static str,
  }

  pub const VAULT_FILE_SAMPLES: [VaultFileSample; 6] = [
    VaultFileSample {
      key: "rust-core",
      path: "notes/public/rules/rust/core.md",
      name: "core.md",
      group: "public",
      subpath: "rules/rust/",
      visibility: "public",
      synthetic: false,
      origin_label: "Real file in repository",
      blurb: "The always-on Rust rule core. Notice scope.languages, always: true, version, and summaries pointing to other rule IDs.",
      github_url: concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/public/rules/rust/core.md"),
      content: r"---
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
    VaultFileSample {
      key: "skill-commit",
      path: "notes/public/skills/commit-messages.md",
      name: "commit-messages.md",
      group: "public",
      subpath: "skills/",
      visibility: "public",
      synthetic: false,
      origin_label: "Real file in repository",
      blurb: "A public skill fetched on demand. Its secrets list is empty, and status is active rather than draft or deprecated.",
      github_url: concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/public/skills/commit-messages.md"),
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
    VaultFileSample {
      key: "decision-markdown",
      path: "notes/internal/memory/decisions/2026-11-28-use-markdown-for-the-vault.md",
      name: "2026-11-28-use-markdown-for-the-vault.md",
      group: "internal",
      subpath: "memory/decisions/",
      visibility: "internal",
      synthetic: false,
      origin_label: "Real dogfooded file",
      blurb: concat!(env!("CFG_BRAND_SHORT"), "’s own recorded decision to use Markdown and Git — stored as a decision entry inside notes/internal/memory/decisions/."),
      github_url: concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/memory/decisions/2026-11-28-use-markdown-for-the-vault.md"),
      content: concat!(r##"---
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
- relates_to [[2026-11-28-"##, env!("CFG_BRAND_SLUG"), r##"]]"##),
    },
    VaultFileSample {
      key: "preference-terse",
      path: "notes/internal/memory/preferences/2026-11-28-terse-documentation.md",
      name: "2026-11-28-terse-documentation.md",
      group: "internal",
      subpath: "memory/preferences/",
      visibility: "internal",
      synthetic: false,
      origin_label: "Real dogfooded file",
      blurb: "A recorded working preference, not a hard rule. Rules carry scope and enforcement metadata; preferences record how you like things done.",
      github_url: concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/memory/preferences/2026-11-28-terse-documentation.md"),
      content: r"---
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
    VaultFileSample {
      key: "release-day",
      path: "notes/internal/memory/decisions/release-day.md",
      name: "release-day.md",
      group: "internal",
      subpath: "memory/decisions/",
      visibility: "internal",
      synthetic: true,
      origin_label: "Synthetic · live-site example",
      blurb: concat!("The fictional release decision from ", env!("CFG_BRAND_SHORT"), "’s existing homepage. Kept verbatim and explicitly labeled synthetic — like ", env!("CFG_BRAND_SHORT"), " labels its own examples."),
      github_url: "",
      content: r"---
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
    VaultFileSample {
      key: "private-reminder",
      path: "notes/private/memory/preferences/personal-reminder.md",
      name: "personal-reminder.md",
      group: "private",
      subpath: "memory/preferences/",
      visibility: "private",
      synthetic: true,
      origin_label: "Synthetic · fixture",
      blurb: "An illustrative private entry. Git collaborators and owner-broker clients can still read committed private files in their planes — Public Notes does not serve them.",
      github_url: "",
      content: r"---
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

  pub const ANATOMY_EYEBROW: &str = "§ 01 · A note, up close";
  pub const ANATOMY_TITLE: &str = "Plain Markdown carries the context.";
  pub const ANATOMY_INTRO_A: &str =
    "Open any entry in a terminal, diff it in Git, or hand it to a tool. Four files below are";
  pub const ANATOMY_INTRO_STRONG: &str = concat!("verbatim from ", env!("CFG_BRAND_SHORT"), "’s own vault");
  pub const ANATOMY_INTRO_B: &str =
    "on GitHub; the other two are the existing site’s examples, explicitly marked synthetic.";
  pub const ANATOMY_GROUPS: [(&str, &str); 3] = [
    ("public", "world-readable notes"),
    ("internal", "team / repo"),
    ("private", "owner plane"),
  ];
  pub const ANATOMY_TREE_BADGE: &str = "Sample vault";
  pub const ANATOMY_LEGEND_REPO: &str = "Verbatim on main";
  pub const ANATOMY_LEGEND_SYNTH: &str = "Synthetic";
  pub const ANATOMY_BADGE_REPO: &str = "Repo";
  pub const ANATOMY_BADGE_SYNTH: &str = "Synth";
  pub const ANATOMY_LIFECYCLE_TITLE: &str = "Lifecycle is a state machine, not a deletion.";
  pub const ANATOMY_LIFECYCLE_BODY_A: &str = "Lifecycle values:";
  pub const ANATOMY_LIFECYCLE_BODY_B: &str = ". Selectors filter inactive entries; history stays in Git.";
  pub const ANATOMY_ORIGIN_SYNTH: &str = "Synthetic";
  pub const ANATOMY_VERIFY: &str = "Verify on GitHub";
  pub const ANATOMY_VIEW_GROUP_LABEL: &str = "View mode";
  pub const ANATOMY_VIEW_RAW: &str = "Raw Markdown";
  pub const ANATOMY_VIEW_RENDERED: &str = "Rendered note";
  pub const ANATOMY_INJECT: &str = "Inject error";
  pub const ANATOMY_RESET: &str = "Reset";
  pub const ANATOMY_VALIDATE: &str = "Validate";
  pub const ANATOMY_EDITOR_BADGE: &str = "Editable demo · frontmatter + body";
  pub const ANATOMY_VALID_TITLE: &str = "Demo schema check passed — 0 issues";
  pub const ANATOMY_VALID_META: &str = "Required fields · type rules · visibility · lifecycle";
  pub const ANATOMY_VALID_CHECKED: &str = "checked in browser";
  pub const ANATOMY_VALID_FOOT_A: &str = "Browser demonstration only. Real validation runs in-process in Rust:";
  pub const ANATOMY_VALID_FOOT_B: &str = ". Checks catch known patterns — never put secrets in the vault.";
  pub const ANATOMY_VALID_CMD: &str = "cargo run -p xtask --bin validate-vault";
  pub const ANATOMY_FOOT_NOTE: &str =
    "Folder name matches visibility in these examples — but folders don’t lock out Git.";
  pub const ANATOMY_FOOT_CTA: &str = "Test that boundary ↓";

  // Homepage redesign §02 access: seat simulator (adapted from
  // .docs/design AccessSection.tsx). evaluateAccess truth table is
  // implemented in Rust for the SSR default and mirrored in the
  // home script for interactive switching.
  pub struct AccessSeat {
    pub id: &'static str,
    pub label: &'static str,
    pub sub: &'static str,
    pub icon: &'static str,
    pub verdict: &'static str,
  }

  pub const ACCESS_SEATS: [AccessSeat; 4] = [
    AccessSeat {
      id: "public-notes",
      label: "Public Notes",
      sub: "Anonymous web reader",
      icon: "globe",
      verdict: "Public Notes (NoteDiscovery) serves public entries only. It does not filter a shared vault for different viewers — separate public entries are what it mounts.",
    },
    AccessSeat {
      id: "git",
      label: "Git collaborator",
      sub: "Repository access",
      icon: "git-branch",
      verdict: "Repository access equals reading every committed folder — public, internal, and private. Collaborators who should not read the whole repo do not get repository access.",
    },
    AccessSeat {
      id: "broker",
      label: "Owner-broker client",
      sub: "Codex · Pi · Hermes · MCP",
      icon: "bot",
      verdict: "The broker runs with the owner’s identity. Connected clients can read all committed entries, including private ones. Per-agent isolation is not available — connect only clients you trust.",
    },
    AccessSeat {
      id: "local",
      label: "Local Vault Search",
      sub: "You in local app session",
      icon: "monitor",
      verdict: "Local Vault Search runs in your authenticated local session. It includes working-copy edits in search and saves Markdown body edits back to working files while preserving frontmatter.",
    },
  ];

  pub struct AccessRoomCard {
    pub id: &'static str,
    pub title: &'static str,
    pub body: &'static str,
    pub meta: &'static str,
    pub visibility: &'static str,
    pub folder: &'static str,
  }

  pub const ACCESS_ROOM_CARDS: [AccessRoomCard; 6] = [
    AccessRoomCard {
      id: "pub-notes",
      title: "Team release notes",
      body: "Public release calendar and changelog summary.",
      meta: "type: fact · lifecycle: active",
      visibility: "public",
      folder: "notes/public/memory/",
    },
    AccessRoomCard {
      id: "pub-skill",
      title: "commit-messages",
      body: "Imperative subject ≤ 72 chars. Explain why, not what.",
      meta: "type: skill · status: active",
      visibility: "public",
      folder: "notes/public/skills/",
    },
    AccessRoomCard {
      id: "int-arch",
      title: "Architecture review",
      body: "Broker socket layout, mirror preparation, and open gates.",
      meta: "type: decision · visibility: internal",
      visibility: "internal",
      folder: "notes/internal/memory/decisions/",
    },
    AccessRoomCard {
      id: "int-release",
      title: "Release day",
      body: "We ship on Tuesdays. Postgres, not Mongo.",
      meta: "type: decision · visibility: internal",
      visibility: "internal",
      folder: "notes/internal/memory/decisions/",
    },
    AccessRoomCard {
      id: "priv-rem",
      title: "Personal reminder",
      body: "Personal reminder: Thursday at 3pm.",
      meta: "type: preference · visibility: private",
      visibility: "private",
      folder: "notes/private/memory/preferences/",
    },
    AccessRoomCard {
      id: "priv-comp",
      title: "Private companion skill",
      body: "Sensitive runbook steps. Public skill names this ID only.",
      meta: "type: skill · visibility: private",
      visibility: "private",
      folder: "notes/private/skills/",
    },
  ];

  pub const ACCESS_EYEBROW: &str = "§ 02 · Right keys, right rooms";
  pub const ACCESS_TITLE_A: &str = "A label describes visibility.";
  pub const ACCESS_TITLE_B: &str = "It doesn’t hide a shared folder.";
  pub const ACCESS_INTRO_A: &str = "Pick who is reading. Then add an uncommitted edit to see the difference between";
  pub const ACCESS_INTRO_B: &str = "and a";
  pub const ACCESS_INTRO_C: &str = "your working tree";
  pub const ACCESS_INTRO_D: &str = "committed snapshot";
  pub const ACCESS_STEP1: &str = "Step 1 · Choose a reader";
  pub const ACCESS_STEP1_META: &str = "Simulated · based on documented access planes";
  pub const ACCESS_STEP2: &str = "Step 2 · Simulate a working-copy edit in internal/";
  pub const ACCESS_DRAFT_NONE: &str =
    "No extra draft exists yet. Click “Edit locally” to write an uncommitted Markdown file.";
  pub const ACCESS_DRAFT_WORKING: &str =
    "Saved to disk in notes/internal/, not committed. Watch who can read it right now.";
  pub const ACCESS_DRAFT_COMMITTED: &str =
    "Committed to Git and broker index refreshed. Now watch it still skip Public Notes.";
  pub const ACCESS_EDIT_LOCAL: &str = "1. Edit locally";
  pub const ACCESS_IN_WORKING: &str = "1 · In working copy";
  pub const ACCESS_COMMIT_BTN: &str = "2. Commit + Refresh index";
  pub const ACCESS_RESET: &str = "Reset";
  pub const ACCESS_ROOMS: [(&str, &str, &str, &str); 3] = [
    ("public", "PUBLIC", "notes/public/", "Eligible for Public Notes"),
    ("internal", "INTERNAL", "notes/internal/", "Repo & team context"),
    (
      "private",
      "PRIVATE · ASK FIRST",
      "notes/private/",
      "Never public-distributed",
    ),
  ];
  pub const ACCESS_DRAFT_TITLE: &str = "Cutover runbook (new edit)";
  pub const ACCESS_DRAFT_BODY: &str = "Draft steps added in your local editor. Mentions internal cutover window.";
  pub const ACCESS_DRAFT_META: &str = "visibility: internal";
  pub const ACCESS_DRAFT_BADGE_W: &str = "UNCOMMITTED";
  pub const ACCESS_DRAFT_BADGE_C: &str = "COMMITTED + INDEXED";
  pub const ACCESS_VIEWING_AS: &str = "Viewing as:";
  pub const ACCESS_BROKER_TOOLS: &str =
    "tools: bm_search · bm_read · rules_select · skills_select · owner_skills_select";
  pub const ACCESS_CHECK_ISOLATION: &str = "Check isolation evidence";
  pub const ACCESS_LEDGER_DETAILS: &str = "Ledger details";
  pub const ACCESS_FOOT_NOTE: &str = "Illustrative cards, not live connections. Public Notes appears when configured; Vault Search and “Connect an app” live only inside your local app session.";
  pub const ACCESS_NOT_ACCESSIBLE: &str = "Not accessible";
  pub const ACCESS_READABLE: &str = "Readable";
  pub const ACCESS_NOT_RETURNED: &str = "Content not returned to this reader";

  // Homepage redesign §03 pipeline (adapted from .docs/design
  // PipelineSection.tsx): five steps, canonical vs derived, discard
  // + rebuild simulation. Step visuals are Rust-rendered; the
  // script re-renders detail text from this data.
  pub struct PipelineStep {
    pub num: &'static str,
    pub short: &'static str,
    pub label: &'static str,
    pub derived: bool,
    pub title: &'static str,
    pub body: &'static str,
    pub points: [&'static str; 3],
    pub ledger_ref: &'static str,
    pub ledger_label: &'static str,
  }

  pub const PIPELINE_STEPS: [PipelineStep; 5] = [
    PipelineStep {
      num: "01",
      short: "Write",
      label: "Original Markdown",
      derived: false,
      title: "You write a file — not a database row.",
      body: "Each entry is a .md file with YAML frontmatter. People can already create and edit working files in local Vault Search, or write them in any editor.",
      points: [
        "Naming convention: YYYY-MM-DD-slug.md for dated entries (facts, decisions); slug.md for stable entries (procedures, projects).",
        "Six memory types plus rule and skill entry types in the schema.",
        "Working-copy files are not yet canonical commits.",
      ],
      ledger_ref: "L-01",
      ledger_label: "Canonical store in ledger",
    },
    PipelineStep {
      num: "02",
      short: "Validate",
      label: "Labels and fields",
      derived: false,
      title: "Schema validation runs in Rust.",
      body: "`cargo run -p xtask --bin validate-vault` validates the selected vault in-process in Rust, following your configuration and APP_VAULT_ROOT / VAULT_ROOT precedence.",
      points: [
        "Enforces entry schema fields, visibility and lifecycle values, and rule/skill metadata shapes.",
        "Flags known private-key and provider-token patterns, plus resolved-companion body/excerpt matches.",
        "Cannot prove arbitrary names are not secrets or catch paraphrases — never put secrets in entries.",
      ],
      ledger_ref: "L-02",
      ledger_label: "Validator scope in ledger",
    },
    PipelineStep {
      num: "03",
      short: "Commit",
      label: "Git history",
      derived: false,
      title: "Git is the audit log — and the undo.",
      body: "Canonical memory becomes durable when committed. The commit script validates and commits changed public notes from the vault’s own Git repository.",
      points: [
        "build/vault-commit.sh never pushes. Hosted setup also adds a remote without pushing content.",
        "History is your rollback: revert a bad decision, compare diffs in plain text.",
        "Broker reads use the committed snapshot — local working-copy edits don’t reach broker clients until committed and refreshed.",
      ],
      ledger_ref: "L-06",
      ledger_label: "Commit workflow in ledger",
    },
    PipelineStep {
      num: "04",
      short: "Prepare",
      label: "Derived mirror",
      derived: true,
      title: "Pristine source, separate writable mirror, read-only index.",
      body: concat!("Basic Memory adds permalinks during preparation. ", env!("CFG_BRAND_SHORT"), " prepares a mirror copy first, keeps a pristine archived source copy separate, and serves a read-only index — so canonical files stay unchanged."),
      points: [
        "Preparation may normalize the mirror copy (e.g. permalink, YAML layout); your notes/ files are not rewritten.",
        "Mirror/index state lives outside the vault (e.g. under $XDG_STATE_HOME/sot/vault/).",
        "Vault Search runs Basic Memory inside Bubblewrap on Linux.",
      ],
      ledger_ref: "L-12",
      ledger_label: "Mirror trial evidence",
    },
    PipelineStep {
      num: "05",
      short: "Tools read",
      label: "Read-only access",
      derived: true,
      title: "A stable launcher over an owner-only socket.",
      body: "Connected tools go through the broker on a local Unix socket with read-only tools. Refresh index swaps the active mirror while the launcher path stays stable — clients don’t have to restart.",
      points: [
        "Owner route tools: bm_search, bm_read, rules_select, skills_select, owner_skills_select.",
        "exact_source: true on rule/skill paths returns original UTF-8 bytes pinned to expected_snapshot_commit, with source_sha256.",
        "Read-only is not per-agent isolation — broker runs with the owner’s identity.",
      ],
      ledger_ref: "L-04",
      ledger_label: "Broker access in ledger",
    },
  ];

  pub const PIPELINE_EYEBROW: &str = "§ 03 · From note to tool";
  pub const PIPELINE_TITLE: &str = "A short route from source to search.";
  pub const PIPELINE_INTRO_A: &str = "The first three steps are canonical. The last two are";
  pub const PIPELINE_INTRO_STRONG: &str = "derived";
  pub const PIPELINE_INTRO_B: &str = "— you can throw them away and build them again from Git. Try it.";
  pub const PIPELINE_BAND_CANON: &str = "Canonical bedrock · files & Git history";
  pub const PIPELINE_BAND_DERIVED: &str = "Derived surface · rebuildable";
  pub const PIPELINE_BAND_AUTH: &str = "authoritative";
  pub const PIPELINE_SRC_BEFORE: &str = "notes/ + Git commits";
  pub const PIPELINE_SRC_OK: &str = "prepared mirror + read-only broker";
  pub const PIPELINE_SRC_GONE: &str = "mirror/index absent";
  pub const PIPELINE_DISCARD: &str = "Discard mirror & index (simulate)";
  pub const PIPELINE_REBUILDING: &str = "Rebuilding from Git…";
  pub const PIPELINE_REBUILD: &str = "Rebuild from Git commit";
  pub const PIPELINE_OFFLINE_BADGE: &str = "Derived layer offline · canonical layer intact";
  pub const PIPELINE_OFFLINE_TITLE: &str = "Delete the mirror. Lose zero memories.";
  pub const PIPELINE_OFFLINE_BODY_A: &str =
    "Steps 04 and 05 read from derived copies of committed files. Because Markdown in";
  pub const PIPELINE_OFFLINE_BODY_B: &str =
    "and Git commits in steps 01–03 are untouched, rebuilding the mirror brings search and broker reads right back.";
  pub const PIPELINE_OFFLINE_CTA: &str = "Rebuild mirror from Git";
  pub const PIPELINE_REBUILDING_SHORT: &str = "Rebuilding…";
  pub const PIPELINE_LOG_HEAD: &str = "# derived state · disposable";
  pub const PIPELINE_LOG_NOTES: &str = "✓ notes/ — canonical .md on disk";
  pub const PIPELINE_LOG_GIT: &str = "✓ .git/ — full commit history";
  pub const PIPELINE_LOG_MIRROR: &str = "✕ mirror/ — discarded";
  pub const PIPELINE_LOG_INDEX: &str = "✕ index db — discarded";
  pub const PIPELINE_STEP_PREFIX: &str = "STEP";
  pub const PIPELINE_DERIVED_BADGE: &str = "Derived · replaceable";
  pub const PIPELINE_CANON_BADGE: &str = "Canonical";
  pub const PIPELINE_GHOST_LABEL: &str = "Discarded · derived";
  pub const PIPELINE_VIS0_HEAD: &str = "# layout under notes/";
  pub const PIPELINE_VIS0_FOOT: &str = "Three visibility levels:";
  pub const PIPELINE_VIS0_FOOT_B: &str = ". Keep secrets out of all three.";
  pub const PIPELINE_VIS1_HEAD: &str = "# real command (README.md)";
  pub const PIPELINE_VIS1_CMD: &str = "$ cargo run -p xtask --bin validate-vault";
  pub const PIPELINE_VIS1_A: &str = "  reading configured vault root…";
  pub const PIPELINE_VIS1_B: &str = "  checking frontmatter schema & types…";
  pub const PIPELINE_VIS1_OK: &str = "vault: N entries valid";
  pub const PIPELINE_VIS1_NOTE: &str = "“vault: N entries valid” is the documented success format from";
  pub const PIPELINE_VIS1_NOTE_B: &str = "in README.md — shown here with N because this demo runs no validator.";
  pub const PIPELINE_VIS1_FILE: &str = "build/check.sh";
  pub const PIPELINE_VIS2_HEAD: &str = "# commit helper (never pushes)";
  pub const PIPELINE_VIS2_CMD: &str = "$ build/vault-commit.sh";
  pub const PIPELINE_VIS2_A: &str = "validates changed public notes";
  pub const PIPELINE_VIS2_B: &str = "creates a local Git commit";
  pub const PIPELINE_VIS2_C: &str = "remote: untouched (no push)";
  pub const PIPELINE_VIS3_SRC_SUB: &str = "Pristine archive · read-only";
  pub const PIPELINE_VIS3_SRC_SHA: &str = "SHA-256 unchanged";
  pub const PIPELINE_VIS3_MIR_SUB: &str = "Writable prep copy";
  pub const PIPELINE_VIS3_MIR_NOTE: &str = "May be normalized by Basic Memory";
  pub const PIPELINE_VIS4_HEAD: &str = "# snapshot-pinned exact-source read (rules / skills)";
  pub const PIPELINE_VIS4_CODE: &str = "bm_read {\n  identifier: \"public/rules/rust/core.md\",\n  exact_source: true,\n  expected_snapshot_commit: \"<commit>\"\n}";
  pub const PIPELINE_VIS4_RET: &str = "returns:";
  pub const PIPELINE_VIS4_RET_A: &str = "content (original UTF-8 bytes)";
  pub const PIPELINE_VIS4_RET_B: &str = "snapshot_commit · source_sha256";
  pub const PIPELINE_VIS4_NOTE_A: &str =
    "Client verifies the hash of returned bytes. Ordinary memory reads still use standard";
  pub const PIPELINE_VIS4_NOTE_B: &str = " (Basic Memory).";

  // Homepage redesign context types (adapted from .docs/design
  // ContextTypes.tsx + data/vaultFiles.ts MEMORY_TYPES): memory
  // chips, rules matcher demo, skills card, fine print.
  pub struct MemoryTypeInfo {
    pub type_name: &'static str,
    pub definition: &'static str,
    pub folder: &'static str,
    pub snippet: &'static str,
    pub real_id: &'static str,
  }

  pub const MEMORY_TYPE_INFOS: [MemoryTypeInfo; 6] = [
    MemoryTypeInfo {
      type_name: "fact",
      definition: "A recorded assertion about the world.",
      folder: "memory/facts/",
      snippet: "[fact] Markdown files are plain text and can be compared with Git diffs.",
      real_id: "fact-markdown-is-plain-text",
    },
    MemoryTypeInfo {
      type_name: "preference",
      definition: "A recorded choice or preferred way of working.",
      folder: "memory/preferences/",
      snippet: "[preference] Keep documentation terse and precise.",
      real_id: "preference-terse-documentation",
    },
    MemoryTypeInfo {
      type_name: "decision",
      definition: "A choice made with its context and rationale.",
      folder: "memory/decisions/",
      snippet: "[decision] Use Markdown with YAML frontmatter for the vault.",
      real_id: "decision-use-markdown-for-the-vault",
    },
    MemoryTypeInfo {
      type_name: "project",
      definition: "A body of work tracked as a project.",
      folder: "memory/projects/",
      snippet: concat!("[project] ", env!("CFG_BRAND_SHORT"), " is a Git-backed Markdown vault for canonical knowledge."),
      real_id: concat!("project-", env!("CFG_BRAND_SLUG")),
    },
    MemoryTypeInfo {
      type_name: "person",
      definition: "A record about a person.",
      folder: "memory/people/",
      snippet: "[person] Rowan Example is a fictional collaborator used as an example.",
      real_id: "person-example-collaborator",
    },
    MemoryTypeInfo {
      type_name: "procedure",
      definition: "Steps for carrying out a task.",
      folder: "memory/procedures/",
      snippet: "[procedure] Clone the repository to restore the vault files.",
      real_id: "procedure-restore-the-vault",
    },
  ];

  pub struct RuleSample {
    pub id: &'static str,
    pub summary: &'static str,
    pub languages: &'static str,
    pub paths: &'static str,
    pub always: bool,
    pub file: &'static str,
  }

  pub const RULE_SAMPLES: [RuleSample; 6] = [
    RuleSample {
      id: "rule-rust-core",
      summary: "Load scoped rules for all Rust work.",
      languages: "rust",
      paths: "",
      always: true,
      file: "rust/core.md",
    },
    RuleSample {
      id: "rule-rust-imports",
      summary: "Route implementation imports through the crate prelude.",
      languages: "rust",
      paths: "",
      always: false,
      file: "rust/imports.md",
    },
    RuleSample {
      id: "rule-nix-attrset-field-access",
      summary: "Prefer attrset field access to camelCase variables.",
      languages: "nix",
      paths: "",
      always: false,
      file: "nix/attrset-field-access.md",
    },
    RuleSample {
      id: "rule-nix-api",
      summary: "Follow the Nix API data style.",
      languages: "nix",
      paths: "API/nix/**/*.nix",
      always: false,
      file: "nix/api.md",
    },
    RuleSample {
      id: "rule-nix-libraries",
      summary: "Follow the Nix library style.",
      languages: "nix",
      paths: "Libraries/nix/**/*.nix",
      always: false,
      file: "nix/libraries.md",
    },
    RuleSample {
      id: "rule-shell-style",
      summary: "Follow the shell scripting style guide.",
      languages: "shell",
      paths: "",
      always: false,
      file: "shell/style.md",
    },
  ];

  pub struct SkillSample {
    pub id: &'static str,
    pub title: &'static str,
    pub version: u8,
    pub status: &'static str,
    pub path: &'static str,
    pub description: &'static str,
    pub lines: [&'static str; 3],
    pub github_url: &'static str,
  }

  pub const SKILL_SAMPLES: [SkillSample; 2] = [
    SkillSample {
      id: "skill-commit-messages",
      title: "commit-messages",
      version: 1,
      status: "active",
      path: "notes/public/skills/commit-messages.md",
      description: "Conventions for git commit messages. Use when creating or amending commits.",
      lines: [
        "Subject line: imperative mood (“Add feature”), max 72 characters, no trailing period.",
        "Body: focus on why the change was made and its context, rather than restating the diff.",
        "Security: never commit secrets, tokens, private keys, or generated credentials.",
      ],
      github_url: concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/public/skills/commit-messages.md"),
    },
    SkillSample {
      id: "skill-sh-utils",
      title: "sh-utils",
      version: 1,
      status: "active",
      path: "notes/public/skills/sh-utils.md",
      description: "Prefer modern CLI utilities (fd, rg, sd, bat, eza…) over find, grep, sed, cat… Use whenever searching or inspecting files.",
      lines: [
        "Prefer the modern tool when it is installed. If it is missing, fall back to the classic equivalent.",
        "Do not install anything to make a command work.",
        "Portability: scripts, CI steps, and Nix derivations should stick to POSIX tools unless already dependent.",
      ],
      github_url: concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/public/skills/sh-utils.md"),
    },
  ];

  pub const CONTEXT_EYEBROW: &str = "Memory · Rules · Skills";
  pub const CONTEXT_TITLE_A: &str = "Different jobs.";
  pub const CONTEXT_TITLE_B: &str = "Different retrieval paths.";
  pub const CONTEXT_INTRO: &str = "Facts and decisions are searched. Standing rules attach to a matching scope. Skills are fetched on demand. All three live in the same Markdown vault — and Phase 5 still has open gates.";
  pub const CONTEXT_MEM_KICKER: &str = "01 · REMEMBER";
  pub const CONTEXT_MEM_TITLE: &str = "Facts and decisions";
  pub const CONTEXT_MEM_BODY_A: &str = "Memory entries live under";
  pub const CONTEXT_MEM_BODY_PATH: &str = "<visibility>/memory/";
  pub const CONTEXT_MEM_BODY_B: &str = ". Tools retrieve them with search (";
  pub const CONTEXT_MEM_BODY_C: &str = ", ";
  pub const CONTEXT_MEM_BODY_D: &str = ").";
  pub const CONTEXT_MEM_TOOLS: [&str; 2] = ["bm_search", "bm_read"];
  pub const CONTEXT_MEM_VERBATIM: &str = concat!("Verbatim body from ", env!("CFG_BRAND_SHORT"), "’s vault");
  pub const CONTEXT_MEM_STORE: &str = "Store & schema in use";
  pub const CONTEXT_MEM_LEDGER: &str = "Memory ledger →";
  pub const CONTEXT_RULES_KICKER: &str = "02 · ALWAYS DO";
  pub const CONTEXT_RULES_TITLE: &str = "Scoped standing rules";
  pub const CONTEXT_RULES_BODY: &str = "A rule applies for its scope — not by the agent’s whim. All declared dimensions must match; missing context doesn’t match a declared dimension.";
  pub const CONTEXT_RULES_CTX_LABEL: &str = "Context supplied to rules_select";
  pub const CONTEXT_RULES_NO_LANG: &str = "(no language)";
  pub const CONTEXT_RULES_PATH_OPTS: [(&str, &str); 4] = [
    ("API/nix/…/flake.nix", "API/nix/sub/flake.nix"),
    ("Libraries/nix/api.nix", "Libraries/nix/api.nix"),
    ("src/lib.rs", "src/lib.rs"),
    ("(no path)", ""),
  ];
  pub const CONTEXT_RULES_MATCH_LABEL: &str = "Real repo rules matched:";
  pub const CONTEXT_RULES_ALWAYS_BADGE: &str = "always";
  pub const CONTEXT_RULES_CAP_TITLE: &str = "ALWAYS-ON SOURCE CAP";
  pub const CONTEXT_RULES_CAP_GATE: &str = ".check gate";
  pub const CONTEXT_RULES_CAP_A_LABEL: &str = "o200k_base tokens";
  pub const CONTEXT_RULES_CAP_A_VAL: &str = "217 / 512";
  pub const CONTEXT_RULES_CAP_B_LABEL: &str = "UTF-8 bytes";
  pub const CONTEXT_RULES_CAP_B_VAL: &str = "854 / 2,048";
  pub const CONTEXT_RULES_CAP_NOTE: &str =
    "Combined cap on always-on sources only. Recorded passing Rust-core measurement, Dec 13, 2026 (ROADMAP.md).";
  pub const CONTEXT_RULES_PHASE5: &str = "Phase 5 paused";
  pub const CONTEXT_RULES_PAUSED: &str = "Why paused? →";
  pub const CONTEXT_SKILLS_KICKER: &str = "03 · KNOW HOW";
  pub const CONTEXT_SKILLS_TITLE: &str = "Skills on demand";
  pub const CONTEXT_SKILLS_BODY_A: &str = "Things an agent does when relevant. Two real public skills ship in";
  pub const CONTEXT_SKILLS_BODY_PATH: &str = "notes/public/skills/";
  pub const CONTEXT_SKILLS_BODY_B: &str = ":";
  pub const CONTEXT_SKILLS_WHEN: &str = "When to use:";
  pub const CONTEXT_SKILLS_IDLE: &str =
    concat!("Press a broker action below to see what happens on a read-only skill call — including what ", env!("CFG_BRAND_SHORT"), " refuses to invent.");
  pub const CONTEXT_SKILLS_SRC_HEAD: &str = "skills_select → source (simulated preview)";
  pub const CONTEXT_SKILLS_GH: &str = "Verbatim file on GitHub";
  pub const CONTEXT_SKILLS_SECRETS_HEAD: &str = "NOT IMPLEMENTED";
  pub const CONTEXT_SKILLS_SECRETS_A: &str = "Runtime secret resolution is";
  pub const CONTEXT_SKILLS_SECRETS_STRONG: &str = "not implemented";
  pub const CONTEXT_SKILLS_SECRETS_B: &str =
    ". The broker retrieves skill source — it does not resolve or inject secret values at runtime.";
  pub const CONTEXT_SKILLS_SECRETS_META: &str = "skill.secrets = names of env vars / store keys only";
  pub const CONTEXT_SKILLS_READ_SRC: &str = "Read source";
  pub const CONTEXT_SKILLS_RESOLVE: &str = "Resolve secrets";
  pub const CONTEXT_SKILLS_OPEN: &str = "Cross-client acceptance open";
  pub const CONTEXT_SKILLS_EVIDENCE: &str = "Skill evidence →";
  pub const CONTEXT_FINE_SUMMARY: &str = concat!("Read the fine print — ", env!("CFG_BRAND_SHORT"), " writes its own limits down");
  pub const CONTEXT_FINE_OPEN: &str = "Open +";
  pub const CONTEXT_FINE_CLOSE: &str = "Close −";
  pub const CONTEXT_FINE_1_TITLE: &str = "Companion references aren’t leak-proof.";
  pub const CONTEXT_FINE_1_A: &str = "A public skill may name a private skill in";
  pub const CONTEXT_FINE_1_CODE: &str = "companion:";
  pub const CONTEXT_FINE_1_B: &str = "without embedding it. Validation rejects exact full-body copies and reports ≥160-byte contiguous excerpts for review — shorter excerpts and paraphrases still need owner review.";
  pub const CONTEXT_FINE_2_TITLE: &str = "Area filter & standalone scope.";
  pub const CONTEXT_FINE_2_A: &str = "The owner route accepts an";
  pub const CONTEXT_FINE_2_CODE_A: &str = "area";
  pub const CONTEXT_FINE_2_B: &str = "filter (";
  pub const CONTEXT_FINE_2_CODES: [&str; 3] = ["memory", "rules", "skills"];
  pub const CONTEXT_FINE_2_C: &str = "). skills_select selects active standalone skills; owner_skills_select handles one selected internal/private level.";
  pub const CONTEXT_FINE_3_TITLE: &str = "Mechanical enforcement is partial.";
  pub const CONTEXT_FINE_3_A: &str = "can name formatters, linters, or validators. Coverage is incomplete today, and nested YAML shapes are only partly validated.";
  pub const CONTEXT_FINE_3_CODE: &str = "enforced_by";
  pub const CONTEXT_FINE_3_LINK: &str = "Read schema.md ↗";
  pub const CONTEXT_FINE_3_URL: &str =
    concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/schema.md");

  // Homepage redesign §04 ledger (adapted from .docs/design
  // data/ledger.ts): honest-status evidence rows. Extracted
  // verbatim; SOURCES references resolved to (label, url).
  pub struct LedgerItem {
    pub ref_: &'static str,
    pub bucket: &'static str,
    pub sublabel: &'static str,
    pub category: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub boundary: &'static str,
    pub keywords: &'static [&'static str],
    pub sources: &'static [(&'static str, &'static str)],
  }

  pub const LEDGER_ITEMS: [LedgerItem; 27] = [
    LedgerItem {
      ref_: "L-01",
      bucket: "working",
      sublabel: "CANONICAL STORE",
      category: "memory",
      title: "Plain Markdown + YAML frontmatter in Git",
      summary: "Markdown files are the canonical store (sample vault in notes/, external vault selectable via VAULT_ROOT or config). Everything else is derived.",
      boundary: "Repository access = reading every committed folder (public, internal, private); labels don’t redact a clone. Indexes and web views are derived and replaceable.",
      keywords: &[
        "markdown",
        "git",
        "vault",
        "yaml",
        "frontmatter",
        "notes",
        "VAULT_ROOT",
        "MIT",
      ],
      sources: &[
        (
          "README.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/README.md"),
        ),
        (
          "schema.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/schema.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-02",
      bucket: "working",
      sublabel: "IN-PROCESS RUST",
      category: "memory",
      title: "Rust schema & entry validator",
      summary: "`cargo run -p xtask --bin validate-vault` validates frontmatter schema in-process in Rust — required fields, types, lifecycle states, and documented rule/skill shapes.",
      boundary: "Checks supported schema shapes and known credential patterns — not arbitrary YAML and not every secret. Never put secrets in entries at any visibility.",
      keywords: &["rust", "validator", "schema", "validate-vault", "xtask", "secrets"],
      sources: &[
        (
          "README.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/README.md"),
        ),
        (
          "schema.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/schema.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-03",
      bucket: "working",
      sublabel: "LOCAL WORKFLOW",
      category: "memory",
      title: "Local Vault Search & browser editing",
      summary: "Local app (default http://127.0.0.1:4261) opens Vault Search in the browser. Search includes working-copy Markdown edits; Save updates the working file and preserves frontmatter.",
      boundary: "Broker clients read a prepared snapshot of committed files — commit and Refresh index to move committed changes to them. Actual connections are managed inside local Vault Search, not on the public homepage.",
      keywords: &[
        "vault search",
        "browser",
        "edit",
        "working copy",
        "frontmatter",
        "127.0.0.1",
        "topcoat",
      ],
      sources: &[
        (
          "agent-access.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/agent-access.md"),
        ),
        (
          "README.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/README.md"),
        ),
        ("Developer Docs", "https://sot.craole.cc/docs"),
      ],
    },
    LedgerItem {
      ref_: "L-04",
      bucket: "working",
      sublabel: "READ-ONLY SURFACE",
      category: "access",
      title: "Read-only owner broker & write rejection",
      summary: "Owner-vault broker on a local Unix socket exposes bm_search, bm_read, rules_select, skills_select, and owner_skills_select. Write calls such as bm_write are rejected.",
      boundary: "Read-only ≠ isolated per agent. The broker runs as the owning user and can read committed entries across visibility levels. File modes (0600/0700) are accidental-write guards, not boundaries against the same OS user or root.",
      keywords: &["broker", "mcp", "bm_search", "bm_read", "read-only", "socket", "owner"],
      sources: &[
        (
          "agent-access.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/agent-access.md"),
        ),
        (
          "baseline.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-05",
      bucket: "working",
      sublabel: "SCHEMA DEFINED",
      category: "rules",
      title: "6 memory types + rule & skill entry types",
      summary: "Memory types: fact, preference, decision, project, person, procedure. Rule and skill types are also in schema.md and the validator, arranged visibility-first (public, internal, private → memory, rules, skills).",
      boundary: "Lifecycle values are draft, active, superseded, and expired. Schema support exists; full Phase 5 acceptance is a separate, paused milestone (see L-23).",
      keywords: &[
        "types",
        "fact",
        "decision",
        "preference",
        "rule",
        "skill",
        "lifecycle",
        "visibility",
      ],
      sources: &[
        (
          "schema.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/schema.md"),
        ),
        (
          "ROADMAP.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-06",
      bucket: "working",
      sublabel: "HISTORY & UNDO",
      category: "memory",
      title: "Git audit log, undo & public-note commit script",
      summary: "Every committed change is a Git commit. build/vault-commit.sh validates and commits changed public notes in the selected vault’s own Git repository.",
      boundary: "vault-commit.sh never pushes. A public entry may point to a private entry by ID, never embed it — and committing a file locally does not make it public.",
      keywords: &["git", "commit", "vault-commit", "history", "undo", "public"],
      sources: &[
        (
          "README.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/README.md"),
        ),
        (
          "schema.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/schema.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-07",
      bucket: "working",
      sublabel: "BUDGET ENFORCED IN .check",
      category: "rules",
      title: "Real rule & skill entries + always-on budget check",
      summary: "The sample vault ships scoped Rust rules, Nix/shell rules, and skills (e.g. commit-messages, sh-utils). build/check-rules-budget.sh wired into .check enforces the always-on source budget.",
      boundary: "Budget applies to always-on sources combined — not the entire prompt or model context. Having files and a budget gate in the repo is separate from cross-client delivery acceptance.",
      keywords: &[
        "rules",
        "skills",
        "budget",
        "512",
        "2048",
        "tokens",
        "rust",
        "nix",
        "shell",
        "commit-messages",
      ],
      sources: &[
        (
          "ROADMAP.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
        ),
        (
          "README.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/README.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-08",
      bucket: "fixture",
      sublabel: "FIXTURE VERIFIED",
      category: "access",
      title: "Codex read-only search & read",
      summary: "In an isolated session against a synthetic vault, Codex searched and read entries through the broker — and read updated content after a commit and snapshot refresh in the same session.",
      boundary: "Synthetic fixture evidence with a specific configuration. Does not establish broad production acceptance, per-agent isolation, or a fresh-machine pass.",
      keywords: &["codex", "client", "synthetic", "fixture", "refresh"],
      sources: &[
        (
          "baseline.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
        ),
        ("Live baseline page", "https://sot.craole.cc/"),
      ],
    },
    LedgerItem {
      ref_: "L-09",
      bucket: "fixture",
      sublabel: "FIXTURE VERIFIED",
      category: "access",
      title: "Pi read-only search & read after refresh",
      summary: "Isolated Pi (1.6.0 in the recorded trial) called bm_search and bm_read for a synthetic note and retrieved updated generation-two content after refresh without restarting the session.",
      boundary: "Verified for that client version, fixture vault, and refresh case. Synthetic trials do not establish broad or permanent compatibility.",
      keywords: &["pi", "client", "synthetic", "fixture", "refresh"],
      sources: &[(
        "baseline.md",
        concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
      )],
    },
    LedgerItem {
      ref_: "L-10",
      bucket: "fixture",
      sublabel: "FIXTURE VERIFIED",
      category: "access",
      title: "Hermes read-only search & read after refresh",
      summary: "Hermes (0.23.0 in the recorded trial) searched and read a synthetic canary before and after an in-place broker refresh. Earlier local-model attempts made no tool calls before a configured-model trial ran.",
      boundary: "Evidence is specific to the tested model setup and disposable profiles. The repo’s baseline deliberately keeps that distinction in writing.",
      keywords: &["hermes", "client", "synthetic", "fixture", "model"],
      sources: &[(
        "baseline.md",
        concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
      )],
    },
    LedgerItem {
      ref_: "L-11",
      bucket: "fixture",
      sublabel: "PARTIAL · ACCEPTANCE OPEN",
      category: "access",
      title: "VS Code Copilot Agent chat — isolated synthetic read",
      summary: "In an isolated VS Code 1.147.0 profile, Copilot Agent chat searched and read a synthetic entry, then reported an updated marker after broker refresh in the same chat.",
      boundary: "Broader connector acceptance remains open. The screenshot did not itself show the scrolled tool-output body; that detail rested on owner confirmation. exact_source is rejected for ordinary memory entries by design.",
      keywords: &["vscode", "vs code", "copilot", "editor", "acceptance", "open"],
      sources: &[
        (
          "baseline.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
        ),
        ("Live baseline page", "https://sot.craole.cc/"),
      ],
    },
    LedgerItem {
      ref_: "L-12",
      bucket: "fixture",
      sublabel: "FIXTURE VERIFIED",
      category: "memory",
      title: "Read-only Basic Memory mirror & public-only mode",
      summary: "Basic Memory normalized permalinks on a writable mirror copy while original fixture files stayed byte-identical; a separate read-only index served searches without changing prepared checksums. Public-only mode excluded synthetic private canaries in run state.",
      boundary: "Standalone helper trial on disposable vaults with Bubblewrap on Linux. Point-in-time checks do not establish immutable snapshots against same-user processes or host-secret isolation.",
      keywords: &[
        "basic memory",
        "mirror",
        "permalink",
        "bubblewrap",
        "sha256",
        "checksum",
        "public-only",
      ],
      sources: &[
        (
          "baseline.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
        ),
        (
          "agent-access.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/agent-access.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-13",
      bucket: "fixture",
      sublabel: "ISOLATED TRIALS",
      category: "rules",
      title: "Scoped rule selection & ninth worker trial",
      summary: "Pi and isolated Claude selected and read a synthetic Rust rule via rules_select and snapshot-pinned exact-source reads. A ninth isolated worker trial wrote a Rust crate matching checks and review with zero human corrections.",
      boundary: "Trials one through eight failed on specific compilation, Clippy, error-export, import, prelude, or test deviations (all recorded in baseline.md). One passing isolated run is not universal enforcement.",
      keywords: &[
        "rules",
        "scope",
        "rust",
        "worker",
        "ninth",
        "rules_select",
        "exact_source",
        "clippy",
      ],
      sources: &[
        (
          "ROADMAP.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
        ),
        (
          "baseline.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-14",
      bucket: "fixture",
      sublabel: "ACCEPTANCE OPEN",
      category: "rules",
      title: "Skills broker paths & public-boundary trials",
      summary: "Rust broker tests and selector tests cover skills_select, owner_skills_select, area filters (memory, rules, skills), version filtering, and snapshot-pinned reads. Pi and isolated Claude retrieved a synthetic public skill in isolated fixtures.",
      boundary: "Cross-client skill acceptance remains open. Client activation and refresh across apps are not established, and broker skill reads do not inject secret values.",
      keywords: &["skills", "skills_select", "companion", "version", "acceptance", "open"],
      sources: &[
        (
          "agent-access.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/agent-access.md"),
        ),
        (
          "ROADMAP.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
        ),
        ("Live baseline page", "https://sot.craole.cc/"),
      ],
    },
    LedgerItem {
      ref_: "L-15",
      bucket: "fixture",
      sublabel: "FIXTURE & HOSTED TRIALS",
      category: "platform",
      title: "Guided vault setup, cloning & external roots",
      summary: "Guided terminal and missing-vault web flows support local creation, cloning, existing-repo selection/adoption, and private GitHub or GitLab creation. External-root checks and Setup A/B/C acceptance are recorded in baseline.md.",
      boundary: "Setup adds a remote but never pushes content. Setup A/B/C acceptance used disposable/synthetic repos. Per ROADMAP, owner CCKI adoption used the CLI flow (Dec 11) and a later uncommitted build validated 21 entries cleanly (Dec 13) — not the browser flow.",
      keywords: &[
        "setup",
        "github",
        "gitlab",
        "clone",
        "provisioning",
        "external",
        "VAULT_ROOT",
      ],
      sources: &[
        (
          "README.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/README.md"),
        ),
        (
          "baseline.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-16",
      bucket: "fixture",
      sublabel: "ISOLATED FIXTURES",
      category: "platform",
      title: "Browser edit flows & HTTP 409 conflict guard",
      summary: "Isolated development-browser runs passed template creation, edit, save, validate, refresh, and watch reload. A loopback test confirmed a stale base_hash save returns HTTP 409 and leaves newer bytes unchanged.",
      boundary: "One deliberate conflict does not measure real-world conflict frequency. Separate human collaborator browser trial and HTTP 409 frequency observation are deferred to Phase 16.",
      keywords: &[
        "browser",
        "409",
        "conflict",
        "base_hash",
        "collaborator",
        "notediscovery",
      ],
      sources: &[
        (
          "baseline.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
        ),
        (
          "ROADMAP.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-17",
      bucket: "notshipped",
      sublabel: "NEXT · NOT SHIPPED",
      category: "future",
      title: "Agent write proposals & human merge flow",
      summary: "Phase 8 plans propose_note, propose_edit, branch/worktree isolation, schema-checked diffs, and human approve / reject / edit review. A threat-model design note exists.",
      boundary: "Not shipped. Proposal controls shown anywhere on a website are illustrations only. Agents have read-only broker tools today; people edit working files in local Vault Search.",
      keywords: &[
        "write",
        "propose",
        "proposal",
        "merge",
        "branch",
        "phase 8",
        "next",
        "not shipped",
      ],
      sources: &[
        (
          "ROADMAP.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
        ),
        ("Live baseline page", "https://sot.craole.cc/"),
      ],
    },
    LedgerItem {
      ref_: "L-18",
      bucket: "notshipped",
      sublabel: "PLANNED · PHASE 7",
      category: "future",
      title: "Checkpoint layer (write-ahead intent & outcome)",
      summary: "Planned lifecycle checkpoints, write-ahead records before each action, idempotency keys, ambiguous-step verification, and human approval pauses for side-effecting steps.",
      boundary: "Not shipped. ROADMAP keeps checkpoint work behind resumed Phase 5 completion; the runner — not the model — is meant to write checkpoints when built.",
      keywords: &[
        "checkpoint",
        "idempotency",
        "crash",
        "phase 7",
        "approval",
        "not shipped",
      ],
      sources: &[(
        "ROADMAP.md",
        concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
      )],
    },
    LedgerItem {
      ref_: "L-19",
      bucket: "notshipped",
      sublabel: "PLANNED · PHASE 9",
      category: "future",
      title: "Task & session operational store",
      summary: "Planned mutable task queue and append-only session transcript in a libsql database outside the vault, with only reviewed summaries promoted back into Git entries.",
      boundary: "Not shipped. Conversation transcripts and operational task state do not belong in the canonical Markdown vault today.",
      keywords: &["tasks", "sessions", "libsql", "queue", "transcript", "phase 9"],
      sources: &[
        (
          "ROADMAP.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
        ),
        (
          "schema.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/schema.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-20",
      bucket: "notshipped",
      sublabel: "PLANNED · PHASES 10–11",
      category: "future",
      title: "Durable runner, triggers, budgets & tool registry",
      summary: "Planned worker leases, heartbeats, resume at first unfinished checkpoint, cron/event triggers, token and spend limits, side-effect declarations, and run/cost observability.",
      boundary: concat!("Not shipped. ", env!("CFG_BRAND_SHORT"), " today is a shared memory layer for humans and tools — not a background job runner hosting agent swarms."),
      keywords: &[
        "runner",
        "worker",
        "leases",
        "triggers",
        "budget",
        "observability",
        "swarm",
      ],
      sources: &[(
        "ROADMAP.md",
        concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
      )],
    },
    LedgerItem {
      ref_: "L-21",
      bucket: "notshipped",
      sublabel: "NOT SHIPPED · PER-AGENT ISOLATION",
      category: "access",
      title: "Hosted deployment, per-agent identities & credentials",
      summary: "Phase 12 plans NixOS server deployment, per-agent credentials and scopes, revocable tokens, TLS/reverse-proxy rules, and backup/restore tests. ROADMAP also notes an API/token track merged to main through PR #18 (Dec 15).",
      boundary: "Per-agent isolation and general server deployment are not established today — the owner broker still runs as its owner. ROADMAP’s Dec 15 note also lists public-router auth, sessions, rate limiting, and TLS as next, with checks #22/#23 open on main.",
      keywords: &[
        "identity",
        "isolation",
        "hosted",
        "server",
        "nixos",
        "tokens",
        "tls",
        "multi-user",
        "private",
      ],
      sources: &[
        (
          "ROADMAP.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
        ),
        ("Issue #22", concat!(env!("CFG_REPOSITORY_URL"), "/issues/22")),
        (
          "agent-access.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/agent-access.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-22",
      bucket: "notshipped",
      sublabel: "OPEN GATE · PHASE 4",
      category: "platform",
      title: "Full fresh-machine acceptance & Known-Good State",
      summary: "An isolated fresh clone with an empty HOME passed checks using the host Nix store and PATH. Full install-from-scratch verification in a fresh VM or container remains the deferred Phase 4 gate.",
      boundary: "Still open. ROADMAP’s Known-Good State section explicitly reads “Unknown until the verified evidence is summarized here” and warns not to imply the fresh-machine gate passed.",
      keywords: &[
        "fresh machine",
        "vm",
        "gate",
        "phase 4",
        "known-good",
        "open",
        "portability",
      ],
      sources: &[
        (
          "ROADMAP.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
        ),
        (
          "baseline.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-23",
      bucket: "notshipped",
      sublabel: "PAUSED · PHASE 5",
      category: "rules",
      title: "Phase 5 completion & mechanical rule enforcement",
      summary: "Phase 5 (Rules & Skills) is paused by owner direction while Phase 6 vault-root decoupling is prioritized. Mechanical enforcement via rustfmt, clippy, and validators is only partly implemented.",
      boundary: "Paused, not absent — layout, schemas, selectors, and budget checks exist (L-05, L-07, L-13). But remaining safety, enforcement, and client-acceptance boxes are unchecked and Phase 5 must resume before Phase 7.",
      keywords: &["paused", "phase 5", "enforced_by", "clippy", "rustfmt", "mechanical"],
      sources: &[(
        "ROADMAP.md",
        concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
      )],
    },
    LedgerItem {
      ref_: "L-24",
      bucket: "notshipped",
      sublabel: "DEFERRED · PHASE 16",
      category: "access",
      title: "Cursor MCP re-verification",
      summary: "Cursor listed tools in an earlier historical trial, but was not installed in the later audit environment. The owner deferred re-verification to Phase 16.",
      boundary: concat!("Not currently verified. MCP support in an app alone does not establish compatibility or acceptance with ", env!("CFG_BRAND_SHORT"), " — each client’s evidence is tracked separately."),
      keywords: &["cursor", "deferred", "mcp", "client"],
      sources: &[
        (
          "baseline.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
        ),
        (
          "ROADMAP.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
        ),
        ("Live baseline page", "https://sot.craole.cc/"),
      ],
    },
    LedgerItem {
      ref_: "L-25",
      bucket: "notshipped",
      sublabel: "EXPERIMENTAL",
      category: "platform",
      title: "Docker workflow & non-Linux desktop support",
      summary: "Experimental Docker Compose runs two services on loopback ports (4261 public, 4262 intended private). Vault Search sandboxing needs Linux user namespaces and /dev/fuse (Bubblewrap).",
      boundary: "Image startup, private access, Vault Search, and persistence still need end-to-end verification. Private Vault Search is unavailable on Docker Desktop, Windows, and macOS. Linux is the primary target.",
      keywords: &[
        "docker",
        "compose",
        "windows",
        "macos",
        "desktop",
        "linux",
        "experimental",
        "bubblewrap",
        "fuse",
      ],
      sources: &[(
        "README.md",
        concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/README.md"),
      )],
    },
    LedgerItem {
      ref_: "L-26",
      bucket: "notshipped",
      sublabel: "NOT IMPLEMENTED",
      category: "rules",
      title: "Runtime secret resolution for skills",
      summary: "Skill frontmatter secrets: lists secret-store keys or environment variable names only (for example SMTP_TOKEN). The broker retrieves skill source and metadata.",
      boundary: "Runtime secret resolution and injection are not implemented. A skill names a secret; it never holds the value. sops-nix is named as a design direction, not a running broker feature.",
      keywords: &["secrets", "tokens", "sops-nix", "environment", "keys", "credentials"],
      sources: &[
        (
          "schema.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/schema.md"),
        ),
        (
          "skills.md",
          concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/skills.md"),
        ),
      ],
    },
    LedgerItem {
      ref_: "L-27",
      bucket: "notshipped",
      sublabel: "PLANNED · PHASES 13–16",
      category: "future",
      title: "One-way publishing, own models & agent swarms",
      summary: "Later phases cover publishing public/ with reviewed_by gates (Phase 13), optional bring-your-own-model routing (Phase 14), and future agent/swarm/harness definitions (Phase 15).",
      boundary: "Planned or future — not shipped. Comments on documents, simultaneous multi-user editing, multi-tenant accounts, and skill marketplaces are deferred.",
      keywords: &[
        "publish",
        "google docs",
        "models",
        "ollama",
        "swarm",
        "marketplace",
        "future",
        "collaboration",
      ],
      sources: &[(
        "ROADMAP.md",
        concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md"),
      )],
    },
  ];

  pub const LEDGER_BUCKET_LABELS: [(&str, &str, &str); 3] = [
    (
      "working",
      "Working today",
      "Exists in the repo and local workflow now. Scope is stated plainly — local use is not multi-tenant isolation.",
    ),
    (
      "fixture",
      "Synthetic / fixture-tested",
      "Verified on specific synthetic vaults, isolated profiles, or client trials. Evidence for that test — not universal acceptance.",
    ),
    (
      "notshipped",
      "Next, open & not shipped",
      "Roadmap phases not built yet, paused or deferred gates, and experimental paths that have not passed verification.",
    ),
  ];

  pub const LEDGER_CATEGORY_LABELS: [(&str, &str); 6] = [
    ("all", "All topics"),
    ("memory", "Memory & Git"),
    ("access", "Access & clients"),
    ("rules", "Rules & skills"),
    ("platform", "Platform & setup"),
    ("future", "Roadmap & ops"),
  ];

  pub const LEDGER_DEMOS: [(&str, &str, &str); 12] = [
    ("L-01", "Browse files in the vault explorer", "anatomy"),
    ("L-02", "Try the browser schema demo", "anatomy"),
    ("L-03", "Simulate working copy vs committed", "access"),
    ("L-04", "Test the owner-broker seat", "access"),
    ("L-05", "Inspect rule & skill entries", "anatomy"),
    ("L-07", "Try the rule scope matcher", "context-types"),
    ("L-14", "Try the skills broker demo", "context-types"),
    ("L-17", "See the static proposal mockup", "proposal-mock"),
    ("L-21", "Simulate who can read private", "access"),
    ("L-23", "Try rule scopes & budget", "context-types"),
    ("L-25", "Jump to Docker quick start", "run"),
    ("L-26", "Test “Resolve secrets” button", "context-types"),
  ];

  // Homepage redesign §04 ledger chromecopy (adapted from
  // .docs/design LedgerSection.tsx).
  pub const LEDGER_EYEBROW: &str = "§ 04 · Honest status";
  pub const LEDGER_SNAP_A: &str = "Baseline snapshot · Dec 3, 2026";
  pub const LEDGER_SNAP_B: &str = "Plus cited main notes · Dec 11–20";
  pub const LEDGER_TITLE_A: &str = "Working software,";
  pub const LEDGER_TITLE_B: &str = "with open gates.";
  pub const LEDGER_INTRO_A: &str = "Evidence reflects the recorded baseline and follow-up trials — not vibes, not “it compiled.” Every row below states";
  pub const LEDGER_INTRO_STRONG_A: &str = "what exists";
  pub const LEDGER_INTRO_B: &str = "and";
  pub const LEDGER_INTRO_STRONG_B: &str = "where the claim stops";
  pub const LEDGER_INTRO_C: &str = ".";
  pub const LEDGER_LANE_ENTRIES: &str = "entries";
  pub const LEDGER_LANE_FILTERED: &str = "Filtered · click to clear";
  pub const LEDGER_LANE_LINE: [&str; 3] = ["Line 01", "Line 02", "Line 03"];
  pub const LEDGER_SEARCH_PLACEHOLDER: &str =
    "Search the ledger — try “Cursor”, “Docker”, “write proposals”, “secrets”, “Codex”…";
  pub const LEDGER_SEARCH_LABEL: &str = "Search the status ledger";
  pub const LEDGER_LANE_GROUP_LABEL: &str = "Filter by ledger line";
  pub const LEDGER_BUCKET_OPTS: [(&str, &str); 4] = [
    ("all", "All"),
    ("working", "Working"),
    ("fixture", "Fixture"),
    ("notshipped", "Not shipped"),
  ];
  pub const LEDGER_SHOWN_OF: &str = "of";
  pub const LEDGER_SHOWN: &str = "shown";
  pub const LEDGER_EXPAND: &str = "Expand links";
  pub const LEDGER_COLLAPSE: &str = "Collapse links";
  pub const LEDGER_RESET: &str = "Reset";
  pub const LEDGER_COL_REF: &str = "Ref";
  pub const LEDGER_COL_TITLE: &str = "Capability / claim";
  pub const LEDGER_COL_CLASS: &str = "Evidence class";
  pub const LEDGER_COL_SCOPE: &str = "Scope & explicit boundary";
  pub const LEDGER_EMPTY_TITLE: &str = "No ledger rows match that filter.";
  pub const LEDGER_EMPTY_A: &str = "Try a broader term, or reset to see all";
  pub const LEDGER_EMPTY_B: &str = "entries.";
  pub const LEDGER_EMPTY_CTA: &str = "Reset filters";
  pub const LEDGER_PROV_SUMMARY: &str = "Why are dates mixed (Dec 3 vs Dec 11–20)? Here’s the provenance.";
  pub const LEDGER_PROV_1_STRONG: &str = "Dec 3, 2026:";
  pub const LEDGER_PROV_1: &str = "the live homepage’s “Project ledger” snapshot uses that evidence date for its client statuses (Codex, Pi, and Hermes synthetic search/read; VS Code isolated synthetic read with broader acceptance open; fresh-machine still open; Cursor deferred).";
  pub const LEDGER_PROV_2_STRONG: &str = "Dec 11–20, 2026:";
  pub const LEDGER_PROV_2_A: &str =
    "on GitHub main, README, schema, and ROADMAP record later work — Phase 6 external vault roots and";
  pub const LEDGER_PROV_2_B: &str = ", the in-process Rust xtask validator, sample vault in notes/, rule/skill selectors and budget checks (with Phase 5 still paused overall), and the Dec 15 implementation-track note (PR #18 merged; auth/sessions/rate limiting next; #22/#23 open).";
  pub const LEDGER_PROV_3: &str = "Where those sources differ in emphasis, this ledger labels the narrower claim and shows its limit rather than smoothing the difference over.";
  pub const LEDGER_SOURCES_TITLE: &str = "Primary sources — read them yourself";
  pub const LEDGER_SOURCE_LINKS: [(&str, &str); 6] = [
    ("README.md", concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/README.md")),
    ("ROADMAP.md", concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/ROADMAP.md")),
    (
      "baseline.md",
      concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/baseline.md"),
    ),
    (
      "schema.md",
      concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/schema.md"),
    ),
    (
      "agent-access.md",
      concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/agent-access.md"),
    ),
    ("Live baseline page", "https://sot.craole.cc/"),
  ];
  pub const LEDGER_QUOTE: &str =
    "“Synthetic access tests do not establish broad client acceptance, per-agent isolation, or production readiness.”";
  pub const LEDGER_QUOTE_META: &str = concat!("The standing caveat from ", env!("CFG_BRAND_SHORT"), "’s own project ledger");
  pub const LEDGER_SHOW_ALL: &str = "Show all";
  pub const LEDGER_SHOW_ALL_B: &str = "rows";
  pub const LEDGER_RUN_YOURSELF: &str = "Run it yourself";
  pub const LEDGER_LINE_HERE: &str = "Line drawn here:";
  pub const LEDGER_HIDE_SOURCES: &str = "Hide sources";
  pub const LEDGER_SOURCES_LABEL: &str = "Sources";
  pub const LEDGER_DEMO_SEE_BELOW: &str = "See below ↓";
  pub const LEDGER_DEMO_TRY_PAGE: &str = "Try it on page ↑";

  // Homepage redesign proposal banner (adapted from
  // .docs/design ProposalBanner.tsx).
  pub const PROPOSAL_BADGE: &str = "Next · Not shipped";
  pub const PROPOSAL_TITLE_A: &str = "Tools propose.";
  pub const PROPOSAL_TITLE_B: &str = "You decide.";
  pub const PROPOSAL_BODY_A: &str = "“Agents propose changes; they do not rewrite the vault directly” is a core design principle. The workflow to make agent proposals real is";
  pub const PROPOSAL_BODY_STRONG: &str = "Phase 8 — not shipped";
  pub const PROPOSAL_BODY_B: &str =
    ". Today agents have read-only broker tools; people edit working files in local Vault Search.";
  pub const PROPOSAL_LEDGER_CTA: &str = "Phase 8 ledger entry";
  pub const PROPOSAL_DESIGN_NOTE: &str = "Design note exists ↗";
  pub const PROPOSAL_MOCK_TITLE: &str = "proposal/rollbacks-approval · illustration";
  pub const PROPOSAL_MOCK_BADGE: &str = "Static mockup";
  pub const PROPOSAL_MOCK_SUGGEST_A: &str = "Suggested change from Pi:";
  pub const PROPOSAL_MOCK_SUGGEST_B: &str = "add “Rollbacks need approval”";
  pub const PROPOSAL_DIFF_A: &str = "--- notes/internal/memory/decisions/release-policy.md";
  pub const PROPOSAL_DIFF_B: &str = "+++ proposal branch (never canonical directly)";
  pub const PROPOSAL_DIFF_CTX: &str = " We ship on Tuesdays. Postgres, not Mongo.";
  pub const PROPOSAL_DIFF_ADD: &str = "+ Rollbacks need human approval.";
  pub const PROPOSAL_APPROVE: &str = "Approve (not live)";
  pub const PROPOSAL_REJECT: &str = "Reject";
  pub const PROPOSAL_NOT_LIVE: &str = "Proposal controls are not live.";
  pub const PROPOSAL_NOT_LIVE_TITLE: &str = "Illustration only — agent write proposals are not shipped";

  // Homepage redesign §05 quick start (adapted from
  // .docs/design QuickStart.tsx).
  pub struct QuickStartLine {
    pub text: &'static str,
    pub comment: bool,
  }

  pub struct QuickStartTab {
    pub id: &'static str,
    pub label: &'static str,
    pub lines: &'static [QuickStartLine],
    pub copy_value: &'static str,
    pub note: &'static str,
    pub warning: bool,
  }

  pub const QUICKSTART_TABS: [QuickStartTab; 4] = [
    QuickStartTab {
      id: "direnv",
      label: "direnv (live site)",
      lines: &[
        QuickStartLine {
          text: HERO_CLONE_CMD,
          comment: false,
        },
        QuickStartLine {
          text: concat!("cd ", env!("CFG_BRAND_SLUG")),
          comment: false,
        },
        QuickStartLine {
          text: "direnv allow",
          comment: false,
        },
        QuickStartLine {
          text: "# or: nix develop",
          comment: true,
        },
        QuickStartLine {
          text: ".web",
          comment: false,
        },
      ],
      copy_value: concat!("git clone ", env!("CFG_REPOSITORY_URL"), ".git\ncd ", env!("CFG_BRAND_SLUG"), "\ndirenv allow\n.web"),
      note: "From sot.craole.cc: use direnv allow when direnv is installed, or nix develop to enter the flake. .web opens a browser on first use.",
      warning: false,
    },
    QuickStartTab {
      id: "nix",
      label: "nix develop + .serve",
      lines: &[
        QuickStartLine {
          text: HERO_CLONE_CMD,
          comment: false,
        },
        QuickStartLine {
          text: concat!("cd ", env!("CFG_BRAND_SLUG")),
          comment: false,
        },
        QuickStartLine {
          text: "nix develop",
          comment: false,
        },
        QuickStartLine {
          text: ".serve",
          comment: false,
        },
        QuickStartLine {
          text: "# .help lists project shortcuts",
          comment: true,
        },
      ],
      copy_value: concat!("git clone ", env!("CFG_REPOSITORY_URL"), ".git\ncd ", env!("CFG_BRAND_SLUG"), "\nnix develop\n.serve"),
      note: "From README.md (Development): nix develop loads the pinned shell. .serve starts/restarts the app and opens a browser on first use.",
      warning: false,
    },
    QuickStartTab {
      id: "validate",
      label: "Validate & commit",
      lines: &[
        QuickStartLine {
          text: "# In-process Rust validator",
          comment: true,
        },
        QuickStartLine {
          text: "cargo run -p xtask --bin validate-vault",
          comment: false,
        },
        QuickStartLine {
          text: "# Validates + commits changed public notes (no push)",
          comment: true,
        },
        QuickStartLine {
          text: "build/vault-commit.sh",
          comment: false,
        },
        QuickStartLine {
          text: "VAULT_ROOT=/path/to/vault .serve",
          comment: false,
        },
      ],
      copy_value: "cargo run -p xtask --bin validate-vault\nbuild/vault-commit.sh",
      note: "Point VAULT_ROOT (or config) at an external vault root — standalone or nested inside another repository.",
      warning: false,
    },
    QuickStartTab {
      id: "docker",
      label: "Docker · experimental",
      lines: &[
        QuickStartLine {
          text: "# Linux Docker Engine + Compose plugin",
          comment: true,
        },
        QuickStartLine {
          text: "docker compose up --build",
          comment: false,
        },
        QuickStartLine {
          text: "# Public Notes: http://127.0.0.1:4261/",
          comment: true,
        },
        QuickStartLine {
          text: "# Private URL: printed in startup logs (expires 90s)",
          comment: true,
        },
      ],
      copy_value: "docker compose up --build",
      note: "Experimental. Never run standard and bubblewrap services at the same time. Never run `docker compose down -v` — it deletes vault, index, and model volumes.",
      warning: true,
    },
  ];

  pub const CLIENT_EVIDENCE: [(&str, &str, &str, bool); 5] = [
    ("Codex", "synthetic search/read", "L-08", true),
    ("Pi", "synthetic search/read", "L-09", true),
    ("Hermes", "synthetic search/read", "L-10", true),
    (
      "VS Code Copilot Agent chat",
      "isolated synthetic read · acceptance open",
      "L-11",
      false,
    ),
    ("Cursor", "re-verification deferred", "L-24", false),
  ];

  pub const QUICKSTART_LINK_TILES: [(&str, &str, &str); 4] = [
    ("Developer Docs", "sot.craole.cc/docs", "https://sot.craole.cc/docs"),
    (
      "Agent Access doc",
      "Broker lifecycle & clients",
      concat!(env!("CFG_REPOSITORY_URL"), "/blob/main/notes/internal/docs/agent-access.md"),
    ),
    (
      "Discussions",
      "Ask, share, propose",
      concat!(env!("CFG_REPOSITORY_URL"), "/discussions"),
    ),
    (
      "Presentation PDF",
      "Architecture slides",
      "https://sot.craole.cc/presentation.pdf",
    ),
  ];

  pub const QUICKSTART_EYEBROW: &str = "§ 05 · Start here";
  pub const QUICKSTART_TITLE: &str = "Say it once.";
  pub const QUICKSTART_SUB: &str = "The memory layer for tools and teams.";
  pub const QUICKSTART_BODY: &str = "Linux is the primary target. Install Nix with flakes enabled, clone the repo, enter the development environment, and open the local app. MIT licensed — no paywall on the vault.";
  pub const QUICKSTART_LIMITS_TITLE: &str = "Platform limits, stated up front";
  pub const QUICKSTART_LIMIT_1_STRONG: &str = "Docker is experimental.";
  pub const QUICKSTART_LIMIT_1: &str =
    "Image startup, private access, Vault Search, and persistence still need end-to-end verification.";
  pub const QUICKSTART_LIMIT_2_STRONG: &str = "Docker Desktop / Windows / macOS:";
  pub const QUICKSTART_LIMIT_2: &str = "private Vault Search is unavailable (nested user namespace and mount operations aren’t supported there). Public Notes on 4261 may still work.";
  pub const QUICKSTART_LIMIT_3_STRONG: &str = "Linux Bubblewrap:";
  pub const QUICKSTART_LIMIT_3_A: &str = "Vault Search sandboxing requires kernel user namespaces and an accessible";
  pub const QUICKSTART_LIMIT_3_CODE: &str = "/dev/fuse";
  pub const QUICKSTART_LIMIT_3_B: &str = ".";
  pub const QUICKSTART_TERMINAL: &str = concat!(env!("CFG_BRAND_SLUG"), " · local shell");
  pub const QUICKSTART_COPY_HINT: &str = "Copy & run locally";
  pub const QUICKSTART_TABLIST_LABEL: &str = "Quick start path";
  pub const QUICKSTART_COPY: &str = "Copy commands";
  pub const QUICKSTART_COPIED: &str = "Copied to clipboard";
  pub const QUICKSTART_OPEN_REPO: &str = "Open repository";
  pub const QUICKSTART_LOCAL_TITLE: &str = "Inside the local app";
  pub const QUICKSTART_STEP_1_A: &str = "Choose";
  pub const QUICKSTART_STEP_1_STRONG: &str = "Vault Search";
  pub const QUICKSTART_STEP_1_B: &str = "in the browser (default";
  pub const QUICKSTART_STEP_1_CODE: &str = "127.0.0.1:4261";
  pub const QUICKSTART_STEP_1_C: &str = "— next port if busy).";
  pub const QUICKSTART_STEP_2: &str = "Create your own local vault and choose a local, GitHub, GitLab, or Google Drive synced-folder destination — and whether to seed starter entries.";
  pub const QUICKSTART_STEP_3_A: &str = "Add or edit notes, commit them, and press";
  pub const QUICKSTART_STEP_3_STRONG: &str = "Refresh index";
  pub const QUICKSTART_STEP_3_B: &str = "so broker clients read the new snapshot.";
  pub const QUICKSTART_STEP_4_A: &str = "Open";
  pub const QUICKSTART_STEP_4_STRONG: &str = "Connect an app";
  pub const QUICKSTART_STEP_4_B: &str =
    ", review the owner access grant, connect a supported client, and verify the connection.";
  pub const QUICKSTART_EVIDENCE_EYEBROW: &str = "Who’s at the table · separate evidence per client";
  pub const QUICKSTART_EVIDENCE_TITLE: &str = "One protocol, many seats. No blanket compatibility claim.";
  pub const CREATE_VAULT_TITLE: &str = "Create your own vault";
  pub const CREATE_VAULT_LEAD: &str = "This site is a showcase of one vault. Your vault is yours: it lives on your machine, in plain Markdown files, under your rules. Run the local app once and your browser opens a private setup wizard on your own computer — no account here, nothing uploaded.";
  pub const CREATE_VAULT_COMMAND: &str = concat!("git clone ", env!("CFG_REPOSITORY_URL"), ".git\ncd ", env!("CFG_BRAND_SLUG"), "\ndirenv allow\n.web");
  pub const CREATE_VAULT_COMMAND_HINT: &str = "Linux is the primary target. With direnv installed, .web starts the app and opens the wizard; without it, use nix develop first, then .serve.";
  pub const CREATE_VAULT_STEP_1_TITLE: &str = "Run the local app";
  pub const CREATE_VAULT_STEP_1_BODY: &str = "The command above clones the project, enters its pinned environment, and starts the app. Your browser opens a loopback-only page that stays on this machine.";
  pub const CREATE_VAULT_STEP_2_TITLE: &str = "Choose where the vault lives";
  pub const CREATE_VAULT_STEP_2_BODY: &str = "Name the vault, pick its folder, and choose a destination: a private GitHub or GitLab repository, a folder inside your Google Drive synced folder, a clone, or a purely local Git repository. Then decide whether to seed it with starter rules, skills, and help docs.";
  pub const CREATE_VAULT_STEP_3_TITLE: &str = "Sync, connect, and share — from your machine";
  pub const CREATE_VAULT_FORM_TITLE: &str = "Choose your setup";
  pub const CREATE_VAULT_FORM_SUBMIT: &str = "Create my vault";
  pub const CREATE_VAULT_OPEN_APP: &str = "Open the local app to finish setup";
  pub const CREATE_VAULT_INSTALL_NOTE: &str = "No app yet? The one-liner installs it and opens setup with these exact choices. Already installed? The button hands them to your local wizard — review and confirm there; nothing is created from this page.";
  pub const CREATE_VAULT_STEP_3_BODY: &str = "The app commits vault changes and pushes them to your Git remote (or Drive carries the folder). Connect your tools with scoped tokens, publish the app on your own tailnet when you want collaborators to reach it, and grant access from inside your vault — signing in to this showcase site never creates or opens your vault.";
  pub const QUICKSTART_TRACK_ISSUES: &str = "Track open issues on GitHub";
  pub const QUICKSTART_SEE_LEDGER: &str = "see ledger ↗";
}
