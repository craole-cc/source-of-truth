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
async fn main() -> Result<(), Box<dyn std::error::Error>> {
  server::run().await
}
