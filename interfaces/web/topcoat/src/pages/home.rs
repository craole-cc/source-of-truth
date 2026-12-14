use crate::__internal::prelude::*;
export_module!(pages::home);

pub const ROUTE_HOME_STYLESHEET: &str = "/styles/home.css";
pub const ROUTE_HOME_NAV_SCRIPT: &str = "/scripts/home-nav.js";
pub const ROUTE_FONT_FRAUNCES_NORMAL: &str = "/fonts/fraunces-normal.woff2";
pub const ROUTE_FONT_FRAUNCES_ITALIC: &str = "/fonts/fraunces-italic.woff2";
pub const ROUTE_FONT_INTER_NORMAL: &str = "/fonts/inter-normal.woff2";
pub const ROUTE_FONT_PLUS_JAKARTA_NORMAL: &str = "/fonts/plus-jakarta-sans-normal.woff2";
pub const ROUTE_FONT_LILEX_NORMAL: &str = "/fonts/lilex-normal.woff2";
pub const ROUTE_FONT_SPACE_GROTESK: &str = "/fonts/space-grotesk-normal.woff2";
pub const ROUTE_FONT_INSTRUMENT_SERIF: &str = "/fonts/instrument-serif-italic.woff2";

pub(crate) fn routes() -> Router {
  Router::new()
    .route(ROUTE, get(view))
    .route("/docs", get(docs))
    .route("/presentation", get(presentation))
    .route("/presentation.pdf", get(presentation_pdf))
    .route(ROUTE_HOME_STYLESHEET, get(home_stylesheet))
    .route(ROUTE_HOME_NAV_SCRIPT, get(home_nav_script))
    .merge(font_routes())
}

pub(crate) fn font_routes() -> Router {
  Router::new()
    .route(ROUTE_FONT_FRAUNCES_NORMAL, get(font_fraunces_normal))
    .route(ROUTE_FONT_FRAUNCES_ITALIC, get(font_fraunces_italic))
    .route(ROUTE_FONT_INTER_NORMAL, get(font_inter_normal))
    .route(ROUTE_FONT_PLUS_JAKARTA_NORMAL, get(font_plus_jakarta_normal))
    .route(ROUTE_FONT_LILEX_NORMAL, get(font_lilex_normal))
    .route(ROUTE_FONT_SPACE_GROTESK, get(font_space_grotesk))
    .route(ROUTE_FONT_INSTRUMENT_SERIF, get(font_instrument_serif))
}

fn font_response(bytes: &'static [u8]) -> Response {
  ([(header::CONTENT_TYPE, "font/woff2")], bytes).into_response()
}

async fn font_fraunces_normal() -> Response {
  font_response(home_content::HOME_FONTS[0].1)
}

async fn font_fraunces_italic() -> Response {
  font_response(home_content::HOME_FONTS[1].1)
}

async fn font_inter_normal() -> Response {
  font_response(home_content::HOME_FONTS[2].1)
}

async fn font_plus_jakarta_normal() -> Response {
  font_response(home_content::HOME_FONTS[3].1)
}

async fn font_lilex_normal() -> Response {
  font_response(home_content::HOME_FONTS[4].1)
}

async fn font_space_grotesk() -> Response {
  font_response(home_content::HOME_FONTS[5].1)
}

async fn font_instrument_serif() -> Response {
  font_response(home_content::HOME_FONTS[6].1)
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

pub async fn home_nav_script() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
    home_content::NAV_SCRIPT,
  )
}

pub async fn view(Extension(notes_url): Extension<Option<String>>) -> Response {
  render(notes_url.is_some(), false).await
}

pub(crate) async fn local_view(Extension(notes_url): Extension<Option<String>>) -> Response {
  render(notes_url.is_some(), true).await
}

