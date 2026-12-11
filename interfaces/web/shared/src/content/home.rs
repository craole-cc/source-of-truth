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

  pub const HOME_EYEBROW: &str = "A local knowledge system for people and agents";
  pub const HOME_HEADLINE: &str = "Your work, with its memory intact.";
  pub const HOME_INTRO: &str = "Source of Truth keeps the context behind your work in a Markdown vault tracked with Git, then makes that knowledge searchable in a browser and available to authorized agents.";
  pub const HOME_NAV: [(&str, &str); 4] = [
    ("#architecture", "Architecture"),
    ("#privacy", "Privacy"),
    ("/docs", "Docs"),
    ("/presentation.pdf", "Presentation PDF"),
  ];
  pub const HOME_ARCHITECTURE_LABEL: &str = "One source, useful views";
  pub const HOME_ARCHITECTURE: [(&str, &str, &str); 3] = [
    ("01", "Canonical vault", "Markdown files + Git history"),
    ("02", "Derived services", "Basic Memory mirror + search index"),
    ("03", "Everyday access", "Browser UI + read-only MCP broker"),
  ];
  pub const HOME_ARCHITECTURE_NOTE: &str =
    "The Markdown vault is canonical. Mirrors, indexes, and interfaces can be rebuilt from it.";

  pub const HOME_SECTIONS: [(&str, &str, &str); 5] = [
    (
      "01 / THE MODEL",
      "Files stay in charge.",
      "The vault is a set of plain Markdown entries with YAML frontmatter. Git records their history; search indexes are derived from those files, and Vault Search can write edits back to the working Markdown for review and commit.",
    ),
    (
      "02 / THE ARCHITECTURE",
      "A clear path from note to answer.",
      "Source of Truth connects familiar tools through a small, inspectable chain. Each part has one job, and the original files remain the place to review and curate changes.",
    ),
    (
      "03 / THE WORKFLOW",
      "Capture it. Review it. Find it again.",
      "Add context as Markdown, validate and commit it with Git, then use the browser or an authorized agent to find what is relevant.",
    ),
    (
      "04 / PRIVACY",
      "Visibility is part of the design.",
      "Entries are marked public, internal, or private. Public notes have their own route; local Vault Search and the owner broker use a separate private path.",
    ),
    (
      "05 / PROJECT STATUS",
      "Working software, still being verified.",
      "The local vault, search, browser editing, and read-only agent access are implemented. Rules and skills delivery is being advanced and acceptance is still in progress.",
    ),
  ];

  pub const HOME_FEATURES: [(&str, &str, &str); 3] = [
    (
      "01",
      "A canonical Markdown vault",
      "Store facts, decisions, procedures, preferences, rules, and skills as ordinary files. Git makes changes reviewable, portable, and recoverable.",
    ),
    (
      "02",
      "Search and edit in a browser",
      "Vault Search builds a private Basic Memory mirror and index for discovery. The local app can edit working files while preserving their frontmatter.",
    ),
    (
      "03",
      "Read access for connected agents",
      "A local MCP broker serves search and reads. Scoped rules and skills delivery are being verified; agent write proposals and automated task execution are future work.",
    ),
  ];

  pub const HOME_STEPS: [(&str, &str, &str); 4] = [
    (
      "01",
      "Start the local app",
      "Use the repository's Nix development environment and run `.web`. It starts the app and opens its local browser address.",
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
      "Search or connect",
      "Use Vault Search in the local app, or connect a supported agent to the read-only MCP broker from its client setup page.",
    ),
  ];

  pub const HOME_BOUNDARY: &str = "Public Notes reads only the public area. Vault Search is a local private-session feature and can edit working files; the owner broker provides search and reads for clients you choose to connect. Scoped rules and skills delivery remain under verification. A public reference to a private entry does not publish its contents. Same-user access is not an identity boundary, so connect only trusted clients and treat isolation guarantees as an active verification area.";
  pub const HOME_STATUS: &str = "Implemented today: canonical Markdown with Git history, schema validation, the local web app, public notes, local Vault Search, browser editing, and read-only MCP access. In progress: scoped rules and skills delivery, cross-client acceptance, and remaining privacy and lifecycle verification. Planned: agent write proposals, a task and session store, a durable runner, and hosted server deployment.";
  pub const HOME_DELIVERY: [(&str, &str, &str); 3] = [
    (
      "Available now",
      "A complete local starting point",
      "The vault, Git workflow, validation, browser app, public notes, Vault Search, and read-only MCP access are implemented.",
    ),
    (
      "In progress",
      "Broader acceptance",
      "Scoped rules and skills delivery, client integration, and remaining privacy and lifecycle checks are still being verified.",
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
