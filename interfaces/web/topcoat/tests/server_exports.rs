use sot_web_topcoat as web;

#[test]
fn server_exports_are_available_at_the_crate_root() {
  let _: fn(Option<String>) -> axum::Router = web::server::router;
  let _: fn(Option<String>) -> axum::Router = web::server::__internal::prelude::router;
  let _: fn(Option<String>) -> axum::Router = web::server::prelude::router;
  let _: fn(Option<String>) -> axum::Router = web::__internal::prelude::router;
  let _: fn(Option<String>) -> axum::Router = web::prelude::web_topcoat_router;
  let _: fn(Option<String>) -> axum::Router = web::web_topcoat_router;
  let _ = web::serve;
  let _ = web::serve_on;
  let _ = web::web_topcoat_serve;
  let _ = web::web_topcoat_serve_on;
}