async fn render(notes_available: bool, private_session: bool) -> Response {
  let context = Cx::default();
  let cx = &context;
  let document = view! {
      <!DOCTYPE html>
      <html lang="en">
          <head>
              <meta charset="utf-8">
              <meta name="viewport" content="width=device-width, initial-scale=1">
              <meta name="description" content=(home_content::HERO_COPY)>
              <title>(format!("SOT - {TITLE}"))</title>
              <link rel="icon" type="image/svg+xml" href="/icons/favicon.svg">
              <link rel="stylesheet" href=(ROUTE_HOME_STYLESHEET)>
              <script src=(crate::pages::shared::ROUTE_THEME_SCRIPT)></script>
          </head>
          <body class="home-page" id="top">
              <a class="skip-link" href="#main-content">
                  (home_content::SKIP_LINK_LABEL)
              </a>
              (home_header(cx, notes_available, private_session))
              <main id="main-content">
                  (home_hero(cx))
                  (home_old_way_section(cx))
                  (home_rooms_section(cx))
                  (home_specimen_section(cx))
                  (home_route_section(cx))
                  (home_knowledge_section(cx))
                  (home_connect_section(cx, private_session))
                  (home_proposal_section(cx))
                  (home_tools_section(cx))
                  (home_status_section(cx))
                  (home_closing_section(cx))
              </main>
              (home_footer(cx))
              <script src=(ROUTE_HOME_NAV_SCRIPT) defer=""></script>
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

fn home_header(cx: &Cx, notes_available: bool, private_session: bool) -> Child<'_> {
  Child::new(view! {
      <header class="topbar">
          <div class="topbar-inner">
              <a class="brand" href="#top" aria-label=(home_content::BRAND)>
                  <picture>
                      <source
                          media="(prefers-color-scheme: dark)"
                          srcset="/images/sot-lockup-horizontal-on-dark.svg"
                      >
                      <img
                          src="/images/sot-lockup-horizontal-on-light.svg"
                          alt=(home_content::BRAND)
                      >
                  </picture>
              </a>
              (topbar_nav(cx, notes_available, private_session, false))
              <button
                  class="menu-btn"
                  id="menuOpenBtn"
                  type="button"
                  aria-expanded="false"
                  aria-controls="mobileDrawer"
                  aria-label=(home_content::NAV_LABEL_OPEN)
              >
                  <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
                      <path
                          d="M3.5 5.5H16.5M3.5 10H16.5M3.5 14.5H16.5"
                          stroke="currentColor"
                          stroke-width="1.7"
                          stroke-linecap="round"
                      ></path>
                  </svg>
              </button>
          </div>
          (topbar_nav(cx, notes_available, private_session, true))
      </header>
  })
}

fn topbar_nav(cx: &Cx, notes_available: bool, private_session: bool, mobile: bool) -> Child<'_> {
  let class = if mobile { "mobile-drawer" } else { "nav-cluster" };
  let id = if mobile { "mobileDrawer" } else { "desktopNav" };
  let label = if mobile {
    home_content::DRAWER_NAV_LABEL
  } else {
    home_content::DESKTOP_NAV_LABEL
  };
  Child::new(view! {
      <nav class=(class) id=(id) aria-label=(label)>
        <span class="drawer-links">
          if private_session {
              <a
                  class="nav-item"
                  href=(vault_search_content::ROUTE)
                  aria-label=(home_content::TOPBAR_SEARCH_LABEL)
              >
                  <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
                      <circle
                          cx="9"
                          cy="9"
                          r="5.5"
                          stroke="currentColor"
                          stroke-width="1.7"
                      ></circle>
                      <path
                          d="M13.2 13.2L17 17"
                          stroke="currentColor"
                          stroke-width="1.7"
                          stroke-linecap="round"
                      ></path>
                  </svg>
                  <span>(home_content::TOPBAR_SEARCH_LABEL)</span>
              </a>
          }
          if notes_available {
              <a
                  class="nav-item"
                  href="/notes"
                  aria-label=(home_content::TOPBAR_MEMORY_LABEL)
              >
                  <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
                      <path
                          d="M10 4.2C8.4 2.8 5.6 3.2 4.8 5.1C3.3 5.5 2.5 7 2.9 8.6C2.3 9.7 2.5 11.2 3.5 12C3.3 13.7 4.6 15.3 6.3 15.5C7.1 16.4 8.6 16.6 10 15.8V4.2Z"
                          stroke="currentColor"
                          stroke-width="1.6"
                          stroke-linejoin="round"
                      ></path>
                      <path
                          d="M10 4.2C11.6 2.8 14.4 3.2 15.2 5.1C16.7 5.5 17.5 7 17.1 8.6C17.7 9.7 17.5 11.2 16.5 12C16.7 13.7 15.4 15.3 13.7 15.5C12.9 16.4 11.4 16.6 10 15.8"
                          stroke="currentColor"
                          stroke-width="1.6"
                          stroke-linejoin="round"
                      ></path>
                      <path
                          d="M6.8 7.5C7.5 7.5 8.1 8 8.1 8.7M13.2 7.5C12.5 7.5 11.9 8 11.9 8.7M6.3 11.5C7.1 11.5 7.7 11 8 10.4M13.7 11.5C12.9 11.5 12.3 11 12 10.4"
                          stroke="currentColor"
                          stroke-width="1.5"
                          stroke-linecap="round"
                      ></path>
                  </svg>
                  <span>(home_content::TOPBAR_MEMORY_LABEL)</span>
              </a>
          }
          <a class="nav-item" href="/docs" aria-label=(home_content::TOPBAR_DOCS_LABEL)>
              <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
                  <path
                      d="M3.5 4.5C3.5 3.95 3.95 3.5 4.5 3.5H8.5C9.33 3.5 10 4.17 10 5V16.5C10 15.67 9.33 15 8.5 15H4.5C3.95 15 3.5 14.55 3.5 14V4.5Z"
                      stroke="currentColor"
                      stroke-width="1.6"
                      stroke-linejoin="round"
                  ></path>
                  <path
                      d="M16.5 4.5C16.5 3.95 16.05 3.5 15.5 3.5H11.5C10.67 3.5 10 4.17 10 5V16.5C10 15.67 10.67 15 11.5 15H15.5C16.05 15 16.5 14.55 16.5 14V4.5Z"
                      stroke="currentColor"
                      stroke-width="1.6"
                      stroke-linejoin="round"
                  ></path>
              </svg>
              <span>(home_content::TOPBAR_DOCS_LABEL)</span>
          </a>
        </span>
        <span class="nav-utilities">(topbar_actions(cx, mobile))</span>
      </nav>
  })
}

