//! Client configuration and local autostart controls for the private vault.

use {
  crate::__internal::prelude::*,
  serde_json::{
    Map,
    Value,
    json,
  },
  std::{
    os::unix::fs::{
      MetadataExt,
      OpenOptionsExt,
      PermissionsExt,
    },
    process::Command,
    sync::{
      Mutex,
      OnceLock,
      mpsc,
    },
    thread,
    time::Duration,
  },
  web_shared::content::{
    ConnectClient,
    ConnectClientPhase,
    ConnectClientStatus,
    LocalServicePhase,
    LocalServiceStatus,
  },
};

const CLIENTS: [ConnectClient; 5] = [
  ConnectClient::Codex,
  ConnectClient::Pi,
  ConnectClient::Hermes,
  ConnectClient::Copilot,
  ConnectClient::Vscode,
];
static ACTION_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

pub(super) fn client_statuses(root: &Path, launcher: Option<&Path>) -> Vec<ConnectClientStatus> {
  CLIENTS
    .into_iter()
    .map(|client| client_status(root, launcher, client))
    .collect()
}

/// Credential written into a client configuration on install (§4.2).
#[derive(Clone, Debug)]
pub enum InstallCredential {
  /// Inject this opaque token unchanged.
  Provided(String),
  /// Mint a token named after the client into `tokens_path` first.
  Mint { tokens_path: PathBuf, scopes: api::Scopes },
  /// Write no `env` block.
  None,
}

/// Connect or disconnect a client (§4.2).
///
/// Install writes the stable launcher into the client's own file (or
/// home-manager settings) with `credential` as `{ENV_PREFIX}_TOKEN` on every
/// broker request; remove deletes an entry this page owns.
///
/// # Errors
/// Returns an error when the client is unavailable, an entry with this server
/// name already exists, the launcher is missing or relative, or the
/// configuration file could not be written, or a minted token could not be
/// stored.
pub fn client_action(
  root: &Path,
  launcher: Option<&Path>,
  client: ConnectClient,
  install: bool,
  credential: InstallCredential,
) -> StdResult<String, String> {
  let lock = ACTION_LOCK.get_or_init(|| Mutex::new(()));
  let _guard = lock.lock().map_err(|poisoned| {
    drop(poisoned);
    Error::ClientConfigLock.web_message()
  })?;
  let status = client_status(root, launcher, client);
  if install {
    match status.phase {
      ConnectClientPhase::Installed => {
        return Ok(format!("{} already has the vault connection.", client_label(client)));
      }
      ConnectClientPhase::Conflict | ConnectClientPhase::InvalidConfig | ConnectClientPhase::Unavailable => {
        return Err(status.detail);
      }
      ConnectClientPhase::Ready => {}
    }
    let launcher =
      launcher.ok_or_else(|| "Open Vault Search and wait for index setup before connecting a client.".to_owned())?;
    if !launcher.is_absolute() {
      return Err("The local MCP launcher path is not absolute.".into());
    }
    // The credential is minted only here — after the phase checks above — so
    // a refused install never revokes a token a client is already using.
    let (token, minted_id) = match credential {
      InstallCredential::Provided(opaque) => (Some(opaque), None),
      InstallCredential::Mint { tokens_path, scopes } => {
        let label = scopes.to_string();
        let minted = mint_connection_token(Some(&tokens_path), client.id(), scopes)?;
        eprintln!("minted token {} ({}, {label})", minted.id, client.id());
        (Some(minted.opaque), Some(minted.id))
      }
      InstallCredential::None => (None, None),
    };
    install_client(root, client, launcher, token.as_deref())?;
    let verified = client_status(root, Some(launcher), client);
    if verified.phase != ConnectClientPhase::Installed {
      return Err(format!(
        "The client command returned, but {} configuration could not be verified: {}",
        client_label(client),
        verified.detail
      ));
    }
    let message = format!(
      "{} is connected to the read-only vault. Restart or reload that client if it was already running.",
      client_label(client)
    );
    Ok(match minted_id {
      Some(id) => format!("{message} (minted token {id})"),
      None => message,
    })
  } else {
    match status.phase {
      ConnectClientPhase::Installed if status.removable => {
        let name = status.entry_name.as_deref().unwrap_or_else(|| server_name(client));
        let launcher = launcher.ok_or_else(|| "Open Vault Search before disconnecting a client.".to_owned())?;
        remove_client(root, client, name, launcher)?;
      }
      ConnectClientPhase::Installed => {
        if status.managed {
          return Err(
            "Home Manager owns the Hermes connection. Remove it from the declarative MCP server settings, activate Home Manager, then reload MCP in Hermes."
              .into(),
          );
        }
        return Err(format!(
          "{} is already connected from another configuration scope; this page left it unchanged.",
          client_label(client)
        ));
      }
      ConnectClientPhase::Conflict | ConnectClientPhase::InvalidConfig | ConnectClientPhase::Unavailable => {
        return Err(status.detail);
      }
      ConnectClientPhase::Ready => return Ok(format!("{} does not have this vault connection.", client_label(client))),
    }
    Ok(format!("Removed the vault connection from {}.", client_label(client)))
  }
}

pub(super) fn service_status(root: &Path) -> LocalServiceStatus {
  if !root.join("Cargo.toml").is_file() {
    return service_unsupported("The desktop autostart helper is not available in this checkout.");
  }
  let result = Command::new("cargo")
    .args(["run", "-q", "--locked", "-p", "xtask", "--bin", "web-service", "--"])
    .current_dir(root)
    .env("PRJ_ROOT", root)
    .arg("status")
    .arg("--json")
    .output();
  let Ok(result) = result else {
    return service_unsupported("Could not inspect desktop autostart on this system.");
  };
  if !result.status.success() {
    return service_unsupported(&String::from_utf8_lossy(&result.stderr));
  }
  let Ok(value) = serde_json::from_slice::<Value>(&result.stdout) else {
    return service_unsupported("The desktop autostart helper returned an invalid status.");
  };
  if value.get("supported").and_then(Value::as_bool) != Some(true) {
    return service_unsupported(
      value
        .get("detail")
        .and_then(Value::as_str)
        .unwrap_or("Desktop autostart is not supported on this system."),
    );
  }
  if value.get("installed").and_then(Value::as_bool) != Some(true) {
    return LocalServiceStatus {
      phase: LocalServicePhase::Disabled,
      enabled: false,
      active: false,
      detail: "Autostart is not installed. Enable it to launch quietly at the next desktop sign-in.".into(),
    };
  }
  let enabled = value.get("enabled").and_then(Value::as_bool) == Some(true);
  let active = value.get("active").and_then(Value::as_bool) == Some(true);
  LocalServiceStatus {
    phase: if active {
      LocalServicePhase::Active
    } else if enabled {
      LocalServicePhase::Enabled
    } else {
      LocalServicePhase::Disabled
    },
    enabled,
    active,
    detail: if active {
      "The local service is running. Disabling autostart will leave it running until you stop it.".into()
    } else if enabled {
      "Autostart is enabled. The service starts at the next desktop sign-in.".into()
    } else {
      "Autostart is disabled. The service starts at the next desktop sign-in only after you enable it.".into()
    },
  }
}

pub(super) fn service_action(root: &Path, enable: bool) -> StdResult<String, String> {
  if !root.join("Cargo.toml").is_file() {
    return Err("The desktop autostart helper is not available in this checkout.".into());
  }
  let action = if enable { "enable" } else { "disable" };
  let result = Command::new("cargo")
    .args(["run", "-q", "--locked", "-p", "xtask", "--bin", "web-service", "--"])
    .current_dir(root)
    .env("PRJ_ROOT", root)
    .arg(action)
    .output()
    .map_err(|source| Error::DesktopAutostartUpdate { source }.web_message())?;
  if result.status.success() {
    return Ok(if enable {
      "Autostart is enabled. The local service starts quietly at the next desktop sign-in; this session stays open."
        .into()
    } else {
      "Autostart is disabled. The current local service stays open until its normal stop or desktop sign-out.".into()
    });
  }
  Err(concise_command_output(
    &result.stdout,
    &result.stderr,
    "could not update desktop autostart",
  ))
}

