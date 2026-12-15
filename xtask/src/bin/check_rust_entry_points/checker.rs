//! Check item kinds and source spans in rustdoc's selected configuration.
use crate::__internal::prelude::*;

const IMPLEMENTATION: &[&str] = &[
  "constant",
  "enum",
  "function",
  "macro",
  "proc_macro",
  "proc_macro_attribute",
  "proc_macro_derive",
  "static",
  "struct",
  "trait",
  "trait_alias",
  "type_alias",
  "union",
];
const PROC_MACROS: &[&str] = &["proc_macro", "proc_macro_attribute", "proc_macro_derive"];
static EXPORT_TREE_PATTERN: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();

fn object(value: &Value) -> Result<&serde_json::Map<String, Value>> {
  value.as_object().ok_or(Error::Type { context: "object" })
}
fn required<'a>(value: &'a Value, key: &str) -> Result<&'a Value> {
  object(value)?
    .get(key)
    .ok_or_else(|| Error::Missing { key: key.into() })
}
fn optional<'a>(value: &'a Value, key: &str) -> Result<Option<&'a Value>> {
  Ok(object(value)?.get(key))
}
fn id(value: &Value) -> Result<String> {
  match value {
    Value::String(s) => Ok(s.clone()),
    Value::Number(n) => Ok(n.to_string()),
    Value::Bool(b) => Ok(if *b { "True" } else { "False" }.into()),
    Value::Null => Ok("None".into()),
    _ => Err(Error::Type { context: "item id" }),
  }
}
fn kind<'a>(record: &Value, kinds: &'a [&str]) -> Result<Option<&'a str>> {
  match optional(record, "inner")? {
    None => Ok(None),
    Some(inner) => {
      let map = object(inner)?;
      Ok(kinds.iter().copied().find(|k| map.contains_key(*k)))
    }
  }
}
fn root_items(root: &Value) -> Result<Vec<String>> {
  let Some(inner) = optional(root, "inner")? else {
    return Ok(vec![]);
  };
  let Some(module) = optional(inner, "module")? else {
    return Ok(vec![]);
  };
  let Some(items) = optional(module, "items")? else {
    return Ok(vec![]);
  };
  items
    .as_array()
    .ok_or(Error::Type {
      context: "module items",
    })?
    .iter()
    .map(id)
    .collect()
}
fn string_field<'a>(value: &'a Value, key: &str) -> Result<Option<&'a str>> {
  match optional(value, key)? {
    None | Some(Value::Null) => Ok(None),
    Some(Value::String(s)) => Ok(Some(s)),
    Some(_) => Err(Error::Type {
      context: "string field",
    }),
  }
}
fn span(record: &Value) -> Result<Option<&Value>> {
  match optional(record, "span")? {
    None | Some(Value::Null) => Ok(None),
    Some(v) => {
      object(v)?;
      Ok(Some(v))
    }
  }
}
fn line(span: &Value, field: &str) -> Result<Option<u64>> {
  match optional(span, field)? {
    None | Some(Value::Null) => Ok(None),
    Some(Value::Array(values)) if values.is_empty() => Ok(None),
    Some(Value::Array(values)) => match &values[0] {
      Value::Null => Ok(None),
      Value::Number(n) => n.as_u64().map(Some).ok_or(Error::Type { context: "span line" }),
      _ => Err(Error::Type { context: "span line" }),
    },
    _ => Err(Error::Type {
      context: "span position",
    }),
  }
}
fn is_helper(item_id: &str, record: &Value, root_ids: &[String]) -> Result<bool> {
  if !root_ids.iter().any(|value| value == item_id)
    || string_field(record, "name")? != Some("__sot_export_module")
    || string_field(record, "visibility")? != Some("crate")
    || kind(record, &["macro"])?.is_none()
  {
    return Ok(false);
  }
  let Some(span) = span(record)? else { return Ok(false) };
  let Some(filename) = string_field(span, "filename")?.filter(|s| !s.is_empty()) else {
    return Ok(false);
  };
  let (Some(begin), Some(end)) = (line(span, "begin")?, line(span, "end")?) else {
    return Ok(false);
  };
  if begin == 0
    || end == 0
    || begin > end
    || !["lib.rs", "main.rs"]
      .iter()
      .any(|name| Path::new(filename).file_name().is_some_and(|v| v == *name))
  {
    return Ok(false);
  }
  let source = Path::new(filename);
  let source_path = if source.is_file() {
    source.to_path_buf()
  } else {
    Path::new(env!("CARGO_MANIFEST_DIR"))
      .parent()
      .expect("xtask has parent")
      .join(source)
  };
  let text = match fs::read_to_string(&source_path) {
    Ok(text) => text,
    Err(error) if error.kind() == io::ErrorKind::InvalidData => {
      return Err(Error::Read {
        path: source_path,
        source: error,
      });
    }
    Err(_) => return Ok(false),
  };
  let lines: Vec<_> = text.lines().collect();
  let Ok(start) = usize::try_from(begin - 1) else {
    return Ok(false);
  };
  let Ok(last) = usize::try_from(end) else {
    return Ok(false);
  };
  if start >= lines.len() || last > lines.len() {
    return Ok(false);
  }
  let pattern =
    EXPORT_TREE_PATTERN.get_or_init(|| Regex::new(r"^\s*sot_macros::export_tree\s*!\s*\{").expect("static regex"));
  Ok(pattern.is_match(lines[start]))
}
fn check(document: &Value) -> Result<Vec<String>> {
  let index = required(document, "index")?;
  let entries = object(index)?;
  let root_key = id(required(document, "root")?)?;
  let root = required(index, &root_key)?;
  let crate_id = required(root, "crate_id")?;
  let root_ids = root_items(root)?;
  let mut main_ids = Vec::new();
  let mut proc_ids = Vec::new();
  for item_id in &root_ids {
    let record = required(index, item_id)?;
    if string_field(record, "name")? == Some("main") && kind(record, &["function"])?.is_some() {
      main_ids.push(item_id.clone());
    }
    if kind(record, PROC_MACROS)?.is_some() {
      proc_ids.push(item_id.clone());
    }
  }
  // Python normalizes paths with Path.as_posix; raw filenames can change grouping and spelling.
  // Multiple problem lines have no ordering contract; the driver uses the exit code.
  let mut grouped: BTreeMap<String, Vec<(&str, &Value)>> = BTreeMap::new();
  for (item_id, record) in entries {
    if optional(record, "crate_id")?.unwrap_or(&Value::Null) != crate_id {
      continue;
    }
    let Some(span) = span(record)? else { continue };
    let Some(filename) = string_field(span, "filename")?.filter(|s| !s.is_empty()) else {
      continue;
    };
    if kind(record, IMPLEMENTATION)?.is_none() {
      continue;
    }
    let source = Path::new(filename);
    if ["lib.rs", "main.rs", "mod.rs"]
      .iter()
      .any(|name| source.file_name().is_some_and(|v| v == *name))
    {
      grouped.entry(filename.to_owned()).or_default().push((item_id, record));
    }
  }
  let mut problems = Vec::new();
  for (filename, records) in grouped {
    let basename = Path::new(&filename).file_name();
    for (item_id, record) in records {
      let k = kind(record, IMPLEMENTATION)?.expect("grouped by implementation kind");
      let name = string_field(record, "name")?
        .filter(|s| !s.is_empty())
        .unwrap_or("<unnamed>");
      if basename.is_some_and(|v| v == "main.rs")
        && k == "function"
        && name == "main"
        && main_ids.iter().any(|s| s == item_id)
      {
        continue;
      }
      if basename.is_some_and(|v| v == "lib.rs") && proc_ids.iter().any(|s| s == item_id) {
        continue;
      }
      if is_helper(item_id, record, &root_ids)? {
        continue;
      }
      let location = match span(record)?.map(|v| line(v, "begin")).transpose()?.flatten() {
        Some(n) if n != 0 => format!("{filename}:{n}"),
        _ => filename.clone(),
      };
      problems.push(format!(
        "{location} defines {k} {name}; entry-point files may contain only wiring"
      ));
    }
  }
  let mut errors = Vec::new();
  for item_id in &root_ids {
    let record = required(index, item_id)?;
    if string_field(record, "name")? == Some("error") && kind(record, &["module"])?.is_some() {
      errors.push(record);
    }
  }
  if errors.len() == 1 {
    let filename = span(errors[0])?
      .map(|value| string_field(value, "filename"))
      .transpose()?
      .flatten();
    if filename.is_none_or(|name| Path::new(name).file_name().is_none_or(|v| v != "error.rs")) {
      problems.push("crate-root error module must be implemented in error.rs".into());
    }
  } else {
    problems.push("expected exactly one crate-root error module".into());
  }
  Ok(problems)
}
fn inspect(path: &Path) -> Result<Vec<String>> {
  let bytes = fs::read(path).map_err(|source| Error::Read {
    path: path.to_path_buf(),
    source,
  })?;
  let doc = serde_json::from_slice(&bytes).map_err(|source| Error::Json { source })?;
  check(&doc)
}
pub fn run(args: impl Iterator<Item = OsString>, stderr: &mut impl Write) -> ExitCode {
  let args: Vec<_> = args.collect();
  if args.len() != 1 {
    let _ = writeln!(stderr, "Usage: check-rust-entry-points.py RUSTDOC_JSON");
    return ExitCode::from(2);
  }
  match inspect(Path::new(&args[0])) {
    Err(error) => {
      let _ = writeln!(stderr, "Cannot inspect rustdoc JSON: {error}");
      ExitCode::from(2)
    }
    Ok(problems) => {
      for problem in &problems {
        let _ = writeln!(stderr, "{problem}");
      }
      if problems.is_empty() {
        ExitCode::SUCCESS
      } else {
        ExitCode::from(1)
      }
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn doc(source: &str) -> Value {
    json!({"root": 0, "index": {
      "0":{"name":"fixture","crate_id":0,"inner":{"module":{"items":["1","2"]}}},
      "1":{"name":"error","crate_id":0,"visibility":"public","span":{"filename":"src/error.rs","begin":[1,1]},"inner":{"module":{"items":[]}}},
      "2":{"name":"__sot_export_module","crate_id":0,"visibility":"crate","span":{"filename":source,"begin":[1,1],"end":[3,1]},"inner":{"macro":"macro_rules! x {}"}}
    }})
  }
  fn fixture() -> PathBuf {
    let dir = env::temp_dir().join(format!("sot-entry-points-test-{}", process_id()));
    if dir.exists() {
      fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
  }
  #[test]
  fn export_tree_helper_and_impostors() {
    let dir = fixture();
    let source = dir.join("lib.rs");
    let source_name = source.to_str().unwrap();
    fs::write(&source, "sot_macros::export_tree! {\n  root = \"src/lib.rs\",\n}\n").unwrap();
    let d = doc(source_name);
    assert_eq!(check(&d).unwrap(), Vec::<String>::new());
    let mut public = d.clone();
    public["index"]["2"]["visibility"] = json!("public");
    assert!(check(&public).unwrap()[0].contains("defines macro __sot_export_module"));
    let mut nested = d.clone();
    nested["index"]["0"]["inner"]["module"]["items"] = json!(["1"]);
    assert!(check(&nested).unwrap()[0].contains("defines macro __sot_export_module"));
    let mut extra = d.clone();
    extra["index"]["3"] = json!({"name":"accidental_root_logic","crate_id":0,"span":{"filename":"src/lib.rs","begin":[4,1]},"inner":{"function":{}}});
    assert!(check(&extra).unwrap()[0].contains("defines function accidental_root_logic"));
    fs::write(
      &source,
      "macro_rules! __sot_export_module {}\nsot_macros::export_tree! {\n}\n",
    )
    .unwrap();
    assert!(check(&d).unwrap()[0].contains("defines macro __sot_export_module"));
    fs::write(&source, "macro_rules! __sot_export_module {}\n").unwrap();
    assert!(check(&d).unwrap()[0].contains("defines macro __sot_export_module"));
    fs::remove_dir_all(dir).unwrap();
  }
  #[test]
  fn wiring_exceptions_and_error_module() {
    let mut d = doc("other.rs");
    assert_eq!(check(&d).unwrap(), Vec::<String>::new());
    d["index"]["0"]["inner"]["module"]["items"] = json!(["1", "2", "3"]);
    d["index"]["3"] =
      json!({"name":"main","crate_id":0,"span":{"filename":"src/main.rs","begin":[4,1]},"inner":{"function":{}}});
    assert_eq!(check(&d).unwrap(), Vec::<String>::new());
    d["index"]["0"]["inner"]["module"]["items"] = json!(["1", "2"]);
    assert!(check(&d).unwrap()[0].contains("defines function main"));
    d["index"]["3"]["name"] = json!("sample");
    d["index"]["3"]["span"]["filename"] = json!("src/lib.rs");
    d["index"]["3"]["inner"] = json!({"proc_macro":{}});
    d["index"]["0"]["inner"]["module"]["items"] = json!(["1", "2", "3"]);
    assert_eq!(check(&d).unwrap(), Vec::<String>::new());
    d["index"]["1"]["span"]["filename"] = json!("src/lib.rs");
    assert!(
      check(&d)
        .unwrap()
        .contains(&"crate-root error module must be implemented in error.rs".into())
    );
    d["index"]["0"]["inner"]["module"]["items"] = json!(["2", "3"]);
    assert!(
      check(&d)
        .unwrap()
        .contains(&"expected exactly one crate-root error module".into())
    );
  }
  #[test]
  fn missing_keys_and_optional_fields() {
    assert!(matches!(check(&json!({})), Err(Error::Missing { .. })));
    let mut d = doc("other.rs");
    d["index"]["0"]["inner"] = json!({});
    assert_eq!(check(&d).unwrap(), ["expected exactly one crate-root error module"]);
    d["index"]["0"]["inner"]["module"] = json!({"items":["missing"]});
    assert!(matches!(check(&d), Err(Error::Missing { .. })));
  }
  #[test]
  fn cli_reports_all_statuses() {
    let dir = env::temp_dir().join(format!("sot-entry-cli-test-{}", process_id()));
    if dir.exists() {
      fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("doc.json");
    let args = || vec![path.as_os_str().to_owned()];
    let invoke = |args: Vec<OsString>| {
      let mut output = Vec::new();
      let status = run(args.into_iter(), &mut output);
      (status, String::from_utf8(output).unwrap())
    };
    let write = |v: &Value| fs::write(&path, serde_json::to_vec(v).unwrap()).unwrap();
    write(&doc("other.rs"));
    assert_eq!(invoke(args()), (ExitCode::SUCCESS, String::new()));
    assert_eq!(
      invoke(vec![]),
      (
        ExitCode::from(2),
        "Usage: check-rust-entry-points.py RUSTDOC_JSON\n".into()
      )
    );
    let missing = dir.join("missing");
    let (status, output) = invoke(vec![missing.as_os_str().to_owned()]);
    assert_eq!(status, ExitCode::from(2));
    assert!(output.contains(missing.to_str().unwrap()));
    fs::write(&path, "{").unwrap();
    assert_eq!(invoke(args()).0, ExitCode::from(2));
    write(&json!({}));
    assert_eq!(
      invoke(args()),
      (ExitCode::from(2), "Cannot inspect rustdoc JSON: 'index'\n".into())
    );
    let mut d = doc("other.rs");
    d["index"]["0"]["inner"]["module"]["items"] = json!(["2"]);
    write(&d);
    assert_eq!(
      invoke(args()),
      (
        ExitCode::from(1),
        "expected exactly one crate-root error module\n".into()
      )
    );
    d["index"]["0"]["inner"]["module"]["items"] = json!(["1", "2"]);
    d["index"]["1"]["span"]["filename"] = json!("src/lib.rs");
    write(&d);
    assert_eq!(
      invoke(args()),
      (
        ExitCode::from(1),
        "crate-root error module must be implemented in error.rs\n".into()
      )
    );
    d["index"]["1"]["span"]["filename"] = json!("src/error.rs");
    d["index"]["2"]["span"]["filename"] = json!("src/mod.rs");
    write(&d);
    assert_eq!(
      invoke(args()),
      (
        ExitCode::from(1),
        "src/mod.rs:1 defines macro __sot_export_module; entry-point files may contain only wiring\n".into()
      )
    );
    fs::remove_dir_all(dir).unwrap();
  }
}