fn topbar_actions(cx: &Cx, mobile: bool) -> Child<'_> {
  Child::new(view! {
      <span class="nav-divider" aria-hidden="true"></span>
      <a
          class="icon-btn"
          href=(home_content::REPOSITORY_URL)
          aria-label=(home_content::TOPBAR_GITHUB_LABEL)
          title=(home_content::TOPBAR_GITHUB_LABEL)
      >
          <svg viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
              <path
                  fill-rule="evenodd"
                  clip-rule="evenodd"
                  d="M10 1.8C5.47 1.8 1.8 5.47 1.8 10C1.8 13.62 4.15 16.7 7.41 17.78C7.82 17.85 7.97 17.6 7.97 17.39C7.97 17.2 7.96 16.69 7.96 16.02C5.68 16.51 5.2 14.92 5.2 14.92C4.83 13.97 4.29 13.72 4.29 13.72C3.55 13.21 4.35 13.22 4.35 13.22C5.17 13.28 5.6 14.06 5.6 14.06C6.33 15.31 7.51 14.95 7.99 14.74C8.06 14.21 8.28 13.85 8.51 13.65C6.69 13.44 4.78 12.74 4.78 9.6C4.78 8.7 5.1 7.97 5.63 7.4C5.54 7.19 5.26 6.36 5.71 5.23C5.71 5.23 6.4 5.01 7.96 6.07C8.62 5.89 9.31 5.8 10 5.8C10.69 5.8 11.38 5.89 12.04 6.07C13.6 5.01 14.29 5.23 14.29 5.23C14.74 6.36 14.46 7.19 14.37 7.4C14.9 7.97 15.22 8.7 15.22 9.6C15.22 12.75 13.3 13.44 11.48 13.64C11.77 13.89 12.03 14.39 12.03 15.16C12.03 16.26 12.02 17.14 12.02 17.39C12.02 17.61 12.17 17.86 12.59 17.78C15.85 16.69 18.2 13.62 18.2 10C18.2 5.47 14.53 1.8 10 1.8Z"
              ></path>
          </svg>
      </a>
      (theme_toggle(cx, mobile))
      <button
          class="avatar-btn"
          type="button"
          aria-label=(home_content::TOPBAR_ACCOUNT_LABEL)
          title=(home_content::TOPBAR_ACCOUNT_LABEL)
      >
          <span class="avatar-ring">
              <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
                  <circle
                      cx="10"
                      cy="7.2"
                      r="3.1"
                      stroke="currentColor"
                      stroke-width="1.6"
                  ></circle>
                  <path
                      d="M4.2 16.4C4.9 13.6 7.2 12.2 10 12.2C12.8 12.2 15.1 13.6 15.8 16.4"
                      stroke="currentColor"
                      stroke-width="1.6"
                      stroke-linecap="round"
                  ></path>
              </svg>
          </span>
      </button>
  })
}

