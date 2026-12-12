use {
  super::validate_name,
  crate::__internal::prelude::*,
};

/// Returns the selected vault path without requiring it to exist.
///
/// # Errors
/// Returns an error when configuration cannot be read or the selected path is invalid.
pub fn selected_vault_path(root: &Path, config_file: Option<&Path>) -> Result<PathBuf> {
  let env_dir = var("SOT_VAULT_ROOT").ok();
  let config_path = config_file.map(Path::to_path_buf).or_else(config_path);
  let text = match config_path {
    Some(path) => match read_to_string(&path) {
      Ok(text) => Some(text),
      Err(error)
        if error.kind() == ErrorKind::NotFound
          && config_file.is_none()
          && var_os("SOT_CONFIG").is_none_or(|value| value.is_empty()) =>
      {
        None
      }
      Err(error) => return Err(Error::file("could not read the vault config", &path, error)),
    },
    None => None,
  };
  let home = home_dir();
  Ok(choose_vault(root, env_dir.as_deref(), text.as_deref(), home.as_deref())?.path)
}

/// Checks whether the selected vault is missing or already located in a Git repository.
///
/// # Errors
/// Returns an error for unreadable configuration or an existing path outside a Git repository.
pub fn probe_vault_setup(root: &Path, config_file: Option<&Path>) -> Result<VaultSetupState> {
  let path = selected_vault_path(root, config_file)?;
  match symlink_metadata(&path) {
    Ok(_) => {}
    Err(error) if error.kind() == ErrorKind::NotFound => return Ok(VaultSetupState::Missing { path }),
    Err(error) => return Err(Error::file("could not inspect vault path", &path, error)),
  }
  let choice = VaultChoice {
    path: path.clone(),
    source: VaultSource::Default,
  };
  locate_vault(&choice)?;
  Ok(VaultSetupState::Ready { path })
}

/// Merges a vault entry into the selected configuration file and makes it the default.
///
/// An explicit config path takes precedence. Otherwise the same `SOT_CONFIG`, `SOT_CONFIG_HOME`,
/// and platform config path selection used by vault resolution applies.
///
/// # Errors
/// Returns an error if the configuration cannot be read, parsed, or written.
pub fn save_vault_config(config_file: Option<&Path>, name: &str, path: &Path) -> Result<PathBuf> {
  save_vault_config_with_seed(config_file, name, path, None)
}

/// Save the selected vault and, when provided, the default starter-set choice.
///
/// # Errors
/// Returns an error if the existing configuration cannot be safely merged or written.
pub fn save_vault_config_with_seed(
  config_file: Option<&Path>,
  name: &str,
  path: &Path,
  seed: Option<bool>,
) -> Result<PathBuf> {
  validate_name(name)?;
  if !path.is_absolute() {
    return Err(Error::InvalidVaultSetup("vault path must be absolute".into()));
  }
  let config_path = config_file
    .map(Path::to_path_buf)
    .or_else(config_path)
    .ok_or(Error::MissingHome)?;
  let original = match read(&config_path) {
    Ok(bytes) => Some(bytes),
    Err(error)
      if error.kind() == ErrorKind::NotFound
        && config_file.is_none()
        && var_os("SOT_CONFIG").is_none_or(|value| value.is_empty()) =>
    {
      None
    }
    Err(error) => return Err(Error::file("could not read the vault config", &config_path, error)),
  };
  validate_vault_config_bytes(original.as_deref(), name, path)?;
  let mut document = match &original {
    Some(bytes) => from_utf8(bytes)
      .map_err(|error| Error::VaultSetupOperation {
        operation: "parse vault config",
        detail: error.to_string(),
      })?
      .parse::<DocumentMut>()
      .map_err(|error| Error::VaultSetupOperation {
        operation: "parse vault config",
        detail: error.to_string(),
      })?,
    None => DocumentMut::new(),
  };
  if !document.get("vaults").is_some_and(Item::is_table) {
    if document.get("vaults").is_some() {
      return Err(Error::InvalidVaultSetup(
        "the vaults config value must be a table".into(),
      ));
    }
    document["vaults"] = Item::Table(Table::new());
  }
  let Some(vaults) = document["vaults"].as_table_mut() else {
    return Err(Error::InvalidVaultSetup(
      "the vaults config value must be a table".into(),
    ));
  };
  let mut entry = match vaults.get(name).cloned() {
    Some(item) if item.is_table() => item,
    Some(_) => {
      return Err(Error::InvalidVaultSetup(
        "the selected vault config entry must be a table".into(),
      ));
    }
    None => Item::Table(Table::new()),
  };
  let Some(entry_table) = entry.as_table_mut() else {
    return Err(Error::InvalidVaultSetup(
      "the selected vault config entry must be a table".into(),
    ));
  };
  entry_table["path"] = value(path.to_string_lossy().as_ref());
  vaults.insert(name, entry);
  document["default"] = value(name);
  if let Some(seed) = seed {
    document["seed"] = value(seed);
  }
  write_config_atomically(&config_path, original.as_deref(), document.to_string().as_bytes())?;
  Ok(config_path)
}

