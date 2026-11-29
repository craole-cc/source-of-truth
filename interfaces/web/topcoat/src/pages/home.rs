use crate::prelude::*;

fn notes_url() -> Option<String> {
  std::env::var("SOT_NOTES_URL").ok().filter(|url| !url.is_empty())
}

pub async fn landing() -> Response {
  let notes_url = notes_url();
  let context = Cx::default();
  let cx = &context;
  let document = view! {
    <!DOCTYPE html>
    <html lang="en">
        <head>
            <meta charset="utf-8">
            <meta name="viewport" content="width=device-width, initial-scale=1">
            <meta name="description" content=(content::INTRO)>
            <title>(content::TITLE)</title>
            <link rel="stylesheet" href="/styles/tailwind.css">
            <link rel="stylesheet" href="/styles/landing.css">
        </head>
        <body class="antialiased">
            <header class="site-header">
                <a class="brand" href="/" aria-label=(content::HOME_LABEL)>
                    <span class="brand-mark" aria-hidden="true">"✳"</span>
                    <span>(content::BRAND)</span>
                </a>
                <span class="header-note">(content::HEADER_NOTE)</span>
                <a class="header-link" href="#idea">(content::NAV_LABEL)</a>
            </header>
            <main>
                <section class="hero">
                    <div class="hero-copy">
                        <p class="eyebrow">
                            <span class="dot"></span>
                            (content::EYEBROW)
                        </p>
                        <h1>(content::HEADLINE)</h1>
                        <p class="intro">(content::INTRO)</p>
                        <a class="button" href="#idea">(content::ACTION)</a>
                        if notes_url.is_some() {
                            <a class="button ml-3" href="/notes">
                                (content::NOTES_LINK)
                            </a>
                        }
                        <p class="hero-caption">(content::HERO_CAPTION)</p>
                    </div>
                    <div class="artwork" aria-hidden="true">
                        <div class="orbit orbit-one"></div>
                        <div class="orbit orbit-two"></div>
                        <div class="paper paper-back">
                            <span>(content::CONTEXT)</span>
                        </div>
                        <div class="paper paper-front">
                            <span class="paper-label">(content::PAPER_LABEL)</span>
                            <div class="paper-symbol">"✳"</div>
                            <span class="paper-heading">(content::PAPER_TITLE)</span>
                            <span class="paper-line"></span>
                            <span class="paper-line short"></span>
                            <span class="paper-footer">(content::PAPER_FOOTER)</span>
                        </div>
                        <span class="art-caption">(content::ART_CAPTION)</span>
                    </div>
                </section>
                <section class="note">
                    <span class="note-icon" aria-hidden="true">"✳"</span>
                    <div>
                        <h2>(content::NOTE_TITLE)</h2>
                        <p>(content::NOTE)</p>
                    </div>
                    <span class="note-tag">(content::NOTE_TAG)</span>
                </section>
                <section id="idea" class="idea">
                    <div class="section-intro">
                        <p class="eyebrow">(content::SECTION_LABEL)</p>
                        <h2>(content::SECTION_TITLE)</h2>
                        <p>(content::SECTION_BODY)</p>
                    </div>
                    <div class="principles">
                        for (number, title, description) in content::PRINCIPLES {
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
                    <span>(content::BRAND)</span>
                </div>
                <p class="footer-copy">(content::FOOTER)</p>
                <span class="status">(content::STATUS)</span>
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

pub async fn notes() -> Response {
  let Some(url) = notes_url() else {
    return StatusCode::NOT_FOUND.into_response();
  };
  let context = Cx::default();
  let cx = &context;
  let document = view! {
    <!DOCTYPE html>
    <html lang="en">
        <head>
            <meta charset="utf-8">
            <meta name="viewport" content="width=device-width, initial-scale=1">
            <title>(content::NOTES_TITLE)</title>
            <link rel="stylesheet" href="/styles/tailwind.css">
            <link rel="stylesheet" href="/styles/landing.css">
        </head>
        <body class="antialiased">
            <div class="flex h-screen flex-col">
                <header class="site-header shrink-0">
                    <a class="brand" href="/" aria-label=(content::HOME_LABEL)>
                        <span class="brand-mark" aria-hidden="true">"✳"</span>
                        <span>(content::BRAND)</span>
                    </a>
                    <a class="header-link" href="/">(content::NOTES_BACK)</a>
                </header>
                <iframe
                    class="min-h-0 w-full flex-1 border-0"
                    src=(url)
                    title=(content::NOTES_TITLE)
                ></iframe>
            </div>
        </body>
    </html>
};
  match document.single().await {
    Ok(page) => Html(page.render(cx)).into_response(),
    Err(error) => {
      eprintln!("notes page rendering failed: {error}");
      StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
  }
}
