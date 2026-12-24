//! Bounded, unrouted MCP transport over an owned public supervisor.
//!
//! This transport does not bind a generation, authenticate inputs, or establish containment.

use {
  super::public_session_owner::{
    ReapStatus,
    SupervisorCleanupOutcome,
    SupervisorInputs,
    SupervisorOwner,
    SupervisorPipes,
  },
  crate::__internal::prelude::*,
};

const FRAME_LIMIT: usize = 8 * 1024 * 1024;
const EXCHANGE_LIMIT: usize = 2 * FRAME_LIMIT;
const NOTIFICATION_LIMIT: usize = 32;

#[derive(Default)]
struct BoundedFrame(Vec<u8>);

impl IOWrite for BoundedFrame {
  fn write(&mut self, bytes: &[u8]) -> IOResult<usize> {
    if bytes.len() > FRAME_LIMIT.saturating_sub(self.0.len()) {
      return Err(IOError::new(ErrorKind::InvalidData, "request frame exceeds 8 MiB"));
    }
    self.0.extend_from_slice(bytes);
    Ok(bytes.len())
  }

  fn flush(&mut self) -> IOResult<()> {
    Ok(())
  }
}

pub(super) struct PublicTransport {
  owner: Option<SupervisorOwner>,
  pipes: Option<SupervisorPipes>,
  pending: Vec<u8>,
}

/// Startup error that retains ownership so callers can await teardown before replacement.
pub(super) struct PublicTransportStartError {
  message: String,
  owner: SupervisorOwner,
}

impl PublicTransportStartError {
  pub(super) fn message(&self) -> &str {
    &self.message
  }

  pub(super) fn request_stop(&self) {
    self.owner.request_stop();
  }

  /// Waits for cleanup; if the deadline expires, keep this error alive and retry before replacement.
  pub(super) fn stop_before(&mut self, deadline: Instant) -> StdResult<SupervisorCleanupOutcome, String> {
    self.owner.stop_before(deadline)
  }
}

impl core::fmt::Debug for PublicTransportStartError {
  fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    formatter
      .debug_tuple("PublicTransportStartError")
      .field(&self.message)
      .finish()
  }
}

impl PublicTransport {
  pub(super) const fn is_open(&self) -> bool {
    self.pipes.is_some()
  }

  pub(super) fn start(inputs: SupervisorInputs, deadline: Instant) -> StdResult<Self, PublicTransportStartError> {
    let started = SupervisorOwner::start(inputs, deadline);
    let owner = started.owner;
    let pipes = match started.result {
      Ok(pipes) => pipes,
      Err(message) => {
        owner.request_stop();
        return Err(PublicTransportStartError { message, owner });
      }
    };
    if let Err(message) = set_nonblocking(&pipes.stdin).and_then(|()| set_nonblocking(&pipes.stdout)) {
      drop(pipes);
      owner.request_stop();
      return Err(PublicTransportStartError { message, owner });
    }
    Ok(Self {
      owner: Some(owner),
      pipes: Some(pipes),
      pending: Vec::new(),
    })
  }

  /// Exchanges one request and matching response before a single absolute deadline.
  /// Valid JSON-RPC error envelopes are returned to the caller as responses.
  pub(super) fn exchange(&mut self, request: &Value, deadline: Instant) -> StdResult<Value, String> {
    let result = self.exchange_inner(request, deadline);
    if result.is_err() {
      self.cancel();
    }
    result
  }

