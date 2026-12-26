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
              <title>(format!("{} - {TITLE}", configuration::APP_SHORT))</title>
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
                  (home_principles_ribbon(cx))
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
      <section id="top" class="survey-grid paper-grain relative overflow-hidden border-b border-ink/10">
          <div
              aria-hidden="true"
              class="pointer-events-none absolute inset-0 bg-[radial-gradient(ellipse_75%_65%_at_22%_36%,rgba(250,247,242,0.97)_0%,rgba(250,247,242,0.82)_55%,rgba(250,247,242,0.35)_100%)]"
          ></div>
          <div class="relative mx-auto max-w-[1320px] px-5 pb-16 pt-10 sm:px-8 sm:pt-14 lg:px-10 lg:pb-24 lg:pt-16">
              <div class="grid grid-cols-1 items-center gap-12 lg:grid-cols-12 lg:gap-10">
                  <div class="lg:col-span-5">
                      <div class="flex flex-wrap items-center gap-2.5">
                          <span class="inline-flex items-center gap-2 rounded-full border border-sot-teal/25 bg-sot-teal/[0.07] px-3 py-1.5 font-mono text-[10.5px] font-medium uppercase tracking-[0.12em] text-sot-teal">
                              <span class="animate-soft-pulse h-1.5 w-1.5 rounded-full bg-sot-teal"></span>
                              (home_content::HERO_BADGE)
                          </span>
                          <span class="font-mono text-[10.5px] uppercase tracking-wider text-muted-ink">
                              (home_content::HERO_BADGE_META)
                          </span>
                      </div>
                      <h1 class="mt-6 font-display text-[clamp(3.25rem,5.55vw,5.45rem)] font-bold leading-[0.98] tracking-[-0.055em] text-ink">
                          (home_content::HERO_TAGLINE)
                      </h1>
                      <p class="mt-4 font-serif text-[clamp(2rem,2.85vw,2.7rem)] italic leading-[1.06] text-sot-amber">
                          <span class="block">(home_content::HERO_SUB_1)</span>
                          <span class="block">(home_content::HERO_SUB_2)</span>
                      </p>
                      <p class="mt-6 max-w-[47ch] text-[16px] leading-[1.7] text-stone-ink sm:text-[17px]">
                          (home_content::HERO_LEAD_A){" "}
                          <strong class="font-semibold text-ink">(home_content::HERO_LEAD_STRONG)</strong>{" "}
                          (home_content::HERO_LEAD_B)
                      </p>
                      <div class="mt-8 flex flex-wrap items-center gap-3">
                          <a
                              href=(home_content::HERO_PRIMARY_LINK)
                              class="group inline-flex items-center gap-2.5 rounded-full bg-deep px-6 py-3.5 font-display text-[15px] font-semibold text-paper shadow-[0_14px_30px_-14px_rgba(23,32,30,0.55)] transition-all hover:-translate-y-0.5 hover:bg-sot-teal"
                          >
                              (home_content::HERO_PRIMARY_ACTION)
                              (icon_arrow_right(cx, "h-4 w-4 transition-transform group-hover:translate-x-1"))
                          </a>
                          <a
                              href=(home_content::HERO_SECONDARY_LINK)
                              class="inline-flex items-center gap-2 rounded-full border border-ink/20 bg-cream/80 px-5 py-3.5 font-display text-[15px] font-semibold text-ink transition-all hover:border-ink/45 hover:bg-paper"
                          >
                              (home_content::HERO_SECONDARY_ACTION)
                          </a>
                      </div>
                      <div class="mt-5 flex max-w-full items-center gap-2 rounded-xl border border-ink/12 bg-paper/95 p-2 pl-3.5 shadow-sm">
                          <code class="min-w-0 flex-1 truncate font-mono text-[10.5px] text-ink" title=(home_content::HERO_CLONE_CMD)>
                              <span class="mr-1.5 text-sot-teal">"$"</span>
                              (home_content::HERO_CLONE_CMD)
                          </code>
                          <button
                              id="hero-copy-btn"
                              type="button"
                              data-copy=(home_content::HERO_CLONE_CMD)
                              title=(home_content::HERO_COPY_LABEL)
                              aria-label=(home_content::HERO_COPY_LABEL)
                              class="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-ink/[0.06] text-ink transition-colors hover:bg-ink hover:text-paper"
                          >
                              <span class="copy-icon">(icon_copy(cx, "h-3.5 w-3.5"))</span>
                              <span class="check-icon" hidden="">(icon_check(cx, "h-3.5 w-3.5"))</span>
                          </button>
                          <span id="hero-copy-live" aria-live="polite" class="sr-only"></span>
                      </div>
                      <div class="mt-7 max-w-[520px] border-t border-ink/10 pt-5">
                          <p class="font-mono text-[10px] uppercase tracking-[0.16em] text-muted-ink">
                              (home_content::HERO_INSPECT_INTRO)
                          </p>
                          <div class="mt-3 flex flex-wrap gap-2">
                              <button
                                  type="button"
                                  data-inspect="working"
                                  class="group inline-flex items-center gap-2 rounded-full border border-sot-teal/30 bg-sot-teal/[0.06] px-3 py-1.5 font-display text-[12px] font-medium text-sot-teal transition-all hover:bg-sot-teal hover:text-white"
                              >
                                  <span class="h-2 w-2 rounded-full bg-current"></span>
                                  (home_content::HERO_INSPECT_WORKING)
                              </button>
                              <button
                                  type="button"
                                  data-inspect="fixture"
                                  class="inline-flex items-center gap-2 rounded-full border border-sot-amber/30 bg-sot-amber/[0.06] px-3 py-1.5 font-display text-[12px] font-medium text-sot-amber transition-all hover:bg-sot-amber hover:text-white"
                              >
                                  <span class="h-2 w-2 rounded-full border border-current bg-current/40"></span>
                                  (home_content::HERO_INSPECT_FIXTURE)
                              </button>
                              <button
                                  type="button"
                                  data-inspect="notshipped"
                                  class="inline-flex items-center gap-2 rounded-full border border-ink/20 bg-paper/80 px-3 py-1.5 font-display text-[12px] font-medium text-ink transition-all hover:bg-ink hover:text-paper"
                              >
                                  <span class="h-2 w-2 rounded-full border border-current"></span>
                                  (home_content::HERO_INSPECT_NEXT)
                              </button>
                          </div>
                      </div>
                  </div>
                  <div class="lg:col-span-7">
                      (hero_instrument(cx))
                      <p class="mt-3 flex flex-col gap-1 px-1 font-mono text-[10px] text-muted-ink sm:flex-row sm:items-center sm:justify-between sm:gap-4">
                          <span>(home_content::HERO_CAPTION)</span>
                          <span class="shrink-0">(home_content::HERO_CAPTION_META)</span>
                      </p>
                  </div>
              </div>
          </div>
      </section>
  })
}

