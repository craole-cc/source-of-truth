//! Stdio relay behind the generated MCP launcher every installed client executes.
//!
//! The launcher is a shebang file delegating to this relay with `--mcp-relay`; its
//! body carries the broker socket path as raw bytes so arbitrary Unix path bytes
//! survive. The relay forwards newline-framed JSON-RPC requests from stdin to the
//! broker socket and streams replies to stdout, exactly like the Python launcher it
//! replaces: frames above `MAX_REQUEST_BYTES` stop the relay, frames that are not
//! JSON objects with an `id` are skipped, the installer credential becomes a bearer
//! authorization on every request, and connection failures retry until the
//! per-frame reply deadline (default 600 seconds).

use crate::__internal::prelude::*;
use {
  super::broker::MAX_REQUEST_BYTES,
  serde_json::{Value, from_slice, to_vec},
  std::{
    ffi::OsString,
    fs,
    io::{BufRead, Read, Write},
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
  },
};

/// Chunk size for reading one reply off the broker socket.
const REPLY_CHUNK_BYTES: usize = 65536;

/// Pause between connection attempts while the reply deadline allows.
const RETRY_PAUSE: Duration = Duration::from_millis(200);

/// The installed launcher body: interpreter shebang, then the socket path as raw bytes.
pub(crate) fn launcher_bytes(interpreter: &Path, socket: &Path) -> StdResult<Vec<u8>, String> {
  let interpreter = interpreter.as_os_str().as_encoded_bytes();
  if interpreter
    .iter()
    .any(|byte| matches!(*byte, b'\n' | b'\r' | b'\t' | b' '))
  {
    return Err("the relay interpreter path contains whitespace".to_owned());
  }
  let mut bytes = Vec::with_capacity(interpreter.len() + socket.as_os_str().len() + 32);
  bytes.extend_from_slice(b"#!");
  bytes.extend_from_slice(interpreter);
  bytes.extend_from_slice(b" --mcp-relay\n");
  bytes.extend_from_slice(socket.as_os_str().as_encoded_bytes());
  Ok(bytes)
}

/// The broker socket path an installed launcher file binds to.
pub(crate) fn launcher_socket(launcher: &Path) -> StdResult<PathBuf, String> {
  let bytes = fs::read(launcher).map_err(|error| format!("read the MCP launcher: {error}"))?;
  let split = bytes
    .iter()
    .position(|byte| *byte == b'\n')
    .ok_or_else(|| "the MCP launcher is truncated".to_owned())?;
  Ok(PathBuf::from(OsString::from_vec(bytes[split + 1..].to_vec())))
}

/// The executable the generated launcher shebang delegates to: the running app binary.
#[cfg(not(test))]
pub(crate) fn relay_interpreter() -> StdResult<PathBuf, String> {
  std::env::current_exe().map_err(|error| format!("resolve the app executable: {error}"))
}

/// In the engine test profile the harness binary cannot serve the relay; delegate to
/// the `mcp-relay` bin cargo builds alongside the tests instead.
#[cfg(test)]
pub(crate) fn relay_interpreter() -> StdResult<PathBuf, String> {
  if let Some(path) = option_env!("CARGO_BIN_EXE_mcp-relay") {
    return Ok(PathBuf::from(path));
  }
  let executable =
    std::env::current_exe().map_err(|error| format!("resolve the test executable: {error}"))?;
  let found = executable
    .ancestors()
    .map(|directory| directory.join("mcp-relay"))
    .find(|candidate| candidate.is_file());
  found.ok_or_else(|| format!("the mcp-relay bin is missing near {}", executable.display()))
}

/// The bytes to forward for one stdin frame: JSON objects carrying an `id` only,
/// re-encoded with the bearer credential when the installer provided one.
fn framed_request(frame: &[u8], token: Option<&str>) -> StdResult<Option<Vec<u8>>, String> {
  let Ok(Value::Object(mut request)) = from_slice::<Value>(frame) else {
    return Ok(None);
  };
  if !request.contains_key("id") {
    return Ok(None);
  }
  let Some(token) = token else {
    return Ok(Some(frame.to_vec()));
  };
  request.insert(
    "authorization".to_owned(),
    Value::String(format!("Bearer {token}")),
  );
  let mut encoded =
    to_vec(&Value::Object(request)).map_err(|error| format!("encode the MCP request: {error}"))?;
  if encoded.len() + 1 > MAX_REQUEST_BYTES {
    return Err("MCP request exceeded the maximum size".to_owned());
  }
  encoded.push(b'\n');
  Ok(Some(encoded))
}

