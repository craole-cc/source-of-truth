//! Shared helpers for xtask suite bins: Rust ports of the former
//! `tests/*.sh` scenario suites. Each suite bin includes this module
//! via `#[path]` and drives the real checker bins / rustdoc through
//! `cargo run`, exactly as the shell suites did.
use std::{
  env,
  fs,
  io::{
    Read,
    Write,
  },
  path::{
    Path,
    PathBuf,
  },
  process::{
    Child,
    Command,
    ExitCode,
    Stdio,
  },
  sync::mpsc,
  thread,
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Workspace root: xtask is a direct child of it.
pub fn repo_root() -> PathBuf {
  let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
  manifest_dir
    .parent()
    .map_or_else(|| manifest_dir.to_path_buf(), Path::to_path_buf)
}

fn random_hex(bytes: usize) -> Result<String> {
  use std::fmt::Write as _;
  let mut buffer = vec![0u8; bytes];
  fs::File::open("/dev/urandom")?.read_exact(&mut buffer)?;
  let mut out = String::with_capacity(bytes * 2);
  for byte in buffer {
    let _ = write!(out, "{byte:02x}");
  }
  Ok(out)
}

/// Fresh scratch directory under the system temp dir; callers remove it.
pub fn temp_root(prefix: &str) -> Result<PathBuf> {
  let path = env::temp_dir().join(format!("{prefix}{}-{}", std::process::id(), random_hex(8)?));
  fs::create_dir(&path)?;
  Ok(path)
}

pub fn create_dir_all(path: &Path) -> Result<()> {
  fs::create_dir_all(path)?;
  Ok(())
}

pub fn write_text(path: &Path, text: &str) -> Result<()> {
  fs::write(path, text)?;
  Ok(())
}

pub struct Captured {
  pub status: i32,
  pub stdout: String,
  pub stderr: String,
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

/// Run a command capturing both streams, with explicit env overrides
/// and removals layered over the inherited environment.
pub fn run(argv: &[String], envs: &[(&str, &str)], unset: &[&str]) -> Result<Captured> {
  run_inner(argv, None, envs, unset)
}

/// [`run`] with an explicit working directory (the shell suites' `cd`).
pub fn run_in_dir(argv: &[String], cwd: &Path, envs: &[(&str, &str)], unset: &[&str]) -> Result<Captured> {
  run_inner(argv, Some(cwd), envs, unset)
}

fn run_inner(argv: &[String], cwd: Option<&Path>, envs: &[(&str, &str)], unset: &[&str]) -> Result<Captured> {
  let program = argv.first().ok_or("empty command")?;
  let mut command = Command::new(program);
  command
    .args(&argv[1..])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
  if let Some(cwd) = cwd {
    command.current_dir(cwd);
  }
  for (key, value) in envs {
    command.env(key, value);
  }
  for key in unset {
    command.env_remove(key);
  }
  let mut child = command.spawn()?;
  let stdout_pipe = child.stdout.take().ok_or("child stdout missing")?;
  let stderr_pipe = child.stderr.take().ok_or("child stderr missing")?;
  let stdout_reader = drain_pipe(stdout_pipe);
  let stderr_reader = drain_pipe(stderr_pipe);
  let status = child.wait()?;
  let stdout = stdout_reader.recv().unwrap_or_default();
  let stderr = stderr_reader.recv().unwrap_or_default();
  Ok(Captured {
    status: status.code().unwrap_or(-1),
    stdout: String::from_utf8_lossy(&stdout).into_owned(),
    stderr: String::from_utf8_lossy(&stderr).into_owned(),
  })
}

/// [`run`] requiring exit status 0; failures carry command + streams.
pub fn run_checked(argv: &[String], envs: &[(&str, &str)], unset: &[&str], label: &str) -> Result<Captured> {
  run_checked_inner(argv, None, envs, unset, label)
}

/// [`run_checked`] with an explicit working directory.
pub fn run_checked_in_dir(
  argv: &[String],
  cwd: &Path,
  envs: &[(&str, &str)],
  unset: &[&str],
  label: &str,
) -> Result<Captured> {
  run_checked_inner(argv, Some(cwd), envs, unset, label)
}

fn run_checked_inner(
  argv: &[String],
  cwd: Option<&Path>,
  envs: &[(&str, &str)],
  unset: &[&str],
  label: &str,
) -> Result<Captured> {
  let captured = run_inner(argv, cwd, envs, unset)?;
  if captured.status != 0 {
    return Err(
      format!(
        "{label} failed with status {}:\ncommand: {argv:?}\nstdout:\n{}\nstderr:\n{}",
        captured.status, captured.stdout, captured.stderr
      )
      .into(),
    );
  }
  Ok(captured)
}

/// `cargo run -q --locked -p xtask --bin <bin> -- <args…>` argv builder.
pub fn cargo_bin_argv(root: &Path, bin: &str, extra: &[String]) -> Vec<String> {
  let mut argv = vec![
    "cargo".to_owned(),
    "run".to_owned(),
    "-q".to_owned(),
    "--locked".to_owned(),
    "--manifest-path".to_owned(),
    root.join("Cargo.toml").to_string_lossy().into_owned(),
    "-p".to_owned(),
    "xtask".to_owned(),
    "--bin".to_owned(),
    bin.to_owned(),
    "--".to_owned(),
  ];
  argv.extend(extra.iter().cloned());
  argv
}

/// `cargo test -q --locked -p xtask --bin <bin>` argv builder.
pub fn cargo_test_bin_argv(root: &Path, bin: &str) -> Vec<String> {
  vec![
    "cargo".to_owned(),
    "test".to_owned(),
    "-q".to_owned(),
    "--locked".to_owned(),
    "--manifest-path".to_owned(),
    root.join("Cargo.toml").to_string_lossy().into_owned(),
    "-p".to_owned(),
    "xtask".to_owned(),
    "--bin".to_owned(),
    bin.to_owned(),
  ]
}

/// Recursively collect files named `filename` under `root`, sorted by
/// path (the shell suites' `find … -name` with deterministic order).
pub fn find_files(root: &Path, filename: &str) -> Result<Vec<PathBuf>> {
  let mut found = Vec::new();
  let mut stack = vec![root.to_path_buf()];
  while let Some(dir) = stack.pop() {
    for entry in fs::read_dir(&dir)? {
      let entry = entry?;
      let path = entry.path();
      if path.is_dir() {
        stack.push(path);
      } else if path.file_name().is_some_and(|name| name == filename) {
        found.push(path);
      }
    }
  }
  found.sort();
  Ok(found)
}

pub fn assert_contains(haystack: &str, needle: &str, context: &str) -> Result<()> {
  if !haystack.contains(needle) {
    return Err(format!("{context}: expected output to contain {needle:?}, got:\n{haystack}").into());
  }
  Ok(())
}

pub fn assert_not_contains(haystack: &str, needle: &str, context: &str) -> Result<()> {
  if haystack.contains(needle) {
    return Err(format!("{context}: expected output NOT to contain {needle:?}, got:\n{haystack}").into());
  }
  Ok(())
}

/// Lines of a UTF-8-lossy text file (the shell suites' `cat` + grep/awk).
pub fn read_lines(path: &Path) -> Result<Vec<String>> {
  let text = fs::read(path)?;
  Ok(
    String::from_utf8_lossy(&text)
      .lines()
      .map(std::borrow::ToOwned::to_owned)
      .collect(),
  )
}

/// Number of newline bytes in a file (`wc -l`).
#[allow(clippy::naive_bytecount)] // newline count over small log files; a bytecount dependency is not worth it in a test helper
pub fn line_count(path: &Path) -> Result<usize> {
  let bytes = fs::read(path)?;
  Ok(bytes.iter().filter(|byte| **byte == b'\n').count())
}

/// First line starting with `prefix`, with the prefix stripped
/// (awk `'/^Prefix: / {sub(/^Prefix: /, ""); print; exit}'`).
pub fn first_prefixed_value(text: &str, prefix: &str) -> Option<String> {
  text
    .lines()
    .find_map(|line| line.strip_prefix(prefix).map(std::borrow::ToOwned::to_owned))
}

/// Value of the first `KEY=value` line in `text`
/// (awk `-F= '$1 == "KEY" {print $2}'` / `substr($0, len+1)` forms).
pub fn kv_first(text: &str, key: &str) -> Option<String> {
  text.lines().find_map(|line| {
    let (name, value) = line.split_once('=')?;
    (name == key).then(|| value.to_owned())
  })
}

/// Truncate-or-create a file (`: >file`).
pub fn truncate_file(path: &Path) -> Result<()> {
  fs::write(path, "")?;
  Ok(())
}

/// Append text to a file (`printf '%s\n' … >>file`).
pub fn append_text(path: &Path, text: &str) -> Result<()> {
  let mut file = fs::OpenOptions::new().append(true).create(true).open(path)?;
  file.write_all(text.as_bytes())?;
  Ok(())
}

/// Spawn a detached-from-capture child whose stdout+stderr append to
/// `log_path` (the shell suites' `cmd >log 2>&1 &`).
pub fn spawn_logged(
  argv: &[String],
  cwd: Option<&Path>,
  envs: &[(&str, &str)],
  unset: &[&str],
  log_path: &Path,
) -> Result<Child> {
  let program = argv.first().ok_or("empty command")?;
  let log = fs::OpenOptions::new().create(true).append(true).open(log_path)?;
  let log_stderr = log.try_clone()?;
  let mut command = Command::new(program);
  command
    .args(&argv[1..])
    .stdin(Stdio::null())
    .stdout(Stdio::from(log))
    .stderr(Stdio::from(log_stderr));
  if let Some(cwd) = cwd {
    command.current_dir(cwd);
  }
  for (key, value) in envs {
    command.env(key, value);
  }
  for key in unset {
    command.env_remove(key);
  }
  Ok(command.spawn()?)
}

/// Read a log file for a failure diagnostic (empty string if unreadable).
pub fn log_text(path: &Path) -> String {
  fs::read(path).map_or_default(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Shared `main` tail for suite bins.
pub fn finish(outcome: Result<()>) -> ExitCode {
  match outcome {
    Ok(()) => ExitCode::SUCCESS,
    Err(error) => {
      eprintln!("error: {error}");
      ExitCode::FAILURE
    }
  }
}
