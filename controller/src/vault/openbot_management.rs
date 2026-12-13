//! Prepare and identify the Source of Truth entry in `OpenBot`'s MCP configuration.

use {
  crate::__internal::prelude::*,
  serde_json::{
    Value,
    json,
  },
  std::{
    net::{
      IpAddr,
      SocketAddr,
    },
    time::Duration,
  },
};

const NAME: &str = "Source of Truth";

struct Management {
  address: SocketAddr,
  token: String,
  client: HttpClient,
}

impl Management {
  fn from_environment() -> StdResult<Self, String> {
    let address = std::env::var("SOT_OPENBOT_TEAM_ADDRESS")
      .map_err(|error| err_ctx("OpenBot management is not configured.", error))?
      .parse::<SocketAddr>()
      .map_err(|error| {
        err_ctx(
          "OpenBot management address must be a loopback IP address and port.",
          error,
        )
      })?;
    if !matches!(address.ip(), IpAddr::V4(ip) if ip.is_loopback())
      && !matches!(address.ip(), IpAddr::V6(ip) if ip.is_loopback())
    {
      return Err("OpenBot management must use a loopback address.".into());
    }
    let token_path = std::env::var_os("SOT_OPENBOT_TEAM_TOKEN_FILE")
      .ok_or_else(|| "OpenBot management authentication is not configured.".to_owned())?;
    let token = read_token(Path::new(&token_path))?;
    let client = HttpClient::builder()
      .no_proxy()
      .redirect(RedirectPolicy::none())
      .timeout(Duration::from_secs(10))
      .build()
      .map_err(|error| err_ctx("Could not initialize the OpenBot management client.", error))?;
    let management = Self { address, token, client };
    management.check_compatibility()?;
    Ok(management)
  }

  fn check_compatibility(&self) -> StdResult<(), String> {
    let response = self
      .client
      .get(format!("http://{}/v1/compatibility", self.address))
      .send()
      .map_err(|error| err_ctx("Could not reach OpenBot compatibility information.", error))?;
    if !response.status().is_success() {
      return Err("OpenBot compatibility information is unavailable.".into());
    }
    let info: Value = response
      .json()
      .map_err(|error| err_ctx("OpenBot returned invalid compatibility information.", error))?;
    if info
      .pointer("/protocol/minimum")
      .and_then(Value::as_u64)
      .is_none_or(|minimum| minimum > 9)
      || info
        .pointer("/protocol/maximum")
        .and_then(Value::as_u64)
        .is_none_or(|maximum| maximum < 9)
      || !info
        .get("capabilities")
        .and_then(Value::as_array)
        .is_some_and(|values| values.iter().any(|value| value.as_str() == Some("mcp-servers-v1")))
    {
      return Err("OpenBot does not support the required management protocol.".into());
    }
    Ok(())
  }

  fn request(&self, path: &str, body: Option<Value>) -> StdResult<Value, String> {
    let url = format!("http://{}{}", self.address, path);
    let request = match body {
      Some(body) => self.client.post(url).json(&body),
      None => self.client.get(url),
    };
    let response = request
      .bearer_auth(&self.token)
      .header("OpenBot-Protocol-Version", "9")
      .header("OpenBot-App-Version", env!("CARGO_PKG_VERSION"))
      .header("OpenBot-Capabilities", "mcp-servers-v1")
      .send()
      .map_err(|error| err_ctx("Could not reach OpenBot management.", error))?;
    if !response.status().is_success() {
      return Err(format!(
        "OpenBot management returned HTTP {}.",
        response.status().as_u16()
      ));
    }
    response
      .json()
      .map_err(|error| err_ctx("OpenBot management returned an invalid response", error).into())
  }

  fn rows(&self) -> StdResult<Vec<Value>, String> {
    self
      .request("/v1/mcp-servers", None)?
      .as_array()
      .cloned()
      .ok_or_else(|| "OpenBot returned an invalid server list.".into())
  }
}

fn read_token(token_path: &Path) -> StdResult<String, String> {
  let mut file = OpenOptions::new()
    .read(true)
    .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits().cast_signed())
    .open(token_path)
    .map_err(|error| err_ctx("Could not open OpenBot management authentication", error))?;
  let metadata = file
    .metadata()
    .map_err(|error| err_ctx("Could not inspect OpenBot management authentication", error))?;
  if !metadata.is_file() || metadata.uid() != geteuid().as_raw() || metadata.mode() & 0o077 != 0 || metadata.len() > 513
  {
    return Err("OpenBot management authentication file is not private and owner-controlled.".into());
  }
  let mut token = String::new();
  file
    .read_to_string(&mut token)
    .map_err(|error| err_ctx("Could not read OpenBot management authentication", error))?;
  let token = token.trim_end_matches(['\r', '\n']).to_owned();
  if !(20..=512).contains(&token.len())
    || !token
      .bytes()
      .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
  {
    return Err("OpenBot management authentication is invalid.".into());
  }
  Ok(token)
}