#[must_use]
pub fn client_status(root: &Path, launcher: Option<&Path>, client: ConnectClient) -> ConnectClientStatus {
  match client {
    ConnectClient::OpenBot => unavailable(client, "OpenBot is managed by the vault service.", ""),
    ConnectClient::Codex => status_toml(root, launcher, client, codex_config_path()),
    ConnectClient::Pi => status_json(root, launcher, client, "pi", pi_config_path()),
    ConnectClient::Copilot => status_json(root, launcher, client, "copilot", copilot_config_path()),
    // The portable Copilot-format workspace file: `.mcp.json` at the workspace root.
    ConnectClient::Vscode => status_json(root, launcher, client, "code", Some(root.join(".mcp.json"))),
    ConnectClient::Hermes => status_hermes(root, launcher),
  }
}

fn status_json(
  root: &Path,
  launcher: Option<&Path>,
  client: ConnectClient,
  command: &str,
  path: Option<PathBuf>,
) -> ConnectClientStatus {
  let Some(path) = path else {
    return unavailable(client, "HOME is not set.", "");
  };
  if client != ConnectClient::Copilot && !available(command) {
    return unavailable(
      client,
      &format!("{command} is not installed. Use the configuration snippet below or install the client first."),
      &path,
    );
  }
  let key = "mcpServers";
  let mut paths = vec![(path.clone(), true)];
  if client == ConnectClient::Pi {
    let project_config = root.join(".pi/mcp.json");
    if project_config.is_file() {
      paths.push((project_config, false));
    }
  }
  for (current, removable) in paths {
    let parsed = match read_json_config(&current) {
      Ok(None) => None,
      Ok(Some(value)) => Some(value),
      Err(error) => return invalid_config(client, &current, &error),
    };
    let Some(value) = parsed else { continue };
    let servers = match value.get(key) {
      Some(Value::Object(servers)) => servers,
      Some(_) => return invalid_config(client, &current, "the `mcpServers` value must be a JSON object"),
      None => continue,
    };
    match servers.get(server_name(client)) {
      Some(entry) if json_entry_matches(client, entry, launcher) => {
        let mut status = installed(client, &current, server_name(client));
        status.removable = removable;
        if !removable {
          status.detail =
            "The same connection is configured for this project. The user-level config was left unchanged.".into();
        }
        return status;
      }
      Some(_) => {
        return conflict(
          client,
          &current,
          &format!(
            "A different server already uses the `{}` name. Nothing was changed.",
            server_name(client)
          ),
        );
      }
      None => {
        if let Some(entry_name) = matching_json_entry(servers, client, launcher) {
          let mut status = installed(client, &current, entry_name);
          status.removable = removable;
          status.detail = format!("The same vault launcher is already configured as `{entry_name}`.");
          return status;
        }
      }
    }
  }
  ready(client, &path, "Ready to add a user-level read-only connection.")
}

