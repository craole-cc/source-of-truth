//! Process lifecycle for the Source of Truth workspace.
//!
//! Owns the app process, the NoteDiscovery child process, their registry
//! files, and their teardown. Consumed by `sot-cli`; not itself a binary.

include!("error.rs");

mod app;
mod notes;
mod proc;
mod registry;
mod supervisor;

pub use {
  app::run,
  error::{
    Error,
    Result,
  },
  supervisor::{
    existing_notes,
    is_running,
    stop,
  },
};

pub mod prelude {
  pub use crate::error::prelude::{
    ErrorError as ControllerErrorError,
    ErrorResult as ControllerErrorResult,
  };
}

pub use prelude::*;

pub mod __internal {
  pub mod prelude {
    #[cfg(unix)]
    pub use std::os::unix::fs::{
      OpenOptionsExt,
      PermissionsExt,
      tokio::signal::unix::SignalKind,
      tokio::signal::unix::signal as tokio_signal,
    };
    pub use {
      crate::{
        error::prelude::*,
        notes::start_notes,
        paths::{
          PathBuf,
          Paths,
        },
        proc::{
          command,
          identity,
          signal,
        },
        registry::{
          RegistryGuard,
          matches,
          read_registry,
          write_registry,
        },
        supervisor::existing_notes,
      },
      miette::{
        IntoDiagnostic,
        Result as MietteResult,
        miette,
      },
      serde_json::json,
      std::{
        collections::HashMap,
        env::{
          var,
          var_os,
        },
        fs::{
          File,
          Permissions,
          create_dir_all,
          read_to_string,
          remove_file,
          rename,
          set_permissions,
        },
        io::{
          Error as IOError,
          ErrorKind,
          Read,
          Result as IOResult,
          Write,
        },
        net::Ipv4Addr,
        path::Path,
        process::{
          Command,
          id,
        },
        result::Result as StdResult,
        time::Duration,
      },
      tokio::{
        net::TcpListener,
        time::sleep,
      },
    };
  }
}