  fn exchange_inner(&mut self, request: &Value, deadline: Instant) -> StdResult<Value, String> {
    validate_message(request, true)?;
    let request_id = request.get("id").expect("validated request id");
    self.write_frame(request, deadline)?;
    let pipes = self.pipes.as_mut().ok_or("transport is closed")?;
    let mut total_bytes = 0usize;
    let mut notifications = 0usize;
    let mut inspected = 0usize;
    loop {
      if Instant::now() >= deadline {
        return Err("response timed out".into());
      }
      if let Some(offset) = self.pending[inspected..].iter().position(|byte| *byte == b'\n') {
        let end = inspected + offset;
        if end > FRAME_LIMIT {
          return Err("response frame exceeds 8 MiB".into());
        }
        let frame: Vec<u8> = self.pending.drain(..=end).collect();
        inspected = 0;
        total_bytes = total_bytes.saturating_add(frame.len());
        if total_bytes > EXCHANGE_LIMIT {
          return Err("response exchange exceeds byte limit".into());
        }
        let response: Value =
          serde_json::from_slice(&frame).map_err(|error| format!("invalid response JSON: {error}"))?;
        if response.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
          return Err("invalid JSON-RPC version".into());
        }
        if response.get("method").is_some() {
          if response.get("id").is_some()
            || response.get("method").and_then(Value::as_str).is_none()
            || response.get("result").is_some()
            || response.get("error").is_some()
          {
            return Err("unsupported server request".into());
          }
          notifications += 1;
          if notifications > NOTIFICATION_LIMIT {
            return Err("too many server notifications".into());
          }
          continue;
        }
        if response.get("id") != Some(request_id) {
          return Err("response id does not match request".into());
        }
        let result = response.get("result");
        let error = response.get("error");
        if result.is_some() == error.is_some() {
          return Err("invalid JSON-RPC response envelope".into());
        }
        if let Some(error) = error
          && (!error.is_object()
            || !error.get("code").is_some_and(Value::is_i64)
            || error.get("message").and_then(Value::as_str).is_none())
        {
          return Err("invalid JSON-RPC error object".into());
        }
        if Instant::now() >= deadline {
          return Err("response timed out".into());
        }
        return Ok(response);
      }
      if self.pending.len() > FRAME_LIMIT {
        return Err("response frame exceeds 8 MiB".into());
      }
      inspected = self.pending.len();
      let mut buffer = [0; 8192];
      match pipes.stdout.read(&mut buffer) {
        Ok(0) => return Err("response pipe closed".into()),
        Ok(count) => self.pending.extend_from_slice(&buffer[..count]),
        Err(error) if error.kind() == ErrorKind::WouldBlock => wait_fd(&pipes.stdout, PollFlags::IN, deadline)?,
        Err(error) if error.kind() == ErrorKind::Interrupted => {}
        Err(error) => return Err(format!("response pipe failed: {error}")),
      }
    }
  }

  pub(super) fn notify(&mut self, notification: &Value, deadline: Instant) -> StdResult<(), String> {
    let result = validate_message(notification, false).and_then(|()| self.write_frame(notification, deadline));
    if result.is_err() {
      self.cancel();
    }
    result
  }

  fn write_frame(&mut self, request: &Value, deadline: Instant) -> StdResult<(), String> {
    let mut frame = BoundedFrame::default();
    serde_json::to_writer(&mut frame, request).map_err(|error| format!("encode request: {error}"))?;
    let mut bytes = frame.0;
    bytes.push(b'\n');
    let pipes = self.pipes.as_mut().ok_or("transport is closed")?;
    let mut offset = 0;
    while offset < bytes.len() {
      if Instant::now() >= deadline {
        return Err("request write timed out".into());
      }
      match write_fd(&pipes.stdin, &bytes[offset..]) {
        Ok(0) => return Err("request pipe accepted zero bytes".into()),
        Ok(count) => offset += count,
        Err(Errno::AGAIN) => wait_fd(&pipes.stdin, PollFlags::OUT, deadline)?,
        Err(Errno::INTR) => {}
        Err(error) => return Err(format!("request pipe failed: {error}")),
      }
    }
    if Instant::now() >= deadline {
      return Err("request write timed out".into());
    }
    Ok(())
  }

  pub(super) fn cancel(&mut self) {
    self.pipes.take();
    if let Some(owner) = &self.owner {
      owner.request_stop();
    }
  }

  /// Waits for cleanup after cancellation. Dropping without this call requests asynchronous cleanup only.
  pub(super) fn stop_before(&mut self, deadline: Instant) -> StdResult<SupervisorCleanupOutcome, String> {
    self.cancel();
    let result = self
      .owner
      .as_mut()
      .ok_or_else(|| "transport is closed".to_owned())?
      .stop_before(deadline);
    if result
      .as_ref()
      .is_ok_and(|outcome| outcome.reap_status != ReapStatus::Unconfirmed)
    {
      self.owner.take();
    }
    result
  }
}

