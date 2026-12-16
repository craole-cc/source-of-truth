//! Owns the MCP handshake and read-only tool calls for a dedicated public-session transport.
//!
//! This client does not create a trusted launcher, validate an archive generation, or connect to the owner session.
//! Startup errors retain the process owner so callers can observe cleanup before attempting replacement.

use {
  super::{
    public_session_owner::{
      SupervisorCleanupOutcome,
      SupervisorInputs,
    },
    public_session_transport::{
      PublicTransport,
      PublicTransportStartError,
    },
  },
  crate::__internal::prelude::*,
};

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
const CLIENT_NAME: &str = configuration::MCP_CLIENT_ID;
const CLIENT_VERSION: &str = "0.1.0";
const ALLOWED_TOOLS: [&str; 2] = ["bm_search", "bm_read"];

/// MCP client bound to one dedicated public supervisor transport.
///
/// It exposes only Basic Memory search and read calls. It has no owner-session or active-pointer fallback.
pub(super) struct PublicMcpSession {
  transport: PublicTransport,
  next_id: u64,
}

/// Startup failure that preserves ownership until cleanup has been observed.
pub(super) enum PublicMcpSessionStartError {
  Transport(PublicTransportStartError),
  Handshake {
    message: String,
    transport: PublicTransport,
  },
}

impl PublicMcpSessionStartError {
  pub(super) fn message(&self) -> &str {
    match self {
      Self::Transport(error) => error.message(),
      Self::Handshake { message, .. } => message,
    }
  }

  pub(super) fn request_stop(&mut self) {
    match self {
      Self::Transport(error) => error.request_stop(),
      Self::Handshake { transport, .. } => transport.cancel(),
    }
  }

  /// Requests teardown and waits until `deadline`; a timeout leaves this error available for another wait.
  pub(super) fn stop_before(&mut self, deadline: Instant) -> StdResult<SupervisorCleanupOutcome, String> {
    match self {
      Self::Transport(error) => error.stop_before(deadline),
      Self::Handshake { transport, .. } => transport.stop_before(deadline),
    }
  }
}

impl core::fmt::Debug for PublicMcpSessionStartError {
  fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    formatter
      .debug_tuple("PublicMcpSessionStartError")
      .field(&self.message())
      .finish()
  }
}

impl PublicMcpSession {
  /// Starts one dedicated process transport and completes the MCP initialization handshake.
  ///
  /// The handshake requires the requested protocol version, server metadata, and both read-only tools. Any
  /// validation or transport failure returns an error that still owns the child cleanup handle.
  pub(super) fn start(inputs: SupervisorInputs, deadline: Instant) -> StdResult<Self, PublicMcpSessionStartError> {
    let transport = PublicTransport::start(inputs, deadline).map_err(PublicMcpSessionStartError::Transport)?;
    let mut session = Self { transport, next_id: 1 };

    let initialize = session.request(
      "initialize",
      &json!({
        "protocolVersion": MCP_PROTOCOL_VERSION,
        "capabilities": {},
        "clientInfo": {"name": CLIENT_NAME, "version": CLIENT_VERSION}
      }),
      deadline,
    );
    let init_result = match initialize {
      Ok(response) => match response_result(&response, "initialize") {
        Ok(result) => result,
        Err(error) => return Err(session.handshake_error(error)),
      },
      Err(error) => return Err(session.handshake_error(format!("MCP initialize failed: {error}"))),
    };
    if init_result.get("protocolVersion").and_then(Value::as_str) != Some(MCP_PROTOCOL_VERSION) {
      return Err(session.handshake_error("MCP server selected an unsupported protocol version".into()));
    }
    if !init_result.get("capabilities").is_some_and(Value::is_object) {
      return Err(session.handshake_error("MCP initialize result has invalid capabilities".into()));
    }
    if !init_result
      .get("serverInfo")
      .and_then(Value::as_object)
      .is_some_and(|server| {
        server
          .get("name")
          .and_then(Value::as_str)
          .is_some_and(|name| !name.is_empty())
          && server
            .get("version")
            .and_then(Value::as_str)
            .is_some_and(|version| !version.is_empty())
      })
    {
      return Err(session.handshake_error("MCP initialize result has invalid server information".into()));
    }

    if let Err(error) = session
      .transport
      .notify(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}), deadline)
    {
      return Err(session.handshake_error(format!("MCP initialized notification failed: {error}")));
    }

    let tools = match session.request("tools/list", &json!({}), deadline) {
      Ok(response) => match response_result(&response, "tools/list") {
        Ok(result) => result,
        Err(error) => return Err(session.handshake_error(error)),
      },
      Err(error) => return Err(session.handshake_error(format!("MCP tools/list failed: {error}"))),
    };
    let Some(tools) = tools.get("tools").and_then(Value::as_array) else {
      return Err(session.handshake_error("MCP tools/list result does not contain a tool list".into()));
    };
    for approved in ALLOWED_TOOLS {
      if !tools
        .iter()
        .any(|tool| tool.get("name").and_then(Value::as_str) == Some(approved))
      {
        return Err(session.handshake_error(format!("MCP server is missing required tool {approved}")));
      }
    }
    Ok(session)
  }

  /// Calls only `bm_search` or `bm_read` on this owned MCP session.
  pub(super) fn call_tool(&mut self, name: &str, arguments: &Value, deadline: Instant) -> StdResult<Value, String> {
    if !ALLOWED_TOOLS.contains(&name) {
      return Err("public MCP client only permits bm_search and bm_read".into());
    }
    let response = self.request("tools/call", &json!({"name":name,"arguments":arguments}), deadline)?;
    let result = response_result(&response, "tools/call")?;
    if result.get("isError").and_then(Value::as_bool) == Some(true) {
      return Err("public MCP tool returned an error result".into());
    }
    Ok(result)
  }

  pub(super) const fn is_usable(&self) -> bool {
    self.transport.is_open()
  }

  /// Stops the dedicated session and retains ownership when reaping cannot be confirmed.
  pub(super) fn stop_before(&mut self, deadline: Instant) -> StdResult<SupervisorCleanupOutcome, String> {
    self.transport.stop_before(deadline)
  }

  pub(super) fn request_stop(&mut self) {
    self.transport.cancel();
  }

  fn request(&mut self, method: &str, params: &Value, deadline: Instant) -> StdResult<Value, String> {
    let id = self.next_id;
    self.next_id = self.next_id.checked_add(1).ok_or("public MCP request ID exhausted")?;
    self.transport.exchange(
      &json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}),
      deadline,
    )
  }

  fn handshake_error(self, message: String) -> PublicMcpSessionStartError {
    let mut transport = self.transport;
    transport.cancel();
    PublicMcpSessionStartError::Handshake { message, transport }
  }
}

