use crate::{ prelude::*};

async fn stylesheet() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
    content::STYLESHEET,
  )
}

async fn tailwind() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
    include_str!(concat!(env!("OUT_DIR"), "/tailwind.css")),
  )
}

pub(crate) fn router() -> Router {
  Router::new()
    .route("/", get(home::landing))
    .route("/styles/landing.css", get(stylesheet))
    .route("/styles/tailwind.css", get(tailwind))
}
