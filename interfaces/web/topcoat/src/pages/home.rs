use crate::__internal::prelude::*;
export_module!(pages::home);

pub const ROUTE_HOME_STYLESHEET: &str = "/styles/home.css";
pub(crate) fn routes() -> Router {
  Router::new()
    .route(ROUTE, get(view))
    .route("/docs", get(docs))
    .route("/presentation", get(presentation))
    .route("/presentation.pdf", get(presentation_pdf))
    .route(ROUTE_HOME_STYLESHEET, get(home_stylesheet))
}

pub(crate) async fn docs() -> impl IntoResponse {
  Html(home_content::DOCS_PAGE)
}

pub(crate) async fn presentation() -> impl IntoResponse {
  Html(home_content::PRESENTATION_PAGE)
}

pub(crate) async fn presentation_pdf() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "application/pdf")],
    home_content::PRESENTATION_PDF,
  )
}

pub async fn home_stylesheet() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
    home_content::STYLESHEET,
  )
}

pub async fn view(Extension(notes_url): Extension<Option<String>>) -> Response {
  render(notes_url, false).await
}

pub(crate) async fn local_view(Extension(notes_url): Extension<Option<String>>) -> Response {
  render(notes_url, true).await
}

async fn render(notes_url: Option<String>, private_session: bool) -> Response {
  let context = Cx::default();
  let cx = &context;
  let document = layout(
    cx,
    TITLE,
    Some(INTRO),
    ROUTE_HOME_STYLESHEET,
    "antialiased",
    view! {
        <header class="site-header">
            <a class="brand" href="/" aria-label=(LABEL)>
                <span class="brand-mark" aria-hidden="true">"✳"</span>
                <span>(BRAND)</span>
            </a>
            <span class="header-note">(HEADER_NOTE)</span>
            <nav aria-label="Site navigation">
                <a class="header-link" href="/docs">"Docs"</a>
                <a class="header-link ml-3" href="/presentation">"Presentation"</a>
            </nav>
        </header>
        <main>
            <section class="hero">
                <div class="hero-copy">
                    <p class="eyebrow">
                        <span class="dot"></span>
                        (EYEBROW)
                    </p>
                    <h1>(HEADLINE)</h1>
                    <p class="intro">(INTRO)</p>
                    <a class="button" href="#idea">(ACTION)</a>
                    if notes_url.is_some() {
                        <a class="button ml-3" href="/notes">(NOTES_LINK)</a>
                    }
                    if private_session {
                        <a class="button ml-3" href=(vault_search_content::ROUTE)>
                            (vault_search_content::TITLE)
                        </a>
                    }
                    <p class="hero-caption">(HERO_CAPTION)</p>
                </div>
                <div class="artwork" aria-hidden="true">
                    <div class="orbit orbit-one"></div>
                    <div class="orbit orbit-two"></div>
                    <div class="paper paper-back"><span>(CONTEXT)</span></div>
                    <div class="paper paper-front">
                        <span class="paper-label">(PAPER_LABEL)</span>
                        <div class="paper-symbol">"✳"</div>
                        <span class="paper-heading">(PAPER_TITLE)</span>
                        <span class="paper-line"></span>
                        <span class="paper-line short"></span>
                        <span class="paper-footer">(PAPER_FOOTER)</span>
                    </div>
                    <span class="art-caption">(ART_CAPTION)</span>
                </div>
            </section>
            <section class="note">
                <span class="note-icon" aria-hidden="true">"✳"</span>
                <div>
                    <h2>(NOTE_TITLE)</h2>
                    <p>(NOTE)</p>
                </div>
                <span class="note-tag">(NOTE_TAG)</span>
            </section>
            <section id="idea" class="idea">
                <div class="section-intro">
                    <p class="eyebrow">(SECTION_LABEL)</p>
                    <h2>(SECTION_TITLE)</h2>
                    <p>(SECTION_BODY)</p>
                </div>
                <div class="principles">
                    for (number, title, description) in PRINCIPLES {
                        <article>
                            <span class="number">(number)</span>
                            <h3>(title)</h3>
                            <p>(description)</p>
                        </article>
                    }
                </div>
            </section>
        </main>
        <footer>
            <div class="footer-brand">
                <span class="brand-mark" aria-hidden="true">"✳"</span>
                <span>(BRAND)</span>
            </div>
            <p class="footer-copy">(FOOTER)</p>
            <span class="status">(STATUS)</span>
        </footer>
    },
  );
  match document.single().await {
    Ok(page) => Html(page.render(cx)).into_response(),
    Err(error) => {
      eprintln!("landing page rendering failed: {error}");
      StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
  }
}
