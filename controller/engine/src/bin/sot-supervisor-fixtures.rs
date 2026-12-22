//! Synthetic process roles for the public-session supervisor's process tests.
//!
//! The SoT suite scripts these roles as per-test Python snippets
//! (`tests/test_public_session_supervisor.py`): a `fake-unshare` shim, a
//! per-test `fake-helper.py`, and helpers spawned under `runtime_python`.
//! This single binary plays every role so the Rust port keeps byte-level
//! process parity without a Python fixture layer: tests hard-link (or copy)
//! it under a role name and pass that path to the supervisor; the argv[0]
//! basename selects the behavior.
//!
//! Roles:
//! - `fake-unshare`: assert the fixed unshare argv, then exec the payload
//!   after `--` (SoT setUp's fake-unshare.py).
//! - `fake-python`: mimic `<runtime-python> <helper> …` by exec'ing the
//!   helper path with argv[0] = helper path.
//! - `helper-echo`: verify the fixed helper argv and namespace fds, then
//!   echo stdin lines to stdout (test_fixed_argv_namespace_descriptors_…).
//! - `helper-sleep6`: drain stdin, sleep six seconds, emit one response
//!   (test_response_after_input_eof_can_exceed_five_seconds).

use std::{
  io::{self, BufRead, Write},
  os::unix::process::CommandExt,
  path::Path,
  process::{
    self,
    Command,
  },
};

fn main() {
  let argv0 = std::env::args_os().next().unwrap_or_default();
  let role = Path::new(&argv0)
    .file_name()
    .map(|name| name.to_string_lossy().into_owned())
    .unwrap_or_default();
  match role.as_str() {
    "fake-unshare" => unshare_shim(),
    "fake-python" => python_shim(),
    "helper-echo" => helper_echo(),
    "helper-sleep6" => helper_sleep6(),
    other => {
      eprintln!("sot-supervisor-fixtures: unknown role {other:?}");
      process::exit(70);
    }
  }
}

fn user_args() -> Vec<String> {
  std::env::args().skip(1).collect()
}

/// SoT setUp's fake-unshare.py: the fixed namespace argv must arrive
/// verbatim; everything after `--` replaces this process.
fn unshare_shim() {
  let args = user_args();
  assert!(
    args.len() >= 6 && args[..5] == ["--user", "--map-root-user", "--mount", "--propagation", "private"],
    "fake-unshare received unexpected argv: {args:?}"
  );
  let index = args.iter().position(|argument| argument == "--").expect("`--` separator present");
  let payload = &args[index + 1..];
  assert!(!payload.is_empty(), "payload follows `--`");
  let error = Command::new(&payload[0]).args(&payload[1..]).exec();
  panic!("fake-unshare could not exec the payload: {error}");
}

/// Python receives `helper --config …`; it runs the helper with argv[0] =
/// helper path and argv[1:] unchanged. Exec'ing the helper binary directly
/// reproduces that argv exactly.
fn python_shim() {
  let args = user_args();
  assert!(!args.is_empty(), "fake-python received no helper path");
  let error = Command::new(&args[0]).args(&args[1..]).exec();
  panic!("fake-python could not exec the helper: {error}");
}

/// The fixed helper contract: argv is `--config cfg --outer-mount-fd N
/// --outer-user-fd N --operator-uid euid --operator-gid egid`; the namespace
/// fds must be live descriptors; then echo stdin lines.
fn helper_echo() {
  assert_helper_contract();
  let stdin = io::stdin();
  let mut stdout = io::stdout();
  for line in stdin.lock().lines() {
    let line = line.expect("read stdin line");
    stdout.write_all(line.as_bytes()).expect("echo line");
    stdout.write_all(b"\n").expect("echo newline");
    stdout.flush().expect("flush echo");
  }
}
/// Drain stdin first (input EOF), then answer well after the five-second
/// silence window: the supervisor must keep serving until the response.
fn helper_sleep6() {
  assert_helper_contract();
  {
    let stdin = io::stdin();
    let mut sink = io::sink();
    io::copy(&mut stdin.lock(), &mut sink).expect("drain stdin");
  }
  std::thread::sleep(std::time::Duration::from_secs(6));
  let mut stdout = io::stdout();
  stdout.write_all(b"{\"ok\":true}\n").expect("write response");
  stdout.flush().expect("flush response");
}

fn assert_helper_contract() {
  use std::os::unix::fs::MetadataExt as _;
  let args = user_args();
  assert_eq!(
    args.first().map(String::as_str),
    Some("--config"),
    "helper argv must start with --config: {args:?}"
  );
  for flag in ["--outer-mount-fd", "--outer-user-fd"] {
    let fd = helper_fd(&args, flag);
    match std::fs::metadata(format!("/proc/self/fd/{fd}")) {
      Ok(metadata) if metadata.mode() != 0 => {}
      result => {
        eprintln!("sot-supervisor-fixtures: {flag} fd {fd} is not live: {result:?}");
        process::exit(1);
      }
    }
  }
}

fn helper_fd(args: &[String], flag: &str) -> i32 {
  let position = args
    .iter()
    .position(|argument| argument == flag)
    .unwrap_or_else(|| panic!("helper argv contains {flag}: {args:?}"));
  args[position + 1]
    .parse()
    .unwrap_or_else(|_| panic!("helper {flag} value is numeric: {args:?}"))
}
