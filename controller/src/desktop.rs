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
        let (credentials, listener) = match container_local_session()? {
          Some((address, port)) => {
            let credentials = local_web::Credentials::fixed(address)?;
            let listener = TcpListener::bind((address, port)).await?;
            (credentials, listener)
          }
          None => {
            let credentials = local_web::Credentials::new()?;
            let listener = TcpListener::bind((credentials.address(), 0)).await?;
            (credentials, listener)
          }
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

fn container_local_session() -> Result<Option<(Ipv4Addr, u16)>> {
  if env::var("SOT_DOCKER").ok().as_deref() != Some("1") {
    return Ok(None);
  }
  let address = env::var("SOT_LOCAL_ADDRESS")
    .ok()
    .unwrap_or_else(|| Ipv4Addr::LOCALHOST.to_string())
    .parse::<Ipv4Addr>()
    .map_err(|_| Error::InvalidDockerLocalAddress)?;
  if address != Ipv4Addr::LOCALHOST {
    return Err(Error::InvalidDockerLocalAddress);
  }
  let port = env::var("SOT_LOCAL_PORT")
    .ok()
    .unwrap_or_else(|| "4262".to_owned())
    .parse::<u16>()
    .map_err(|_| Error::InvalidDockerLocalPort)?;
  if port == 0 {
    return Err(Error::InvalidDockerLocalPort);
  }
  Ok(Some((address, port)))
}

fn session_directory(root: &Path, run_dir: &Path) -> Result<PathBuf> {
  let runtime = var_os("XDG_RUNTIME_DIR")
    .map(PathBuf::from)
    .filter(|path| path.is_absolute())
    .unwrap_or_else(temp_dir);
  let uid = geteuid().as_raw();
  let mut identity = DefaultHasher::new();
  root.canonicalize()?.hash(&mut identity);
  run_dir.canonicalize()?.hash(&mut identity);
  let directory = runtime.join(format!("sot-session-{uid}-{:016x}", identity.finish()));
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
  opener: Option<Child>,
}

impl Desktop {
  pub(super) async fn open_existing(url: &str) -> Result<()> {
    let status = TokioCommand::new("xdg-open")
      .arg(url)
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .status()
      .await
      .map_err(Error::BrowserOpener)?;
    if !status.success() {
      return Err(Error::BrowserLaunchFailed(status));
    }
    Ok(())
  }

  pub(super) fn open(address: u16, url: &str) -> Result<Self> {
    let runtime = var_os("XDG_RUNTIME_DIR").map_or_else(temp_dir, PathBuf::from);
    let directory = runtime.join(format!("sot-browser-{}-{address}", id()));
    DirBuilder::new().mode(0o700).create(&directory)?;
    let page = directory.join("Source of Truth.html");
    let mut launch = Self {
      directory,
      page,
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
       <meta http-equiv=refresh content='0;url={url}'><title>Source of Truth</title>\
       <a href='{url}' rel=noreferrer>Open Source of Truth</a>"
    )?;
    drop(file);
    launch.opener = Some(
      TokioCommand::new("xdg-open")
        .arg(&launch.page)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .map_err(Error::BrowserOpener)?,
    );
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
        return Err(Error::BrowserLaunchFailed(status));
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
