//! Inspect rustdoc's root module and report error export violations.
use crate::__internal::prelude::*;

fn get<'a>(value: &'a Value, key: &str) -> Result<&'a Value> {
  value
    .as_object()
    .ok_or(Error::Type { context: "object" })?
    .get(key)
    .ok_or_else(|| Error::Missing { key: key.into() })
}
fn items(value: &Value) -> Result<&Vec<Value>> {
  get(get(get(value, "inner")?, "module")?, "items")?
    .as_array()
    .ok_or(Error::Type {
      context: "module items",
    })
}
fn indexed<'a>(index: &'a Value, id: &Value) -> Result<&'a Value> {
  let key = match id {
    Value::String(s) => s.clone(),
    Value::Number(n) => n.to_string(),
    _ => return Err(Error::Type { context: "item id" }),
  };
  get(index, &key)
}
fn python_repr(value: &Value) -> String {
  match value {
    Value::String(s) => {
      let quote = if s.contains('\'') && !s.contains('"') {
        '"'
      } else {
        '\''
      };
      let mut out = String::new();
      out.push(quote);
      for c in s.chars() {
        match c {
          '\\' => out.push_str("\\\\"),
          '\n' => out.push_str("\\n"),
          '\r' => out.push_str("\\r"),
          '\t' => out.push_str("\\t"),
          x if x == quote => {
            out.push('\\');
            out.push(x);
          }
          x => out.push(x),
        }
      }
      out.push(quote);
      out
    }
    Value::Null => "None".into(),
    Value::Bool(true) => "True".into(),
    Value::Bool(false) => "False".into(),
    other => other.to_string(),
  }
}
fn python_sort_key(value: &Value) -> String {
  match value {
    Value::String(s) => s.clone(),
    Value::Null => "None".into(),
    Value::Bool(true) => "True".into(),
    Value::Bool(false) => "False".into(),
    other => other.to_string(),
  }
}

fn check(document: &Value) -> Result<Vec<String>> {
  let index = get(document, "index")?;
  let root = indexed(index, get(document, "root")?)?;
  let root_items = items(root)?;
  let mut modules = Vec::new();
  for id in root_items {
    let item = indexed(index, id)?;
    if get(item, "name")? == "error" {
      modules.push(item);
    }
  }
  if modules.len() != 1 {
    return Ok(vec!["expected exactly one crate-root error module".into()]);
  }
  let module = modules[0];
  let inner = get(module, "inner")?.as_object().ok_or(Error::Type {
    context: "module inner",
  })?;
  if !inner.contains_key("module") {
    return Ok(vec!["expected exactly one crate-root error module".into()]);
  }
  if get(module, "visibility")? != "public" {
    for id in root_items {
      let item = indexed(index, id)?;
      let Some(inner) = item.get("inner") else { continue };
      if ["proc_macro", "proc_macro_attribute", "proc_macro_derive"]
        .iter()
        .any(|kind| inner.get(kind).is_some())
      {
        return Ok(vec![]);
      }
    }
    return Ok(vec!["crate-root error module is not publicly visible".into()]);
  }
  let mut exports = Vec::new();
  for id in items(module)? {
    let item = indexed(index, id)?;
    if get(item, "visibility")? != "public" {
      continue;
    }
    let inner = get(item, "inner")?;
    let reexport = inner
      .get("use")
      .filter(|value| !value.is_null() && *value != &json!({}));
    if let Some(reexport) = reexport {
      if get(reexport, "is_glob")?
        .as_bool()
        .ok_or(Error::Type { context: "is_glob" })?
      {
        return Ok(vec![
          "error module has a public glob re-export; use explicit exports".into(),
        ]);
      }
      exports.push(get(reexport, "name")?.clone());
    } else {
      exports.push(get(item, "name")?.clone());
    }
  }
  exports.sort_by_key(python_sort_key);
  if exports
    != [
      Value::String("Error".into()),
      Value::String("Report".into()),
      Value::String("Result".into()),
    ]
  {
    let names = exports.iter().map(python_repr).collect::<Vec<_>>().join(", ");
    return Ok(vec![format!(
      "error module exports [{names}]; expected ['Error', 'Report', 'Result']"
    )]);
  }
  Ok(vec![])
}
fn inspect(path: &Path) -> Result<Vec<String>> {
  let text = fs::read(path).map_err(|source| Error::Read {
    path: path.to_path_buf(),
    source,
  })?;
  let doc = serde_json::from_slice(&text).map_err(|source| Error::Json { source })?;
  check(&doc)
}

