mod app;
mod error;
mod pages;

pub mod prelude {
  pub(crate) use {
    super::{
      app::router,
      error::{
        Error,
        Result,
      },
      pages::home,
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
    miette::Diagnostic,
    sot_web_shared::home as content,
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
pub use app::{
  serve,
  serve_on,
};
