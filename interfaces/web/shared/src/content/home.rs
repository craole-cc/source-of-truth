#[sot_macros::prelude(prefix = "home")]
pub mod home {
  use crate::__internal::prelude::*;

  pub const TITLE: &str = app_content::TITLE;
  pub const LABEL: &str = "Home";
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

  pub const HOME_EYEBROW: &str = "Git-backed shared knowledge for people and AI agents";
  pub const HOME_HEADLINE: &str = "Keep what you decide. Share it with your tools.";
  pub const HOME_INTRO: &str = "Keep useful context in readable Markdown, review its history with Git, and make it searchable in a browser or available to agents you choose to connect.";
  pub const HOME_NAV: [(&str, &str); 8] = [
    ("#example", "Example Journey"),
    ("#architecture", "Architecture"),
    ("#workflow", "Workflow"),
    ("#privacy", "Privacy"),
    ("#status", "Status"),
    ("/docs", "Docs"),
    ("/presentation.pdf", "Presentation PDF"),
    ("https://github.com/craole-cc/source-of-truth", "GitHub"),
  ];
  pub const HOME_ARCHITECTURE_LABEL: &str = "A small, inspectable path";
  pub const HOME_ARCHITECTURE: [(&str, &str, &str); 3] = [
    ("01", "Canonical vault", "Markdown files + Git history"),
    ("02", "Derived services", "Basic Memory mirror + search index"),
    ("03", "Everyday access", "Browser UI + read-only MCP broker"),
  ];
  pub const HOME_ARCHITECTURE_NOTE: &str =
    "Git-backed Markdown stays canonical. Mirrors and search indexes are derived and can be rebuilt.";

  pub const HOME_SECTIONS: [(&str, &str, &str); 5] = [
    (
      "01 / THE MODEL",
      "Context gets lost between tools and sessions.",
      "Keep the decisions behind your work in a readable Markdown vault. Git records its history, while the local Vault Search editor writes to working files for review and commit.",
    ),
    (
      "02 / THE ARCHITECTURE",
      "From a written decision to an agent’s answer.",
      "A Git-backed vault feeds a prepared search mirror. People use the browser; connected agents use a read-only broker for scoped search and reads. The original files remain reviewable.",
    ),
    (
      "03 / THE WORKFLOW",
      "Capture it. Commit it. Find it again.",
      "Write context as Markdown, validate it, and review the Git diff. Search in the local browser or ask a connected agent to find the relevant entry.",
    ),
    (
      "04 / PRIVACY",
      "Visibility and access stay explicit.",
      "Entries are marked public, internal, or private. Public Notes serves the public area; local Vault Search and the owner broker use a separate private path with access limits still under verification.",
    ),
    (
      "05 / PROJECT STATUS",
      "Working software with open acceptance gates.",
      "The canonical vault, local search and browser editing, and read-only broker are implemented. Cross-client skill acceptance and same-user isolation remain open.",
    ),
  ];

  pub const HOME_FEATURES: [(&str, &str, &str); 3] = [
    (
      "01",
      "Readable files you own",
      "Store decisions, procedures, preferences, and rules as ordinary Markdown files. Git makes each change reviewable and recoverable.",
    ),
    (
      "02",
      "Search without giving up the source",
      "Vault Search builds a private Basic Memory mirror and index for discovery. The local app edits working files while preserving their frontmatter.",
    ),
    (
      "03",
      "Shared access for connected tools",
      "The local MCP broker serves search and reads. Scoped rules and skills delivery are being verified; agent writes and automated task execution remain planned.",
    ),
  ];

  pub const HOME_JOURNEY: [(&str, &str, &str); 4] = [
    (
      "01",
      "Write the decision",
      "Capture why an API uses versioned paths as a Markdown decision with an owner and visibility.",
    ),
    (
      "02",
      "Review the change",
      "Validate the entry, inspect its diff, and commit it so Git records the canonical version.",
    ),
    (
      "03",
      "Find it in search",
      "Vault Search uses a prepared Basic Memory mirror to find the committed decision by topic.",
    ),
    (
      "04",
      "Read the source",
      "A connected client can read entries exposed by the broker; skill and cross-client acceptance remain under verification.",
    ),
  ];

  pub const HOME_STEPS: [(&str, &str, &str); 5] = [
    (
      "01",
      "Start the local app",
      "Use the repository's Nix development environment and run `.web`. It starts or restarts the app and opens a browser only on first use.",
    ),
    (
      "02",
      "Write Markdown",
      "Create an entry from a template or use the local browser editor. Keep private notes in the private area of the vault.",
    ),
    (
      "03",
      "Review and commit",
      "Validate the entry, inspect the Git diff, and commit the change. Git is the record of what became canonical.",
    ),
    (
      "04",
      "Search the vault",
      "Use local Vault Search to find entries in the prepared mirror and inspect working-copy edits.",
    ),
    (
      "05",
      "Connect a client",
      "Connect a supported agent to the read-only MCP broker. Cross-client acceptance and isolation checks remain in progress.",
    ),
  ];

