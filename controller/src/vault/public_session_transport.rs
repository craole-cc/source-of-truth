//! Bounded, unrouted MCP transport over an owned public supervisor.
//!
//! This transport does not bind a generation, authenticate inputs, or establish containment.

use {
  super::public_session_owner::{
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

impl PublicTransport {
  pub(super) fn start(inputs: SupervisorInputs, deadline: Instant) -> StdResult<Self, String> {
    let (owner, pipes) = SupervisorOwner::start(inputs, deadline)?;
    set_nonblocking(&pipes.stdin)?;
    set_nonblocking(&pipes.stdout)?;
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
    let request_id = request
      .get("id")
      .filter(|id| !id.is_null())
      .ok_or("request has no id")?;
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
    let result = if notification.get("id").is_some() {
      Err("notification must not contain an id".into())
    } else {
      self.write_frame(notification, deadline)
    };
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

  fn cancel(&mut self) {
    if let Some(owner) = &self.owner {
      owner.request_stop();
    }
    self.pipes.take();
  }

  /// Waits for cleanup after cancellation. Dropping without this call requests asynchronous cleanup only.
  pub(super) fn stop_before(mut self, deadline: Instant) -> StdResult<String, String> {
    if let Some(owner) = &self.owner {
      owner.request_stop();
    }
    self
      .owner
      .take()
      .ok_or_else(|| "transport is closed".to_owned())?
      .stop_before(deadline)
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
mod tests {
  use super::*;

  fn fixture(source: &str) -> (PublicTransport, PathBuf) {
    let base = temp_dir().join(format!(
      "sot-transport-{}-{}",
      id(),
      SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_nanos()
    ));
    create_dir(&base).expect("create transport fixture");
    let python = split_paths(&env::var_os("PATH").expect("PATH"))
      .map(|dir| dir.join("python3"))
      .find_map(|path| path.canonicalize().ok().filter(|path| path.is_file()))
      .expect("find Python");
    let helper = base.join("helper.py");
    let unshare = base.join("unshare.py");
    let config = base.join("config.json");
    write(&helper, source).expect("write helper");
    write(
      &unshare,
      format!(
        "#!{}\nimport os, sys\ni=sys.argv.index('--')\nos.execv(sys.argv[i+1], sys.argv[i+1:])\n",
        python.display()
      ),
    )
    .expect("write fake unshare");
    write(&config, "{}\n").expect("write config");
    for path in [&helper, &unshare] {
      set_permissions(path, Permissions::from_mode(0o700)).expect("set executable");
    }
    let transport = PublicTransport::start(
      SupervisorInputs {
        supervisor: Path::new(env!("CARGO_MANIFEST_DIR")).join("../build/public-session-supervisor.py"),
        unshare,
        runtime_python: python,
        helper,
        config,
      },
      Instant::now() + Duration::from_secs(10),
    )
    .expect("start supervisor transport");
    (transport, base)
  }

  #[test]
  fn exchanges_matching_response_and_stops() {
    let (mut transport, base) = fixture(
      "import json, sys\nfor line in sys.stdin:\n r=json.loads(line)\n if 'id' not in r: continue\n print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':'ok'}), flush=True)\n",
    );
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
      fixture("import sys,time\nsys.stdin.readline()\nprint('not json', flush=True)\ntime.sleep(30)\n");
    let result = transport.exchange(&json!({"id":1}), Instant::now() + Duration::from_secs(5));
    assert!(result.is_err());
    assert!(transport.pipes.is_none() && transport.owner.is_some());
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("wait for cleanup");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn response_timeout_cancels_transport() {
    let (mut transport, base) = fixture("import sys,time\nsys.stdin.readline()\ntime.sleep(30)\n");
    let result = transport.exchange(&json!({"id":1}), Instant::now() + Duration::from_millis(300));
    assert!(result.is_err());
    assert!(transport.pipes.is_none() && transport.owner.is_some());
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("wait for cleanup");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn oversized_request_fails_before_write() {
    let (mut transport, base) = fixture("import sys,time\ntime.sleep(30)\n");
    let result = transport.exchange(
      &json!({"id":1,"value":"x".repeat(FRAME_LIMIT)}),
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
    let (mut transport, base) = fixture(
      "import json,sys\nfor line in sys.stdin:\n r=json.loads(line)\n print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':'ok'}), flush=True)\n",
    );
    let overhead = serde_json::to_vec(&json!({"jsonrpc":"2.0","id":1,"data":""}))
      .expect("encode")
      .len();
    let request = json!({"jsonrpc":"2.0","id":1,"data":"x".repeat(FRAME_LIMIT - overhead)});
    transport
      .exchange(&request, Instant::now() + Duration::from_secs(30))
      .expect("exact limit accepted");
    let oversized = json!({"jsonrpc":"2.0","id":1,"data":"x".repeat(FRAME_LIMIT - overhead + 1)});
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
    let (mut transport, base) = fixture(
      "import json,os,sys,time\nr=json.loads(sys.stdin.readline())\na={'jsonrpc':'2.0','method':'notifications/progress'}\nb={'jsonrpc':'2.0','id':r['id'],'result':'ok'}\nos.write(1,(json.dumps(a)+'\\n'+json.dumps(b)+'\\n').encode())\ntime.sleep(30)\n",
    );
    let response = transport
      .exchange(&json!({"id":3}), Instant::now() + Duration::from_secs(5))
      .expect("notification and response");
    assert_eq!(response["result"], "ok");
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("stop");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn valid_error_envelope_is_returned() {
    let (mut transport, base) = fixture(
      "import json,sys,time\nsys.stdin.readline()\nprint(json.dumps({'jsonrpc':'2.0','id':1,'error':{'code':-32601,'message':'missing'}}),flush=True)\ntime.sleep(30)\n",
    );
    let response = transport
      .exchange(&json!({"id":1}), Instant::now() + Duration::from_secs(5))
      .expect("valid error envelope");
    assert_eq!(response["error"]["code"], -32601);
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("stop");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn too_many_notifications_cancel_the_transport() {
    let (mut transport, base) = fixture(
      "import json,sys,time\nsys.stdin.readline()\nfor _ in range(33): print(json.dumps({'jsonrpc':'2.0','method':'progress'}),flush=True)\ntime.sleep(30)\n",
    );
    let error = transport
      .exchange(&json!({"id":1}), Instant::now() + Duration::from_secs(5))
      .expect_err("notification limit");
    assert!(error.contains("too many server notifications"));
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("wait for cleanup");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn server_request_is_rejected() {
    let (mut transport, base) = fixture(
      "import json,sys,time\nsys.stdin.readline()\nprint(json.dumps({'jsonrpc':'2.0','id':2,'method':'tools/call'}),flush=True)\ntime.sleep(30)\n",
    );
    assert!(
      transport
        .exchange(&json!({"id":1}), Instant::now() + Duration::from_secs(5))
        .is_err_and(|error| error.contains("server request"))
    );
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("wait for cleanup");
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn partial_response_then_eof_is_rejected() {
    let (mut transport, base) = fixture("import os,sys\nsys.stdin.readline()\nos.write(1,b'{')\n");
    assert!(
      transport
        .exchange(&json!({"id":1}), Instant::now() + Duration::from_secs(5))
        .is_err()
    );
    let _ = transport.stop_before(Instant::now() + Duration::from_secs(10));
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn oversized_response_is_rejected() {
    let (mut transport, base) = fixture("import os,sys\nsys.stdin.readline()\nos.write(1,b'x'*(8*1024*1024+1))\n");
    assert!(
      transport
        .exchange(&json!({"id":1}), Instant::now() + Duration::from_secs(30))
        .is_err()
    );
    let _ = transport.stop_before(Instant::now() + Duration::from_secs(10));
    remove_dir_all(base).expect("remove fixture");
  }

  #[test]
  fn exact_response_limit_is_accepted() {
    let (mut transport, base) = fixture(
      "import json,os,sys,time\nsys.stdin.readline()\nr={'jsonrpc':'2.0','id':1,'result':''}\nsize=len(json.dumps(r,separators=(',',':')).encode())\nr['result']='x'*(8*1024*1024-size)\nos.write(1,json.dumps(r,separators=(',',':')).encode()+b'\\n')\ntime.sleep(30)\n",
    );
    let response = transport
      .exchange(&json!({"id":1}), Instant::now() + Duration::from_secs(30))
      .expect("exact response limit");
    assert!(response["result"].as_str().is_some_and(|value| value.len() > 8_000_000));
    transport
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("stop");
    remove_dir_all(base).expect("remove fixture");
  }
}
