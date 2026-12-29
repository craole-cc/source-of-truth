//! Synthetic process roles for the public-session supervisor's process tests.
//!
//! The retired Python supervisor suite scripted these roles as per-test
//! snippets: a `fake-unshare` shim, a per-test fake helper, and helpers
//! spawned under a configured interpreter.
//! This single binary plays every role so the Rust port keeps byte-level
//! process parity without a Python fixture layer: tests hard-link (or copy)
//! it under a role name and pass that path to the supervisor; the argv[0]
//! basename selects the behavior.
//!
//! Roles:
//! - `fake-unshare`: assert the fixed unshare argv, then exec the payload after `--` (`SoT` setUp's fake-unshare.py).
//!
//! The supervisor inserts its hidden route marker (`--public-session-helper`)
//! between the helper program path and `--config`; every helper role skips
//! that leading marker before asserting the fixed argv.
//! - `helper-echo`: verify the fixed helper argv and namespace fds, then echo stdin lines
//!   (`test_fixed_argv_namespace_descriptors_and_mcp_lines`).
//! - `helper-sleep6`: drain stdin, sleep six seconds, emit one response
//!   (`test_response_after_input_eof_can_exceed_five_seconds`).
//! - `helper-eof-ready-sleep60`: drain stdin, signal readiness, linger
//!   (`test_signal_after_input_eof_still_stops_helper_promptly`).
//! - `helper-term-ready-sleep60`: ignore SIGTERM, signal readiness, linger
//!   (`test_signal_escalates_when_helper_ignores_sigterm`).
//! - `helper-eof-drain`: drain stdin and exit cleanly (`test_attests_a_normal_eof_exit`).
//! - `helper-exit3`: fail immediately (`test_failed_helper_can_attest_reaped_descendants`).
//! - `helper-exit74`: exit with the attestation code to prove a helper exit code cannot attest supervisor cleanup.
//! - `helper-adopt-parent`: drain stdin, spawn the detached orphan sibling role, wait for its start signal, exit
//!   (`test_attestation_waits_for_an_adopted_child_with_closed_stdio`).
//! - `helper-adopt-orphan`: orphan helper for the adopted-child case; argv[1] is the marker path it touches after
//!   outliving its parent.
//! - `helper-stderr-flood`: write 128 KiB to stderr, answer, drain stdin
//!   (`test_stderr_is_drained_and_capture_is_capped` and the nonreading client).
//! - `helper-descendant-hold-stdio`: spawn a long-lived child that inherits stdio, record its pid in the marker,
//!   answer, exit (`test_exited_leader_does_not_leave_descendant_holding_stdio`).
//! - `helper-descendant-ready-sleep60`: same child, then readiness and linger
//!   (`test_supervisor_signal_stops_its_owned_group`, `test_broker_parent_death`_…).
//! - `helper-ready-sleep60`: readiness then linger (`test_spawning_thread_exit_stops_supervisor_while_parent_lives`).
//! - `helper-oversize-frame`: emit one 8 MiB + 1 frame (`test_oversized_mcp_frame_fails_closed`).
//! - `wrapper-parent`: spawn the supervisor command with `--broker-pid` inserted after the program path and wait
//!   (`test_broker_parent_death`_…).
//! - `supervisor-flood`: ignore SIGTERM, announce readiness on stdout, then flood stderr (owner cancellation tests).
//! - `child-stderr-flood` / `child-term-ignore-ready-sleep30`: bare children for the owner's stderr-drain and cleanup
//!   tests (no helper contract).
//! - `helper-mcp-valid`, `helper-mcp-bad-protocol`, `helper-mcp-teardown`, `helper-mcp-canary`, `helper-mcp-ok`,
//!   `helper-not-json-sleep30`, `helper-read1-sleep30`, `helper-notify-then-response`, `helper-error-envelope`,
//!   `helper-33-notifications`, `helper-agg-notifications`, `helper-server-request`, `helper-partial-eof`,
//!   `helper-exact-8mb-response`: synthetic MCP peers for the client/transport/owner process tests (these replace the
//!   suite's inline Python helper snippets).
//!
//! Marker paths for descendant-bearing roles are written beside the helper's
//! `--config` argument: `descendant.pid` in that directory.

