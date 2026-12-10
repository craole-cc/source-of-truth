pub mod __internal {
  pub mod prelude {
    pub use {
      crate::error::{
        Error,
        Report,
        Result,
      },
      dirs::home_dir,
      miette::{
        Result as MietteResult,
        miette,
      },
      sot_controller::{
        app::{
          open_with_config,
          run_with_config,
        },
        prelude::{
          ControllerOwnerSkillVisibility as OwnerSkillVisibility,
          ControllerVaultSetupOutcome as VaultSetupOutcome,
          ControllerVaultSetupRequest as VaultSetupRequest,
          ControllerVaultSetupSource as VaultSetupSource,
          ControllerVaultSetupState as VaultSetupState,
          controller_app_open,
          controller_app_open_headless,
          controller_app_open_with_browser,
          controller_app_restart,
          controller_app_run,
          controller_app_stop,
          controller_materialize_owner_skill_bundle,
          controller_materialize_skill_bundle,
          controller_probe_vault_setup as probe_vault_setup,
          controller_save_vault_config as save_vault_config,
          controller_selected_vault_path as selected_vault_path,
          controller_setup_vault as setup_vault,
          controller_validate_vault_config_name as validate_vault_config_name,
          controller_workspace_root,
        },
      },
      std::{
        env::args,
        io::{
          IsTerminal,
          Write,
          stdin,
          stdout,
        },
        path::{
          Path,
          PathBuf,
        },
        result::Result as StdResult,
      },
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

mod cli;
pub mod error;
#[cfg(target_os = "linux")]
mod public_broker;
mod setup;

pub mod prelude {
  pub use crate::error::{
    Error as CliError,
    Report as CliReport,
    Result as CliResult,
  };
}

pub use {
  cli::main,
  prelude::*,
};
