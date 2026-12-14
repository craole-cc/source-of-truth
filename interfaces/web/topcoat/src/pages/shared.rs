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
}

pub fn layout<'a>(
  cx: &'a Cx,
  title: &'a str,
  description: Option<&'a str>,
  stylesheet: &'a str,
  body_class: &'a str,
  child: impl View + 'a,
) -> impl View + 'a {
  layout_with_refresh(cx, title, description, stylesheet, body_class, None, child)
}

pub fn layout_with_refresh<'a>(
  cx: &'a Cx,
  title: &'a str,
  description: Option<&'a str>,
  stylesheet: &'a str,
  body_class: &'a str,
  refresh_seconds: Option<u16>,
  child: impl View + 'a,
) -> impl View + 'a {
  let child = Child::new(child);
  let browser_title = browser_title(title);
  view! {
    <!DOCTYPE html>
    <html lang="en">
        <head>
            <meta charset="utf-8">
            <meta name="viewport" content="width=device-width, initial-scale=1">
            if let Some(description) = description {
                <meta name="description" content=(description)>
            }
            if let Some(seconds) = refresh_seconds {
                <meta http-equiv="refresh" content=(seconds.to_string())>
            }
            <title>(browser_title.as_str())</title>
            <link rel="icon" type="image/svg+xml" href="/icons/favicon.svg">
            <link rel="stylesheet" href=(ROUTE_STYLESHEET)>
            <link rel="stylesheet" href=(stylesheet)>
            <link rel="stylesheet" href=(ROUTE_TAILWIND)>
            <script src=(ROUTE_THEME_SCRIPT)></script>
        </head>
        <body class=(body_class)>(child)</body>
    </html>
}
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

pub(crate) fn browser_title(title: &str) -> String {
  format!("SOT - {title}")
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

#[cfg(test)]
mod tests {
  use super::browser_title;

  #[test]
  fn browser_title_prefixes_each_page_title() {
    assert_eq!(browser_title("Source of Truth"), "SOT - Source of Truth");
    assert_eq!(browser_title("Public Notes"), "SOT - Public Notes");
    assert_eq!(browser_title("Vault Search"), "SOT - Vault Search");
  }
}