fn theme_toggle(cx: &Cx, mobile: bool) -> Child<'_> {
  let id = if mobile {
    "mobileThemeToggleBtn"
  } else {
    "themeToggleBtn"
  };
  Child::new(view! {
      <button
          class="icon-btn theme-toggle"
          id=(id)
          type="button"
          data-label-dark=(theme_content::SWITCH_TO_DARK_LABEL)
          data-label-light=(theme_content::SWITCH_TO_LIGHT_LABEL)
          aria-label=(theme_content::SWITCH_TO_DARK_LABEL)
          title=(theme_content::SWITCH_TO_DARK_LABEL)
      >
          <svg class="theme-icon-moon" viewBox="0 0 20 20" fill="none" aria-hidden="true">
              <path
                  d="M16.2 12.6A6.5 6.5 0 0 1 7.4 3.8a6.5 6.5 0 1 0 8.8 8.8Z"
                  stroke="currentColor"
                  stroke-width="1.6"
                  stroke-linejoin="round"
              ></path>
          </svg>
          <svg class="theme-icon-sun" viewBox="0 0 20 20" fill="none" aria-hidden="true">
              <circle cx="10" cy="10" r="4" stroke="currentColor" stroke-width="1.6"></circle>
              <path
                  d="M10 2.6V4.4M10 15.6V17.4M2.6 10H4.4M15.6 10H17.4M4.8 4.8L6.1 6.1M13.9 13.9L15.2 15.2M15.2 4.8L13.9 6.1M6.1 13.9L4.8 15.2"
                  stroke="currentColor"
                  stroke-width="1.6"
                  stroke-linecap="round"
              ></path>
          </svg>
      </button>
  })
}

fn home_hero(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="hero">
          <div class="container hero-grid">
              <div class="hero-copy">
                  <h1 class="display-xl">(home_content::HERO_TAGLINE)</h1>
                  <p class="lead">(home_content::HERO_COPY)</p>
              </div>
              <div class="hero-actions">
                  <a class="btn btn-primary" href=(home_content::HERO_PRIMARY_LINK)>
                      (home_content::HERO_PRIMARY_ACTION)
                  </a>
                  <a class="quiet-link" href=(home_content::HERO_SECONDARY_LINK)>
                      (home_content::HERO_SECONDARY_ACTION)
                  </a>
              </div>
              <p class="hero-tools">(home_content::HERO_TOOLS)</p>
              <div class="crafted-desk" aria-label=(home_content::HERO_DESK_LABEL)>
                  <div class="desk-top-strips">
                      <div class="desk-card">
                          <div class="plain-strip">
                              <span>(home_content::HERO_EDITOR_LABEL)</span>
                              <span class="plain-strip-meta">(home_content::HERO_EDITOR_META)</span>
                          </div>
                          <div class="desk-mono-body">
                              <div class="desk-code-line">
                                  <span class="desk-code-ln">"14"</span>
                                  <span class="desk-code-comment">(home_content::HERO_EDITOR_COMMENT)</span>
                              </div>
                              <div class="desk-code-line">
                                  <span class="desk-code-ln">"15"</span>
                                  <span class="desk-mono-muted">(home_content::HERO_EDITOR_CODE)</span>
                              </div>
                          </div>
                      </div>
                      <div class="desk-card desk-card--dark">
                          <div class="plain-strip">
                              <span>(home_content::HERO_AGENT_LABEL)</span>
                          </div>
                          <div class="desk-mono-body">
                              <div>
                                  <span class="desk-prompt-caret">">"</span>
                                  (home_content::HERO_AGENT_ECHO)
                              </div>
                          </div>
                      </div>
                  </div>
                  <div class="desk-card chat-hero-card">
                      <div class="plain-strip">
                          <span>(home_content::HERO_CHAT_LABEL)</span>
                          <span class="plain-strip-meta">(home_content::HERO_CHAT_META)</span>
                      </div>
                      <div class="chat-hero-body">
                          <div class="chat-hero-user">(home_content::HERO_CHAT_USER)</div>
                          <div class="chat-hero-msg">(home_content::HERO_CHAT_REPLY)</div>
                          <div class="chat-hero-margin">
                              <svg width="42" height="24" viewBox="0 0 36 22" fill="none" aria-hidden="true">
                                  <path
                                      d="M32 18C22 18 14 14 8 4"
                                      stroke="currentColor"
                                      stroke-width="1.6"
                                      stroke-linecap="round"
                                  ></path>
                                  <path
                                      d="M5 10L8 4L14 7"
                                      stroke="currentColor"
                                      stroke-width="1.6"
                                      stroke-linecap="round"
                                      stroke-linejoin="round"
                                  ></path>
                              </svg>
                              <span class="margin-note">(home_content::HERO_CHAT_NOTE)</span>
                          </div>
                      </div>
                  </div>
                  <div class="index-card-lower-left">
                      <div class="index-card-top">
                          <span class="card-pin" aria-hidden="true"></span>
                          <span class="ink-stamp">(home_content::HERO_CARD_LABEL)</span>
                      </div>
                      <p class="index-card-text">(home_content::HERO_EXAMPLE)</p>
                  </div>
              </div>
          </div>
      </section>
  })
}