/// Install or remove only the matching vault entry using an authenticated local Team API.
pub(super) fn change(launcher: &Path, install: bool) -> StdResult<String, String> {
  let management = Management::from_environment()?;
  change_with(&management, launcher, install)
}

fn change_with(management: &Management, launcher: &Path, install: bool) -> StdResult<String, String> {
  let rows = management.rows()?;
  let current = matching_entry(&rows, launcher)?;
  if install {
    let config = match current {
      Some(row) if row.get("enabled") == Some(&Value::Bool(true)) => row.clone(),
      Some(row) => {
        let id = row["id"].as_str().ok_or("OpenBot returned an invalid server ID.")?;
        management.request("/v1/mcp-servers/toggle", Some(json!({"mcpServerId":id,"enabled":true})))?;
        let rows = management.rows()?;
        matching_entry(&rows, launcher)?
          .cloned()
          .ok_or("OpenBot did not confirm the server.")?
      }
      None => {
        management.request("/v1/mcp-servers/save", Some(json!({"config":configuration(launcher)?})))?;
        let rows = management.rows()?;
        matching_entry(&rows, launcher)?
          .cloned()
          .ok_or("OpenBot did not confirm the server.")?
      }
    };
    if config.get("enabled") != Some(&Value::Bool(true)) {
      return Err("OpenBot did not enable the server.".into());
    }
    let result = management.request("/v1/mcp-servers/test", Some(json!({"config":config})))?;
    if result.get("error") != Some(&Value::Null) || result.get("toolCount").and_then(Value::as_u64).unwrap_or(0) == 0 {
      return Err("OpenBot saved the server, but its connection test failed.".into());
    }
    Ok("OpenBot server installed and connection verified.".into())
  } else {
    if let Some(row) = current {
      let id = row["id"].as_str().ok_or("OpenBot returned an invalid server ID.")?;
      management.request("/v1/mcp-servers/delete", Some(json!({"mcpServerId":id})))?;
      if matching_entry(&management.rows()?, launcher)?.is_some() {
        return Err("OpenBot did not confirm server removal.".into());
      }
    }
    Ok("OpenBot server removed.".into())
  }
}

/// Build the Team API's stdio configuration without accepting a relative command.
pub(super) fn configuration(launcher: &Path) -> StdResult<Value, String> {
  if !launcher.is_absolute() {
    return Err("The OpenBot launcher must be an absolute path.".into());
  }
  let launcher = launcher
    .to_str()
    .ok_or("The OpenBot launcher path is not valid UTF-8.")?;
  Ok(json!({
    "id": "", "name": NAME, "transport": "stdio", "enabled": true,
    "command": launcher, "args": [], "env": [], "envPassthrough": [],
    "workingDirectory": "", "url": "", "headers": []
  }))
}

