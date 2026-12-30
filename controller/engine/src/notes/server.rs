use crate::__internal::prelude::*;

pub async fn initialize(
  root: &Path,
  vault: &Path,
  registry: &Path,
  shutdown: impl Future<Output = ()>,
) -> Result<Option<(String, Child, Option<String>)>> {
  if let Ok(host) = configuration::external("HOST")
    && host != "127.0.0.1"
    && !host.eq_ignore_ascii_case("localhost")
  {
    return Err(Error::NonLoopbackHost);
  }
  let src = PathBuf::from(configuration::external_os("NOTEDISCOVERY_SRC").ok_or(Error::MissingNotesSource)?);
  for dir in ["backend", "frontend", "themes", "locales"] {
    if !src.join(dir).is_dir() {
      return Err(Error::NotesSourceMissing(dir));
    }
  }
  let state = if let Some(state) = configuration::env_os("STATE_DIR") {
    PathBuf::from(state)
  } else {
    let home = configuration::external_os("HOME").ok_or(Error::MissingHome)?;
    PathBuf::from(home).join(DEFAULT_NOTES_STATE_DIR)
  };
  let last_port = DEFAULT_NOTES_PORT.saturating_add(DEFAULT_NOTES_PORT_SPAN);
  let port = (DEFAULT_NOTES_PORT..=last_port)
    .find(|p| StdListener::bind((Ipv4Addr::LOCALHOST, *p)).is_ok())
    .ok_or(Error::NoFreeNotesPort {
      first: DEFAULT_NOTES_PORT,
      last: last_port,
    })?;
  let (_, environment) = configure_notes(root, vault, &state, port)?;
  let password = environment
    .get("AUTHENTICATION_PASSWORD")
    .cloned()
    .filter(|value| !value.is_empty());
  let python = configuration::external_os("NOTEDISCOVERY_PYTHON").unwrap_or_else(|| "python3".into());
  let mut command = TokioCommand::new(python);
  command
    .current_dir(src)
    .envs(environment)
    .env("PORT", port.to_string())
    .env("NOTES_DIR", vault)
    .stdout(Stdio::inherit())
    .stderr(Stdio::inherit())
    .args([
      "-m",
      "uvicorn",
      "backend.main:app",
      "--host",
      "127.0.0.1",
      "--port",
      &port.to_string(),
      "--timeout-graceful-shutdown",
      "2",
    ]);
  command.kill_on_drop(true);
  command.as_std_mut().process_group(0);
  let mut child = command.spawn().map_err(|source| Error::Io {
    context: "could not start NoteDiscovery",
    source,
  })?;
  let ready = select! {
    result = wait(&mut child, registry, port) => result.map(|()| true),
    () = shutdown => Ok(false),
  };
  match ready {
    Ok(true) => Ok(Some((format!("http://127.0.0.1:{port}/"), child, password))),
    result => {
      let _ = child.kill().await;
      result.map(|_| None)
    }
  }
}

async fn wait(child: &mut Child, registry: &Path, port: u16) -> Result<()> {
  let pid = child.id().ok_or(Error::NotesProcessHasNoPid)?;
  let child_identity = identity(pid).ok_or(Error::CannotIdentifyProcess { process: "notes" })?;
  let app_pid = id();
  let app_identity = identity(app_pid).ok_or(Error::CannotIdentifyProcess { process: "app" })?;
  write_registry(
    registry,
    &format!("PID={app_pid}\nIDENTITY={app_identity}\nNOTES_PID={pid}\nNOTES_IDENTITY={child_identity}\n"),
  )?;
  for _ in 0..NOTES_STARTUP_TIMEOUT_MS.div_ceil(NOTES_POLL_INTERVAL_MS) {
    if let Some(status) = child.try_wait()? {
      return Err(Error::NotesExited(status));
    }
    if is_listening(port) {
      return Ok(());
    }
    sleep(Duration::from_millis(NOTES_POLL_INTERVAL_MS)).await;
  }
  Err(Error::NotesStartupTimeout(NOTES_STARTUP_TIMEOUT_MS))
}