fn home_old_way_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="editorial-split band-cream" id="old-way">
          <aside class="ledger-margin">
              <span class="anchor-alias" id="model"></span>
              <span class="ledger-num">"§ 02"</span>
              <p class="ledger-note">(home_content::OLD_WAY_NOTE)</p>
          </aside>
          <div class="editorial-copy">
              <p class="eyebrow">(home_content::SECTION_OLD_WAY_EYEBROW)</p>
              <h2 class="display-editorial">(home_content::OLD_WAY_TITLE)</h2>
              <p>(home_content::SECTION_OLD_WAY_COPY)</p>
              <p class="semantic-example">
                  (home_content::OLD_WAY_EXAMPLE_LABEL)
                  (home_content::HERO_EXAMPLE)
              </p>
              <div class="punishment-lines" aria-hidden="true">
                  for line in home_content::HOME_REPEAT_LINES {
                      <p class="punishment-line">(line)</p>
                  }
              </div>
              <p class="tally-marks" aria-hidden="true">(home_content::OLD_WAY_TALLY)</p>
              <p class="tally-caption" aria-hidden="true">
                  (home_content::OLD_WAY_TALLY_CAPTION)
              </p>
          </div>
      </section>
  })
}

fn home_rooms_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="editorial-split editorial-split--reversed band-sand" id="rooms">
          <aside class="ledger-margin">
              <span class="anchor-alias" id="example"></span>
              <span class="anchor-alias" id="privacy"></span>
              <span class="ledger-num">"§ 03"</span>
              <p class="ledger-note">(home_content::ROOMS_NOTE)</p>
          </aside>
          <div class="editorial-copy">
              <p class="eyebrow">(home_content::SECTION_ROOMS_EYEBROW)</p>
              <h2 class="display-editorial">(home_content::ROOMS_TITLE)</h2>
              <p>(home_content::SECTION_ROOMS_COPY)</p>
              <p class="section-caption">(home_content::ROOMS_SECTION_LABEL)</p>
              <div class="redaction-doc" aria-label=(home_content::ROOMS_FINE_PRINT)>
                  for (label, example, note, stamp) in home_content::HOME_ROOMS_COLUMNS {
                      <div class="redaction-col">
                          <div class="redaction-col-head">
                              <span class="redaction-viewer">(label)</span>
                              if stamp == "ask-first" {
                                  <span class="ink-stamp" data-status="ask-first">
                                      (home_content::STAMP_ASK_FIRST)
                                  </span>
                              } else {
                                  <span class="ink-stamp">(label)</span>
                              }
                          </div>
                          <p class="redaction-line">(example)</p>
                          <p>(note)</p>
                      </div>
                  }
              </div>
              <p class="fine-print">(home_content::ROOMS_FINE_PRINT)</p>
          </div>
      </section>
  })
}