pub fn run(args: impl Iterator<Item = OsString>, stderr: &mut impl Write) -> ExitCode {
  let args: Vec<_> = args.collect();
  if args.len() != 1 {
    let _ = writeln!(stderr, "Usage: check-error-exports.py RUSTDOC_JSON");
    return ExitCode::from(2);
  }
  match inspect(Path::new(&args[0])) {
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
      "0":{"name":"example","inner":{"module":{"items":[1]}}},
      "1":{"name":"error","visibility":"public","inner":{"module":{"items":[2,3,4,5]}}},
      "2":{"name":null,"visibility":"public","inner":{"use":{"name":"Error","is_glob":false}}},
      "3":{"name":null,"visibility":"public","inner":{"use":{"name":"Result","is_glob":false}}},
      "4":{"name":null,"visibility":"public","inner":{"use":{"name":"Report","is_glob":false}}},
      "5":{"name":"prelude","visibility":"crate","inner":{"module":{"items":[]}}}
    }})
  }
  #[test]
  fn expected_exports_and_private_helper() {
    assert_eq!(check(&document()).unwrap(), Vec::<String>::new());
  }
  #[test]
  fn extra_public_and_missing_name() {
    let mut d = document();
    d["index"]["5"]["visibility"] = "public".into();
    d["index"]["4"]["visibility"] = "crate".into();
    assert_eq!(
      check(&d).unwrap(),
      ["error module exports ['Error', 'Result', 'prelude']; expected ['Error', 'Report', 'Result']"]
    );
  }
  #[test]
  fn glob_is_immediate_error() {
    let mut d = document();
    d["index"]["5"] = json!({"name":null,"visibility":"public","inner":{"use":{"name":"*","is_glob":true}}});
    assert_eq!(
      check(&d).unwrap(),
      ["error module has a public glob re-export; use explicit exports"]
    );
  }
  #[test]
  fn private_and_proc_macro() {
    let mut d = document();
    d["index"]["1"]["visibility"] = "crate".into();
    assert_eq!(check(&d).unwrap(), ["crate-root error module is not publicly visible"]);
    for kind in ["proc_macro", "proc_macro_attribute", "proc_macro_derive"] {
      let mut m = d.clone();
      m["index"]["0"]["inner"]["module"]["items"] = json!([1, 6]);
      m["index"]["6"] = json!({"name":"macro","inner":{(kind):{}}});
      assert_eq!(check(&m).unwrap(), Vec::<String>::new());
    }
  }
  #[test]
  fn missing_duplicate_or_nonmodule() {
    let mut d = document();
    d["index"]["0"]["inner"]["module"]["items"] = json!([]);
    assert_eq!(check(&d).unwrap(), ["expected exactly one crate-root error module"]);
    d["index"]["0"]["inner"]["module"]["items"] = json!([1, 1]);
    assert_eq!(check(&d).unwrap(), ["expected exactly one crate-root error module"]);
    d["index"]["0"]["inner"]["module"]["items"] = json!([1]);
    d["index"]["1"]["inner"] = json!({"struct":{}});
    assert_eq!(check(&d).unwrap(), ["expected exactly one crate-root error module"]);
  }
  #[test]
  fn missing_or_wrong_input() {
    assert!(matches!(check(&json!({})), Err(Error::Missing { .. })));
    let mut d = document();
    d["root"] = json!(99);
    assert!(matches!(check(&d), Err(Error::Missing { .. })));
    d["index"] = json!([]);
    assert!(matches!(check(&d), Err(Error::Type { .. })));
  }

  #[test]
  fn malformed_module_inner_and_missing_proc_macro_inner() {
    let mut d = document();
    d["index"]["1"]["inner"] = Value::Null;
    assert!(matches!(
      check(&d),
      Err(Error::Type {
        context: "module inner"
      })
    ));
    let mut d = document();
    d["index"]["1"]["visibility"] = "crate".into();
    d["index"]["0"]["inner"]["module"]["items"] = json!([1, 6]);
    d["index"]["6"] = json!({"name":"other"});
    assert_eq!(check(&d).unwrap(), ["crate-root error module is not publicly visible"]);
  }

  #[test]
  fn cli_status_and_stderr() {
    // An exclusively-created directory is owned by this test alone.
    let root = env::temp_dir().join(format!("sot-error-exports-test-{}", process_id()));
    fs::create_dir(&root).expect("create isolated test directory");
    let path = root.join("rustdoc.json");
    let invoke = |args: Vec<OsString>| {
      let mut stderr = Vec::new();
      let status = run(args.into_iter(), &mut stderr);
      (status, String::from_utf8(stderr).unwrap())
    };
    let path_arg = || vec![path.as_os_str().to_owned()];
    let write_doc = |doc: &Value| fs::write(&path, serde_json::to_vec(doc).unwrap()).unwrap();
    write_doc(&document());
    assert_eq!(invoke(path_arg()), (ExitCode::SUCCESS, String::new()));
    assert_eq!(
      invoke(vec![]),
      (ExitCode::from(2), "Usage: check-error-exports.py RUSTDOC_JSON\n".into())
    );
    let missing = root.join("absent.json");
    let (status, message) = invoke(vec![missing.as_os_str().to_owned()]);
    assert_eq!(status, ExitCode::from(2));
    assert!(message.starts_with("Cannot inspect rustdoc JSON: cannot read "));
    assert!(message.contains(missing.to_str().unwrap()));
    fs::write(&path, b"{").unwrap();
    assert!(
      matches!(invoke(path_arg()), (status, message) if status == ExitCode::from(2) && message.starts_with("Cannot inspect rustdoc JSON:"))
    );
    write_doc(&json!({}));
    assert_eq!(
      invoke(path_arg()),
      (ExitCode::from(2), "Cannot inspect rustdoc JSON: 'index'\n".into())
    );
    let mut d = document();
    d["index"]["0"]["inner"]["module"]["items"] = json!([]);
    write_doc(&d);
    assert_eq!(
      invoke(path_arg()),
      (
        ExitCode::from(1),
        "expected exactly one crate-root error module\n".into()
      )
    );
    let mut d = document();
    d["index"]["1"]["visibility"] = "crate".into();
    write_doc(&d);
    assert_eq!(
      invoke(path_arg()),
      (
        ExitCode::from(1),
        "crate-root error module is not publicly visible\n".into()
      )
    );
    let mut d = document();
    d["index"]["5"] = json!({"name":null,"visibility":"public","inner":{"use":{"name":"*","is_glob":true}}});
    write_doc(&d);
    assert_eq!(
      invoke(path_arg()),
      (
        ExitCode::from(1),
        "error module has a public glob re-export; use explicit exports\n".into()
      )
    );
    let mut d = document();
    d["index"]["5"]["visibility"] = "public".into();
    write_doc(&d);
    assert_eq!(
      invoke(path_arg()),
      (
        ExitCode::from(1),
        "error module exports ['Error', 'Report', 'Result', 'prelude']; expected ['Error', 'Report', 'Result']\n"
          .into()
      )
    );
    fs::remove_dir_all(root).unwrap();
  }
}
