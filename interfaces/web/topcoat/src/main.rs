mod app;
mod error;
mod pages;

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
  app::run().await.map_err(miette::Report::new)
}
