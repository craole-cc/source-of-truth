use crate::__internal::prelude::*;
export_module!(pages::shared);

pub(crate) fn routes() -> Router {
  Router::new()
    .route(ROUTE_STYLESHEET, get(stylesheet))
    .route(ROUTE_TAILWIND, get(tailwind))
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
            <title>(title)</title>
            <link rel="stylesheet" href=(ROUTE_STYLESHEET)>
            <link rel="stylesheet" href=(stylesheet)>
            <link rel="stylesheet" href=(ROUTE_TAILWIND)>
        </head>
        <body class=(body_class)>(child)</body>
    </html>
}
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
