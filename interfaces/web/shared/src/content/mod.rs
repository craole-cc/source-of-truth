#[sot_exports::prelude(prefix = "app")]
pub mod app {
  pub const BRAND: &str = "source of truth";
  pub const TITLE: &str = "Source of Truth";
  pub const STYLESHEET: &str = include_str!("../../styles/landing.css");
  pub const BACK_TO_HOME: &str = "Home";
  pub const HOME_LABEL: &str = "Source of Truth home";
}

#[sot_exports::prelude(prefix = "home")]
pub mod home {
  use super::app;

  pub const TITLE: &str = app::TITLE;
  pub const LABEL: &str = "Home";
  pub const ROUTE: &str = "/";
  pub const STYLESHEET: &str = include_str!("../../styles/landing.css");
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

#[sot_exports::prelude(prefix = "notes")]
pub mod notes {
  pub const TITLE: &str = "Public Notes";
  pub const ROUTE: &str = "/notes";
}

pub mod __internal {
  pub mod prelude {
    pub use super::super::{
      app as app_content,
      home as home_content,
      notes as notes_content,
    };
  }
}

pub mod prelude {
  pub use super::__internal::prelude::{
    app_content as web_app_content,
    home_content as web_home_content,
    notes_content as web_notes_content,
  };
}
