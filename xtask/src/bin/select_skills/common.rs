use {
  regex::Regex,
  std::path::Path,
};

pub const MAX_TREE_ENTRIES: usize = 2_048;
pub const MAX_FRONTMATTER_BYTES: usize = 65_536;
pub const MAX_RESULTS: usize = 50;
pub const MAX_CATALOG_BYTES: usize = 4_000_000;
pub const MAX_CATALOG_SOURCE_BYTES: usize = 3_000_000;
pub const MAX_DESCRIPTION_BYTES: usize = 512;
pub const MAX_ID_BYTES: usize = 256;
pub const MAX_PATH_BYTES: usize = 1_024;
pub const DEFAULT_AREA: &str = "skills";
pub const AREA_CHOICES: [&str; 3] = ["skills", "rules", "memory"];
pub const SKILL_LIST_FIELDS: [&str; 3] = ["tools", "agents", "secrets"];
pub const SECRET_PATTERNS: [&str; 3] = [
  r"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----",
  r"gh[pousr]_[A-Za-z0-9_]{20,}",
  r"glpat-[A-Za-z0-9_-]{20,}",
];

#[derive(Debug)]
pub struct SkillError(pub String);

impl std::fmt::Display for SkillError {
  fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
    f.write_str(&self.0)
  }
}
impl std::error::Error for SkillError {}

pub fn err(message: impl Into<String>) -> SkillError {
  SkillError(message.into())
}

pub type SelResult<T> = std::result::Result<T, SkillError>;

pub fn re_full(pattern: &str, text: &str) -> bool {
  Regex::new(&format!("^(?:{pattern})$")).is_ok_and(|re| re.is_match(text))
}

pub fn rel_posix(path: &Path, vault: &Path) -> String {
  let relative = path.strip_prefix(vault).unwrap_or(path);
  relative
    .components()
    .map(|c| c.as_os_str().to_string_lossy().into_owned())
    .collect::<Vec<String>>()
    .join("/")
}
// MARKER
