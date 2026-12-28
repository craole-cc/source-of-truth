//! Regression gate runner: Rust replacement for the former
//! `build/test.sh` orchestrator.
//!
//! Suite registry grades suites from shell scripts to direct
//! cargo/xtask commands as they are ported; display names stay stable
//! (`tests/<name>.sh`) so exported reports remain comparable across
//! the transition. Modes mirror the shell original: `--shell` (the
//! default) runs the registered suites, `--rust` runs the workspace
//! test suite, `--all` runs both. Results export to
//! `test-results/<stamp>.md` (+ `latest.md`), committed and pushed,
//! unless `--no-export` or `--watch` is given.
use std::{
  env,
  fs,
  io::{
    BufRead,
    BufReader,
    Read,
    Write,
  },
  os::unix::{
    fs::PermissionsExt,
    process::CommandExt,
  },
  path::{
    Path,
    PathBuf,
  },
  process::{
    Command,
    ExitCode,
    Stdio,
  },
  sync::mpsc,
  thread,
  time::{
    SystemTime,
    UNIX_EPOCH,
  },
};

const HELP: &str = "Usage: .test [--shell | --rust | --all] [--watch] [--export | --no-export]\n\
Shell regression suites are the default. Results are exported to\n\
test-results/ and pushed by default; --no-export skips that.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
  Shell,
  Rust,
  All,
}

impl Mode {
  fn flag(self) -> &'static str {
    match self {
      Mode::Shell => "--shell",
      Mode::Rust => "--rust",
      Mode::All => "--all",
    }
  }
}

struct Options {
  mode: Mode,
  watch: bool,
  export: bool,
}

fn parse_options() -> Result<Options, u8> {
  let mut options = Options {
    mode: Mode::Shell,
    watch: false,
    export: true,
  };
  for option in env::args().skip(1) {
    match option.as_str() {
      "--shell" => options.mode = Mode::Shell,
      "--rust" => options.mode = Mode::Rust,
      "--all" => options.mode = Mode::All,
      "-w" | "--watch" => options.watch = true,
      "--export" => options.export = true,
      "--no-export" => options.export = false,
      "-h" | "--help" => {
        println!("{HELP}");
        return Err(0);
      }
      other => {
        eprintln!("test: unknown option {other}");
        return Err(2);
      }
    }
  }
  Ok(options)
}

/// (display name, argv) per registered suite, in the historical
/// alphabetical order the shell discovery produced.
fn suite_registry(root: &Path) -> Vec<(String, Vec<String>)> {
  let rp = root.to_string_lossy().into_owned();
  let manifest = format!("{rp}/Cargo.toml");
  let cargo = |name: &str, args: &[&str]| {
    (
      name.to_owned(),
      args
        .iter()
        .map(|arg| arg.replace("{MANIFEST}", &manifest))
        .collect::<Vec<_>>(),
    )
  };
  vec![
    cargo(
      "tests/agent-mirror.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "agent-mirror-suite",
      ],
    ),
    cargo(
      "tests/check-brand.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "check-brand-suite",
      ],
    ),
    cargo(
      "tests/check-error-exports.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "check-error-exports-suite",
      ],
    ),
    cargo(
      "tests/check-rules-budget.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "check-rules-budget-suite",
      ],
    ),
    cargo(
      "tests/check-rust-entry-points.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "check-rust-entry-points-suite",
      ],
    ),
    cargo(
      "tests/check-rust-path-review.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "check-rust-path-review-suite",
      ],
    ),
    cargo(
      "tests/check-rust-proc-macro.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "check-rust-proc-macro-suite",
      ],
    ),
    cargo(
      "tests/check-rust-public-prelude.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "check-rust-public-prelude-suite",
      ],
    ),
    cargo(
      "tests/dev-shell.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "dev-shell-suite",
      ],
    ),
    cargo(
      "tests/environment.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "environment-suite",
      ],
    ),
    cargo(
      "tests/prepare-public-generation.sh",
      &[
        "cargo",
        "test",
        "--quiet",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "engine",
        "--lib",
        "public_stager",
        "--locked",
      ],
    ),
    cargo(
      "tests/public-mirror-content-contract.sh",
      &[
        "cargo",
        "test",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "public-mirror-content-contract",
        "--test",
        "public_mirror_content_contract",
      ],
    ),
    cargo(
      "tests/serve.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "serve-suite",
      ],
    ),
    cargo(
      "tests/vault-commit.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "vault-commit-suite",
      ],
    ),
    cargo(
      "tests/vault-local-state-sandbox.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "vault-local-state-sandbox-suite",
      ],
    ),
    cargo(
      "tests/vault-migration.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "vault-migration-suite",
      ],
    ),
    cargo(
      "tests/watch.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "watch-suite",
      ],
    ),
    cargo(
      "tests/web-service.sh",
      &[
        "cargo",
        "run",
        "-q",
        "--locked",
        "--manifest-path",
        "{MANIFEST}",
        "-p",
        "xtask",
        "--bin",
        "web-service-suite",
      ],
    ),
  ]
}

