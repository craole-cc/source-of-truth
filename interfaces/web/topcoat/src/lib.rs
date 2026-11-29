pub mod app;
pub mod error;
pub mod views;

pub mod _prelude {
  pub use {
    crate::{
      app::_prelude::*,
      error::_prelude::*,
      views::_prelude::*,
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
    miette::{
      Diagnostic,
      // Report as MietteReport,
      Result as MietteResult,
    },
    sot_configuration::server_port,
    sot_web_shared::_prelude::*,
    std::{
      io::Error as IOError,
      net::Ipv4Addr,
      num::ParseIntError,
      result::Result as StdResult,
    },
    thiserror::Error as ThisError,
    tokio::net::TcpListener,
    topcoat::{
      context::Cx,
      view::{
        ViewExt,
        view,
      },
    },
  };
}
pub mod prelude {
  pub use crate::{
    app::prelude::*,
    error::prelude::*,
    views::prelude::*,
  };
}

pub use _prelude::*;