fn home_specimen_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="editorial-split band-sage" id="note-close">
          <aside class="ledger-margin">
              <span class="anchor-alias" id="specimen"></span>
              <span class="ledger-num">"§ 04"</span>
              <p class="ledger-note">(home_content::SPECIMEN_NOTE)</p>
          </aside>
          <div class="editorial-copy">
              <p class="eyebrow">(home_content::SECTION_SPECIMEN_EYEBROW)</p>
              <h2 class="display-editorial">(home_content::SPECIMEN_TITLE)</h2>
              <p>(home_content::SECTION_SPECIMEN_COPY)</p>
              <div class="specimen-plate">
                  <article class="specimen-card">
                      <span class="ink-stamp">(home_content::STAMP_SYNTHETIC)</span>
                      <p class="specimen-card-quote">(home_content::HERO_EXAMPLE)</p>
                  </article>
                  <dl class="specimen-annotations">
                      for (key, value) in home_content::SPECIMEN_ROWS {
                          <div class="specimen-row">
                              <dt class="specimen-key">(key)</dt>
                              <dd class="specimen-val">(value)</dd>
                          </div>
                      }
                  </dl>
              </div>
              <details class="hood-drawer">
                  <summary class="hood-tab">(home_content::HOOD_LABEL)</summary>
                  <div class="hood-body">
                      <pre class="cmd-code">(home_content::SPECIMEN_EXAMPLE)</pre>
                      <p>(home_content::SPECIMEN_HOOD)</p>
                      <a class="hood-docs-link" href="/docs">
                          (home_content::HOOD_DOCS_LINK)
                      </a>
                  </div>
              </details>
          </div>
      </section>
  })
}

fn home_route_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section
          class="editorial-split editorial-split--reversed band-cream"
          id="note-to-tool"
      >
          <aside class="ledger-margin">
              <span class="anchor-alias" id="architecture"></span>
              <span class="anchor-alias" id="workflow"></span>
              <span class="ledger-num">"§ 05"</span>
              <p class="ledger-note">(home_content::ROUTE_NOTE)</p>
          </aside>
          <div class="editorial-copy">
              <p class="eyebrow">(home_content::SECTION_ROUTE_EYEBROW)</p>
              <h2 class="display-editorial">(home_content::ROUTE_TITLE)</h2>
              <p>(home_content::SECTION_ROUTE_COPY)</p>
              <ol class="route-ledger" aria-label=(home_content::ROUTE_STATIONS_LABEL)>
                  for (num, title, note, strength) in home_content::HOME_ROUTE_STATIONS {
                      <li data-strength=(strength)>
                          <span class="route-num">(num)</span>
                          <span class="route-label">(title)</span>
                          <span class="route-note">(note)</span>
                      </li>
                  }
              </ol>
              <details class="hood-drawer">
                  <summary class="hood-tab">(home_content::HOOD_LABEL)</summary>
                  <div class="hood-body">
                      <p>(home_content::ROUTE_HOOD)</p>
                      <p>(home_content::ROUTE_HOOD_BROKER)</p>
                      <a class="hood-docs-link" href="/docs">
                          (home_content::HOOD_DOCS_LINK)
                      </a>
                  </div>
              </details>
          </div>
      </section>
  })
}

fn home_knowledge_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="editorial-split band-sand" id="what-tools-learn">
          <aside class="ledger-margin">
              <span class="anchor-alias" id="knowledge"></span>
              <span class="ledger-num">"§ 06"</span>
              <p class="ledger-note">(home_content::KNOWING_NOTE)</p>
          </aside>
          <div class="editorial-copy">
              <p class="eyebrow">(home_content::SECTION_KNOWING_EYEBROW)</p>
              <h2 class="display-editorial">(home_content::KNOWING_TITLE)</h2>
              <p>(home_content::SECTION_KNOWING_COPY)</p>
              <div
                  class="catalogue-fan"
                  role="group"
                  aria-label=(home_content::KNOWING_CATALOGUE_LABEL)
              >
                  for (title, subtitle, detail, number) in home_content::HOME_KNOWING {
                      <article class="catalogue-drawer">
                          <div class="catalogue-tab">
                              <span>(title)</span>
                              <span>(number)</span>
                          </div>
                          <div class="catalogue-body">
                              <strong>(subtitle)</strong>
                              <span>(detail)</span>
                          </div>
                      </article>
                  }
              </div>
              <details class="hood-drawer">
                  <summary class="hood-tab">(home_content::HOOD_LABEL)</summary>
                  <div class="hood-body">
                      <p>(home_content::KNOWING_HOOD)</p>
                      <a class="hood-docs-link" href="/docs">
                          (home_content::HOOD_DOCS_LINK)
                      </a>
                  </div>
              </details>
          </div>
      </section>
  })
}

