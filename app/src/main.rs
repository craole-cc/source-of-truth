use {
  miette::{
    Context,
    IntoDiagnostic,
    Result,
    miette,
  },
  serde_json::json,
  sot_configuration::server_port,
  sot_web_topcoat::serve_on,
  serde_json::json,
  std::{
    collections::HashMap,
    env,
    fs,
    io,
    net::{
      Ipv4Addr,
      SocketAddrV4,
      TcpListener as StdListener,
      TcpStream,
    },
    os::unix::{
      fs::PermissionsExt,
      process::CommandExt,
    },
    path::{
      Path,
      PathBuf,
    },
    process::Stdio,
    time::Duration,
  },
  tokio::{
    net::TcpListener,
    process::{
      Child,
      Command,
    },
    time::sleep,
  },
};

/*
TODO: make this modular, meaning create the files and move the below function appropriatly
src/
├── main.rs              # thin: arg parsing, wiring, tokio::main
├── cli.rs               # Command enum (Stop/Restart/Run/Help) + parsing
├── paths.rs             # root, cache, run_dir, registry paths
├── proc.rs              # identity, ps_field, command, signal, is_listening
├── registry.rs          # read/write, RegistryGuard, matches, kv type
├── supervisor.rs        # stop, stop_legacy, verified_group, existing_notes
├── notes/
│   ├── mod.rs           # re-exports
│   ├── config.rs        # notes_config, read_settings, setting, enabled
│   └── server.rs        # start_notes, spawn + readiness loop
└── app.rs               # the run loop from main (bind, serve_on, teardown)
 */