struct ToolSeat {
  name: &'static str,
  role: &'static str,
  aligned_answer: &'static str,
  aligned_tool: &'static str,
  zero_answer: &'static str,
  zero_tag: &'static str,
  scatter_x: f64,
  scatter_y: f64,
  scatter_rot: f64,
  top: u16,
}

const TOOL_SEATS: [ToolSeat; 4] = [
  ToolSeat {
    name: "Codex",
    role: "Local agent",
    aligned_answer: "Postgres, not Mongo — read from notes/.",
    aligned_tool: "bm_search · bm_read",
    zero_answer: "“Which database are we using again?”",
    zero_tag: "new session · no memory",
    scatter_x: -9.0,
    scatter_y: -2.0,
    scatter_rot: -2.0,
    top: 8,
  },
  ToolSeat {
    name: "Pi",
    role: "Local agent",
    aligned_answer: "We ship on Tuesdays. Context confirmed.",
    aligned_tool: "bm_read · committed",
    zero_answer: "Assuming Friday release — nothing told me otherwise.",
    zero_tag: "guessing from scratch",
    scatter_x: 5.0,
    scatter_y: 2.0,
    scatter_rot: 1.6,
    top: 121,
  },
  ToolSeat {
    name: "Hermes",
    role: "Local agent",
    aligned_answer: "Same decision as Codex: Tuesday + Postgres.",
    aligned_tool: "read-only snapshot",
    zero_answer: "Drafting a Mongo migration plan…",
    zero_tag: "wrong assumption",
    scatter_x: -5.0,
    scatter_y: -2.0,
    scatter_rot: -1.3,
    top: 234,
  },
  ToolSeat {
    name: "VS Code",
    role: "Copilot Agent chat",
    aligned_answer: "Picked up where we left off: Tuesday releases.",
    aligned_tool: "isolated synthetic read",
    zero_answer: "Paste release.ts into chat to explain it again.",
    zero_tag: "manual context copy",
    scatter_x: 8.0,
    scatter_y: 2.0,
    scatter_rot: 2.2,
    top: 347,
  },
];

