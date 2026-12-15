use crate::__internal::prelude::*;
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
  let context = Cx::default();
  let cx = &context;
  let document = layout(
    cx,
    TITLE,
    None,
    ROUTE_NOTES_STYLESHEET,
    "notes-page",
    view! {
        <div class="notes-layout">
            <header class="site-header notes-header">
                <a class="brand" href="/" aria-label=(home_content::LABEL)>
                    <picture>
                        <source
                            media="(prefers-color-scheme: dark)"
                            srcset="/images/sot-mark-on-dark.svg"
                        >
                        <img
                            class="brand-mark"
                            src="/images/sot-mark-on-light.svg"
                            alt=""
                        >
                    </picture>
                    <span>(app_content::BRAND)</span>
                </a>
                <a class="header-link" href="/">(home_content::LABEL)</a>
            </header>
            <iframe class="notes-frame" src=(url) title=(TITLE)></iframe>
        </div>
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