fn status_toml(
  root: &Path,
  launcher: Option<&Path>,
  client: ConnectClient,
  path: Option<PathBuf>,
) -> ConnectClientStatus {
  let Some(path) = path else {
    return unavailable(client, "HOME is not set.", "");
  };
  let mut paths = vec![path.clone()];
  let project_config = root.join(".codex/config.toml");
  if project_config.is_file() {
    paths.push(project_config);
  }
  let mut ready_status = ready(client, &path, "Ready to add a user-level read-only connection.");
  for current in paths {
    let config = match read_toml_config(&current) {
      Ok(config) => config,
      Err(error) => return invalid_config(client, &current, &error),
    };
    let Some(servers) = config.get("mcp_servers").and_then(toml::Value::as_table) else {
      continue;
    };
    let name = server_name(client);
    match servers.get(name) {
      None => {}
      Some(entry) if toml_entry_matches(entry, launcher) => {
        let mut status = installed(client, &current, name);
        status.removable = current == path;
        status.detail = if current == path {
          "The user-level connection is installed.".into()
        } else {
          "The connection is already configured for this project. The user-level config was left unchanged.".into()
        };
        return status;
      }
      Some(_) => {
        return conflict(
          client,
          &current,
          &format!("A different server already uses the `{name}` name. Nothing was changed."),
        );
      }
    }
    if let Some((entry_name, _)) = servers.iter().find(|(_, entry)| toml_entry_matches(entry, launcher)) {
      let mut status = installed(client, &current, entry_name);
      status.removable = current == path;
      status.detail = format!("The same vault launcher is already configured as `{entry_name}`.");
      return status;
    }
    ready_status.config_path = current.display().to_string();
  }
  ready_status
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
fn status_hermes(root: &Path, launcher: Option<&Path>) -> ConnectClientStatus {
  if !available("hermes") {
    return unavailable(
      ConnectClient::Hermes,
      "hermes is not installed. Use the configuration snippet below or install Hermes first.",
      hermes_config_fallback_path().unwrap_or_default(),
    );
  }
  let path = match hermes_config_path() {
    Ok(path) => path,
    Err(error) => {
      return invalid_config(
        ConnectClient::Hermes,
        &hermes_config_fallback_path().unwrap_or_default(),
        &error,
      );
    }
  };
  if let Err(error) = inspect_config_path(&path) {
    return invalid_config(ConnectClient::Hermes, &path, &error);
  }
  let managed = match hermes_home_manager_managed(&path) {
    Ok(managed) => managed,
    Err(error) => return invalid_config(ConnectClient::Hermes, &path, &error),
  };
  let prefix = format!("mcp_servers.{}", server_name(ConnectClient::Hermes));
  let entry = match hermes_config_json(root, &prefix) {
    Ok(value) => value,
    Err(error) => return invalid_config(ConnectClient::Hermes, &path, &error),
  };
  let Some(entry) = entry else {
    if managed {
      let mut status = unavailable(
        ConnectClient::Hermes,
        &format!(
          "Home Manager owns this Hermes config, and no {} MCP entry is configured in the active profile.",
          configuration::APP_NAME
        ),
        &path,
      );
      status.managed = true;
      return status;
    }
    return ready(
      ConnectClient::Hermes,
      &path,
      "Ready to add a user-level read-only connection.",
    );
  };
  let Some(command) = entry.get("command").and_then(Value::as_str) else {
    return with_managed(
      conflict(
        ConnectClient::Hermes,
        &path,
        &format!(
          "A Hermes server already uses the `{}` name. Nothing was changed.",
          configuration::MCP_SERVER_JSON_ID
        ),
      ),
      managed,
    );
  };
  if launcher.is_none_or(|launcher| command.trim() != launcher.to_string_lossy()) {
    return with_managed(
      conflict(
        ConnectClient::Hermes,
        &path,
        &format!(
          "A different server already uses the `{}` name. Nothing was changed.",
          configuration::MCP_SERVER_JSON_ID
        ),
      ),
      managed,
    );
  }
  if entry.get("url").is_some() {
    return with_managed(
      conflict(
        ConnectClient::Hermes,
        &path,
        "The configured server uses a different transport. This page left it unchanged.",
      ),
      managed,
    );
  }
  let status = match entry.get("args") {
    None => installed(ConnectClient::Hermes, &path, server_name(ConnectClient::Hermes)),
    Some(Value::Array(args)) if args.is_empty() => {
      installed(ConnectClient::Hermes, &path, server_name(ConnectClient::Hermes))
    }
    Some(_) => conflict(
      ConnectClient::Hermes,
      &path,
      "The configured server uses additional arguments. This page left it unchanged.",
    ),
  };
  if managed && status.phase == ConnectClientPhase::Installed {
    let mut status = status;
    status.removable = false;
    status.detail = "The read-only vault connection is declared through Home Manager.".into();
    status.managed = true;
    status
  } else {
    with_managed(status, managed)
  }
}

fn hermes_home_manager_managed(config_path: &Path) -> StdResult<bool, String> {
  let marker = config_path
    .parent()
    .ok_or_else(|| "Hermes configuration has no parent directory".to_owned())?
    .join(".managed");
  let metadata = match fs::symlink_metadata(&marker) {
    Ok(metadata) => metadata,
    Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
    Err(error) => return Err(format!("could not inspect Hermes ownership marker: {error}")),
  };
  if metadata.file_type().is_symlink()
    || !metadata.is_file()
    || metadata.uid() != rustix::process::geteuid().as_raw()
    || metadata.len() > 1024
  {
    return Err("Hermes ownership marker is not a safe owner-controlled file".into());
  }
  let marker_text =
    fs::read_to_string(&marker).map_err(|error| format!("could not read Hermes ownership marker: {error}"))?;
  let marker_text = marker_text.trim();
  Ok(marker_text == "home-manager" || marker_text.starts_with("home-manager/"))
}

const fn with_managed(mut status: ConnectClientStatus, managed: bool) -> ConnectClientStatus {
  status.managed = managed;
  status
}

fn hermes_config_json(root: &Path, key: &str) -> StdResult<Option<Value>, String> {
  let result = Command::new("hermes")
    .args(["config", "get", key, "--json"])
    .current_dir(root)
    .output()
    .map_err(|error| format!("could not inspect Hermes configuration: {error}"))?;
  if result.status.success() {
    return serde_json::from_slice(&result.stdout)
      .map(Some)
      .map_err(|error| format!("Hermes returned invalid JSON configuration: {error}"));
  }
  let stdout = String::from_utf8_lossy(&result.stdout);
  let stderr = String::from_utf8_lossy(&result.stderr);
  if stdout.contains("Config key not set") || stderr.contains("Config key not set") {
    return Ok(None);
  }
  Err(concise_command_output(
    &result.stdout,
    &result.stderr,
    "could not read Hermes configuration",
  ))
}

fn install_client(root: &Path, client: ConnectClient, launcher: &Path, token: Option<&str>) -> StdResult<(), String> {
  match client {
    ConnectClient::OpenBot => Err("OpenBot is managed by the vault service.".into()),
    ConnectClient::Copilot | ConnectClient::Pi => install_json_client(client, launcher, token),
    ConnectClient::Vscode => write_json_client(&root.join(".mcp.json"), client, launcher, token),
    ConnectClient::Codex => {
      let config = codex_config_path().ok_or_else(|| "HOME is not set.".to_owned())?;
      write_codex_config(&config, launcher, token)
    }
    ConnectClient::Hermes => {
      let config = hermes_config_path()?;
      install_hermes_client(&config, launcher, token)
    }
  }
}

fn install_hermes_client(config: &Path, launcher: &Path, token: Option<&str>) -> StdResult<(), String> {
  if hermes_home_manager_managed(config)? {
    return Err(format!(
      "Home Manager owns this Hermes config. Add the {} entry to your declared Hermes MCP servers and activate Home Manager.",
      configuration::APP_NAME
    ));
  }
  ensure_config_parent(config)?;
  // Verify with the very credential the config is about to carry (§4.2).
  verify_hermes_launcher(launcher, token)?;
  let path = launcher.to_string_lossy().to_string();
  let key = format!("mcp_servers.{}.command", server_name(ConnectClient::Hermes));
  run_client(
    "hermes",
    ["config", "set", key.as_str(), path.as_str()].into_iter(),
    "Hermes",
  )?;
  if let Some(token) = token {
    let environment = format!(
      "mcp_servers.{}.env.{}",
      server_name(ConnectClient::Hermes),
      configuration::env_key("TOKEN")
    );
    run_client(
      "hermes",
      ["config", "set", environment.as_str(), token].into_iter(),
      "Hermes",
    )?;
  }
  Ok(())
}

fn verify_hermes_launcher(launcher: &Path, token: Option<&str>) -> StdResult<(), String> {
  let mut command = Command::new(launcher);
  command.env(configuration::env_key("MCP_CONNECT_TIMEOUT"), "4");
  if let Some(opaque) = token {
    command.env(configuration::env_key("TOKEN"), opaque);
  }
  let mut process = command
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .spawn()
    .map_err(|error| format!("could not start the read-only vault launcher: {error}"))?;
  let mut stdin = process
    .stdin
    .take()
    .ok_or_else(|| "read-only vault launcher stdin is unavailable".to_owned())?;
  let stdout = process
    .stdout
    .take()
    .ok_or_else(|| "read-only vault launcher stdout is unavailable".to_owned())?;
  let (sender, receiver) = mpsc::channel();
  let reader = thread::spawn(move || {
    let mut stdout = BufReader::new(stdout);
    loop {
      let mut line = String::new();
      match stdout.read_line(&mut line) {
        Ok(0) | Err(_) => break,
        Ok(_) if sender.send(line).is_err() => break,
        Ok(_) => (),
      }
    }
  });
  let outcome = (|| {
    let initialize = hermes_launcher_exchange(
      &mut stdin,
      &receiver,
      &json!({
        "jsonrpc":"2.0",
        "id":1,
        "method":"initialize",
        "params":{
          "protocolVersion":"2024-11-05",
          "capabilities":{},
          "clientInfo":{"name":"connect-check","version":"0.1.0"}
        }
      }),
    )?;
    if initialize
      .pointer("/result/protocolVersion")
      .and_then(Value::as_str)
      .is_none()
    {
      return Err("read-only vault launcher did not complete MCP initialization".into());
    }
    stdin
      .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
      .and_then(|()| stdin.flush())
      .map_err(|error| format!("could not initialize the read-only vault launcher: {error}"))?;
    let tools = hermes_launcher_exchange(
      &mut stdin,
      &receiver,
      &json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
    )?;
    validate_broker_tool_list(&tools)
  })();
  drop(stdin);
  let _ = process.kill();
  let _ = process.wait();
  let _ = reader.join();
  outcome
}

pub(super) fn validate_broker_tool_list(response: &Value) -> StdResult<(), String> {
  let tools = response
    .pointer("/result/tools")
    .and_then(Value::as_array)
    .ok_or_else(|| "The read-only vault launcher did not return a tool list.".to_owned())?;
  let expected = HashSet::from([
    "bm_search",
    "bm_read",
    "rules_select",
    "skills_select",
    "owner_skills_select",
    "owner_skill_bundles_select",
  ]);
  let names: HashSet<&str> = tools
    .iter()
    .filter_map(|tool| tool.get("name").and_then(Value::as_str))
    .collect();
  if tools.len() != expected.len() || names != expected {
    return Err(
      "The read-only vault launcher must expose only bm_search, bm_read, rules_select, skills_select, owner_skills_select, and owner_skill_bundles_select."
        .into(),
    );
  }
  Ok(())
}

fn hermes_launcher_exchange(
  stdin: &mut std::process::ChildStdin,
  receiver: &mpsc::Receiver<String>,
  request: &Value,
) -> StdResult<Value, String> {
  let mut line = serde_json::to_vec(request).map_err(|error| format!("could not encode MCP check: {error}"))?;
  line.push(b'\n');
  stdin
    .write_all(&line)
    .and_then(|()| stdin.flush())
    .map_err(|error| format!("could not write MCP check: {error}"))?;
  let response = receiver.recv_timeout(Duration::from_secs(5)).map_err(|error| {
    format!(
      "the read-only vault broker did not respond within five seconds; keep Vault Search open and try again: {error}"
    )
  })?;
  serde_json::from_str(&response).map_err(|error| format!("read-only vault broker returned invalid JSON: {error}"))
}

fn remove_client(root: &Path, client: ConnectClient, name: &str, launcher: &Path) -> StdResult<(), String> {
  match client {
    ConnectClient::OpenBot => Err("OpenBot is managed by the vault service.".into()),
    ConnectClient::Copilot | ConnectClient::Pi => remove_json_client(client, name, launcher),
    ConnectClient::Vscode => remove_json_entry(&root.join(".mcp.json"), client, name, launcher),
    ConnectClient::Codex => {
      let path = codex_config_path().ok_or_else(|| "HOME is not set.".to_owned())?;
      remove_codex_entry(&path, name, launcher)
    }
    ConnectClient::Hermes => {
      let current = status_hermes(root, Some(launcher));
      if current.phase != ConnectClientPhase::Installed || current.entry_name.as_deref() != Some(name) {
        return Err("The Hermes connection changed before removal; its current configuration was left alone.".into());
      }
      run_client("hermes", ["mcp", "remove", name].into_iter(), "Hermes")
    }
  }
}

fn install_json_client(client: ConnectClient, launcher: &Path, token: Option<&str>) -> StdResult<(), String> {
  let path = json_config_path(client).ok_or_else(|| "HOME is not set.".to_owned())?;
  write_json_client(&path, client, launcher, token)
}

fn write_json_client(
  path: &Path,
  client: ConnectClient,
  launcher: &Path,
  token: Option<&str>,
) -> StdResult<(), String> {
  let previous = read_json_bytes(path)?;
  let mut config = previous
    .as_deref()
    .map(serde_json::from_slice)
    .transpose()
    .map_err(|error| format!("configuration contains invalid JSON: {error}"))?
    .unwrap_or_else(|| Value::Object(Map::new()));
  let label = client_label(client);
  let object = config
    .as_object_mut()
    .ok_or_else(|| format!("{label} configuration must be a JSON object."))?;
  let servers = object.entry("mcpServers").or_insert_with(|| Value::Object(Map::new()));
  let servers = servers
    .as_object_mut()
    .ok_or_else(|| format!("{label} `mcpServers` value must be a JSON object."))?;
  if servers.contains_key(server_name(client)) {
    return Err(format!(
      "A server named `{}` is already configured. Nothing was changed.",
      server_name(client)
    ));
  }
  let mut entry = json!({"type":"stdio","command":launcher.to_string_lossy(),"args":[]});
  if let Some(token) = token {
    entry["env"] = Value::Object(token_environment(token));
  }
  servers.insert(server_name(client).into(), entry);
  atomic_write_json(path, &config, previous.as_deref())
}

/// Mint (or replace) the connection token a client config carries (§4.2).
///
/// Any stored token with the same `name` is revoked first, so reinstalling one
/// client never accumulates credentials.
///
/// # Errors
/// Returns an error when the token store path is unknown, the store cannot be
/// read or written, or the mint fails.
pub fn mint_connection_token(
  tokens_path: Option<&Path>,
  name: &str,
  scopes: api::Scopes,
) -> StdResult<api::tokens::Minted, String> {
  let path = tokens_path.ok_or_else(|| "set APP_CONFIG or APP_CONFIG_HOME".to_owned())?;
  let store = api::tokens::TokenStore::at(path.to_path_buf());
  let previous: Vec<String> = store
    .list()
    .map_err(|error| error.to_string())?
    .into_iter()
    .filter(|record| record.name == name)
    .map(|record| record.id)
    .collect();
  for id in previous {
    store.revoke(&id).map_err(|error| error.to_string())?;
  }
  store.mint(name, scopes).map_err(|error| error.to_string())
}

/// The stable stdio launcher path §4.2 writes into client configs.
///
/// Mirrors [`setup_paths`]' state-directory resolution so the Connect page and
/// `cli mcp install` point at the same `<state_dir>/mcp-client` the broker keeps
/// stable across restarts.
///
/// # Errors
/// Returns an error when the project root or state directory cannot be resolved,
/// or when the app has not produced the launcher yet.
pub fn stable_mcp_launcher(root: &Path) -> StdResult<PathBuf, String> {
  let root = root
    .canonicalize()
    .map_err(|error| format!("could not resolve the project root: {error}"))?;
  let mut state_dir = super::snapshot::configured_state_dir(&root).map_err(|error| error.to_string())?;
  if !state_dir.is_absolute() {
    state_dir = env::current_dir()
      .map_err(|error| format!("could not resolve the current directory: {error}"))?
      .join(state_dir);
  }
  let state_dir = state_dir
    .canonicalize()
    .map_err(|error| format!("could not resolve the vault state directory: {error}"))?;
  let launcher = state_dir.join("mcp-client");
  if !launcher.is_file() {
    return Err("The app-managed MCP launcher is not available yet. Start the app and wait for index setup.".into());
  }
  Ok(launcher)
}

/// The `{ENV_PREFIX}_TOKEN` environment block a stdio launcher reads to present
/// the connection credential on every broker request (§4.2).
fn token_environment(token: &str) -> Map<String, Value> {
  let mut environment = Map::new();
  environment.insert(configuration::env_key("TOKEN"), Value::String(token.to_owned()));
  environment
}

fn remove_json_client(client: ConnectClient, name: &str, launcher: &Path) -> StdResult<(), String> {
  let path = json_config_path(client).ok_or_else(|| "HOME is not set.".to_owned())?;
  remove_json_entry(&path, client, name, launcher)
}

fn remove_json_entry(path: &Path, client: ConnectClient, name: &str, launcher: &Path) -> StdResult<(), String> {
  let Some(previous) = read_json_bytes(path)? else {
    return Ok(());
  };
  let mut config: Value =
    serde_json::from_slice(&previous).map_err(|error| format!("configuration contains invalid JSON: {error}"))?;
  let servers = config
    .as_object_mut()
    .and_then(|value| value.get_mut("mcpServers"))
    .and_then(Value::as_object_mut)
    .ok_or_else(|| format!("{} `mcpServers` value must be a JSON object.", client_label(client)))?;
  if servers
    .get(name)
    .is_none_or(|entry| !json_entry_matches(client, entry, Some(launcher)))
  {
    return Err("The connection changed before it could be removed; this configuration was left alone.".into());
  }
  servers.remove(name);
  atomic_write_json(path, &config, Some(&previous))
}

fn write_codex_config(path: &Path, launcher: &Path, token: Option<&str>) -> StdResult<(), String> {
  ensure_config_parent(path)?;
  let previous = read_json_bytes(path)?;
  let mut document = parse_toml_document(previous.as_deref())?;
  if document.get("mcp_servers").is_none() {
    document["mcp_servers"] = toml_edit::table();
  }
  let servers = document["mcp_servers"]
    .as_table_mut()
    .ok_or_else(|| "Codex `mcp_servers` value must be a TOML table.".to_owned())?;
  let name = server_name(ConnectClient::Codex);
  if servers.contains_key(name) {
    return Err(format!(
      "A server named `{name}` is already configured. Nothing was changed."
    ));
  }
  let mut entry = toml_edit::Table::new();
  entry.insert("command", toml_edit::value(launcher.to_string_lossy().to_string()));
  entry.insert("args", toml_edit::value(toml_edit::Array::new()));
  if let Some(token) = token {
    let mut environment = toml_edit::Table::new();
    environment.insert(&configuration::env_key("TOKEN"), toml_edit::value(token));
    entry.insert("env", toml_edit::Item::Table(environment));
  }
  servers.insert(name, toml_edit::Item::Table(entry));
  atomic_write_bytes(path, document.to_string().as_bytes(), previous.as_deref())
}

fn remove_codex_entry(path: &Path, name: &str, launcher: &Path) -> StdResult<(), String> {
  let Some(previous) = read_json_bytes(path)? else {
    return Ok(());
  };
  let mut document = parse_toml_document(Some(&previous))?;
  if let Some(servers) = document.get_mut("mcp_servers").and_then(toml_edit::Item::as_table_mut) {
    if servers
      .get(name)
      .is_none_or(|entry| !toml_edit_entry_matches(entry, launcher))
    {
      return Err("The connection changed before it could be removed; this configuration was left alone.".into());
    }
    servers.remove(name);
  } else {
    return Err("The Codex connection changed before it could be removed; this configuration was left alone.".into());
  }
  atomic_write_bytes(path, document.to_string().as_bytes(), Some(&previous))
}

fn parse_toml_document(previous: Option<&[u8]>) -> StdResult<toml_edit::DocumentMut, String> {
  let Some(previous) = previous else {
    return Ok(toml_edit::DocumentMut::new());
  };
  let text = std::str::from_utf8(previous).map_err(|error| format!("configuration is not valid UTF-8: {error}"))?;
  text
    .parse()
    .map_err(|error| format!("configuration contains invalid TOML: {error}"))
}

fn run_client<'a>(command: &str, args: impl Iterator<Item = &'a str>, label: &str) -> StdResult<(), String> {
  let result = Command::new(command)
    .args(args)
    .output()
    .map_err(|error| format!("{label} could not be started: {error}"))?;
  if result.status.success() {
    Ok(())
  } else {
    Err(concise_command_output(
      &result.stdout,
      &result.stderr,
      &format!("{label} did not update its MCP configuration"),
    ))
  }
}

