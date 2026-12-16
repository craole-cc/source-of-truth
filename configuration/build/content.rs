use crate::__internal::prelude::*;

/// Render every `content/<namespace>/<page>.toml` file as Rust modules.
///
/// # Panics
/// Panics when the `content` directory cannot be read, a TOML file cannot be
/// parsed, or a value has an unsupported shape (non-string scalar, unknown
/// table, or mismatched tuple arity).
pub fn emit(out: &mut String) {
  let dir = PathBuf::from(var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).join("content");
  println!("cargo:rerun-if-changed={}", dir.display());
  out.push_str("pub mod content {\n");
  for ns in ["web", "cli", "notes"] {
    emit_namespace(out, &dir, ns);
  }
  out.push_str("}\n");
}

fn emit_namespace(out: &mut String, dir: &Path, ns: &str) {
  let sub = dir.join(ns);
  if !sub.is_dir() {
    return;
  }
  println!("cargo:rerun-if-changed={}", sub.display());
  writeln!(out, "  pub mod {ns} {{").expect("write namespace");

  let mut files: Vec<PathBuf> = read_dir(&sub)
    .unwrap_or_else(|error| panic!("read {}: {error}", sub.display()))
    .map(|entry| entry.expect("content entry").path())
    .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
    .collect();
  files.sort();

  for path in files {
    println!("cargo:rerun-if-changed={}", path.display());
    let stem = path
      .file_stem()
      .and_then(|stem| stem.to_str())
      .unwrap_or_else(|| panic!("{}: file stem must be UTF-8", path.display()));
    let raw = read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let value: Toml = toml::from_str(&raw).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let table = value
      .as_table()
      .unwrap_or_else(|| panic!("{}: expected a table", path.display()));
    emit_module(out, stem, table);
  }

  out.push_str("  }\n");
}

fn emit_module(out: &mut String, name: &str, table: &toml::Table) {
  assert!(!table.is_empty(), "{name}.toml must define at least one key");
  let mut keys = Vec::with_capacity(table.len());

  writeln!(out, "    pub mod {name} {{").expect("write module");
  for (key, value) in table {
    emit_const(out, key, value);
    keys.push(key.clone());
  }

  let joined = keys.join(", ");
  writeln!(
    out,
    "      pub mod __internal {{\n        pub mod prelude {{\n          pub use super::super::{{{joined}}};\n        }}\n      }}"
  )
  .expect("write __internal prelude");

  let prefix = name.to_ascii_uppercase();
  out.push_str("      pub mod prelude {\n        pub use super::__internal::prelude::{");
  for (index, key) in keys.iter().enumerate() {
    if index > 0 {
      out.push_str(", ");
    }
    write!(out, "{key} as {prefix}_{key}").expect("write alias");
  }
  out.push_str("};\n      }\n    }\n");
}

fn emit_const(out: &mut String, key: &str, value: &Toml) {
  match value {
    Toml::String(text) => {
      if let Some(reference) = text.strip_prefix('$') {
        writeln!(out, "      pub const {key}: &str = crate::{reference};").expect("write const");
      } else {
        writeln!(out, "      pub const {key}: &str = {text:?};").expect("write const");
      }
    }
    Toml::Table(table) => {
      let Some(reference) = table.get("bytes").and_then(Toml::as_str) else {
        panic!("{key}: unsupported table {table:?}");
      };
      assert_eq!(table.len(), 1, "{key}: `bytes` table must have only `bytes`");
      writeln!(out, "      pub const {key}: &[u8] = crate::{reference};").expect("write const");
    }
    Toml::Array(array) => emit_array(out, key, array),
    other => panic!("{key}: unsupported value {other:?}"),
  }
}

fn tuple_cell(key: &str, cell: &Toml) -> (&'static str, String) {
  match cell {
    Toml::String(text) => {
      let token = text
        .strip_prefix('$')
        .map_or_else(|| format!("{text:?}"), |reference| format!("crate::{reference}"));
      ("&str", token)
    }
    Toml::Table(table) => {
      let Some(reference) = table.get("bytes").and_then(Toml::as_str) else {
        panic!("{key}: unsupported table {table:?}");
      };
      assert_eq!(table.len(), 1, "{key}: `bytes` table must have only `bytes`");
      ("&[u8]", format!("crate::{reference}"))
    }
    other => panic!("{key}: unsupported tuple cell {other:?}"),
  }
}

fn emit_array(out: &mut String, key: &str, array: &[Toml]) {
  if array.is_empty() {
    writeln!(out, "      pub const {key}: [&str; 0] = [];").expect("write const");
    return;
  }

  if array.iter().all(Toml::is_str) {
    writeln!(out, "      pub const {key}: [&str; {}] = [", array.len()).expect("write const");
    for value in array {
      let (_, token) = tuple_cell(key, value);
      writeln!(out, "        {token},").expect("write item");
    }
    out.push_str("      ];\n");
    return;
  }

  let first = array
    .first()
    .and_then(Toml::as_array)
    .unwrap_or_else(|| panic!("{key}: mixed array shapes"));
  let arity = first.len();
  let column_types: Vec<&str> = first.iter().map(|cell| tuple_cell(key, cell).0).collect();
  let tuple = if arity == 1 {
    format!("({},)", column_types[0])
  } else {
    format!("({})", column_types.join(", "))
  };

  writeln!(
    out,
    "      pub const {key}: [{tuple}; {}] = [",
    array.len()
  )
  .expect("write const");
  for value in array {
    let cells = value
      .as_array()
      .unwrap_or_else(|| panic!("{key}: row must be an array"));
    assert_eq!(cells.len(), arity, "{key}: row arity");
    out.push_str("        (");
    for (index, cell) in cells.iter().enumerate() {
      if index > 0 {
        out.push_str(", ");
      }
      let (_, token) = tuple_cell(key, cell);
      out.push_str(&token);
    }
    out.push_str("),\n");
  }
  out.push_str("      ];\n");
}