/// Read the optional starter-set default from the selected application config.
///
/// # Errors
/// Returns an error if the configuration is unreadable, invalid, or has a non-boolean seed value.
pub fn vault_seed_default(config_file: Option<&Path>) -> Result<Option<bool>> {
  let Some(path) = config_file.map(Path::to_path_buf).or_else(config_path) else {
    return Ok(None);
  };
  let text = match read_to_string(&path) {
    Ok(text) => text,
    Err(error)
      if error.kind() == ErrorKind::NotFound
        && config_file.is_none()
        && var_os("SOT_CONFIG").is_none_or(|value| value.is_empty()) =>
    {
      return Ok(None);
    }
    Err(error) => return Err(Error::file("could not read the vault config", &path, error)),
  };
  let document = text
    .parse::<DocumentMut>()
    .map_err(|error| Error::VaultSetupOperation {
      operation: "parse vault config",
      detail: error.to_string(),
    })?;
  match document.get("seed") {
    None => Ok(None),
    Some(item) => item
      .as_bool()
      .map(Some)
      .ok_or_else(|| Error::InvalidVaultSetup("the seed config value must be a boolean".into())),
  }
}

/// Validates the selected vault name and path against the existing config without writing it.
///
/// # Errors
/// Returns an error when configuration cannot be read or the name already selects another path.
pub fn validate_vault_config_name(config_file: Option<&Path>, name: &str, path: &Path) -> Result<()> {
  validate_name(name)?;
  let config_path = config_file
    .map(Path::to_path_buf)
    .or_else(config_path)
    .ok_or(Error::MissingHome)?;
  let original = match read(&config_path) {
    Ok(bytes) => Some(bytes),
    Err(error)
      if error.kind() == ErrorKind::NotFound
        && config_file.is_none()
        && var_os("SOT_CONFIG").is_none_or(|value| value.is_empty()) =>
    {
      None
    }
    Err(error) => return Err(Error::file("could not read the vault config", &config_path, error)),
  };
  validate_vault_config_bytes(original.as_deref(), name, path)
}

fn validate_vault_config_bytes(contents: Option<&[u8]>, name: &str, path: &Path) -> Result<()> {
  let Some(contents) = contents else {
    return Ok(());
  };
  let text = from_utf8(contents).map_err(|error| Error::VaultSetupOperation {
    operation: "parse vault config",
    detail: error.to_string(),
  })?;
  let document = text
    .parse::<DocumentMut>()
    .map_err(|error| Error::VaultSetupOperation {
      operation: "parse vault config",
      detail: error.to_string(),
    })?;
  let Some(vaults) = document.get("vaults") else {
    return Ok(());
  };
  let Some(vaults) = vaults.as_table() else {
    return Err(Error::InvalidVaultSetup(
      "the vaults config value must be a table".into(),
    ));
  };
  if let Some(existing) = vaults.get(name) {
    let existing_path = existing
      .get("path")
      .and_then(Item::as_str)
      .ok_or_else(|| Error::InvalidVaultSetup("the selected vault config entry must contain a path".into()))?;
    if normalize_config_vault_path(existing_path)? != path {
      return Err(Error::InvalidVaultSetup(
        "the selected vault name already points to a different path".into(),
      ));
    }
  }
  Ok(())
}

fn normalize_config_vault_path(path: &str) -> Result<PathBuf> {
  let home = home_dir();
  let expanded = expand_path(path, home.as_deref())?;
  super::git::absolute_target(&expanded)
}