fn repo_root() -> PathBuf {
  // xtask is a direct child of the workspace root.
  let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
  manifest_dir
    .parent()
    .map(Path::to_path_buf)
    .unwrap_or_else(|| manifest_dir.to_path_buf())
}

/// Environment applied to every suite/cargo child, mirroring the
/// exports the shell runner performed (`PRJ_ROOT`/`PRJ_SCRIPTS`/`TMPDIR`).
/// Passed per-command: edition 2024 `env::set_var` is unsafe and this
/// workspace forbids unsafe code.
struct ChildEnv {
  root: PathBuf,
  scripts: PathBuf,
  tmpdir: String,
}

impl ChildEnv {
  fn apply(&self, command: &mut Command) {
    command
      .env("PRJ_ROOT", &self.root)
      .env("PRJ_SCRIPTS", &self.scripts)
      .env("TMPDIR", &self.tmpdir);
  }
}

fn emit(line: &str, log: &mut Vec<String>) {
  println!("{line}");
  let _ = std::io::stdout().flush();
  log.push(line.to_owned());
}

struct Captured {
  status: i32,
  stdout: String,
  stderr: String,
}

impl Captured {
  fn combined(&self) -> String {
    format!("{}{}", self.stdout, self.stderr)
  }
}

fn drain_pipe<R: Read + Send + 'static>(mut pipe: R) -> mpsc::Receiver<Vec<u8>> {
  let (sender, receiver) = mpsc::channel();
  thread::spawn(move || {
    let mut buffer = Vec::new();
    let _ = pipe.read_to_end(&mut buffer);
    let _ = sender.send(buffer);
  });
  receiver
}

/// Run a command capturing both streams (suite semantics: output is
/// only shown on failure).
fn run_capture(argv: &[String], cwd: &Path, child_env: &ChildEnv) -> Result<Captured, String> {
  let program = argv.first().ok_or_else(|| "empty command".to_owned())?;
  let mut command = Command::new(program);
  command
    .args(&argv[1..])
    .current_dir(cwd)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
  child_env.apply(&mut command);
  let mut child = command
    .spawn()
    .map_err(|error| format!("could not start {program}: {error}"))?;
  let stdout_pipe = child.stdout.take().ok_or("child stdout missing")?;
  let stderr_pipe = child.stderr.take().ok_or("child stderr missing")?;
  let stdout_reader = drain_pipe(stdout_pipe);
  let stderr_reader = drain_pipe(stderr_pipe);
  let status = child.wait().map_err(|error| error.to_string())?;
  let stdout = stdout_reader.recv().unwrap_or_default();
  let stderr = stderr_reader.recv().unwrap_or_default();
  Ok(Captured {
    status: status.code().unwrap_or(-1),
    stdout: String::from_utf8_lossy(&stdout).into_owned(),
    stderr: String::from_utf8_lossy(&stderr).into_owned(),
  })
}

fn forward_lines<R: Read + Send + 'static>(pipe: R, sender: mpsc::Sender<String>) {
  let reader = BufReader::new(pipe);
  for line in reader.lines() {
    match line {
      Ok(line) => {
        if sender.send(line).is_err() {
          break;
        }
      }
      Err(_) => break,
    }
  }
}

