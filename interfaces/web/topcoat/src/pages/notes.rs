use crate::{
  __internal::prelude::*,
  pages::layout::{
    site_footer,
    site_header_signed_in,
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
  let Some(url) = notes_url else {
    return StatusCode::NOT_FOUND.into_response();
  };
  render_shell(&url, true, None).await
}

/// The site shell around the notes app: header/footer with the app
/// framed between them. `private_session` adds the vault links, which
/// only the local router serves.
pub(crate) async fn render_shell(
  src: &str,
  private_session: bool,
  signed_in: Option<crate::pages::layout::SignedInState>,
) -> Response {
  let context = Cx::default();
  let cx = &context;
  let document = layout(
    cx,
    TITLE,
    None,
    ROUTE_NOTES_STYLESHEET,
    "notes-page",
    view! {
        (site_header_signed_in(cx, true, private_session, signed_in))
        <div class="notes-layout">
            <iframe class="notes-frame" src=(src) title=(TITLE)></iframe>
        </div>
        (site_footer(cx, true, private_session))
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
