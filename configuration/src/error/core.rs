use crate::__internal::prelude::*;

/// Result type for configuration lookups.
pub type Result<T> = StdResult<T, Error>;

/// Miette report type for application entry points.
pub type Report<T> = MietteResult<T>;

/// Errors returned while resolving configuration values.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// A home directory is required to expand the selected path.
  #[error("cannot expand ~ without a home directory")]
  #[diagnostic(
    code(configuration::missing_home_directory),
    help("Set a home directory or use an absolute path.")
  )]
  MissingHomeDirectory,

  /// The selected path is not absolute.
  #[error("vault path must be absolute or start with ~/: {path}")]
  #[diagnostic(code(configuration::invalid_vault_path), help("Choose an absolute vault path."))]
  InvalidVaultPath {
    /// The selected path.
    path: String,
  },

  /// The vault configuration could not be parsed.
  #[error("vault config is not valid TOML")]
  #[diagnostic(
    code(configuration::vault_config_parse),
    help("Correct the vault configuration TOML.")
  )]
  VaultConfigParse {
    /// The parser error with redacted input.
    #[source]
    source: Box<TomlError>,
    /// The redacted configuration text.
    #[source_code]
    text: NamedSource<String>,
    /// The location reported by the parser.
    #[label("invalid TOML")]
    span: Option<SourceSpan>,
  },

  /// An additional vault source (§6 D3) is misconfigured.
  #[error("invalid vault source '{name}': {detail}")]
  #[diagnostic(
    code(configuration::invalid_vault_source),
    help("Name sources under [vaults.<name>.sources] with absolute paths; 'canonical' is reserved.")
  )]
  InvalidVaultSource {
    /// The source name as written (or `sources` for shape errors).
    name: String,
    /// What is wrong with it.
    detail: String,
  },

  /// The default vault has no corresponding definition.
  #[error("default vault '{name}' is not defined in the vault config")]
  #[diagnostic(
    code(configuration::default_vault_not_defined),
    help("Define the named vault or choose another default.")
  )]
  DefaultVaultNotDefined {
    /// The name selected as the default.
    name: String,
  },

  /// The vault is not in a Git repository.
  #[error("The vault is not inside a git repository: {}", .path.display())]
  #[diagnostic(
    code(configuration::vault_not_git_repository),
    help("Choose a vault inside a Git repository.")
  )]
  VaultNotGitRepository {
    /// The selected vault path.
    path: PathBuf,
  },

  /// The repository-relative vault path is not UTF-8.
  #[error("vault path is not valid UTF-8: {}", .path.display())]
  #[diagnostic(
    code(configuration::invalid_vault_relative_path_encoding),
    help("Choose a path representable as UTF-8.")
  )]
  InvalidVaultRelativePathEncoding {
    /// The selected vault path.
    path: PathBuf,
  },

  /// The vault configuration could not be read.
  #[error("could not read the vault config: {}", .path.display())]
  #[diagnostic(
    code(configuration::read_vault_config),
    help("Check the configuration path and permissions.")
  )]
  ReadVaultConfig {
    /// The configuration file path.
    path: PathBuf,
    /// The filesystem error.
    #[source]
    source: IOError,
  },

  /// The selected vault directory could not be canonicalized.
  #[error("The vault directory does not exist: {}", .path.display())]
  #[diagnostic(
    code(configuration::canonicalize_vault_directory),
    help("Check that the directory exists and is accessible.")
  )]
  CanonicalizeVaultDirectory {
    /// The selected directory.
    path: PathBuf,
    /// The operating-system error.
    #[source]
    source: IOError,
  },

  /// The Git command could not be started for the selected vault.
  #[error("could not run git in the vault directory {}", .directory.display())]
  #[diagnostic(code(configuration::start_git), help("Install Git and check PATH."))]
  StartGit {
    /// The directory from which Git would have been run.
    directory: PathBuf,
    /// The process-start error.
    #[source]
    source: IOError,
  },

  /// Git returned a repository path that was not valid UTF-8.
  #[error("git returned a repository path that was not valid UTF-8")]
  #[diagnostic(
    code(configuration::invalid_git_repository_path),
    help("Check the Git output encoding.")
  )]
  InvalidGitRepositoryPath(#[source] Utf8Error),

  /// The Git repository path returned by Git could not be canonicalized.
  #[error("could not resolve git repository path {}", .path.display())]
  #[diagnostic(
    code(configuration::canonicalize_git_repository),
    help("Check the repository path and permissions.")
  )]
  CanonicalizeGitRepository {
    /// The repository path returned by Git.
    path: PathBuf,
    /// The operating-system error.
    #[source]
    source: IOError,
  },

  /// The vault path could not be made relative to the selected Git repository.
  #[error(
      "the vault directory {} is not inside git repository {}",
      .vault.display(),
      .repository.display()
    )]
  #[diagnostic(
    code(configuration::vault_outside_git_repository),
    help("Choose a vault inside the repository.")
  )]
  VaultOutsideGitRepository {
    /// The canonical vault directory.
    vault: PathBuf,
    /// The canonical Git repository directory.
    repository: PathBuf,
    /// The path-prefix error.
    #[source]
    source: StripPrefixError,
  },

  /// The workspace root could not be resolved.
  #[error("could not resolve workspace root")]
  #[diagnostic(
    code(configuration::resolve_workspace_root),
    help("Check the workspace path and permissions.")
  )]
  ResolveWorkspaceRoot(#[source] IOError),

  /// The configured server port is not a valid unsigned 16-bit integer.
  #[error("server port must be a valid port number")]
  #[diagnostic(code(configuration::invalid_server_port), help("Set a valid port number."))]
  InvalidServerPort(#[source] ParseIntError),

  /// The workspace manifest could not be read.
  #[error("could not read workspace manifest")]
  #[diagnostic(
    code(configuration::read_workspace_manifest),
    help("Check that Cargo.toml is readable.")
  )]
  ReadWorkspaceManifest(#[source] IOError),

  /// The workspace manifest is not valid TOML.
  #[error("could not parse workspace manifest")]
  #[diagnostic(
    code(configuration::parse_workspace_manifest),
    help("Correct the workspace manifest TOML.")
  )]
  ParseWorkspaceManifest {
    /// The parser error with redacted input.
    #[source]
    source: Box<TomlError>,
    /// The redacted manifest text.
    #[source_code]
    text: NamedSource<String>,
    /// The location reported by the parser.
    #[label("invalid TOML")]
    span: Option<SourceSpan>,
  },

  /// Required workspace metadata is missing.
  #[error("workspace metadata is missing: {0}")]
  #[diagnostic(
    code(configuration::missing_workspace_metadata),
    help("Restore the named workspace metadata.")
  )]
  MissingWorkspaceMetadata(&'static str),

  /// Toolchain metadata could not be serialized.
  #[error("could not serialize toolchain metadata")]
  #[diagnostic(
    code(configuration::serialize_toolchain_metadata),
    help("Check the toolchain metadata.")
  )]
  SerializeToolchainMetadata(#[source] TomlSerializeError),

  /// The compiler did not return a sysroot.
  #[error("cannot determine Rust sysroot")]
  #[diagnostic(
    code(configuration::missing_sysroot),
    help("Install or select the configured toolchain.")
  )]
  MissingSysroot,

  /// The installed toolchain differs from the configured channel.
  #[error("Rust toolchain does not match {channel}")]
  #[diagnostic(code(configuration::toolchain_mismatch), help("Select the configured toolchain."))]
  ToolchainMismatch {
    /// The required channel.
    channel: String,
  },

  /// A required toolchain component is missing.
  #[error("missing {component}")]
  #[diagnostic(
    code(configuration::missing_toolchain_component),
    help("Install the named component.")
  )]
  MissingToolchainComponent {
    /// The required component.
    component: &'static str,
  },

  /// The toolchain helper was called with invalid arguments.
  #[error("invalid toolchain command")]
  #[diagnostic(
    code(configuration::invalid_toolchain_command),
    help("Use toolchain {{describe|env|check|vault-root [root [config]]}}.")
  )]
  InvalidToolchainCommand,

  /// The Rust compiler could not be started.
  #[error("could not run rustc")]
  #[diagnostic(
    code(configuration::run_rustc),
    help("Install the configured compiler and check PATH.")
  )]
  RunRustc(#[source] IOError),

  /// The sysroot output was not valid UTF-8.
  #[error("rustc returned a non-UTF-8 sysroot")]
  #[diagnostic(code(configuration::invalid_sysroot), help("Check the compiler output encoding."))]
  InvalidSysroot(#[source] FromUtf8Error),

  /// The installed toolchain manifest could not be read or parsed.
  #[error("could not read installed toolchain manifest")]
  #[diagnostic(
    code(configuration::read_installed_manifest),
    help("Check the installed manifest and its permissions.")
  )]
  ReadInstalledManifest(#[source] IOError),

  /// The installed toolchain manifest is not valid TOML.
  #[error("could not parse installed toolchain manifest")]
  #[diagnostic(
    code(configuration::parse_installed_manifest),
    help("Repair or reinstall the toolchain manifest.")
  )]
  ParseInstalledManifest {
    /// The parser error with redacted input.
    #[source]
    source: Box<TomlError>,
    /// The redacted manifest text.
    #[source_code]
    text: NamedSource<String>,
    /// The location reported by the parser.
    #[label("invalid TOML")]
    span: Option<SourceSpan>,
  },
}