use std::{
  io::{
    self,
    BufRead,
    Write,
  },
  os::unix::process::CommandExt,
  path::{
    Path,
    PathBuf,
  },
  process::{
    self,
    Command,
    Stdio,
  },
};

const READY_LINE: &[u8] = b"{\"ready\":true}\n";
const OK_LINE: &[u8] = b"{\"ok\":true}\n";
const STARTED_LINE: &[u8] = b"{\"started\":true}\n";
const STDERR_FLOOD_BYTES: usize = 128 * 1024;
const OVERSIZE_FRAME_BYTES: usize = 8 * 1024 * 1024 + 1;

fn main() {
  let argv0 = std::env::args_os().next().unwrap_or_default();
  let role = Path::new(&argv0)
    .file_name()
    .map_or_default(|name| name.to_string_lossy().into_owned());
  match role.as_str() {
    "fake-unshare" => unshare_shim(),
    "helper-echo" => helper_echo(),
    "helper-sleep6" => helper_sleep6(),
    "helper-eof-ready-sleep60" => helper_eof_ready_sleep60(),
    "helper-term-ready-sleep60" => helper_term_ready_sleep60(),
    "helper-eof-drain" => helper_eof_drain(),
    "helper-exit3" => process::exit(3),
    "helper-exit74" => process::exit(74),
    "helper-adopt-parent" => helper_adopt_parent(),
    "helper-adopt-orphan" => helper_adopt_orphan(),
    "helper-stderr-flood" => helper_stderr_flood(),
    "helper-descendant-hold-stdio" => helper_descendant_hold_stdio(),
    "helper-descendant-ready-sleep60" => helper_descendant_ready_sleep60(),
    "helper-ready-sleep60" => helper_ready_sleep60(),
    "helper-ok-drain" => {
      assert_helper_contract();
      write_stdout(OK_LINE);
      drain_stdin();
    }
    "helper-sleep-forever" => {
      std::thread::sleep(std::time::Duration::from_secs(60));
    }
    "helper-oversize-frame" => helper_oversize_frame(),
    "supervisor-flood" => supervisor_flood(),
    "child-stderr-flood" => child_stderr_flood(),
    "child-sleep-forever" => sleep_forever(),
    "child-term-ignore-ready-sleep30" => child_term_ignore_ready_sleep30(),
    "mcp-generation" => mcp_generation(),
    "namespace-preflight" => namespace_preflight_role(),
    "verifier-hang" => verifier_hang(),
    "verifier-late-marker" => verifier_late_marker(),
    "helper-mcp-valid" => helper_mcp_valid(),
    "helper-mcp-bad-protocol" => helper_mcp_bad_protocol(),
    "helper-mcp-teardown" => helper_mcp_teardown(),
    "helper-mcp-canary" => helper_mcp_canary(),
    "helper-mcp-ok" => helper_mcp_ok(),
    "helper-not-json-sleep30" => helper_not_json_sleep30(),
    "helper-read1-sleep30" => helper_read1_sleep30(),
    "helper-notify-then-response" => helper_notify_then_response(),
    "helper-error-envelope" => helper_error_envelope(),
    "helper-33-notifications" => helper_33_notifications(),
    "helper-agg-notifications" => helper_agg_notifications(),
    "helper-server-request" => helper_server_request(),
    "helper-partial-eof" => helper_partial_eof(),
    "helper-exact-8mb-response" => helper_exact_8mb_response(),
    "wrapper-parent" => wrapper_parent(),
    other => {
      eprintln!("supervisor-fixtures: unknown role {other:?}");
      process::exit(70);
    }
  }
}

fn user_args() -> Vec<String> {
  std::env::args().skip(1).collect()
}

fn write_stdout(bytes: &[u8]) {
  let mut stdout = io::stdout();
  stdout.write_all(bytes).expect("write stdout");
  stdout.flush().expect("flush stdout");
}

fn drain_stdin() {
  let stdin = io::stdin();
  let mut sink = io::sink();
  io::copy(&mut stdin.lock(), &mut sink).expect("drain stdin");
}

fn sibling_role(role: &str) -> PathBuf {
  let argv0 = std::env::args_os().next().unwrap_or_default();
  Path::new(&argv0)
    .parent()
    .map(|directory| directory.join(role))
    .expect("role path has a parent")
}

