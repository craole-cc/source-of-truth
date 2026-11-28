mod app;
mod error;
mod pages;

pub mod prelude {
  pub(crate) use {
    super::{
      app::{
        router,
        serve,
      },
      error::{
        Error,
        Report,
        Result,
      },
      pages::home,
    },
    axum::{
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
      Result as MietteResult,
    },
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
use prelude::*;

#[tokio::main]
async fn main() -> Report<()> {
  serve().await?;
  Ok(())
}
