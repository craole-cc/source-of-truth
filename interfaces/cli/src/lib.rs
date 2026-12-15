pub mod __internal {
  pub mod prelude {
    pub(crate) use sot_macros::export_module;
    export_module!(crate, internal);
    pub use {
      crate::error::{
        Error,
        Report,
        Result,
        *,
      },
      dirs::home_dir,
      miette::{
        Diagnostic,
        Result as MietteResult,
        miette,
      },
      sot_controller::{
        app::{
          open_with_config,
          run_with_config,
          set_openbot_access,
        },
        prelude::*,
      },
      std::{
        env::{
          args,
          current_dir,
        },
        io::{
          Error as IOError,
          IsTerminal,
          Write,
          stderr,
          stdin,
          stdout,
        },
        iter::once,
        path::{
          Path,
          PathBuf,
        },
        result::Result as StdResult,
      },
      tracing::{
        error,
        info,
        warn,
      },
    };
    pub(crate) use {
      crate::setup,
      clap::{
        self,
        Args,
        CommandFactory,
        Parser,
        Subcommand,
        ValueEnum,
        error::ErrorKind,
      },
      tracing::Level,
    };
    #[cfg(target_os = "linux")]
    pub use {
      miette::{
        IntoDiagnostic,
        WrapErr,
      },
      rustix::fs::{
        Mode,
        OFlags,
        open,
      },
      serde::Deserialize,
      serde_json,
      sot_controller::app::{
        PublicArchiveSpec,
        PublicMcpBroker,
        PublicMcpBrokerConfig,
        PublicServingRuntimePaths,
        PublicVerifierRuntime,
      },
      std::{
        fs::File,
        io::Read,
        time::{
          Duration,
          Instant,
        },
      },
      tokio::{
        select,
        signal::unix::{
          SignalKind,
          signal,
        },
      },
    };
  }
}

sot_macros::export_tree! {
  root = "src/lib.rs",
  prefix = "",
  merge = true,
  overrides { error(prefix = "") { core(prefix = "cli", internal_prefix = ""), vault(prefix = "cli_vault", internal_prefix = "vault") } }
}

mod commands;
pub mod error;
#[cfg(target_os = "linux")]
mod public_broker;
mod setup;

pub mod prelude {
  crate::__internal::prelude::export_module!(crate, public);
}

pub use {
  commands::main,
  prelude::*,
};
