mod error;
mod pages;
mod routes;
mod server;

pub mod prelude {
  pub(crate) use {
    axum::{
      Router,
      http::{StatusCode, header},
      response::{Html, IntoResponse, Response},
      routing::get,
    },
    sot_web_shared::home as content,
    topcoat::{
      context::Cx,
      view::{ViewExt, view},
    },
  };
}

#[tokio::main]
async fn main() -> miette::Result<()> {
  server::run().await.map_err(miette::Report::new)
}
