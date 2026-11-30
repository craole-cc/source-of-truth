//! Project defaults generated from workspace metadata.

include!("error.rs");

include!("__resolved.rs");

include!(concat!(env!("OUT_DIR"), "/metadata.rs"));

pub use {
  __resolved::__internal::prelude::{
    public_notes_dir,
    server_port,
    server_port_pinned,
    server_ports,
  },
  error::__internal::prelude::{
    Error,
    Report,
    Result,
  },
};

pub mod prelude {
  pub use crate::{
    __generated::prelude::*,
    __resolved::prelude::*,
    error::prelude::{
      ConfigurationError,
      ConfigurationReport,
      ConfigurationResult,
    },
  };
}

pub mod __internal {
  pub mod prelude {
    pub use {
      crate::{
        __resolved::__internal::prelude::*,
        error::__internal::prelude::*,
        prelude::*,
      },
      miette::Result as MietteResult,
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
        path::Path,
        process::{
          Command,
          exit,
        },
        result::Result as StdResult,
        string::FromUtf8Error,
      },
      toml::de::Error as TomlError,
    };
  }
}

#[cfg(test)]
mod tests {
  use super::{
    __generated,
    __internal,
    Error,
    prelude,
    server_port,
  };

  #[test]
  fn preserves_configuration_exports_and_generated_metadata() {
    let _: fn() -> Result<u16, Error> = server_port;
    let _: Option<prelude::ConfigurationError> = None;
    assert_eq!(__generated::prelude::APP_NAME, "Source of Truth");
    assert_eq!(prelude::APP_NAME, "Source of Truth");
    let _: fn() -> Result<u16, Error> = __internal::prelude::server_port;
  }
}