fn hero_instrument(cx: &Cx) -> Child<'_> {
  let ticks: Vec<(String, String, String, String, bool)> = (0..36)
    .map(|i| {
      let angle = (i as f64 * 10.0 * std::f64::consts::PI) / 180.0;
      let inner = if i % 9 == 0 { 154.0 } else { 163.0 };
      let fmt = |v: f64| format!("{v:.1}");
      (
        fmt(195.0 + inner * angle.sin()),
        fmt(195.0 - inner * angle.cos()),
        fmt(195.0 + 172.0 * angle.sin()),
        fmt(195.0 - 172.0 * angle.cos()),
        i % 9 == 0,
      )
    })
    .collect();
  Child::new(view! {
      <div
          id="hero-instrument"
          data-mode="sot"
          class="dark-surface relative overflow-hidden rounded-[26px] bg-deep text-paper shadow-[0_44px_90px_-38px_rgba(23,32,30,0.58)] ring-1 ring-ink/20"
      >
          <div class="flex flex-wrap items-center justify-between gap-3 border-b border-paper/10 px-4 py-3.5 sm:px-6">
              <div class="flex items-center gap-2.5">
                  <span class="flex h-6 w-6 items-center justify-center rounded-full border border-sot-north/30 font-mono text-[10px] text-sot-north">
                      "§"
                  </span>
                  <div>
                      <p class="font-mono text-[10px] uppercase tracking-[0.16em] text-paper/55">
                          (home_content::HERO_FIELD_LABEL)
                      </p>
                      <p class="font-display text-[13px] font-medium text-paper">
                          (home_content::HERO_FIELD_TITLE)
                      </p>
                  </div>
              </div>
              <div
                  role="group"
                  aria-label=(home_content::HERO_MODE_GROUP_LABEL)
                  class="flex items-center rounded-full border border-paper/12 bg-paper/[0.06] p-1"
              >
                  <button
                      type="button"
                      data-hero-mode-btn="zero"
                      aria-pressed="false"
                      class="hero-mode-btn-zero rounded-full px-3 py-1.5 font-display text-[12px] font-medium text-paper/70 transition-colors hover:text-paper"
                  >
                      (home_content::HERO_MODE_ZERO)
                  </button>
                  <button
                      type="button"
                      data-hero-mode-btn="sot"
                      aria-pressed="true"
                      class="hero-mode-btn-sot rounded-full px-3 py-1.5 font-display text-[12px] font-medium text-paper/70 transition-colors hover:text-paper"
                  >
                      (home_content::HERO_MODE_SOT)
                  </button>
              </div>
          </div>
          <div class="hidden lg:block">
              <div id="hero-stage" class="survey-grid-dark relative h-[462px] w-full select-none overflow-hidden">
                  <div aria-hidden="true" class="pointer-events-none absolute -left-16 top-1/2 -translate-y-1/2">
                      <svg width="390" height="390" viewBox="0 0 390 390" class="overflow-visible">
                          <circle cx="195" cy="195" r="172" fill="none" stroke="#67e8f9" stroke-opacity="0.14" stroke-width="1" stroke-dasharray="3 6"></circle>
                          <circle cx="195" cy="195" r="134" fill="none" stroke="#f7f5f0" stroke-opacity="0.1" stroke-width="1"></circle>
                          for tick in &ticks {
                              <line
                                  x1=(tick.0.as_str())
                                  y1=(tick.1.as_str())
                                  x2=(tick.2.as_str())
                                  y2=(tick.3.as_str())
                                  stroke=(if tick.4 { "#67e8f9" } else { "#f7f5f0" })
                                  stroke-opacity=(if tick.4 { "0.4" } else { "0.16" })
                                  stroke-width=(if tick.4 { "1.5" } else { "1" })
                              ></line>
                          }
                          <g class="needle-g needle-transition" style="transform-origin:195px 195px">
                              <polygon points="195,52 208,195 182,195" fill="#67e8f9" fill-opacity="0.42"></polygon>
                              <polygon points="195,312 182,195 208,195" fill="#f7f5f0" fill-opacity="0.14"></polygon>
                          </g>
                      </svg>
                  </div>
                  <svg id="hero-sightlines" aria-hidden="true" class="sightlines pointer-events-none absolute inset-0 h-full w-full transition-opacity duration-500">
                      for _seat in &TOOL_SEATS {
                          <g>
                              <path class="sightline-glow" fill="none" stroke="#67e8f9" stroke-opacity="0.24" stroke-width="5" stroke-linecap="round"></path>
                              <path class="sightline-flow animate-flow" fill="none" stroke="#67e8f9" stroke-opacity="0.85" stroke-width="1.4" stroke-dasharray="5 7"></path>
                              <circle class="sightline-dot" r="3" fill="#67e8f9"></circle>
                          </g>
                      }
                  </svg>
                  <div id="hero-source-slot" class="absolute left-[3%] top-1/2 z-20 w-[33%] -translate-y-1/2">
                      (hero_source_card(cx, false))
                  </div>
                  for (index, seat) in TOOL_SEATS.iter().enumerate() {
                      <div
                          class="satellite-card hero-seat absolute left-[48%] right-[3%] z-10 h-[96px] rounded-xl border border-sot-north/25 bg-[#1c2b28] px-3.5 py-2.5"
                          style=(format!("top:{}px; --scx:{}%; --scy:{}px; --scr:{}deg", seat.top, seat.scatter_x, seat.scatter_y, seat.scatter_rot))
                      >
                          (hero_tool_inner(cx, seat, index))
                      </div>
                  }
              </div>
          </div>
          <div class="survey-grid-dark space-y-3 p-4 sm:p-5 lg:hidden">
              (hero_source_card(cx, true))
              <div class="flex items-center justify-center gap-2 py-1 font-mono text-[9.5px] uppercase tracking-[0.14em] text-paper/50">
                  <span class="sot-only h-px w-8 bg-sot-north/60"></span>
                  <span class="zero-only h-px w-8 bg-paper/15"></span>
                  <span class="sot-only">(home_content::HERO_MOBILE_SOT)</span>
                  <span class="zero-only">(home_content::HERO_MOBILE_ZERO)</span>
                  <span class="sot-only h-px w-8 bg-sot-north/60"></span>
                  <span class="zero-only h-px w-8 bg-paper/15"></span>
              </div>
              <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                  for (index, seat) in TOOL_SEATS.iter().enumerate() {
                      <div class="rounded-xl border border-sot-north/25 bg-[#1c2b28] p-3 transition-colors duration-500">
                          (hero_tool_inner(cx, seat, index))
                      </div>
                  }
              </div>
          </div>
          <div class="flex flex-wrap items-center justify-between gap-3 border-t border-paper/10 bg-[#111917] px-4 py-3.5 sm:px-6">
              <div class="min-w-0 font-mono text-[10.5px] leading-relaxed text-paper/65">
                  <span class="sot-only flex flex-wrap items-center gap-x-2 gap-y-1">
                      <span class="text-sot-north">(home_content::HERO_FOOT_BROKER)</span>
                      <span class="text-paper/40">"→"</span>
                      <span class="text-paper/85">(home_content::HERO_FOOT_PATH)</span>
                      <span class="hidden rounded bg-paper/10 px-1.5 py-0.5 text-[9.5px] text-paper/70 sm:inline">(home_content::HERO_FOOT_WRITES)</span>
                  </span>
                  <span class="zero-only text-sot-gold/85">(home_content::HERO_FOOT_ZERO)</span>
              </div>
              <div class="flex items-center gap-3">
                  <button
                      type="button"
                      data-hero-flip=""
                      class="inline-flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-paper/70 transition-colors hover:text-sot-north"
                  >
                      (icon_rotate_ccw(cx, "h-3 w-3"))
                      (home_content::HERO_FLIP_LABEL)
                  </button>
              </div>
          </div>
      </div>
  })
}