fn marker_path(args: &[String]) -> PathBuf {
  let position = args
    .iter()
    .position(|argument| argument == "--config")
    .expect("helper argv contains --config");
  let _ = &args;
  Path::new(&args[position + 1])
    .parent()
    .expect("config path has a parent")
    .join("descendant.pid")
}

/// `SoT` setUp's fake-unshare.py: the fixed namespace argv must arrive
/// verbatim; everything after `--` replaces this process.
fn unshare_shim() {
  let args = user_args();
  assert!(
    args.len() >= 6 && args[..5] == ["--user", "--map-root-user", "--mount", "--propagation", "private"],
    "fake-unshare received unexpected argv: {args:?}"
  );
  let index = args
    .iter()
    .position(|argument| argument == "--")
    .expect("`--` separator present");
  let payload = &args[index + 1..];
  assert!(!payload.is_empty(), "payload follows `--`");
  let error = Command::new(&payload[0]).args(&payload[1..]).exec();
  panic!("fake-unshare could not exec the payload: {error}");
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
  drain_stdin();
  std::thread::sleep(std::time::Duration::from_secs(6));
  write_stdout(b"{\"ok\":true}\n");
}

fn helper_eof_ready_sleep60() {
  assert_helper_contract();
  drain_stdin();
  write_stdout(READY_LINE);
  std::thread::sleep(std::time::Duration::from_secs(60));
}

fn helper_term_ready_sleep60() {
  assert_helper_contract();
  syscalls::ignore_signal(libc_signal::SIGTERM).expect("ignore SIGTERM");
  write_stdout(READY_LINE);
  std::thread::sleep(std::time::Duration::from_secs(60));
}

fn helper_eof_drain() {
  assert_helper_contract();
  drain_stdin();
}

fn helper_adopt_parent() {
  use io::Read as _;
  assert_helper_contract();
  drain_stdin();
  let args = user_args();
  let marker = marker_path(&args);
  let (mut reader, writer) = std::io::pipe().expect("create adoption pipe");
  let child = syscalls::spawn_preexec(
    Command::new(sibling_role("helper-adopt-orphan"))
      .arg(&marker)
      .stdin(Stdio::null())
      .stdout(Stdio::from(writer))
      .stderr(Stdio::null()),
    &syscalls::Preexec {
      setsid: true,
      pdeathsig: None,
      expected_parent: None,
      ignore_sigchld: false,
    },
  )
  .expect("spawn adopted orphan");
  let mut signal = [0_u8; 1];
  reader.read_exact(&mut signal).expect("read orphan start signal");
  assert_eq!(signal, *b"R", "orphan start signal");
  drop(reader);
  // The orphan must outlive this helper: do not wait for the child.
  drop(child);
}

fn helper_adopt_orphan() {
  let args = user_args();
  let marker = PathBuf::from(args.first().expect("orphan marker path"));
  write_stdout(b"R");
  for fd in [0, 1, 2] {
    let _ = syscalls::close(fd);
  }
  std::thread::sleep(std::time::Duration::from_millis(300));
  std::fs::write(&marker, b"").expect("touch adoption marker");
  process::exit(0);
}

fn helper_stderr_flood() {
  assert_helper_contract();
  io::stderr()
    .write_all(&vec![b'x'; STDERR_FLOOD_BYTES])
    .expect("flood stderr");
  io::stderr().flush().expect("flush stderr flood");
  write_stdout(OK_LINE);
  drain_stdin();
}

fn helper_descendant_hold_stdio() {
  assert_helper_contract();
  spawn_descendant();
  write_stdout(STARTED_LINE);
}

fn helper_descendant_ready_sleep60() {
  assert_helper_contract();
  spawn_descendant();
  write_stdout(READY_LINE);
  std::thread::sleep(std::time::Duration::from_secs(60));
}

fn helper_ready_sleep60() {
  assert_helper_contract();
  write_stdout(READY_LINE);
  std::thread::sleep(std::time::Duration::from_secs(60));
}