  pub const HOME_BOUNDARY: &str = "Public Notes serves only the public area. Vault Search is a separate local feature that can edit working files; the owner broker serves search and reads for clients you connect. Scoped rules and skills delivery remain under verification. A public reference to a private entry does not publish its contents. The broker runs under the same user identity and does not provide per-agent isolation, so connect only trusted clients while isolation guarantees remain open.";
  pub const HOME_STATUS: &str = "Implemented: canonical Markdown with Git history, schema validation, the local web app, public notes, local Vault Search, browser editing, and read-only MCP access. Under verification: scoped rules and skills delivery, cross-client acceptance, and privacy and lifecycle checks. Planned: agent write proposals, a task and session store, a durable runner, and hosted deployment.";
  pub const HOME_DELIVERY: [(&str, &str, &str); 3] = [
    (
      "Available now",
      "A complete local starting point",
      "The vault, Git workflow, validation, browser app, public notes, Vault Search, and read-only MCP access are implemented.",
    ),
    (
      "In progress",
      "Cross-client acceptance",
      "Scoped rules and skills delivery, Codex and Pi client acceptance, and privacy and lifecycle checks remain under verification. Hermes setup has not been tested in this phase.",
    ),
    (
      "Planned",
      "More autonomous workflows",
      "Agent write proposals, a task and session store, a durable runner, and hosted deployment are future roadmap work.",
    ),
  ];

  pub const HOME_RESOURCES: [(&str, &str, &str, &str, &str); 2] = [
    (
      "/docs",
      "START HERE",
      "Developer documentation",
      "Set up the local app, choose a vault, search and edit entries, and connect an agent.",
      "Open the docs →",
    ),
    (
      "/presentation.pdf",
      "SHARE THE OVERVIEW",
      "Architecture presentation",
      "A concise walkthrough of the canonical store, derived services, access paths, and project status.",
      "Download the PDF →",
    ),
  ];

  pub const ROUTE: &str = "/";
  pub const STYLESHEET: &str = include_str!(concat!(env!("SOT_STYLES_DIR"), "home.css"));
  pub const NAV_SCRIPT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/scripts/home-nav.js"
  ));

  // Retain the original content exports for consumers that still use them.
  pub const EYEBROW: &str = "A home for the thoughts that stay";
  pub const HEADLINE: &str = "Give good ideas somewhere to grow.";
  pub const INTRO: &str =
    "Keep the context behind your work close at hand, so people and agents can pick up the thread when it matters.";
  pub const NOTE_TITLE: &str = "Leave yourself a clearer path.";
  pub const NOTE: &str =
    "Begin with a folder of Markdown. Give your ideas room to connect, change, and become something more.";
  pub const SECTION_LABEL: &str = "WHY IT MATTERS";
  pub const SECTION_TITLE: &str = "Make the next time easier.";
  pub const SECTION_BODY: &str = "Useful knowledge does more than sit on a shelf. It remembers why, reveals what connects, and helps you move forward.";
  pub const PRINCIPLES: [(&str, &str, &str); 3] = [
    (
      "01",
      "Keep what you make",
      "Plain Markdown stays readable, portable, and yours to take anywhere.",
    ),
    (
      "02",
      "Keep the why nearby",
      "Link decisions, people, projects, and practices to the thinking that shaped them.",
    ),
    (
      "03",
      "Room to become",
      "Start with files. Let better tools and new ideas grow around what you already know.",
    ),
  ];
  pub const STATUS: &str = "A SMALL BEGINNING · FILES FIRST";
  pub const FOOTER: &str = "For the things you'll be glad you remembered.";
  pub const HEADER_NOTE: &str = "A little space for what matters.";
  pub const NAV_LABEL: &str = "See what it could be";
  pub const NOTES_LINK: &str = "Public notes";
  pub const NOTES_TITLE: &str = "Public notes";
  pub const NOTES_BACK: &str = "Back to Source of Truth";
  pub const ACTION: &str = "Find your way in";
  pub const HERO_CAPTION: &str = "FOR IDEAS WORTH FINDING AGAIN";
  pub const PAPER_LABEL: &str = "A THOUGHT, KEPT CLOSE";
  pub const PAPER_TITLE: &str = "Leave a light on.";
  pub const PAPER_FOOTER: &str = "KEPT WITH CARE";
  pub const ART_CAPTION: &str = "ROOM FOR A CLEARER THOUGHT";
  pub const NOTE_TAG: &str = "SIMPLE, ON PURPOSE";
  pub const CONTEXT: &str = "CONTEXT";
}
