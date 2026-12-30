use crate::__internal::prelude::*;

fn private_dir(path: &Path) -> Result<()> {
  create_dir_all(path).map_err(|source| Error::file("could not create private notes directory", path, source))?;
  set_permissions(path, Permissions::from_mode(0o700))
    .map_err(|source| Error::file("could not secure private notes directory", path, source))?;
  Ok(())
}
fn read_settings(path: &Path) -> Result<HashMap<String, String>> {
  if path.is_symlink() {
    return Err(Error::SymlinkedNotesEnvironment);
  }
  let mut result = HashMap::new();
  match read_to_string(path) {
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
    Err(error) if error.kind() == ErrorKind::NotFound => (),
    Err(source) => {
      return Err(Error::file("could not read notes environment file", path, source));
    }
  }
  Ok(result)
}
fn enabled(value: &str) -> bool {
  matches!(value.to_ascii_lowercase().as_str(), "1" | "true" | "yes")
}

fn setting(settings: &HashMap<String, String>, key: &str) -> Option<String> {
  configuration::external(key).ok().or_else(|| settings.get(key).cloned())
}
fn authentication_secret(env_file: &Path, settings: &HashMap<String, String>) -> Result<String> {
  if let Some(value) = setting(settings, "AUTHENTICATION_SECRET_KEY").filter(|v| !v.is_empty()) {
    return Ok(value);
  }

  let mut bytes = [0u8; 32];
  File::open("/dev/urandom")
    .and_then(|mut random| random.read_exact(&mut bytes))
    .map_err(|source| {
      Error::file(
        "could not generate notes authentication secret",
        Path::new("/dev/urandom"),
        source,
      )
    })?;
  let mut secret = String::with_capacity(bytes.len() * 2);
  for byte in bytes {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    secret.push(HEX[(byte >> 4) as usize] as char);
    secret.push(HEX[(byte & 0x0f) as usize] as char);
  }
  let mut file = OpenOptions::new()
    .create(true)
    .append(true)
    .mode(0o600)
    .open(env_file)
    .map_err(|source| Error::file("could not open notes environment file", env_file, source))?;
  writeln!(file, "\nAUTHENTICATION_SECRET_KEY={secret}")
    .map_err(|source| Error::file("could not write notes authentication secret", env_file, source))?;
  Ok(secret)
}

pub fn configure(root: &Path, vault: &Path, state: &Path, port: u16) -> Result<(PathBuf, HashMap<String, String>)> {
  let root = root
    .canonicalize()
    .map_err(|source| Error::file("could not resolve repository root", root, source))?;
  let vault = vault
    .canonicalize()
    .map_err(|source| Error::file("could not resolve vault directory", vault, source))?;
  // The instance serves the whole vault (public + private + internal);
  // scope to the public projection is enforced by the public listener's
  // proxy, never by this process's directory.
  let notes = vault.clone();
  private_dir(state)?;
  let state = state
    .canonicalize()
    .map_err(|source| Error::file("could not resolve notes state directory", state, source))?;
  if state.starts_with(&root) || state.starts_with(&vault) {
    return Err(Error::NotesStateInsideRepository);
  }
  let plugins = state.join("plugins");
  private_dir(&plugins)?;
  let plugins = plugins
    .canonicalize()
    .map_err(|source| Error::file("could not resolve notes plugins directory", &plugins, source))?;
  if plugins.starts_with(&root) || plugins.starts_with(&vault) {
    return Err(Error::NotesPluginsInsideRepository);
  }
  let env_file = state.join("notediscovery.env");
  let settings = read_settings(&env_file)?;
  let secret = authentication_secret(&env_file, &settings)?;
  if env_file.exists() {
    set_permissions(&env_file, Permissions::from_mode(0o600))
      .map_err(|source| Error::file("could not secure notes environment file", &env_file, source))?;
  }
  // NoteDiscovery runs loopback-only behind the app's own login, so its
  // built-in authentication stays off; the password setting is retained
  // (and handed to the caller) as the public listener's login credential.
  // An empty password simply leaves that login disabled (fail closed).
  let auth = false;
  let password = setting(&settings, "AUTHENTICATION_PASSWORD").unwrap_or_default();
  let mcp = enabled(&setting(&settings, "MCP_ENABLED").unwrap_or_default());
  let origin = format!("http://127.0.0.1:{port}");
  let config = json!({"app":{"name":"NoteDiscovery"}, "server":{"host":"127.0.0.1","port":port,"reload":false,"allowed_origins":[origin],"debug":false,"share_public_origin":""}, "storage":{"notes_dir":notes,"plugins_dir":plugins}, "search":{"enabled":true}, "ui":{"default_theme":"light","autosave_delay_ms":1000}, "authentication":{"enabled":auth,"password":"","secret_key":secret,"session_max_age":604_800,"api_key":""}, "mcp":{"enabled":mcp}});
  let config_file = state.join("config.json");
  if config_file.is_symlink() {
    return Err(Error::SymlinkedNotesConfig);
  }
  let mut file = OpenOptions::new()
    .write(true)
    .create(true)
    .truncate(true)
    .mode(0o600)
    .open(&config_file)
    .map_err(|source| Error::file("could not open notes configuration file", &config_file, source))?;
  file
    .write_all(config.to_string().as_bytes())
    .map_err(|source| Error::file("could not write notes configuration file", &config_file, source))?;
  set_permissions(&config_file, Permissions::from_mode(0o600))
    .map_err(|source| Error::file("could not secure notes configuration file", &config_file, source))?;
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
