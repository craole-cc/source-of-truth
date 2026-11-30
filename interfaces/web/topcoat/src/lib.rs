sot_macros::export_tree! {
  root = "src/lib.rs",
  prefix = "web_topcoat",
  merge = true,
  module_aliases = true,
  overrides {
    pages(module_prefix = "web_topcoat") {
      home(inherit = crate::__internal::prelude::home_content),
      notes(inherit = crate::__internal::prelude::notes_content),
    },
    server(prefix = ""),
  }
}

pub mod error;
pub mod pages;
pub mod server;

pub mod __internal {
  pub mod prelude {
    pub(crate) use sot_macros::export_module;

    export_module!(crate, internal);
    pub use {
      crate::{
        error::__internal::prelude::*,
        pages::{
          __internal::prelude::*,
          shared::layout,
        },
      },
      axum::{
        Extension,
        Router,
        http::{
          StatusCode,
          header,
        },
        response::{
          Html,
          IntoResponse,
          Response,
        },
        routing::get,
      },
      miette::Result as MietteResult,
      sot_configuration::server_port,
      sot_web_shared::_prelude::{
        app_content::BRAND,
        *,
      },
      std::{
        env::var,
        io::Error as IOError,
        net::Ipv4Addr,
        num::ParseIntError,
        result::Result as StdResult,
      },
      tokio::net::TcpListener,
      topcoat::{
        context::Cx,
        view::{
          Child,
          View,
          ViewExt,
          view,
        },
      },
    };
  }
}

pub use __internal::prelude as _prelude;

pub mod prelude {
  use crate::__internal::prelude::export_module;

  export_module!(crate, public);
  pub use crate::{
    error::prelude::*,
    pages::prelude::*,
  };
}

pub use {
  _prelude::*,
  prelude::*,
};
