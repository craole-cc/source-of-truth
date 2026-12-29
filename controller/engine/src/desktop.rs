//! Opens the authenticated local app in the user's browser.

use crate::__internal::prelude::*;

pub struct DesktopSession {
  pub(super) listener: TcpListener,
  pub(super) credentials: local_web::Credentials,
  pub(super) opened: PathBuf,
}

impl DesktopSession {
  pub(super) fn existing(root: &Path, run_dir: &Path) -> Result<(SocketAddrV4, bool, String)> {
    let directory = session_directory(root, run_dir)?;
    let record = directory.join("session.env");
    let metadata = fs::symlink_metadata(&record)
      .map_err(|error| Error::file("could not inspect the private browser session", &record, error))?;
    if !metadata.is_file()
      || metadata.uid() != geteuid().as_raw()
      || metadata.mode() & 0o077 != 0
      || metadata.len() > 256
    {
      return Err(Error::InvalidDesktopSession(record));
    }
    let stored = read_registry(&record);
    let address = stored
      .get("ADDRESS")
      .and_then(|value| value.parse::<SocketAddrV4>().ok())
      .filter(|address| address.port() != 0)
      .ok_or_else(|| Error::InvalidDesktopSession(record.clone()))?;
    let session = stored
      .get("SESSION")
      .cloned()
      .filter(|token| token.len() == 64 && token.bytes().all(|byte| byte.is_ascii_hexdigit()))
      .ok_or_else(|| Error::InvalidDesktopSession(record.clone()))?;
    Ok((address, directory.join("browser-opened").is_file(), session))
  }

  pub(super) async fn bind(root: &Path, run_dir: &Path) -> Result<Self> {
    let directory = session_directory(root, run_dir)?;
    let record = directory.join("session.env");
    let opened = directory.join("browser-opened");
    let (credentials, listener) = match fs::symlink_metadata(&record) {
      Ok(metadata) => {
        if !metadata.is_file()
          || metadata.uid() != geteuid().as_raw()
          || metadata.mode() & 0o077 != 0
          || metadata.len() > 256
        {
          return Err(Error::InvalidDesktopSession(record));
        }

        let stored = read_registry(&record);
        let address = stored
          .get("ADDRESS")
          .and_then(|value| value.parse::<SocketAddrV4>().ok())
          .filter(|address| address.port() != 0)
          .ok_or_else(|| Error::InvalidDesktopSession(record.clone()))?;
        let token = stored
          .get("SESSION")
          .ok_or_else(|| Error::InvalidDesktopSession(record.clone()))?;
        let credentials = local_web::Credentials::resume(*address.ip(), token.clone())?;
        let listener = TcpListener::bind(address)
          .await
          .map_err(|error| Error::file("could not reuse the private browser address", &record, error))?;
        (credentials, listener)
      }
      Err(error) if error.kind() == ErrorKind::NotFound => {
        if let Err(error) = remove_file(&opened)
          && error.kind() != ErrorKind::NotFound
        {
          return Err(Error::file("could not reset browser launch state", &opened, error));
        }
        let (credentials, listener) = if let Some((address, port)) = container_local_session()? {
          let credentials = local_web::Credentials::fixed(address)?;
          let listener = TcpListener::bind((address, port)).await?;
          (credentials, listener)
        } else {
          let credentials = local_web::Credentials::new()?;
          let listener = TcpListener::bind((credentials.address(), 0)).await?;
          (credentials, listener)
        };
        write_registry(
          &record,
          &format!(
            "ADDRESS={}\nSESSION={}\n",
            listener.local_addr()?,
            credentials.session_token()
          ),
        )?;
        (credentials, listener)
      }
      Err(error) => {
        return Err(Error::file(
          "could not inspect the private browser session",
          &record,
          error,
        ));
      }
    };
    Ok(Self {
      listener,
      credentials,
      opened,
    })
  }
}

/// Send the same grant action as the private Connect an app page, as its owner.
pub async fn set_openbot_access(root: &Path, run_dir: &Path, install: bool) -> Result<&'static str> {
  let (address, _, session) = DesktopSession::existing(root, run_dir)?;
  send_openbot_action(address, &session, install).await
}