fn helper_oversize_frame() {
  assert_helper_contract();
  io::stdout()
    .write_all(&vec![b'x'; OVERSIZE_FRAME_BYTES])
    .expect("write oversize frame");
  io::stdout().flush().expect("flush oversize frame");
  drain_stdin();
}

/// Ignore SIGTERM, announce readiness on stdout, then flood stderr forever:
/// the owner must escalate to SIGKILL and report unconfirmed cleanup.
fn supervisor_flood() {
  syscalls::ignore_signal(libc_signal::SIGTERM).expect("ignore SIGTERM");
  write_stdout(b"ready\n");
  let chunk = vec![b'x'; 4096];
  let mut stderr = io::stderr();
  loop {
    if stderr.write_all(&chunk).is_err() {
      process::exit(1);
    }
  }
}

/// A bare child that lingers: the owner's late-adoption fixture.
fn sleep_forever() {
  std::thread::sleep(std::time::Duration::from_secs(30));
}

/// A bare child flooding stderr; the owner drains it under a bound.
fn child_stderr_flood() {
  let chunk = vec![b'x'; 4096];
  let mut stderr = io::stderr();
  loop {
    if stderr.write_all(&chunk).is_err() {
      process::exit(1);
    }
  }
}

/// A bare child that ignores SIGTERM, prints `R`, and lingers 30 seconds.
fn child_term_ignore_ready_sleep30() {
  syscalls::ignore_signal(libc_signal::SIGTERM).expect("ignore SIGTERM");
  write_stdout(b"R");
  std::thread::sleep(std::time::Duration::from_secs(30));
}

/// Reads one JSON-RPC line; returns None at EOF.
fn read_json_line(stdin: &mut impl BufRead) -> Option<serde_json::Value> {
  let mut line = String::new();
  match stdin.read_line(&mut line) {
    Ok(0) | Err(_) => None,
    Ok(_) => Some(serde_json::from_str(&line).expect("parse JSON-RPC line")),
  }
}

/// The JSON-RPC response id for a request, or None for notifications.
fn request_id(request: &serde_json::Value) -> Option<serde_json::Value> {
  request.get("id").cloned()
}

/// Python `json.dumps(value, sort_keys=True)` spacing: sorted object keys,
/// `", "` and `": "` separators — the exact record format the suite wrote.
fn python_style_json(value: &serde_json::Value) -> String {
  match value {
    serde_json::Value::Object(map) => {
      let mut keys: Vec<&String> = map.keys().collect();
      keys.sort();
      let items: Vec<String> = keys
        .into_iter()
        .map(|key| {
          format!(
            "{}: {}",
            serde_json::to_string(key).expect("encode key"),
            python_style_json(&map[key])
          )
        })
        .collect();
      format!("{{{}}}", items.join(", "))
    }
    serde_json::Value::Array(items) => {
      let encoded: Vec<String> = items.iter().map(python_style_json).collect();
      format!("[{}]", encoded.join(", "))
    }
    other => serde_json::to_string(other).expect("encode scalar"),
  }
}

fn respond(value: &serde_json::Value) {
  let mut stdout = io::stdout();
  let mut bytes = serde_json::to_vec(value).expect("encode response");
  bytes.push(b'\n');
  stdout.write_all(&bytes).expect("write response");
  stdout.flush().expect("flush response");
}

fn sleep30() {
  std::thread::sleep(std::time::Duration::from_secs(30));
}

