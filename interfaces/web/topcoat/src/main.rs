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
    sot_web_shared::home as content,
    std::{
      env::{
        VarError,
        var,
      },
      net::Ipv4Addr,
    },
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
async fn main() -> miette::Result<()> {
  serve().await.map_err(miette::Report::new)
}