async fn send_openbot_action(address: SocketAddrV4, session: &str, install: bool) -> Result<&'static str> {
  if !address.ip().is_loopback() {
    return Err(Error::OpenbotNonLoopback);
  }
  let origin = format!("http://{address}");
  let client = AsyncHttpClient::builder()
    .no_proxy()
    .redirect(RedirectPolicy::none())
    .timeout(Duration::from_secs(15))
    .build()
    .map_err(|source| Error::OpenbotHttp {
      operation: "could not prepare the private application connection",
      source,
    })?;
  let body = if install {
    "client=openbot&action=install&grant=yes"
  } else {
    "client=openbot&action=remove"
  };
  let response = client
    .post(format!("{origin}/vault/connect/client"))
    .header("Origin", &origin)
    .header("Cookie", format!("{}={session}", configuration::SESSION_COOKIE))
    .header("Content-Type", "application/x-www-form-urlencoded")
    .body(body)
    .send()
    .await
    .map_err(|source| Error::OpenbotHttp {
      operation: "could not reach the running private application",
      source,
    })?;
  if !response.status().is_success() {
    return Err(Error::OpenbotRequestRefused {
      status: response.status().as_u16(),
    });
  }
  let page = response.text().await.map_err(|source| Error::OpenbotHttp {
    operation: "could not read the private application's response",
    source,
  })?;
  if install && page.contains("OpenBot account access granted.") {
    return Ok("OpenBot access granted.");
  }
  if install && page.contains("Vault access is granted.") {
    return Ok("OpenBot access was already granted.");
  }
  if !install && page.contains("OpenBot account access revoked.") {
    return Ok("OpenBot access revoked.");
  }
  Err(Error::OpenbotUnconfirmed)
}

fn container_local_session() -> Result<Option<(Ipv4Addr, u16)>> {
  if configuration::env("DOCKER").ok().as_deref() != Some("1") {
    return Ok(None);
  }
  let address = configuration::env("LOCAL_ADDRESS")
    .ok()
    .unwrap_or_else(|| Ipv4Addr::LOCALHOST.to_string())
    .parse::<Ipv4Addr>()
    .map_err(|error| {
      Error::InvalidVaultSetup(format!(
        "{} must be 127.0.0.1 in Docker mode: {error}",
        configuration::env_key("LOCAL_ADDRESS")
      ))
    })?;
  if address != Ipv4Addr::LOCALHOST {
    return Err(Error::InvalidDockerLocalAddress);
  }
  let port = configuration::env("LOCAL_PORT")
    .ok()
    .unwrap_or_else(|| "4262".to_owned())
    .parse::<u16>()
    .map_err(|error| {
      Error::InvalidVaultSetup(format!(
        "{} must be a valid non-zero port in Docker mode: {error}",
        configuration::env_key("LOCAL_PORT")
      ))
    })?;
  if port == 0 {
    return Err(Error::InvalidDockerLocalPort);
  }
  Ok(Some((address, port)))
}

fn session_directory(root: &Path, run_dir: &Path) -> Result<PathBuf> {
  let runtime = configuration::external_os("XDG_RUNTIME_DIR")
    .map(PathBuf::from)
    .filter(|path| path.is_absolute())
    .unwrap_or_else(temp_dir);
  let uid = geteuid().as_raw();
  let mut identity = DefaultHasher::new();
  root.canonicalize()?.hash(&mut identity);
  run_dir.canonicalize()?.hash(&mut identity);
  let directory = runtime.join(format!(
    "{}-session-{uid}-{:016x}",
    configuration::APP_SLUG,
    identity.finish()
  ));
  match DirBuilder::new().mode(0o700).create(&directory) {
    Ok(()) => (),
    Err(error) if error.kind() == ErrorKind::AlreadyExists => (),
    Err(error) => {
      return Err(Error::file(
        "could not create the private browser session directory",
        &directory,
        error,
      ));
    }
  }
  let metadata = fs::symlink_metadata(&directory)?;
  if !metadata.is_dir() || metadata.uid() != uid || metadata.mode() & 0o777 != 0o700 {
    return Err(Error::InvalidDesktopSession(directory));
  }
  Ok(directory)
}

pub struct Desktop {
  directory: PathBuf,
  page: PathBuf,
  url: String,
  opener: Option<Child>,
}

impl Desktop {
  pub(super) async fn open_existing(url: &str) -> Result<()> {
    match TokioCommand::new("xdg-open")
      .arg(url)
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .status()
      .await
    {
      Ok(status) if status.success() => (),
      Ok(status) => {
        eprintln!(
          "Could not open {} in the browser automatically ({status}); open this URL once: {url}",
          configuration::APP_NAME
        );
      }
      Err(error) => {
        eprintln!("Could not start xdg-open ({error}); open this URL once: {url}");
      }
    }
    Ok(())
  }