fn validate_message(message: &Value, request: bool) -> StdResult<(), String> {
  let object = message
    .as_object()
    .ok_or_else(|| "JSON-RPC message must be an object".to_owned())?;
  if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
    return Err("JSON-RPC message must have version 2.0".into());
  }
  if object.get("method").and_then(Value::as_str).is_none() {
    return Err("JSON-RPC message must have a string method".into());
  }
  if object.contains_key("result") || object.contains_key("error") {
    return Err("outbound JSON-RPC message must not contain result or error".into());
  }
  if let Some(params) = object.get("params")
    && !params.is_object()
    && !params.is_array()
  {
    return Err("JSON-RPC params must be an object or array".into());
  }
  match (request, object.get("id")) {
    (true, Some(id)) if id.is_string() || id.is_number() => Ok(()),
    (true, _) => Err("JSON-RPC request id must be a string or number".into()),
    (false, None) => Ok(()),
    (false, Some(_)) => Err("JSON-RPC notification must not contain an id".into()),
  }
}

fn set_nonblocking(fd: &impl AsFd) -> StdResult<(), String> {
  let flags = fcntl_getfl(fd).map_err(|error| format!("inspect transport pipe: {error}"))?;
  fcntl_setfl(fd, flags | OFlags::NONBLOCK).map_err(|error| format!("configure transport pipe: {error}"))?;
  Ok(())
}

fn wait_fd(fd: &impl AsFd, flags: PollFlags, deadline: Instant) -> StdResult<(), String> {
  let remaining = deadline.saturating_duration_since(Instant::now());
  if remaining.is_zero() {
    return Err("transport deadline elapsed".into());
  }
  let timeout = Timespec::try_from(remaining).map_err(|error| format!("invalid transport deadline: {error}"))?;
  let mut descriptors = [PollFd::new(fd, flags)];
  match poll(&mut descriptors, Some(&timeout)) {
    Ok(0) => Err("transport deadline elapsed".into()),
    Ok(_) | Err(Errno::INTR) => Ok(()),
    Err(error) => Err(format!("transport poll failed: {error}")),
  }
}

#[cfg(test)]
#[path = "public_session_client_e2e.rs"]
pub(super) mod client_e2e;

#[cfg(test)]
mod tests {
  use super::*;

  fn fixture(role: &str) -> (PublicTransport, PathBuf) {
    let base = temp_dir().join(format!(
      "transport-{}-{}",
      id(),
      SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_nanos()
    ));
    create_dir(&base).expect("create transport fixture");
    let fixtures = crate::vault::process_entry::locate_sibling_bin("sot-supervisor-fixtures")
      .expect("locate fixtures bin");
    let install = |name: &str| {
      let target = base.join(name);
      std::fs::hard_link(&fixtures, &target)
        .or_else(|_| std::fs::copy(&fixtures, &target).map(|_| ()))
        .expect("install fixture role");
      target
    };
    let helper = install(role);
    let unshare = install("fake-unshare");
    let supervisor =
      crate::vault::process_entry::locate_sibling_bin("public-session-supervisor")
        .expect("locate supervisor bin");
    let config = base.join("config.json");
    write(&config, "{}\n").expect("write config");
    let transport = PublicTransport::start(
      SupervisorInputs {
        supervisor,
        supervisor_prefix: Vec::new(),
        unshare,
        helper,
        config,
      },
      Instant::now() + Duration::from_secs(10),
    )
    .expect("start supervisor transport");
    (transport, base)
  }

