#[macros::prelude(prefix = "vault")]
pub mod vault {
  use crate::__internal::prelude::*;

  #[derive(Clone, Debug, PartialEq, Eq)]
  pub enum VaultSource {
    Environment,
    Config(String),
    Default,
  }

  /// Reserved `source` filter naming the canonical vault (§6 D3):
  /// a query with no source searches every source; this name
  /// searches the canonical vault alone.
  pub const CANONICAL_SOURCE: &str = "canonical";

  /// One additional vault source under the canonical vault (§6 D3):
  /// a named, second vault directory searched and read alongside
  /// the canonical one.
  #[derive(Clone, Debug, PartialEq, Eq)]
  pub struct SourceChoice {
    /// Source name used by `?source=` filters and `Draft.source`.
    pub name: String,
    /// Absolute path of the source vault directory.
    pub path: PathBuf,
  }

  #[derive(Clone, Debug, PartialEq, Eq)]
  pub struct VaultChoice {
    pub path: PathBuf,
    pub source: VaultSource,
    /// Additional sources (§6 D3); empty unless the config names any.
    pub sources: Vec<SourceChoice>,
  }

  /// Expands a vault path and checks that it is absolute.
  ///
  /// # Errors
  ///
  /// Returns an error if a home directory is needed or the result is not absolute.
  pub fn expand_path(raw: &str, home: Option<&Path>) -> Result<PathBuf> {
    let path = if let Some(rest) = raw.strip_prefix("~/") {
      home.ok_or(Error::MissingHomeDirectory)?.join(rest)
    } else {
      PathBuf::from(raw)
    };
    if !path.is_absolute() {
      return Err(Error::InvalidVaultPath { path: raw.into() });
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
    choose_vault_with_path(root, env_dir, config_text, home, Path::new("<vault configuration>"))
  }

  fn choose_vault_with_path(
    root: &Path,
    env_dir: Option<&str>,
    config_text: Option<&str>,
    home: Option<&Path>,
    config_path: &Path,
  ) -> Result<VaultChoice> {
    if let Some(raw) = env_dir.filter(|raw| !raw.is_empty()) {
      return Ok(VaultChoice {
        path: expand_path(raw, home)?,
        source: VaultSource::Environment,
        sources: Vec::new(),
      });
    }
    if let Some(text) = config_text {
      let config = toml::from_str::<toml::Value>(text).map_err(|mut source| {
        let (text, span) = redact_toml_source(config_path, text, &mut source);
        Error::VaultConfigParse {
          source: Box::new(source),
          text,
          span,
        }
      })?;
      if let Some(name) = config.get("default").and_then(toml::Value::as_str) {
        let vault_entry = config.get("vaults").and_then(|vaults| vaults.get(name));
        let raw = vault_entry
          .and_then(|vault| vault.get("path"))
          .and_then(toml::Value::as_str)
          .ok_or_else(|| Error::DefaultVaultNotDefined { name: name.into() })?;
        let sources = parse_sources(vault_entry.and_then(|vault| vault.get("sources")), home)?;
        return Ok(VaultChoice {
          path: expand_path(raw, home)?,
          source: VaultSource::Config(name.into()),
          sources,
        });
      }
    }
    Ok(VaultChoice {
      path: root.join(DEFAULT_VAULT_ROOT),
      source: VaultSource::Default,
      sources: Vec::new(),
    })
  }

  /// Parses the optional `[vaults.<name>.sources]` table (§6 D3):
  /// `name = path` pairs naming additional vault directories
  /// searched and read beside the canonical vault.
  fn parse_sources(value: Option<&toml::Value>, home: Option<&Path>) -> Result<Vec<SourceChoice>> {
    let Some(value) = value else {
      return Ok(Vec::new());
    };
    let Some(table) = value.as_table() else {
      return Err(Error::InvalidVaultSource {
        name: "sources".to_owned(),
        detail: "expected a table of `name = path` pairs".to_owned(),
      });
    };
    let mut sources = Vec::new();
    for (name, raw) in table {
      if name.is_empty()
        || *name == CANONICAL_SOURCE
        || name.contains('/')
        || name.contains('\\')
        || name.trim() != name.as_str()
        || name.chars().any(char::is_control)
      {
        return Err(Error::InvalidVaultSource {
          name: name.clone(),
          detail: format!(
            "source names are non-empty, without path separators or surrounding whitespace, and '{CANONICAL_SOURCE}' is reserved"
          ),
        });
      }
      let raw = raw.as_str().ok_or_else(|| Error::InvalidVaultSource {
        name: name.clone(),
        detail: "source path must be a string".to_owned(),
      })?;
      sources.push(SourceChoice {
        name: name.clone(),
        path: expand_path(raw, home)?,
      });
    }
    Ok(sources)
  }

  /// A vault directory and its location within a Git repository.
  #[derive(Clone, Debug)]
  pub struct VaultLocation {
    pub dir: PathBuf,
    pub git: PathBuf,
    pub rel: String,
    pub source: VaultSource,
  }

  impl VaultLocation {
    /// Returns the Git pathspec for the vault.
    #[must_use]
    pub fn pathspec(&self) -> &str {
      if self.rel.is_empty() { "." } else { &self.rel }
    }

    /// Removes the vault prefix from a repository-relative path.
    #[must_use]
    pub fn strip<'a>(&self, git_path: &'a str) -> Option<&'a str> {
      if self.rel.is_empty() {
        Some(git_path)
      } else {
        git_path.strip_prefix(self.rel.as_str())?.strip_prefix('/')
      }
    }
  }

  /// Locates the selected vault inside its Git repository.
  ///
  /// # Errors
  ///
  /// Returns an error if the directory or its Git repository cannot be located,
  /// or if the repository-relative path cannot be represented as text.
  pub fn locate_vault(choice: &VaultChoice) -> Result<VaultLocation> {
    let dir = choice
      .path
      .canonicalize()
      .map_err(|source| Error::CanonicalizeVaultDirectory {
        path: choice.path.clone(),
        source,
      })?;
    let git_error = || Error::VaultNotGitRepository { path: dir.clone() };
    let output = git_repository_root_output(&dir, Path::new("git"))?;
    if !output.status.success() {
      return Err(git_error());
    }
    let git = canonicalize_git_repository(&output.stdout)?;
    let rel = vault_relative_path(&dir, &git)?;
    #[cfg(windows)]
    let rel = rel.replace('\\', "/");
    Ok(VaultLocation {
      dir,
      git,
      rel,
      source: choice.source.clone(),
    })
  }

  fn git_repository_root_output(directory: &Path, executable: &Path) -> Result<Output> {
    Command::new(executable)
      .args(["rev-parse", "--show-toplevel"])
      .current_dir(directory)
      .output()
      .map_err(|source| Error::StartGit {
        directory: directory.to_path_buf(),
        source,
      })
  }

  fn canonicalize_git_repository(output: &[u8]) -> Result<PathBuf> {
    let top = std::str::from_utf8(output).map_err(Error::InvalidGitRepositoryPath)?;
    let path = PathBuf::from(top.trim_end_matches(['\r', '\n']));
    path
      .canonicalize()
      .map_err(|source| Error::CanonicalizeGitRepository { path, source })
  }

  fn vault_relative_path(vault: &Path, repository: &Path) -> Result<String> {
    vault
      .strip_prefix(repository)
      .map_err(|source| Error::VaultOutsideGitRepository {
        vault: vault.to_path_buf(),
        repository: repository.to_path_buf(),
        source,
      })?
      .to_str()
      .map(str::to_owned)
      .ok_or_else(|| Error::InvalidVaultRelativePathEncoding {
        path: vault.to_path_buf(),
      })
  }

  // The boolean records whether the user selected a specific file, which must exist.
  fn select_config_path(
    explicit: Option<&Path>,
    env_file: Option<&Path>,
    env_home: Option<&Path>,
    platform_dir: Option<&Path>,
  ) -> Option<(PathBuf, bool)> {
    if let Some(path) = explicit {
      return Some((path.to_path_buf(), true));
    }
    if let Some(path) = env_file.filter(|path| !path.as_os_str().is_empty()) {
      return Some((path.to_path_buf(), true));
    }
    if let Some(path) = env_home.filter(|path| !path.as_os_str().is_empty()) {
      return Some((path.join("config.toml"), false));
    }
    platform_dir.map(|path| (path.join(crate::APP_SLUG).join("config.toml"), false))
  }

  fn selected_config_path(explicit: Option<&Path>) -> Option<(PathBuf, bool)> {
    let env_file = crate::env_os("CONFIG").map(PathBuf::from);
    let env_home = crate::env_os("CONFIG_HOME").map(PathBuf::from);
    let platform_dir = config_dir();
    select_config_path(
      explicit,
      env_file.as_deref(),
      env_home.as_deref(),
      platform_dir.as_deref(),
    )
  }

  /// Returns the configured vault configuration path, if one is available.
  #[must_use]
  pub fn config_path() -> Option<PathBuf> {
    selected_config_path(None).map(|(path, _)| path)
  }

  /// Returns the bearer-token store of §4.1, when one is available.
  ///
  /// The token file sits beside the configuration file: an explicit
  /// `--config` moves it along, and otherwise the same
  /// `CONFIG`/`CONFIG_HOME`/platform precedence as [`config_path`]
  /// decides where both live.
  #[must_use]
  pub fn tokens_path(explicit: Option<&Path>) -> Option<PathBuf> {
    select_tokens_path(selected_config_path(explicit))
  }

  /// Returns the collaborator invite store of §5.2, when one is available.
  ///
  /// The invite file sits beside the configuration file, next to the
  /// token store, under the same selection precedence as
  /// [`tokens_path`].
  #[must_use]
  pub fn invites_path(explicit: Option<&Path>) -> Option<PathBuf> {
    select_sibling_path(selected_config_path(explicit), "invites.json")
  }

  /// Returns the collaborator session store of §5.2, when one is
  /// available, beside the configuration file like [`tokens_path`].
  #[must_use]
  pub fn sessions_path(explicit: Option<&Path>) -> Option<PathBuf> {
    select_sibling_path(selected_config_path(explicit), "sessions.json")
  }

  /// Returns the per-entry/per-visibility grant store of §6, when one
  /// is available, beside the configuration file like [`tokens_path`].
  #[must_use]
  pub fn grants_path(explicit: Option<&Path>) -> Option<PathBuf> {
    select_sibling_path(selected_config_path(explicit), "grants.json")
  }

  /// Returns the audit trail of §6, when one is available, beside
  /// the configuration file like [`tokens_path`].
  #[must_use]
  pub fn audit_path(explicit: Option<&Path>) -> Option<PathBuf> {
    select_sibling_path(selected_config_path(explicit), "audit.jsonl")
  }

  /// Returns the collaborator credential store of §6, when one is
  /// available, beside the configuration file like [`tokens_path`].
  #[must_use]
  pub fn credentials_path(explicit: Option<&Path>) -> Option<PathBuf> {
    select_sibling_path(selected_config_path(explicit), "credentials.json")
  }

  /// Returns the §8 agent identity store, when one is available,
  /// beside the configuration file like [`tokens_path`].
  #[must_use]
  pub fn agents_path(explicit: Option<&Path>) -> Option<PathBuf> {
    select_sibling_path(selected_config_path(explicit), "agents.json")
  }

  /// Returns the §8 proposal record store, when one is available,
  /// beside the configuration file like [`tokens_path`].
  #[must_use]
  pub fn proposals_path(explicit: Option<&Path>) -> Option<PathBuf> {
    select_sibling_path(selected_config_path(explicit), "proposals.json")
  }

  fn select_tokens_path(selection: Option<(PathBuf, bool)>) -> Option<PathBuf> {
    select_sibling_path(selection, "tokens.json")
  }

  fn select_sibling_path(selection: Option<(PathBuf, bool)>, file_name: &str) -> Option<PathBuf> {
    let (path, _) = selection?;
    Some(path.with_file_name(file_name))
  }

  fn read_config(selection: Option<(PathBuf, bool)>) -> Result<Option<String>> {
    match selection {
      Some((path, required)) => match read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && !required => Ok(None),
        Err(source) => Err(Error::ReadVaultConfig { path, source }),
      },
      None => Ok(None),
    }
  }

  /// Resolves the configured vault and locates it in its Git repository.
  ///
  /// # Errors
  ///
  /// Returns an error if the configuration cannot be read or the vault cannot be selected or located.
  pub fn resolve_vault(root: &Path) -> Result<VaultLocation> {
    resolve_vault_with_config(root, None)
  }

  /// Resolves a vault using an optional explicit configuration file.
  ///
  /// # Errors
  ///
  /// Returns an error if the configuration cannot be read or the vault cannot be selected or located.
  pub fn resolve_vault_with_config(root: &Path, config_file: Option<&Path>) -> Result<VaultLocation> {
    locate_vault(&select_vault_with_config(root, config_file)?)
  }

  /// Resolves every additional vault source (§6 D3) named beside
  /// the selected vault, in configuration order.
  ///
  /// # Errors
  ///
  /// Returns an error if configuration cannot be read, a source
  /// path is invalid, or a source directory is not inside a Git
  /// repository.
  pub fn resolve_sources_with_config(
    root: &Path,
    config_file: Option<&Path>,
  ) -> Result<Vec<(String, VaultLocation)>> {
    let choice = select_vault_with_config(root, config_file)?;
    choice
      .sources
      .iter()
      .map(|source| {
        let located = locate_vault(&VaultChoice {
          path: source.path.clone(),
          source: VaultSource::Config(source.name.clone()),
          sources: Vec::new(),
        })?;
        Ok((source.name.clone(), located))
      })
      .collect()
  }

  /// Selects a vault using the same configuration precedence as the application.
  ///
  /// # Errors
  ///
  /// Returns an error if configuration cannot be read or the selected path is invalid.
  pub fn select_vault_with_config(root: &Path, config_file: Option<&Path>) -> Result<VaultChoice> {
    let env_dir = crate::env("VAULT_ROOT").ok();
    let selection = selected_config_path(config_file);
    let text = read_config(selection.clone())?;
    let home = home_dir();
    let path = selection
      .as_ref()
      .map_or_else(|| Path::new("<vault configuration>"), |(path, _)| path.as_path());
    choose_vault_with_path(root, env_dir.as_deref(), text.as_deref(), home.as_deref(), path)
  }

  #[cfg(test)]
  mod tests {
    use super::*;

    #[test]
    fn config_path_precedence() {
      let explicit = Path::new("/explicit.toml");
      let env_file = Path::new("/env.toml");
      let env_home = Path::new("/home-config");
      let platform = Path::new("/platform");
      assert_eq!(
        select_config_path(Some(explicit), Some(env_file), Some(env_home), Some(platform)),
        Some((explicit.into(), true))
      );
      assert_eq!(
        select_config_path(None, Some(env_file), Some(env_home), Some(platform)),
        Some((env_file.into(), true))
      );
      assert_eq!(
        select_config_path(None, Some(Path::new("")), Some(env_home), Some(platform)),
        Some((env_home.join("config.toml"), false))
      );
      assert_eq!(
        select_config_path(None, None, None, Some(platform)),
        Some((platform.join(crate::APP_SLUG).join("config.toml"), false))
      );
      assert_eq!(select_config_path(None, None, None, None), None);
    }

    #[test]
    fn tokens_path_sits_beside_the_selected_config() {
      let explicit = Path::new("/explicit/config.toml");
      let env_file = Path::new("/env/config.toml");
      let env_home = Path::new("/home-config");
      let platform = Path::new("/platform");
      assert_eq!(
        select_tokens_path(select_config_path(
          Some(explicit),
          Some(env_file),
          Some(env_home),
          Some(platform)
        )),
        Some(PathBuf::from("/explicit/tokens.json"))
      );
      assert_eq!(
        select_tokens_path(select_config_path(None, Some(env_file), Some(env_home), Some(platform))),
        Some(PathBuf::from("/env/tokens.json"))
      );
      assert_eq!(
        select_tokens_path(select_config_path(
          None,
          Some(Path::new("")),
          Some(env_home),
          Some(platform)
        )),
        Some(env_home.join("tokens.json"))
      );
      assert_eq!(
        select_tokens_path(select_config_path(None, None, None, Some(platform))),
        Some(platform.join(crate::APP_SLUG).join("tokens.json"))
      );
      assert_eq!(select_tokens_path(select_config_path(None, None, None, None)), None);
    }

    #[test]
    fn credential_stores_sit_beside_the_selected_config() {
      let selection = select_config_path(
        Some(Path::new("/explicit/config.toml")),
        Some(Path::new("/env/config.toml")),
        Some(Path::new("/home-config")),
        Some(Path::new("/platform")),
      );
      assert_eq!(
        select_sibling_path(selection.clone(), "invites.json"),
        Some(PathBuf::from("/explicit/invites.json"))
      );
      assert_eq!(
        select_sibling_path(selection.clone(), "audit.jsonl"),
        Some(PathBuf::from("/explicit/audit.jsonl"))
      );
      assert_eq!(
        select_sibling_path(selection.clone(), "grants.json"),
        Some(PathBuf::from("/explicit/grants.json"))
      );
      assert_eq!(
        select_sibling_path(selection, "sessions.json"),
        Some(PathBuf::from("/explicit/sessions.json"))
      );
      assert_eq!(select_sibling_path(None, "invites.json"), None);
      assert_eq!(select_sibling_path(None, "sessions.json"), None);
      assert_eq!(select_sibling_path(None, "grants.json"), None);
      assert_eq!(select_sibling_path(None, "audit.jsonl"), None);
    }

    #[test]
    fn missing_explicit_config_is_an_error() {
      let dir = temporary_dir();
      let missing = dir.join("missing.toml");
      assert!(read_config(Some((missing.clone(), true))).is_err());
      assert!(read_config(Some((missing, false))).unwrap().is_none());
      std::fs::remove_dir_all(dir).unwrap();
    }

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
      assert!(matches!(
        expand_path("relative", None),
        Err(Error::InvalidVaultPath { .. })
      ));
    }

    #[test]
    fn rejects_home_expansion_without_home() {
      assert!(matches!(expand_path("~/vault", None), Err(Error::MissingHomeDirectory)));
    }

    #[test]
    fn rejects_undefined_default() {
      assert!(matches!(
        choose_vault(Path::new("/root"), None, Some("default = 'missing'"), None),
        Err(Error::DefaultVaultNotDefined { .. })
      ));
    }

    #[test]
    fn rejects_invalid_toml() {
      let error = choose_vault(Path::new("/root"), None, Some("[invalid"), None).unwrap_err();
      assert!(matches!(&error, Error::VaultConfigParse { .. }));
      assert_eq!(
        miette::Diagnostic::code(&error).unwrap().to_string(),
        "configuration::vault_config_parse"
      );
      assert!(miette::Diagnostic::source_code(&error).is_some());
      assert!(StdError::source(&error).is_some());
    }

    #[test]
    fn vault_sources_parse_reserve_canonical_and_reject_bad_shapes() {
      let home = Some(Path::new("/home"));
      let text = "default = 'smoke'\n[vaults.smoke]\npath = '/main'\n[vaults.smoke.sources]\narchive = '/archive'\nold = '~/old'\n";
      let choice = choose_vault_with_path(Path::new("/root"), None, Some(text), home, Path::new("<test>"))
        .expect("choice with sources");
      assert_eq!(
        choice.sources,
        vec![
          SourceChoice { name: "archive".to_owned(), path: PathBuf::from("/archive") },
          SourceChoice { name: "old".to_owned(), path: PathBuf::from("/home/old") },
        ]
      );

      let reserved = "default = 'smoke'\n[vaults.smoke]\npath = '/main'\n[vaults.smoke.sources]\ncanonical = '/archive'\n";
      let error = choose_vault_with_path(Path::new("/root"), None, Some(reserved), home, Path::new("<test>"))
        .expect_err("reserved name");
      assert!(matches!(error, Error::InvalidVaultSource { .. }), "{error:?}");

      let wrong_shape = "default = 'smoke'\n[vaults.smoke]\npath = '/main'\nsources = '/archive'\n";
      let error = choose_vault_with_path(Path::new("/root"), None, Some(wrong_shape), home, Path::new("<test>"))
        .expect_err("sources must be a table");
      assert!(matches!(error, Error::InvalidVaultSource { .. }), "{error:?}");

      let none = choose_vault_with_path(Path::new("/root"), None, None, home, Path::new("<test>")).expect("no config");
      assert_eq!(none.sources, Vec::<SourceChoice>::new());
    }

    fn temporary_dir() -> PathBuf {
      let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
      let path = std::env::temp_dir().join(format!("vault-{}-{nanos}", std::process::id()));
      std::fs::create_dir(&path).unwrap();
      path
    }

    fn init_repo(path: &Path) {
      assert!(
        Command::new("git")
          .args(["init", "-q"])
          .current_dir(path)
          .status()
          .unwrap()
          .success()
      );
      assert!(
        Command::new("git")
          .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init"
          ])
          .current_dir(path)
          .status()
          .unwrap()
          .success()
      );
    }

    fn choice(path: &Path) -> VaultChoice {
      VaultChoice {
        path: path.to_path_buf(),
        source: VaultSource::Default,
        sources: Vec::new(),
      }
    }

    #[test]
    fn locates_repository_root() {
      let repo = temporary_dir();
      init_repo(&repo);
      let location = locate_vault(&choice(&repo)).unwrap();
      assert_eq!(location.rel, "");
      assert_eq!(location.pathspec(), ".");
      assert_eq!(location.strip("public/a.md"), Some("public/a.md"));
      std::fs::remove_dir_all(repo).unwrap();
    }

    #[test]
    fn locates_vault_subdirectory() {
      let repo = temporary_dir();
      init_repo(&repo);
      let vault = repo.join("vault");
      std::fs::create_dir(&vault).unwrap();
      let location = locate_vault(&choice(&vault)).unwrap();
      assert_eq!(location.rel, "vault");
      assert_eq!(location.pathspec(), "vault");
      assert_eq!(location.strip("vault/public/a.md"), Some("public/a.md"));
      assert_eq!(location.strip("README.md"), None);
      std::fs::remove_dir_all(repo).unwrap();
    }

    #[test]
    fn rejects_directory_outside_git() {
      let dir = temporary_dir();
      assert!(matches!(
        locate_vault(&choice(&dir)),
        Err(Error::VaultNotGitRepository { .. })
      ));
      std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_missing_directory() {
      let dir = temporary_dir();
      let missing = dir.join("missing");
      let error = locate_vault(&choice(&missing)).unwrap_err();
      assert!(matches!(
        &error,
        Error::CanonicalizeVaultDirectory { path, .. } if path == &missing
      ));
      assert!(
        StdError::source(&error)
          .and_then(|source| source.downcast_ref::<IOError>())
          .is_some_and(|source| source.kind() == std::io::ErrorKind::NotFound)
      );
      std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn preserves_errors_from_git_startup_and_repository_output() {
      let dir = temporary_dir();
      let error = git_repository_root_output(&dir, &dir.join("missing-git")).unwrap_err();
      assert!(matches!(
        &error,
        Error::StartGit { directory, .. } if directory == &dir
      ));
      assert!(
        StdError::source(&error)
          .and_then(|source| source.downcast_ref::<IOError>())
          .is_some_and(|source| source.kind() == std::io::ErrorKind::NotFound)
      );

      let error = canonicalize_git_repository(&[0xff]).unwrap_err();
      assert!(matches!(error, Error::InvalidGitRepositoryPath(_)));
      assert!(
        StdError::source(&error)
          .and_then(|source| source.downcast_ref::<Utf8Error>())
          .is_some()
      );

      let missing_root = dir.join("missing-repository");
      let error = canonicalize_git_repository(format!("{}\n", missing_root.display()).as_bytes()).unwrap_err();
      assert!(matches!(
        &error,
        Error::CanonicalizeGitRepository { path, .. } if path == &missing_root
      ));
      assert!(
        StdError::source(&error)
          .and_then(|source| source.downcast_ref::<IOError>())
          .is_some_and(|source| source.kind() == std::io::ErrorKind::NotFound)
      );
      std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn preserves_path_prefix_mismatch_source() {
      let error = vault_relative_path(
        Path::new("/tmp/synthetic-vault"),
        Path::new("/tmp/synthetic-repository"),
      )
      .unwrap_err();
      assert!(matches!(error, Error::VaultOutsideGitRepository { .. }));
      assert!(
        StdError::source(&error)
          .and_then(|source| source.downcast_ref::<StripPrefixError>())
          .is_some()
      );
    }
  }
}
