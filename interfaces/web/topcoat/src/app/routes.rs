use crate::{pages::home, prelude::*};

async fn stylesheet() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
    content::STYLESHEET,
  )
}

pub(crate) fn router() -> Router {
  Router::new()
    .route("/", get(home::landing))
    .route("/styles/landing.css", get(stylesheet))
}
