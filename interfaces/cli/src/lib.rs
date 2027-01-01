pub mod __internal {
  pub mod prelude {
    pub(crate) use macros::export_module;
    export_module!(crate, internal);
    pub use {
      crate::error::{
        Error,
        Report,
        Result,
        prelude::{
          CliError,
          CliReport,
          CliResult,
          CliVaultError,
        },
      },
      dirs::home_dir,
      engine::{
        app::{
          open_with_config,
          run_with_config,
          set_openbot_access,
        },
        prelude::*,
      },
      miette::{
        Diagnostic,
        Result as MietteResult,
        miette,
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
      engine::prelude::{
        engine_configuration_resolved_workspace_root as engine_workspace_root,
        engine_vault_proposals_proposal_service as ProposalService,
        engine_vault_proposals_submit_proposal as SubmitProposal,
        engine_vault_setup_config_probe_vault_setup as engine_probe_vault_setup,
        engine_vault_setup_config_save_vault_config_with_seed as engine_save_vault_config_with_seed,
        engine_vault_setup_config_selected_vault_path as engine_selected_vault_path,
        engine_vault_setup_config_validate_vault_config_name as engine_validate_vault_config_name,
        engine_vault_setup_config_vault_seed_default as engine_vault_seed_default,
        engine_vault_setup_operations_normalize_vault_setup_path as engine_normalize_vault_setup_path,
        engine_vault_setup_operations_preview_vault_adoption_with_snapshot as engine_preview_vault_adoption_with_snapshot,
        engine_vault_setup_operations_setup_vault as engine_setup_vault,
        engine_vault_setup_operations_sync_vault as engine_sync_vault,
        engine_vault_setup_operations_validate_vault_config_outside as engine_validate_vault_config_outside,
        engine_vault_skillsapi_materialize_owner_skill_bundle_with_refresh as engine_materialize_owner_skill_bundle_with_refresh,
        engine_vault_skillsapi_materialize_skill_bundle_with_refresh as engine_materialize_skill_bundle_with_refresh,
      },
      tracing::Level,
    };
    #[cfg(target_os = "linux")]
    pub use {
      engine::app::{
        PublicArchiveSpec,
        PublicMcpBroker,
        PublicMcpBrokerConfig,
        PublicServingRuntimePaths,
        PublicVerifierRuntime,
      },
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

macros::export_tree! {
  root = "src/lib.rs",
  prefix = "",
  merge = true,
  overrides {}
}

mod commands;
pub mod error;
#[cfg(target_os = "linux")]
mod public_broker;
mod setup;

pub mod prelude {
  crate::__internal::prelude::export_module!(crate, public);
  pub use crate::error::{
    prelude::{
      CliError,
      CliReport,
      CliResult,
      CliVaultError,
    },
    vault::Error as VaultError,
  };
}

pub use {
  commands::main,
  prelude::*,
};
