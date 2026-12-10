use crate::__internal::prelude::*;
export_module!(app);
#[cfg(target_os = "linux")]
export_module!(manual => pub use crate::vault::{
  PublicArchiveSpec,
  PublicMcpBroker,
  PublicMcpBrokerConfig,
  PublicMcpBrokerStartError,
  PublicServingRuntimePaths,
  PublicVerifierRuntime,
};);

/// Start the web server and manage its configured notes service until shutdown.
///
/// # Errors
/// Returns an error if startup, serving, or configuration fails.
pub async fn run() -> Result<()> {
  run_with_paths(resolve()?, None, None).await
}

/// Stop the running application, including any notes process it owns.
///
/// # Errors
/// Returns an error if the runtime paths cannot be resolved or shutdown fails.
pub async fn stop() -> Result<()> {
  stop_with_paths(&resolve()?).await
}

/// Check whether the runtime registry identifies a live application process.
#[must_use]
pub fn is_running() -> bool {
  resolve().is_ok_and(|paths| supervisor::is_running(&paths.registry))
}

/// Stop the current application and start it again using the same runtime paths.
///
/// # Errors
/// Returns an error if shutdown, startup, serving, or configuration fails.
pub async fn restart() -> Result<()> {
  let paths = resolve()?;
  stop_with_paths(&paths).await?;
  run_with_paths(paths, None, None).await
}

/// Start the local app and open a browser on first use, optionally restarting it first.
/// # Errors
/// Returns an error if stopping, startup, or serving fails.
pub async fn open(restart: bool) -> Result<()> {
  open_local(restart, LocalMode::Reuse, None).await
}

/// Start the local app and explicitly open a browser tab.
/// # Errors
/// Returns an error if stopping, startup, or serving fails.
pub async fn open_with_browser(restart: bool) -> Result<()> {
  open_local(restart, LocalMode::OpenBrowser, None).await
}

/// Start the authenticated local app without opening a browser.
///
/// # Errors
/// Returns an error if stopping, startup, serving, or configuration fails.
pub async fn open_headless(restart: bool) -> Result<()> {
  open_local(restart, LocalMode::Headless, None).await
}

/// Start the app with an explicitly selected configuration file.
///
/// # Errors
/// Returns an error if configuration, startup, or serving fails.
pub async fn run_with_config(config: &Path, restart: bool) -> Result<()> {
  let paths = resolve()?;
  probe_vault_setup(&paths.root, Some(config))?;
  if restart {
    stop_with_paths(&paths).await?;
  }
  run_with_paths(paths, None, Some(config.to_path_buf())).await
}

/// Open the local app with an explicitly selected configuration file.
///
/// # Errors
/// Returns an error if configuration, startup, or serving fails.
pub async fn open_with_config(config: &Path, restart: bool, browser: bool, headless: bool) -> Result<()> {
  let mode = if headless {
    LocalMode::Headless
  } else if browser {
    LocalMode::OpenBrowser
  } else {
    LocalMode::Reuse
  };
  open_local(restart, mode, Some(config.to_path_buf())).await
}

enum LocalMode {
  Reuse,
  OpenBrowser,
  Headless,
}

async fn open_local(restart: bool, mode: LocalMode, config: Option<PathBuf>) -> Result<()> {
  let paths = resolve()?;
  if let Some(path) = config.as_deref() {
    probe_vault_setup(&paths.root, Some(path))?;
  }
  if restart {
    stop_with_paths(&paths).await?;
  } else if supervisor::is_running(&paths.registry) {
    if config.is_some() {
      return Err(Error::AlreadyRunning);
    }
    let (address, browser_opened, session) = DesktopSession::existing(&paths.root, &paths.run_dir)?;
    let stable_url = format!("http://{address}/");
    println!("Local Source of Truth (Vault Search): {stable_url}");
    if matches!(&mode, LocalMode::Headless) || (matches!(&mode, LocalMode::Reuse) && browser_opened) {
      return Ok(());
    }
    let url = local_web::request_open_url(address, &session).await?;
    return Desktop::open_existing(&url).await;
  }
  run_with_paths(paths, Some(mode), config).await
}

