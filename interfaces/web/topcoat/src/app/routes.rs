use crate::prelude::*;

async fn stylesheet() -> impl IntoResponse {
  ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], content::STYLESHEET)
}

async fn tailwind() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
    include_str!(concat!(env!("OUT_DIR"), "/tailwind.css")),
  )
}

pub fn router(notes_url: Option<String>) -> Router {
  Router::new()
    .route("/", get(home::landing))
    .route("/notes", get(home::notes))
    .route("/styles/landing.css", get(stylesheet))
    .route("/styles/tailwind.css", get(tailwind))
    .layer(Extension(notes_url))
}