fn hero_source_card(cx: &Cx, compact: bool) -> Child<'_> {
  let height_class = if compact { "w-full" } else { "h-[312px] w-full" };
  let quote_size = if compact {
    "font-size:20px"
  } else {
    "font-size:clamp(14px, 1.28vw, 20px)"
  };
  Child::new(view! {
      <div>
          <div class="sot-only relative z-20 flex flex-col justify-between rounded-2xl bg-cream p-4 text-ink shadow-[0_24px_48px_-18px_rgba(0,0,0,0.5)] ring-1 ring-cream transition-all duration-500" style=(height_class)>
              <div>
                  <div class="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5">
                      <span class="inline-flex items-center gap-1.5 whitespace-nowrap font-mono text-[10px] font-medium uppercase tracking-wider text-sot-teal">
                          (icon_file_text(cx, "h-3.5 w-3.5 shrink-0"))
                          (home_content::HERO_SOURCE_FILE)
                      </span>
                      <span class="rounded border border-sot-teal/25 bg-sot-teal/8 px-1.5 py-0.5 font-mono text-[9px] text-sot-teal">
                          (home_content::HERO_SOURCE_BADGE)
                      </span>
                  </div>
                  <p class="mt-3 font-display font-semibold leading-[1.22] tracking-tight text-ink" style=(quote_size)>
                      (format!("“{}”", home_content::HERO_EXAMPLE))
                  </p>
                  <div class="mt-3 space-y-1 rounded-lg bg-ink/[0.04] px-2.5 py-2 font-mono text-[10px] leading-relaxed text-stone-ink">
                      <div>(home_content::HERO_SOURCE_META_1)</div>
                      <div>(home_content::HERO_SOURCE_META_2)</div>
                  </div>
              </div>
              <div class="mt-3 pt-2">
                  <div class="flex items-center gap-1.5 font-mono text-[10px] font-medium text-sot-teal">
                      (icon_git_branch(cx, "h-3.5 w-3.5"))
                      (home_content::HERO_SOURCE_COMMITTED)
                  </div>
                  if !compact {
                      <div class="mt-1 break-all font-mono text-[9px] leading-snug text-muted-ink">
                          (home_content::HERO_SOURCE_PATH)
                      </div>
                  }
              </div>
          </div>
          <div class="zero-only relative z-20 flex flex-col justify-between rounded-2xl border border-dashed border-sot-gold/30 bg-[#1b2825] p-4 text-paper/90 shadow-xl transition-all duration-500" style=(height_class)>
              <div>
                  <div class="flex items-center justify-between gap-2">
                      <span class="font-mono text-[10px] uppercase tracking-widest text-sot-gold">
                          (home_content::HERO_ZERO_LABEL)
                      </span>
                      <span class="font-mono text-[10px] text-paper/40">(home_content::HERO_ZERO_COMMITS)</span>
                  </div>
                  <p class="mt-4 font-serif text-[30px] italic leading-[1.05] text-paper">
                      (home_content::HERO_ZERO_QUOTE)
                  </p>
                  <p class="mt-3 text-[12.5px] leading-relaxed text-paper/65">
                      (home_content::HERO_ZERO_BODY)
                  </p>
              </div>
              <div class="mt-4 border-t border-paper/10 pt-3 font-mono text-[10px] text-paper/50">
                  (home_content::HERO_ZERO_FOOT)
              </div>
          </div>
      </div>
  })
}

