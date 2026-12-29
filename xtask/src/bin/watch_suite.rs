//! Port of `tests/watch.sh`: verifies source changes restart the
//! local app through the watcher. Builds a fixture checkout with a
//! fake `cargo` shim, spawns the real `build/watch.sh`, and polls
//! the web registry PID across edits to a Rust source and a
//! stylesheet. The subjects under test remain shell; the harness
//! driving them (polling, spawning, signalling) is Rust.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Result,
    append_text,
    create_dir_all,
    finish,
    kv_first,
    log_text,
    repo_root,
    run,
    run_checked,
    spawn_logged,
    temp_root,
    write_text,
  },
  std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{
      Child,
      ExitCode,
    },
    thread,
    time::Duration,
  },
};

const FAKE_CARGO: &str = r#"#!/bin/sh
mkdir -p "$PRJ_CACHE/run"
case " $* " in
  *" --bin web "*)
    while [ $# -gt 0 ] && [ "$1" != -- ]; do shift; done
    [ $# -gt 0 ] && shift
    exec "${APP_TEST_WEB_BIN}" "$@"
    ;;
  *" --bin toolchain "*) printf '%s\n' "${PRJ_ROOT}/content"; exit 0 ;;
  *" --stop "*)
    [ ! -f "$PRJ_CACHE/run/web.env" ] ||
			kill "$(
				awk -F= '$1 == "PID" {print $2}' "$PRJ_CACHE/run/web.env"
			)" 2>/dev/null || :
    exit 0 ;;
  *" --open "*) ;;
  *) printf '%s\n' 'watch: expected private app launch' >&2; exit 1 ;;
esac
"${WATCH_FIXTURE}" serve "$PORT" &
child=$!
trap 'kill "$child" 2>/dev/null || :;
wait "$child" 2>/dev/null || :;
rm -f "$PRJ_CACHE/run/web.env";
exit 0' TERM INT EXIT
printf 'PID=%s\n' "$$" >"$PRJ_CACHE/run/web.env"
wait "$child"
"#;

const PORT: &str = "42471";

