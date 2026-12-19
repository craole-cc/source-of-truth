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

pub(crate) async fn docs(Extension(notes_url): Extension<Option<String>>) -> Response {
  document_docs(notes_url.is_some(), false).await
}

pub(crate) async fn local_docs(Extension(notes_url): Extension<Option<String>>) -> Response {
  document_docs(notes_url.is_some(), true).await
}

/// Serves the static docs export with the shared topnav and footer spliced
/// in, plus the shared stylesheet and theme script so the chrome is styled.
/// The export keeps its own header/footer for standalone use; the served
/// route replaces them so `/docs` matches every other local page.
async fn document_docs(notes_available: bool, private_session: bool) -> Response {
  let context = Cx::default();
  let cx = &context;
  let header = match crate::pages::layout::site_header(cx, notes_available, private_session)
    .single()
    .await
  {
    Ok(handle) => handle.render(cx),
    Err(error) => {
      eprintln!("docs page header rendering failed: {error}");
      return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
  };
  let footer = match crate::pages::layout::site_footer(cx, notes_available, private_session)
    .single()
    .await
  {
    Ok(handle) => handle.render(cx),
    Err(error) => {
      eprintln!("docs page footer rendering failed: {error}");
      return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
  };
  splice_docs_chrome(home_content::DOCS_PAGE, &header, &footer).map_or_else(
    || {
      eprintln!("docs export is missing its header or footer markers");
      StatusCode::INTERNAL_SERVER_ERROR.into_response()
    },
    |page| Html(page).into_response(),
  )
}

/// Replaces the export's own header/footer inside `<body>` with the shared
/// chrome and injects the shared stylesheet and theme script before
/// `</head>`. Returns `None` when the export's shape has drifted.
fn splice_docs_chrome(page: &str, header: &str, footer: &str) -> Option<String> {
  let head_end = page.find("</head>")?;
  let body_start = page.find("<body>")? + "<body>".len();
  let body_end = page.find("</body>")?;
  let body = &page[body_start..body_end];
  let export_header_end = body.find("</header>")? + "</header>".len();
  let export_footer_start = body.rfind("<footer>")?;
  if export_footer_start < export_header_end {
    return None;
  }
  let main = &body[export_header_end..export_footer_start];
  Some(format!(
    "{head}<link rel=\"stylesheet\" href=\"{styles}\"><script src=\"{theme}\"></script></head>\
     <body>{header}{main}{footer}{tail}",
    head = &page[..head_end],
    styles = crate::pages::shared::ROUTE_STYLESHEET,
    theme = crate::pages::shared::ROUTE_THEME_SCRIPT,
    tail = &page[body_end..],
  ))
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
              <title>(format!("{} - {TITLE}", configuration::ENV_PREFIX))</title>
              <link rel="icon" type="image/svg+xml" href="/icons/favicon.svg">
              <link rel="stylesheet" href=(crate::pages::shared::ROUTE_STYLESHEET)>
              <link rel="stylesheet" href=(ROUTE_HOME_STYLESHEET)>
              <script src=(crate::pages::shared::ROUTE_THEME_SCRIPT)></script>
          </head>
          <body class="home-page" id="top">
              <a class="skip-link" href="#main-content">
                  (home_content::SKIP_LINK_LABEL)
              </a>
              (crate::pages::layout::site_header(cx, notes_available, private_session))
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
              (crate::pages::layout::site_footer(cx, notes_available, private_session))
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

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
fn home_hero(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="hero">
          <div class="container hero-grid">
              <div class="hero-intro">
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
              </div>
              <div class="crafted-desk" aria-label=(home_content::HERO_DESK_LABEL)>
                  <div class="desk-top-strips">
                      <div class="desk-card">
                          <div class="plain-strip">
                              <span>(home_content::HERO_EDITOR_LABEL)</span>
                              <span class="plain-strip-meta">
                                  (home_content::HERO_EDITOR_META)
                              </span>
                          </div>
                          <div class="desk-mono-body">
                              <div class="desk-code-line">
                                  <span class="desk-code-ln">"14"</span>
                                  <span class="desk-code-comment">
                                      (home_content::HERO_EDITOR_COMMENT)
                                  </span>
                              </div>
                              <div class="desk-code-line">
                                  <span class="desk-code-ln">"15"</span>
                                  <span class="desk-mono-muted">
                                      (home_content::HERO_EDITOR_CODE)
                                  </span>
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
                          <span class="plain-strip-meta">
                              (home_content::HERO_CHAT_META)
                          </span>
                      </div>
                      <div class="chat-hero-body">
                          <div class="chat-hero-user">(home_content::HERO_CHAT_USER)</div>
                          <div class="chat-hero-msg">(home_content::HERO_CHAT_REPLY)</div>
                          <div class="chat-hero-margin">
                              <svg
                                  width="42"
                                  height="24"
                                  viewBox="0 0 36 22"
                                  fill="none"
                                  aria-hidden="true"
                              >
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
                              <span class="margin-note">
                                  (home_content::HERO_CHAT_NOTE)
                              </span>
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
                      download="presentation.pdf"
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
