use {
  crate::{
    DEFAULT_VAULT_ROOT,
    Error,
    Result,
  },
  std::path::{
    Path,
    PathBuf,
  },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultSource {
  Environment,
  Config(String),
  Default,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultChoice {
  pub path: PathBuf,
  pub source: VaultSource,
}

/// Expands a vault path and checks that it is absolute.
///
/// # Errors
///
/// Returns an error if a home directory is needed or the result is not absolute.
pub fn expand_path(raw: &str, home: Option<&Path>) -> Result<PathBuf> {
  let path = if let Some(rest) = raw.strip_prefix("~/") {
    home
      .ok_or_else(|| Error::Vault("cannot expand ~ without a home directory".into()))?
      .join(rest)
  } else {
    PathBuf::from(raw)
  };
  if !path.is_absolute() {
    return Err(Error::Vault(format!(
      "vault path must be absolute or start with ~/: {raw}"
    )));
  }
  Ok(path)
}

/// Chooses a vault from the environment, configuration, or workspace default.
///
/// # Errors
///
/// Returns an error for invalid configuration or an invalid selected path.
pub fn choose_vault(
  root: &Path,
  env_dir: Option<&str>,
  config_text: Option<&str>,
  home: Option<&Path>,
) -> Result<VaultChoice> {
  if let Some(raw) = env_dir.filter(|raw| !raw.is_empty()) {
    return Ok(VaultChoice {
      path: expand_path(raw, home)?,
      source: VaultSource::Environment,
    });
  }
  if let Some(text) = config_text {
    let config = toml::from_str::<toml::Value>(text)
      .map_err(|error| Error::Vault(format!("vault config is not valid TOML: {error}")))?;
    if let Some(name) = config.get("default").and_then(toml::Value::as_str) {
      let raw = config
        .get("vaults")
        .and_then(|vaults| vaults.get(name))
        .and_then(|vault| vault.get("path"))
        .and_then(toml::Value::as_str)
        .ok_or_else(|| Error::Vault(format!("default vault '{name}' is not defined in the vault config")))?;
      return Ok(VaultChoice {
        path: expand_path(raw, home)?,
        source: VaultSource::Config(name.into()),
      });
    }
  }
  Ok(VaultChoice {
    path: root.join(DEFAULT_VAULT_ROOT),
    source: VaultSource::Default,
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  const CONFIG: &str = "default = 'personal'\n[vaults.personal]\npath = '/vault/personal'";

  #[test]
  fn environment_wins_over_config() {
    let choice = choose_vault(Path::new("/root"), Some("/env"), Some(CONFIG), None).unwrap();
    assert_eq!(choice.path, Path::new("/env"));
    assert_eq!(choice.source, VaultSource::Environment);
  }

  #[test]
  fn config_default_is_chosen() {
    let choice = choose_vault(Path::new("/root"), None, Some(CONFIG), None).unwrap();
    assert_eq!(choice.path, Path::new("/vault/personal"));
    assert_eq!(choice.source, VaultSource::Config("personal".into()));
  }

  #[test]
  fn config_without_default_uses_default() {
    let choice = choose_vault(Path::new("/root"), None, Some("[vaults]"), None).unwrap();
    assert_eq!(choice.path, Path::new("/root").join(DEFAULT_VAULT_ROOT));
    assert_eq!(choice.source, VaultSource::Default);
  }

  #[test]
  fn no_config_uses_default() {
    let choice = choose_vault(Path::new("/root"), None, None, None).unwrap();
    assert_eq!(choice.path, Path::new("/root").join(DEFAULT_VAULT_ROOT));
    assert_eq!(choice.source, VaultSource::Default);
  }

  #[test]
  fn empty_environment_is_ignored() {
    let choice = choose_vault(Path::new("/root"), Some(""), Some(CONFIG), None).unwrap();
    assert_eq!(choice.source, VaultSource::Config("personal".into()));
  }

  #[test]
  fn expands_home() {
    assert_eq!(
      expand_path("~/vaults/p", Some(Path::new("/home/u"))).unwrap(),
      Path::new("/home/u/vaults/p")
    );
  }

  #[test]
  fn rejects_relative_path() {
    assert!(
      expand_path("relative", None)
        .unwrap_err()
        .to_string()
        .contains("absolute")
    );
  }

  #[test]
  fn rejects_home_expansion_without_home() {
    assert!(expand_path("~/vault", None).unwrap_err().to_string().contains("home"));
  }

  #[test]
  fn rejects_undefined_default() {
    assert!(
      choose_vault(Path::new("/root"), None, Some("default = 'missing'"), None)
        .unwrap_err()
        .to_string()
        .contains("not defined")
    );
  }

  #[test]
  fn rejects_invalid_toml() {
    assert!(
      choose_vault(Path::new("/root"), None, Some("[invalid"), None)
        .unwrap_err()
        .to_string()
        .contains("valid TOML")
    );
  }
}