  #[test]
  fn startup_error_retains_owner_for_cleanup_wait() {
    let base = temp_dir().join(format!("transport-start-{}", id()));
    create_dir(&base).expect("create transport fixture");
    let missing = base.join("missing-supervisor");
    let start = PublicTransport::start(
      SupervisorInputs {
        supervisor: missing,
        supervisor_prefix: Vec::new(),
        unshare: base.join("unshare"),
        helper: base.join("helper"),
        config: base.join("config.json"),
      },
      Instant::now() + Duration::from_secs(5),
    );
    let Err(mut error) = start else {
      panic!("missing supervisor path unexpectedly started");
    };
    assert!(error.message().contains("spawn failed"));
    let outcome = error
      .stop_before(Instant::now() + Duration::from_secs(5))
      .expect("observe startup cleanup");
    assert_eq!(outcome.reap_status, ReapStatus::NoChild);
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn exchanges_matching_response_and_stops() {
    let (mut transport, base) = fixture("helper-mcp-ok");
    let result = transport
      .exchange(
        &json!({"jsonrpc":"2.0","id":7,"method":"ping"}),
        Instant::now() + Duration::from_secs(5),
      )
      .expect("exchange");
    assert_eq!(result["result"], "ok");
    transport
      .notify(
        &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        Instant::now() + Duration::from_secs(5),
      )
      .expect("notify");
    let second = transport
      .exchange(
        &json!({"jsonrpc":"2.0","id":8,"method":"tools/list"}),
        Instant::now() + Duration::from_secs(5),
      )
      .expect("second exchange");
    assert_eq!(second["id"], 8);
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("stop");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn invalid_response_cancels_transport() {
    let (mut transport, base) =
      fixture("helper-not-json-sleep30");
    let result = transport.exchange(
      &json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
      Instant::now() + Duration::from_secs(5),
    );
    assert!(result.is_err());
    assert!(transport.pipes.is_none() && transport.owner.is_some());
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("wait for cleanup");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn invalid_outbound_request_envelopes_are_rejected() {
    for (request, expected) in [
      (json!({"id":1,"method":"ping"}), "version 2.0"),
      (
        json!({"jsonrpc":"2.0","id":null,"method":"ping"}),
        "id must be a string or number",
      ),
      (json!({"jsonrpc":"2.0","id":1,"method":7}), "string method"),
      (
        json!({"jsonrpc":"2.0","id":1,"method":"ping","params":"bad"}),
        "params must be an object or array",
      ),
      (
        json!({"jsonrpc":"2.0","id":1,"method":"ping","result":true}),
        "must not contain result or error",
      ),
    ] {
      let (mut transport, base) = fixture("helper-sleep-forever");
      let error = transport
        .exchange(&request, Instant::now() + Duration::from_secs(5))
        .expect_err("invalid request envelope");
      assert!(error.contains(expected), "{error}");
      let _ = transport.stop_before(Instant::now() + Duration::from_secs(10));
      remove_dir_all(base).expect("remove fixture");
    }
  }

  #[test]
  fn invalid_outbound_notification_envelopes_are_rejected() {
    for (notification, expected) in [
      (json!({"method":"progress"}), "version 2.0"),
      (json!({"jsonrpc":"2.0","method":7}), "string method"),
      (
        json!({"jsonrpc":"2.0","method":"progress","id":1}),
        "must not contain an id",
      ),
      (
        json!({"jsonrpc":"2.0","method":"progress","params":false}),
        "params must be an object or array",
      ),
    ] {
      let (mut transport, base) = fixture("helper-sleep-forever");
      let error = transport
        .notify(&notification, Instant::now() + Duration::from_secs(5))
        .expect_err("invalid notification envelope");
      assert!(error.contains(expected), "{error}");
      let _ = transport.stop_before(Instant::now() + Duration::from_secs(10));
      remove_dir_all(base).expect("remove fixture");
    }
  }

  #[test]
  fn response_timeout_cancels_transport() {
    let (mut transport, base) = fixture("helper-read1-sleep30");
    let result = transport.exchange(
      &json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
      Instant::now() + Duration::from_millis(300),
    );
    assert!(result.is_err());
    assert!(transport.pipes.is_none() && transport.owner.is_some());
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("wait for cleanup");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn oversized_request_fails_before_write() {
    let (mut transport, base) = fixture("helper-sleep-forever");
    let result = transport.exchange(
      &json!({"jsonrpc":"2.0","id":1,"method":"ping","value":"x".repeat(FRAME_LIMIT)}),
      Instant::now() + Duration::from_secs(5),
    );
    assert!(result.is_err_and(|error| error.contains("request frame")));
    assert!(transport.pipes.is_none() && transport.owner.is_some());
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("wait for cleanup");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn exact_request_limit_and_one_byte_over() {
    let (mut transport, base) = fixture("helper-mcp-ok");
    let overhead = serde_json::to_vec(&json!({"jsonrpc":"2.0","id":1,"method":"ping","params":{"data":""}}))
      .expect("encode")
      .len();
    let request = json!({"jsonrpc":"2.0","id":1,"method":"ping","params":{"data":"x".repeat(FRAME_LIMIT - overhead)}});
    transport
      .exchange(&request, Instant::now() + Duration::from_secs(30))
      .expect("exact limit accepted");
    let oversized =
      json!({"jsonrpc":"2.0","id":1,"method":"ping","params":{"data":"x".repeat(FRAME_LIMIT - overhead + 1)}});
    assert!(
      transport
        .exchange(&oversized, Instant::now() + Duration::from_secs(10))
        .is_err()
    );
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("wait for cleanup");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn notification_then_response_in_one_write() {
    let (mut transport, base) = fixture("helper-notify-then-response");
    let response = transport
      .exchange(
        &json!({"jsonrpc":"2.0","id":3,"method":"ping"}),
        Instant::now() + Duration::from_secs(5),
      )
      .expect("notification and response");
    assert_eq!(response["result"], "ok");
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("stop");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn valid_error_envelope_is_returned() {
    let (mut transport, base) = fixture("helper-error-envelope");
    let response = transport
      .exchange(
        &json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
        Instant::now() + Duration::from_secs(5),
      )
      .expect("valid error envelope");
    assert_eq!(response["error"]["code"], -32601);
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("stop");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn too_many_notifications_cancel_the_transport() {
    let (mut transport, base) = fixture("helper-33-notifications");
    let error = transport
      .exchange(
        &json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
        Instant::now() + Duration::from_secs(5),
      )
      .expect_err("notification limit");
    assert!(error.contains("too many server notifications"));
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("wait for cleanup");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn aggregate_notification_bytes_cancel_the_transport() {
    let (mut transport, base) = fixture("helper-agg-notifications");
    let error = transport
      .exchange(
        &json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
        Instant::now() + Duration::from_secs(30),
      )
      .expect_err("aggregate notification byte limit");
    assert!(error.contains("response exchange exceeds byte limit"), "{error}");
    let _ = transport.stop_before(Instant::now() + Duration::from_secs(10));
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn blocked_request_write_obeys_deadline() {
    let (mut transport, base) = fixture("helper-sleep-forever");
    let result = transport.exchange(
      &json!({"jsonrpc":"2.0","id":1,"method":"ping","params":{"data":"x".repeat(2 * 1024 * 1024)}}),
      Instant::now() + Duration::from_millis(300),
    );
    assert!(
      matches!(&result, Err(error) if error.contains("request write timed out") || error.contains("transport deadline elapsed")),
      "{result:?}"
    );
    let _ = transport.stop_before(Instant::now() + Duration::from_secs(10));
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn server_request_is_rejected() {
    let (mut transport, base) = fixture("helper-server-request");
    assert!(
      transport
        .exchange(
          &json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
          Instant::now() + Duration::from_secs(5)
        )
        .is_err_and(|error| error.contains("server request"))
    );
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("wait for cleanup");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn partial_response_then_eof_is_rejected() {
    let (mut transport, base) = fixture("helper-partial-eof");
    assert!(
      transport
        .exchange(
          &json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
          Instant::now() + Duration::from_secs(5)
        )
        .is_err()
    );
    let _ = transport.stop_before(Instant::now() + Duration::from_secs(10));
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn oversized_response_is_rejected() {
    let (mut transport, base) = fixture("helper-oversize-frame");
    assert!(
      transport
        .exchange(
          &json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
          Instant::now() + Duration::from_secs(30)
        )
        .is_err()
    );
    let _ = transport.stop_before(Instant::now() + Duration::from_secs(10));
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn exact_response_limit_is_accepted() {
    let (mut transport, base) = fixture("helper-exact-8mb-response");
    let response = transport
      .exchange(
        &json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
        Instant::now() + Duration::from_secs(30),
      )
      .expect("exact response limit");
    assert!(response["result"].as_str().is_some_and(|value| value.len() > 8_000_000));
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("stop");
    remove_dir_all(base).expect("remove fixture");
  }
}
