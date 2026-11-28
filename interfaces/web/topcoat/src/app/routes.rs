use crate::prelude::*;

async fn stylesheet() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
    content::STYLESHEET,
  )
}

pub(crate) fn router() -> Router {
  Router::new()
    .route("/", get(crate::pages::home::landing))
    .route("/styles/landing.css", get(stylesheet))
}
