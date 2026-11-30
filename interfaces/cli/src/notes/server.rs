use {
  super::config::notes_config,
  crate::{
    proc::{
      identity,
      is_listening,
      signal,
    },
    registry::write_registry,
  },
  miette::{
    Context,
    IntoDiagnostic,
    Result,
    miette,
  },
  std::{
    env,
    fs,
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
pub(crate) async fn start_notes(root: &Path, registry: &Path) -> Result<(String, Child)> {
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
  let home = env::var_os("HOME").ok_or_else(|| miette!("HOME is not set"))?;
  let state = env::var_os("SOT_STATE_DIR")
    .map(PathBuf::from)
    .unwrap_or_else(|| PathBuf::from(home).join(".local/state/sot/notediscovery"));
  let port = (8000..=8020)
    .find(|p| StdListener::bind((Ipv4Addr::LOCALHOST, *p)).is_ok())
    .ok_or_else(|| miette!("no free notes port between 8000 and 8020"))?;
  let (_, environment) = notes_config(root, &state, port)?;
  let python = env::var_os("NOTEDISCOVERY_PYTHON").unwrap_or_else(|| "python3".into());
  let mut command = Command::new(python);
  command
    .current_dir(src)
    .envs(environment)
    .env("PORT", port.to_string())
    .env("NOTES_DIR", root.join("library/public"))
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
  let pid = child.id().ok_or_else(|| miette!("notes process has no PID"))?;
  let child_identity = identity(pid).ok_or_else(|| miette!("cannot identify notes process"))?;
  let app_pid = std::process::id();
  let app_identity = identity(app_pid).ok_or_else(|| miette!("cannot identify app process"))?;
  write_registry(
    registry,
    &format!("PID={app_pid}\nIDENTITY={app_identity}\nNOTES_PID={pid}\nNOTES_IDENTITY={child_identity}\n"),
  )?;
  for _ in 0..300 {
    if is_listening(port) {
      return Ok((format!("http://127.0.0.1:{port}/"), child));
    }
    if let Some(status) = child.try_wait().into_diagnostic()? {
      return Err(miette!("NoteDiscovery exited during startup: {status}"));
    }
    sleep(Duration::from_millis(100)).await;
  }
  if identity(pid).as_ref() == Some(&child_identity) {
    let _ = signal(pid);
  }
  let _ = child.wait().await;
  Err(miette!("NoteDiscovery did not start within 30 seconds"))
}
