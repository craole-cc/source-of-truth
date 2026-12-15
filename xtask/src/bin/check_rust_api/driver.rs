//! Select workspace libraries and run each rustdoc checker without skips.
use crate::__internal::prelude::*;

const CHECKERS: &[&str] = &[
  "check-rust-entry-points",
  "check-error-exports",
  "check-rust-public-prelude",
];
const LIB_KINDS: &[&str] = &["lib", "proc-macro", "dylib", "cdylib", "staticlib"];
const CRATE_TYPES: &[&str] = &["lib", "rlib", "proc-macro", "dylib", "cdylib", "staticlib"];

#[derive(Debug, PartialEq, Eq)]
struct Library {
  package: String,
  target: String,
  manifest: String,
}
fn text<'a>(v: &'a Value, field: &'static str) -> Result<&'a str> {
  v.get(field).and_then(Value::as_str).ok_or(Error::Shape { field })
}
fn list<'a>(v: &'a Value, field: &'static str) -> Result<&'a Vec<Value>> {
  v.get(field).and_then(Value::as_array).ok_or(Error::Shape { field })
}
fn libraries(metadata: &Value) -> Result<Vec<Library>> {
  let members: HashSet<_> = list(metadata, "workspace_members")?
    .iter()
    .filter_map(Value::as_str)
    .collect();
  let mut result = Vec::new();
  for package in list(metadata, "packages")? {
    if !members.contains(text(package, "id")?) {
      continue;
    }
    for target in list(package, "targets")? {
      let matches = [("kind", LIB_KINDS), ("crate_types", CRATE_TYPES)]
        .iter()
        .any(|(field, kinds)| {
          target
            .get(field)
            .and_then(Value::as_array)
            .is_some_and(|a| a.iter().filter_map(Value::as_str).any(|k| kinds.contains(&k)))
        });
      if matches {
        result.push(Library {
          package: text(package, "name")?.into(),
          target: text(target, "name")?.into(),
          manifest: text(package, "manifest_path")?.into(),
        });
      }
    }
  }
  result.sort_by(|a, b| (&a.package, &a.target).cmp(&(&b.package, &b.target)));
  Ok(result)
}
fn doc_path(metadata: &Value, target: &Library) -> Result<PathBuf> {
  Ok(
    Path::new(text(metadata, "target_directory")?)
      .join("doc")
      .join(format!("{}.json", target.target)),
  )
}
fn rustdoc_command(target: &Library) -> Vec<String> {
  [
    "cargo",
    "rustdoc",
    "--manifest-path",
    &target.manifest,
    "--package",
    &target.package,
    "--lib",
    "--locked",
    "--",
    "-Z",
    "unstable-options",
    "--output-format",
    "json",
    "--document-private-items",
  ]
  .into_iter()
  .map(str::to_owned)
  .collect()
}
fn checker_command(checker: &str, path: &Path) -> Vec<String> {
  vec![
    "cargo".into(),
    "run".into(),
    "--quiet".into(),
    "-p".into(),
    "sot-xtask".into(),
    "--bin".into(),
    checker.into(),
    "--locked".into(),
    "--".into(),
    path.to_string_lossy().into_owned(),
  ]
}
fn metadata(root: &Path) -> Result<Value> {
  let output = Command::new("cargo")
    .args(["metadata", "--no-deps", "--locked", "--format-version=1"])
    .current_dir(root)
    .output()
    .map_err(|source| Error::Spawn { source })?;
  if !output.status.success() {
    return Err(Error::Status { status: output.status });
  }
  serde_json::from_slice(&output.stdout).map_err(|source| Error::Json { source })
}
fn execute(command: &[String], root: &Path) -> io::Result<bool> {
  Command::new(&command[0])
    .args(&command[1..])
    .current_dir(root)
    .status()
    .map(|status| status.success())
}
fn check_libraries(
  metadata: &Value,
  targets: &[Library],
  root: &Path,
  runner: &mut impl FnMut(&[String], &Path) -> io::Result<bool>,
  stdout: &mut impl Write,
  stderr: &mut impl Write,
) -> Result<bool> {
  let mut failed = false;
  for target in targets {
    let label = format!("{} ({})", target.package, target.target);
    let path = doc_path(metadata, target)?;
    if let Err(error) = fs::remove_file(&path)
      && error.kind() != io::ErrorKind::NotFound
    {
      let _ = writeln!(
        stderr,
        "Rust API checks: cannot remove stale rustdoc JSON {}: {error}",
        path.display()
      );
      failed = true;
      continue;
    }
    let _ = writeln!(stdout, "Rust API checks: generating rustdoc JSON for {label}");
    let _ = stdout.flush();
    match runner(&rustdoc_command(target), root) {
      Ok(true) => {}
      Ok(false) => {
        let _ = writeln!(stderr, "Rust API checks: rustdoc failed for {label}");
        failed = true;
        continue;
      }
      Err(error) => {
        let _ = writeln!(stderr, "Rust API checks: rustdoc failed for {label}: {error}");
        failed = true;
        continue;
      }
    }
    if !path.is_file() {
      let _ = writeln!(stderr, "Rust API checks: rustdoc did not create {}", path.display());
      failed = true;
      continue;
    }
    for checker in CHECKERS {
      let _ = writeln!(stdout, "Rust API checks: {label}: {checker}");
      let _ = stdout.flush();
      match runner(&checker_command(checker, &path), root) {
        Ok(true) => {}
        Ok(false) => failed = true,
        Err(error) => {
          let _ = writeln!(stderr, "Rust API checks: cannot run {checker}: {error}");
          failed = true;
        }
      }
    }
  }
  Ok(!failed)
}
fn run_with(
  result: Result<Value>,
  root: &Path,
  runner: &mut impl FnMut(&[String], &Path) -> io::Result<bool>,
  stdout: &mut impl Write,
  stderr: &mut impl Write,
) -> ExitCode {
  let result = result.and_then(|data| {
    let targets = libraries(&data)?;
    Ok((data, targets))
  });
  let (data, targets) = match result {
    Ok(value) => value,
    Err(error) => {
      let _ = writeln!(stderr, "Rust API checks: cannot read Cargo workspace metadata: {error}");
      return ExitCode::from(2);
    }
  };
  if targets.is_empty() {
    let _ = writeln!(stderr, "Rust API checks: no workspace library targets found");
    return ExitCode::from(2);
  }
  match check_libraries(&data, &targets, root, runner, stdout, stderr) {
    Ok(true) => {
      let _ = writeln!(
        stdout,
        "Rust API checks passed for {} workspace library targets",
        targets.len()
      );
      ExitCode::SUCCESS
    }
    Ok(false) => {
      let _ = writeln!(
        stderr,
        "Rust API checks failed. Resolve reported crate violations; this driver does not skip crates."
      );
      ExitCode::from(1)
    }
    Err(error) => {
      let _ = writeln!(stderr, "Rust API checks: cannot read Cargo workspace metadata: {error}");
      ExitCode::from(2)
    }
  }
}
pub fn run(stdout: &mut impl Write, stderr: &mut impl Write) -> ExitCode {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .expect("xtask has parent");
  run_with(metadata(root), root, &mut execute, stdout, stderr)
}

