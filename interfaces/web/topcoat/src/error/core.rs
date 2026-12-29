use crate::__internal::prelude::*;

#[macros::prelude(prefix = "web_topcoat")]
mod definitions {
  use crate::_prelude::*;

  pub type Result<T> = StdResult<T, Error>;
  pub type Report<T> = MietteResult<T>;

  #[derive(Debug, miette::Diagnostic, thiserror::Error)]
  pub enum Error {
    #[error("Could not run Git for Public Notes")]
    #[diagnostic(code(web_topcoat::public_notes_git))]
    PublicNotesGit {
      #[source]
      source: IOError,
    },
    #[error("Git failed while preparing Public Notes: {status}")]
    #[diagnostic(code(web_topcoat::public_notes_git_status))]
    PublicNotesGitStatus { status: ExitStatus },
    #[error("Could not select the committed Public Notes projection")]
    #[diagnostic(code(web_topcoat::public_notes_projection))]
    PublicNotesProjection {
      #[source]
      #[diagnostic_source]
      source: ProjectionError,
    },
    #[error("Public Notes contains invalid UTF-8")]
    #[diagnostic(code(web_topcoat::public_notes_text))]
    PublicNotesText {
      #[source]
      source: FromUtf8Error,
    },
    #[error("Public note not found")]
    #[diagnostic(code(web_topcoat::public_notes_missing))]
    PublicNotesMissing,
    #[error("could not generate private browser credentials")]
    #[diagnostic(
      code(web_topcoat::random_generation),
      help("Check operating system randomness and retry.")
    )]
    RandomGeneration {
      #[source]
      source: RandomError,
    },
    #[error("invalid private browser session")]
    #[diagnostic(
      code(web_topcoat::invalid_private_session),
      help("Start a new private browser session.")
    )]
    InvalidPrivateSession,
    #[error("private browser launch state is unavailable")]
    #[diagnostic(code(web_topcoat::lock_poisoned), help("Restart the local application."))]
    LockPoisoned,
    #[error("PORT must be a valid port number")]
    #[diagnostic(code(web_topcoat::invalid_port), help("Set a valid port number."))]
    InvalidPort {
      #[source]
      source: ParseIntError,
    },
    #[error("Could not resolve the web server port")]
    #[diagnostic(
      code(web_topcoat::configuration),
      help("Correct the underlying configuration problem.")
    )]
    Configuration {
      #[source]
      #[diagnostic_source]
      source: ConfigurationError,
    },
    #[error("Could not bind the web server to localhost:{port}")]
    #[diagnostic(code(web_topcoat::bind), help("Free the port or choose another one."))]
    Bind {
      port: u16,
      #[source]
      source: IOError,
    },
    #[error("The web server stopped unexpectedly")]
    #[diagnostic(code(web_topcoat::serve), help("Check the server's underlying failure and retry."))]
    Serve {
      #[source]
      source: IOError,
    },
  }
}

pub use definitions::{
  Error,
  Report,
  Result,
};

impl From<ConfigurationError> for Error {
  fn from(source: ConfigurationError) -> Self {
    match source {
      ConfigurationError::InvalidServerPort(source) => Self::InvalidPort { source },
      source => Self::Configuration { source },
    }
  }
}
