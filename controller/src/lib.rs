//! Owns the Source of Truth application and `NoteDiscovery` process lifecycle.

sot_macros::export_tree! {
  root = "src/lib.rs",
  prefix = "controller",
  merge = true,
  module_aliases = true,
  modules { app }
}

pub mod app;
pub mod error;
mod notes;
mod paths;
mod proc;
mod registry;
mod supervisor;

pub mod __internal {
  pub mod prelude {
    pub(crate) use sot_macros::export_module;
    export_module!(crate, internal);
    pub(crate) use {
      crate::{
        error::{
          Error,
          Result,
        },
        notes::{
          config::notes_config,
          start_notes,
        },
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
      },
      miette::{
        Context,
        Diagnostic,
        IntoDiagnostic,
        Report,
        Result as MietteResult,
        miette,
      },
      serde_json::json,
      sot_configuration::{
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
      sot_web_topcoat::serve_on,
      std::{
        collections::HashMap,
        env::{
          VarError,
          var,
          var_os,
        },
        fmt::Write as FmtWrite,
        fs::{
          File,
          OpenOptions,
          Permissions,
          create_dir_all,
          read,
          read_to_string,
          remove_file,
          rename,
          set_permissions,
        },
        future::{
          Future,
          pending,
        },
        io::{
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
          Path,
          PathBuf,
        },
        process::{
          Command,
          Stdio,
          id,
        },
        result::Result as StdResult,
        time::Duration,
      },
      tokio::{
        net::TcpListener,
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
      restart,
      run,
      stop,
    },
    error::{
      Error,
      Result,
      prelude::{
        ControllerErrorError,
        ControllerErrorResult,
      },
    },
  };
}

pub use prelude::*;