fn home_connect_section(cx: &Cx, private_session: bool) -> Child<'_> {
  Child::new(view! {
      <section class="editorial-split editorial-split--reversed band-sage" id="connect">
          <aside class="ledger-margin">
              <span class="anchor-alias" id="broker"></span>
              <span class="ledger-num">"§ 07"</span>
              <p class="ledger-note">(home_content::CONNECT_NOTE)</p>
          </aside>
          <div class="editorial-copy">
              <p class="eyebrow">(home_content::SECTION_CONNECT_EYEBROW)</p>
              <h2 class="display-editorial">(home_content::CONNECT_TITLE)</h2>
              <p>(home_content::SECTION_CONNECT_COPY)</p>
              <div class="connect-panel">
                  <div class="connect-panel-title">
                      <span>(home_content::CONNECT_PANEL_EYEBROW)</span>
                      <span class="ink-stamp">(home_content::STAMP_READ_ONLY)</span>
                  </div>
                  <div class="connect-clients">
                      for (client, status) in home_content::HOME_CONNECT_CLIENTS {
                          <div class="connect-client-row">
                              <span>(client)</span>
                              <span class="client-status">(status)</span>
                          </div>
                      }
                  </div>
                  <div class="connect-body">
                      <p>(home_content::CONNECT_PANEL_NOTE)</p>
                      if private_session {
                          <a class="quiet-link" href=(vault_search_content::ROUTE)>
                              (home_content::CONNECT_PANEL_LINK)
                          </a>
                      }
                  </div>
              </div>
              <p class="scope-note">(home_content::CONNECT_SCOPE)</p>
              <details class="hood-drawer">
                  <summary class="hood-tab">(home_content::HOOD_LABEL)</summary>
                  <div class="hood-body">
                      <p>(home_content::CONNECT_HOOD)</p>
                      <a class="hood-docs-link" href="/docs">
                          (home_content::HOOD_DOCS_LINK)
                      </a>
                  </div>
              </details>
          </div>
      </section>
  })
}

fn home_proposal_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="editorial-split band-cream" id="propose">
          <aside class="ledger-margin">
              <span class="anchor-alias" id="proposals"></span>
              <span class="ledger-num">"§ 08"</span>
              <p class="ledger-note">(home_content::PROPOSAL_NOTE)</p>
          </aside>
          <div class="editorial-copy">
              <p class="eyebrow">(home_content::SECTION_PROPOSAL_EYEBROW)</p>
              <h2 class="display-editorial">(home_content::PROPOSAL_TITLE)</h2>
              <p>(home_content::SECTION_PROPOSAL_COPY)</p>
              <article class="proposal-slip">
                  <span class="ink-stamp" data-status="next">
                      (home_content::STAMP_NEXT)
                  </span>
                  <p class="proposal-source">(home_content::PROPOSAL_SLIP_SOURCE)</p>
                  <h3>(home_content::PROPOSAL_SLIP_LABEL)</h3>
                  <pre class="proposal-diff">(home_content::PROPOSAL_SLIP_DIFF)</pre>
                  <div class="proposal-actions">
                      for action in home_content::PROPOSAL_ACTIONS {
                          <button type="button" disabled=(true)>(action)</button>
                      }
                  </div>
                  <p>(home_content::PROPOSAL_SLIP_STATIC)</p>
              </article>
              <details class="hood-drawer">
                  <summary class="hood-tab">(home_content::HOOD_LABEL)</summary>
                  <div class="hood-body">
                      <p>(home_content::PROPOSAL_HOOD)</p>
                      <a class="hood-docs-link" href="/docs">
                          (home_content::HOOD_DOCS_LINK)
                      </a>
                  </div>
              </details>
          </div>
      </section>
  })
}

