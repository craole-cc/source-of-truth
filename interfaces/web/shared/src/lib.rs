//! Framework-independent landing page content and styling.

pub const TITLE: &str = "Source of Truth";
pub const EYEBROW: &str = "A home for what matters";
pub const HEADLINE: &str = "Make knowledge worth keeping.";
pub const INTRO: &str =
  "A calm, durable place for the context, decisions, and ideas you want people and agents to find again.";
pub const NOTE_TITLE: &str = "A little more clarity, every day.";
pub const NOTE: &str = "Start with a folder of Markdown. Shape it around the way you think, and let it grow with you.";
pub const SECTION_LABEL: &str = "THE IDEA";
pub const SECTION_TITLE: &str = "One place to come back to.";
pub const SECTION_BODY: &str =
  "Good knowledge isn't just stored. It's connected, understandable, and easy to carry forward.";
pub const PRINCIPLES: [(&str, &str, &str); 3] = [
  (
    "01",
    "Yours to keep",
    "Plain Markdown files stay readable, portable, and under your control.",
  ),
  (
    "02",
    "Built on context",
    "Keep decisions, people, projects, and procedures close to the reasons behind them.",
  ),
  (
    "03",
    "Ready to grow",
    "Start with the files. Interfaces and agent integrations can evolve around them.",
  ),
];
pub const STATUS: &str = "EARLY STAGE · FILES FIRST";
pub const FOOTER: &str = "A quieter place for everything worth knowing.";
pub const STYLESHEET: &str = include_str!("../styles/landing.css");

pub const BRAND: &str = "source of truth";
pub const HOME_LABEL: &str = "Source of Truth home";
pub const HEADER_NOTE: &str = "A place for what matters.";
pub const NAV_LABEL: &str = "Explore the idea";
pub const ACTION: &str = "Discover the idea";
pub const HERO_CAPTION: &str = "FOR THE THOUGHTS YOU DON'T WANT TO LOSE";
pub const PAPER_LABEL: &str = "A NOTE TO RETURN TO";
pub const PAPER_TITLE: &str = "Keep the thread.";
pub const PAPER_FOOTER: &str = "THOUGHTFULLY KEPT";
pub const ART_CAPTION: &str = "A SPACE TO THINK CLEARLY";
pub const NOTE_TAG: &str = "SIMPLE BY DESIGN";
pub const CONTEXT: &str = "CONTEXT";
