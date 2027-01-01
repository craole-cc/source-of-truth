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
  client_action,
  client_status,
  InstallCredential,
  mint_connection_token,
  HELPER_ROUTE,
  helper_main,
  mcp_relay_main,
  PREPARATION_ROUTE,
  preparation_main,
  prepare_public_generation_main,
  stable_mcp_launcher,
  SUPERVISOR_ROUTE,
  supervisor_main,
  VERIFIER_ROUTE,
  verifier_main,
};);

/// How the local app presents itself when it starts.
pub enum OpenMode {
  /// Open a browser tab only when no browsable session is known.
  Reuse,
  /// Always open a browser tab.
  Browser,
  /// Serve without opening a browser.
  Headless,
}

/// Start the web server and manage its configured notes service until shutdown.
///
/// # Errors
/// Returns an error if startup, serving, or configuration fails.
pub async fn run() -> Result<()> {
  run_with_paths(resolve()?, None, None, false).await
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

/// Grant or revoke the local `OpenBot` account's read-only vault access.
///
/// # Errors
/// Returns an error if the owner session is unavailable or the app does not confirm the action.
pub async fn set_openbot_access(install: bool) -> Result<&'static str> {
  let paths = resolve()?;
  crate::desktop::set_openbot_access(&paths.root, &paths.run_dir, install).await
}

/// Stop the current application and start it again using the same runtime paths.
///
/// # Errors
/// Returns an error if shutdown, startup, serving, or configuration fails.
pub async fn restart() -> Result<()> {
  let paths = resolve()?;
  stop_with_paths(&paths).await?;
  run_with_paths(paths, None, None, false).await
}

/// Start the local app and open a browser on first use, optionally restarting it first.
/// # Errors
/// Returns an error if stopping, startup, or serving fails.
pub async fn open(restart: bool, tailscale: bool) -> Result<()> {
  open_local(restart, OpenMode::Reuse, None, tailscale).await
}

/// Start the local app and explicitly open a browser tab.
/// # Errors
/// Returns an error if stopping, startup, or serving fails.
pub async fn open_with_browser(restart: bool, tailscale: bool) -> Result<()> {
  open_local(restart, OpenMode::Browser, None, tailscale).await
}

/// Start the authenticated local app without opening a browser.
///
/// # Errors
/// Returns an error if stopping, startup, serving, or configuration fails.
pub async fn open_headless(restart: bool, tailscale: bool) -> Result<()> {
  open_local(restart, OpenMode::Headless, None, tailscale).await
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
  run_with_paths(paths, None, Some(config.to_path_buf()), false).await
}

/// Open the local app with an explicitly selected configuration file.
///
/// # Errors
/// Returns an error if configuration, startup, or serving fails.
pub async fn open_with_config(config: &Path, restart: bool, mode: OpenMode, tailscale: bool) -> Result<()> {
  open_local(restart, mode, Some(config.to_path_buf()), tailscale).await
}

async fn open_local(restart: bool, mode: OpenMode, config: Option<PathBuf>, tailscale: bool) -> Result<()> {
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
    println!("Local {} (Vault Search): {stable_url}", configuration::APP_NAME);
    if tailscale
      && let Some(public) = public_address(&paths.registry)
      && let Err(error) = publish_tailnet(public).await
    {
      eprintln!("Tailnet publishing skipped: {error}");
    }
    if matches!(&mode, OpenMode::Headless) || (matches!(&mode, OpenMode::Reuse) && browser_opened) {
      return Ok(());
    }
    // Probe the recorded private session before asking it for a bootstrap
    // URL: a registered app that is still starting (or a headless instance
    // that never bound the desktop listener) would otherwise surface as a
    // bare connection-refused I/O error after the URL line.
    if let Err(source) = tokio::net::TcpStream::connect(std::net::SocketAddr::V4(address)).await {
      return Err(Error::PrivateSessionUnreachable { address, source });
    }
    let url = local_web::request_open_url(address, &session).await?;
    return Desktop::open_existing(&url).await;
  }
  run_with_paths(paths, Some(mode), config, tailscale).await
}

