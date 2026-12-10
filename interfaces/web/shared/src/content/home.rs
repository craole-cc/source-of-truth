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
