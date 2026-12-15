#[sot_macros::prelude(prefix = "home")]
pub mod home {
  use crate::__internal::prelude::*;

  pub const TITLE: &str = app_content::TITLE;
  pub const LABEL: &str = "Home";
  pub const BRAND: &str = "Source of Truth";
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
    "/../../../documentation/presentation/source-of-truth.pdf"
  ));
  pub const REPOSITORY_URL: &str = "https://github.com/craole-cc/source-of-truth";
  pub const LICENSE_URL: &str = "https://github.com/craole-cc/source-of-truth/blob/main/LICENSE";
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
  pub const TOPBAR_DOCS_LABEL: &str = "Docs";
  pub const TOPBAR_GITHUB_LABEL: &str = "GitHub";
  pub const TOPBAR_ACCOUNT_LABEL: &str = "Account or sign in";
  pub const FOOTER_NAV_LABEL: &str = "Footer links";
  pub const FOOTER_BRAND_TAGLINE: &str = "The memory layer for tools and teams.";
  pub const FOOTER_BRAND_META: &str = "MIT License · Written in Rust";
  pub const FOOTER_EXPLORE: [(&str, &str); 2] = [("/docs", "Docs"), ("#status", "Honest status")];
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
  pub const FOOTER_DISCUSSIONS_URL: &str = "https://github.com/craole-cc/source-of-truth/discussions";
  pub const FOOTER_ISSUES_URL: &str = "https://github.com/craole-cc/source-of-truth/issues";
  pub const FOOTER_DESKTOP_LEGAL: &str = "© 2026 Source of Truth";
  pub const FOOTER_MOBILE_LEGAL: &str = "© 2026 Source of Truth · MIT · Rust-driven";
  pub const HERO_TAGLINE: &str = "Say it once.";
  pub const HERO_COPY: &str = "The memory layer for tools and teams.";
  pub const HERO_PRIMARY_LINK: &str = "#status";
  pub const HERO_PRIMARY_ACTION: &str = "Try it on your machine";
  pub const HERO_SECONDARY_LINK: &str = "#old-way";
  pub const HERO_SECONDARY_ACTION: &str = "See how it works";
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
    (
      "git clone https://github.com/craole-cc/source-of-truth.git",
      "Copy clone command",
    ),
    ("cd source-of-truth", "Copy directory command"),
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
    ("Kept in", "library/internal/memory/decisions/"),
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
  pub const STYLESHEET: &str = include_str!(concat!(env!("SOT_STYLES_DIR"), "home.css"));
  pub const NAV_SCRIPT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/scripts/home-nav.js"
  ));

  pub const NOTES_LINK: &str = "Public notes";
  pub const NOTES_TITLE: &str = "Public notes";
  pub const NOTES_BACK: &str = "Back to Source of Truth";
}
