//! Framework-independent home page content and styling.
use {
  super::app,
  crate::__internal::prelude::*,
};

define_preludes!(
  prefix(home)
  : {
        const TITLE: &str = app::TITLE;
    const LABEL: &str = "Home";
    const ROUTE: &str = "/";
    const STYLESHEET: &str = include_str!("../../styles/landing.css");
    const EYEBROW: &str = "A home for the thoughts that stay";
    const HEADLINE: &str = "Give good ideas somewhere to grow.";
    const INTRO: &str =
      "Keep the context behind your work close at hand, so people and agents can pick up the thread when it matters.";
    const NOTE_TITLE: &str = "Leave yourself a clearer path.";
    const NOTE: &str =
      "Begin with a folder of Markdown. Give your ideas room to connect, change, and become something more.";
    const SECTION_LABEL: &str = "WHY IT MATTERS";
    const SECTION_TITLE: &str = "Make the next time easier.";
    const SECTION_BODY: &str = "Useful knowledge does more than sit on a shelf. It remembers why, reveals what connects, and helps you move forward.";
    const PRINCIPLES: [(&str, &str, &str); 3] = [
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
    const STATUS: &str = "A SMALL BEGINNING · FILES FIRST";
    const FOOTER: &str = "For the things you'll be glad you remembered.";

    const HEADER_NOTE: &str = "A little space for what matters.";
    const NAV_LABEL: &str = "See what it could be";
    const NOTES_LINK: &str = "Manage Entries";
    const NOTES_TITLE: &str = "Public notes";
    const NOTES_BACK: &str = "Back to Source of Truth";
    const ACTION: &str = "Find your way in";
    const HERO_CAPTION: &str = "FOR IDEAS WORTH FINDING AGAIN";
    const PAPER_LABEL: &str = "A THOUGHT, KEPT CLOSE";
    const PAPER_TITLE: &str = "Leave a light on.";
    const PAPER_FOOTER: &str = "KEPT WITH CARE";
    const ART_CAPTION: &str = "ROOM FOR A CLEARER THOUGHT";
    const NOTE_TAG: &str = "SIMPLE, ON PURPOSE";
    const CONTEXT: &str = "CONTEXT";
  }
);
