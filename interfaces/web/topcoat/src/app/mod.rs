pub mod routes;
pub mod server;

#[sot_macros::prelude(exports(
  router as web_topcoat_router,
  serve as web_topcoat_serve,
  serve_on as web_topcoat_serve_on,
))]
mod exports {
  pub use super::{
    routes::router,
    server::{
      serve,
      serve_on,
    },
  };
}

pub use exports::{
  __internal,
  __internal::prelude::*,
  prelude,
};