fn home_tools_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="editorial-split editorial-split--reversed band-sand" id="tools">
          <aside class="ledger-margin">
              <span class="ledger-num">"§ 09"</span>
              <p class="ledger-note">(home_content::TOOLS_NOTE)</p>
          </aside>
          <div class="editorial-copy">
              <p class="eyebrow">(home_content::SECTION_TOOLS_EYEBROW)</p>
              <h2 class="display-editorial">(home_content::TOOLS_TITLE)</h2>
              <p>(home_content::SECTION_TOOLS_COPY)</p>
              <p class="section-caption">(home_content::TOOLS_TABLE_LABEL)</p>
              <dl class="toc-list">
                  for (label, value) in home_content::HOME_TOOL_ROWS {
                      <div class="toc-row">
                          <dt>(label)</dt>
                          <dd>(value)</dd>
                      </div>
                  }
              </dl>
              <p class="section-invite">(home_content::TOOLS_INVITE)</p>
              <p class="fine-print">(home_content::TOOLS_FINE_PRINT)</p>
          </div>
      </section>
  })
}

fn home_status_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="editorial-split band-cream" id="status">
          <aside class="ledger-margin">
              <span class="ledger-num">"§ 10"</span>
              <p class="ledger-note">(home_content::STATUS_NOTE)</p>
          </aside>
          <div class="editorial-copy">
              <p class="eyebrow">(home_content::SECTION_STATUS_EYEBROW)</p>
              <h2 class="display-editorial">(home_content::STATUS_TITLE)</h2>
              <p>(home_content::SECTION_STATUS_COPY)</p>
              <div class="ledger-sheet">
                  <div class="ledger-heading">
                      <strong>(home_content::LEDGER_TITLE)</strong>
                      <span>(home_content::LEDGER_DATE)</span>
                  </div>
                  <div class="ledger-group-title">(home_content::LEDGER_GROUP)</div>
                  for (item, status, state) in home_content::HOME_LEDGER_ROWS {
                      <div class="ledger-row">
                          <span>(item)</span>
                          <span class="ink-stamp" data-status=(state)>(status)</span>
                      </div>
                  }
              </div>
              <p class="fine-print">(home_content::STATUS_FINE_PRINT)</p>
          </div>
      </section>
  })
}

fn home_closing_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="closing-editorial band-deep" id="resources">
          <div class="closing-copy">
              <span class="anchor-alias" id="closing"></span>
              <p class="eyebrow">(home_content::CLOSING_EYEBROW)</p>
              <h2 class="display-editorial">(home_content::CLOSING_HEADLINE)</h2>
              <p>(home_content::SECTION_CLOSING_COPY)</p>
              <div class="closing-commands">
                  for (command, label) in home_content::HOME_COPY_COMMANDS {
                      <div class="cmd-line-row">
                          <code class="cmd-code">(command)</code>
                          <button
                              type="button"
                              class="cmd-copy-btn"
                              data-copy=(command)
                              aria-label=(label)
                          >
                              (home_content::COPY_BUTTON_LABEL)
                          </button>
                      </div>
                  }
              </div>
              <p class="fine-print">(home_content::CLOSING_FINE_PRINT)</p>
              <div class="hero-actions">
                  <a class="btn btn-primary" href="/docs">
                      (home_content::CLOSING_ACTIONS[0].1)
                  </a>
                  <a
                      class="btn btn-secondary"
                      href="/presentation.pdf"
                      download="source-of-truth.pdf"
                  >
                      (home_content::CLOSING_ACTIONS[1].1)
                  </a>
                  <a class="quiet-link" href=(home_content::LICENSE_URL)>
                      (home_content::LICENSE_NAME)
                  </a>
              </div>
          </div>
      </section>
  })
}

fn home_footer(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <footer class="site-footer">
          <div class="container">
              <a class="brand-link" href="#top">
                  <img class="brand-mark" src="/images/sot-mark-on-dark.svg" alt="">
                  <span>(home_content::BRAND)</span>
              </a>
              <p>(home_content::FOOTER_TAGLINE)</p>
              <nav class="footer-links" aria-label=(home_content::FOOTER_NAV_LABEL)>
                  for (url, label) in home_content::FOOTER_LINKS {
                      <a href=(url)>(label)</a>
                  }
              </nav>
          </div>
      </footer>
  })
}
