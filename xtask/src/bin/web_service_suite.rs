//! Port of `tests/web-service.sh`: exercises `build/web.sh
//! --headless` (the Rust `web` bin via its shim) and the systemd
//! user-service helper (the Rust `web-service` bin) with mocked
//! `nix`/`cargo`/`systemctl` binaries, verifying the generated
//! user unit, status JSON, refusal to replace a foreign unit, and
//! refusal to follow a symlinked unit directory.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Result,
    assert_contains,
    create_dir_all,
    finish,
    repo_root,
    run,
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

const MOCK_NIX: &str = "#!/bin/sh\nexit 0\n";

const MOCK_CARGO: &str = r#"#!/bin/sh
case " $* " in
  *' --bin toolchain '*) printf '%s\n' "${PRJ_ROOT}/content"; exit 0 ;;
  *' --bin web-service '*)
    while [ $# -gt 0 ] && [ "$1" != -- ]; do shift; done
    [ $# -gt 0 ] && shift
    exec "${APP_TEST_WEB_SERVICE_BIN}" "$@"
    ;;
  *' --bin web '*)
    while [ $# -gt 0 ] && [ "$1" != -- ]; do shift; done
    [ $# -gt 0 ] && shift
    exec "${APP_TEST_WEB_BIN}" "$@"
    ;;
esac
printf '%s\n' "$*" >"${TEST_CARGO_ARGS}"
"#;

const MOCK_SYSTEMCTL: &str = r#"#!/bin/sh
if [ "${1:-}" != --user ]; then
  printf 'unexpected systemctl call: %s\n' "$*" >&2
  exit 2
fi
shift
case ${1:-} in
  show-environment) exit 0 ;;
  daemon-reload) printf '%s\n' daemon-reload >>"${TEST_ACTIONS}" ;;
  is-enabled)
    if [ -f "${TEST_STATE}" ]; then printf '%s\n' enabled; exit 0; fi
    printf '%s\n' disabled
    exit 1
    ;;
  enable) printf '%s\n' enable >>"${TEST_ACTIONS}"; : >"${TEST_STATE}" ;;
  disable) printf '%s\n' disable >>"${TEST_ACTIONS}"; rm -f "${TEST_STATE}" ;;
  show) printf '%s\n' inactive ;;
  *) printf 'unexpected systemctl call: %s\n' "$*" >&2; exit 2 ;;
esac
"#;

fn s(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn make_executable(path: &Path) -> Result<()> {
  fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
  Ok(())
}

/// Shell `case *a*"*"b"*…` ordered-substring assertion.
fn assert_ordered(haystack: &str, needles: &[&str], context: &str) -> Result<()> {
  let mut from = 0;
  for needle in needles {
    match haystack[from..].find(needle) {
      Some(offset) => from += offset + needle.len(),
      None => {
        return Err(format!("{context}: expected {needle:?} after earlier fields in order, got:\n{haystack}").into());
      }
    }
  }
  Ok(())
}

fn extract_unit(status_json: &str) -> Result<String> {
  let marker = "\"unit\":\"";
  let start = status_json
    .find(marker)
    .map(|index| index + marker.len())
    .ok_or("status JSON did not include its unit name")?;
  let rest = &status_json[start..];
  let end = rest.find('"').ok_or("status JSON did not include its unit name")?;
  let unit = &rest[..end];
  if unit.is_empty() {
    return Err("status JSON did not include its unit name".into());
  }
  Ok(unit.to_owned())
}

fn check_exec_start(line: &str) -> Result<()> {
  let fail = |reason: &str| -> Result<()> { Err(format!("unexpected ExecStart line ({reason}): {line}").into()) };
  let Some(rest) = line.strip_prefix("ExecStart=\"") else {
    return fail("missing quoted start");
  };
  let parts: Vec<&str> = rest.split('"').collect();
  // parts: [nix, " ", develop, " ", flag, " ", checkout, " ", --command, " ", web.sh, " --headless"]
  if parts.len() != 12 {
    return fail("unexpected quoting");
  }
  if !parts[0].ends_with("/nix") {
    return fail("nix path");
  }
  if parts[1] != " " || parts[2] != "develop" {
    return fail("develop argument");
  }
  if parts[3] != " " || parts[4] != "--no-write-lock-file" {
    return fail("no-write-lock-file argument");
  }
  if parts[5] != " " || !parts[6].contains("checkout %%h with spaces") {
    return fail("checkout path");
  }
  if parts[7] != " " || parts[8] != "--command" {
    return fail("command argument");
  }
  if parts[9] != " " || !parts[10].ends_with("/build/web.sh") {
    return fail("web.sh path");
  }
  if parts[11] != " --headless" {
    return fail("headless tail");
  }
  Ok(())
}

fn on_path(program: &str) -> bool {
  let Some(path) = std::env::var_os("PATH") else {
    return false;
  };
  std::env::split_paths(&path).any(|dir| {
    let candidate = dir.join(program);
    candidate.is_file() && fs::metadata(&candidate).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
  })
}

fn count_files_recursive(root: &Path) -> usize {
  let mut count = 0;
  let mut stack = vec![root.to_path_buf()];
  while let Some(dir) = stack.pop() {
    if let Ok(entries) = fs::read_dir(&dir) {
      for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
          stack.push(path);
        } else {
          count += 1;
        }
      }
    }
  }
  count
}