async fn stop_with_paths(paths: &Paths) -> Result<()> {
  supervisor::stop(&paths.registry).await?;
  stop_legacy(&paths.run_dir).await
}

async fn run_with_paths(paths: Paths, local_mode: Option<LocalMode>, config: Option<PathBuf>) -> Result<()> {
  let Paths {
    root,
    run_dir,
    registry,
    ..
  } = paths;
  let _lock = lock_application(&run_dir)?;
  let (pid, app_identity, _registry_guard) = prepare_registry(&registry).await?;
  let mut sigterm = tokio_signal(SignalKind::terminate())?;
  let mut sigint = tokio_signal(SignalKind::interrupt())?;
  let notes_registry = run_dir.join(NOTES_REGISTRY_FILE);
  let listener = bind_web_listener().await?;
  let selected_vault = probe_vault_setup(&root, config.as_deref())?;
  let shutdown = async {
    select! {
      _ = sigterm.recv() => (),
      _ = sigint.recv() => (),
    }
  };
  let Some((url, mut owned)) = start_notes(&root, &registry, &notes_registry, &selected_vault, shutdown).await? else {
    return Ok(());
  };
  let mut notes_identity = owned
    .as_ref()
    .and_then(Child::id)
    .and_then(|id| identity(id).map(|token| (id, token)));
  let notes_url = Arc::new(Mutex::new(url.clone()));
  let address = listener.local_addr()?;
  let published = publish_registries(
    &registry,
    &notes_registry,
    address,
    pid,
    &app_identity,
    notes_identity.as_ref(),
    url.as_deref(),
  );
  let outcome = if let Err(error) = published {
    Err(error)
  } else {
    let deferred_root = root.clone();
    let deferred_registry = registry.clone();
    let vault = Arc::new(SetupService::new(root.clone(), config.clone()));
    let deferred_vault = vault.clone();
    let deferred = wait_for_setup(deferred_root, deferred_registry, deferred_vault);
    let mut deferred = Box::pin(deferred);
    let mut waiting_for_notes =
      matches!(selected_vault, VaultSetupState::Missing { .. }) && var("SOT_NOTES_URL").is_err();
    let public = sot_web_topcoat::server::serve_on_dynamic(listener, notes_url.clone());
    let local = async {
      match local_mode {
        Some(mode) => serve_desktop(root, &run_dir, notes_url.clone(), mode, vault).await,
        None => pending().await,
      }
    };
    tokio::pin!(public, local);
    loop {
      select! {
        result = &mut public => break result.map_err(Into::into),
        result = &mut local => break result,
        _ = sigint.recv() => break Ok(()),
        _ = sigterm.recv() => break Ok(()),
        result = &mut deferred, if waiting_for_notes => {
          waiting_for_notes = false;
          match result {
            Ok(Some((new_url, child))) => {
              notes_identity = child.id().and_then(|id| identity(id).map(|token| (id, token)));
              if let Err(error) = publish_registries(
                &registry, &notes_registry, address, pid, &app_identity, notes_identity.as_ref(), Some(&new_url),
              ) {
                owned = Some(child);
                break Err(error);
              }
              if let Ok(mut current) = notes_url.lock() {
                *current = Some(new_url);
              }
              owned = Some(child);
            }
            Ok(None) => (),
            Err(error) => eprintln!("Could not start NoteDiscovery after vault setup: {error}"),
          }
        },
        result = async {
          match owned.as_mut() {
            Some(child) => child.wait().await,
            None => pending().await,
          }
        } => break match result {
          Ok(status) => Err(Error::NotesStopped(status)),
          Err(source) => Err(Error::NotesWait(source)),
        },
      }
    }
  };
  finish_notes(owned, &notes_registry, notes_identity).await;
  outcome
}