fn hero_tool_inner<'a>(cx: &'a Cx, seat: &'static ToolSeat, index: usize) -> Child<'a> {
  Child::new(view! {
      <div class="flex h-full flex-col justify-between">
          <div>
              <div class="flex items-center justify-between gap-2">
                  <div class="flex items-center gap-2">
                      <span class="sot-only h-2 w-2 shrink-0 rounded-full bg-sot-north"></span>
                      <span class="zero-only h-2 w-2 shrink-0 rounded-full bg-sot-gold/80"></span>
                      <span class="font-display text-[13.5px] font-semibold tracking-tight text-paper">
                          (seat.name)
                      </span>
                      <span class="hidden font-mono text-[9.5px] text-paper/45 sm:inline">
                          (seat.role)
                      </span>
                  </div>
                  <span class="sot-only shrink-0 text-sot-north/80" aria-label=(home_content::HERO_READONLY_LABEL)>
                      (icon_lock(cx, "h-3 w-3"))
                  </span>
                  <span class="zero-only shrink-0 font-mono text-[8.5px] uppercase tracking-wider text-sot-gold/80">
                      (home_content::HERO_ISOLATED_LABEL)
                  </span>
              </div>
              <p class="mt-1.5 text-[11.5px] leading-snug sm:text-[12px]">
                  <span class="sot-only text-paper/90">(seat.aligned_answer)</span>
                  <span class="zero-only text-sot-gold">(seat.zero_answer)</span>
              </p>
          </div>
          <div class="mt-1 flex items-center justify-between font-mono text-[9px] text-paper/55">
              <span class="sot-only">(seat.aligned_tool)</span>
              <span class="zero-only">(seat.zero_tag)</span>
              <span class="hidden xl:inline">(format!("0{}", index + 1))</span>
          </div>
      </div>
  })
}