#[cfg(test)]
mod tests {
  use super::*;
  fn sample(path: &Path) -> Value {
    json!({"workspace_members":["a","b"],"target_directory":path,"packages":[{"id":"b","name":"beta","manifest_path":"/beta/Cargo.toml","targets":[{"name":"macros","kind":["proc-macro"]}]},{"id":"a","name":"alpha","manifest_path":"/alpha/Cargo.toml","targets":[{"name":"static","kind":["staticlib"]},{"name":"bin","kind":["bin"]},{"name":"dynamic","crate_types":["cdylib"]},{"name":"library","kind":["lib"]}]},{"id":"other","name":"external","targets":[{"name":"external","kind":["lib"]}]}]})
  }
  #[test]
  fn select_and_commands() {
    let data = sample(Path::new("/tmp/target"));
    let targets = libraries(&data).unwrap();
    assert_eq!(
      targets.iter().map(|t| t.target.as_str()).collect::<Vec<_>>(),
      ["dynamic", "library", "static", "macros"]
    );
    assert_eq!(
      doc_path(&data, &targets[1]).unwrap(),
      Path::new("/tmp/target/doc/library.json")
    );
    assert_eq!(
      rustdoc_command(&targets[1]),
      [
        "cargo",
        "rustdoc",
        "--manifest-path",
        "/alpha/Cargo.toml",
        "--package",
        "alpha",
        "--lib",
        "--locked",
        "--",
        "-Z",
        "unstable-options",
        "--output-format",
        "json",
        "--document-private-items"
      ]
    );
  }
  #[test]
  fn metadata_failure_stops_before_commands() {
    let mut output = Vec::new();
    let mut errors = Vec::new();
    let mut invoked = false;
    let status = run_with(
      Err(Error::Shape { field: "metadata" }),
      Path::new("/"),
      &mut |_, _| {
        invoked = true;
        Ok(true)
      },
      &mut output,
      &mut errors,
    );
    assert_eq!(status, ExitCode::from(2));
    assert!(!invoked);
    assert!(String::from_utf8_lossy(&errors).contains("cannot read Cargo workspace metadata"));
  }
  #[test]
  fn failures_continue_without_reusing_stale_json() {
    let dir = std::env::temp_dir().join(format!("sot-api-test-{}", std::process::id()));
    fs::create_dir_all(dir.join("doc")).unwrap();
    let data = sample(&dir);
    let target = libraries(&data).unwrap().remove(0);
    let path = doc_path(&data, &target).unwrap();
    fs::write(&path, "stale").unwrap();
    let mut calls = Vec::new();
    let mut output = Vec::new();
    let mut errors = Vec::new();
    let ok = check_libraries(
      &data,
      &[target],
      Path::new("/"),
      &mut |cmd, _| {
        calls.push(cmd.to_vec());
        Ok(true)
      },
      &mut output,
      &mut errors,
    )
    .unwrap();
    assert!(!ok);
    assert_eq!(calls.len(), 1);
    assert!(!path.exists());
    assert!(String::from_utf8_lossy(&errors).contains("did not create"));
    let target = libraries(&data).unwrap().remove(0);
    calls.clear();
    errors.clear();
    let ok = check_libraries(
      &data,
      &[target],
      Path::new("/"),
      &mut |cmd, _| {
        calls.push(cmd.to_vec());
        if cmd[1] == "rustdoc" {
          fs::write(&path, "{}").unwrap();
          Ok(true)
        } else {
          Ok(calls.len() != 2)
        }
      },
      &mut output,
      &mut errors,
    )
    .unwrap();
    assert!(!ok);
    assert_eq!(calls.len(), 4);
    let target = libraries(&data).unwrap().remove(0);
    calls.clear();
    errors.clear();
    let ok = check_libraries(
      &data,
      &[target],
      Path::new("/"),
      &mut |cmd, _| {
        calls.push(cmd.to_vec());
        Ok(false)
      },
      &mut output,
      &mut errors,
    )
    .unwrap();
    assert!(!ok);
    assert_eq!(calls.len(), 1);
    assert!(String::from_utf8_lossy(&errors).contains("rustdoc failed"));
    fs::remove_dir_all(dir).unwrap();
  }
}