async fn prepare_registry(registry: &Path) -> Result<(u32, String, RegistryGuard)> {
  if registry.exists() {
    if supervisor::is_running(registry) {
      return Err(Error::AlreadyRunning);
    }
    supervisor::stop(registry).await?;
  }
  let pid = id();
  let app_identity = identity(pid).ok_or(Error::CannotIdentifyProcess { process: "app" })?;
  write_registry(registry, &format!("PID={pid}\nIDENTITY={app_identity}\n"))?;
  Ok((
    pid,
    app_identity,
    RegistryGuard {
      path: registry.to_path_buf(),
      pid,
    },
  ))
}

async fn wait_for_setup(root: PathBuf, registry: PathBuf, vault: Arc<SetupService>) -> Result<Option<(String, Child)>> {
  loop {
    if let VaultSetupStatus::Configured { path, .. } = vault.setup_status().await {
      for attempt in 1..=3 {
        match initialize_notes(&root, &path, &registry, pending()).await {
          Err(error) if attempt < 3 => {
            eprintln!("NoteDiscovery startup failed; retrying ({attempt}/3): {error}");
            sleep(Duration::from_secs(1)).await;
          }
          result => return result,
        }
      }
      unreachable!();
    }
    sleep(Duration::from_millis(250)).await;
  }
}

async fn start_notes(
  root: &Path,
  registry: &Path,
  notes_registry: &Path,
  selected_vault: &VaultSetupState,
  shutdown: impl Future<Output = ()>,
) -> Result<Option<(Option<String>, Option<Child>)>> {
  let mut owned = None;
  let url = match var("SOT_NOTES_URL") {
    Ok(url) => (!url.is_empty()).then_some(url),
    Err(VarError::NotPresent) => {
      if let VaultSetupState::Missing { .. } = selected_vault {
        if supervisor::verified_group(&read_registry(notes_registry)).is_some() {
          return Err(Error::ExistingNotesVaultMismatch);
        }
        None
      } else if let VaultSetupState::Ready { path } = selected_vault
        && let Some(url) = existing_notes(notes_registry, path)?
      {
        Some(url)
      } else {
        let VaultSetupState::Ready { path } = selected_vault else {
          unreachable!()
        };
        let Some((url, child)) = initialize_notes(root, path, registry, shutdown).await? else {
          return Ok(None);
        };
        owned = Some(child);
        Some(url)
      }
    }
    Err(source) => {
      return Err(Error::EnvironmentVariable {
        name: "SOT_NOTES_URL",
        source,
      });
    }
  };
  Ok(Some((url, owned)))
}

async fn finish_notes(owned: Option<Child>, notes_registry: &Path, notes_identity: Option<(u32, String)>) {
  if let Some(mut child) = owned {
    if let Some(pid) = child.id() {
      let _ = signal(pid);
    }
    let _ = child.wait().await;
  }
  if let Some((child_pid, child_identity)) = notes_identity {
    let entry = read_registry(notes_registry);
    if entry.get("PID") == Some(&child_pid.to_string()) && entry.get("IDENTITY") == Some(&child_identity) {
      let _ = remove_file(notes_registry);
    }
  }
}

async fn serve_desktop(
  root: PathBuf,
  run_dir: &Path,
  notes_url: sot_web_topcoat::server::NotesUrl,
  mode: LocalMode,
  vault: Arc<SetupService>,
) -> Result<()> {
  let DesktopSession {
    listener,
    credentials,
    opened,
  } = DesktopSession::bind(&root, run_dir).await?;
  let address = listener.local_addr()?;
  println!("Local Source of Truth (Vault Search): http://{address}/");
  let _ = vault.status().await;
  let server = local_web::serve_on_dynamic(listener, notes_url, vault, credentials.clone());
  let opened_credentials = credentials.clone();
  let opened_path = opened.clone();
  let mark_opened = async move {
    opened_credentials.browser_opened().await;
    if let Err(error) = write_registry(&opened_path, "OPENED=1\n") {
      eprintln!("Could not save browser launch state: {error}");
    }
    pending().await
  };
  if matches!(&mode, LocalMode::Headless) {
    if env::var("SOT_DOCKER").ok().as_deref() == Some("1")
      && let Some(url) = credentials.open_url(address)
    {
      println!("Docker private Source of Truth: {url}");
      println!("Open this URL once, then use the private browser session.");
    }
    tokio::spawn(mark_opened);
    return server.await.map_err(Into::into);
  }
  if matches!(&mode, LocalMode::Reuse) && opened.is_file() {
    return server.await.map_err(Into::into);
  }

  let url = credentials.open_url(address).ok_or(Error::MissingBrowserLaunchUrl)?;
  let mut desktop = Desktop::open(address.port(), &url)?;
  select! {
    result = server => result.map_err(Into::into),
    result = desktop.launch_failure() => result,
    result = mark_opened => result,
  }
}