fn run_all() -> Result<()> {
  let root = repo_root();
  let base = temp_root("web-service-suite-")?;
  let outcome = run_scenario(&root, &base);
  let _ = fs::remove_dir_all(&base);
  outcome
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
fn run_scenario(source_root: &Path, base: &Path) -> Result<()> {
  let test_repo: PathBuf = base.join("checkout %h with spaces");
  let test_home = base.join("home");
  let test_bin = base.join("bin");
  let test_state = base.join("systemd-enabled");
  let test_actions = base.join("systemd-actions");
  let test_cargo_args = base.join("cargo-args");
  create_dir_all(&test_repo.join("build"))?;
  create_dir_all(&test_home)?;
  create_dir_all(&test_bin)?;
  for name in ["web.sh", "toolchain.sh"] {
    fs::copy(source_root.join("build").join(name), test_repo.join("build").join(name))?;
  }
  make_executable(&test_home)?;

  for (name, content) in [("nix", MOCK_NIX), ("cargo", MOCK_CARGO), ("systemctl", MOCK_SYSTEMCTL)] {
    let mock = test_bin.join(name);
    write_text(&mock, content)?;
    make_executable(&mock)?;
  }

  for bin_name in ["web", "web-service"] {
    run_checked(
      &[
        "cargo".to_owned(),
        "build".to_owned(),
        "--locked".to_owned(),
        "-p".to_owned(),
        "xtask".to_owned(),
        "--bin".to_owned(),
        bin_name.to_owned(),
      ],
      &[],
      &[],
      &format!("{bin_name} build"),
    )?;
  }
  let target_dir = std::env::var("CARGO_TARGET_DIR")
    .ok()
    .filter(|value| !value.is_empty())
    .map_or_else(|| source_root.join("target"), PathBuf::from);
  let web_bin = target_dir.join("debug/web");
  let web_service_bin = target_dir.join("debug/web-service");

  let original_path = std::env::var("PATH").unwrap_or_default();
  let path_value = format!("{}:{original_path}", s(&test_bin));
  let xdg_config_home = test_home.join(".config");
  let env_pairs: Vec<(String, String)> = vec![
    ("HOME".to_owned(), s(&test_home)),
    ("XDG_CONFIG_HOME".to_owned(), s(&xdg_config_home)),
    ("PATH".to_owned(), path_value),
    ("TEST_ACTIONS".to_owned(), s(&test_actions)),
    ("TEST_STATE".to_owned(), s(&test_state)),
    ("TEST_CARGO_ARGS".to_owned(), s(&test_cargo_args)),
    ("PRJ_ROOT".to_owned(), s(&test_repo)),
    ("APP_TEST_WEB_BIN".to_owned(), s(&web_bin)),
    ("APP_TEST_WEB_SERVICE_BIN".to_owned(), s(&web_service_bin)),
  ];
  let envs: Vec<(&str, &str)> = env_pairs
    .iter()
    .map(|(key, value)| (key.as_str(), value.as_str()))
    .collect();

  let web_sh = test_repo.join("build/web.sh");
  let run_web = |args: &[&str]| -> Result<common::Captured> {
    let mut argv = vec![s(&web_sh)];
    argv.extend(args.iter().map(|arg| (*arg).to_owned()));
    run(&argv, &envs, &[])
  };
  let run_service = |args: &[&str]| -> Result<common::Captured> {
    // `.serve --service ...` now flows web.sh shim -> `web` bin ->
    // `web-service` bin (both delegated by the mock cargo).
    let mut argv = vec![s(&web_sh), "--service".to_owned()];
    argv.extend(args.iter().map(|arg| (*arg).to_owned()));
    run(&argv, &envs, &[])
  };

  let headless = run_web(&["--headless"])?;
  if headless.status != 0 {
    return Err(
      format!(
        "web.sh --headless failed with status {}:\n{}\n{}",
        headless.status, headless.stdout, headless.stderr
      )
      .into(),
    );
  }
  let cargo_args = fs::read_to_string(&test_cargo_args)?.trim_end_matches('\n').to_owned();
  if cargo_args != "run --locked -- --open --headless" {
    return Err(".web --headless did not start in browser-free mode".into());
  }

  let status_before = run_web(&["--service", "status", "--json"])?;
  assert_ordered(
    &status_before.stdout,
    &[
      "\"supported\":true",
      "\"installed\":false",
      "\"enabled\":false",
      "\"active\":false",
    ],
    "unexpected initial service status",
  )?;

  let enable_output = run_service(&["enable"])?;
  assert_contains(
    &enable_output.stdout,
    "next desktop sign-in",
    "enable did not describe next sign-in",
  )?;
  let status_enabled = run_service(&["status", "--json"])?;
  assert_ordered(
    &status_enabled.stdout,
    &["\"installed\":true", "\"enabled\":true", "\"active\":false"],
    "unexpected enabled service status",
  )?;
  let unit = extract_unit(&status_enabled.stdout)?;
  let unit_file = xdg_config_home.join("systemd").join("user").join(&unit);
  if !unit_file.is_file() {
    return Err("enable did not create the user unit".into());
  }
  if on_path("systemd-analyze") {
    // The offline verifier creates a test manager that requires a runtime directory.
    let test_runtime = base.join("runtime");
    create_dir_all(&test_runtime)?;
    fs::set_permissions(&test_runtime, fs::Permissions::from_mode(0o700))?;
    let mut runtime_envs = envs.clone();
    let runtime_value = s(&test_runtime);
    runtime_envs.push(("XDG_RUNTIME_DIR", runtime_value.as_str()));
    run_checked(
      &[
        "systemd-analyze".to_owned(),
        "--user".to_owned(),
        "verify".to_owned(),
        s(&unit_file),
      ],
      &runtime_envs,
      &[],
      "systemd-analyze verify",
    )?;
  } else {
    println!("web-service: systemd-analyze unavailable. Skipping user unit verification.");
  }
  let unit_text = fs::read_to_string(&unit_file)?;
  let lines: Vec<&str> = unit_text.lines().collect();
  if !lines.contains(&"PartOf=graphical-session.target") {
    return Err("unit is missing PartOf=graphical-session.target".into());
  }
  if !lines.contains(&"WantedBy=graphical-session.target") {
    return Err("unit is missing WantedBy=graphical-session.target".into());
  }
  let exec_line = lines
    .iter()
    .find(|line| line.starts_with("ExecStart="))
    .ok_or("unit is missing ExecStart")?;
  check_exec_start(exec_line)?;
  assert_contains(&unit_text, "checkout %%h with spaces", "unit checkout path")?;
  let lowered = unit_text.to_lowercase();
  if lowered.contains("\"--open\"") || lowered.contains("browser") {
    return Err("the service unit must not open a browser or append an empty argument".into());
  }
  if lines.iter().any(|line| line.ends_with("\"\"")) {
    return Err("the service unit must not open a browser or append an empty argument".into());
  }
  let home_mode = fs::metadata(&test_home)?.permissions().mode() & 0o777;
  if home_mode != 0o755 {
    return Err("service setup changed the existing config directory mode".into());
  }

  let disable_output = run_service(&["disable"])?;
  assert_contains(
    &disable_output.stdout,
    "current app keeps running",
    "disable did not preserve the current app",
  )?;
  let status_disabled = run_service(&["status", "--json"])?;
  assert_ordered(
    &status_disabled.stdout,
    &["\"installed\":true", "\"enabled\":false", "\"active\":false"],
    "unexpected disabled service status",
  )?;
  let actions = fs::read_to_string(&test_actions).unwrap_or_default();
  for banned in ["start", "stop", "--now", "restart"] {
    if actions.contains(banned) {
      return Err("the helper must not start, stop, or restart the current app".into());
    }
  }

  write_text(&unit_file, "# Managed by Source of Truth: /another/checkout\n")?;
  let conflict = run_service(&["enable"])?;
  if conflict.status == 0 {
    return Err("the helper replaced a conflicting unit file".into());
  }
  let foreign_owner = fs::read_to_string(&unit_file)?;
  if foreign_owner.lines().next() != Some("# Managed by Source of Truth: /another/checkout") {
    return Err("the helper modified the conflicting unit file".into());
  }

  let linked_config = base.join("linked-config");
  let linked_target = base.join("linked-unit-target");
  create_dir_all(&linked_config.join("systemd"))?;
  create_dir_all(&linked_target)?;
  #[cfg(unix)]
  std::os::unix::fs::symlink(&linked_target, linked_config.join("systemd").join("user"))?;
  let mut linked_envs: Vec<(&str, &str)> = envs
    .iter()
    .filter(|(key, _)| *key != "XDG_CONFIG_HOME")
    .copied()
    .collect();
  let linked_value = s(&linked_config);
  linked_envs.push(("XDG_CONFIG_HOME", linked_value.as_str()));
  let linked_run = run(
    &[s(&web_sh), "--service".to_owned(), "enable".to_owned()],
    &linked_envs,
    &[],
  )?;
  if linked_run.status == 0 {
    return Err("the helper followed a symlinked user unit directory".into());
  }
  if count_files_recursive(&linked_target) != 0 {
    return Err("the helper wrote through the symlinked user unit directory".into());
  }

  println!("web-service: passed");
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
