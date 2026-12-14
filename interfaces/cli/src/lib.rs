pub mod __internal {
  pub mod prelude {
    pub(crate) use crate::setup;
    pub use {
      crate::error::{
        Error,
        Error as CliError,
        Report,
        Result,
        VaultError,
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
        prelude::{
          ControllerOpenMode as OpenMode,
          ControllerOwnerSkillVisibility as OwnerSkillVisibility,
          ControllerVaultAdoptionPreview as VaultAdoptionPreview,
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
          controller_materialize_owner_skill_bundle_with_refresh,
          controller_materialize_skill_bundle,
          controller_materialize_skill_bundle_with_refresh,
          controller_normalize_vault_setup_path as normalize_vault_setup_path,
          controller_preview_vault_adoption as preview_vault_adoption,
          controller_preview_vault_adoption_with_snapshot as preview_vault_adoption_with_snapshot,
          controller_probe_vault_setup as probe_vault_setup,
          controller_save_vault_config_with_seed as save_vault_config_with_seed,
          controller_seed_starter_vault as seed_starter_vault,
          controller_selected_vault_path as selected_vault_path,
          controller_setup_vault as setup_vault,
          controller_validate_vault_config_name as validate_vault_config_name,
          controller_validate_vault_config_outside as validate_vault_config_outside,
          controller_vault_seed_default as vault_seed_default,
          controller_workspace_root,
        },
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

mod commands;
pub mod error;
#[cfg(target_os = "linux")]
mod public_broker;
mod setup;

pub mod prelude {
  pub use crate::error::prelude::{
    CliError,
    CliReport,
    CliResult,
    CliVaultError,
  };
}

pub use {
  commands::main,
  prelude::*,
};
