pub const TITLE: &str = "Source of Truth";
pub struct Example;
pub const fn title() -> &'static str {
  TITLE
}

pub const FROM_FILE: &str = include_str!("title.txt");