fn json_entry_matches(client: ConnectClient, entry: &Value, launcher: Option<&Path>) -> bool {
  let Some(launcher) = launcher else { return false };
  // The portable format (Copilot user file and the VS Code workspace `.mcp.json`)
  // requires the explicit `type` field; the legacy per-tool formats omit it.
  let kind_matches = if client == ConnectClient::Copilot || client == ConnectClient::Vscode {
    entry.get("type").and_then(Value::as_str) == Some("stdio")
  } else {
    entry
      .get("type")
      .and_then(Value::as_str)
      .is_none_or(|kind| kind == "stdio")
  };
  kind_matches
    && entry.get("command").and_then(Value::as_str) == launcher.to_str()
    && entry.get("args").and_then(Value::as_array).is_none_or(Vec::is_empty)
}

fn matching_json_entry<'a>(
  servers: &'a Map<String, Value>,
  client: ConnectClient,
  launcher: Option<&Path>,
) -> Option<&'a str> {
  servers
    .iter()
    .find_map(|(name, entry)| json_entry_matches(client, entry, launcher).then_some(name.as_str()))
}

fn server_name(client: ConnectClient) -> &'static str {
  if client == ConnectClient::Codex {
    configuration::MCP_SERVER_TOML_ID
  } else {
    configuration::MCP_SERVER_JSON_ID
  }
}