/// One request/reply round trip over the broker socket.
fn exchange(socket: &Path, request: &[u8]) -> StdResult<Vec<u8>, String> {
  let mut stream =
    std::os::unix::net::UnixStream::connect(socket).map_err(|error| error.to_string())?;
  stream.write_all(request).map_err(|error| error.to_string())?;
  stream
    .shutdown(std::net::Shutdown::Write)
    .map_err(|error| error.to_string())?;
  let mut reply = Vec::new();
  let mut chunk = [0u8; REPLY_CHUNK_BYTES];
  loop {
    let read = stream.read(&mut chunk).map_err(|error| error.to_string())?;
    if read == 0 {
      break;
    }
    reply.extend_from_slice(&chunk[..read]);
    if reply.ends_with(b"\n") {
      break;
    }
  }
  if reply.is_empty() {
    return Err("the MCP broker closed before replying".to_owned());
  }
  Ok(reply)
}

/// Relay stdin frames to the broker socket and stream replies to stdout.
///
/// Returns `Err(message)` when the relay must exit with the message on stderr.
pub(crate) fn run(
  socket: &Path,
  token: Option<&str>,
  timeout: f64,
  input: &mut impl BufRead,
  output: &mut impl Write,
) -> StdResult<(), String> {
  loop {
    let mut frame = Vec::new();
    input
      .by_ref()
      .take(MAX_REQUEST_BYTES as u64 + 1)
      .read_until(b'\n', &mut frame)
      .map_err(|error| format!("read the MCP request: {error}"))?;
    if frame.is_empty() {
      return Ok(());
    }
    if frame.len() > MAX_REQUEST_BYTES {
      return Err("MCP request exceeded the maximum size".to_owned());
    }
    let Some(request) = framed_request(&frame, token)? else {
      continue;
    };
    // The reply deadline starts per frame, matching the retired launcher.
    let frame_started = Instant::now();
    loop {
      match exchange(socket, &request) {
        Ok(reply) => {
          output
            .write_all(&reply)
            .map_err(|error| format!("write the MCP reply: {error}"))?;
          output
            .flush()
            .map_err(|error| format!("write the MCP reply: {error}"))?;
          break;
        }
        Err(failure) => {
          if frame_started.elapsed().as_secs_f64() >= timeout {
            return Err(format!("MCP broker unavailable: {failure}"));
          }
          thread::sleep(RETRY_PAUSE);
        }
      }
    }
  }
}

