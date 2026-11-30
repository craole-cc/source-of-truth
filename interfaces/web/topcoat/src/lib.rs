pub mod app;
pub mod error;
pub mod views;

pub mod __internal {
  pub mod prelude {
    pub use {
      crate::{
        app::__internal::prelude::*,
        error::__internal::prelude::*,
        views::__internal::prelude::*,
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
}

pub use __internal::prelude as _prelude;

pub mod prelude {
  pub use crate::{
    app::prelude::*,
    error::prelude::*,
    views::prelude::*,
  };
}

pub use _prelude::*;
