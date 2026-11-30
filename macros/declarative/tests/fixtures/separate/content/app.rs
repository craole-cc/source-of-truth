pub const TITLE: &str = "Source of Truth";
pub struct Example;
pub fn title() -> &'static str {
  TITLE
}

pub const FROM_FILE: &str = include_str!("title.txt");
