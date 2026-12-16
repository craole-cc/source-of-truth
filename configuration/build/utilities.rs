use crate::__internal::prelude::*;

pub struct Constant {
  pub name: &'static str,
  pub kind: &'static str,
  pub value: String,
}

/// Read a required string from a workspace metadata table.
///
/// # Panics
/// Panics when `workspace.metadata.<table>.<key>` is missing or not a string.
pub fn text<'a>(metadata: &'a Toml, table: &str, key: &str) -> &'a str {
  metadata
    .get(table)
    .and_then(|t| t.get(key))
    .and_then(Toml::as_str)
    .unwrap_or_else(|| panic!("workspace.metadata.{table}.{key} must be a string"))
}

/// Read a required integer from a workspace metadata table.
///
/// # Panics
/// Panics when `workspace.metadata.<table>.<key>` is missing or not an integer.
pub fn number(metadata: &Toml, table: &str, key: &str) -> i64 {
  metadata
    .get(table)
    .and_then(|t| t.get(key))
    .and_then(Toml::as_integer)
    .unwrap_or_else(|| panic!("workspace.metadata.{table}.{key} must be an integer"))
}

/// Build a `&str` constant whose value is a quoted Rust string literal.
#[must_use]
pub fn string(name: &'static str, value: &str) -> Constant {
  Constant {
    name,
    kind: "&str",
    value: format!("{value:?}"),
  }
}

/// Build an integer constant of the given Rust type.
#[must_use]
pub fn integer(name: &'static str, kind: &'static str, value: i64) -> Constant {
  Constant {
    name,
    kind,
    value: value.to_string(),
  }
}
