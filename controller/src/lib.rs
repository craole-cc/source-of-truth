//! Owns the Source of Truth application and `NoteDiscovery` process lifecycle.

sot_macros::export_tree! {
  root = "src/lib.rs",
  prefix = "controller",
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
    pub(crate) use sot_macros::export_module;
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
      base64::{
        DecodeError as Base64DecodeError,
        Engine as Base64Engine,
        engine::general_purpose::STANDARD as BASE64_STANDARD,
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
      sot_configuration::{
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
          DEFAULT_VAULT_ROOT,
          NOTES_POLL_INTERVAL_MS,
          NOTES_REGISTRY_FILE,
          NOTES_STARTUP_TIMEOUT_MS,
        },
        runtime_dir,
        server_port_pinned,
        server_ports,
        workspace_root,
      },
      sot_selectors::rules::{
        Context as SelectorContext,
        MATCH_BUDGET,
        Scope,
        matches_scope,
        run as run_rule_selection,
        select::Request as RuleSelectionRequest,
      },
      sot_web_shared::{
        content::{
          ConnectClient,
          ConnectClientStatus,
          LocalServicePhase,
          LocalServiceStatus,
          VaultAdoptionPreview as WebVaultAdoptionPreview,
          VaultSetupOutcome as WebVaultSetupOutcome,
          VaultSetupRequest as WebVaultSetupRequest,
          VaultSetupSource as WebVaultSetupSource,
          VaultSetupStatus,
        },
        prelude::{
          ContentVaultDraft as VaultDraft,
          ContentVaultEntry as VaultEntry,
          ContentVaultFuture as VaultFuture,
          ContentVaultPhase as VaultPhase,
          ContentVaultSaveError as VaultSaveError,
          ContentVaultSearch as VaultSearch,
          ContentVaultSearchResult as VaultSearchResult,
          ContentVaultStatus as VaultStatus,
        },
      },
      sot_web_topcoat::{
        Error as WebError,
        local as local_web,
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
          var,
          var_os,
        },
        error::Error as StdError,
        ffi::{
          OsStr,
          OsString,
        },
        fmt::{
          Display,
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
      app::{
        OpenMode as ControllerOpenMode,
        is_running,
        open,
        open_headless,
        open_with_browser,
        restart,
        run,
        stop,
      },
      error::{
        Error,
        Report,
        Result,
        prelude::{
          ControllerErrorError,
          ControllerErrorReport,
          ControllerErrorResult,
        },
      },
      vault::{
        OwnerSkillVisibility as ControllerOwnerSkillVisibility,
        materialize_owner_skill_bundle as controller_materialize_owner_skill_bundle,
        materialize_owner_skill_bundle_with_refresh as controller_materialize_owner_skill_bundle_with_refresh,
        materialize_skill_bundle as controller_materialize_skill_bundle,
        materialize_skill_bundle_with_refresh as controller_materialize_skill_bundle_with_refresh,
        seed_starter_vault as controller_seed_starter_vault,
        setup::{
          VaultAdoptionPreview as ControllerVaultAdoptionPreview,
          VaultSetupOutcome as ControllerVaultSetupOutcome,
          VaultSetupRequest as ControllerVaultSetupRequest,
          VaultSetupSource as ControllerVaultSetupSource,
          VaultSetupState as ControllerVaultSetupState,
          normalize_vault_setup_path as controller_normalize_vault_setup_path,
          preview_vault_adoption as controller_preview_vault_adoption,
          preview_vault_adoption_with_snapshot as controller_preview_vault_adoption_with_snapshot,
          probe_vault_setup as controller_probe_vault_setup,
          save_vault_config as controller_save_vault_config,
          save_vault_config_with_seed as controller_save_vault_config_with_seed,
          selected_vault_path as controller_selected_vault_path,
          setup_vault as controller_setup_vault,
          validate_vault_config_name as controller_validate_vault_config_name,
          validate_vault_config_outside as controller_validate_vault_config_outside,
          vault_seed_default as controller_vault_seed_default,
        },
      },
    },
    sot_configuration::workspace_root as controller_workspace_root,
  };
}

pub use prelude::*;