fn s(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn fixture_check(fixture: &Path, envs: &[(&str, &str)]) -> bool {
  run(&[s(fixture), "check".to_owned(), PORT.to_owned()], envs, &[]).is_ok_and(|captured| captured.status == 0)
}

fn watcher_alive(watcher: &mut Child) -> bool {
  watcher.try_wait().is_ok_and(|status| status.is_none())
}

fn pid_in_registry(registry: &Path) -> String {
  fs::read_to_string(registry)
    .ok()
    .and_then(|text| kv_first(&text, "PID"))
    .unwrap_or_default()
}

fn timeout_error(log: &Path, phase: &str) -> Result<()> {
  Err(format!("watch: timed out {phase}; watcher log:\n{}", log_text(log)).into())
}

fn wait_for_start(
  watcher: &mut Child,
  fixture: &Path,
  registry: &Path,
  log: &Path,
  envs: &[(&str, &str)],
) -> Result<()> {
  for _ in 0..=100 {
    if registry.exists() && fixture_check(fixture, envs) {
      return Ok(());
    }
    if !watcher_alive(watcher) {
      return timeout_error(log, "waiting for the initial app start");
    }
    thread::sleep(Duration::from_millis(100));
  }
  timeout_error(log, "waiting for the initial app start")
}

#[allow(clippy::too_many_arguments)] // test helper; arguments mirror the shell helper's context
fn restart_after_change(
  watcher: &mut Child,
  fixture: &Path,
  registry: &Path,
  log: &Path,
  test_root: &Path,
  relative: &str,
  appended: &str,
  envs: &[(&str, &str)],
) -> Result<()> {
  let first_pid = pid_in_registry(registry);
  append_text(&test_root.join(relative), &format!("{appended}\n"))?;
  for _ in 0..=150 {
    let next_pid = pid_in_registry(registry);
    if !next_pid.is_empty() && next_pid != first_pid && fixture_check(fixture, envs) {
      return Ok(());
    }
    if !watcher_alive(watcher) {
      return timeout_error(log, &format!("waiting for restart after {relative}"));
    }
    thread::sleep(Duration::from_millis(100));
  }
  timeout_error(log, &format!("waiting for restart after {relative}"))
}

fn run_all() -> Result<()> {
  let root = repo_root();
  let base = temp_root("watch-suite-")?;
  let outcome = run_scenario(&root, &base);
  let _ = fs::remove_dir_all(&base);
  outcome
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
fn run_scenario(source_root: &Path, base: &Path) -> Result<()> {
  let test_root = base.join("project");
  let scripts_dir = test_root.join("build scripts");
  for dir in [
    scripts_dir.as_path(),
    &test_root.join("interfaces"),
    &test_root.join("configuration"),
    &test_root.join("controller").join("engine"),
    &test_root.join("macros"),
    &test_root.join("assets").join("styles"),
    &test_root.join("build"),
    &base.join("bin"),
  ] {
    create_dir_all(dir)?;
  }
  for name in ["web.sh", "notediscovery.sh", "watch.sh"] {
    fs::copy(source_root.join("build").join(name), scripts_dir.join(name))?;
  }
  fs::copy(
    source_root.join("build/toolchain.sh"),
    test_root.join("build/toolchain.sh"),
  )?;
  create_dir_all(&test_root.join("xtask/src/bin"))?;
  fs::copy(
    source_root.join("xtask/src/bin/serve.rs"),
    test_root.join("xtask/src/bin/serve.rs"),
  )?;
  for name in ["Cargo.toml", "Cargo.lock"] {
    fs::copy(source_root.join(name), test_root.join(name))?;
  }

  let target_dir = base.join("target");
  run_checked(
    &[
      "cargo".to_owned(),
      "build".to_owned(),
      "--quiet".to_owned(),
      "--locked".to_owned(),
      "--manifest-path".to_owned(),
      s(&source_root.join("Cargo.toml")),
      "-p".to_owned(),
      "xtask".to_owned(),
      "--bin".to_owned(),
      "watch-test-fixture".to_owned(),
    ],
    &[("CARGO_TARGET_DIR", s(&target_dir).as_str())],
    &[],
    "watch fixture build",
  )?;
  let fixture_bin = target_dir.join("debug").join("watch-test-fixture");
  run_checked(
    &[
      "cargo".to_owned(),
      "build".to_owned(),
      "--quiet".to_owned(),
      "--locked".to_owned(),
      "--manifest-path".to_owned(),
      s(&source_root.join("Cargo.toml")),
      "-p".to_owned(),
      "xtask".to_owned(),
      "--bin".to_owned(),
      "web".to_owned(),
    ],
    &[("CARGO_TARGET_DIR", s(&target_dir).as_str())],
    &[],
    "web bin build",
  )?;
  let web_bin = target_dir.join("debug").join("web");

  write_text(&test_root.join("controller/engine/test.rs"), "initial\n")?;
  write_text(&test_root.join("assets/styles/test.css"), "body { color: black; }\n")?;
  let fake_cargo = base.join("bin/cargo");
  write_text(&fake_cargo, FAKE_CARGO)?;
  fs::set_permissions(&fake_cargo, fs::Permissions::from_mode(0o755))?;

  let cache = base.join("cache");
  let registry = cache.join("run/web.env");
  let log = base.join("watch.log");
  let original_path = std::env::var("PATH").unwrap_or_default();
  let fake_bin = s(&base.join("bin"));
  let path_value = format!("{fake_bin}:{original_path}");
  let env_pairs: Vec<(String, String)> = vec![
    ("PRJ_ROOT".to_owned(), s(&test_root)),
    ("PRJ_SCRIPTS".to_owned(), s(&scripts_dir)),
    ("PRJ_CACHE".to_owned(), s(&cache)),
    ("PORT".to_owned(), PORT.to_owned()),
    ("APP_NOTES_URL".to_owned(), String::new()),
    ("PATH".to_owned(), path_value),
    ("WATCH_FIXTURE".to_owned(), s(&fixture_bin)),
    ("APP_TEST_WEB_BIN".to_owned(), s(&web_bin)),
  ];
  let envs: Vec<(&str, &str)> = env_pairs
    .iter()
    .map(|(key, value)| (key.as_str(), value.as_str()))
    .collect();

  let mut watcher = spawn_logged(
    &["sh".to_owned(), s(&scripts_dir.join("watch.sh"))],
    None,
    &envs,
    &[],
    &log,
  )?;
  let outcome = watch_scenario(
    &mut watcher,
    &fixture_bin,
    &registry,
    &log,
    &test_root,
    &scripts_dir,
    &envs,
  );
  // Mirror the shell trap: stop the watcher/app, then the caller
  // removes the tree.
  if watcher_alive(&mut watcher) {
    let _ = run(
      &["kill".to_owned(), "-TERM".to_owned(), watcher.id().to_string()],
      &[],
      &[],
    );
    let _ = watcher.wait();
  }
  let _ = run(
    &["sh".to_owned(), s(&scripts_dir.join("web.sh")), "--stop".to_owned()],
    &envs,
    &[],
  );
  outcome
}

fn watch_scenario(
  watcher: &mut Child,
  fixture_bin: &Path,
  registry: &Path,
  log: &Path,
  test_root: &Path,
  scripts_dir: &Path,
  envs: &[(&str, &str)],
) -> Result<()> {
  wait_for_start(watcher, fixture_bin, registry, log, envs)?;
  restart_after_change(
    watcher,
    fixture_bin,
    registry,
    log,
    test_root,
    "controller/engine/test.rs",
    "changed",
    envs,
  )?;
  restart_after_change(
    watcher,
    fixture_bin,
    registry,
    log,
    test_root,
    "assets/styles/test.css",
    "body { color: green; }",
    envs,
  )?;
  run(
    &["kill".to_owned(), "-TERM".to_owned(), watcher.id().to_string()],
    &[],
    &[],
  )?;
  let _ = watcher.wait();
  if registry.exists() {
    return Err(
      format!(
        "watch: web registry remained after shutdown; watcher log:\n{}",
        log_text(log)
      )
      .into(),
    );
  }
  let _ = scripts_dir;
  println!("controller and stylesheet changes restarted the local app; stopping the watcher stopped it: passed");
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
