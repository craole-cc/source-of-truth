use {
  miette::{
    IntoDiagnostic,
    Result,
    miette,
  },
  serde_json::json,
  std::{
    collections::HashMap,
    env,
    fs,
    io,
    os::unix::fs::PermissionsExt,
    path::{
      Path,
      PathBuf,
    },
  },
};
pub(crate) fn private_dir(path: &Path) -> Result<()> {
  fs::create_dir_all(path).into_diagnostic()?;
  fs::set_permissions(path, fs::Permissions::from_mode(0o700)).into_diagnostic()?;
  Ok(())
}
pub(crate) fn read_settings(path: &Path) -> Result<HashMap<String, String>> {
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
pub(crate) fn setting(settings: &HashMap<String, String>, key: &str) -> Option<String> {
  env::var(key).ok().or_else(|| settings.get(key).cloned())
}
pub(crate) fn enabled(value: &str) -> bool {
  matches!(value.to_ascii_lowercase().as_str(), "1" | "true" | "yes")
}
pub(crate) fn notes_config(root: &Path, state: &Path, port: u16) -> Result<(PathBuf, HashMap<String, String>)> {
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
