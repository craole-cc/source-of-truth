//! Validate rustdoc prelude exports and implementation imports.
use crate::__internal::prelude::*;

const CODE: &[&str] = &[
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
const PROC: &[&str] = &["proc_macro", "proc_macro_attribute", "proc_macro_derive"];
static GROUP: OnceLock<Regex> = OnceLock::new();
static SNAKE: OnceLock<Regex> = OnceLock::new();

fn obj(v: &Value) -> Result<&serde_json::Map<String, Value>> {
  v.as_object().ok_or(Error::Type { context: "object" })
}
// Malformed rustdoc types are rejected more strictly than Python's permissive `.get` paths.
// In particular span lines must be unsigned and inner records must be objects.
fn get<'a>(v: &'a Value, key: &str) -> Result<Option<&'a Value>> {
  Ok(obj(v)?.get(key))
}
fn req<'a>(v: &'a Value, key: &str) -> Result<&'a Value> {
  get(v, key)?.ok_or_else(|| Error::Missing { key: key.into() })
}
fn string(v: &Value) -> Result<&str> {
  v.as_str().ok_or(Error::Type { context: "string" })
}
fn array(v: &Value) -> Result<&Vec<Value>> {
  v.as_array().ok_or(Error::Type { context: "array" })
}
fn field<'a>(v: &'a Value, k: &str) -> Result<Option<&'a str>> {
  get(v, k)?.filter(|x| !x.is_null()).map(string).transpose()
}
// Rustdoc represents restricted visibility as an object; it is neither public nor crate.
fn visibility(v: &Value) -> Result<Option<&str>> {
  Ok(get(v, "visibility")?.and_then(Value::as_str))
}
fn id(v: &Value) -> Result<String> {
  match v {
    Value::String(s) => Ok(s.clone()),
    Value::Number(n) => Ok(n.to_string()),
    Value::Null => Ok("None".into()),
    Value::Bool(b) => Ok(if *b { "True" } else { "False" }.into()),
    _ => Err(Error::Type { context: "item id" }),
  }
}
fn item<'a>(index: &'a Value, key: &Value) -> Result<&'a Value> {
  req(index, &id(key)?)
}
fn items(module: &Value) -> Result<&Vec<Value>> {
  array(req(req(req(module, "inner")?, "module")?, "items")?)
}
fn inner(v: &Value) -> Result<Option<&Value>> {
  get(v, "inner")
}
fn has(v: &Value, kinds: &[&str]) -> Result<bool> {
  match inner(v)? {
    None => Ok(false),
    Some(v) => {
      let map = obj(v)?;
      Ok(kinds.iter().any(|k| map.contains_key(*k)))
    }
  }
}
fn use_record(v: &Value) -> Result<Option<&Value>> {
  inner(v)?.map_or(Ok(None), |v| get(v, "use"))
}
fn truth(v: &Value) -> bool {
  match v {
    Value::Null => false,
    Value::Bool(b) => *b,
    Value::String(s) => !s.is_empty(),
    Value::Array(a) => !a.is_empty(),
    Value::Object(o) => !o.is_empty(),
    Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
  }
}
fn glob(v: &Value) -> Result<bool> {
  Ok(get(v, "is_glob")?.is_some_and(truth))
}
fn prelude_glob(v: &Value) -> Result<bool> {
  if !glob(v)? {
    return Ok(false);
  }
  let source = field(v, "source")?.unwrap_or("");
  if [
    "__internal::prelude",
    "crate::__internal::prelude",
    "self::__internal::prelude",
  ]
  .contains(&source)
  {
    return Ok(true);
  }
  let parts: Vec<_> = source.split("::").collect();
  Ok(
    parts.len() >= 2
      && parts[parts.len() - 2..] == ["__internal", "prelude"]
      && parts[..parts.len() - 2].iter().all(|p| *p == "super"),
  )
}
fn grouped(path: &Path, line: u64) -> bool {
  let Ok(source) = fs::read_to_string(path) else {
    return false;
  };
  let lines: Vec<_> = source.lines().collect();
  let Some((start, content)) = lines.iter().enumerate().find_map(|(i, line)| {
    let c = line.split("//").next().unwrap_or("").trim();
    (!c.is_empty() && !c.starts_with("#![")).then_some((i, c))
  }) else {
    return false;
  };
  let pattern = GROUP.get_or_init(|| Regex::new(r"^use\s*\{").expect("static regex"));
  if !pattern.is_match(content) || line <= start as u64 {
    return false;
  }
  let end = usize::try_from(line).unwrap_or(usize::MAX).min(lines.len());
  !lines[start + 1..end]
    .iter()
    .any(|s| s.split("//").next().unwrap_or("").contains(';'))
}
fn span(v: &Value) -> Result<Option<&Value>> {
  Ok(get(v, "span")?.filter(|v| truth(v)))
}
fn begin(span: &Value) -> Result<Option<u64>> {
  match get(span, "begin")? {
    None | Some(Value::Null) => Ok(None),
    Some(v) if !truth(v) => Ok(None),
    Some(v) => {
      let a = array(v)?;
      let first = a.first().ok_or(Error::Type { context: "span begin" })?;
      first.as_u64().map(Some).ok_or(Error::Type { context: "span line" })
    }
  }
}
fn leaf(index: &Value, crate_id: &Value, exceptions: &BTreeMap<String, String>) -> Result<Vec<String>> {
  let mut code: BTreeMap<String, Vec<u64>> = BTreeMap::new();
  let mut imports: BTreeMap<String, Vec<u64>> = BTreeMap::new();
  let mut preludes: BTreeMap<String, Vec<u64>> = BTreeMap::new();
  for record in obj(index)?.values() {
    if get(record, "crate_id")?.unwrap_or(&Value::Null) != crate_id {
      continue;
    }
    let Some(sp) = span(record)? else { continue };
    let Some(file) = field(sp, "filename")?.filter(|s| !s.is_empty()) else {
      continue;
    };
    let Some(line) = begin(sp)? else { continue };
    if has(record, CODE)? {
      code.entry(file.into()).or_default().push(line);
    }
    if let Some(u) = use_record(record)?.filter(|u| truth(u))
      && visibility(record)? != Some("public")
    {
      imports.entry(file.into()).or_default().push(line);
      if prelude_glob(u)? {
        preludes.entry(file.into()).or_default().push(line);
      }
    }
  }
  let mut errors = Vec::new();
  // Raw filenames can differ from Python's Path.as_posix normalization; line order is non-contractual.
  for (file, lines) in &code {
    let path = Path::new(file);
    if ["lib.rs", "main.rs", "mod.rs"]
      .iter()
      .any(|n| path.file_name().is_some_and(|v| v == *n))
      || ["tests/", "benches/", "examples/"].iter().any(|p| file.starts_with(p))
      || exceptions.contains_key(file)
    {
      continue;
    }
    let Some(im) = imports.get(file) else { continue };
    let Some(pre) = preludes.get(file) else {
      errors.push(format!(
        "{file} contains implementation items but has no crate-root prelude glob import"
      ));
      continue;
    };
    let p = *pre.iter().min().expect("nonempty");
    if p > *im.iter().min().expect("nonempty") && !grouped(path, p) {
      errors.push(format!(
        "{file} does not start its imports with the crate-root prelude glob"
      ));
    } else if p > *lines.iter().min().expect("nonempty") {
      errors.push(format!("{file} does not start with its crate-root prelude glob import"));
    }
  }
  for (file, reason) in exceptions {
    if reason.trim().is_empty() {
      errors.push(format!("import exception for {file} needs a reason"));
    } else if !code.contains_key(file) {
      errors.push(format!("import exception path {file} has no code-bearing source file"));
    }
  }
  Ok(errors)
}
fn check_proc(
  index: &Value,
  root: &Value,
  crate_id: &Value,
  exceptions: &BTreeMap<String, String>,
) -> Result<Vec<String>> {
  let mut errors = Vec::new();
  let root_file = span(root)?
    .map(|s| field(s, "filename"))
    .transpose()?
    .flatten()
    .filter(|s| !s.is_empty());
  if let Some(file) = root_file {
    for record in obj(index)?.values() {
      if get(record, "crate_id")?.unwrap_or(&Value::Null) != crate_id || visibility(record)? != Some("crate") {
        continue;
      }
      let Some(sp) = span(record)? else { continue };
      if field(sp, "filename")? != Some(file) {
        continue;
      }
      match use_record(record)? {
        None | Some(Value::Null) => {
          if has(record, &["extern_crate"])? {
            errors.push(format!(
              "{file} imports an external crate directly; use the crate prelude"
            ));
          }
        }
        Some(u) => {
          if !prelude_glob(u)? {
            let location = begin(sp)?
              .filter(|n| *n != 0)
              .map_or_else(|| file.to_owned(), |n| format!("{file}:{n}"));
            let source = field(u, "source")?.unwrap_or("<unknown>");
            errors.push(format!("{location} imports {source} directly; use the crate prelude"));
          }
        }
      }
    }
  } else {
    errors.push("proc-macro crate root has no source span".into());
  }
  errors.extend(leaf(index, crate_id, exceptions)?);
  Ok(errors)
}
fn root_exports<'a>(index: &'a Value, root_items: &[Value]) -> Result<(Vec<&'a Value>, bool)> {
  let mut preludes = Vec::new();
  let mut forwarded = false;
  for key in root_items {
    let record = item(index, key)?;
    if field(record, "name")? == Some("prelude") && has(record, &["module"])? && visibility(record)? == Some("public") {
      preludes.push(record);
    }
    if visibility(record)? == Some("public")
      && let Some(u) = use_record(record)?.filter(|u| truth(u))
      && glob(u)?
      && field(u, "source")?
        .unwrap_or("")
        .strip_prefix("crate::")
        .unwrap_or(field(u, "source")?.unwrap_or(""))
        == "prelude"
    {
      forwarded = true;
    }
  }
  Ok((preludes, forwarded))
}
fn check(document: &Value, exceptions: &BTreeMap<String, String>) -> Result<Vec<String>> {
  let index = req(document, "index")?;
  let root = item(index, req(document, "root")?)?;
  let root_items = items(root)?;
  let crate_id = req(root, "crate_id")?;
  for key in root_items {
    if has(item(index, key)?, PROC)? {
      return check_proc(index, root, crate_id, exceptions);
    }
  }
  let mut errors = Vec::new();
  let (preludes, forwarded) = root_exports(index, root_items)?;
  if preludes.len() != 1 {
    errors.push("expected exactly one public crate-root prelude module".into());
  }
  if !forwarded {
    errors.push("expected a public glob re-export of the crate-root prelude".into());
  }
  let empty = Value::Object(serde_json::Map::new());
  let paths = get(document, "paths")?.unwrap_or(&empty);
  if preludes.len() == 1 {
    let mut seen = HashSet::new();
    let mut stack = vec![preludes[0]];
    while let Some(module) = stack.pop() {
      if !seen.insert(std::ptr::from_ref::<Value>(module)) {
        continue;
      }
      for key in items(module)? {
        let child = item(index, key)?;
        if visibility(child)? != Some("public") {
          continue;
        }
        let Some(u) = use_record(child)?.filter(|u| truth(u)) else {
          continue;
        };
        let target_id = id(get(u, "id")?.unwrap_or(&Value::Null))?;
        if glob(u)? {
          if let Some(target) = get(index, &target_id)?
            && has(target, &["module"])?
          {
            stack.push(target);
          }
          continue;
        }
        let path_record = get(paths, &target_id)?.unwrap_or(&empty);
        let path_value = get(path_record, "path")?;
        let path: Vec<&str> = match path_value {
          None => Vec::new(),
          Some(v) => array(v)?.iter().map(string).collect::<Result<_>>()?,
        };
        let target_name = if let Some(name) = path.last() {
          Some(*name)
        } else {
          get(index, &target_id)?.map(|v| field(v, "name")).transpose()?.flatten()
        };
        let owners = if path.len() >= 2 { &path[1..path.len() - 1] } else { &[] };
        let alias = field(u, "name")?;
        let shown = alias.unwrap_or("None");
        if !owners.is_empty() && alias == target_name {
          errors.push(format!(
            "public prelude re-exports {} as {shown} without a distinct alias",
            path.join(".")
          ));
        }
        if field(path_record, "kind")? == Some("function") {
          // Rust lowercase is stricter than Python casefold for some non-ASCII owner names.
          let lower = alias.unwrap_or("").to_lowercase();
          let parts: Vec<_> = lower.split('_').collect();
          if owners
            .iter()
            .map(|s| s.trim_matches('_').to_lowercase())
            .any(|s| !s.is_empty() && !parts.contains(&s.as_str()))
          {
            errors.push(format!(
              "public prelude alias {shown} does not include its function's owning module from {}",
              path.join(".")
            ));
          }
          if !SNAKE
            .get_or_init(|| Regex::new(r"^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$").expect("static regex"))
            .is_match(alias.unwrap_or(""))
          {
            errors.push(format!("public prelude function alias {shown} is not snake_case"));
          }
        }
      }
    }
  }
  errors.extend(leaf(index, crate_id, exceptions)?);
  Ok(errors)
}
fn inspect(path: &Path, exceptions: &BTreeMap<String, String>) -> Result<Vec<String>> {
  let bytes = fs::read(path).map_err(|source| Error::Read {
    path: path.to_path_buf(),
    source,
  })?;
  let doc = serde_json::from_slice(&bytes).map_err(|source| Error::Json { source })?;
  check(&doc, exceptions)
}
pub fn run(args: impl Iterator<Item = OsString>, stderr: &mut impl Write) -> ExitCode {
  let args: Vec<_> = args.collect();
  if args.is_empty() {
    let _ = writeln!(
      stderr,
      "Usage: check-rust-public-prelude RUSTDOC_JSON [--allow-import-exception SOURCE_FILE=REASON ...]"
    );
    return ExitCode::from(2);
  }
  let mut exceptions = BTreeMap::new();
  let mut rest = args[1..].iter();
  while let Some(arg) = rest.next() {
    if arg != "--allow-import-exception" {
      let _ = writeln!(stderr, "Unknown option: {}", arg.to_string_lossy());
      return ExitCode::from(2);
    }
    let Some(spec) = rest.next() else {
      let _ = writeln!(stderr, "Missing SOURCE_FILE=REASON after --allow-import-exception");
      return ExitCode::from(2);
    };
    let spec = spec.to_string_lossy();
    let Some((file, reason)) = spec.split_once('=') else {
      let _ = writeln!(stderr, "Import exceptions must use unique SOURCE_FILE=REASON values");
      return ExitCode::from(2);
    };
    if file.is_empty() || exceptions.insert(file.into(), reason.into()).is_some() {
      let _ = writeln!(stderr, "Import exceptions must use unique SOURCE_FILE=REASON values");
      return ExitCode::from(2);
    }
  }
  match inspect(Path::new(&args[0]), &exceptions) {
    Err(error) => {
      let _ = writeln!(stderr, "Cannot inspect rustdoc JSON: {error}");
      ExitCode::from(2)
    }
    Ok(errors) => {
      for error in &errors {
        let _ = writeln!(stderr, "{error}");
      }
      if errors.is_empty() {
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

  fn document() -> Value {
    json!({"root":0,"index":{
      "0":{"crate_id":0,"inner":{"module":{"items":[1,2]}}},
      "1":{"name":"prelude","visibility":"public","inner":{"module":{"items":[3]}}},
      "2":{"visibility":"public","inner":{"use":{"source":"prelude","is_glob":true}}},
      "3":{"visibility":"public","inner":{"use":{"name":"ports_parse_port","id":4,"is_glob":false}}},
      "4":{"name":"parse_port","crate_id":0,"span":{"filename":"src/ports.rs","begin":[5,1]},"inner":{"function":{}}},
      "5":{"crate_id":0,"visibility":"inherited","span":{"filename":"src/ports.rs","begin":[1,1]},"inner":{"use":{"source":"crate::__internal::prelude","is_glob":true}}}
    },"paths":{"4":{"path":["example","ports","parse_port"],"kind":"function"}}})
  }
  fn violations(doc: &Value) -> Vec<String> {
    check(doc, &BTreeMap::new()).unwrap()
  }
  #[test]
  fn exports_and_aliases() {
    let mut d = document();
    assert_eq!(violations(&d), [] as [std::string::String; 0]);
    d["index"]["3"]["inner"]["use"]["name"] = json!("parse_port");
    let errors = violations(&d);
    assert!(errors.iter().any(|s| s.contains("without a distinct alias")));
    assert!(errors.iter().any(|s| s.contains("owning module")));
    d["index"]["3"]["inner"]["use"]["name"] = json!("PORTS_PARSE_PORT");
    assert!(violations(&d).iter().any(|s| s.contains("not snake_case")));
    d["index"]["3"]["inner"]["use"]["name"] = json!("configuration_offsets_find");
    d["paths"]["4"]["path"] = json!(["example", "set", "find"]);
    assert!(violations(&d).iter().any(|s| s.contains("owning module")));
    d["paths"]["4"]["path"] = json!(["example", "__resolved", "port"]);
    d["index"]["3"]["inner"]["use"]["name"] = json!("configuration_resolved_port");
    assert_eq!(violations(&d), [] as [std::string::String; 0]);
    d["index"]["2"]["visibility"] = json!("crate");
    assert!(violations(&d).iter().any(|s| s.contains("glob re-export")));
  }
  #[test]
  fn nested_glob_and_missing_modules() {
    let mut d = document();
    d["index"]["1"]["inner"]["module"]["items"] = json!([6]);
    d["index"]["6"] = json!({"visibility":"public","inner":{"use":{"id":7,"is_glob":true}}});
    d["index"]["7"] = json!({"inner":{"module":{"items":[3]}}});
    assert_eq!(violations(&d), Vec::<String>::new());
    d["index"]["3"]["inner"]["use"]["name"] = json!("parse_port");
    assert!(violations(&d).iter().any(|s| s.contains("without a distinct alias")));
    d["index"]["1"]["visibility"] = json!("crate");
    assert!(violations(&d).iter().any(|s| s.contains("exactly one public")));
  }
  #[test]
  fn restricted_visibility_and_additional_root_export() {
    let mut d = document();
    let restricted = json!({"restricted":{"parent":0,"path":"crate::ports"}});
    d["index"]["5"]["visibility"] = restricted.clone();
    d["index"]["6"] =
      json!({"name":"extra","visibility":"public","inner":{"use":{"source":"crate::other::Thing","is_glob":false}}});
    d["index"]["0"]["inner"]["module"]["items"] = json!([1, 2, 6]);
    assert_eq!(violations(&d), Vec::<String>::new());
    d["index"]["5"]["inner"]["use"]["source"] = json!("std::path::Path");
    assert!(violations(&d).iter().any(|s| s.contains("no crate-root")));
    d["index"]["3"]["visibility"] = restricted.clone();
    d["index"]["5"]["inner"]["use"]["source"] = json!("crate::__internal::prelude");
    assert_eq!(violations(&d), Vec::<String>::new());
    d["index"]["1"]["visibility"] = restricted;
    assert!(violations(&d).iter().any(|s| s.contains("exactly one public")));
  }
  #[test]
  fn leaf_imports_and_exceptions() {
    let mut d = document();
    d["index"]["5"]["inner"]["use"]["source"] = json!("dependency::__internal::prelude");
    assert!(violations(&d).iter().any(|s| s.contains("no crate-root")));
    d["index"]["5"]["inner"]["use"]["source"] = json!("super::__internal::prelude");
    assert_eq!(violations(&d), [] as [std::string::String; 0]);
    d["index"]["5"]["visibility"] = json!("public");
    assert_eq!(violations(&d), [] as [std::string::String; 0]);
    let mut ex = BTreeMap::new();
    ex.insert("src/ports.rs".into(), "cycle".into());
    assert_eq!(check(&d, &ex).unwrap(), [] as [std::string::String; 0]);
    ex.insert("other.rs".into(), String::new());
    assert!(check(&d, &ex).unwrap().iter().any(|s| s.contains("needs a reason")));
    ex.insert("other.rs".into(), "reason".into());
    assert!(check(&d, &ex).unwrap().iter().any(|s| s.contains("no code-bearing")));
  }
  #[test]
  fn grouped_import_and_order() {
    let dir = env::temp_dir().join(format!("sot-prelude-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("ports.rs");
    fs::write(&file, "use {\n  super::Item,\n  crate::__internal::prelude::*,\n};\n").unwrap();
    assert!(grouped(&file, 3));
    fs::write(&file, "use super::Item;\nuse crate::__internal::prelude::*;\n").unwrap();
    assert!(!grouped(&file, 2));
    let mut d = document();
    let f = file.to_str().unwrap();
    d["index"]["4"]["span"]["filename"] = json!(f);
    d["index"]["5"]["span"] = json!({"filename":f,"begin":[2,1]});
    d["index"]["6"] = json!({"crate_id":0,"visibility":"crate","span":{"filename":f,"begin":[1,1]},"inner":{"use":{"source":"std::fmt::Debug"}}});
    assert!(violations(&d).iter().any(|s| s.contains("does not start its imports")));
    fs::write(
      &file,
      "/* comment */ use std::fmt::Debug;\nuse crate::__internal::prelude::*;\npub fn parse_port() {}\n",
    )
    .unwrap();
    d["index"]["4"]["span"]["begin"] = json!([3, 1]);
    assert!(violations(&d).iter().any(|s| s.contains("does not start its imports")));
    fs::write(
      &file,
      "#[sot_macros::prelude]\npub mod ports {\nuse std::fmt::Debug;\nuse crate::__internal::prelude::*;\n}\n",
    )
    .unwrap();
    d["index"]["5"]["span"]["begin"] = json!([4, 1]);
    d["index"]["4"]["span"]["begin"] = json!([5, 1]);
    assert!(violations(&d).iter().any(|s| s.contains("does not start its imports")));
    fs::remove_dir_all(dir).unwrap();
  }
  #[test]
  fn proc_macro_and_invalid_shapes() {
    let mut d = document();
    d["index"]["0"]["span"] = json!({"filename":"src/lib.rs"});
    d["index"]["6"] = json!({"inner":{"proc_macro":{}}});
    d["index"]["0"]["inner"]["module"]["items"] = json!([6]);
    assert_eq!(violations(&d), [] as [std::string::String; 0]);
    d["index"]["7"] = json!({"crate_id":0,"visibility":"crate","span":{"filename":"src/lib.rs","begin":[3,1]},"inner":{"use":{"source":"std::fmt::Debug"}}});
    assert!(
      violations(&d)
        .iter()
        .any(|s| s.contains("imports std::fmt::Debug directly"))
    );
    d["index"]["7"]["visibility"] = json!({"restricted":{"parent":0,"path":"crate::internal"}});
    assert_eq!(violations(&d), Vec::<String>::new());
    d.as_object_mut().unwrap().remove("index");
    assert!(matches!(check(&d, &BTreeMap::new()), Err(Error::Missing { .. })));
  }
  #[test]
  fn cli_contract() {
    let dir = env::temp_dir().join(format!("sot-prelude-cli-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("doc.json");
    let mut output = Vec::new();
    assert_eq!(run(Vec::<OsString>::new().into_iter(), &mut output), ExitCode::from(2));
    assert!(String::from_utf8_lossy(&output).starts_with("Usage:"));
    output.clear();
    fs::write(&file, document().to_string()).unwrap();
    assert_eq!(
      run(vec![file.as_os_str().to_owned()].into_iter(), &mut output),
      ExitCode::SUCCESS
    );
    assert_eq!(output, [] as [u8; 0]);
    let mut invalid = document();
    invalid["index"]["2"]["visibility"] = json!("crate");
    fs::write(&file, invalid.to_string()).unwrap();
    assert_eq!(
      run(vec![file.as_os_str().to_owned()].into_iter(), &mut output),
      ExitCode::from(1)
    );
    assert!(String::from_utf8_lossy(&output).contains("glob re-export"));
    output.clear();
    for data in ["{", "{}"] {
      fs::write(&file, data).unwrap();
      assert_eq!(
        run(vec![file.as_os_str().to_owned()].into_iter(), &mut output),
        ExitCode::from(2)
      );
      assert!(String::from_utf8_lossy(&output).contains("Cannot inspect rustdoc JSON:"));
      output.clear();
    }
    assert_eq!(
      run(vec![dir.join("missing").into_os_string()].into_iter(), &mut output),
      ExitCode::from(2)
    );
    assert!(String::from_utf8_lossy(&output).contains("missing"));
    for (extra, expected) in [
      (vec!["--unknown"], "Unknown option: --unknown\n"),
      (
        vec!["--allow-import-exception"],
        "Missing SOURCE_FILE=REASON after --allow-import-exception\n",
      ),
      (
        vec![
          "--allow-import-exception",
          "src/a.rs=reason",
          "--allow-import-exception",
          "src/a.rs=again",
        ],
        "Import exceptions must use unique SOURCE_FILE=REASON values\n",
      ),
    ] {
      output.clear();
      let mut args = vec![file.as_os_str().to_owned()];
      args.extend(extra.into_iter().map(OsString::from));
      assert_eq!(run(args.into_iter(), &mut output), ExitCode::from(2));
      assert_eq!(String::from_utf8_lossy(&output), expected);
    }
    fs::remove_dir_all(dir).unwrap();
  }
}