/// Run the relay for one installed launcher file: read its socket binding, the
/// installer credential and the reply deadline from the environment, then relay.
pub fn mcp_relay_main(launcher: &Path) -> i32 {
  let socket = match launcher_socket(launcher) {
    Ok(socket) => socket,
    Err(error) => {
      eprintln!("{error}");
      return 1;
    }
  };
  let token = match std::env::var_os(configuration::env_key("TOKEN")) {
    None => None,
    Some(value) => match value.into_string() {
      Ok(value) => Some(value),
      Err(_) => {
        eprintln!("MCP token must be valid UTF-8");
        return 1;
      }
    },
  };
  let timeout = match std::env::var(configuration::env_key("MCP_CONNECT_TIMEOUT")) {
    Ok(value) => match value.parse::<f64>() {
      Ok(value) => value,
      Err(_) => {
        eprintln!("MCP timeout must be a number");
        return 1;
      }
    },
    Err(_) => 600.0,
  };
  let stdin = std::io::stdin();
  let stdout = std::io::stdout();
  let mut input = stdin.lock();
  let mut output = stdout.lock();
  match run(&socket, token.as_deref(), timeout, &mut input, &mut output) {
    Ok(()) => 0,
    Err(message) => {
      eprintln!("{message}");
      1
    }
  }
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    std::{
      io::Cursor,
      os::unix::net::UnixListener,
      sync::mpsc,
    },
  };

  fn fixture(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let counter = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // AF_UNIX socket paths stop at 107 bytes and the fixtures bind
    // "<directory>/broker.sock"; keep names readable while they fit.
    let mut directory = std::env::temp_dir().join(format!("mcp relay {name} {}", std::process::id()));
    if directory.join("broker.sock").as_os_str().len() >= 108 {
      directory = std::env::temp_dir().join(format!("mcp-relay-{}-{counter}", std::process::id()));
    }
    if directory.join("broker.sock").as_os_str().len() >= 108 {
      directory = PathBuf::from("/tmp").join(format!("mcp-relay-{}-{counter}", std::process::id()));
    }
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("create relay fixture");
    directory
  }

  #[test]
  fn launcher_files_carry_raw_socket_paths() {
    let base = fixture("launcher bytes");
    let socket = PathBuf::from(OsString::from_vec(b"socket-\xff".to_vec()));
    let bytes = launcher_bytes(Path::new("/app/cli"), &socket).expect("launcher bytes");
    let mut expected = b"#!/app/cli --mcp-relay\n".to_vec();
    expected.extend_from_slice(socket.as_os_str().as_encoded_bytes());
    assert_eq!(bytes, expected);
    let launcher = base.join("mcp-client");
    fs::write(&launcher, &bytes).expect("write launcher");
    assert_eq!(
      launcher_socket(&launcher).expect("launcher socket"),
      socket,
      "raw socket bytes round-trip"
    );
    let truncated = base.join("truncated");
    fs::write(&truncated, b"#!/app/cli --mcp-relay").expect("write truncated launcher");
    let failure = launcher_socket(&truncated).expect_err("truncated launcher");
    assert_eq!(failure, "the MCP launcher is truncated");
  }

  #[test]
  fn the_bearer_token_replaces_any_client_authorization() {
    let frame = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"authorization\":\"evil\"}\n";
    let framed = framed_request(frame, Some("v1.token"))
      .expect("frame encodes")
      .expect("frame kept");
    let text = String::from_utf8(framed).expect("request utf-8");
    assert!(
      text.contains("\"authorization\":\"Bearer v1.token\""),
      "request: {text}"
    );
    assert!(!text.contains("evil"), "request: {text}");
  }

  #[test]
  fn relay_round_trips_frames_with_the_bearer_token() {
    let base = fixture("round trip");
    let socket = base.join("broker.sock");
    let listener = UnixListener::bind(&socket).expect("bind fixture socket");
    let (seen_send, seen) = mpsc::channel();
    let server = std::thread::spawn(move || {
      let (mut stream, _) = listener.accept().expect("accept relay");
      let mut request = Vec::new();
      stream.read_to_end(&mut request).expect("read request");
      seen_send.send(request).expect("record request");
      stream
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n")
        .expect("write reply");
    });
    let mut input = Cursor::new(
      b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n".to_vec(),
    );
    let mut output = Vec::new();
    run(
      &socket,
      Some("v1.fixture.opaque"),
      600.0,
      &mut input,
      &mut output,
    )
    .expect("relay run");
    server.join().expect("fixture server");
    let request = seen.recv().expect("recorded request");
    let text = String::from_utf8(request).expect("request utf-8");
    assert!(
      text.contains("\"authorization\":\"Bearer v1.fixture.opaque\""),
      "request: {text}"
    );
    assert_eq!(output, b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n");
  }

  #[test]
  fn malformed_and_notification_frames_are_skipped() {
    let base = fixture("skipped frames");
    let socket = base.join("broker.sock");
    let listener = UnixListener::bind(&socket).expect("bind fixture socket");
    let (seen_send, seen) = mpsc::channel();
    let server = std::thread::spawn(move || {
      let (mut stream, _) = listener.accept().expect("accept relay");
      let mut request = Vec::new();
      stream.read_to_end(&mut request).expect("read request");
      seen_send.send(request).expect("record request");
      stream
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{}}\n")
        .expect("write reply");
    });
    let mut input = Cursor::new(
      b"nonsense\n{\"jsonrpc\":\"2.0\",\"method\":\"note\"}\n{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n"
        .to_vec(),
    );
    let mut output = Vec::new();
    run(&socket, None, 600.0, &mut input, &mut output).expect("relay run");
    server.join().expect("fixture server");
    let request = seen.recv().expect("recorded request");
    let text = String::from_utf8(request).expect("request utf-8");
    assert!(
      text.contains("\"id\":7") && !text.contains("note") && !text.contains("nonsense"),
      "request: {text}"
    );
  }

  #[test]
  fn oversized_frames_stop_the_relay_with_the_size_diagnostic() {
    let base = fixture("oversized");
    let socket = base.join("broker.sock");
    let mut input = Cursor::new(vec![b'x'; MAX_REQUEST_BYTES + 1]);
    let mut output = Vec::new();
    let failure = run(&socket, None, 600.0, &mut input, &mut output).expect_err("oversized frame");
    assert_eq!(failure, "MCP request exceeded the maximum size");
  }

  #[test]
  fn a_refused_socket_fails_once_the_deadline_passes() {
    let base = fixture("deadline");
    let socket = base.join("missing.sock");
    let mut input = Cursor::new(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n".to_vec());
    let mut output = Vec::new();
    let failure = run(&socket, None, 0.0, &mut input, &mut output).expect_err("refused socket");
    assert!(
      failure.starts_with("MCP broker unavailable: "),
      "failure: {failure}"
    );
  }

  #[test]
  fn partial_replies_are_forwarded_as_read() {
    let base = fixture("partial reply");
    let socket = base.join("broker.sock");
    let listener = UnixListener::bind(&socket).expect("bind fixture socket");
    let server = std::thread::spawn(move || {
      let (mut stream, _) = listener.accept().expect("accept relay");
      let mut request = Vec::new();
      stream.read_to_end(&mut request).expect("read request");
      stream.write_all(b"partial").expect("write partial reply");
    });
    let mut input = Cursor::new(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n".to_vec());
    let mut output = Vec::new();
    run(&socket, None, 600.0, &mut input, &mut output).expect("relay run");
    server.join().expect("fixture server");
    assert_eq!(output, b"partial");
  }
}