fn toml_entry_matches(entry: &toml::Value, launcher: Option<&Path>) -> bool {
  let Some(launcher) = launcher else { return false };
  entry.get("command").and_then(toml::Value::as_str) == launcher.to_str()
    && entry
      .get("args")
      .and_then(toml::Value::as_array)
      .is_none_or(Vec::is_empty)
}

fn toml_edit_entry_matches(entry: &toml_edit::Item, launcher: &Path) -> bool {
  entry.get("command").and_then(toml_edit::Item::as_str) == launcher.to_str()
    && entry
      .get("args")
      .and_then(toml_edit::Item::as_array)
      .is_none_or(toml_edit::Array::is_empty)
}

fn read_json_config(path: &Path) -> StdResult<Option<Value>, String> {
  read_json_bytes(path)?
    .map(|content| {
      serde_json::from_slice(&content).map_err(|error| format!("configuration contains invalid JSON: {error}"))
    })
    .transpose()
}

fn read_json_bytes(path: &Path) -> StdResult<Option<Vec<u8>>, String> {
  inspect_config_path(path)?;
  match fs::symlink_metadata(path) {
    Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
      Err("configuration path must be a regular file, not a symlink".into())
    }
    Ok(metadata) if metadata.uid() != rustix::process::geteuid().as_raw() => {
      Err("configuration file is owned by another user".into())
    }
    Ok(_) => fs::read(path)
      .map(Some)
      .map_err(|error| format!("could not read configuration: {error}")),
    Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
    Err(error) => Err(format!("could not inspect configuration: {error}")),
  }
}

fn inspect_config_path(path: &Path) -> StdResult<(), String> {
  if let Some(parent) = path.parent() {
    match fs::symlink_metadata(parent) {
      Ok(metadata) if !metadata.is_dir() || metadata.file_type().is_symlink() => {
        return Err("configuration directory must be a real directory, not a symlink".into());
      }
      Ok(metadata) if metadata.uid() != rustix::process::geteuid().as_raw() => {
        return Err("configuration directory is owned by another user".into());
      }
      Ok(_) => {}
      Err(error) if error.kind() == ErrorKind::NotFound => {}
      Err(error) => return Err(format!("could not inspect configuration directory: {error}")),
    }
  }
  match fs::symlink_metadata(path) {
    Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
      Err("configuration path must be a regular file, not a symlink".into())
    }
    Ok(metadata) if metadata.uid() != rustix::process::geteuid().as_raw() => {
      Err("configuration file is owned by another user".into())
    }
    Ok(_) => Ok(()),
    Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
    Err(error) => Err(format!("could not inspect configuration: {error}")),
  }
}

fn read_toml_config(path: &Path) -> StdResult<toml::Table, String> {
  inspect_config_path(path)?;
  match fs::symlink_metadata(path) {
    Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
      Err("configuration path must be a regular file, not a symlink".into())
    }
    Ok(metadata) if metadata.uid() != rustix::process::geteuid().as_raw() => {
      Err("configuration file is owned by another user".into())
    }
    Ok(_) => {
      let content = fs::read_to_string(path).map_err(|error| format!("could not read configuration: {error}"))?;
      toml::from_str(&content).map_err(|error| format!("configuration contains invalid TOML: {error}"))
    }
    Err(error) if error.kind() == ErrorKind::NotFound => Ok(toml::Table::new()),
    Err(error) => Err(format!("could not inspect configuration: {error}")),
  }
}

fn atomic_write_json(path: &Path, value: &Value, expected: Option<&[u8]>) -> StdResult<(), String> {
  let mut bytes =
    serde_json::to_vec_pretty(value).map_err(|error| format!("could not encode configuration: {error}"))?;
  bytes.push(b'\n');
  atomic_write_bytes(path, &bytes, expected)
}