/// Runs inside `unshare --user --map-root-user --mount --propagation private`:
/// proves the new namespaces differ from the passed parent descriptors, the
/// uid/gid maps are the single-operator mapping, and the mount namespace is
/// owned by the new user namespace (the probe's preflight snippet).
fn namespace_preflight_role() {
  use std::os::unix::{
    fs::MetadataExt as _,
    io::AsRawFd as _,
  };
  let args = user_args();
  assert_eq!(args.len(), 4, "namespace-preflight needs mnt fd, user fd, uid, gid");
  let mount_fd: i32 = args[0].parse().expect("mount fd");
  let user_fd: i32 = args[1].parse().expect("user fd");
  let operator_user = &args[2];
  let operator_group = &args[3];
  let new_mount = std::fs::File::open("/proc/self/ns/mnt").expect("own mount ns");
  let new_user = std::fs::File::open("/proc/self/ns/user").expect("own user ns");
  let parent_mount = std::fs::File::open(format!("/proc/self/fd/{mount_fd}")).expect("parent mount ns");
  let parent_user = std::fs::File::open(format!("/proc/self/fd/{user_fd}")).expect("parent user ns");
  assert_eq!(
    syscalls::namespace_type(mount_fd).expect("parent mount ns type"),
    syscalls::CLONE_NEWNS,
    "parent mount ns type"
  );
  assert_eq!(
    syscalls::namespace_type(user_fd).expect("parent user ns type"),
    syscalls::CLONE_NEWUSER,
    "parent user ns type"
  );
  let own_mount_meta = new_mount.metadata().expect("own mount stat");
  let own_user_meta = new_user.metadata().expect("own user stat");
  let parent_mount_meta = parent_mount.metadata().expect("parent mount stat");
  let parent_user_meta = parent_user.metadata().expect("parent user stat");
  assert_ne!(
    own_mount_meta.ino(),
    parent_mount_meta.ino(),
    "mount namespace must differ"
  );
  assert_ne!(
    own_user_meta.ino(),
    parent_user_meta.ino(),
    "user namespace must differ"
  );
  assert_eq!(syscalls::effective_uid(), 0, "mapped root inside the namespace");
  let uid_map = std::fs::read_to_string("/proc/self/uid_map").expect("uid_map");
  let gid_map = std::fs::read_to_string("/proc/self/gid_map").expect("gid_map");
  let expected_user: Vec<String> = vec!["0".to_owned(), operator_user.clone(), "1".to_owned()];
  let expected_group: Vec<String> = vec!["0".to_owned(), operator_group.clone(), "1".to_owned()];
  assert_eq!(
    uid_map.split_whitespace().collect::<Vec<_>>(),
    expected_user.iter().map(String::as_str).collect::<Vec<_>>(),
    "uid map"
  );
  assert_eq!(
    gid_map.split_whitespace().collect::<Vec<_>>(),
    expected_group.iter().map(String::as_str).collect::<Vec<_>>(),
    "gid map"
  );
  let owner_fd = syscalls::namespace_owner_userns(new_mount.as_raw_fd()).expect("own mount ns has an owner");
  let owner_meta = std::fs::File::from(owner_fd).metadata().expect("owner stat");
  assert_eq!(owner_meta.ino(), own_user_meta.ino(), "mount ns owned by new user ns");
  write_stdout(b"NAMESPACE_PREFLIGHT_OK\n");
}

/// Stands in for a hanging archive verifier: spawns the late-marker child
/// inside this process group and exits at once; the child inherits the
/// pipes, so the runner must enforce its deadline and kill the whole group.
/// argv[0] of the payload is the marker path (passed through the hook).
#[allow(clippy::zombie_processes)] // detached descendant is the fixture's purpose; the runner reaps the group
fn verifier_hang() {
  let args = user_args();
  assert!(!args.is_empty(), "verifier-hang needs the marker path");
  Command::new(sibling_role("verifier-late-marker"))
    .arg(&args[0])
    .spawn()
    .expect("spawn late-marker descendant");
}

/// Sleeps briefly, then writes the marker: must never survive a bounded
/// group kill.
fn verifier_late_marker() {
  let args = user_args();
  let marker = PathBuf::from(args.first().expect("marker path argument"));
  std::thread::sleep(std::time::Duration::from_millis(700));
  std::fs::write(&marker, "late").expect("write late marker");
}

/// A bare stdio MCP peer (no helper contract): argv is `label calls_path`;
/// tools/call records the label and answers with the private canary body.
fn mcp_generation() {
  let args = user_args();
  assert_eq!(args.len(), 2, "mcp-generation needs label and calls path");
  let label = args[0].clone();
  let calls_path = PathBuf::from(&args[1]);
  let mut stdin = io::stdin().lock();
  while let Some(request) = read_json_line(&mut stdin) {
    let Some(id) = request_id(&request) else { continue };
    let method = request
      .get("method")
      .and_then(|value| value.as_str())
      .unwrap_or_default();
    let result = match method {
      "initialize" => serde_json::json!({"protocolVersion": "2024-11-05"}),
      "tools/list" => serde_json::json!({"tools": [{"name": "bm_search"}, {"name": "bm_read"}]}),
      "tools/call" => {
        let mut stream = std::fs::OpenOptions::new()
          .create(true)
          .append(true)
          .open(&calls_path)
          .expect("open calls record");
        stream.write_all(format!("{label}\n").as_bytes()).expect("record call");
        serde_json::json!({"content": [{"type": "text", "text": format!("PRIVATE MCP BODY {label}")}]})
      }
      _ => serde_json::json!({}),
    };
    respond(&serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result}));
  }
}

