use axum::{
  Router,
  http::{StatusCode, header},
  response::{Html, IntoResponse, Response},
  routing::get,
};
use sot_web_shared as content;
use topcoat::{
  context::Cx,
  view::{ViewExt, view},
};

async fn landing() -> Response {
  let context = Cx::default();
  let cx = &context;
  let document = view! {
    <!DOCTYPE html>
    <html lang="en"><head>
      <meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
      <meta name="description" content=(content::INTRO)>
      <title>(content::TITLE)</title><link rel="stylesheet" href="/styles/landing.css">
    </head><body>
      <header class="site-header"><a class="brand" href="/" aria-label=(content::HOME_LABEL)><span class="brand-mark" aria-hidden="true">"✳"</span><span>(content::BRAND)</span></a><span class="header-note">(content::HEADER_NOTE)</span><a class="header-link" href="#idea">(content::NAV_LABEL)</a></header>
      <main>
        <section class="hero"><div class="hero-copy"><p class="eyebrow"><span class="dot"></span>(content::EYEBROW)</p><h1>(content::HEADLINE)</h1><p class="intro">(content::INTRO)</p><a class="button" href="#idea">(content::ACTION)</a><p class="hero-caption">(content::HERO_CAPTION)</p></div>
          <div class="artwork" aria-hidden="true"><div class="orbit orbit-one"></div><div class="orbit orbit-two"></div><div class="paper paper-back"><span>(content::CONTEXT)</span></div><div class="paper paper-front"><span class="paper-label">(content::PAPER_LABEL)</span><div class="paper-symbol">"✳"</div><span class="paper-heading">(content::PAPER_TITLE)</span><span class="paper-line"></span><span class="paper-line short"></span><span class="paper-footer">(content::PAPER_FOOTER)</span></div><span class="art-caption">(content::ART_CAPTION)</span></div>
        </section>
        <section class="note"><span class="note-icon" aria-hidden="true">"✳"</span><div><h2>(content::NOTE_TITLE)</h2><p>(content::NOTE)</p></div><span class="note-tag">(content::NOTE_TAG)</span></section>
        <section id="idea" class="idea"><div class="section-intro"><p class="eyebrow">(content::SECTION_LABEL)</p><h2>(content::SECTION_TITLE)</h2><p>(content::SECTION_BODY)</p></div><div class="principles">
          for (number, title, description) in content::PRINCIPLES { <article><span class="number">(number)</span><h3>(title)</h3><p>(description)</p></article> }
        </div></section>
      </main>
      <footer><div class="footer-brand"><span class="brand-mark" aria-hidden="true">"✳"</span><span>(content::BRAND)</span></div><p>(content::FOOTER)</p><span class="status">(content::STATUS)</span></footer>
    </body></html>
  };
  match document.single().await {
    Ok(page) => Html(page.render(cx)).into_response(),
    Err(error) => {
      eprintln!("landing page rendering failed: {error}");
      StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
  }
}

async fn stylesheet() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
    content::STYLESHEET,
  )
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
  let port: u16 = std::env::var("PORT")
    .unwrap_or_else(|_| "4261".into())
    .parse()?;
  let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
  println!("Source of Truth listening on http://127.0.0.1:{port}");
  axum::serve(
    listener,
    Router::new()
      .route("/", get(landing))
      .route("/styles/landing.css", get(stylesheet)),
  )
  .await?;
  Ok(())
}
