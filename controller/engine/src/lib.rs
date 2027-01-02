//! Owns the application and `NoteDiscovery` process lifecycle.

macros::export_tree! {
  root = "src/lib.rs",
  prefix = "engine",
  merge = true,
  module_aliases = true,
  overrides {}
}

pub mod app;
mod desktop;
pub mod error;
mod notes;
mod paths;
mod proc;
mod registry;
mod supervisor;
mod vault;

pub mod __internal {
  pub mod prelude {
    pub(crate) use macros::export_module;
    #[cfg(target_os = "linux")]
    pub(crate) use std::os::fd::AsFd;
    #[cfg(target_os = "linux")]
    pub(crate) use {
      std::mem::forget,
      tokio::task::{
        JoinHandle as TokioJoinHandle,
        spawn as tokio_spawn,
      },
    };
    export_module!(crate, internal);
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) use std::os::unix::fs::symlink;
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) use std::{
      env::split_paths,
      fs::create_dir,
    };
    #[cfg(test)]
    pub(crate) use std::{
      fs::{
        remove_dir_all,
        write,
      },
      sync::atomic::AtomicU64,
      thread::JoinHandle,
      time::{
        SystemTime,
        UNIX_EPOCH,
      },
    };
    #[cfg(test)]
    pub(crate) use tokio::spawn;
    pub(crate) use {
      crate::{
        desktop::{
          Desktop,
          DesktopSession,
        },
        error::{
          Error,
          Result,
        },
        notes::prelude::*,
        paths::{
          Paths,
          resolve,
        },
        proc::{
          command,
          identity,
          is_listening,
          ps_field,
          signal,
        },
        registry::{
          RegistryGuard,
          matches,
          read_registry,
          write_registry,
        },
        supervisor::{
          self,
          existing_notes,
          stop_legacy,
        },
        vault::{
          SetupService,
          VaultService,
          setup::{
            VaultAdoptionPreview,
            VaultSetupRequest,
            VaultSetupSource,
            VaultSetupState,
            normalize_vault_setup_path,
            probe_vault_setup,
            setup_vault,
            validate_vault_config_name,
          },
        },
      },
      api::{
        ApiError,
        Draft,
        Entry,
        EntryId,
        Guarded,
        Hit,
        Phase,
        Principal,
        Query,
        Revision,
        Status,
        Store,
        Visibility,
      },
      base64::{
        DecodeError as Base64DecodeError,
        Engine as Base64Engine,
        engine::general_purpose::STANDARD as BASE64_STANDARD,
      },
      configuration::{
        __internal::prelude::home_dir,
        Error as ConfigurationError,
        VaultChoice,
        VaultSource,
        choose_vault,
        config_path,
        expand_path,
        locate_vault,
        prelude::{
          APP_LOCK_FILE,
          APP_REGISTRY_FILE,
          DEFAULT_NOTES_PORT,
          DEFAULT_NOTES_PORT_SPAN,
          DEFAULT_NOTES_STATE_DIR,
          NOTES_POLL_INTERVAL_MS,
          NOTES_REGISTRY_FILE,
          NOTES_STARTUP_TIMEOUT_MS,
        },
        runtime_dir,
        server_port_pinned,
        server_ports,
        workspace_root,
      },
      getrandom::{
        Error as RandomError,
        getrandom,
      },
      miette::{
        Diagnostic,
        Result as MietteResult,
      },
      reqwest::{
        Client as AsyncHttpClient,
        Error as HttpError,
        blocking::Client as HttpClient,
        redirect::Policy as RedirectPolicy,
      },
      rustix::{
        event::{
          PollFd,
          PollFlags,
          poll,
        },
        fs::{
          AtFlags,
          Mode,
          OFlags,
          RenameFlags,
          ResolveFlags,
          XattrFlags,
          fcntl_getfl,
          fcntl_setfl,
          fremovexattr,
          fsetxattr,
          mkdirat,
          openat,
          openat2,
          renameat_with,
          unlinkat,
        },
        io::{
          Errno,
          write as write_fd,
        },
        process::{
          Pid,
          Signal,
          WaitId,
          WaitIdOptions,
          geteuid,
          kill_process,
          kill_process_group,
          waitid,
        },
        time::Timespec,
      },
      selectors::rules::{
        Context as SelectorContext,
        MATCH_BUDGET,
        Scope,
        matches_scope,
        run as run_rule_selection,
        select::Request as RuleSelectionRequest,
      },
      serde::{
        Deserialize,
        Deserializer,
        de::{
          Error as DeError,
          MapAccess,
          SeqAccess,
          Visitor,
        },
      },
      serde_json::{
        self,
        Error as JsonError,
        Map as JsonMap,
        Number as JsonNumber,
        Value,
        json,
      },
      sha2::{
        Digest,
        Sha256,
      },
      std::{
        collections::{
          HashMap,
          HashSet,
          hash_map::DefaultHasher,
        },
        env::{
          self,
          VarError,
          temp_dir,
        },
        error::Error as StdError,
        ffi::{
          OsStr,
          OsString,
        },
        fmt::{
          Formatter,
          Result as FmtResult,
          Write as FmtWrite,
        },
        fs::{
          self,
          DirBuilder,
          DirEntry,
          File,
          OpenOptions,
          Permissions,
          TryLockError,
          create_dir_all,
          read,
          read_dir,
          read_to_string,
          remove_dir,
          remove_file,
          rename,
          set_permissions,
          symlink_metadata,
        },
        future::{
          Future,
          pending,
        },
        hash::{
          Hash,
          Hasher,
        },
        io::{
          BufRead,
          BufReader,
          Error as IOError,
          ErrorKind,
          Read,
          Result as IOResult,
          Write as IOWrite,
        },
        net::{
          AddrParseError,
          Ipv4Addr,
          SocketAddr,
          SocketAddrV4,
          TcpListener as StdListener,
          TcpStream,
        },
        num::ParseIntError,
        path::{
          Component,
          Path,
          PathBuf,
          StripPrefixError,
        },
        process::{
          Child as ProcessChild,
          ChildStderr as ProcessChildStderr,
          ChildStdin as ProcessChildStdin,
          ChildStdout as ProcessChildStdout,
          Command,
          ExitStatus,
          Stdio,
          id,
        },
        result::Result as StdResult,
        str::{
          Utf8Error,
          from_utf8,
        },
        sync::{
          Arc,
          LazyLock,
          Mutex,
          atomic::{
            AtomicBool,
            Ordering,
          },
          mpsc::{
            Receiver,
            RecvTimeoutError,
            SyncSender,
            sync_channel,
          },
        },
        thread,
        time::{
          Duration,
          Instant,
        },
      },
      tokio::{
        io::{
          AsyncRead,
          AsyncReadExt,
          AsyncWrite,
          AsyncWriteExt,
          BufReader as TokioBufReader,
          split,
        },
        net::{
          TcpListener,
          UnixListener,
          UnixStream,
        },
        process::{
          Child,
          Command as TokioCommand,
        },
        select,
        sync::Mutex as AsyncMutex,
        task::{
          JoinError,
          spawn_blocking,
        },
        time::{
          sleep,
          timeout,
          timeout_at,
        },
        try_join,
      },
      toml_edit::{
        DocumentMut,
        Item,
        Table,
        TomlError,
        value,
      },
      web_shared::{
        content::{
          CollaboratorSession as WebCollaboratorSession,
          ConnectClient,
          ConnectClientStatus,
          CreatedInvite as WebCreatedInvite,
          GrantSummary as WebGrantSummary,
          InviteSummary as WebInviteSummary,
          LocalServicePhase,
          LocalServiceStatus,
          ProposalOverview as WebProposalOverview,
          RedeemedInvite as WebRedeemedInvite,
          SignedInInvite as WebSignedInInvite,
          VaultAdoptionPreview as WebVaultAdoptionPreview,
          VaultSetupOutcome as WebVaultSetupOutcome,
          VaultSetupPrefill as WebVaultSetupPrefill,
          VaultSetupRequest as WebVaultSetupRequest,
          VaultSetupSource as WebVaultSetupSource,
          VaultSetupStatus,
          VaultSyncOutcome as WebVaultSyncOutcome,
          VaultSyncPhase as WebVaultSyncPhase,
          VaultSyncStatus as WebVaultSyncStatus,
        },
        prelude::{
          ContentVaultFuture as VaultFuture,
          ContentVaultSearch as VaultSearch,
        },
      },
      web_topcoat::{
        Error as WebError,
        local as local_web,
      },
    };
    #[cfg(unix)]
    pub(crate) use {
      std::os::unix::{
        ffi::OsStrExt,
        fs::{
          DirBuilderExt,
          FileTypeExt,
          MetadataExt,
          OpenOptionsExt,
          PermissionsExt,
        },
        process::CommandExt,
      },
      tokio::signal::unix::{
        SignalKind,
        signal as tokio_signal,
      },
    };
  }
}