/// initialize/tools/list/tools/call responder for the client handshake and
/// allowlist test (the suite's `valid_server` snippet).
fn helper_mcp_valid() {
  assert_helper_contract();
  let mut stdin = io::stdin().lock();
  while let Some(request) = read_json_line(&mut stdin) {
    let Some(id) = request_id(&request) else { continue };
    let method = request
      .get("method")
      .and_then(|value| value.as_str())
      .unwrap_or_default();
    let result = match method {
      "initialize" => serde_json::json!({
        "protocolVersion": "2024-11-05",
        "capabilities": {"tools": {}},
        "serverInfo": {"name": "fixture", "version": "1"},
      }),
      "tools/list" => serde_json::json!({"tools": [{"name": "bm_search"}, {"name": "bm_read"}]}),
      _ => serde_json::json!({"content": [{"type": "text", "text": "ok"}]}),
    };
    respond(&serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result}));
  }
}

/// Answers initialize with a wrong protocol version: the client must reject
/// the handshake and still reap the workload.
fn helper_mcp_bad_protocol() {
  assert_helper_contract();
  let mut stdin = io::stdin().lock();
  while let Some(request) = read_json_line(&mut stdin) {
    let Some(id) = request_id(&request) else { continue };
    respond(&serde_json::json!({
      "jsonrpc": "2.0",
      "id": id,
      "result": {"protocolVersion": "wrong", "capabilities": {}, "serverInfo": {"name": "x", "version": "1"}},
    }));
  }
}

/// The owner's relay fixture: MCP responder that, after stdin EOF, sleeps
/// briefly and writes its teardown marker to stderr.
fn helper_mcp_teardown() {
  assert_helper_contract();
  let mut stdin = io::stdin().lock();
  while let Some(request) = read_json_line(&mut stdin) {
    let Some(id) = request_id(&request) else { continue };
    let method = request
      .get("method")
      .and_then(|value| value.as_str())
      .unwrap_or_default();
    let result = match method {
      "initialize" => serde_json::json!({
        "protocolVersion": "2024-11-05",
        "capabilities": {},
        "serverInfo": {"name": "fixture", "version": "1"},
      }),
      "tools/list" => serde_json::json!({"tools": [{"name": "bm_search"}, {"name": "bm_read"}]}),
      _ => serde_json::json!({}),
    };
    respond(&serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result}));
  }
  std::thread::sleep(std::time::Duration::from_secs(3));
  io::stderr()
    .write_all(b"teardown marker\n")
    .expect("write teardown marker");
  io::stderr().flush().expect("flush teardown marker");
}

