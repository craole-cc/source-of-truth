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
    export_module!(crate, internal);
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
        vault::VaultService,
      },
      getrandom::getrandom,
      miette::Result as MietteResult,
      rustix::{
        fs::{
          AtFlags,
          Mode,
          OFlags,
          RenameFlags,
          ResolveFlags,
          openat,
          openat2,
          renameat_with,
          unlinkat,
        },
        process::geteuid,
      },
      serde_json::{
        self,
        Value,
        json,
      },
      sha2::{
        Digest,
        Sha256,
      },
      sot_configuration::{
        Error as ConfigurationError,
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
        public_notes_dir,
        runtime_dir,
        server_port_pinned,
        server_ports,
        workspace_root,
      },
      sot_web_shared::prelude::{
        VaultDraft,
        VaultEntry,
        VaultFuture,
        VaultPhase,
        VaultSaveError,
        VaultSearch,
        VaultSearchResult,
        VaultStatus,
      },
      sot_web_topcoat::{
        Error as WebError,
        local as local_web,
        serve_on,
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
        ffi::OsString,
        fmt::Write as FmtWrite,
        fs::{
          self,
          DirBuilder,
          File,
          OpenOptions,
          Permissions,
          create_dir_all,
          read,
          read_to_string,
          remove_dir,
          remove_file,
          rename,
          set_permissions,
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
          Ipv4Addr,
          SocketAddrV4,
          TcpListener as StdListener,
          TcpStream,
        },
        path::{
          Component,
          Path,
          PathBuf,
        },
        process::{
          Child as ProcessChild,
          ChildStdin as ProcessChildStdin,
          ChildStdout as ProcessChildStdout,
          Command,
          ExitStatus,
          Stdio,
          id,
        },
        result::Result as StdResult,
        sync::{
          Arc,
          Mutex,
        },
        thread,
        time::Duration,
      },
      tokio::{
        io::{
          AsyncBufReadExt,
          AsyncReadExt,
          AsyncWriteExt,
          BufReader as TokioBufReader,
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
        time::sleep,
      },
    };
    #[cfg(unix)]
    pub(crate) use {
      std::os::unix::{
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
  pub use crate::{
    app::{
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
  };
}

pub use prelude::*;