#[cfg(test)]
pub(super) fn synthetic_test_fixture() -> (SupervisorInputs, PathBuf, PathBuf) {
  super::public_session_transport::client_e2e::fixture()
}

fn response_result(response: &Value, method: &str) -> StdResult<Value, String> {
  if let Some(error) = response.get("error") {
    let message = error
      .get("message")
      .and_then(Value::as_str)
      .unwrap_or("invalid error response");
    return Err(format!("MCP {method} returned JSON-RPC error: {message}"));
  }
  response
    .get("result")
    .filter(|result| result.is_object())
    .cloned()
    .ok_or_else(|| format!("MCP {method} returned an invalid result"))
}

#[cfg(test)]
mod tests {
  use super::{
    super::public_session_owner::ReapStatus,
    *,
  };

  fn fixture(helper_body: &str) -> (SupervisorInputs, PathBuf) {
    let base = temp_dir().join(format!(
      "sot-public-client-{}-{}",
      id(),
      SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_nanos()
    ));
    create_dir(&base).expect("create fixture directory");
    let python = split_paths(&configuration::external_os("PATH").expect("PATH"))
      .map(|dir| dir.join("python3"))
      .find_map(|path| path.canonicalize().ok().filter(|path| path.is_file()))
      .expect("find Python");
    let helper = base.join("helper.py");
    let supervisor = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build/public-session-supervisor.py");
    let unshare = base.join("unshare.py");
    let config = base.join("config.json");
    write(&helper, helper_body).expect("write helper");
    write(
      &unshare,
      format!(
        "#!{}\nimport os,sys\ni=sys.argv.index('--')\nos.execv(sys.argv[i+1],sys.argv[i+1:])\n",
        python.display()
      ),
    )
    .expect("write fake unshare");
    write(&config, "{}\n").expect("write config");
    for path in [&helper, &unshare] {
      set_permissions(path, Permissions::from_mode(0o700)).expect("make fixture executable");
    }
    (
      SupervisorInputs {
        supervisor,
        unshare,
        runtime_python: python,
        helper,
        config,
      },
      base,
    )
  }

  fn valid_server() -> &'static str {
    "import json,sys\nfor line in sys.stdin:\n r=json.loads(line)\n if 'id' not in r: continue\n m=r['method']\n result={'protocolVersion':'2024-11-05','capabilities':{'tools':{}},'serverInfo':{'name':'fixture','version':'1'}} if m=='initialize' else {'tools':[{'name':'bm_search'},{'name':'bm_read'}]} if m=='tools/list' else {'content':[{'type':'text','text':'ok'}]}\n print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':result}),flush=True)\n"
  }

  #[test]
  fn handshake_and_read_only_tool_allowlist() {
    let (inputs, base) = fixture(valid_server());
    let mut session = PublicMcpSession::start(inputs, Instant::now() + Duration::from_secs(10)).expect("handshake");
    let result = session
      .call_tool(
        "bm_read",
        &json!({"path":"public/rules/rust/core.md"}),
        Instant::now() + Duration::from_secs(5),
      )
      .expect("read tool call");
    assert_eq!(result["content"][0]["text"], "ok");
    assert!(
      session
        .call_tool("bm_write", &json!({}), Instant::now() + Duration::from_secs(1))
        .is_err()
    );
    let outcome = session
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("stop");
    assert_eq!(outcome.reap_status, ReapStatus::Reaped);
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn failed_startup_reports_error_and_confirms_reaped_workload() {
    let (inputs, base) = fixture("raise SystemExit(3)\n");
    let Err(mut error) = PublicMcpSession::start(inputs, Instant::now() + Duration::from_secs(10)) else {
      panic!("failed helper unexpectedly started");
    };
    let outcome = error
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("observe cleanup after failed startup");
    assert_eq!(outcome.reap_status, ReapStatus::Reaped);
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn failed_handshake_retains_cleanup_handle() {
    let (inputs, base) = fixture(
      "import json,sys\nfor line in sys.stdin:\n r=json.loads(line)\n if 'id' in r: print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':{'protocolVersion':'wrong','capabilities':{},'serverInfo':{'name':'x','version':'1'}}}),flush=True)\n",
    );
    let Err(mut error) = PublicMcpSession::start(inputs, Instant::now() + Duration::from_secs(10)) else {
      panic!("invalid protocol version unexpectedly succeeded");
    };
    assert!(error.message().contains("unsupported protocol version"));
    assert_eq!(
      error
        .stop_before(Instant::now() + Duration::from_secs(10))
        .expect("cleanup")
        .reap_status,
      ReapStatus::Reaped
    );
    remove_dir_all(base).expect("remove fixture");
  }
}
