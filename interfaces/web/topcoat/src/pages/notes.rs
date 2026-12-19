use crate::{
  __internal::prelude::*,
  pages::layout::{
    site_footer,
    site_header,
  },
};
export_module!(pages::notes);

pub(crate) fn routes() -> Router {
  Router::new()
    .route(ROUTE, get(view))
    .route(ROUTE_NOTES_STYLESHEET, get(notes_stylesheet))
}

pub const ROUTE_NOTES_STYLESHEET: &str = "/styles/notes.css";
pub async fn notes_stylesheet() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
    notes_content::STYLESHEET,
  )
}

pub async fn view(Extension(notes_url): Extension<Option<String>>) -> Response {
  let notes_available = notes_url.is_some();
  let Some(url) = notes_url else {
    return StatusCode::NOT_FOUND.into_response();
  };
  let context = Cx::default();
  let cx = &context;
  let document = layout(
    cx,
    TITLE,
    None,
    ROUTE_NOTES_STYLESHEET,
    "notes-page",
    view! {
        (site_header(cx, notes_available, true))
        <div class="notes-layout">
            <iframe class="notes-frame" src=(url) title=(TITLE)></iframe>
        </div>
        (site_footer(cx, notes_available, true))
    },
  );
  match document.single().await {
    Ok(page) => Html(page.render(cx)).into_response(),
    Err(error) => {
      eprintln!("notes page rendering failed: {error}");
      StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
  }
}