pub use __internal::prelude as _prelude;

pub mod prelude {
  use crate::__internal::prelude::export_module;
  export_module!(crate, public);
  pub use {
    crate::{
      app::OpenMode as EngineOpenMode,
      error::{
        Error as EngineErrorError,
        Report as EngineErrorReport,
        Result as EngineErrorResult,
      },
      vault::{
        OwnerSkillVisibility as EngineOwnerSkillVisibility,
        ProposalService as engine_vault_proposals_proposal_service,
        SubmitProposal as engine_vault_proposals_submit_proposal,
        materialize_owner_skill_bundle as engine_vault_skillsapi_materialize_owner_skill_bundle,
        materialize_owner_skill_bundle_with_refresh as engine_vault_skillsapi_materialize_owner_skill_bundle_with_refresh,
        materialize_skill_bundle as engine_vault_skillsapi_materialize_skill_bundle,
        materialize_skill_bundle_with_refresh as engine_vault_skillsapi_materialize_skill_bundle_with_refresh,
        seed_starter_vault as engine_seed_starter_vault,
        setup::{
          VaultAdoptionPreview as EngineVaultAdoptionPreview,
          VaultSetupOutcome as EngineVaultSetupOutcome,
          VaultSetupRequest as EngineVaultSetupRequest,
          VaultSetupSource as EngineVaultSetupSource,
          VaultSetupState as EngineVaultSetupState,
          VaultSyncOutcome as EngineVaultSyncOutcome,
          VaultSyncPhase as EngineVaultSyncPhase,
          normalize_vault_setup_path as engine_vault_setup_operations_normalize_vault_setup_path,
          offer_setup_prefill as engine_vault_setup_operations_offer_setup_prefill,
          preview_vault_adoption as engine_vault_setup_operations_preview_vault_adoption,
          preview_vault_adoption_with_snapshot as engine_vault_setup_operations_preview_vault_adoption_with_snapshot,
          probe_vault_setup as engine_vault_setup_config_probe_vault_setup,
          save_vault_config as engine_vault_setup_config_save_vault_config,
          save_vault_config_with_seed as engine_vault_setup_config_save_vault_config_with_seed,
          selected_vault_path as engine_vault_setup_config_selected_vault_path,
          setup_vault as engine_vault_setup_operations_setup_vault,
          sync_vault as engine_vault_setup_operations_sync_vault,
          validate_vault_config_name as engine_vault_setup_config_validate_vault_config_name,
          validate_vault_config_outside as engine_vault_setup_operations_validate_vault_config_outside,
          vault_seed_default as engine_vault_setup_config_vault_seed_default,
        },
      },
    },
    configuration::workspace_root as engine_configuration_resolved_workspace_root,
  };
}

pub use {
  crate::error::{
    Error,
    Report,
    Result,
  },
  prelude::*,
};