/// Run a command streaming its merged output live into stdout and the log.
fn run_streaming(argv: &[String], cwd: &Path, child_env: &ChildEnv, log: &mut Vec<String>) -> i32 {
  let Some(program) = argv.first() else {
    return 1;
  };
  let mut command = Command::new(program);
  command
    .args(&argv[1..])
    .current_dir(cwd)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
  child_env.apply(&mut command);
  let spawn_result = command.spawn();
  let mut child = match spawn_result {
    Ok(child) => child,
    Err(error) => {
      eprintln!("could not start {program}: {error}");
      return 1;
    }
  };
  let (sender, receiver) = mpsc::channel::<String>();
  if let Some(pipe) = child.stdout.take() {
    let sender = sender.clone();
    thread::spawn(move || forward_lines(pipe, sender));
  }
  if let Some(pipe) = child.stderr.take() {
    let sender = sender.clone();
    thread::spawn(move || forward_lines(pipe, sender));
  }
  drop(sender);
  for line in receiver {
    emit(&line, log);
  }
  match child.wait() {
    Ok(status) => status.code().unwrap_or(-1),
    Err(_) => 1,
  }
}

fn run_suites(root: &Path, child_env: &ChildEnv, log: &mut Vec<String>) -> i32 {
  let mut status = 0;
  for (name, argv) in suite_registry(root) {
    emit(&format!("{name}: running"), log);
    match run_capture(&argv, root, child_env) {
      Ok(captured) if captured.status == 0 => {
        emit(&format!("{name}: passed"), log);
      }
      Ok(captured) => {
        emit(&format!("{name}: FAILED"), log);
        let output = captured.combined();
        eprint!("{output}");
        if !output.is_empty() && !output.ends_with('\n') {
          eprintln!();
        }
        for line in output.lines() {
          log.push(line.to_owned());
        }
        status = 1;
      }
      Err(error) => {
        emit(&format!("{name}: FAILED"), log);
        eprintln!("{error}");
        log.push(error);
        status = 1;
      }
    }
  }
  status
}

fn on_path(program: &str) -> bool {
  env::var_os("PATH")
    .map(|paths| {
      env::split_paths(&paths).any(|dir| {
        let candidate = dir.join(program);
        fs::metadata(&candidate)
          .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
          .unwrap_or(false)
      })
    })
    .unwrap_or(false)
}

fn exec_watch(root: &Path, child_env: &ChildEnv, mode: Mode) -> ! {
  if !on_path("watchexec") {
    eprintln!("test: watchexec is required");
    std::process::exit(1);
  }
  let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("run-tests"));
  let mut command = Command::new("watchexec");
  command
    .args([
      "--restart",
      "--shell=none",
      "--debounce",
      "300ms",
      "--exts",
      "rs,toml,lock,css,sh,py",
      "--watch",
      "tests",
      "--watch",
      &child_env.scripts.to_string_lossy(),
      "--watch",
      "controller",
      "--watch",
      "interfaces",
      "--watch",
      "configuration",
      "--watch",
      "macros",
      "--watch",
      "Cargo.toml",
      "--watch",
      "Cargo.lock",
      "--",
    ])
    .arg(&exe)
    .arg(mode.flag())
    .arg("--no-export")
    .current_dir(root);
  child_env.apply(&mut command);
  let error = command.exec();
  eprintln!("test: could not exec watchexec: {error}");
  std::process::exit(1);
}

fn civil_from_days(z_in: i64) -> (i64, u32, u32) {
  let z = z_in + 719_468;
  let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
  let doe = z - era * 146_097;
  let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
  let year = yoe + era * 400;
  let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
  let mp = (5 * doy + 2) / 153;
  let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
  let month = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
  (if month <= 2 { year + 1 } else { year }, month, day)
}

fn utc_stamp(epoch_secs: u64) -> String {
  let days = i64::try_from(epoch_secs / 86_400).unwrap_or(0);
  let rem = epoch_secs % 86_400;
  let (year, month, day) = civil_from_days(days);
  format!(
    "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
    rem / 3600,
    (rem % 3600) / 60,
    rem % 60
  )
}

