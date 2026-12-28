//! End-to-end check for the relay behind generated MCP launchers.
//!
//! The presence of this integration test makes cargo build the `mcp-relay` bin
//! before any test runs; the launcher-executing unit tests resolve it from there.

use std::{
  ffi::OsString,
  fs,
  io::Write,
  os::unix::{
    fs::PermissionsExt,
    net::UnixListener,
  },
  process::{
    Command,
    Stdio,
  },
};

#[test]
fn the_installed_launcher_relays_requests_end_to_end() {
  let directory = std::env::temp_dir().join(format!("mcp relay bin e2e {}", std::process::id()));
  let _ = fs::remove_dir_all(&directory);
  fs::create_dir_all(&directory).expect("create fixture");
  let socket = directory.join("broker.sock");
  let listener = UnixListener::bind(&socket).expect("bind fixture socket");

  // The launcher body the engine installs: interpreter shebang, raw socket path.
  let mut body = OsString::from("#!");
  body.push(env!("CARGO_BIN_EXE_mcp-relay"));
  body.push(" --mcp-relay\n");
  body.push(&socket);
  let launcher = directory.join("mcp-client");
  fs::write(&launcher, body.as_encoded_bytes()).expect("write launcher");
  fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700)).expect("make launcher executable");

  let server = std::thread::spawn(move || {
    let (mut stream, _) = listener.accept().expect("accept relay");
    let mut request = Vec::new();
    std::io::Read::read_to_end(&mut stream, &mut request).expect("read request");
    stream
      .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n")
      .expect("write reply");
    request
  });

  // Executed exactly like verify_client does: the launcher file, no arguments.
  let mut child = Command::new(&launcher)
    .env(configuration::env_key("TOKEN"), "v1.fixture.e2e")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .expect("start installed launcher");
  child
    .stdin
    .take()
    .expect("launcher stdin")
    .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n")
    .expect("write request");
  let output = child.wait_with_output().expect("wait for launcher");
  let request = server.join().expect("fixture server");
  assert!(
    output.status.success(),
    "launcher exits cleanly: {}",
    String::from_utf8_lossy(&output.stderr)
  );
  assert_eq!(output.stdout, b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n");
  let text = String::from_utf8(request).expect("request utf-8");
  assert!(
    text.contains("\"authorization\":\"Bearer v1.fixture.e2e\""),
    "request: {text}"
  );
}
