use {
  crate::{
    notes::start_notes,
    paths::Paths,
    proc::{
      command,
      identity,
      signal,
    },
    registry::{
      RegistryGuard,
      matches,
      read_registry,
      write_registry,
    },
    supervisor::existing_notes,
  },
  miette::{
    IntoDiagnostic,
    Result,
    miette,
  },
  std::{
    env,
    fs,
    io,
    net::Ipv4Addr,
    os::unix::fs::{
      OpenOptionsExt,
      PermissionsExt,
    },
  },
  tokio::{
    net::TcpListener,
    time::sleep,
  },
};
pub(crate) async fn run(paths: Paths) -> Result<()> {
  let Paths {
    root,
    run_dir,
    registry,
    ..
  } = paths;
  fs::create_dir_all(&run_dir).into_diagnostic()?;
  fs::set_permissions(&run_dir, fs::Permissions::from_mode(0o700)).into_diagnostic()?;
  use std::os::unix::fs::OpenOptionsExt;
  let lock_path = run_dir.join("app.lock");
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
  let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).into_diagnostic()?;
  let mut sigint = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()).into_diagnostic()?;
  let pid = std::process::id();
  let app_identity = identity(pid).ok_or_else(|| miette!("cannot identify app process"))?;
  write_registry(&registry, &format!("PID={pid}\nIDENTITY={app_identity}\n"))?;
  let _registry_guard = RegistryGuard {
    path: registry.clone(),
    pid,
  };
  let configured = env::var("SOT_NOTES_URL");
  let mut owned = None;
  let url = match configured {
    Ok(url) => (!url.is_empty()).then_some(url),
    Err(env::VarError::NotPresent) => match existing_notes(&run_dir.join("notediscovery.env")) {
      Some(url) => Some(url),
      None => {
        let (url, child) = tokio::select! {
          result = start_notes(&root, &registry) => result?,
          _ = sigterm.recv() => return Ok(()),
          _ = sigint.recv() => return Ok(()),
        };
        owned = Some(child);
        Some(url)
      }
    },
    Err(error) => return Err(error).into_diagnostic(),
  };
  let requested = configuration::server_port().into_diagnostic()?;
  let explicit = env::var_os("PORT").is_some() || env::var_os("SOT_SERVER_PORT").is_some();
  let mut result = None;
  for port in requested..=if explicit {
    requested
  } else {
    requested.saturating_add(20)
  } {
    match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
      Ok(listener) => {
        result = Some(listener);
        break;
      }
      Err(error) if error.kind() == io::ErrorKind::AddrInUse && !explicit => continue,
      Err(error) => {
        if let Some(ref mut child) = owned {
          if let Some(pid) = child.id() {
            let _ = signal(pid);
          }
          let _ = child.wait().await;
        }
        return Err(error).into_diagnostic();
      }
    }
  }
  let Some(listener) = result else {
    if let Some(ref mut child) = owned {
      if let Some(pid) = child.id() {
        let _ = signal(pid);
      }
      let _ = child.wait().await;
    }
    return Err(miette!("no available web port"));
  };
  let mut record = format!(
    "PID={pid}\nIDENTITY={}\nURL=http://{}/\n",
    identity(pid).ok_or_else(|| miette!("cannot identify app process"))?,
    listener.local_addr().into_diagnostic()?
  );
  if let Some(child) = &owned {
    let npid = child.id().ok_or_else(|| miette!("notes process has no PID"))?;
    record.push_str(&format!(
      "NOTES_PID={npid}\nNOTES_IDENTITY={}\n",
      identity(npid).ok_or_else(|| miette!("cannot identify notes process"))?
    ));
  }
  write_registry(&registry, &record)?;
  let notes_registry = run_dir.join("notediscovery.env");
  if let Some(child) = &owned {
    let npid = child.id().ok_or_else(|| miette!("notes process has no PID"))?;
    let nid = identity(npid).ok_or_else(|| miette!("cannot identify notes process"))?;
    let cmd = command(npid).ok_or_else(|| miette!("cannot read notes command"))?;
    let notes_url = url.as_ref().ok_or_else(|| miette!("notes URL missing"))?;
    let port = notes_url
      .trim_end_matches('/')
      .rsplit_once(':')
      .ok_or_else(|| miette!("invalid notes URL"))?
      .1;
    write_registry(
      &notes_registry,
      &format!(
        "PID={npid}\nPORT={port}\nURL={notes_url}\nCOMMAND={cmd}\nIDENTITY={nid}\nPGID={npid}\nGROUP_COMMAND={cmd}\nGROUP_IDENTITY={nid}\n"
      ),
    )?;
  }
  let notes_identity = owned
    .as_ref()
    .and_then(|child| child.id())
    .and_then(|pid| identity(pid).map(|id| (pid, id)));
  let outcome = tokio::select! {
    result = sot_web_topcoat::serve_on(listener, url) => result.into_diagnostic(),
    _ = sigint.recv() => Ok(()),
    _ = sigterm.recv() => Ok(()),
    result = async { match owned.as_mut() { Some(child) => child.wait().await, None => std::future::pending().await } } => Err(miette!("NoteDiscovery stopped: {:?}", result)),
  };
  if let Some(ref mut child) = owned {
    if let Some(pid) = child.id() {
      let _ = signal(pid);
    }
    let _ = child.wait().await;
  }
  if let Some((npid, nid)) = notes_identity {
    let entry = read_registry(&notes_registry);
    if entry.get("PID") == Some(&npid.to_string()) && entry.get("IDENTITY") == Some(&nid) {
      let _ = fs::remove_file(notes_registry);
    }
  }
  if matches(&read_registry(&registry), "PID", "IDENTITY") == Some(pid) {
    let _ = fs::remove_file(&registry);
  }
  outcome
}
