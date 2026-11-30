sot_macros::define_preludes!(
  prefix(configuration)
  use { crate::__internal::prelude::* }
  export { Error, Report, Result }
  : items {
    /// Result type for configuration lookups.
    pub type Result<T> = StdResult<T, Error>;

    /// Miette report type for application entry points.
    pub type Report<T> = MietteResult<T>;

    /// Errors returned while resolving configuration values.
    #[derive(Debug, miette::Diagnostic, thiserror::Error)]
    pub enum Error {
      /// The configured server port is not a valid unsigned 16-bit integer.
      #[error("server port must be a valid port number")]
      InvalidServerPort(#[source] ParseIntError),

      /// The workspace manifest could not be read.
      #[error("could not read workspace manifest")]
      ReadWorkspaceManifest(#[source] IOError),

      /// The workspace manifest is not valid TOML.
      #[error("could not parse workspace manifest")]
      ParseWorkspaceManifest(#[source] TomlError),

      /// Required workspace metadata is missing.
      #[error("workspace metadata is missing: {0}")]
      MissingWorkspaceMetadata(&'static str),

      /// A toolchain command or output could not be processed.
      #[error("{0}")]
      Toolchain(String),

      /// The Rust compiler could not be started.
      #[error("could not run rustc")]
      RunRustc(#[source] IOError),

      /// The sysroot output was not valid UTF-8.
      #[error("rustc returned a non-UTF-8 sysroot")]
      InvalidSysroot(#[source] FromUtf8Error),

      /// The installed toolchain manifest could not be read or parsed.
      #[error("could not read installed toolchain manifest")]
      ReadInstalledManifest(#[source] IOError),

      #[error("could not parse installed toolchain manifest")]
      ParseInstalledManifest(#[source] TomlError),
    }
  }
);
