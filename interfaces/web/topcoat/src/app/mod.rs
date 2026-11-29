pub mod routes;
pub mod server;

pub mod _prelude {
  pub use super::{
    routes::router,
    server::{
      serve,
      serve_on,
    },
  };
}
pub mod prelude {
  pub use super::_prelude::{
    router as web_topcoat_router,
    serve as web_topcoat_serve,
    serve_on as web_topcoat_serve_on,
  };
}
pub use _prelude::*;
