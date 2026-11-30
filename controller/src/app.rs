use {
  crate::{
    notes::start_notes,
    paths::{
      Paths,
      resolve,
    },
    proc::{
      command,
      identity,
      signal,
    },
    registry::{
      RegistryGuard,
      read_registry,
      write_registry,
    },
    supervisor::{
      self,
      existing_notes,
      stop_legacy,
    },
  },
  miette::{
    IntoDiagnostic,
    Result as MietteResult,
    miette,
  },
  sot_configuration::{
    prelude::{
      APP_LOCK_FILE,
      NOTES_REGISTRY_FILE,
    },
    server_port_pinned,
    server_ports,
  },
  sot_macros::export_module,
  std::{
    env,
    fmt::Write,
    fs,
    io,
    net::Ipv4Addr,
    os::unix::fs::{
      OpenOptionsExt,
      PermissionsExt,
    },
    path::Path,
  },
  tokio::{
    net::TcpListener,
    process::Child,
  },
};
export_module!(app);

/// Start the web server and manage its configured notes service until shutdown.
///
/// # Errors
/// Returns an error if startup, serving, or configuration fails.
pub async fn run() -> crate::Result<()> {
  Ok(run_with_paths(resolve()?).await?)
}

/// Stop the running application, including any notes process it owns.
///
/// # Errors
/// Returns an error if the runtime paths cannot be resolved or shutdown fails.
pub async fn stop() -> crate::Result<()> {
  Ok(stop_with_paths(&resolve()?).await?)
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
pub async fn restart() -> crate::Result<()> {
  let paths = resolve()?;
  stop_with_paths(&paths).await?;
  Ok(run_with_paths(paths).await?)
}

async fn stop_with_paths(paths: &Paths) -> MietteResult<()> {
  supervisor::stop(&paths.registry).await?;
  stop_legacy(&paths.run_dir).await
}

async fn run_with_paths(paths: Paths) -> MietteResult<()> {
  let Paths {
    root,
    run_dir,
    registry,
    ..
  } = paths;
  let _lock = lock_application(&run_dir)?;
  if registry.exists() {
    if supervisor::is_running(&registry) {
      return Err(miette!("Source of Truth is already running; use --restart"));
    }
    supervisor::stop(&registry).await?;
  }
  let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).into_diagnostic()?;
  let mut sigint = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()).into_diagnostic()?;
  let pid = std::process::id();
  let app_identity = identity(pid).ok_or_else(|| miette!("cannot identify app process"))?;
  write_registry(&registry, &format!("PID={pid}\nIDENTITY={app_identity}\n"))?;
  let _registry_guard = RegistryGuard {
    path: registry.clone(),
    pid,
  };
  let notes_registry = run_dir.join(NOTES_REGISTRY_FILE);
  let listener = bind_web_listener().await?;
  let configured = env::var("SOT_NOTES_URL");
  let mut owned = None;
  let url = match configured {
    Ok(url) => (!url.is_empty()).then_some(url),
    Err(env::VarError::NotPresent) => {
      if let Some(url) = existing_notes(&notes_registry) {
        Some(url)
      } else {
        let shutdown = async {
          tokio::select! {
            _ = sigterm.recv() => (),
            _ = sigint.recv() => (),
          }
        };
        let Some((url, child)) = start_notes(&root, &registry, shutdown).await? else {
          return Ok(());
        };
        owned = Some(child);
        Some(url)
      }
    }
    Err(error) => return Err(error).into_diagnostic(),
  };
  let notes_identity = owned
    .as_ref()
    .and_then(Child::id)
    .and_then(|id| identity(id).map(|token| (id, token)));
  let published = publish_registries(
    &registry,
    &notes_registry,
    &listener,
    pid,
    &app_identity,
    notes_identity.as_ref(),
    url.as_deref(),
  );
  let outcome = if let Err(error) = published {
    Err(error)
  } else {
    tokio::select! {
      result = sot_web_topcoat::serve_on(listener, url) => result.into_diagnostic(),
      _ = sigint.recv() => Ok(()),
      _ = sigterm.recv() => Ok(()),
      result = async {
        match owned.as_mut() {
          Some(child) => child.wait().await,
          None => std::future::pending().await,
        }
      } => Err(miette!("NoteDiscovery stopped: {result:?}")),
    }
  };
  if let Some(ref mut child) = owned {
    if let Some(pid) = child.id() {
      let _ = signal(pid);
    }
    let _ = child.wait().await;
  }
  if let Some((child_pid, child_identity)) = notes_identity {
    let entry = read_registry(&notes_registry);
    if entry.get("PID") == Some(&child_pid.to_string()) && entry.get("IDENTITY") == Some(&child_identity) {
      let _ = fs::remove_file(notes_registry);
    }
  }
  outcome
}

fn lock_application(run_dir: &Path) -> MietteResult<fs::File> {
  fs::create_dir_all(run_dir).into_diagnostic()?;
  fs::set_permissions(run_dir, fs::Permissions::from_mode(0o700)).into_diagnostic()?;
  let lock_path = run_dir.join(APP_LOCK_FILE);
  if lock_path.is_symlink() {
    return Err(miette!("refusing symlinked application lock"));
  }
  let lock = fs::OpenOptions::new()
    .read(true)
    .write(true)
    .create(true)
    .truncate(false)
    .mode(0o600)
    .open(lock_path)
    .into_diagnostic()?;
  lock
    .try_lock()
    .map_err(|_| miette!("Source of Truth is already starting or running"))?;
  Ok(lock)
}

async fn bind_web_listener() -> MietteResult<TcpListener> {
  let explicit = server_port_pinned();
  for port in server_ports().into_diagnostic()? {
    match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
      Ok(listener) => return Ok(listener),
      Err(error) if error.kind() == io::ErrorKind::AddrInUse && !explicit => (),
      Err(error) => return Err(error).into_diagnostic(),
    }
  }
  Err(miette!("no available web port"))
}

fn publish_registries(
  registry: &Path,
  notes_registry: &Path,
  listener: &TcpListener,
  pid: u32,
  app_identity: &str,
  notes_identity: Option<&(u32, String)>,
  url: Option<&str>,
) -> MietteResult<()> {
  let address = listener.local_addr().into_diagnostic()?;
  let mut record = format!("PID={pid}\nIDENTITY={app_identity}\nURL=http://{address}/\n");
  if let Some((child_pid, child_identity)) = notes_identity {
    let cmd = command(*child_pid).ok_or_else(|| miette!("cannot read notes command"))?;
    let notes_url = url.ok_or_else(|| miette!("notes URL missing"))?;
    let port = notes_url
      .trim_end_matches('/')
      .rsplit_once(':')
      .ok_or_else(|| miette!("invalid notes URL"))?
      .1;
    write_registry(
      notes_registry,
      &format!(
        "PID={child_pid}\nPORT={port}\nURL={notes_url}\nCOMMAND={cmd}\nIDENTITY={child_identity}\nPGID={child_pid}\nGROUP_COMMAND={cmd}\nGROUP_IDENTITY={child_identity}\n"
      ),
    )?;
    write!(record, "NOTES_PID={child_pid}\nNOTES_IDENTITY={child_identity}\n").into_diagnostic()?;
  }
  write_registry(registry, &record)
}