fn now_stamp() -> String {
  let secs = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|dur| dur.as_secs())
    .unwrap_or(0);
  utc_stamp(secs)
}

fn hostname() -> String {
  if let Ok(name) = fs::read_to_string("/proc/sys/kernel/hostname") {
    let trimmed = name.trim();
    if !trimmed.is_empty() {
      return trimmed.to_owned();
    }
  }
  env::var("HOSTNAME").unwrap_or_else(|_| "unknown".to_owned())
}

fn git_short_head(root: &Path) -> String {
  Command::new("git")
    .args(["rev-parse", "--short", "HEAD"])
    .current_dir(root)
    .output()
    .ok()
    .filter(|out| out.status.success())
    .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    .filter(|text| !text.is_empty())
    .unwrap_or_else(|| "unknown".to_owned())
}

fn summary_lines(log: &[String]) -> Vec<&str> {
  log
    .iter()
    .map(String::as_str)
    .filter(|line| line.ends_with(": passed") || line.ends_with(": FAILED") || line.starts_with("test result:"))
    .take(150)
    .collect()
}

fn failure_windows(log: &[String]) -> Vec<String> {
  let mut shown = vec![false; log.len()];
  for (index, line) in log.iter().enumerate() {
    if line.contains("FAILED") || line.contains("fatal:") || line.contains("panicked at") || line.contains("error:") {
      let start = index.saturating_sub(6);
      let end = (index + 30).min(log.len().saturating_sub(1));
      for slot in shown.iter_mut().take(end + 1).skip(start) {
        *slot = true;
      }
    }
  }
  let mut out: Vec<String> = Vec::new();
  for (line, mark) in log.iter().zip(shown) {
    if !mark {
      continue;
    }
    out.push(line.clone());
    if out.len() >= 400 {
      out.push("... (truncated at 400 lines; see Full output)".to_owned());
      break;
    }
  }
  out
}

fn build_report(stamp: &str, mode: Mode, status: i32, host: &str, head: &str, log: &[String]) -> String {
  let mut report = String::new();
  report.push_str(&format!("# Test results — {stamp}\n\n"));
  report.push_str("## Command\n\n");
  report.push_str(&format!(
    "`xtask run-tests {}` on {host} (head {head})\n\n",
    mode.flag()
  ));
  report.push_str(&format!("## Summary (rc={status})\n\n```\n"));
  for line in summary_lines(log) {
    report.push_str(line);
    report.push('\n');
  }
  report.push_str("```\n");
  if status != 0 {
    report.push_str("\n## Failure output\n\n```\n");
    for line in failure_windows(log) {
      report.push_str(&line);
      report.push('\n');
    }
    report.push_str("```\n");
  }
  report.push_str("\n## Full output\n\n```\n");
  for line in log.iter().take(2000) {
    report.push_str(line);
    report.push('\n');
  }
  report.push_str("```\n");
  report
}

fn git(root: &Path, args: &[&str]) -> bool {
  Command::new("git")
    .args(args)
    .current_dir(root)
    .stdin(Stdio::null())
    .stdout(Stdio::inherit())
    .stderr(Stdio::inherit())
    .status()
    .map(|status| status.success())
    .unwrap_or(false)
}

fn export_results(root: &Path, mode: Mode, status: i32, log: &[String]) -> ExitCode {
  let stamp = now_stamp();
  let results_dir = root.join("test-results");
  if fs::create_dir_all(&results_dir).is_err() {
    return ExitCode::FAILURE;
  }
  let report = build_report(&stamp, mode, status, &hostname(), &git_short_head(root), log);
  let report_path = results_dir.join(format!("{stamp}.md"));
  let latest_path = results_dir.join("latest.md");
  if fs::write(&report_path, &report).is_err() || fs::write(&latest_path, &report).is_err() {
    return ExitCode::FAILURE;
  }
  let rel = format!("test-results/{stamp}.md");
  println!("exported {rel}");
  let committed = git(
    root,
    &["add", &report_path.to_string_lossy(), &latest_path.to_string_lossy()],
  ) && git(
    root,
    &[
      "commit",
      "-q",
      "-m",
      &format!("test results: {stamp} (run-tests {}; rc={status})", mode.flag()),
    ],
  );
  if !committed {
    eprintln!("test: could not commit results");
    return ExitCode::FAILURE;
  }
  if git(root, &["push"]) {
    println!("pushed {rel}");
    return ExitCode::from(0);
  }
  eprintln!("push rejected; rebasing on the remote and retrying");
  if git(root, &["pull", "--rebase", "--autostash"]) && git(root, &["push"]) {
    println!("pushed {rel} after rebase");
    ExitCode::from(0)
  } else {
    eprintln!("test: could not push results; run: git pull --rebase --autostash && git push");
    ExitCode::FAILURE
  }
}