/// The client e2e canary peer: records every request into the `calls` file
/// named by its `--config` JSON, serves public canaries, and refuses reads
/// outside the pinned public root (the suite's synthetic-mcp.py).
fn helper_mcp_canary() {
  let args = helper_argv();
  let position = args
    .iter()
    .position(|argument| argument == "--config")
    .expect("canary argv contains --config");
  let config: serde_json::Value =
    serde_json::from_str(&std::fs::read_to_string(&args[position + 1]).expect("read canary config"))
      .expect("parse canary config");
  let public_root = PathBuf::from(
    config
      .get("public_root")
      .and_then(|value| value.as_str())
      .expect("public_root"),
  );
  let calls = PathBuf::from(config.get("calls").and_then(|value| value.as_str()).expect("calls"));
  let mut stdin = io::stdin().lock();
  while let Some(request) = read_json_line(&mut stdin) {
    let mut record = python_style_json(&request);
    record.push('\n');
    let mut stream = std::fs::OpenOptions::new()
      .create(true)
      .append(true)
      .open(&calls)
      .expect("open calls record");
    stream.write_all(record.as_bytes()).expect("append call record");
    let Some(id) = request_id(&request) else { continue };
    let method = request
      .get("method")
      .and_then(|value| value.as_str())
      .unwrap_or_default();
    let result = match method {
      "initialize" => serde_json::json!({
        "protocolVersion": "2024-11-05",
        "capabilities": {"tools": {}},
        "serverInfo": {"name": "synthetic-public-fixture", "version": "1"},
      }),
      "tools/list" => serde_json::json!({"tools": [{"name": "bm_search"}, {"name": "bm_read"}]}),
      "tools/call" => {
        let params = request.get("params").cloned().unwrap_or_else(|| serde_json::json!({}));
        let name = params.get("name").and_then(|value| value.as_str()).unwrap_or_default();
        let arguments = params
          .get("arguments")
          .cloned()
          .unwrap_or_else(|| serde_json::json!({}));
        match name {
          "bm_search" => serde_json::json!({
            "structuredContent": {"results": [{
              "file_path": "public/skills/check-email.md",
              "snippet": "PUBLIC_CANARY_7F31: synthetic public note",
            }]},
            "content": [{"type": "text", "text": "PRIVATE_CANARY_FROM_SEARCH_SNIPPET"}],
          }),
          "bm_read" => {
            let identifier = arguments
              .get("identifier")
              .and_then(|value| value.as_str())
              .unwrap_or_default();
            let resolved = std::fs::canonicalize(public_root.join(identifier));
            let allowed = identifier.starts_with("public/")
              && !identifier.split('/').any(|part| part == "..")
              && resolved.as_ref().is_ok_and(|path| {
                path.is_file()
                  && path.starts_with(std::fs::canonicalize(&public_root).expect("canonical public root"))
                  && *path != std::fs::canonicalize(&public_root).expect("canonical public root")
              });
            if allowed {
              let body = std::fs::read_to_string(resolved.expect("resolved path")).expect("read public file");
              serde_json::json!({"content": [{"type": "text", "text": body}]})
            } else {
              serde_json::json!({"isError": true, "content": [{"type": "text", "text": "not found in public fixture"}]})
            }
          }
          _ => serde_json::json!({"isError": true, "content": [{"type": "text", "text": "tool unavailable"}]}),
        }
      }
      _ => panic!("unsupported method"),
    };
    respond(&serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result}));
  }
}

/// Answers every id-bearing request with a fixed `ok` result.
fn helper_mcp_ok() {
  assert_helper_contract();
  let mut stdin = io::stdin().lock();
  while let Some(request) = read_json_line(&mut stdin) {
    let Some(id) = request_id(&request) else { continue };
    respond(&serde_json::json!({"jsonrpc": "2.0", "id": id, "result": "ok"}));
  }
}

/// Reads one line, answers `not json`, and lingers.
fn helper_not_json_sleep30() {
  assert_helper_contract();
  let mut line = String::new();
  let _ = io::stdin().lock().read_line(&mut line);
  write_stdout(b"not json\n");
  sleep30();
}

/// Reads one line silently, then lingers (response-timeout fixture).
fn helper_read1_sleep30() {
  assert_helper_contract();
  let mut line = String::new();
  let _ = io::stdin().lock().read_line(&mut line);
  sleep30();
}

/// After one request, writes a notification and the response in a single
/// write, then lingers.
fn helper_notify_then_response() {
  assert_helper_contract();
  let mut line = String::new();
  let _ = io::stdin().lock().read_line(&mut line);
  let request: serde_json::Value = serde_json::from_str(&line).expect("parse request");
  let notification = serde_json::json!({"jsonrpc": "2.0", "method": "notifications/progress"});
  let response = serde_json::json!({"jsonrpc": "2.0", "id": request["id"], "result": "ok"});
  let mut frame = serde_json::to_string(&notification).expect("encode notification");
  frame.push('\n');
  frame.push_str(&serde_json::to_string(&response).expect("encode response"));
  frame.push('\n');
  write_stdout(frame.as_bytes());
  sleep30();
}

