include!(concat!(env!("OUT_DIR"), "/metadata.rs"));
include!(concat!(env!("OUT_DIR"), "/content.rs"));

pub mod assets;
pub mod diagnostic;
pub mod error;
pub mod resolved;
pub mod toolchain;
pub mod vault;

macros::export_tree! {
  root = "src/lib.rs",
  prefix = "configuration",
  merge = true,
  overrides {
    assets(prefix = ""),
    error(prefix = ""),
    resolved(prefix = ""),
    diagnostic(prefix = ""),
    toolchain(prefix = ""),
    // vault(prefix = "vault")
  }
}

pub mod __internal {
  pub mod prelude {
    export_module!(crate, internal);
    pub use {
      crate::{
        __generated::prelude::*,
        // diagnostic::__internal::prelude::*,
      },
      dirs::{
        config_dir,
        home_dir,
      },
      macros::prelude::*,
      miette::{
        NamedSource,
        Result as MietteResult,
        SourceSpan,
      },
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
pub mod prelude {
  crate::__internal::prelude::export_module!(crate, public);
  pub use crate::{
    __generated::prelude::*,
    __generated_configuration_prelude::*,
  };
}

// Public aliases (ConfigurationError, configuration_resolved_*, ...)
// Internal names at crate root: resolved_env_key, resolved_server_port, Error, Result, ...
pub use {
  crate::__internal::prelude::*,
  prelude::*,
};