fn run(options: Options) -> ExitCode {
  let root = repo_root();
  let child_env = ChildEnv {
    root: root.clone(),
    scripts: env::var_os("PRJ_SCRIPTS")
      .map(PathBuf::from)
      .filter(|path| !path.as_os_str().is_empty())
      .unwrap_or_else(|| root.join("build")),
    tmpdir: env::var("APP_TEST_TMPDIR").unwrap_or_else(|_| "/var/tmp".to_owned()),
  };

  let export = options.export && !options.watch;
  if options.watch {
    if options.export {
      println!("test: watch mode implies --no-export");
    }
    exec_watch(&root, &child_env, options.mode);
  }

  let mut log: Vec<String> = Vec::new();
  let mut status = 0;
  if options.mode != Mode::Rust {
    status = run_suites(&root, &child_env, &mut log);
  }
  if options.mode != Mode::Shell {
    let cargo_status = run_streaming(
      &[
        "cargo".to_owned(),
        "test".to_owned(),
        "--workspace".to_owned(),
        "--locked".to_owned(),
      ],
      &root,
      &child_env,
      &mut log,
    );
    if cargo_status != 0 {
      // The shell original collapsed any cargo failure to status 1.
      status = 1;
    }
  }

  if export {
    let export_code = export_results(&root, options.mode, status, &log);
    if export_code != ExitCode::from(0) {
      return export_code;
    }
  }
  ExitCode::from(u8::try_from(status).unwrap_or(1))
}

fn main() -> ExitCode {
  match parse_options() {
    Ok(options) => run(options),
    Err(code) => ExitCode::from(code),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn utc_stamp_known_values() {
    assert_eq!(utc_stamp(0), "19700101T000000Z");
    assert_eq!(utc_stamp(951_782_400), "20000229T000000Z");
    assert_eq!(utc_stamp(1_735_689_600), "20250101T000000Z");
  }

  #[test]
  fn summary_filter_matches_shell_grep() {
    let log = vec![
      "tests/x.sh: running".to_owned(),
      "tests/x.sh: passed".to_owned(),
      "tests/y.sh: FAILED".to_owned(),
      "test result: ok. 3 passed".to_owned(),
      "error: something".to_owned(),
      "note: passed".to_owned(),
    ];
    let picked = summary_lines(&log);
    // `: passed$` anchors at line end only, so "note: passed" matches
    // exactly as it did under the shell grep.
    assert_eq!(
      picked,
      vec![
        "tests/x.sh: passed",
        "tests/y.sh: FAILED",
        "test result: ok. 3 passed",
        "note: passed"
      ]
    );
  }

  #[test]
  fn failure_windows_cover_context() {
    let mut log: Vec<String> = (0..50).map(|i| format!("line {i}")).collect();
    log[20] = "thread panicked at src/lib.rs:1:1".to_owned();
    let shown = failure_windows(&log);
    // Window is 0-based [20-6 ..= min(20+30, 49)] = lines 14..=49.
    assert_eq!(shown.first().map(String::as_str), Some("line 14"));
    assert_eq!(shown.last().map(String::as_str), Some("line 49"));
    assert_eq!(shown.len(), 36);
  }

  #[test]
  fn registry_script_paths_exist() {
    let root = repo_root();
    for (name, argv) in suite_registry(&root) {
      if argv.first().map(String::as_str) == Some("sh") {
        let path = Path::new(&argv[1]);
        assert!(path.is_file(), "registered script missing: {name} ({})", path.display());
      }
    }
  }
}
