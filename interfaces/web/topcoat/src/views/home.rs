pub use crate::_prelude::home_content::*;
use crate::_prelude::{
  app_content::BRAND,
  *,
};

pub async fn page(Extension(notes_url): Extension<Option<String>>) -> Response {
  let context = Cx::default();
  let cx = &context;
  let document = view! {
      <!DOCTYPE html>
      <html lang="en">
          <head>
              <meta charset="utf-8">
              <meta name="viewport" content="width=device-width, initial-scale=1">
              <meta name="description" content=(INTRO)>
              <title>(TITLE)</title>
              <link rel="stylesheet" href="/styles/tailwind.css">
              <link rel="stylesheet" href="/styles/landing.css">
          </head>
          <body class="antialiased">
              <header class="site-header">
                  <a class="brand" href="/" aria-label=(LABEL)>
                      <span class="brand-mark" aria-hidden="true">"✳"</span>
                      <span>(BRAND)</span>
                  </a>
                  <span class="header-note">(HEADER_NOTE)</span>
                  <a class="header-link" href="#idea">(NAV_LABEL)</a>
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
          </body>
      </html>
  };
  match document.single().await {
    Ok(page) => Html(page.render(cx)).into_response(),
    Err(error) => {
      eprintln!("landing page rendering failed: {error}");
      StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
  }
}
