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
  pub const HOME_EYEBROW: &str = "Shared knowledge, kept in your hands";
  pub const HOME_HEADLINE: &str = "Give your work a memory.";
  pub const HOME_INTRO: &str = "Source of Truth keeps the context behind your work in a Git-backed Markdown vault, so people and AI agents can find and reuse it.";
  pub const HOME_NAV: [(&str, &str); 3] = [
    ("#how-it-works", "How it works"),
    ("/docs", "Docs"),
    ("/presentation.pdf", "Download presentation"),
  ];
  pub const HOME_ARCHITECTURE_LABEL: &str = "From files to shared context";
  pub const HOME_ARCHITECTURE: [(&str, &str); 3] = [
    ("Your vault", "Markdown + Git history"),
    ("Search and interfaces", "Browser, mirror, and index"),
    ("People and agents", "Read, search, and reuse context"),
  ];
  pub const HOME_ARCHITECTURE_NOTE: &str =
    "The files remain yours. Search indexes and interfaces are derived from them.";
  pub const HOME_SECTIONS: [(&str, &str, &str); 3] = [
    (
      "What you can do",
      "Keep the context that matters.",
      "A shared place for the knowledge behind your work, without giving up the files it lives in.",
    ),
    (
      "A simple workflow",
      "From an idea to shared context.",
      "Start with an entry, keep a history of it, and make it available where it is useful.",
    ),
    ("Get started", "Go further, at your own pace.", ""),
  ];
  pub const HOME_RESOURCES: [(&str, &str, &str, &str, &str); 2] = [
    (
      "/docs",
      "Read",
      "Developer docs",
      "Set up the app, work with the vault, and connect an agent.",
      "Explore docs →",
    ),
    (
      "/presentation.pdf",
      "Download",
      "Architecture presentation",
      "A shareable guide to the components, data flow, and current status.",
      "Download PDF →",
    ),
  ];
  pub const HOME_FEATURES: [(&str, &str, &str); 3] = [
    (
      "01",
      "Keep knowledge in plain files",
      "Record decisions, facts, preferences, and procedures in Markdown. Git keeps the history and makes changes reviewable.",
    ),
    (
      "02",
      "Share context with agents",
      "Connect a supported agent to a read-only broker for search, rules, and skills. You choose which clients can access your vault.",
    ),
    (
      "03",
      "Find and edit with a browser",
      "Search and edit your vault locally. Browse public notes in NoteDiscovery, with separate access for the private workspace.",
    ),
  ];
  pub const HOME_STEPS: [(&str, &str, &str); 3] = [
    (
      "01",
      "Create",
      "Add Markdown entries using a template or the browser editor.",
    ),
    (
      "02",
      "Validate and commit",
      "Check the vault and commit reviewed changes. Git records the result.",
    ),
    (
      "03",
      "Search and connect",
      "Find entries in Vault Search or connect an agent to the read-only broker.",
    ),
  ];
  pub const HOME_BOUNDARY: &str = "Public, internal, and private entries live in separate areas. The owner broker runs as your user, so connect only clients authorized to read the committed vault.";
  pub const HOME_STATUS: &str = "The project is in active development. Vault access and search exist today; cross-client acceptance and Docker support remain in progress; agent write proposals are planned.";
  pub const ROUTE: &str = "/";
  pub const STYLESHEET: &str = include_str!(concat!(env!("SOT_STYLES_DIR"), "home.css"));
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
  pub const NOTES_LINK: &str = "Manage Entries";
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
