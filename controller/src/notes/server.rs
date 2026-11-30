use {
  super::config::notes_config,
  crate::{
    proc::{
      identity,
      is_listening,
    },
    registry::write_registry,
  },
  miette::{
    Context,
    IntoDiagnostic,
    Result,
    miette,
  },
  sot_configuration::{
    prelude::{
      DEFAULT_NOTES_PORT,
      DEFAULT_NOTES_PORT_SPAN,
      DEFAULT_NOTES_STATE_DIR,
      NOTES_POLL_INTERVAL_MS,
      NOTES_STARTUP_TIMEOUT_MS,
    },
    public_notes_dir,
  },
  std::{
    env,
    future::Future,
    net::{
      Ipv4Addr,
      TcpListener as StdListener,
    },
    os::unix::process::CommandExt,
    path::{
      Path,
      PathBuf,
    },
    process::Stdio,
    time::Duration,
  },
  tokio::{
    process::{
      Child,
      Command,
    },
    time::sleep,
  },
};
pub async fn start_notes(
  root: &Path,
  registry: &Path,
  shutdown: impl Future<Output = ()>,
) -> Result<Option<(String, Child)>> {
  if let Ok(host) = env::var("HOST")
    && host != "127.0.0.1"
    && !host.eq_ignore_ascii_case("localhost")
  {
    return Err(miette!(
      "the unified notes service currently supports only a loopback HOST"
    ));
  }
  let src = PathBuf::from(
    env::var_os("NOTEDISCOVERY_SRC")
      .ok_or_else(|| miette!("NOTEDISCOVERY_SRC is required; enter the Nix development shell or set SOT_NOTES_URL"))?,
  );
  for dir in ["backend", "frontend", "themes", "locales"] {
    if !src.join(dir).is_dir() {
      return Err(miette!("NoteDiscovery source is missing {dir}/"));
    }
  }
  let state = if let Some(state) = env::var_os("SOT_STATE_DIR") {
    PathBuf::from(state)
  } else {
    let home = env::var_os("HOME").ok_or_else(|| miette!("HOME is not set"))?;
    PathBuf::from(home).join(DEFAULT_NOTES_STATE_DIR)
  };
  let last_port = DEFAULT_NOTES_PORT.saturating_add(DEFAULT_NOTES_PORT_SPAN);
  let port = (DEFAULT_NOTES_PORT..=last_port)
    .find(|p| StdListener::bind((Ipv4Addr::LOCALHOST, *p)).is_ok())
    .ok_or_else(|| miette!("no free notes port between {DEFAULT_NOTES_PORT} and {last_port}"))?;
  let (_, environment) = notes_config(root, &state, port)?;
  let python = env::var_os("NOTEDISCOVERY_PYTHON").unwrap_or_else(|| "python3".into());
  let mut command = Command::new(python);
  command
    .current_dir(src)
    .envs(environment)
    .env("PORT", port.to_string())
    .env("NOTES_DIR", public_notes_dir(root))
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
  let mut child = command
    .spawn()
    .into_diagnostic()
    .wrap_err("could not start NoteDiscovery")?;
  let ready = tokio::select! {
    result = wait_for_notes(&mut child, registry, port) => result.map(|()| true),
    () = shutdown => Ok(false),
  };
  match ready {
    Ok(true) => Ok(Some((format!("http://127.0.0.1:{port}/"), child))),
    result => {
      let _ = child.kill().await;
      result.map(|_| None)
    }
  }
}

async fn wait_for_notes(child: &mut Child, registry: &Path, port: u16) -> Result<()> {
  let pid = child.id().ok_or_else(|| miette!("notes process has no PID"))?;
  let child_identity = identity(pid).ok_or_else(|| miette!("cannot identify notes process"))?;
  let app_pid = std::process::id();
  let app_identity = identity(app_pid).ok_or_else(|| miette!("cannot identify app process"))?;
  write_registry(
    registry,
    &format!("PID={app_pid}\nIDENTITY={app_identity}\nNOTES_PID={pid}\nNOTES_IDENTITY={child_identity}\n"),
  )?;
  for _ in 0..NOTES_STARTUP_TIMEOUT_MS.div_ceil(NOTES_POLL_INTERVAL_MS) {
    if let Some(status) = child.try_wait().into_diagnostic()? {
      return Err(miette!("NoteDiscovery exited during startup: {status}"));
    }
    if is_listening(port) {
      return Ok(());
    }
    sleep(Duration::from_millis(NOTES_POLL_INTERVAL_MS)).await;
  }
  Err(miette!(
    "NoteDiscovery did not start within {NOTES_STARTUP_TIMEOUT_MS} ms"
  ))
}
