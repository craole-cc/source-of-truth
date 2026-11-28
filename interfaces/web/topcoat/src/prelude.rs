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