fn public_address(registry: &Path) -> Option<SocketAddr> {
  let url = read_registry(registry).get("URL")?.clone();
  let authority = url.strip_prefix("http://")?.trim_end_matches('/');
  authority.parse().ok()
}

async fn stop_with_paths(paths: &Paths) -> Result<()> {
  supervisor::stop(&paths.registry).await?;
  stop_legacy(&paths.run_dir).await
}

/// The public site's OAuth configuration from the environment.
///
/// A provider without both client credentials is not offered; the
/// allowlists split on commas (empty allows any authenticated
/// account); the base URL is trimmed and may be absent.
fn oauth_config_from_env() -> Arc<web_topcoat::server::OAuthConfig> {
  fn provider(id: &str, secret: &str) -> Option<web_topcoat::server::OAuthProvider> {
    let (Ok(id), Ok(secret)) = (configuration::external(id), configuration::external(secret)) else {
      return None;
    };
    let (id, secret) = (id.trim(), secret.trim());
    if id.is_empty() || secret.is_empty() {
      return None;
    }
    Some(web_topcoat::server::OAuthProvider {
      client_id: id.to_owned(),
      client_secret: secret.to_owned(),
    })
  }
  fn list(key: &str) -> Vec<String> {
    configuration::external(key).map_or_else(
      |_| Vec::new(),
      |value| {
        value
          .split(',')
          .map(|item| item.trim().to_lowercase())
          .filter(|item| !item.is_empty())
          .collect()
      },
    )
  }
  Arc::new(web_topcoat::server::OAuthConfig {
    google: provider("GOOGLE_CLIENT_ID", "GOOGLE_CLIENT_SECRET"),
    github: provider("GITHUB_CLIENT_ID", "GITHUB_CLIENT_SECRET"),
    allowed_emails: list("OAUTH_ALLOWED_EMAILS"),
    allowed_github_users: list("OAUTH_ALLOWED_GITHUB_USERS"),
    base_url: configuration::external("OAUTH_BASE_URL")
      .ok()
      .map(|value| value.trim().trim_end_matches('/').to_owned())
      .filter(|value| !value.is_empty()),
  })
}

fn mail_config_from_env() -> Arc<web_topcoat::server::EmailConfig> {
  fn opt(key: &str) -> Option<String> {
    configuration::external(key)
      .ok()
      .map(|value| value.trim().to_owned())
      .filter(|value| !value.is_empty())
  }
  Arc::new(web_topcoat::server::EmailConfig {
    from: opt("MAIL_FROM"),
    host: opt("SMTP_HOST"),
    port: opt("SMTP_PORT").and_then(|value| value.parse().ok()).unwrap_or(587),
    username: opt("SMTP_USERNAME"),
    password: opt("SMTP_PASSWORD"),
    starttls: opt("SMTP_STARTTLS").is_none_or(|value| !matches!(value.to_lowercase().as_str(), "false" | "0" | "no")),
  })
}

fn projected_gate(
  notes_url: web_topcoat::server::NotesUrl,
  password: Arc<std::sync::Mutex<Option<String>>>,
) -> web_topcoat::server::NotesGate {
  web_topcoat::server::NotesGate::new(notes_url, password, oauth_config_from_env(), mail_config_from_env())
}

