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
            <nav class="site-nav" aria-label="Site navigation">
                for (url, label) in home_content::HOME_NAV { <a href=(url)>(label)</a> }
            </nav>
        </header>
        <main>
            <section class="hero">
                <div class="hero-copy">
                    <p class="eyebrow">(home_content::HOME_EYEBROW)</p>
                    <h1>(home_content::HOME_HEADLINE)</h1>
                    <p class="hero-lead">(home_content::HOME_INTRO)</p>
                    <div class="hero-actions">
                        <a class="button" href="/docs">"Explore the docs"</a>
                        <a class="button-secondary" href="#how-it-works">"See how it works"</a>
                        if notes_url.is_some() {
                            <a class="button-secondary" href="/notes">(NOTES_LINK)</a>
                        }
                        if private_session {
                            <a class="button-secondary private-action" href=(vault_search_content::ROUTE)>(vault_search_content::TITLE)</a>
                        }
                    </div>
                </div>
                <aside class="hero-aside" aria-label="Source of Truth architecture">
                    <p class="eyebrow">(home_content::HOME_ARCHITECTURE_LABEL)</p>
                    <div class="architecture">
                        for (title, description) in home_content::HOME_ARCHITECTURE {
                            <div class="flow-step"><strong>(title)</strong><span>(description)</span></div>
                        }
                    </div>
                    <p>(home_content::HOME_ARCHITECTURE_NOTE)</p>
                </aside>
            </section>
            <section class="page-section" id="why-source-of-truth">
                <div class="section-heading"><p class="eyebrow">(home_content::HOME_SECTIONS[0].0)</p><h2>(home_content::HOME_SECTIONS[0].1)</h2><p>(home_content::HOME_SECTIONS[0].2)</p></div>
                <div class="feature-grid">
                    for (number, title, description) in home_content::HOME_FEATURES {
                        <article class="feature"><span class="eyebrow">(number)</span><h3>(title)</h3><p>(description)</p></article>
                    }
                </div>
            </section>
            <section class="page-section" id="how-it-works">
                <div class="section-heading"><p class="eyebrow">(home_content::HOME_SECTIONS[1].0)</p><h2>(home_content::HOME_SECTIONS[1].1)</h2><p>(home_content::HOME_SECTIONS[1].2)</p></div>
                <div class="workflow">
                    for (number, title, description) in home_content::HOME_STEPS {
                        <article class="workflow-item"><span class="eyebrow">(number)</span><div><h3>(title)</h3><p>(description)</p></div></article>
                    }
                </div>
                <div class="boundary"><h3>"Access is a deliberate choice."</h3><p>(home_content::HOME_BOUNDARY)</p></div>
            </section>
            <section class="page-section" id="resources">
                <div class="section-heading"><p class="eyebrow">(home_content::HOME_SECTIONS[2].0)</p><h2>(home_content::HOME_SECTIONS[2].1)</h2><p>(home_content::HOME_STATUS)</p></div>
                <div class="resource-grid">
                    for (url, label, title, description, action) in home_content::HOME_RESOURCES {
                        <a class="resource" href=(url)><span class="eyebrow">(label)</span><h3>(title)</h3><p>(description)</p><span>(action)</span></a>
                    }
                </div>
            </section>
        </main>
        <footer class="site-footer"><a class="brand" href="/">(BRAND)</a><p>"Knowledge that stays useful."</p><a href="https://github.com/craole-cc/source-of-truth">"View the repository ↗"</a></footer>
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