/// Find an unambiguous matching entry without taking over another configuration.
pub(super) fn matching_entry<'a>(rows: &'a [Value], launcher: &Path) -> StdResult<Option<&'a Value>, String> {
  let desired = configuration(launcher)?;
  let matches: Vec<_> = rows
    .iter()
    .filter(|row| row.get("name") == desired.get("name"))
    .collect();
  if matches.len() > 1 {
    return Err("Multiple Source of Truth servers exist in OpenBot; no configuration was changed.".into());
  }
  let Some(row) = matches.first().copied() else {
    return Ok(None);
  };
  if row.get("transport") != desired.get("transport")
    || row.get("command") != desired.get("command")
    || row.get("args") != desired.get("args")
    || row.get("env") != desired.get("env")
    || row.get("envPassthrough") != desired.get("envPassthrough")
    || row.get("workingDirectory") != desired.get("workingDirectory")
  {
    return Err("OpenBot already has a different Source of Truth server; no configuration was changed.".into());
  }
  if row.get("id").and_then(Value::as_str).is_none_or(str::is_empty) {
    return Err("OpenBot returned a server without an ID; no configuration was changed.".into());
  }
  Ok(Some(row))
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    std::{
      io::{
        Read,
        Write,
      },
      net::TcpListener,
      thread,
    },
  };

  #[test]
  fn authentication_file_must_be_private_and_not_a_symlink() {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let directory = temp_dir().join(format!("sot-openbot-auth-{}-{nonce}", id()));
    fs::create_dir(&directory).unwrap();
    let path = directory.join("token");
    let link = directory.join("link");
    fs::write(&path, "synthetic-token-for-testing\n").unwrap();
    fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
    assert_eq!(read_token(&path).unwrap(), "synthetic-token-for-testing");
    symlink(&path, &link).unwrap();
    assert!(read_token(&link).is_err());
    fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();
    assert!(read_token(&path).is_err());
    fs::remove_file(link).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(directory).unwrap();
  }

  #[test]
  fn rejects_host_without_mcp_management_capability() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
      let (mut stream, _) = listener.accept().unwrap();
      let mut request = [0_u8; 1024];
      let count = stream.read(&mut request).unwrap();
      assert!(String::from_utf8_lossy(&request[..count]).starts_with("GET /v1/compatibility "));
      let body = json!({"protocol":{"minimum":1,"maximum":10},"capabilities":[]}).to_string();
      write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
      )
      .unwrap();
    });
    let management = Management {
      address,
      token: "synthetic-token-for-testing".into(),
      client: HttpClient::builder().no_proxy().build().unwrap(),
    };
    assert!(management.check_compatibility().is_err());
    server.join().unwrap();
  }

  #[test]
  fn verifies_existing_server_and_reports_failed_probe() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let mut row = configuration(Path::new("/tmp/launcher")).unwrap();
    row["id"] = json!("test-server");
    let server = thread::spawn(move || {
      for (path, body) in [
        ("GET /v1/mcp-servers ", json!([row])),
        ("POST /v1/mcp-servers/test ", json!({"toolCount":0,"error":"failed"})),
      ] {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut request = Vec::new();
        let mut buffer = [0_u8; 4096];
        loop {
          let count = stream.read(&mut buffer).unwrap();
          assert!(count > 0);
          request.extend_from_slice(&buffer[..count]);
          if request.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
          }
        }
        assert!(String::from_utf8_lossy(&request).starts_with(path));
        let body = body.to_string();
        write!(
          stream,
          "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
          body.len(),
          body
        )
        .unwrap();
      }
    });
    let management = Management {
      address,
      token: "synthetic-token-for-testing".into(),
      client: HttpClient::builder().no_proxy().build().unwrap(),
    };
    let error = change_with(&management, Path::new("/tmp/launcher"), true).unwrap_err();
    assert!(error.contains("connection test failed"));
    server.join().unwrap();
  }

  #[test]
  fn installs_verifies_and_removes_server() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let mut row = configuration(Path::new("/tmp/launcher")).unwrap();
    row["id"] = json!("test-server");
    let server = thread::spawn(move || {
      for (path, body) in [
        ("GET /v1/mcp-servers ", json!([])),
        ("POST /v1/mcp-servers/save ", json!([row.clone()])),
        ("GET /v1/mcp-servers ", json!([row.clone()])),
        ("POST /v1/mcp-servers/test ", json!({"toolCount":6,"error":null})),
        ("GET /v1/mcp-servers ", json!([row.clone()])),
        ("POST /v1/mcp-servers/delete ", json!([])),
        ("GET /v1/mcp-servers ", json!([])),
      ] {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut request = Vec::new();
        let mut buffer = [0_u8; 4096];
        loop {
          let count = stream.read(&mut buffer).unwrap();
          assert!(count > 0);
          request.extend_from_slice(&buffer[..count]);
          if request.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
          }
        }
        assert!(String::from_utf8_lossy(&request).starts_with(path));
        let body = body.to_string();
        write!(
          stream,
          "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
          body.len(),
          body
        )
        .unwrap();
      }
    });
    let management = Management {
      address,
      token: "synthetic-token-for-testing".into(),
      client: HttpClient::builder().no_proxy().build().unwrap(),
    };
    assert!(change_with(&management, Path::new("/tmp/launcher"), true).is_ok());
    assert!(change_with(&management, Path::new("/tmp/launcher"), false).is_ok());
    server.join().unwrap();
  }

  #[test]
  fn rejects_relative_launchers_and_conflicting_entries() {
    assert!(configuration(Path::new("launcher")).is_err());
    let mut row = configuration(Path::new("/tmp/launcher")).unwrap();
    row["id"] = json!("existing");
    assert!(matching_entry(&[row.clone()], Path::new("/tmp/other")).is_err());
    assert!(matching_entry(&[row.clone(), row], Path::new("/tmp/launcher")).is_err());
  }

  #[test]
  fn identifies_only_the_expected_server() {
    let launcher = Path::new("/tmp/launcher");
    assert!(matching_entry(&[], launcher).unwrap().is_none());
    let mut row = configuration(launcher).unwrap();
    row["id"] = json!("existing");
    let rows = [row];
    assert_eq!(matching_entry(&rows, launcher).unwrap().unwrap()["id"], "existing");
  }
}