#[allow(clippy::too_many_lines)] // lifecycle orchestration; the sync hooks stay beside their call sites
async fn run_with_paths(
  paths: Paths,
  local_mode: Option<OpenMode>,
  config: Option<PathBuf>,
  tailscale: bool,
) -> Result<()> {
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
  let Some((url, mut owned, password)) =
    start_notes(&root, &registry, &notes_registry, &selected_vault, shutdown).await?
  else {
    return Ok(());
  };
  let notes_password = Arc::new(Mutex::new(password));
  let mut notes_identity = owned.as_ref().and_then(child_identity);
  let notes_url = Arc::new(Mutex::new(url.clone()));
  let address = listener.local_addr()?;
  let published_tailnet = start_tailnet(tailscale, address).await;
  let published = publish_registries(
    &registry,
    &notes_registry,
    address,
    pid,
    &app_identity,
    notes_identity.as_ref(),
    url.as_deref(),
  );
  let local_session = local_mode.is_some();
  let mut local_vault: Option<Arc<SetupService>> = None;
  let outcome = if let Err(error) = published {
    Err(error)
  } else {
    let deferred_root = root.clone();
    let deferred_registry = registry.clone();
    let vault = Arc::new(SetupService::new(root.clone(), config.clone()));
    local_vault = Some(vault.clone());
    if local_session {
      vault.start_sync_worker();
    }
    let deferred_vault = vault.clone();
    let deferred = wait_for_setup(deferred_root, deferred_registry, deferred_vault);
    let mut deferred = Box::pin(deferred);
    let mut waiting_for_notes =
      matches!(selected_vault, VaultSetupState::Missing { .. }) && configuration::env("NOTES_URL").is_err();
    let gate = projected_gate(notes_url.clone(), notes_password.clone());
    let public = web_topcoat::server::serve_projected(listener, gate);
    let local = async {
      match local_mode {
        Some(mode) => serve_desktop(root, &run_dir, notes_url.clone(), mode, vault, config).await,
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
            Ok(Some((new_url, child, new_password))) => {
              set_shared(&notes_password, new_password);
              notes_identity = child_identity(&child);
              if let Err(error) = publish_registries(
                &registry, &notes_registry, address, pid, &app_identity, notes_identity.as_ref(), Some(&new_url),
              ) {
                owned = Some(child);
                break Err(error);
              }
              set_shared(&notes_url, Some(new_url));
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
  if local_session && let Some(service) = &local_vault {
    let _ = service.sync_configured_vault().await;
  }
  finish_notes(owned, &notes_registry, notes_identity).await;
  stop_tailnet(published_tailnet).await;
  outcome
}

async fn stop_tailnet(port: Option<u16>) {
  if let Some(port) = port {
    withdraw_tailnet(port).await;
  }
}

async fn start_tailnet(enabled: bool, address: SocketAddr) -> Option<u16> {
  if !enabled {
    return None;
  }
  match publish_tailnet(address).await {
    Ok(()) => Some(address.port()),
    Err(error) => {
      eprintln!("Tailnet publishing skipped: {error}");
      None
    }
  }
}

async fn publish_tailnet(address: SocketAddr) -> Result<()> {
  let port = address.port();
  let target = format!("tcp://{address}");
  let args: [&str; 4] = ["serve", "--bg", &format!("--tcp={port}"), &target];
  if !run_tailscale(&args).await? {
    let user = current_user();
    eprintln!("Tailscale refused the serve config. Run once, then retry: sudo tailscale set --operator={user}");
    return Err(Error::Io {
      context: "tailscale serve failed",
      source: IOError::other("serve config denied"),
    });
  }
  println!("Published tailnet port {port} (http://{address}/)");
  Ok(())
}

async fn withdraw_tailnet(port: u16) {
  let args: [&str; 3] = ["serve", &format!("--tcp={port}"), "off"];
  let _ = run_tailscale(&args).await;
}

/// Runs `tailscale` unprivileged, then once with `sudo -n` so a warm sudo
/// session or a passwordless rule works without ever prompting in a service.
async fn run_tailscale(args: &[&str]) -> Result<bool> {
  let status = TokioCommand::new("tailscale")
    .args(args)
    .status()
    .await
    .map_err(|source| Error::Io {
      context: "could not run tailscale",
      source,
    })?;
  if status.success() {
    return Ok(true);
  }
  let elevated = TokioCommand::new("sudo")
    .arg("-n")
    .arg("tailscale")
    .args(args)
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status()
    .await;
  Ok(matches!(elevated, Ok(status) if status.success()))
}

fn current_user() -> String {
  configuration::external("USER")
    .or_else(|_| configuration::external("LOGNAME"))
    .unwrap_or_else(|_| "$USER".to_owned())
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

async fn wait_for_setup(
  root: PathBuf,
  registry: PathBuf,
  vault: Arc<SetupService>,
) -> Result<Option<(String, Child, Option<String>)>> {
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
) -> Result<Option<(Option<String>, Option<Child>, Option<String>)>> {
  let mut owned = None;
  let mut password = None;
  let url = match configuration::env("NOTES_URL") {
    Ok(url) => {
      password = configuration::external("AUTHENTICATION_PASSWORD")
        .ok()
        .filter(|value| !value.is_empty());
      (!url.is_empty()).then_some(url)
    }
    Err(VarError::NotPresent) => {
      if let VaultSetupState::Missing { .. } = selected_vault {
        if supervisor::verified_group(&read_registry(notes_registry)).is_some() {
          return Err(Error::ExistingNotesVaultMismatch);
        }
        None
      } else if let VaultSetupState::Ready { path } = selected_vault {
        let (existing_url, existing_password) = existing_notes(notes_registry, path)?;
        if let Some(url) = existing_url {
          password = existing_password;
          Some(url)
        } else {
          let Some((url, child, found_password)) = initialize_notes(root, path, registry, shutdown).await? else {
            return Ok(None);
          };
          owned = Some(child);
          password = found_password;
          Some(url)
        }
      } else {
        unreachable!()
      }
    }
    Err(source) => {
      return Err(Error::EnvironmentVariable {
        name: configuration::env_key("NOTES_URL"),
        source,
      });
    }
  };
  Ok(Some((url, owned, password)))
}

fn child_identity(child: &Child) -> Option<(u32, String)> {
  child.id().and_then(|id| identity(id).map(|token| (id, token)))
}

fn set_shared<T>(slot: &Arc<Mutex<T>>, value: T) {
  if let Ok(mut current) = slot.lock() {
    *current = value;
  }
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
  notes_url: web_topcoat::server::NotesUrl,
  mode: OpenMode,
  vault: Arc<SetupService>,
  config: Option<PathBuf>,
) -> Result<()> {
  let DesktopSession {
    listener,
    credentials,
    opened,
  } = DesktopSession::bind(&root, run_dir).await?;
  let address = listener.local_addr()?;
  println!("Local {} (Vault Search): http://{address}/", configuration::APP_NAME);
  let _ = vault.status().await;
  // §6: per-entry/per-visibility grants and the audit trail ride
  // stores beside the config file — grants written by the CLI and
  // sharing page, the trail appended by this decorator.
  let mut store: Guarded<dyn Store> = Guarded::new(vault.clone());
  if let Some(path) = configuration::grants_path(config.as_deref()) {
    store = store.with_grant_store(api::grants::GrantStore::at(path));
  }
  if let Some(path) = configuration::audit_path(config.as_deref()) {
    store = store.with_audit(api::audit::AuditLog::at(path));
  }
  let server = local_web::serve_on_dynamic(listener, notes_url, vault, store, credentials.clone(), config);
  let opened_credentials = credentials.clone();
  let opened_path = opened.clone();
  let mark_opened = async move {
    opened_credentials.browser_opened().await;
    if let Err(error) = write_registry(&opened_path, "OPENED=1\n") {
      eprintln!("Could not save browser launch state: {error}");
    }
    pending().await
  };
  if matches!(&mode, OpenMode::Headless) {
    if configuration::env("DOCKER").ok().as_deref() == Some("1")
      && let Some(url) = credentials.open_url(address)
    {
      println!("Docker private {}: {url}", configuration::APP_NAME);
      println!("Open this URL once, then use the private browser session.");
    }
    tokio::spawn(mark_opened);
    return server.await.map_err(Into::into);
  }
  if matches!(&mode, OpenMode::Reuse) && opened.is_file() {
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
  if let Err(error) = set_permissions(run_dir, Permissions::from_mode(0o700))
    && error.kind() != ErrorKind::PermissionDenied
  {
    return Err(error.into());
  }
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
  let host = Ipv4Addr::LOCALHOST;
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