fn lock_application(run_dir: &Path) -> Result<File> {
  create_dir_all(run_dir)?;
  set_permissions(run_dir, Permissions::from_mode(0o700))?;
  let lock_path = run_dir.join(APP_LOCK_FILE);
  if lock_path.is_symlink() {
    return Err(Error::SymlinkedApplicationLock);
  }
  let lock = OpenOptions::new()
    .read(true)
    .write(true)
    .create(true)
    .truncate(false)
    .mode(0o600)
    .open(lock_path)?;
  lock.try_lock().map_err(application_lock_error)?;
  Ok(lock)
}

fn application_lock_error(source: TryLockError) -> Error {
  match source {
    TryLockError::WouldBlock => Error::AlreadyStarting,
    TryLockError::Error(source) => Error::ApplicationLock(source),
  }
}

async fn bind_web_listener() -> Result<TcpListener> {
  let explicit = server_port_pinned();
  let host = if env::var("SOT_DOCKER").ok().as_deref() == Some("1") {
    Ipv4Addr::UNSPECIFIED
  } else {
    Ipv4Addr::LOCALHOST
  };
  for port in server_ports()? {
    match TcpListener::bind((host, port)).await {
      Ok(listener) => return Ok(listener),
      Err(error) if error.kind() == ErrorKind::AddrInUse && !explicit => (),
      Err(error) => return Err(error.into()),
    }
  }
  Err(Error::NoAvailableWebPort)
}

fn publish_registries(
  registry: &Path,
  notes_registry: &Path,
  address: SocketAddr,
  pid: u32,
  app_identity: &str,
  notes_identity: Option<&(u32, String)>,
  url: Option<&str>,
) -> Result<()> {
  let mut record = format!("PID={pid}\nIDENTITY={app_identity}\nURL=http://{address}/\n");
  if let Some((child_pid, child_identity)) = notes_identity {
    let cmd = command(*child_pid).ok_or(Error::CannotReadNotesCommand)?;
    let notes_url = url.ok_or(Error::MissingNotesUrl)?;
    let port = notes_url
      .trim_end_matches('/')
      .rsplit_once(':')
      .ok_or(Error::InvalidNotesUrl)?
      .1;
    write_registry(
      notes_registry,
      &format!(
        "PID={child_pid}\nPORT={port}\nURL={notes_url}\nCOMMAND={cmd}\nIDENTITY={child_identity}\nPGID={child_pid}\nGROUP_COMMAND={cmd}\nGROUP_IDENTITY={child_identity}\n"
      ),
    )?;
    write!(record, "NOTES_PID={child_pid}\nNOTES_IDENTITY={child_identity}\n")
      .expect("writing to a string cannot fail");
  }
  write_registry(registry, &record)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn application_lock_errors_classify_contention_and_preserve_other_sources() {
    let contention = application_lock_error(TryLockError::WouldBlock);
    assert!(matches!(contention, Error::AlreadyStarting));

    let error = application_lock_error(TryLockError::Error(IOError::new(
      ErrorKind::PermissionDenied,
      "lock denied",
    )));
    match error {
      Error::ApplicationLock(source) => assert_eq!(source.kind(), ErrorKind::PermissionDenied),
      other => panic!("unexpected lock error: {other}"),
    }
  }
}