fn atomic_write_bytes(path: &Path, bytes: &[u8], expected: Option<&[u8]>) -> StdResult<(), String> {
  let parent = path
    .parent()
    .ok_or_else(|| "configuration has no parent directory".to_owned())?;
  if !parent.exists() {
    fs::create_dir_all(parent).map_err(|error| format!("could not create configuration directory: {error}"))?;
    fs::set_permissions(parent, PermissionsExt::from_mode(0o700))
      .map_err(|error| format!("could not secure configuration directory: {error}"))?;
  }
  let metadata =
    fs::symlink_metadata(parent).map_err(|error| format!("could not inspect configuration directory: {error}"))?;
  if !metadata.is_dir() || metadata.file_type().is_symlink() || metadata.uid() != rustix::process::geteuid().as_raw() {
    return Err("configuration directory must be an owner-controlled real directory".into());
  }
  if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink() || !metadata.is_file()) {
    return Err("configuration path must be a regular file, not a symlink".into());
  }
  let temporary = parent.join(format!(".mcp-config-{}.tmp", std::process::id()));
  let mut file = OpenOptions::new()
    .write(true)
    .create_new(true)
    .mode(0o600)
    .open(&temporary)
    .map_err(|error| format!("could not create secure temporary configuration: {error}"))?;
  let write_result = file.write_all(bytes);
  drop(file);
  if let Err(error) = write_result {
    let _ = fs::remove_file(&temporary);
    return Err(format!("could not write configuration: {error}"));
  }
  if read_json_bytes(path)?.as_deref() != expected {
    let _ = fs::remove_file(&temporary);
    return Err("configuration changed while the update was being prepared; no changes were applied".into());
  }
  if let Err(error) = fs::rename(&temporary, path) {
    let _ = fs::remove_file(&temporary);
    return Err(format!("could not activate configuration: {error}"));
  }
  Ok(())
}

fn home_join(parts: &[&str]) -> Option<PathBuf> {
  let home = configuration::external_os("HOME").map(PathBuf::from)?;
  Some(parts.iter().fold(home, |path, part| path.join(part)))
}

fn codex_config_path() -> Option<PathBuf> {
  configuration::external_os("CODEX_HOME")
    .map(PathBuf::from)
    .map(|home| home.join("config.toml"))
    .or_else(|| home_join(&[".codex", "config.toml"]))
}

fn pi_config_path() -> Option<PathBuf> {
  home_join(&[".pi", "agent", "mcp.json"])
}

fn json_config_path(client: ConnectClient) -> Option<PathBuf> {
  match client {
    ConnectClient::Pi => pi_config_path(),
    ConnectClient::Copilot => copilot_config_path(),
    _ => None,
  }
}

fn copilot_config_path() -> Option<PathBuf> {
  let home = configuration::external_os("COPILOT_HOME")
    .map(PathBuf::from)
    .or_else(|| configuration::external_os("HOME").map(|home| PathBuf::from(home).join(".copilot")))?;
  Some(home.join("mcp-config.json"))
}

fn hermes_config_path() -> StdResult<PathBuf, String> {
  let result = Command::new("hermes")
    .args(["config", "path"])
    .output()
    .map_err(|error| format!("could not ask Hermes for its active config path: {error}"))?;
  if !result.status.success() {
    return Err(concise_command_output(
      &result.stdout,
      &result.stderr,
      "Hermes did not report its active config path",
    ));
  }
  let path = PathBuf::from(String::from_utf8_lossy(&result.stdout).trim());
  if !path.is_absolute() {
    return Err("Hermes returned a non-absolute config path".into());
  }
  Ok(path)
}

fn hermes_config_fallback_path() -> Option<PathBuf> {
  configuration::external_os("HERMES_HOME")
    .map(PathBuf::from)
    .or_else(|| configuration::external_os("HOME").map(|home| PathBuf::from(home).join(".hermes")))
    .map(|home| home.join("config.yaml"))
}

fn available(command: &str) -> bool {
  if Path::new(command).is_absolute() {
    return is_executable(Path::new(command));
  }
  configuration::external_os("PATH")
    .as_deref()
    .into_iter()
    .flat_map(env::split_paths)
    .map(|directory| directory.join(command))
    .any(|path| is_executable(&path))
}

fn is_executable(path: &Path) -> bool {
  fs::metadata(path).is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

fn ensure_config_parent(path: &Path) -> StdResult<(), String> {
  let parent = path
    .parent()
    .ok_or_else(|| "configuration has no parent directory".to_owned())?;
  if !parent.exists() {
    fs::create_dir_all(parent).map_err(|error| format!("could not create configuration directory: {error}"))?;
    fs::set_permissions(parent, PermissionsExt::from_mode(0o700))
      .map_err(|error| format!("could not secure configuration directory: {error}"))?;
  }
  let metadata =
    fs::symlink_metadata(parent).map_err(|error| format!("could not inspect configuration directory: {error}"))?;
  if !metadata.is_dir() || metadata.file_type().is_symlink() || metadata.uid() != rustix::process::geteuid().as_raw() {
    return Err("configuration directory must be an owner-controlled real directory".into());
  }
  Ok(())
}

const fn client_label(client: ConnectClient) -> &'static str {
  match client {
    ConnectClient::OpenBot => "OpenBot",
    ConnectClient::Codex => "Codex",
    ConnectClient::Pi => "Pi",
    ConnectClient::Hermes => "Hermes",
    ConnectClient::Copilot => "VS Code Copilot Global",
    ConnectClient::Vscode => "VS Code",
  }
}

fn ready(client: ConnectClient, path: &Path, detail: &str) -> ConnectClientStatus {
  status(client, ConnectClientPhase::Ready, detail, path)
}

fn installed(client: ConnectClient, path: &Path, entry_name: &str) -> ConnectClientStatus {
  let mut result = status(
    client,
    ConnectClientPhase::Installed,
    "This client has the read-only vault connection.",
    path,
  );
  result.entry_name = Some(entry_name.into());
  result.removable = true;
  result
}

fn conflict(client: ConnectClient, path: &Path, detail: &str) -> ConnectClientStatus {
  status(client, ConnectClientPhase::Conflict, detail, path)
}

fn invalid_config(client: ConnectClient, path: &Path, error: &str) -> ConnectClientStatus {
  status(
    client,
    ConnectClientPhase::InvalidConfig,
    &format!("Configuration cannot be read safely: {error}"),
    path,
  )
}

fn unavailable(client: ConnectClient, detail: &str, path: impl AsRef<Path>) -> ConnectClientStatus {
  status(client, ConnectClientPhase::Unavailable, detail, path.as_ref())
}

fn status(client: ConnectClient, phase: ConnectClientPhase, detail: &str, path: &Path) -> ConnectClientStatus {
  ConnectClientStatus {
    client,
    phase,
    entry_name: None,
    removable: false,
    managed: false,
    detail: detail.into(),
    config_path: path.display().to_string(),
  }
}

fn service_unsupported(detail: &str) -> LocalServiceStatus {
  LocalServiceStatus {
    phase: LocalServicePhase::Unsupported,
    enabled: false,
    active: false,
    detail: detail.trim().into(),
  }
}