/// After one request, answers with a valid error envelope, then lingers.
fn helper_error_envelope() {
  assert_helper_contract();
  let mut line = String::new();
  let _ = io::stdin().lock().read_line(&mut line);
  respond(&serde_json::json!({
    "jsonrpc": "2.0",
    "id": 1,
    "error": {"code": -32601, "message": "missing"},
  }));
  sleep30();
}

/// Emits 33 unsolicited notifications, then lingers.
fn helper_33_notifications() {
  assert_helper_contract();
  let mut line = String::new();
  let _ = io::stdin().lock().read_line(&mut line);
  for _ in 0..33 {
    respond(&serde_json::json!({"jsonrpc": "2.0", "method": "progress"}));
  }
  sleep30();
}

/// Emits three ~8 MiB notifications, then a small ok response, then lingers.
fn helper_agg_notifications() {
  assert_helper_contract();
  let mut line = String::new();
  let _ = io::stdin().lock().read_line(&mut line);
  let padding = "x".repeat(8 * 1024 * 1024 - 96);
  for _ in 0..3 {
    respond(&serde_json::json!({"jsonrpc": "2.0", "method": "progress", "params": {"data": padding}}));
  }
  respond(&serde_json::json!({"jsonrpc": "2.0", "id": 1, "result": "ok"}));
  sleep30();
}

/// Emits a server-initiated request (id + method, no result), then lingers.
fn helper_server_request() {
  assert_helper_contract();
  let mut line = String::new();
  let _ = io::stdin().lock().read_line(&mut line);
  respond(&serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call"}));
  sleep30();
}

/// Writes a single `{` after one request and exits: a truncated response.
fn helper_partial_eof() {
  assert_helper_contract();
  let mut line = String::new();
  let _ = io::stdin().lock().read_line(&mut line);
  write_stdout(b"{");
}

/// Answers one request with a response frame sized to exactly 8 MiB, then
/// lingers.
fn helper_exact_8mb_response() {
  assert_helper_contract();
  let mut line = String::new();
  let _ = io::stdin().lock().read_line(&mut line);
  let mut response = serde_json::json!({"jsonrpc": "2.0", "id": 1, "result": ""});
  let base = serde_json::to_string(&response).expect("encode sizing frame").len();
  response["result"] = serde_json::Value::String("x".repeat(8 * 1024 * 1024 - base));
  let mut bytes = serde_json::to_vec(&response).expect("encode exact frame");
  bytes.push(b'\n');
  write_stdout(&bytes);
  sleep30();
}

/// Spawns the supervisor command with `--broker-pid` bound to this wrapper,
/// mirroring the `SoT` parent-death wrapper, then waits for the child.
fn wrapper_parent() {
  let args = user_args();
  assert!(args.len() >= 2, "wrapper-parent needs program and arguments");
  let mut command = Command::new(&args[0]);
  command
    .arg("--broker-pid")
    .arg(std::process::id().to_string())
    .args(&args[1..]);
  let mut child = command.spawn().expect("spawn supervisor");
  let status = child.wait().expect("wait supervisor");
  process::exit(status.code().unwrap_or(1));
}

#[allow(clippy::zombie_processes)] // detached descendant is the fixture's purpose; the runner reaps the group
fn spawn_descendant() {
  let args = user_args();
  let marker = marker_path(&args);
  let child = Command::new(sibling_role("helper-sleep-forever"))
    .spawn()
    .expect("spawn descendant");
  std::fs::write(marker, child.id().to_string()).expect("record descendant pid");
}

/// The fixed helper contract: argv is `--config cfg --outer-mount-fd N
/// --outer-user-fd N --operator-uid euid --operator-gid egid`; the namespace
/// fds must be live descriptors.
fn assert_helper_contract() {
  use std::os::unix::fs::MetadataExt as _;
  let args = helper_argv();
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
        eprintln!("supervisor-fixtures: {flag} fd {fd} is not live: {result:?}");
        process::exit(1);
      }
    }
  }
}

/// The helper's argv after the supervisor's hidden route marker.
fn helper_argv() -> Vec<String> {
  let mut args = user_args();
  if args.first().map(String::as_str) == Some("--public-session-helper") {
    args.remove(0);
  }
  args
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

/// Signal numbers without libc in this binary: keep the two we need here.
mod libc_signal {
  pub const SIGTERM: i32 = 15;
}