fn home_principles_ribbon(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <div aria-label=(home_content::RIBBON_LABEL) class="marquee-wrap relative overflow-hidden border-b border-ink/10 bg-paper py-3.5">
          <div class="marquee-track items-center">
              for half in 0..2 {
                  (ribbon_half(cx, half == 1))
              }
          </div>
      </div>
  })
}

fn ribbon_half<'a>(cx: &'a Cx, hidden: bool) -> Child<'a> {
  if hidden {
    Child::new(view! {
        <div aria-hidden="true" class="flex shrink-0 items-center">
            for _repeat in 0..3 {
                for principle in home_content::HOME_PRINCIPLES {
                    <span class="flex items-center font-display text-[12px] font-semibold uppercase tracking-[0.16em] text-ink/80">
                        <span class="px-6">(principle)</span>
                        <span class="text-[10px] text-sot-teal" aria-hidden="true">"▲"</span>
                    </span>
                }
            }
        </div>
    })
  } else {
    Child::new(view! {
        <div class="flex shrink-0 items-center">
            for _repeat in 0..3 {
                for principle in home_content::HOME_PRINCIPLES {
                    <span class="flex items-center font-display text-[12px] font-semibold uppercase tracking-[0.16em] text-ink/80">
                        <span class="px-6">(principle)</span>
                        <span class="text-[10px] text-sot-teal" aria-hidden="true">"▲"</span>
                    </span>
                }
            }
        </div>
    })
  }
}

fn icon_arrow_right<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M5 12h14"></path>
          <path d="m12 5 7 7-7 7"></path>
      </svg>
  })
}

fn icon_check<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M20 6 9 17l-5-5"></path>
      </svg>
  })
}

fn icon_copy<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <rect x="9" y="9" width="13" height="13" rx="2"></rect>
          <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path>
      </svg>
  })
}

fn icon_file_text<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"></path>
          <path d="M14 2v4a2 2 0 0 0 2 2h4"></path>
          <path d="M9 15h6"></path>
          <path d="M9 11h6"></path>
      </svg>
  })
}

fn icon_git_branch<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <circle cx="6" cy="18" r="3"></circle>
          <circle cx="6" cy="6" r="3"></circle>
          <circle cx="18" cy="6" r="3"></circle>
          <path d="M6 9v6"></path>
          <path d="M18 9a9 9 0 0 1-9 9"></path>
      </svg>
  })
}

fn icon_lock<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <rect x="4" y="11" width="16" height="10" rx="2"></rect>
          <path d="M8 11V7a4 4 0 0 1 8 0v4"></path>
      </svg>
  })
}

fn icon_rotate_ccw<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"></path>
          <path d="M3 3v5h5"></path>
      </svg>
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