fn concise_command_output(stdout: &[u8], stderr: &[u8], fallback: &str) -> String {
  let text = String::from_utf8_lossy(if stderr.is_empty() { stdout } else { stderr });
  let text = text.trim();
  if text.is_empty() {
    fallback.to_owned()
  } else {
    text.chars().take(500).collect()
  }
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    std::sync::atomic::{
      AtomicU64,
      Ordering,
    },
  };

  static NEXT: AtomicU64 = AtomicU64::new(0);

  fn temp_dir() -> PathBuf {
    let path = env::temp_dir().join(format!(
      "connect-{}-{}",
      std::process::id(),
      NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    path
  }

  #[tokio::test]
  async fn connection_checks_accept_the_app_broker() {
    let state_dir = temp_dir();
    let generation = state_dir.join(format!("{}connection-fixture", configuration::MEMORY_PREFIX));
    fs::create_dir_all(generation.join("source/library")).expect("create synthetic archived source tree");
    fs::write(generation.join("snapshot.commit"), format!("{}\n", "a".repeat(40)))
      .expect("write synthetic snapshot commit");
    let upstream = generation.join("serve-mcp.sh");
    fs::write(
      &upstream,
      r#"#!/bin/sh
while IFS= read -r line || [ -n "$line" ]; do
  id=$(printf '%s' "$line" | grep -m 1 -o '"id":[0-9]*' | cut -d: -f2)
  [ -n "$id" ] || continue
  method=$(printf '%s' "$line" | grep -m 1 -o '"method":"[^"]*"' | cut -d'"' -f4)
  case "$method" in
    initialize) result='{"protocolVersion":"2024-11-05"}' ;;
    tools/list) result='{"tools":[{"name":"bm_search"},{"name":"bm_read"}]}' ;;
    *)
      name=$(printf '%s' "$line" | grep -m 1 -o '"name":"[^"]*"' | cut -d'"' -f4)
      if [ "$name" = bm_search ]; then
        result='{"structuredContent":{"results":[{"path":"public/rules/example.md"}]}}'
      else
        result='{"content":[{"type":"text","text":"Example rule."}]}'
      fi
      ;;
  esac
  printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$result"
done
"#,
    )
    .expect("write isolated Basic Memory fixture");
    fs::set_permissions(&upstream, Permissions::from_mode(0o700)).expect("make fixture executable");
    fs::write(
      state_dir.join("current-launcher"),
      upstream.as_os_str().as_encoded_bytes(),
    )
    .expect("point the broker at the Basic Memory fixture");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let session = Arc::new(Mutex::new(super::super::mcp::SessionSlot::empty()));
    // §4.2: the broker is gated, so the checks present the same credential
    // an installed client receives — and a credential-less check must fail.
    let store = api::tokens::TokenStore::at(state_dir.join("tokens.json"));
    let minted = store
      .mint(
        "connection-check",
        "read:public,read:internal,write:internal"
          .parse::<api::Scopes>()
          .expect("parse connection-check scopes"),
      )
      .expect("mint connection-check token");
    let (broker, client) = super::super::broker::Broker::start(&state_dir, &root, session, Some(store), None, None)
      .expect("start app broker");

    let credential = minted.opaque;
    let (hermes, app, denied) = tokio::task::spawn_blocking(move || {
      (
        verify_hermes_launcher(&client, Some(&credential)),
        super::super::service::verify_client(&client, Some(&credential)),
        super::super::service::verify_client(&client, None),
      )
    })
    .await
    .expect("connection check task completes");
    drop(broker);
    fs::remove_dir_all(state_dir).expect("remove isolated connection state");

    hermes.expect("Hermes accepts the credentialed app-managed broker");
    assert!(
      app
        .expect("app connection check succeeds")
        .contains("search and read both worked")
    );
    assert!(
      denied.is_err(),
      "a connection check without a credential is refused by the gate: {denied:?}"
    );
  }

  #[test]
  fn connection_check_rejects_an_unapproved_tool() {
    let tools = json!({"result":{"tools":[
      {"name":"bm_search"},{"name":"bm_read"},{"name":"rules_select"},{"name":"bm_write"}
    ]}});
    assert!(validate_broker_tool_list(&tools).is_err());
  }

  #[test]
  fn connection_check_accepts_owner_skill_and_bundle_tools() {
    let tools = json!({"result":{"tools":[
      {"name":"bm_search"},{"name":"bm_read"},{"name":"rules_select"},{"name":"skills_select"},
      {"name":"owner_skills_select"},{"name":"owner_skill_bundles_select"}
    ]}});
    assert!(validate_broker_tool_list(&tools).is_ok());
  }

  #[test]
  fn copilot_merge_preserves_other_servers_and_rejects_conflicts() {
    let existing = json!({"mcpServers":{"notes":{"command":"notes","args":[]}},"other":true});
    let launcher = Path::new("/state/mcp-client");
    let mut merged = existing.clone();
    merged["mcpServers"][server_name(ConnectClient::Copilot)] = json!({
      "type":"stdio",
      "command":launcher.to_string_lossy(),
      "args":[]
    });
    assert_eq!(merged["mcpServers"]["notes"], existing["mcpServers"]["notes"]);
    assert_eq!(merged["other"], true);
    assert!(json_entry_matches(
      ConnectClient::Copilot,
      &merged["mcpServers"][server_name(ConnectClient::Copilot)],
      Some(launcher)
    ));
    assert!(!json_entry_matches(
      ConnectClient::Copilot,
      &json!({"command":"elsewhere","args":[]}),
      Some(launcher)
    ));
  }

  #[test]
  fn toml_match_requires_the_exact_launcher_and_empty_arguments() {
    let launcher = Path::new("/state/mcp-client");
    let same: toml::Value = toml::from_str("command='/state/mcp-client'\nargs=[]").unwrap();
    let other: toml::Value = toml::from_str("command='/other'\nargs=[]").unwrap();
    assert!(toml_entry_matches(&same, Some(launcher)));
    assert!(!toml_entry_matches(&other, Some(launcher)));
  }

  #[test]
  fn json_client_install_preserves_unrelated_configuration_and_remove_is_scoped() {
    let root = temp_dir();
    let path = root.join(".copilot/mcp-config.json");
    let launcher = Path::new("/state with spaces/mcp-client");
    let existing = json!({"mcpServers":{"notes":{"command":"notes","args":[]}},"other":true});
    fs::create_dir(path.parent().unwrap()).unwrap();
    fs::write(&path, serde_json::to_vec_pretty(&existing).unwrap()).unwrap();

    write_json_client(&path, ConnectClient::Copilot, launcher, None).unwrap();
    let installed: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(installed["mcpServers"]["notes"], existing["mcpServers"]["notes"]);
    assert_eq!(installed["other"], true);
    assert!(json_entry_matches(
      ConnectClient::Copilot,
      &installed["mcpServers"][configuration::MCP_SERVER_JSON_ID],
      Some(launcher)
    ));
    assert_eq!(fs::symlink_metadata(&path).unwrap().mode() & 0o777, 0o600);

    remove_json_entry(
      &path,
      ConnectClient::Copilot,
      configuration::MCP_SERVER_JSON_ID,
      launcher,
    )
    .unwrap();
    let removed: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(removed["mcpServers"].get(configuration::MCP_SERVER_JSON_ID).is_none());
    assert_eq!(removed["mcpServers"]["notes"], existing["mcpServers"]["notes"]);
    assert_eq!(removed["other"], true);
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn json_client_conflict_and_malformed_file_are_left_untouched() {
    let root = temp_dir();
    let path = root.join("mcp-config.json");
    let conflicting =
      json!({"mcpServers":{configuration::MCP_SERVER_JSON_ID:{"command":"another","args":[]}},"other":7});
    let original = serde_json::to_vec(&conflicting).unwrap();
    fs::write(&path, &original).unwrap();
    assert!(write_json_client(&path, ConnectClient::Copilot, Path::new("/state/mcp-client"), None).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);

    let malformed = b"{not json";
    fs::write(&path, malformed).unwrap();
    assert!(write_json_client(&path, ConnectClient::Copilot, Path::new("/state/mcp-client"), None).is_err());
    assert_eq!(fs::read(&path).unwrap(), malformed);
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn json_client_merge_refuses_symlink_targets() {
    let root = temp_dir();
    let victim = root.join("victim.json");
    let target = root.join("mcp-config.json");
    fs::write(&victim, b"{}").unwrap();
    std::os::unix::fs::symlink(&victim, &target).unwrap();
    assert!(write_json_client(&target, ConnectClient::Copilot, Path::new("/state/mcp-client"), None).is_err());
    assert_eq!(fs::read(victim).unwrap(), b"{}");
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn status_finds_an_existing_copilot_connection_under_a_custom_name() {
    let launcher = Path::new("/state/mcp-client");
    let servers: Map<String, Value> = serde_json::from_value(json!({
      "existing-server-test":{"type":"stdio","command":"/state/mcp-client","args":[]},
      "other":{"type":"stdio","command":"another","args":[]}
    }))
    .unwrap();
    assert_eq!(
      matching_json_entry(&servers, ConnectClient::Copilot, Some(launcher)),
      Some("existing-server-test")
    );
    assert_eq!(matching_json_entry(&servers, ConnectClient::Copilot, None), None);
  }

  #[test]
  fn hermes_config_status_detects_home_manager_ownership_without_following_symlinks() {
    let root = temp_dir();
    let config = root.join("config.yaml");
    assert!(!hermes_home_manager_managed(&config).unwrap());

    let marker = root.join(".managed");
    fs::write(&marker, "home-manager").unwrap();
    assert!(hermes_home_manager_managed(&config).unwrap());

    fs::write(&marker, "home-manager/home/user/module.nix\n").unwrap();
    assert!(hermes_home_manager_managed(&config).unwrap());

    fs::remove_file(&marker).unwrap();
    let elsewhere = root.join("owner-marker");
    fs::write(&elsewhere, "home-manager/home/user/module.nix\n").unwrap();
    std::os::unix::fs::symlink(&elsewhere, &marker).unwrap();
    assert!(hermes_home_manager_managed(&config).is_err());
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn managed_hermes_install_leaves_the_config_untouched() {
    let root = temp_dir();
    let config = root.join("config.yaml");
    let marker = root.join(".managed");
    let original = b"# Home Manager owns this file\n";
    fs::write(&config, original).unwrap();
    fs::write(&marker, "home-manager").unwrap();

    let error = install_hermes_client(&config, Path::new("/state/mcp-client"), None).unwrap_err();
    assert!(error.contains("Home Manager owns this Hermes config"));
    assert_eq!(fs::read(config).unwrap(), original);
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn copilot_status_requires_stdio_transport() {
    let launcher = Path::new("/state/mcp-client");
    let servers: Map<String, Value> = serde_json::from_value(json!({
      "http-server":{"type":"http","url":"http://localhost:1234"},
      "same-command":{"command":"/state/mcp-client","args":[]}
    }))
    .unwrap();
    assert_eq!(
      matching_json_entry(&servers, ConnectClient::Copilot, Some(launcher)),
      None
    );
  }

  #[test]
  fn config_change_during_update_is_detected_before_replace() {
    let root = temp_dir();
    let path = root.join("mcp-config.json");
    let original = br#"{"mcpServers":{}}"#;
    fs::write(&path, original).unwrap();
    let changed = br#"{"mcpServers":{"another":{"command":"elsewhere"}}}"#;
    fs::write(&path, changed).unwrap();
    let result = atomic_write_json(
      &path,
      &json!({"mcpServers":{configuration::MCP_SERVER_JSON_ID:{}}}),
      Some(original),
    );
    assert!(result.unwrap_err().contains("configuration changed"));
    assert_eq!(fs::read(&path).unwrap(), changed);
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn codex_toml_merge_preserves_comments_and_other_servers() {
    let root = temp_dir();
    let path = root.join("config.toml");
    let original =
      "# Keep this user setting.\nmodel = 'example'\n\n[mcp_servers.notes]\ncommand = 'notes'\nargs = []\n";
    fs::write(&path, original).unwrap();
    let launcher = Path::new("/state with spaces/mcp-client");

    write_codex_config(&path, launcher, None).unwrap();
    let content = fs::read_to_string(&path).unwrap();
    let parsed: toml::Table = toml::from_str(&content).unwrap();
    assert!(content.contains("# Keep this user setting."));
    assert_eq!(parsed["model"].as_str(), Some("example"));
    assert_eq!(parsed["mcp_servers"]["notes"]["command"].as_str(), Some("notes"));
    assert!(toml_entry_matches(
      &parsed["mcp_servers"][configuration::MCP_SERVER_TOML_ID],
      Some(launcher)
    ));

    remove_codex_entry(&path, configuration::MCP_SERVER_TOML_ID, launcher).unwrap();
    let removed = fs::read_to_string(&path).unwrap();
    let parsed: toml::Table = toml::from_str(&removed).unwrap();
    assert!(removed.contains("# Keep this user setting."));
    assert!(parsed["mcp_servers"].get(configuration::MCP_SERVER_TOML_ID).is_none());
    assert_eq!(parsed["mcp_servers"]["notes"]["command"].as_str(), Some("notes"));
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn codex_conflict_is_not_overwritten() {
    let root = temp_dir();
    let path = root.join("config.toml");
    let original = format!(
      "[mcp_servers.{}]\ncommand = 'another'\nargs = []\n",
      configuration::MCP_SERVER_TOML_ID
    );
    fs::write(&path, &original).unwrap();
    assert!(write_codex_config(&path, Path::new("/state/mcp-client"), None).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn vscode_install_writes_the_workspace_portable_config() {
    let root = temp_dir();
    let config = root.join(".mcp.json");
    fs::write(
      &config,
      json!({"mcpServers":{"notes":{"command":"notes","args":[]}}}).to_string(),
    )
    .unwrap();
    let launcher = Path::new("/state/mcp-client");
    install_client(&root, ConnectClient::Vscode, launcher, Some("v1.example.opaque")).unwrap();
    let parsed: Value = serde_json::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
    let entry = &parsed["mcpServers"][configuration::MCP_SERVER_JSON_ID];
    assert_eq!(entry["type"], "stdio");
    assert_eq!(entry["command"], "/state/mcp-client");
    assert_eq!(entry["args"], json!([]));
    assert_eq!(entry["env"][configuration::env_key("TOKEN")], "v1.example.opaque");
    assert_eq!(parsed["mcpServers"]["notes"]["command"], "notes");

    let before = fs::read_to_string(&config).unwrap();
    assert!(install_client(&root, ConnectClient::Vscode, launcher, None).is_err());
    assert_eq!(fs::read_to_string(&config).unwrap(), before);
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn stable_launcher_refuses_an_unresolvable_project_root() {
    let missing = Path::new("/definitely/not/a/real/project/root");
    let error = stable_mcp_launcher(missing).unwrap_err();
    assert!(error.contains("project root"), "{error}");
  }

  #[test]
  fn vscode_entry_requires_the_explicit_stdio_type() {
    let launcher = Path::new("/state/mcp-client");
    assert!(json_entry_matches(
      ConnectClient::Vscode,
      &json!({"type":"stdio","command":"/state/mcp-client","args":[]}),
      Some(launcher)
    ));
    // The portable format rejects entries without `type`, so neither does the status check.
    assert!(!json_entry_matches(
      ConnectClient::Vscode,
      &json!({"command":"/state/mcp-client","args":[]}),
      Some(launcher)
    ));
    assert!(!json_entry_matches(
      ConnectClient::Vscode,
      &json!({"type":"http","command":"/state/mcp-client","args":[]}),
      Some(launcher)
    ));
  }

  #[test]
  fn vscode_status_reads_the_workspace_file_and_matches_a_custom_name() {
    let root = temp_dir();
    let launcher = Path::new("/state/mcp-client");
    fs::write(
      root.join(".mcp.json"),
      json!({"mcpServers":{
        "renamed-vault":{"type":"stdio","command":"/state/mcp-client","args":[]},
        "other":{"type":"stdio","command":"another","args":[]}
      }})
      .to_string(),
    )
    .unwrap();
    let parsed = read_json_config(&root.join(".mcp.json"))
      .unwrap()
      .expect("workspace config");
    let servers = parsed
      .get("mcpServers")
      .and_then(Value::as_object)
      .expect("mcpServers object");
    assert_eq!(
      matching_json_entry(servers, ConnectClient::Vscode, Some(launcher)),
      Some("renamed-vault")
    );
    assert_eq!(matching_json_entry(servers, ConnectClient::Vscode, None), None);
    fs::remove_dir_all(root).unwrap();
  }
}