  pub(super) fn open(address: u16, url: &str) -> Result<Self> {
    let runtime = configuration::external_os("XDG_RUNTIME_DIR").map_or_else(temp_dir, PathBuf::from);
    let directory = runtime.join(format!("{}-browser-{}-{address}", configuration::APP_SLUG, id()));
    DirBuilder::new().mode(0o700).create(&directory)?;
    let page = directory.join(format!("{}.html", configuration::APP_NAME));
    let mut launch = Self {
      directory,
      page,
      url: url.to_owned(),
      opener: None,
    };
    let mut file = OpenOptions::new()
      .write(true)
      .create_new(true)
      .mode(0o600)
      .open(&launch.page)?;
    write!(
      file,
      "<!doctype html><meta charset=utf-8><meta name=referrer content=no-referrer>\
       <meta http-equiv=refresh content='0;url={url}'><title>{name}</title>\
       <a href='{url}' rel=noreferrer>Open {name}</a>",
      name = configuration::APP_NAME
    )?;
    drop(file);
    launch.opener = match TokioCommand::new("xdg-open")
      .arg(&launch.page)
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .spawn()
    {
      Ok(child) => Some(child),
      Err(error) => {
        eprintln!("Could not start xdg-open ({error}); open this URL once: {url}");
        None
      }
    };
    let page = launch.page.clone();
    let directory = launch.directory.clone();
    tokio::spawn(async move {
      sleep(Duration::from_secs(90)).await;
      let _ = remove_file(page);
      let _ = remove_dir(directory);
    });
    Ok(launch)
  }

  pub(super) async fn launch_failure(&mut self) -> Result<()> {
    if let Some(opener) = self.opener.as_mut() {
      let status = opener.wait().await?;
      if !status.success() {
        eprintln!(
          "Could not open {} in the browser automatically ({status}); open this URL once: {}",
          configuration::APP_NAME,
          self.url
        );
      }
    }
    pending().await
  }
}

impl Drop for Desktop {
  fn drop(&mut self) {
    let _ = remove_file(&self.page);
    let _ = remove_dir(&self.directory);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[tokio::test]
  async fn failed_browser_opener_keeps_serving() {
    let mut desktop = Desktop {
      directory: std::env::temp_dir().join("desktop-opener-test-dir"),
      page: std::env::temp_dir().join("desktop-opener-test-page.html"),
      url: "http://127.0.0.1:1/_open/fixture".to_owned(),
      opener: Some(TokioCommand::new("false").spawn().expect("spawn false opener")),
    };
    let outcome = tokio::time::timeout(Duration::from_secs(5), desktop.launch_failure()).await;
    assert!(
      outcome.is_err(),
      "failed opener must stay pending, not resolve: {outcome:?}"
    );
  }

  #[tokio::test]
  async fn openbot_command_refuses_non_loopback_addresses() {
    let address = SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 1), 1234);
    assert!(send_openbot_action(address, "fixture-session", true).await.is_err());
  }

  #[tokio::test]
  async fn openbot_command_sends_confirmed_action_to_private_app() {
    for (install, expected_body, reply, expected) in [
      (
        true,
        "client=openbot&action=install&grant=yes",
        "OpenBot account access granted.",
        "OpenBot access granted.",
      ),
      (
        false,
        "client=openbot&action=remove",
        "OpenBot account access revoked.",
        "OpenBot access revoked.",
      ),
    ] {
      let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("bind fixture server");
      let SocketAddr::V4(address) = listener.local_addr().expect("fixture address") else {
        panic!("IPv4 fixture")
      };
      let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept fixture request");
        let mut request = Vec::new();
        loop {
          let mut buffer = [0_u8; 1024];
          let length = stream.read(&mut buffer).await.expect("read fixture request");
          assert_ne!(length, 0);
          request.extend_from_slice(&buffer[..length]);
          if String::from_utf8_lossy(&request).contains(expected_body) {
            break;
          }
        }
        let request = String::from_utf8(request).expect("request text").to_ascii_lowercase();
        assert!(request.contains("post /vault/connect/client "));
        assert!(request.contains(&format!("cookie: {}=fixture-session", configuration::SESSION_COOKIE)));
        assert!(request.contains(&format!("origin: http://{address}")));
        let response = format!(
          "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
          reply.len()
        );
        stream
          .write_all(response.as_bytes())
          .await
          .expect("write fixture response");
      });
      assert_eq!(
        send_openbot_action(address, "fixture-session", install).await.unwrap(),
        expected
      );
      server.await.expect("fixture completed");
    }
  }
}
