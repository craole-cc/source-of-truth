use crate::__internal::prelude::*;
export_module!(pages::shared);

pub(crate) fn routes() -> Router {
  Router::new()
    .route(ROUTE_STYLESHEET, get(stylesheet))
    .route(ROUTE_TAILWIND, get(tailwind))
    .route(ROUTE_THEME_SCRIPT, get(theme_script))
    .route("/icons/favicon.svg", get(favicon))
    .route("/images/sot-mark-on-light.svg", get(brand_mark))
    .route("/images/sot-mark-on-dark.svg", get(brand_mark_on_dark))
    .route("/images/sot-lockup-horizontal-on-light.svg", get(brand_lockup_on_light))
    .route("/images/sot-lockup-horizontal-on-dark.svg", get(brand_lockup_on_dark))
    .route("/images/sot-lockup-stacked-on-light.svg", get(brand_stacked_light))
    .route("/images/sot-lockup-stacked-on-dark.svg", get(brand_stacked_dark))
    .route("/images/sot-wordmark-on-light.svg", get(brand_wordmark_light))
    .route("/images/sot-wordmark-on-dark.svg", get(brand_wordmark_dark))
}

async fn brand_stacked_light() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "image/svg+xml")],
    include_str!(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../../../assets/images/logo/sot-lockup-stacked-on-light.svg"
    )),
  )
}

async fn brand_stacked_dark() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "image/svg+xml")],
    include_str!(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../../../assets/images/logo/sot-lockup-stacked-on-dark.svg"
    )),
  )
}

async fn brand_wordmark_light() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "image/svg+xml")],
    include_str!(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../../../assets/images/logo/sot-wordmark-on-light.svg"
    )),
  )
}

async fn brand_wordmark_dark() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "image/svg+xml")],
    include_str!(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../../../assets/images/logo/sot-wordmark-on-dark.svg"
    )),
  )
}

async fn favicon() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "image/svg+xml")],
    include_str!(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../../../assets/images/icon/favicon.svg"
    )),
  )
}

async fn brand_mark() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "image/svg+xml")],
    include_str!(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../../../assets/images/logo/sot-mark-on-light.svg"
    )),
  )
}

async fn brand_mark_on_dark() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "image/svg+xml")],
    include_str!(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../../../assets/images/logo/sot-mark-on-dark.svg"
    )),
  )
}

async fn brand_lockup_on_light() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "image/svg+xml")],
    include_str!(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../../../assets/images/logo/sot-lockup-horizontal-on-light.svg"
    )),
  )
}

async fn brand_lockup_on_dark() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "image/svg+xml")],
    include_str!(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../../../assets/images/logo/sot-lockup-horizontal-on-dark.svg"
    )),
  )
}

pub const ROUTE_STYLESHEET: &str = "/styles/app.css";
pub async fn stylesheet() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
    app_content::STYLESHEET,
  )
}

pub const ROUTE_TAILWIND: &str = "/styles/tailwind.css";
pub async fn tailwind() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
    include_str!(concat!(env!("OUT_DIR"), "/tailwind.css")),
  )
}

pub const ROUTE_THEME_SCRIPT: &str = "/scripts/theme-toggle.js";
pub async fn theme_script() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
    theme_content::SCRIPT,
  )
}