fn identity(pid: u32) -> Option<String> {
  if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
    let fields: Vec<_> = stat.rsplit_once(") ")?.1.split_whitespace().collect();
    if fields.first()? == &"Z" {
      return None;
    }
    return Some(fields.get(19)?.to_string());
  }
  let state = ps_field(pid, "stat=")?;
  if state.starts_with('Z') {
    return None;
  }
  ps_field(pid, "lstart=")
}
fn ps_field(pid: u32, field: &str) -> Option<String> {
  let output = std::process::Command::new("ps")
    .args(["-o", field, "-p", &pid.to_string()])
    .output()
    .ok()?;
  if !output.status.success() {
    return None;
  }
  let value = String::from_utf8(output.stdout).ok()?.trim().to_owned();
  (!value.is_empty()).then_some(value)
}
fn read_registry(path: &Path) -> HashMap<String, String> {
  fs::read_to_string(path)
    .unwrap_or_default()
    .lines()
    .filter_map(|line| {
      line
        .split_once('=')
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
    })
    .collect()
}
fn write_registry(path: &Path, content: &str) -> Result<()> {
  use std::{
    io::Write,
    os::unix::fs::OpenOptionsExt,
  };
  let temp = path.with_extension(format!("tmp-{}", std::process::id()));
  let mut file = fs::OpenOptions::new()
    .write(true)
    .create_new(true)
    .mode(0o600)
    .open(&temp)
    .into_diagnostic()?;
  let result = (|| -> io::Result<()> {
    file.write_all(content.as_bytes())?;
    fs::rename(&temp, path)
  })();
  if result.is_err() {
    let _ = fs::remove_file(&temp);
  }
  result.into_diagnostic()
}
fn command(pid: u32) -> Option<String> {
  match fs::read(format!("/proc/{pid}/cmdline")) {
    Ok(bytes) => Some(String::from_utf8_lossy(&bytes).replace('\0', " ").trim_end().to_owned()),
    Err(_) => ps_field(pid, "args="),
  }
}
struct RegistryGuard {
  path: PathBuf,
  pid: u32,
}
impl Drop for RegistryGuard {
  fn drop(&mut self) {
    if matches(&read_registry(&self.path), "PID", "IDENTITY") == Some(self.pid) {
      let _ = fs::remove_file(&self.path);
    }
  }
}
fn matches(reg: &HashMap<String, String>, pid_key: &str, identity_key: &str) -> Option<u32> {
  let pid = reg.get(pid_key)?.parse::<u32>().ok()?;
  if pid <= 1 || identity(pid).as_ref() != reg.get(identity_key) {
    return None;
  }
  Some(pid)
}
fn is_listening(port: u16) -> bool {
  TcpStream::connect_timeout(
    &SocketAddrV4::new(Ipv4Addr::LOCALHOST, port).into(),
    Duration::from_millis(200),
  )
  .is_ok()
}
fn verified_group(reg: &HashMap<String, String>) -> Option<u32> {
  let group = matches(reg, "PGID", "GROUP_IDENTITY")?;
  if command(group).as_ref() != reg.get("GROUP_COMMAND") {
    return None;
  }
  let pgid = if let Ok(stat) = fs::read_to_string(format!("/proc/{group}/stat")) {
    stat
      .rsplit_once(") ")?
      .1
      .split_whitespace()
      .nth(2)?
      .parse::<u32>()
      .ok()?
  } else {
    ps_field(group, "pgid=")?.parse::<u32>().ok()?
  };
  if pgid != group {
    return None;
  }
  let pid = reg.get("PID").and_then(|v| v.parse::<u32>().ok())?;
  if identity(pid).is_some()
    && (matches(reg, "PID", "IDENTITY").is_none() || command(pid).as_ref() != reg.get("COMMAND"))
  {
    return None;
  }
  Some(group)
}
fn existing_notes(path: &Path) -> Option<String> {
  let reg = read_registry(path);
  let port = reg.get("PORT")?.parse().ok()?;
  verified_group(&reg)?;
  if !is_listening(port) {
    return None;
  }
  Some(reg.get("URL")?.clone())
}
async fn stop_legacy(run_dir: &Path) -> Result<()> {
  let web_path = run_dir.join("web.env");
  if !web_path.exists() {
    return Ok(());
  }
  let web = read_registry(&web_path);
  if let Some(group) = verified_group(&web) {
    let status = std::process::Command::new("kill")
      .args(["-TERM", "--", &format!("-{group}")])
      .status()
      .into_diagnostic()?;
    if !status.success() && identity(group).is_some() {
      return Err(miette!("failed to stop previous web server"));
    }
    if let Some(pid) = matches(&web, "PID", "IDENTITY") {
      signal(pid)?;
    }
    for _ in 0..100 {
      if identity(group).is_none() {
        break;
      }
      sleep(Duration::from_millis(100)).await;
    }
    if identity(group).is_some() {
      return Err(miette!("previous web server did not stop"));
    }
  }
  let owner_path = run_dir.join("web.env.notes");
  let owner = read_registry(&owner_path);
  let notes_path = run_dir.join("notediscovery.env");
  let notes = read_registry(&notes_path);
  if owner.contains_key("PID") && owner.get("PID") == notes.get("PID") && owner.get("IDENTITY") == notes.get("IDENTITY")
  {
    if let Some(group) = verified_group(&notes) {
      let status = std::process::Command::new("kill")
        .args(["-TERM", "--", &format!("-{group}")])
        .status()
        .into_diagnostic()?;
      if !status.success() && identity(group).is_some() {
        return Err(miette!("failed to stop previous notes server"));
      }
      if let Some(pid) = matches(&notes, "PID", "IDENTITY") {
        signal(pid)?;
      }
    }
    let _ = fs::remove_file(notes_path);
  }
  let _ = fs::remove_file(owner_path);
  let _ = fs::remove_file(web_path);
  Ok(())
}
fn signal(pid: u32) -> Result<()> {
  let status = std::process::Command::new("kill")
    .args(["-TERM", &pid.to_string()])
    .status()
    .into_diagnostic()?;
  if !status.success() && identity(pid).is_some() {
    return Err(miette!("failed to stop process {pid}"));
  }
  Ok(())
}
async fn stop(path: &Path) -> Result<()> {
  let reg = read_registry(path);
  if let Some(pid) = matches(&reg, "PID", "IDENTITY") {
    signal(pid)?;
    for _ in 0..100 {
      if identity(pid).is_none() {
        break;
      }
      sleep(Duration::from_millis(100)).await;
    }
    if identity(pid).is_some() {
      return Err(miette!("application did not stop"));
    }
  }
  if let Some(pid) = matches(&reg, "NOTES_PID", "NOTES_IDENTITY") {
    signal(pid)?;
    let notes = path.with_file_name("notediscovery.env");
    let entry = read_registry(&notes);
    if entry.get("PID") == reg.get("NOTES_PID") && entry.get("IDENTITY") == reg.get("NOTES_IDENTITY") {
      let _ = fs::remove_file(notes);
    }
  }
  if path.exists() {
    fs::remove_file(path).into_diagnostic()?;
  }
  Ok(())
}
fn private_dir(path: &Path) -> Result<()> {
  fs::create_dir_all(path).into_diagnostic()?;
  fs::set_permissions(path, fs::Permissions::from_mode(0o700)).into_diagnostic()?;
  Ok(())
}
fn read_settings(path: &Path) -> Result<HashMap<String, String>> {
  if path.is_symlink() {
    return Err(miette!("refusing symlinked notes environment file"));
  }
  let mut result = HashMap::new();
  match fs::read_to_string(path) {
    Ok(text) => {
      for line in text.lines() {
        if let Some((key, value)) = line.split_once('=')
          && matches!(
            key,
            "AUTHENTICATION_SECRET_KEY" | "AUTHENTICATION_PASSWORD" | "AUTHENTICATION_ENABLED" | "MCP_ENABLED"
          )
        {
          result.insert(
            key.to_owned(),
            value.trim().trim_matches('"').trim_matches('\'').to_owned(),
          );
        }
      }
    }
    Err(error) if error.kind() == io::ErrorKind::NotFound => (),
    Err(error) => return Err(error).into_diagnostic(),
  }
  Ok(result)
}
fn setting(settings: &HashMap<String, String>, key: &str) -> Option<String> {
  env::var(key).ok().or_else(|| settings.get(key).cloned())
}
fn enabled(value: &str) -> bool {
  matches!(value.to_ascii_lowercase().as_str(), "1" | "true" | "yes")
}
fn notes_config(root: &Path, state: &Path, port: u16) -> Result<(PathBuf, HashMap<String, String>)> {
  let root = root.canonicalize().into_diagnostic()?;
  let notes = root.join("library/public").canonicalize().into_diagnostic()?;
  if notes != root.join("library/public") {
    return Err(miette!("public notes directory must not be a symlink"));
  }
  private_dir(state)?;
  let state = state.canonicalize().into_diagnostic()?;
  if state.starts_with(&root) {
    return Err(miette!("notes state must be outside the repository"));
  }
  let plugins = state.join("plugins");
  private_dir(&plugins)?;
  let plugins = plugins.canonicalize().into_diagnostic()?;
  if plugins.starts_with(&root) {
    return Err(miette!("notes plugins must be outside the repository"));
  }
  let env_file = state.join("notediscovery.env");
  let settings = read_settings(&env_file)?;
  let secret = match setting(&settings, "AUTHENTICATION_SECRET_KEY").filter(|v| !v.is_empty()) {
    Some(value) => value,
    None => {
      use std::io::{
        Read,
        Write,
      };
      let mut bytes = [0u8; 32];
      fs::File::open("/dev/urandom")
        .into_diagnostic()?
        .read_exact(&mut bytes)
        .into_diagnostic()?;
      let secret: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
      use std::os::unix::fs::OpenOptionsExt;
      let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&env_file)
        .into_diagnostic()?;
      writeln!(file, "\nAUTHENTICATION_SECRET_KEY={secret}").into_diagnostic()?;
      secret
    }
  };
  if env_file.exists() {
    fs::set_permissions(&env_file, fs::Permissions::from_mode(0o600)).into_diagnostic()?;
  }
  let auth = enabled(&setting(&settings, "AUTHENTICATION_ENABLED").unwrap_or_default());
  let password = setting(&settings, "AUTHENTICATION_PASSWORD").unwrap_or_default();
  if auth && password.is_empty() {
    return Err(miette!(
      "set AUTHENTICATION_PASSWORD before enabling notes authentication"
    ));
  }
  let mcp = enabled(&setting(&settings, "MCP_ENABLED").unwrap_or_default());
  let origin = format!("http://127.0.0.1:{port}");
  let config = json!({"app":{"name":"NoteDiscovery"}, "server":{"host":"127.0.0.1","port":port,"reload":false,"allowed_origins":[origin],"debug":false,"share_public_origin":""}, "storage":{"notes_dir":notes,"plugins_dir":plugins}, "search":{"enabled":true}, "ui":{"default_theme":"light","autosave_delay_ms":1000}, "authentication":{"enabled":auth,"password":"","secret_key":secret,"session_max_age":604800,"api_key":""}, "mcp":{"enabled":mcp}});
  let config_file = state.join("config.json");
  if config_file.is_symlink() {
    return Err(miette!("refusing symlinked notes config"));
  }
  use std::{
    io::Write,
    os::unix::fs::OpenOptionsExt,
  };
  let mut file = fs::OpenOptions::new()
    .write(true)
    .create(true)
    .truncate(true)
    .mode(0o600)
    .open(&config_file)
    .into_diagnostic()?;
  file.write_all(config.to_string().as_bytes()).into_diagnostic()?;
  fs::set_permissions(&config_file, fs::Permissions::from_mode(0o600)).into_diagnostic()?;
  let mut environment = HashMap::new();
  environment.insert("AUTHENTICATION_ENABLED".to_owned(), auth.to_string());
  environment.insert("AUTHENTICATION_PASSWORD".to_owned(), password);
  environment.insert("MCP_ENABLED".to_owned(), mcp.to_string());
  environment.insert(
    "NOTEDISCOVERY_CONFIG".to_owned(),
    config_file.to_string_lossy().into_owned(),
  );
  Ok((config_file, environment))
}
async fn start_notes(root: &Path, registry: &Path) -> Result<(String, Child)> {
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
#[tokio::main]
async fn main() -> Result<()> {
  let root = env::var_os("PRJ_ROOT").map(PathBuf::from).unwrap_or_else(|| {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
      .parent()
      .expect("workspace root")
      .to_path_buf()
  });
  let root = root.canonicalize().into_diagnostic()?;
  let cache = env::var_os("PRJ_CACHE")
    .map(PathBuf::from)
    .unwrap_or_else(|| root.join(".cache"));
  let run_dir = cache.join("run");
  private_dir(&run_dir)?;
  let registry = run_dir.join("app.env");
  match env::args().nth(1).as_deref() {
    Some("--stop") => {
      stop(&registry).await?;
      stop_legacy(&run_dir).await?;
      println!("Stopped Source of Truth");
      return Ok(());
    }
    Some("--restart") => {
      stop(&registry).await?;
      stop_legacy(&run_dir).await?;
    }
    Some("--help") => {
      println!("Usage: cargo run -- [--restart | --stop | --help]");
      return Ok(());
    }
    Some(other) => return Err(miette!("unknown option: {other}")),
    None => {
      if matches(&read_registry(&registry), "PID", "IDENTITY").is_some() {
        return Err(miette!("Source of Truth is already running; use --restart"));
      }
      if registry.exists() {
        stop(&registry).await?;
      }
    }
  }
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