fn write_config_atomically(path: &Path, expected: Option<&[u8]>, contents: &[u8]) -> Result<()> {
  if path.is_symlink() {
    return Err(Error::InvalidVaultSetup(
      "refusing to replace a symlinked vault config".into(),
    ));
  }
  let parent = path.parent().ok_or(Error::MissingHome)?;
  create_dir_all(parent).map_err(|error| Error::file("could not create vault config directory", parent, error))?;
  let current = match read(path) {
    Ok(bytes) => Some(bytes),
    Err(error) if error.kind() == ErrorKind::NotFound => None,
    Err(error) => return Err(Error::file("could not recheck vault config", path, error)),
  };
  if current.as_deref() != expected {
    return Err(Error::InvalidVaultSetup(
      "vault config changed during setup; reload it before saving".into(),
    ));
  }
  let temp = parent.join(format!(".vault-config.{}.tmp", id()));
  let mut file = OpenOptions::new()
    .write(true)
    .create_new(true)
    .open(&temp)
    .map_err(|error| Error::file("could not create temporary vault config", &temp, error))?;
  #[cfg(unix)]
  set_permissions(&temp, Permissions::from_mode(0o600))
    .map_err(|error| Error::file("could not secure temporary vault config", &temp, error))?;
  if let Err(error) = file.write_all(contents) {
    let _ = remove_file(&temp);
    return Err(Error::file("could not write vault config", &temp, error));
  }
  drop(file);
  rename(&temp, path).map_err(|error| {
    let _ = remove_file(&temp);
    Error::file("could not publish vault config", path, error)
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn seed_default_round_trips_and_rejects_invalid_values() {
    let directory = TestDirectory::new();
    let config = directory.0.join("config.toml");
    let vault = directory.0.join("vault");
    write(&config, "# preserved\n").unwrap();
    assert_eq!(vault_seed_default(Some(&config)).unwrap(), None);
    save_vault_config_with_seed(Some(&config), "test", &vault, Some(false)).unwrap();
    assert_eq!(vault_seed_default(Some(&config)).unwrap(), Some(false));
    assert!(read_to_string(&config).unwrap().contains("# preserved"));
    write(&config, "seed = 'yes'\n").unwrap();
    assert!(vault_seed_default(Some(&config)).is_err());
  }

  #[test]
  fn saves_config_without_a_vaults_table() {
    let directory = TestDirectory::new();
    let config = directory.0.join("config.toml");
    let vault_path = directory.0.join("vault");
    write(&config, "# Keep this comment.\n").expect("config should be created");

    save_vault_config(Some(&config), "team", &vault_path).expect("vault config should save");
    let saved = read_to_string(&config).expect("saved config should read");
    assert!(saved.contains("# Keep this comment."));
    assert!(saved.contains("[vaults.team]"));
    assert!(saved.contains(&vault_path.display().to_string()));
  }

  #[test]
  fn merges_config_and_preserves_existing_comments_and_values() {
    let directory = TestDirectory::new();
    let config = directory.0.join("config.toml");
    let vault_path = directory.0.join("vault");
    write(
      &config,
      "# Keep this comment.\nother = 'value'\n\n[vaults.personal]\npath = '/already/here'\n",
    )
    .expect("config should be created");

    save_vault_config(Some(&config), "team", &vault_path).expect("vault config should save");
    let saved = read_to_string(&config).expect("saved config should read");

    assert!(saved.contains("# Keep this comment."));
    assert!(saved.contains("other = 'value'"));
    assert!(saved.contains("[vaults.personal]"));
    assert!(saved.contains("path = '/already/here'"));
    assert!(saved.contains("[vaults.team]"));
    assert!(saved.contains("path = "));
    assert!(saved.contains(&vault_path.display().to_string()));
    assert!(saved.contains("default = \"team\""));
  }

  #[test]
  fn refuses_to_repoint_an_existing_config_name() {
    let directory = TestDirectory::new();
    let config = directory.0.join("config.toml");
    let first = directory.0.join("first");
    let second = directory.0.join("second");
    write(
      &config,
      format!(
        "default = 'personal'\n[vaults.personal]\npath = '{}'\n",
        first.display()
      ),
    )
    .expect("config should be created");
    let original = read(&config).expect("original config should read");

    assert!(validate_vault_config_name(Some(&config), "personal", &second).is_err());
    assert!(save_vault_config(Some(&config), "personal", &second).is_err());

    assert_eq!(read(&config).unwrap(), original);
  }

  #[test]
  fn accepts_the_same_path_written_with_home_abbreviation() {
    let Some(home) = home_dir() else { return };
    let path = home.join("vault-setup-config-path-test");
    let Ok(relative_path) = path.strip_prefix(&home) else {
      return;
    };
    let Some(relative) = relative_path.to_str() else { return };
    let config = format!("[vaults.personal]\npath = '~/{relative}'\n");

    validate_vault_config_bytes(Some(config.as_bytes()), "personal", &path)
      .expect("home-abbreviated path should resolve to the selected path");
  }

  struct TestDirectory(PathBuf);

  static TEST_DIRECTORY_SEQUENCE: AtomicU64 = AtomicU64::new(0);

  impl TestDirectory {
    fn new() -> Self {
      for _ in 0..100 {
        let nonce = SystemTime::now()
          .duration_since(UNIX_EPOCH)
          .expect("clock should be after epoch")
          .as_nanos();
        let sequence = TEST_DIRECTORY_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = temp_dir().join(format!("sot-vault-config-{}-{nonce}-{sequence}", id()));
        match create_dir(&path) {
          Ok(()) => return Self(path),
          Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
          Err(error) => panic!("test directory should be created: {error}"),
        }
      }
      panic!("could not allocate a unique test directory")
    }
  }

  impl Drop for TestDirectory {
    fn drop(&mut self) {
      let _ = remove_dir_all(&self.0);
    }
  }
}
