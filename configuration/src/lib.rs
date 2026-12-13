//! Project defaults generated from workspace metadata.

include!("__resolved.rs");
include!("error.rs");
include!("vault.rs");
include!("toolchain.rs");
mod diagnostic_source;
include!(concat!(env!("OUT_DIR"), "/metadata.rs"));

pub use {
  __resolved::__internal::prelude::{
    STYLES_DIR,
    TAILWIND_STYLESHEET,
    public_notes_dir,
    runtime_dir,
    server_port,
    server_port_pinned,
    server_ports,
    workspace_root,
  },
  error::__internal::prelude::{
    Error,
    Report,
    Result,
  },
  vault::__internal::prelude::{
    VaultChoice,
    VaultLocation,
    VaultSource,
    choose_vault,
    config_path,
    expand_path,
    locate_vault,
    resolve_vault,
    resolve_vault_with_config,
  },
};

pub mod prelude {
  pub use crate::{
    __generated::prelude::*,
    __generated_configuration_prelude::*,
    __resolved::prelude::{
      RESOLVED_STYLES_DIR as CONFIGURATION_RESOLVED_STYLES_DIR,
      RESOLVED_TAILWIND_STYLESHEET as CONFIGURATION_RESOLVED_TAILWIND_STYLESHEET,
      resolved_public_notes_dir as configuration_resolved_public_notes_dir,
      resolved_runtime_dir as configuration_resolved_runtime_dir,
      resolved_server_port as configuration_resolved_server_port,
      resolved_server_port_pinned as configuration_resolved_server_port_pinned,
      resolved_server_ports as configuration_resolved_server_ports,
      resolved_workspace_root as configuration_resolved_workspace_root,
    },
    error::{
      Error as ConfigurationError,
      Report as ConfigurationReport,
      Result as ConfigurationResult,
      prelude::{
        ErrorError as ConfigurationErrorError,
        ErrorReport as ConfigurationErrorReport,
        ErrorResult as ConfigurationErrorResult,
      },
    },
  };
}

pub use prelude::*;

pub mod __internal {
  pub mod prelude {
    pub(crate) use crate::diagnostic_source::redact_toml_source;
    pub use {
      crate::{
        __resolved::prelude::*,
        DEFAULT_VAULT_ROOT,
        error::{
          __internal::prelude::*,
          prelude::*,
        },
        prelude::*,
      },
      dirs::{
        config_dir,
        home_dir,
      },
      miette::{
        NamedSource,
        Result as MietteResult,
        SourceSpan,
      },
      sot_macros::prelude::*,
      std::{
        env::{
          args,
          var,
          var_os,
        },
        error::Error as StdError,
        fs::read_to_string,
        io::Error as IOError,
        num::ParseIntError,
        ops::RangeInclusive,
        path::{
          Path,
          PathBuf,
          StripPrefixError,
        },
        process::{
          Command,
          Output,
          exit,
        },
        result::Result as StdResult,
        str::Utf8Error,
        string::FromUtf8Error,
      },
      toml::{
        de::Error as TomlError,
        ser::Error as TomlSerializeError,
      },
    };
  }
}

#[cfg(test)]
mod tests {
  use {
    super::{
      __generated,
      __internal,
      __resolved::public_notes_dir,
      Error,
      prelude,
      server_port,
    },
    __internal::prelude::{
      DEFAULT_VAULT_PUBLIC,
      Path,
    },
  };

  #[test]
  fn preserves_configuration_exports_and_generated_metadata() {
    let _: fn() -> Result<u16, Error> = server_port;
    let _: Option<prelude::ConfigurationError> = None;
    assert_eq!(__generated::prelude::APP_NAME, "Source of Truth");
    assert_eq!(prelude::APP_NAME, "Source of Truth");
    let _: fn() -> Result<u16, Error> = __internal::prelude::resolved_server_port;
  }

  #[test]
  fn public_notes_directory_uses_the_selected_vault_root() {
    let vault_root = Path::new("/external/knowledge");

    assert_eq!(public_notes_dir(vault_root), vault_root.join(DEFAULT_VAULT_PUBLIC));
  }
}
