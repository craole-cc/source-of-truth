//! Port of `tests/vault-local-state-sandbox.sh`: checks the real
//! agent-mirror sandbox with a synthetic vault and project-local
//! state. A fake `basic-memory` executable asserts the vault and
//! checkout are invisible inside the sandbox, project registration
//! sees a read-only mirror, the MCP launcher answers, and a seeded
//! model cache is reused across preparations.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Result,
    create_dir_all,
    find_files,
    finish,
    repo_root,
    run_checked,
    temp_root,
    write_text,
  },
  std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{
      Path,
      PathBuf,
    },
    process::ExitCode,
  },
};

const FAKE_BASIC_MEMORY_TEMPLATE: &str = r#"#!/bin/sh
set -eu
test ! -e '__FIXTURE__/vault/entry.md'
test ! -e '__REPO__/Cargo.toml'
if [ "${1-}" = project ] && [ "${2-}" = add ]; then
  test -f "$4/entry.md"
  case "${BASIC_MEMORY_CONFIG_DIR}" in
    */serve-config)
      if (printf changed >>"$4/entry.md") 2>/dev/null; then exit 1; fi
      ;;
  esac
fi
if [ "${1-}" = mcp ]; then printf 'sandbox-ok\n'; fi
"#;

fn s(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn git_checked(vault: &Path, args: &[&str], label: &str) -> Result<common::Captured> {
  let mut argv = vec!["git".to_owned(), "-C".to_owned(), s(vault)];
  argv.extend(args.iter().map(|arg| (*arg).to_owned()));
  run_checked(&argv, &[], &[], label)
}

fn make_temp_dir_in(parent: &Path, prefix: &str) -> Result<PathBuf> {
  for _ in 0..32 {
    let candidate = parent.join(format!(
      "{prefix}{}-{}",
      std::process::id(),
      std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|dur| dur.as_nanos())
        .unwrap_or(0)
    ));
    match fs::create_dir(&candidate) {
      Ok(()) => return Ok(candidate),
      Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
      Err(error) => return Err(Box::new(error)),
    }
  }
  Err(format!("could not create a unique directory under {}", parent.display()).into())
}

fn make_writable_recursive(root: &Path) {
  if let Ok(entries) = fs::read_dir(root) {
    for entry in entries.flatten() {
      let path = entry.path();
      if path.is_dir() {
        make_writable_recursive(&path);
      }
    }
  }
  let _ = fs::set_permissions(root, fs::Permissions::from_mode(0o755));
}

fn run_all() -> Result<()> {
  let root = repo_root();
  let local = root.join(".local");
  create_dir_all(&local)?;
  let fixture = temp_root("vault-local-state-fixture-")?;
  let state = make_temp_dir_in(&local, "sandbox-test.")?;
  let outcome = run_scenario(&root, &fixture, &state);
  // Mirror the shell trap: restore write bits, then remove both trees.
  make_writable_recursive(&state);
  let _ = fs::remove_dir_all(&state);
  let _ = fs::remove_dir_all(&fixture);
  outcome
}

fn run_scenario(root: &Path, fixture: &Path, state: &Path) -> Result<()> {
  let vault = fixture.join("vault");
  create_dir_all(&vault)?;
  write_text(&vault.join("entry.md"), "committed synthetic entry\n")?;
  git_checked(&vault, &["init", "-q"], "fixture vault init")?;
  git_checked(&vault, &["add", "entry.md"], "fixture vault add")?;
  git_checked(
    &vault,
    &[
      "-c",
      "user.name=test",
      "-c",
      "user.email=test@example.invalid",
      "commit",
      "-qm",
      "fixture",
    ],
    "fixture vault commit",
  )?;

  let fake = fixture.join("basic-memory");
  let script = FAKE_BASIC_MEMORY_TEMPLATE
    .replace("__FIXTURE__", &s(fixture))
    .replace("__REPO__", &s(root));
  write_text(&fake, &script)?;
  fs::set_permissions(&fake, fs::Permissions::from_mode(0o755))?;

  let agent_mirror = root.join("build/agent-mirror.sh");
  run_checked(
    &[
      "sh".to_owned(),
      s(&agent_mirror),
      "--vault-root".to_owned(),
      s(&vault),
      s(state),
      s(&fake),
    ],
    &[],
    &[],
    "agent-mirror sandbox preparation",
  )?;

  let launchers = find_files(state, "serve-mcp.sh")?;
  let Some(launcher) = launchers.first() else {
    return Err("agent-mirror did not produce a serve-mcp.sh launcher".into());
  };
  let result = run_checked(&["sh".to_owned(), s(launcher)], &[], &[], "serve-mcp launcher")?;
  if result.stdout.trim_end() != "sandbox-ok" {
    return Err(format!("serve-mcp launcher answered {:?}, expected sandbox-ok", result.stdout).into());
  }

  let seed = launcher
    .parent()
    .ok_or("launcher has no parent directory")?
    .join("model-cache");
  write_text(&seed.join("cache-marker"), "reused cache\n")?;
  run_checked(
    &[
      "sh".to_owned(),
      s(&agent_mirror),
      "--vault-root".to_owned(),
      s(&vault),
      s(state),
      s(&fake),
      s(&seed),
    ],
    &[],
    &[],
    "agent-mirror sandbox preparation with seeded cache",
  )?;

  let markers = find_files(state, "cache-marker")?;
  if markers.len() != 2 {
    return Err(
      format!(
        "expected the seeded cache marker in exactly 2 generations, found {}: {markers:?}",
        markers.len()
      )
      .into(),
    );
  }
  println!("Project-local sandbox isolation passed.");
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
