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
pub const INSTALL_SCRIPT: &str = include_str!("../../../../../build/install.sh");
pub const INSTALL_POWERSHELL: &str = include_str!("../../../../../build/install.ps1");
const CREATE_VAULT_KEYS: [&str; 8] = [
  "name",
  "path",
  "source",
  "seed",
  "url",
  "owner",
  "namespace",
  "repository",
];

pub(crate) fn routes() -> Router {
  Router::new()
    .route(ROUTE, get(view))
    .route("/docs", get(docs))
    .route("/create-your-vault", get(create_your_vault))
    .route("/install.sh", get(install_script))
    .route("/install.ps1", get(install_powershell))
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

pub(crate) async fn docs(Extension(notes_url): Extension<Option<String>>, request: Request) -> Response {
  let signed_in = crate::pages::layout::signed_in_from(request.extensions());
  document_docs(notes_url.is_some(), false, signed_in).await
}

pub(crate) async fn local_docs(Extension(notes_url): Extension<Option<String>>) -> Response {
  document_docs(notes_url.is_some(), true, None).await
}

pub(crate) async fn create_your_vault(
  Extension(notes_url): Extension<Option<String>>,
  axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
  request: Request,
) -> Response {
  let signed_in = crate::pages::layout::signed_in_from(request.extensions());
  render_create_your_vault(notes_url.is_some(), false, signed_in, params).await
}

pub(crate) async fn local_create_your_vault(Extension(notes_url): Extension<Option<String>>) -> Response {
  render_create_your_vault(notes_url.is_some(), true, None, std::collections::HashMap::new()).await
}

pub(crate) async fn install_script() -> Response {
  ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], INSTALL_SCRIPT).into_response()
}

pub(crate) async fn install_powershell() -> Response {
  (
    [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
    INSTALL_POWERSHELL,
  )
    .into_response()
}

/// The front door for new vaults: this deployment is a showcase, so the
/// page sends people to the local app, whose loopback wizard creates the
/// vault on their own machine.
async fn render_create_your_vault(
  notes_available: bool,
  private_session: bool,
  signed_in: Option<crate::pages::layout::SignedInState>,
  params: std::collections::HashMap<String, String>,
) -> Response {
  let has_choices = CREATE_VAULT_KEYS
    .iter()
    .any(|key| params.get(*key).is_some_and(|value| !value.trim().is_empty()));
  let deep_link = has_choices.then(|| format!("sourceoftruth://create-vault?{}", encode_create_vault_params(&params)));
  let install_command = has_choices.then(|| {
    format!(
      "curl -fsSL https://sot.craole.cc/install.sh | sh -s --{}",
      shell_create_vault_args(&params)
    )
  });
  let install_command_text = install_command.as_deref().unwrap_or_default().to_owned();
  let powershell_command = has_choices.then(|| {
    format!(
      "irm https://sot.craole.cc/install.ps1 -OutFile \"$env:TEMP\\{slug}-install.ps1\"; & \"$env:TEMP\\{slug}-install.ps1\"{args}",
      slug = configuration::APP_SLUG,
      args = powershell_create_vault_args(&params)
    )
  });
  let powershell_command_text = powershell_command.as_deref().unwrap_or_default().to_owned();
  let context = Cx::default();
  let cx = &context;
  let command = home_content::CREATE_VAULT_COMMAND.to_owned();
  let document = layout(
    cx,
    home_content::CREATE_VAULT_TITLE,
    Some(home_content::CREATE_VAULT_LEAD),
    ROUTE_HOME_STYLESHEET,
    "home-page",
    view! {
        (crate::pages::layout::site_header_signed_in(cx, notes_available, private_session, signed_in))
        <main id="main-content" class="mx-auto max-w-3xl px-5 py-14 sm:px-8">
            <h1 class="font-display text-4xl font-medium">(home_content::CREATE_VAULT_TITLE)</h1>
            <p class="mt-4 text-base leading-relaxed">(home_content::CREATE_VAULT_LEAD)</p>
            <h2 class="mt-10 font-display text-2xl font-medium">(home_content::CREATE_VAULT_FORM_TITLE)</h2>
            (create_vault_wiring(cx, &params, deep_link.as_deref(), &install_command_text, &powershell_command_text))
            <h2 class="mt-10 font-display text-2xl font-medium">(home_content::CREATE_VAULT_STEP_1_TITLE)</h2>
            <p class="mt-2 leading-relaxed">(home_content::CREATE_VAULT_STEP_1_BODY)</p>
            <pre class="mt-4 overflow-x-auto rounded-xl bg-ink p-4 font-mono text-sm text-paper">(command.as_str())</pre>
            <p class="mt-2 font-mono text-[11px]">(home_content::CREATE_VAULT_COMMAND_HINT)</p>
            <h2 class="mt-10 font-display text-2xl font-medium">(home_content::CREATE_VAULT_STEP_2_TITLE)</h2>
            <p class="mt-2 leading-relaxed">(home_content::CREATE_VAULT_STEP_2_BODY)</p>
            <h2 class="mt-10 font-display text-2xl font-medium">(home_content::CREATE_VAULT_STEP_3_TITLE)</h2>
            <p class="mt-2 leading-relaxed">(home_content::CREATE_VAULT_STEP_3_BODY)</p>
            <p class="mt-8">
                <a href="/" class="font-medium underline">(home_content::TOPBAR_MEMORY_LABEL)</a>
                <span>" · "</span>
                <a href="/docs" class="font-medium underline">(home_content::TOPBAR_DOCS_LABEL)</a>
            </p>
        </main>
        (crate::pages::layout::site_footer(cx, notes_available, private_session))
    },
  );
  match document.single().await {
    Ok(page) => Html(page.render(cx)).into_response(),
    Err(error) => {
      eprintln!("create-your-vault page rendering failed: {error}");
      StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
  }
}

/// The wiring panel and choice form: when the visitor already picked
/// settings and submitted, the deep link and installer command carrying
/// those choices are offered above the (repopulated) form.
fn create_vault_wiring<'a>(
  cx: &'a Cx,
  params: &'a std::collections::HashMap<String, String>,
  deep_link: Option<&'a str>,
  install_command_text: &'a str,
  powershell_command_text: &'a str,
) -> Child<'a> {
  let field = |key: &str| params.get(key).map_or("", String::as_str);
  let source_value = field("source");
  let seed_value = field("seed");
  Child::new(view! {
        if let Some(deep_link) = deep_link {
            <p class="mt-4">
                <a
                    href=(deep_link)
                    class="inline-flex items-center gap-2 rounded-full bg-ink px-4 py-2 font-display text-sm font-medium text-paper"
                >
                    (home_content::CREATE_VAULT_OPEN_APP)
                </a>
            </p>
            <pre class="mt-4 overflow-x-auto rounded-xl bg-ink p-4 font-mono text-sm text-paper">(install_command_text)</pre>
            <pre class="mt-2 overflow-x-auto rounded-xl bg-ink p-4 font-mono text-sm text-paper">(powershell_command_text)</pre>
            <p class="mt-2 font-mono text-[11px]">(home_content::CREATE_VAULT_INSTALL_NOTE)</p>
        }
        <form class="mt-4 space-y-3" method="get" action="/create-your-vault">
            <div>
                <label for="cv-name" class="block text-sm font-medium">"Vault name"</label>
                <input id="cv-name" name="name" class="mt-1 w-full rounded-lg border border-ink/20 bg-transparent px-3 py-2" autocomplete="off" value=(field("name"))>
            </div>
            <div>
                <label for="cv-path" class="block text-sm font-medium">"Local folder (optional)"</label>
                <input id="cv-path" name="path" class="mt-1 w-full rounded-lg border border-ink/20 bg-transparent px-3 py-2" autocomplete="off" placeholder="/home/you/knowledge — or a Google Drive synced folder" value=(field("path"))>
            </div>
            <div>
                <label for="cv-source" class="block text-sm font-medium">"Destination"</label>
                <select id="cv-source" name="source" class="mt-1 w-full rounded-lg border border-ink/20 bg-transparent px-3 py-2">
                    <option value="local" selected=(source_value == "local")>"Local Git repository only"</option>
                    <option value="drive" selected=(source_value == "drive")>"Google Drive synced folder"</option>
                    <option value="github" selected=(source_value == "github")>"Private GitHub repository"</option>
                    <option value="gitlab" selected=(source_value == "gitlab")>"Private GitLab repository"</option>
                    <option value="clone" selected=(source_value == "clone")>"Clone an existing repository"</option>
                </select>
            </div>
            <div>
                <label for="cv-seed" class="block text-sm font-medium">"Seed starter rules, skills, and help docs?"</label>
                <select id="cv-seed" name="seed" class="mt-1 w-full rounded-lg border border-ink/20 bg-transparent px-3 py-2">
                    <option value="auto" selected=(seed_value == "auto" || seed_value.is_empty())>"Recommended default"</option>
                    <option value="yes" selected=(seed_value == "yes")>"Yes"</option>
                    <option value="no" selected=(seed_value == "no")>"No"</option>
                </select>
            </div>
            <div>
                <label for="cv-url" class="block text-sm font-medium">"Clone URL (clone only)"</label>
                <input id="cv-url" name="url" class="mt-1 w-full rounded-lg border border-ink/20 bg-transparent px-3 py-2" autocomplete="off" value=(field("url"))>
                <label for="cv-owner" class="mt-3 block text-sm font-medium">"GitHub owner (GitHub only)"</label>
                <input id="cv-owner" name="owner" class="mt-1 w-full rounded-lg border border-ink/20 bg-transparent px-3 py-2" autocomplete="off" value=(field("owner"))>
                <label for="cv-namespace" class="mt-3 block text-sm font-medium">"GitLab namespace (GitLab only)"</label>
                <input id="cv-namespace" name="namespace" class="mt-1 w-full rounded-lg border border-ink/20 bg-transparent px-3 py-2" autocomplete="off" value=(field("namespace"))>
                <label for="cv-repository" class="mt-3 block text-sm font-medium">"Repository name (GitHub/GitLab only)"</label>
                <input id="cv-repository" name="repository" class="mt-1 w-full rounded-lg border border-ink/20 bg-transparent px-3 py-2" autocomplete="off" value=(field("repository"))>
            </div>
            <button
                type="submit"
                class="inline-flex items-center gap-2 rounded-full bg-ink px-4 py-2 font-display text-sm font-medium text-paper"
            >
                (home_content::CREATE_VAULT_FORM_SUBMIT)
            </button>
        </form>
  })
}

/// Serves the static docs export with the shared topnav and footer spliced
/// in, plus the shared stylesheet and theme script so the chrome is styled.
/// The export keeps its own header/footer for standalone use; the served
/// route replaces them so `/docs` matches every other local page.
async fn document_docs(
  notes_available: bool,
  private_session: bool,
  signed_in: Option<crate::pages::layout::SignedInState>,
) -> Response {
  let context = Cx::default();
  let cx = &context;
  let header = match crate::pages::layout::site_header_signed_in(cx, notes_available, private_session, signed_in)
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

pub async fn view(Extension(notes_url): Extension<Option<String>>, request: Request) -> Response {
  let signed_in = crate::pages::layout::signed_in_from(request.extensions());
  render(notes_url.is_some(), false, signed_in).await
}

pub(crate) async fn local_view(Extension(notes_url): Extension<Option<String>>) -> Response {
  render(notes_url.is_some(), true, None).await
}

async fn render(
  notes_available: bool,
  private_session: bool,
  signed_in: Option<crate::pages::layout::SignedInState>,
) -> Response {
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
              <link rel="stylesheet" href=(crate::pages::shared::ROUTE_TAILWIND)>
              <script src=(crate::pages::shared::ROUTE_THEME_SCRIPT)></script>
          </head>
          <body class="home-page" id="top">
              <a class="skip-link" href="#main-content">
                  (home_content::SKIP_LINK_LABEL)
              </a>
              (crate::pages::layout::site_header_signed_in(cx, notes_available, private_session, signed_in))
              <main id="main-content">
                  (home_hero(cx))
                  (home_principles_ribbon(cx))
                  (home_anatomy_section(cx))
                  (home_access_section(cx))
                  (home_pipeline_section(cx))
                  (home_context_section(cx))
                  (home_proposal_section(cx))
                  (home_ledger_section(cx))
                  (home_quickstart_section(cx))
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
                          <span class="inline-flex items-center gap-2 rounded-full border border-brand-teal/25 bg-brand-teal/[0.07] px-3 py-1.5 font-mono text-[10.5px] font-medium uppercase tracking-[0.12em] text-brand-teal">
                              <span class="animate-soft-pulse h-1.5 w-1.5 rounded-full bg-brand-teal"></span>
                              (home_content::HERO_BADGE)
                          </span>
                          <span class="font-mono text-[10.5px] uppercase tracking-wider text-muted-ink">
                              (home_content::HERO_BADGE_META)
                          </span>
                      </div>
                      <h1 class="mt-6 font-display text-[clamp(3.25rem,5.55vw,5.45rem)] font-bold leading-[0.98] tracking-[-0.055em] text-ink">
                          (home_content::HERO_TAGLINE)
                      </h1>
                      <p class="mt-4 font-serif text-[clamp(2rem,2.85vw,2.7rem)] italic leading-[1.06] text-brand-amber">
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
                              class="group inline-flex items-center gap-2.5 rounded-full bg-deep px-6 py-3.5 font-display text-[15px] font-semibold text-paper shadow-[0_14px_30px_-14px_rgba(23,32,30,0.55)] transition-all hover:-translate-y-0.5 hover:bg-brand-teal"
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
                              <span class="mr-1.5 text-brand-teal">"$"</span>
                              (home_content::HERO_CLONE_CMD)
                          </code>
                          <button
                              id="hero-copy-btn"
                              type="button"
                              data-copy=(home_content::HERO_CLONE_CMD)
                              data-copied-label=(home_content::HERO_COPIED_LABEL)
                              data-live-text=(home_content::HERO_COPIED_LIVE)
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
                                  class="group inline-flex items-center gap-2 rounded-full border border-brand-teal/30 bg-brand-teal/[0.06] px-3 py-1.5 font-display text-[12px] font-medium text-brand-teal transition-all hover:bg-brand-teal hover:text-white"
                              >
                                  <span class="h-2 w-2 rounded-full bg-current"></span>
                                  (home_content::HERO_INSPECT_WORKING)
                              </button>
                              <button
                                  type="button"
                                  data-inspect="fixture"
                                  class="inline-flex items-center gap-2 rounded-full border border-brand-amber/30 bg-brand-amber/[0.06] px-3 py-1.5 font-display text-[12px] font-medium text-brand-amber transition-all hover:bg-brand-amber hover:text-white"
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

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
fn hero_instrument(cx: &Cx) -> Child<'_> {
  let ticks: Vec<(String, String, String, String, bool)> = (0..36)
    .map(|i| {
      let angle = f64::from(i * 10).to_radians();
      let inner: f64 = if i % 9 == 0 { 154.0 } else { 163.0 };
      let fmt = |v: f64| format!("{v:.1}");
      (
        fmt(inner.mul_add(angle.sin(), 195.0)),
        fmt((-inner).mul_add(angle.cos(), 195.0)),
        fmt(172.0f64.mul_add(angle.sin(), 195.0)),
        fmt((-172.0f64).mul_add(angle.cos(), 195.0)),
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
                  <span class="flex h-6 w-6 items-center justify-center rounded-full border border-brand-north/30 font-mono text-[10px] text-brand-north">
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
                      (home_content::HERO_MODE_APP)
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
                          class="satellite-card hero-seat absolute left-[48%] right-[3%] z-10 h-[96px] rounded-xl border border-brand-north/25 bg-[#1c2b28] px-3.5 py-2.5"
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
                  <span class="app-only h-px w-8 bg-brand-north/60"></span>
                  <span class="zero-only h-px w-8 bg-paper/15"></span>
                  <span class="app-only">(home_content::HERO_MOBILE_APP)</span>
                  <span class="zero-only">(home_content::HERO_MOBILE_ZERO)</span>
                  <span class="app-only h-px w-8 bg-brand-north/60"></span>
                  <span class="zero-only h-px w-8 bg-paper/15"></span>
              </div>
              <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                  for (index, seat) in TOOL_SEATS.iter().enumerate() {
                      <div class="rounded-xl border border-brand-north/25 bg-[#1c2b28] p-3 transition-colors duration-500">
                          (hero_tool_inner(cx, seat, index))
                      </div>
                  }
              </div>
          </div>
          <div class="flex flex-wrap items-center justify-between gap-3 border-t border-paper/10 bg-[#111917] px-4 py-3.5 sm:px-6">
              <div class="min-w-0 font-mono text-[10.5px] leading-relaxed text-paper/65">
                  <span class="app-only flex flex-wrap items-center gap-x-2 gap-y-1">
                      <span class="text-brand-north">(home_content::HERO_FOOT_BROKER)</span>
                      <span class="text-paper/40">"→"</span>
                      <span class="text-paper/85">(home_content::HERO_FOOT_PATH)</span>
                      <span class="hidden rounded bg-paper/10 px-1.5 py-0.5 text-[9.5px] text-paper/70 sm:inline">(home_content::HERO_FOOT_WRITES)</span>
                  </span>
                  <span class="zero-only text-brand-gold/85">(home_content::HERO_FOOT_ZERO)</span>
              </div>
              <div class="flex items-center gap-3">
                  <button
                      type="button"
                      data-hero-flip=""
                      class="inline-flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-paper/70 transition-colors hover:text-brand-north"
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
          <div class="app-only relative z-20 flex flex-col justify-between rounded-2xl bg-cream p-4 text-ink shadow-[0_24px_48px_-18px_rgba(0,0,0,0.5)] ring-1 ring-cream transition-all duration-500" style=(height_class)>
              <div>
                  <div class="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5">
                      <span class="inline-flex items-center gap-1.5 whitespace-nowrap font-mono text-[10px] font-medium uppercase tracking-wider text-brand-teal">
                          (icon_file_text(cx, "h-3.5 w-3.5 shrink-0"))
                          (home_content::HERO_SOURCE_FILE)
                      </span>
                      <span class="rounded border border-brand-teal/25 bg-brand-teal/8 px-1.5 py-0.5 font-mono text-[9px] text-brand-teal">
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
                  <div class="flex items-center gap-1.5 font-mono text-[10px] font-medium text-brand-teal">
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
          <div class="zero-only relative z-20 flex flex-col justify-between rounded-2xl border border-dashed border-brand-gold/30 bg-[#1b2825] p-4 text-paper/90 shadow-xl transition-all duration-500" style=(height_class)>
              <div>
                  <div class="flex items-center justify-between gap-2">
                      <span class="font-mono text-[10px] uppercase tracking-widest text-brand-gold">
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
                      <span class="app-only h-2 w-2 shrink-0 rounded-full bg-brand-north"></span>
                      <span class="zero-only h-2 w-2 shrink-0 rounded-full bg-brand-gold/80"></span>
                      <span class="font-display text-[13.5px] font-semibold tracking-tight text-paper">
                          (seat.name)
                      </span>
                      <span class="hidden font-mono text-[9.5px] text-paper/45 sm:inline">
                          (seat.role)
                      </span>
                  </div>
                  <span class="app-only shrink-0 text-brand-north/80" aria-label=(home_content::HERO_READONLY_LABEL)>
                      (icon_lock(cx, "h-3 w-3"))
                  </span>
                  <span class="zero-only shrink-0 font-mono text-[8.5px] uppercase tracking-wider text-brand-gold/80">
                      (home_content::HERO_ISOLATED_LABEL)
                  </span>
              </div>
              <p class="mt-1.5 text-[11.5px] leading-snug sm:text-[12px]">
                  <span class="app-only text-paper/90">(seat.aligned_answer)</span>
                  <span class="zero-only text-brand-gold">(seat.zero_answer)</span>
              </p>
          </div>
          <div class="mt-1 flex items-center justify-between font-mono text-[9px] text-paper/55">
              <span class="app-only">(seat.aligned_tool)</span>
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

fn ribbon_half(cx: &Cx, hidden: bool) -> Child<'_> {
  if hidden {
    Child::new(view! {
        <div aria-hidden="true" class="flex shrink-0 items-center">
            for _ in 0..3 {
                for principle in home_content::HOME_PRINCIPLES {
                    <span class="flex items-center font-display text-[12px] font-semibold uppercase tracking-[0.16em] text-ink/80">
                        <span class="px-6">(principle)</span>
                        <span class="text-[10px] text-brand-teal" aria-hidden="true">"▲"</span>
                    </span>
                }
            }
        </div>
    })
  } else {
    Child::new(view! {
        <div class="flex shrink-0 items-center">
            for _ in 0..3 {
                for principle in home_content::HOME_PRINCIPLES {
                    <span class="flex items-center font-display text-[12px] font-semibold uppercase tracking-[0.16em] text-ink/80">
                        <span class="px-6">(principle)</span>
                        <span class="text-[10px] text-brand-teal" aria-hidden="true">"▲"</span>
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

const ACCESS_DEFAULT_SEAT: &str = "public-notes";

fn access_visible_for(seat: &str, visibility: &str, uncommitted: bool) -> (bool, &'static str) {
  if seat == "public-notes" {
    if uncommitted {
      return (false, "Uncommitted working file — not in Public Notes.");
    }
    if visibility == "public" {
      return (true, "Served publicly · read-only");
    }
    return (
      false,
      if visibility == "internal" {
        "Internal entry — not served by Public Notes."
      } else {
        "Private entry — never served by Public Notes."
      },
    );
  }
  if seat == "git" {
    if uncommitted {
      return (false, "Not committed to Git yet — absent from HEAD.");
    }
    return (true, "Git access reads every committed folder.");
  }
  if seat == "broker" {
    if uncommitted {
      return (false, "Broker uses committed snapshot. Commit + Refresh index first.");
    }
    return (true, "Owner broker reads committed snapshot.");
  }
  if uncommitted {
    (true, "In your working copy — local search sees it now.")
  } else {
    (true, "Visible in your local Vault Search session.")
  }
}

fn access_tag_border(level: &str) -> &'static str {
  match level {
    "public" => "border-brand-north/40 text-brand-north",
    "private" => "border-brand-gold/40 text-brand-gold",
    _ => "border-paper/25 text-paper",
  }
}

fn access_seat_icon<'a>(cx: &'a Cx, icon: &str, class: &'static str) -> Child<'a> {
  match icon {
    "globe" => icon_globe(cx, class),
    "git-branch" => icon_git_branch(cx, class),
    "bot" => icon_bot(cx, class),
    _ => icon_monitor(cx, class),
  }
}

fn access_seats_json() -> String {
  let mut parts: Vec<String> = Vec::new();
  for seat in &home_content::ACCESS_SEATS {
    parts.push(format!(
      "{{\"id\":\"{}\",\"label\":\"{}\",\"sub\":\"{}\",\"icon\":\"{}\",\"verdict\":\"{}\"}}",
      anatomy_json_escape(seat.id),
      anatomy_json_escape(seat.label),
      anatomy_json_escape(seat.sub),
      anatomy_json_escape(seat.icon),
      anatomy_json_escape(seat.verdict),
    ));
  }
  format!("[{}]", parts.join(","))
}

fn access_data_json() -> String {
  let mut parts: Vec<String> = Vec::new();
  for card in &home_content::ACCESS_ROOM_CARDS {
    parts.push(format!(
      "{{\"id\":\"{}\",\"title\":\"{}\",\"body\":\"{}\",\"meta\":\"{}\",\"visibility\":\"{}\",\"folder\":\"{}\"}}",
      anatomy_json_escape(card.id),
      anatomy_json_escape(card.title),
      anatomy_json_escape(card.body),
      anatomy_json_escape(card.meta),
      anatomy_json_escape(card.visibility),
      anatomy_json_escape(card.folder),
    ));
  }
  format!("[{}]", parts.join(","))
}

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
fn home_access_section(cx: &Cx) -> Child<'_> {
  let data_json = access_data_json();
  let seats_json = access_seats_json();
  Child::new(view! {
      <section id="access" class="dark-surface survey-grid-dark reveal relative overflow-hidden bg-deep py-24 text-paper lg:py-32">
          <div aria-hidden="true" class="pointer-events-none absolute inset-0 bg-[radial-gradient(circle_at_82%_12%,rgba(14,116,144,0.18),transparent_48%)]"></div>
          <div class="relative mx-auto max-w-[1320px] px-5 sm:px-8 lg:px-10">
              <div class="grid grid-cols-1 items-end gap-8 lg:grid-cols-12">
                  <div class="lg:col-span-8">
                      <p class="font-mono text-[11px] uppercase tracking-[0.18em] text-brand-north">
                          (home_content::ACCESS_EYEBROW)
                      </p>
                      <h2 class="mt-4 font-display text-[2.25rem] font-bold leading-[1.06] tracking-[-0.04em] text-paper sm:text-5xl lg:text-[3.4rem]">
                          (home_content::ACCESS_TITLE_A){" "}
                          <span class="font-serif font-normal italic tracking-[-0.01em] text-brand-north">
                              (home_content::ACCESS_TITLE_B)
                          </span>
                      </h2>
                  </div>
                  <div class="lg:col-span-4">
                      <p class="text-[15px] leading-relaxed text-paper/70">
                          (home_content::ACCESS_INTRO_A){" "}
                          <span class="text-paper">(home_content::ACCESS_INTRO_C)</span>{" "}
                          (home_content::ACCESS_INTRO_B){" "}
                          <span class="text-paper">(home_content::ACCESS_INTRO_D)</span><span>"."</span>
                      </p>
                  </div>
              </div>
              <div class="mt-12 rounded-[28px] border border-paper/12 bg-[#121b19]/80 p-4 shadow-2xl backdrop-blur sm:p-6 lg:p-8">
                  <div class="flex flex-wrap items-center justify-between gap-2 pb-4">
                      <p class="font-mono text-[10.5px] uppercase tracking-[0.16em] text-paper/55">
                          (home_content::ACCESS_STEP1)
                      </p>
                      <p class="font-mono text-[10px] text-paper/40">
                          (home_content::ACCESS_STEP1_META)
                      </p>
                  </div>
                  <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
                      for seat in &home_content::ACCESS_SEATS {
                          (access_seat_button(cx, seat))
                      }
                  </div>
                  <div class="mt-6 flex flex-col justify-between gap-4 rounded-2xl border border-paper/12 bg-paper/[0.03] p-4 lg:flex-row lg:items-center">
                      <div class="flex items-start gap-3">
                          (icon_file_plus(cx, "mt-0.5 h-4 w-4 shrink-0 text-brand-north"))
                          <div>
                              <p class="font-display text-[14px] font-semibold text-paper">
                                  (home_content::ACCESS_STEP2)
                              </p>
                              <p id="access-draft-desc" class="mt-0.5 text-[12.5px] text-paper/60">
                                  (home_content::ACCESS_DRAFT_NONE)
                              </p>
                          </div>
                      </div>
                      <div class="flex flex-wrap items-center gap-2">
                          <button
                              id="access-edit-btn"
                              type="button"
                              class="rounded-lg border border-paper/25 bg-paper/5 px-3.5 py-2 font-display text-[12.5px] font-semibold text-paper transition-colors hover:bg-paper/15"
                          >
                              (home_content::ACCESS_EDIT_LOCAL)
                          </button>
                          <button
                              id="access-commit-btn"
                              type="button"
                              disabled=""
                              class="cursor-not-allowed rounded-lg border border-brand-north/35 px-3.5 py-2 font-display text-[12.5px] font-semibold text-brand-north opacity-40 transition-colors"
                          >
                              (home_content::ACCESS_COMMIT_BTN)
                          </button>
                          <button
                              id="access-reset-btn"
                              type="button"
                              hidden=""
                              class="px-2 py-2 font-mono text-[11px] text-paper/60 underline underline-offset-4 hover:text-paper"
                          >
                              (home_content::ACCESS_RESET)
                          </button>
                          <span id="access-draft-state" hidden="">"none"</span>
                      </div>
                  </div>
                  <div class="mt-6 grid grid-cols-1 gap-4 md:grid-cols-3">
                      for room in home_content::ACCESS_ROOMS {
                          (access_room(cx, room))
                      }
                  </div>
                  (access_verdict(cx))
                  <p class="mt-4 font-mono text-[10px] leading-relaxed text-paper/45">
                      (home_content::ACCESS_FOOT_NOTE)
                  </p>
              </div>
              <script id="access-data" type="application/json">(data_json)</script>
              <script id="access-seats-data" type="application/json">(seats_json)</script>
          </div>
      </section>
  })
}

fn access_seat_button<'a>(cx: &'a Cx, seat: &'static home_content::AccessSeat) -> Child<'a> {
  let active = seat.id == ACCESS_DEFAULT_SEAT;
  let button_class = if active {
    "flex items-start gap-3 rounded-2xl border border-cream bg-cream p-4 text-left text-ink shadow-[0_16px_34px_-18px_rgba(103,232,249,0.4)] transition-all"
  } else {
    "flex items-start gap-3 rounded-2xl border border-paper/12 bg-paper/[0.04] p-4 text-left text-paper transition-all hover:border-paper/30 hover:bg-paper/[0.08]"
  };
  let icon_wrap = if active {
    if seat.id == "broker" || seat.id == "git" {
      "mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-brand-amber text-white"
    } else {
      "mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-brand-teal text-white"
    }
  } else {
    "mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-paper/10 text-paper/85"
  };
  let sub_class = if active {
    "mt-1 block font-mono text-[10px] leading-snug text-stone-ink"
  } else {
    "mt-1 block font-mono text-[10px] leading-snug text-paper/55"
  };
  Child::new(view! {
      <button
          type="button"
          data-access-seat=(seat.id)
          aria-pressed=(if active { "true" } else { "false" })
          class=(button_class)
      >
          <span class=(icon_wrap)>(access_seat_icon(cx, seat.icon, "h-4 w-4"))</span>
          <span class="min-w-0">
              <span class="block font-display text-[15px] font-semibold leading-tight">(seat.label)</span>
              <span class=(sub_class)>(seat.sub)</span>
          </span>
      </button>
  })
}

fn access_room<'a>(cx: &'a Cx, room: (&'static str, &'static str, &'static str, &'static str)) -> Child<'a> {
  let (level, title, path, caption) = room;
  Child::new(view! {
      <div class="rounded-2xl border border-paper/10 bg-deep/60 p-4">
          <div class="mb-4 flex flex-wrap items-center justify-between gap-2 border-b border-paper/10 pb-3">
              <span class=(format!("rounded-md border px-2 py-1 font-mono text-[10px] font-semibold tracking-wider {}", access_tag_border(level)))>
                  (title)
              </span>
              <span class="font-mono text-[10.5px] text-paper/45">(path)</span>
          </div>
          <p class="mb-3 font-mono text-[10px] text-paper/40">(caption)</p>
          <div data-access-room=(level) class="space-y-3">
              for card in home_content::ACCESS_ROOM_CARDS.iter().filter(|c| c.visibility == level) {
                  (access_slip(cx, card))
              }
              if level == "internal" {
                  (access_draft_slip(cx))
              }
          </div>
      </div>
  })
}

fn access_slip<'a>(cx: &'a Cx, card: &'static home_content::AccessRoomCard) -> Child<'a> {
  let (visible, reason) = access_visible_for(ACCESS_DEFAULT_SEAT, card.visibility, false);
  if visible {
    Child::new(view! {
        <div class="rounded-xl bg-cream p-3.5 text-ink shadow-[0_12px_26px_-14px_rgba(0,0,0,0.65)] ring-1 ring-brand-north/20 transition-all duration-300">
            <div class="flex items-start justify-between gap-2">
                <span class="font-display text-[14px] font-semibold leading-snug text-ink">(card.title)</span>
                (icon_check_circle(cx, "h-3.5 w-3.5 shrink-0 text-brand-teal"))
            </div>
            <p class="mt-2 text-[13px] leading-snug text-ink/85">(card.body)</p>
            <p class="mt-2.5 font-mono text-[9.5px] text-stone-ink">(card.meta)</p>
            <p class="mt-1.5 border-t border-ink/10 pt-1.5 font-mono text-[9.5px] text-brand-teal">
                (format!("✓ {reason}"))
            </p>
        </div>
    })
  } else {
    Child::new(view! {
        <div data-access-slip=(card.id) class="hatch-dim rounded-xl border border-paper/10 bg-paper/[0.03] p-3.5 text-paper/45 transition-all duration-300">
            <div class="flex items-center justify-between gap-2">
                <span class="truncate font-display text-[13.5px] font-medium text-paper/55">(card.title)</span>
                (icon_lock(cx, "h-3.5 w-3.5 shrink-0 text-paper/40"))
            </div>
            <p aria-label=(home_content::ACCESS_NOT_RETURNED) class="mt-2 select-none font-mono text-[12px] tracking-[0.2em] text-paper/20">
                "•••••••• •••• ••••••"
            </p>
            <p class="mt-2.5 flex items-start gap-1.5 font-mono text-[10px] leading-snug text-brand-gold/70">
                (icon_eye_off(cx, "mt-0.5 h-3 w-3 shrink-0"))
                <span>(reason)</span>
            </p>
        </div>
    })
  }
}

fn access_draft_slip(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <div id="access-draft-slip" hidden="" class="rounded-xl bg-cream p-3.5 text-ink shadow-[0_12px_26px_-14px_rgba(0,0,0,0.65)] ring-1 ring-brand-north/20 transition-all duration-300">
          <div class="flex items-start justify-between gap-2">
              <span class="font-display text-[14px] font-semibold leading-snug text-ink">
                  (home_content::ACCESS_DRAFT_TITLE)
              </span>
              <span class="shrink-0 rounded bg-brand-teal/15 px-1.5 py-0.5 font-mono text-[8.5px] font-semibold text-brand-teal">
                  (home_content::ACCESS_DRAFT_BADGE_C)
              </span>
          </div>
          <p class="mt-2 text-[13px] leading-snug text-ink/85">(home_content::ACCESS_DRAFT_BODY)</p>
          <p class="mt-2.5 font-mono text-[9.5px] text-stone-ink">(home_content::ACCESS_DRAFT_META)</p>
          <p id="access-draft-reason" class="mt-1.5 border-t border-ink/10 pt-1.5 font-mono text-[9.5px] text-brand-teal">
              " "
          </p>
      </div>
  })
}

fn access_verdict(cx: &Cx) -> Child<'_> {
  let seat = &home_content::ACCESS_SEATS[0];
  Child::new(view! {
      <div id="access-verdict" aria-live="polite" class="mt-6 rounded-2xl border border-brand-north/30 bg-brand-north/[0.07] p-4 sm:p-5">
          <div class="flex flex-col justify-between gap-4 lg:flex-row lg:items-start">
              <div class="flex items-start gap-3">
                  <span id="access-verdict-icon">(icon_eye(cx, "mt-0.5 h-5 w-5 shrink-0 text-brand-north"))</span>
                  <div>
                      <p class="font-display text-[15px] font-semibold text-paper sm:text-base">
                          (format!("{} {}", home_content::ACCESS_VIEWING_AS, seat.label))
                      </p>
                      <p id="access-verdict-text" class="mt-1 max-w-[85ch] text-[13.5px] leading-relaxed text-paper/80">
                          (seat.verdict)
                      </p>
                      <p id="access-verdict-tools" hidden="" class="mt-2.5 font-mono text-[11px] leading-relaxed text-brand-north/90">
                          (home_content::ACCESS_BROKER_TOOLS)
                      </p>
                  </div>
              </div>
              <div id="access-verdict-action" class="flex shrink-0 flex-wrap gap-2">
                  <button
                      type="button"
                      data-inspect="L-15"
                      class="inline-flex items-center gap-1.5 rounded-lg border border-paper/25 px-3.5 py-2 font-display text-[12px] font-medium text-paper hover:bg-paper/10"
                  >
                      (home_content::ACCESS_LEDGER_DETAILS)
                  </button>
              </div>
          </div>
      </div>
  })
}

fn icon_bot<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M12 8V4H8"></path>
          <rect x="4" y="8" width="16" height="12" rx="2"></rect>
          <path d="M2 14h2"></path>
          <path d="M20 14h2"></path>
          <path d="M15 13v2"></path>
          <path d="M9 13v2"></path>
      </svg>
  })
}

fn icon_eye<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 9.5-5.654 10.75 10.75 0 0 1 9.5 5.654 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-9.5 5.654 10.75 10.75 0 0 1-9.5-5.654Z"></path>
          <circle cx="12" cy="12" r="3"></circle>
      </svg>
  })
}

fn icon_eye_off<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M10.733 5.076a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 9.5 5.652"></path>
          <path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 9.5-5.654 10.75 10.75 0 0 1 9.5-5.652Z"></path>
          <path d="M9.88 9.88a3 3 0 0 1 4.24 4.24"></path>
          <path d="M7.5 5.3a10.7 10.7 0 0 1 1.7-1.1"></path>
          <path d="M2 2l20 20"></path>
          <path d="M17.7 5.3a10.8 10.8 0 0 1 8.4 8.4"></path>
      </svg>
  })
}

fn icon_file_plus<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"></path>
          <path d="M14 2v4a2 2 0 0 0 2 2h4"></path>
          <path d="M9 15h6"></path>
          <path d="M15 18h6"></path>
          <path d="M9 12h6"></path>
      </svg>
  })
}

fn icon_globe<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <circle cx="12" cy="12" r="10"></circle>
          <path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"></path>
          <path d="M2 12h20"></path>
      </svg>
  })
}

fn icon_monitor<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <rect x="2" y="3" width="20" height="18" rx="2"></rect>
          <path d="M8 21h8"></path>
          <path d="M12 18v3"></path>
      </svg>
  })
}

const ANATOMY_DEFAULT_KEY: &str = "release-day";

fn anatomy_short_name(name: &str) -> &str {
  if name.len() >= 11
    && name.as_bytes()[4] == b'-'
    && name.as_bytes()[7] == b'-'
    && name.as_bytes()[..4].iter().all(u8::is_ascii_digit)
    && name.as_bytes()[5..7].iter().all(u8::is_ascii_digit)
    && name.as_bytes()[8..10].iter().all(u8::is_ascii_digit)
  {
    return &name[11..];
  }
  name
}

fn anatomy_group_accent(group: &str) -> &'static str {
  match group {
    "public" => "text-brand-teal",
    "private" => "text-brand-amber",
    _ => "text-ink",
  }
}

fn anatomy_json_escape(value: &str) -> String {
  let mut out = String::with_capacity(value.len());
  for ch in value.chars() {
    match ch {
      '"' => out.push_str("\\\""),
      '\\' => out.push_str("\\\\"),
      '\n' => out.push_str("\\n"),
      '\r' => out.push_str("\\r"),
      '\t' => out.push_str("\\t"),
      '<' => out.push_str("\\u003c"),
      '>' => out.push_str("\\u003e"),
      '&' => out.push_str("\\u0026"),
      c if (c as u32) < 0x20 => {
        use std::fmt::Write as _;
        let _ = write!(out, "\\u{:04x}", c as u32);
      }
      c => out.push(c),
    }
  }
  out
}

fn anatomy_data_json() -> String {
  let mut parts: Vec<String> = Vec::new();
  for file in &home_content::VAULT_FILE_SAMPLES {
    parts.push(format!(
      "{{\"key\":\"{}\",\"path\":\"{}\",\"name\":\"{}\",\"group\":\"{}\",\"subpath\":\"{}\",\"visibility\":\"{}\",\"origin\":\"{}\",\"originLabel\":\"{}\",\"blurb\":\"{}\",\"githubUrl\":\"{}\",\"content\":\"{}\"}}",
      anatomy_json_escape(file.key),
      anatomy_json_escape(file.path),
      anatomy_json_escape(file.name),
      anatomy_json_escape(file.group),
      anatomy_json_escape(file.subpath),
      anatomy_json_escape(file.visibility),
      anatomy_json_escape(if file.synthetic { "synthetic" } else { "repository" }),
      anatomy_json_escape(file.origin_label),
      anatomy_json_escape(file.blurb),
      anatomy_json_escape(file.github_url),
      anatomy_json_escape(file.content),
    ));
  }
  format!("[{}]", parts.join(","))
}

fn anatomy_field(content: &str, key: &str) -> Option<String> {
  let lines: Vec<&str> = content.lines().collect();
  if lines.first().map(|l| l.trim()) != Some("---") {
    return None;
  }
  for line in &lines[1..] {
    if line.trim() == "---" {
      break;
    }
    if line.starts_with(|c: char| c.is_whitespace()) {
      continue;
    }
    if let Some((name, value)) = line.split_once(':')
      && name.trim() == key
    {
      return Some(anatomy_unquote(value.trim()));
    }
  }
  None
}

fn anatomy_unquote(value: &str) -> String {
  let trimmed = value.trim();
  if trimmed.len() >= 2
    && ((trimmed.starts_with('"') && trimmed.ends_with('"')) || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
  {
    trimmed[1..trimmed.len() - 1].to_string()
  } else {
    trimmed.to_string()
  }
}

fn anatomy_body_of(content: &str) -> String {
  let lines: Vec<&str> = content.lines().collect();
  if lines.first().map(|l| l.trim()) == Some("---") {
    for (i, line) in lines.iter().enumerate().skip(1) {
      if line.trim() == "---" {
        if let Some(slice) = lines.get(i + 1..) {
          return slice.join("\n").trim().to_string();
        }
        return String::new();
      }
    }
  }
  content.trim().to_string()
}

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
fn home_anatomy_section(cx: &Cx) -> Child<'_> {
  let default_file = home_content::VAULT_FILE_SAMPLES
    .iter()
    .find(|f| f.key == ANATOMY_DEFAULT_KEY)
    .unwrap_or(&home_content::VAULT_FILE_SAMPLES[0]);
  let data_json = anatomy_data_json();
  let groups: [&str; 3] = ["public", "internal", "private"];
  Child::new(view! {
      <section id="anatomy" class="reveal relative bg-cream py-24 lg:py-32">
          <div class="mx-auto max-w-[1320px] px-5 sm:px-8 lg:px-10">
              <div class="grid grid-cols-1 items-end gap-8 lg:grid-cols-12">
                  <div class="lg:col-span-7">
                      <p class="font-mono text-[11px] uppercase tracking-[0.18em] text-brand-teal">
                          (home_content::ANATOMY_EYEBROW)
                      </p>
                      <h2 class="mt-3 font-display text-[2.4rem] font-bold leading-[1.04] tracking-[-0.04em] text-ink sm:text-5xl lg:text-[3.5rem]">
                          (home_content::ANATOMY_TITLE)
                      </h2>
                  </div>
                  <div class="lg:col-span-5">
                      <p class="text-[15.5px] leading-relaxed text-stone-ink">
                          (home_content::ANATOMY_INTRO_A){" "}
                          <strong class="font-semibold text-ink">(home_content::ANATOMY_INTRO_STRONG)</strong>{" "}
                          (home_content::ANATOMY_INTRO_B)
                      </p>
                  </div>
              </div>
              <div class="mt-12 grid grid-cols-1 gap-6 lg:grid-cols-12 lg:gap-7">
                  <div class="lg:col-span-4">
                      <div class="overflow-hidden rounded-2xl border border-ink/12 bg-paper shadow-sm">
                          <div class="flex items-center justify-between border-b border-ink/10 bg-[#f1ede4] px-4 py-3.5">
                              <div class="flex items-center gap-2 font-mono text-[12px] font-semibold text-ink">
                                  (icon_folder_open(cx, "h-4 w-4 text-brand-teal"))
                                  "notes/"
                              </div>
                              <span class="rounded border border-ink/15 bg-cream px-2 py-0.5 font-mono text-[9.5px] uppercase tracking-wider text-stone-ink">
                                  (home_content::ANATOMY_TREE_BADGE)
                              </span>
                          </div>
                          <div class="space-y-3 p-3 sm:p-4">
                              for group in groups {
                                  (anatomy_group_block(cx, group))
                              }
                          </div>
                          <div class="border-t border-ink/10 px-4 py-3 font-mono text-[10px] leading-relaxed text-muted-ink">
                              <span class="mr-3 inline-flex items-center gap-1.5">
                                  <span class="h-2 w-2 rounded-full bg-brand-teal"></span>
                                  (home_content::ANATOMY_LEGEND_REPO)
                              </span>
                              <span class="inline-flex items-center gap-1.5">
                                  <span class="h-2 w-2 rounded-full border border-brand-amber"></span>
                                  (home_content::ANATOMY_LEGEND_SYNTH)
                              </span>
                          </div>
                      </div>
                      <div class="mt-4 rounded-2xl border border-ink/10 bg-paper/70 p-4">
                          <p class="font-display text-[14px] font-semibold text-ink">
                              (home_content::ANATOMY_LIFECYCLE_TITLE)
                          </p>
                          <p class="mt-1.5 text-[13px] leading-relaxed text-stone-ink">
                              (home_content::ANATOMY_LIFECYCLE_BODY_A){" "}
                              <code class="font-mono text-[12px] text-ink">"draft"</code>
                              <span>", "</span>
                              <code class="font-mono text-[12px] text-ink">"active"</code>
                              <span>", "</span>
                              <code class="font-mono text-[12px] text-ink">"superseded"</code>
                              <span>", "</span>
                              <code class="font-mono text-[12px] text-ink">"expired"</code>
                              (home_content::ANATOMY_LIFECYCLE_BODY_B)
                          </p>
                      </div>
                  </div>
                  <div class="lg:col-span-8">
                      <div class="overflow-hidden rounded-2xl border border-ink/15 bg-paper shadow-[0_28px_70px_-44px_rgba(28,25,23,0.4)]">
                          <div class="flex flex-wrap items-center justify-between gap-3 border-b border-ink/10 bg-[#efeae1] px-4 py-3 sm:px-5">
                              <code id="anatomy-path" class="break-all font-mono text-[11.5px] text-ink sm:text-[12px]">
                                  (default_file.path)
                              </code>
                              <div id="anatomy-origin" class="flex items-center gap-2">
                                  <span class="rounded-md border border-brand-amber/30 bg-brand-amber/10 px-2.5 py-1 font-mono text-[10px] font-semibold uppercase tracking-wider text-brand-amber">
                                      (home_content::ANATOMY_ORIGIN_SYNTH)
                                  </span>
                              </div>
                          </div>
                          <div id="anatomy-blurb" class="border-b border-ink/8 bg-cream/60 px-4 py-2.5 text-[12.5px] leading-relaxed text-stone-ink sm:px-5">
                              (default_file.blurb)
                          </div>
                          <div class="flex flex-wrap items-center justify-between gap-3 border-b border-ink/10 px-4 py-3 sm:px-5">
                              <div role="group" aria-label=(home_content::ANATOMY_VIEW_GROUP_LABEL) class="inline-flex rounded-lg border border-ink/12 bg-cream p-0.5">
                                  <button id="anatomy-view-raw" type="button" aria-pressed="true" class="rounded-md bg-deep px-3 py-1.5 font-display text-[12px] font-medium text-paper transition-colors">
                                      (home_content::ANATOMY_VIEW_RAW)
                                  </button>
                                  <button id="anatomy-view-rendered" type="button" aria-pressed="false" class="rounded-md px-3 py-1.5 font-display text-[12px] font-medium text-stone-ink transition-colors hover:text-ink">
                                      (home_content::ANATOMY_VIEW_RENDERED)
                                  </button>
                              </div>
                              <div class="flex flex-wrap items-center gap-2">
                                  <button id="anatomy-inject" type="button" class="inline-flex items-center gap-1.5 rounded-lg border border-ink/15 bg-cream px-3 py-1.5 font-display text-[12px] font-medium text-stone-ink transition-colors hover:border-brand-amber/50 hover:text-brand-amber">
                                      (icon_alert_triangle(cx, "h-3.5 w-3.5"))
                                      (home_content::ANATOMY_INJECT)
                                  </button>
                                  <button id="anatomy-reset" type="button" hidden="" class="inline-flex items-center gap-1 rounded-lg border border-ink/15 px-2.5 py-1.5 font-display text-[12px] font-medium text-ink hover:bg-ink/5">
                                      (icon_rotate_ccw(cx, "h-3 w-3"))
                                      (home_content::ANATOMY_RESET)
                                  </button>
                                  <button id="anatomy-validate" type="button" class="inline-flex items-center gap-1.5 rounded-lg bg-brand-teal px-3.5 py-1.5 font-display text-[12px] font-semibold text-white transition-colors hover:bg-deep">
                                      (icon_shield_check(cx, "h-3.5 w-3.5"))
                                      (home_content::ANATOMY_VALIDATE)
                                  </button>
                              </div>
                          </div>
                          <div id="anatomy-raw" class="relative bg-deep">
                              <textarea
                                  id="anatomy-textarea"
                                  spellcheck="false"
                                  aria-label=(format!("Raw Markdown editor for {}", default_file.name))
                                  class="code-scroll block h-[390px] w-full resize-none bg-transparent p-4 font-mono text-[11.5px] leading-[1.8] text-paper/90 focus:outline-none sm:p-5 sm:text-[12.5px]"
                              >(default_file.content)</textarea>
                              <div class="pointer-events-none absolute bottom-2.5 right-3 rounded bg-paper/10 px-2 py-0.5 font-mono text-[9.5px] text-paper/60 backdrop-blur-sm">
                                  (home_content::ANATOMY_EDITOR_BADGE)
                              </div>
                          </div>
                          <div id="anatomy-rendered" hidden="" class="paper-grain h-[390px] overflow-auto bg-cream p-5 sm:p-7">
                              (anatomy_rendered_default(cx, default_file))
                          </div>
                          <div id="anatomy-readout" aria-live="polite" class="border-t border-brand-teal/20 bg-brand-teal/[0.05] px-4 py-4 sm:px-5">
                              <div class="flex flex-wrap items-start justify-between gap-3">
                                  <div>
                                      <p class="flex items-center gap-2 font-display text-[13.5px] font-semibold text-brand-teal">
                                          (icon_check_circle(cx, "h-4 w-4"))
                                          (home_content::ANATOMY_VALID_TITLE)
                                      </p>
                                      <p class="mt-1 font-mono text-[11px] text-stone-ink">
                                          (home_content::ANATOMY_VALID_META)
                                      </p>
                                  </div>
                                  <span class="inline-flex items-center gap-1 font-mono text-[10px] text-muted-ink">
                                      (icon_check(cx, "h-3 w-3"))
                                      (home_content::ANATOMY_VALID_CHECKED)
                                  </span>
                              </div>
                              (anatomy_valid_footer(cx))
                          </div>
                      </div>
                      <div class="mt-4 flex flex-wrap items-center justify-between gap-3 px-1 text-[12px] text-stone-ink">
                          <p class="flex items-center gap-2">
                              (icon_file_text(cx, "h-3.5 w-3.5 text-brand-teal"))
                              (home_content::ANATOMY_FOOT_NOTE)
                          </p>
                          <a href="#access" class="font-display font-semibold text-brand-teal underline decoration-brand-teal/30 underline-offset-4 hover:text-ink">
                              (home_content::ANATOMY_FOOT_CTA)
                          </a>
                      </div>
                  </div>
              </div>
              <script id="anatomy-data" type="application/json">(data_json)</script>
          </div>
      </section>
  })
}

fn anatomy_group_block<'a>(cx: &'a Cx, group: &'static str) -> Child<'a> {
  let caption = home_content::ANATOMY_GROUPS
    .iter()
    .find(|(name, _)| *name == group)
    .map_or("", |(_, label)| *label);
  let accent = anatomy_group_accent(group);
  Child::new(view! {
      <div>
          <button
              type="button"
              data-anatomy-group=(group)
              aria-expanded="true"
              class="flex w-full items-center justify-between rounded-lg px-2 py-2 text-left transition-colors hover:bg-ink/[0.04]"
          >
              <span class=(format!("flex items-center gap-1.5 font-mono text-[12px] font-semibold {accent}"))>
                  (icon_chevron_down(cx, "h-3.5 w-3.5"))
                  (icon_folder(cx, "h-3.5 w-3.5"))
                  (format!("{group}/"))
              </span>
              <span class="font-mono text-[9.5px] uppercase tracking-wider text-muted-ink">(caption)</span>
          </button>
          <div data-anatomy-files=(group) class="ml-3 mt-1 space-y-1 border-l border-ink/10 pl-3">
              for file in home_content::VAULT_FILE_SAMPLES.iter().filter(|f| f.group == group) {
                  (anatomy_file_button(cx, file))
              }
          </div>
      </div>
  })
}

fn anatomy_file_button<'a>(cx: &'a Cx, file: &'static home_content::VaultFileSample) -> Child<'a> {
  let selected = file.key == ANATOMY_DEFAULT_KEY;
  let button_class = if selected {
    "group flex w-full items-center justify-between gap-2 rounded-lg bg-ink px-2.5 py-2 text-left text-paper shadow-sm transition-all"
  } else {
    "group flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-stone-ink transition-all hover:bg-ink/[0.05] hover:text-ink"
  };
  let dot_class = if file.synthetic {
    if selected {
      "h-2 w-2 shrink-0 rounded-full border border-brand-gold bg-transparent"
    } else {
      "h-2 w-2 shrink-0 rounded-full border border-brand-amber bg-transparent"
    }
  } else if selected {
    "h-2 w-2 shrink-0 rounded-full bg-brand-north"
  } else {
    "h-2 w-2 shrink-0 rounded-full bg-brand-teal"
  };
  let name_class = if selected {
    "block truncate font-mono text-[11.5px] text-paper"
  } else {
    "block truncate font-mono text-[11.5px] text-ink"
  };
  let sub_class = if selected {
    "block font-mono text-[9.5px] text-paper/60"
  } else {
    "block font-mono text-[9.5px] text-muted-ink"
  };
  let badge_class = if file.synthetic {
    if selected {
      "shrink-0 rounded bg-brand-gold/20 px-1.5 py-0.5 font-mono text-[8.5px] uppercase tracking-wider text-brand-gold"
    } else {
      "shrink-0 rounded bg-brand-amber/10 px-1.5 py-0.5 font-mono text-[8.5px] uppercase tracking-wider text-brand-amber"
    }
  } else if selected {
    "shrink-0 rounded bg-brand-north/15 px-1.5 py-0.5 font-mono text-[8.5px] uppercase tracking-wider text-brand-north"
  } else {
    "shrink-0 rounded bg-brand-teal/10 px-1.5 py-0.5 font-mono text-[8.5px] uppercase tracking-wider text-brand-teal"
  };
  let badge = if file.synthetic {
    home_content::ANATOMY_BADGE_SYNTH
  } else {
    home_content::ANATOMY_BADGE_REPO
  };
  let title = format!("{}\n{}", file.path, file.origin_label);
  let short = anatomy_short_name(file.name);
  Child::new(view! {
      <button
          type="button"
          data-anatomy-file=(file.key)
          aria-pressed=(if selected { "true" } else { "false" })
          title=(title)
          class=(button_class)
      >
          <span class="flex min-w-0 items-center gap-2">
              <span class=(dot_class)></span>
              <span class="min-w-0">
                  <span class=(name_class)>(short)</span>
                  <span class=(sub_class)>(file.subpath)</span>
              </span>
          </span>
          <span class=(badge_class)>(badge)</span>
      </button>
  })
}

fn anatomy_rendered_default<'a>(cx: &'a Cx, file: &home_content::VaultFileSample) -> Child<'a> {
  let title = anatomy_field(file.content, "title").unwrap_or_else(|| "Untitled entry".to_string());
  let id = anatomy_field(file.content, "id").unwrap_or_else(|| "missing".to_string());
  let type_label = anatomy_field(file.content, "type").unwrap_or_else(|| "entry".to_string());
  let visibility = anatomy_field(file.content, "visibility").unwrap_or_else(|| "—".to_string());
  let lifecycle = anatomy_field(file.content, "lifecycle").unwrap_or_else(|| "—".to_string());
  let vis_dot = match visibility.as_str() {
    "public" => "bg-brand-teal",
    "internal" => "bg-ink",
    _ => "bg-brand-amber",
  };
  let author = anatomy_field(file.content, "author").unwrap_or_else(|| "—".to_string());
  let source_tool = anatomy_field(file.content, "source_tool").unwrap_or_else(|| "—".to_string());
  let written_by = format!("{author} ({source_tool})");
  let created = anatomy_field(file.content, "created").unwrap_or_else(|| "—".to_string());
  let modified = anatomy_field(file.content, "modified").unwrap_or_else(|| "—".to_string());
  let created_modified = format!("{created} / {modified}");
  let tags_raw = anatomy_field(file.content, "tags").unwrap_or_else(|| "[]".to_string());
  let tags_clean = tags_raw.replace(['[', ']'], "");
  let tags_value = if tags_clean.trim().is_empty() {
    "none".to_string()
  } else {
    tags_clean.trim().to_string()
  };
  let summary = anatomy_field(file.content, "summary");
  let body = anatomy_body_of(file.content);
  Child::new(view! {
      <div id="anatomy-preview">
          <div class="flex flex-wrap items-center gap-2">
              <span class="rounded bg-brand-teal/10 px-2 py-0.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-brand-teal">
                  (type_label.as_str())
              </span>
              <span class="inline-flex items-center gap-1.5 rounded bg-ink/5 px-2 py-0.5 font-mono text-[10px] text-ink">
                  <span class=(format!("h-1.5 w-1.5 rounded-full {vis_dot}"))></span>
                  (visibility.as_str())
              </span>
              <span class="rounded border border-ink/10 px-2 py-0.5 font-mono text-[10px] text-stone-ink">
                  (lifecycle.as_str())
              </span>
          </div>
          <h3 class="mt-4 font-display text-2xl font-bold tracking-tight text-ink sm:text-3xl">
              (title.as_str())
          </h3>
          <p class="mt-1 font-mono text-[11px] text-muted-ink">
              (format!("id: {id}"))
          </p>
          <div class="mt-5 grid grid-cols-2 gap-3 rounded-xl border border-ink/10 bg-paper p-3.5 sm:grid-cols-3">
              <div>
                  <p class="font-mono text-[9.5px] uppercase tracking-wider text-muted-ink">"Written by"</p>
                  <p class="mt-1 font-mono text-[11px] leading-snug text-ink">(written_by)</p>
              </div>
              <div>
                  <p class="font-mono text-[9.5px] uppercase tracking-wider text-muted-ink">"Created / modified"</p>
                  <p class="mt-2 font-mono text-[11px] leading-snug text-ink">(created_modified)</p>
              </div>
              <div>
                  <p class="font-mono text-[9.5px] uppercase tracking-wider text-muted-ink">"Tags"</p>
                  <p class="mt-2 font-mono text-[11px] leading-snug text-ink">(tags_value)</p>
              </div>
          </div>
          if let Some(summary_text) = &summary {
              <p class="mt-4 rounded-lg border-l-2 border-brand-teal bg-brand-teal/[0.05] px-3 py-2 text-[13px] font-medium text-ink">
                  (summary_text.as_str())
              </p>
          }
          <div class="mt-4 space-y-1.5 text-[14px] leading-relaxed text-ink/90">
              (anatomy_preview_body(cx, &body))
          </div>
      </div>
  })
}

fn anatomy_preview_body<'a>(cx: &'a Cx, body: &'a str) -> Child<'a> {
  if body.trim().is_empty() {
    Child::new(view! {
        <div class="h-2"></div>
    })
  } else {
    Child::new(view! {
        for line in body.lines() {
            (anatomy_preview_line(cx, line))
        }
    })
  }
}

fn anatomy_preview_line<'a>(cx: &'a Cx, line: &'a str) -> Child<'a> {
  let trimmed = line.trim();
  if trimmed.is_empty() {
    Child::new(view! {
        <div class="h-2"></div>
    })
  } else if let Some(rest) = trimmed.strip_prefix("# ") {
    Child::new(view! {
        <h4 class="pt-1 font-display text-lg font-semibold text-ink">(rest)</h4>
    })
  } else if let Some(rest) = trimmed.strip_prefix("- ") {
    Child::new(view! {
        <div class="flex gap-2.5 pl-1">
            <span class="text-brand-teal">"•"</span>
            <span>(anatomy_inline(cx, rest))</span>
        </div>
    })
  } else {
    Child::new(view! {
        <p>(anatomy_inline(cx, trimmed))</p>
    })
  }
}

fn anatomy_inline<'a>(cx: &'a Cx, text: &'a str) -> Child<'a> {
  let parts = anatomy_inline_parts(text);
  Child::new(view! {
      for part in &parts {
          (anatomy_inline_token(cx, part))
      }
  })
}

fn anatomy_inline_token<'a>(cx: &'a Cx, part: &'a AnatomyInlinePart) -> Child<'a> {
  match part {
    AnatomyInlinePart::Strong(inner) => Child::new(view! {
        <strong class="font-semibold text-ink">(inner.as_str())</strong>
    }),
    AnatomyInlinePart::Code(inner) => Child::new(view! {
        <code class="rounded bg-ink/[0.07] px-1 py-0.5 font-mono text-[0.85em] text-ink">(inner.as_str())</code>
    }),
    AnatomyInlinePart::Wiki(inner) => Child::new(view! {
        <span class="rounded bg-brand-teal/10 px-1.5 py-0.5 font-mono text-[0.8em] text-brand-teal">(format!("[[{inner}]]"))</span>
    }),
    AnatomyInlinePart::Text(inner) => Child::new(view! {
        <span>(inner.as_str())</span>
    }),
  }
}

enum AnatomyInlinePart {
  Strong(String),
  Code(String),
  Wiki(String),
  Text(String),
}

fn anatomy_inline_parts(text: &str) -> Vec<AnatomyInlinePart> {
  let mut parts = Vec::new();
  let mut rest = text;
  while !rest.is_empty() {
    let strong_at = rest.find("**");
    let code_at = rest.find('`');
    let wiki_at = rest.find("[[");
    let next = [strong_at, code_at, wiki_at].into_iter().flatten().min();
    let Some(pos) = next else {
      parts.push(AnatomyInlinePart::Text(rest.to_string()));
      break;
    };
    if pos > 0 {
      parts.push(AnatomyInlinePart::Text(rest[..pos].to_string()));
    }
    let tail = &rest[pos..];
    let handled = if let Some(end) = tail[2..].find("**").map(|e| e + 2) {
      if tail.starts_with("**") {
        parts.push(AnatomyInlinePart::Strong(tail[2..end].to_string()));
        Some(end + 2)
      } else {
        None
      }
    } else if let Some(rest) = tail.strip_prefix("[[") {
      rest.find("]]").map(|found| {
        parts.push(AnatomyInlinePart::Wiki(rest[..found].to_string()));
        found + 4
      })
    } else if let Some(rest) = tail.strip_prefix('`') {
      rest.find('`').map(|found| {
        parts.push(AnatomyInlinePart::Code(rest[..found].to_string()));
        found + 2
      })
    } else {
      None
    };
    if let Some(advance) = handled {
      rest = &tail[advance..];
    } else {
      parts.push(AnatomyInlinePart::Text(tail.to_string()));
      break;
    }
  }
  parts
}

fn anatomy_valid_footer(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <p class="mt-2.5 border-t border-ink/[0.06] pt-2.5 font-mono text-[10px] leading-relaxed text-muted-ink">
          (home_content::ANATOMY_VALID_FOOT_A){" "}
          <code class="text-ink">(home_content::ANATOMY_VALID_CMD)</code>
          (home_content::ANATOMY_VALID_FOOT_B)
      </p>
  })
}

fn icon_alert_triangle<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="m10.29 3.86 8.2 14.14a2 2 0 0 1-1.72 3H7.23a2 2 0 0 1-1.72-3l8.2-14.14a2 2 0 0 1 3.58 0Z"></path>
          <path d="M12 9v4"></path>
          <path d="M12 17h.01"></path>
      </svg>
  })
}

fn icon_check_circle<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M21.801 10A10 10 0 1 1 17 3.335"></path>
          <circle cx="12" cy="12" r="10"></circle>
          <path d="m9 12 5 4 2-2"></path>
      </svg>
  })
}

fn icon_chevron_down<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="m6 9 6 6 6-6"></path>
      </svg>
  })
}

fn icon_folder<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"></path>
      </svg>
  })
}

fn icon_folder_open<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"></path>
      </svg>
  })
}

fn icon_shield_check<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"></path>
      </svg>
  })
}

const PIPELINE_DEFAULT_STEP: usize = 0;

fn pipeline_step_icon<'a>(cx: &'a Cx, index: usize, class: &'static str) -> Child<'a> {
  match index {
    1 => icon_wrench(cx, class),
    2 => icon_git_commit(cx, class),
    3 => icon_database(cx, class),
    4 => icon_scan_search(cx, class),
    _ => icon_file_edit(cx, class),
  }
}

fn pipeline_data_json() -> String {
  let mut parts: Vec<String> = Vec::new();
  for step in &home_content::PIPELINE_STEPS {
    let points: Vec<String> = step
      .points
      .iter()
      .map(|point| format!("\"{}\"", anatomy_json_escape(point)))
      .collect();
    parts.push(format!(
      "{{\"num\":\"{}\",\"short\":\"{}\",\"label\":\"{}\",\"derived\":{},\"title\":\"{}\",\"body\":\"{}\",\"points\":[{}],\"ledgerRef\":\"{}\",\"ledgerLabel\":\"{}\"}}",
      anatomy_json_escape(step.num),
      anatomy_json_escape(step.short),
      anatomy_json_escape(step.label),
      step.derived,
      anatomy_json_escape(step.title),
      anatomy_json_escape(step.body),
      points.join(","),
      anatomy_json_escape(step.ledger_ref),
      anatomy_json_escape(step.ledger_label),
    ));
  }
  format!("[{}]", parts.join(","))
}

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
fn home_pipeline_section(cx: &Cx) -> Child<'_> {
  let data_json = pipeline_data_json();
  Child::new(view! {
      <section id="pipeline" class="reveal relative bg-cream py-24 lg:py-32">
          <div class="mx-auto max-w-[1320px] px-5 sm:px-8 lg:px-10">
              <div class="grid grid-cols-1 items-end gap-8 lg:grid-cols-12">
                  <div class="lg:col-span-7">
                      <p class="font-mono text-[11px] uppercase tracking-[0.18em] text-brand-teal">
                          (home_content::PIPELINE_EYEBROW)
                      </p>
                      <h2 class="mt-3 font-display text-[2.4rem] font-bold leading-[1.04] tracking-[-0.04em] text-ink sm:text-5xl lg:text-[3.5rem]">
                          (home_content::PIPELINE_TITLE)
                      </h2>
                  </div>
                  <div class="lg:col-span-5">
                      <p class="text-[15.5px] leading-relaxed text-stone-ink">
                          (home_content::PIPELINE_INTRO_A){" "}
                          <strong class="font-semibold text-ink">(home_content::PIPELINE_INTRO_STRONG)</strong>{" "}
                          (home_content::PIPELINE_INTRO_B)
                      </p>
                  </div>
              </div>
              <div class="mt-12 hidden grid-cols-5 gap-3 lg:grid">
                  <div class="col-span-3 flex items-center justify-between rounded-xl bg-deep px-4 py-2 font-mono text-[10px] uppercase tracking-[0.16em] text-paper">
                      <span>(home_content::PIPELINE_BAND_CANON)</span>
                      <span class="inline-flex items-center gap-1 text-brand-north">
                          (icon_lock(cx, "h-3 w-3"))
                          (home_content::PIPELINE_BAND_AUTH)
                      </span>
                  </div>
                  <div class="col-span-2 flex items-center justify-between rounded-xl border border-dashed border-brand-teal/40 bg-brand-teal/[0.06] px-4 py-2 font-mono text-[10px] uppercase tracking-[0.16em] text-brand-teal">
                      <span>(home_content::PIPELINE_BAND_DERIVED)</span>
                      (icon_refresh_cw(cx, "h-3 w-3"))
                  </div>
              </div>
              <div class="mt-4 grid grid-cols-1 gap-3 sm:grid-cols-2 lg:mt-3 lg:grid-cols-5 lg:gap-3">
                  for (index, step) in home_content::PIPELINE_STEPS.iter().enumerate() {
                      (pipeline_step_button(cx, index, step))
                  }
              </div>
              <div class="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-ink/10 bg-paper px-4 py-3">
                  <div class="flex flex-wrap items-center gap-2 font-mono text-[11px] text-stone-ink">
                      <span class="rounded bg-ink/5 px-2 py-1 text-ink">(home_content::PIPELINE_SRC_BEFORE)</span>
                      (icon_arrow_right(cx, "h-3 w-3 text-brand-teal"))
                      <span id="pipeline-src-state" class="rounded bg-brand-teal/10 px-2 py-1 text-brand-teal">
                          (home_content::PIPELINE_SRC_OK)
                      </span>
                  </div>
                  <div>
                      <button
                          id="pipeline-discard-btn"
                          type="button"
                          class="inline-flex items-center gap-2 rounded-lg border border-ink/20 bg-cream px-3.5 py-2 font-display text-[12.5px] font-semibold text-ink transition-colors hover:border-brand-amber hover:text-brand-amber"
                      >
                          (icon_trash(cx, "h-3.5 w-3.5"))
                          (home_content::PIPELINE_DISCARD)
                      </button>
                      <button
                          id="pipeline-rebuild-btn"
                          type="button"
                          hidden=""
                          class="inline-flex items-center gap-2 rounded-lg bg-brand-teal px-4 py-2 font-display text-[12.5px] font-semibold text-white transition-colors hover:bg-deep disabled:opacity-75"
                      >
                          (icon_refresh_cw(cx, "h-3.5 w-3.5"))
                          (home_content::PIPELINE_REBUILD)
                      </button>
                  </div>
              </div>
              <div class="mt-5 overflow-hidden rounded-3xl border border-ink/12 bg-paper shadow-sm">
                  <div id="pipeline-offline" hidden="" class="grid grid-cols-1 items-center gap-8 p-6 sm:p-10 lg:grid-cols-12">
                      <div class="lg:col-span-7">
                          <span class="inline-block rounded-md border border-brand-amber/30 bg-brand-amber/10 px-2.5 py-1 font-mono text-[10px] font-semibold uppercase tracking-wider text-brand-amber">
                              (home_content::PIPELINE_OFFLINE_BADGE)
                          </span>
                          <h3 class="mt-4 font-display text-2xl font-bold tracking-tight text-ink sm:text-3xl">
                              (home_content::PIPELINE_OFFLINE_TITLE)
                          </h3>
                          <p class="mt-3 max-w-[62ch] text-[15px] leading-relaxed text-stone-ink">
                              (home_content::PIPELINE_OFFLINE_BODY_A){" "}
                              <code class="font-mono text-[13px] text-ink">"notes/"</code>
                              {" "}
                              (home_content::PIPELINE_OFFLINE_BODY_B)
                          </p>
                          <button
                              id="pipeline-rebuild-btn-2"
                              type="button"
                              class="mt-6 inline-flex items-center gap-2 rounded-full bg-deep px-5 py-3 font-display text-sm font-semibold text-paper transition-colors hover:bg-brand-teal disabled:opacity-75"
                          >
                              (icon_refresh_cw(cx, "h-4 w-4"))
                              <span id="pipeline-rebuild-label-2">(home_content::PIPELINE_OFFLINE_CTA)</span>
                          </button>
                      </div>
                      <div class="lg:col-span-5">
                          <div class="rounded-2xl bg-deep p-5 font-mono text-[11.5px] leading-loose text-paper/85">
                              <p class="text-paper/40">(home_content::PIPELINE_LOG_HEAD)</p>
                              <p class="mt-1 text-brand-north">(home_content::PIPELINE_LOG_NOTES)</p>
                              <p class="text-brand-north">(home_content::PIPELINE_LOG_GIT)</p>
                              <p class="text-brand-gold">(home_content::PIPELINE_LOG_MIRROR)</p>
                              <p class="text-brand-gold">(home_content::PIPELINE_LOG_INDEX)</p>
                              <div id="pipeline-log" hidden="" class="mt-3 border-t border-paper/10 pt-2 text-paper/80">
                                  <div id="pipeline-log-lines"></div>
                                  <div class="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-paper/10">
                                      <div id="pipeline-progress" class="h-full bg-brand-north transition-all duration-500" style="width:8%"></div>
                                  </div>
                              </div>
                          </div>
                      </div>
                  </div>
                  <div id="pipeline-detail" class="grid grid-cols-1 items-start gap-8 p-6 sm:p-10 lg:grid-cols-12">
                      for index in 0..5 {
                          (pipeline_detail(cx, index))
                      }
                  </div>
              </div>
              <script id="pipeline-data" type="application/json">(data_json)</script>
          </div>
      </section>
  })
}

fn pipeline_step_button<'a>(cx: &'a Cx, index: usize, step: &'static home_content::PipelineStep) -> Child<'a> {
  let selected = index == PIPELINE_DEFAULT_STEP;
  let button_class = if step.derived {
    "group relative flex flex-row items-center gap-4 rounded-2xl border border-brand-teal/25 bg-brand-teal/[0.04] p-4 text-left text-ink transition-all hover:border-brand-teal/60 lg:flex-col lg:items-stretch lg:p-5"
  } else {
    "group relative flex flex-row items-center gap-4 rounded-2xl border border-ink/15 bg-paper p-4 text-left text-ink transition-all hover:-translate-y-0.5 hover:border-ink/35 lg:flex-col lg:items-stretch lg:p-5"
  };
  let num_class = if step.derived {
    "font-mono text-[11px] font-semibold text-brand-teal"
  } else {
    "font-mono text-[11px] font-semibold text-muted-ink"
  };
  let icon_class = if step.derived {
    "h-4 w-4 text-brand-teal"
  } else {
    "h-4 w-4 text-stone-ink"
  };
  Child::new(view! {
      <button
          type="button"
          data-pipeline-step=(step.num)
          aria-pressed=(if selected { "true" } else { "false" })
          class=(button_class)
      >
          <div class="flex items-center justify-between lg:w-full">
              <span data-pipeline-step-num="" class=(num_class)>(step.num)</span>
              (pipeline_step_icon(cx, index, icon_class))
          </div>
          <div class="min-w-0 lg:mt-4">
              <span data-pipeline-step-title="" class="block font-display text-[17px] font-semibold tracking-tight text-ink lg:text-[19px]">
                  (step.short)
              </span>
              <span data-pipeline-step-label="" class="mt-0.5 block text-[12px] text-stone-ink">
                  (step.label)
              </span>
          </div>
      </button>
  })
}

fn pipeline_detail(cx: &Cx, index: usize) -> Child<'_> {
  let step = &home_content::PIPELINE_STEPS[index];
  let badge_class = if step.derived {
    "rounded bg-brand-teal/10 px-2 py-0.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-brand-teal"
  } else {
    "rounded bg-ink px-2 py-0.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-paper"
  };
  let badge = if step.derived {
    home_content::PIPELINE_DERIVED_BADGE
  } else {
    home_content::PIPELINE_CANON_BADGE
  };
  let panel_class = if index == PIPELINE_DEFAULT_STEP {
    "contents"
  } else {
    "hidden"
  };
  Child::new(view! {
      <div data-pipeline-panel=(format!("{index}")) class=(panel_class)>
          <div class="lg:col-span-6">
              <div class="flex flex-wrap items-center gap-2">
                  <span class="font-mono text-xs font-semibold text-brand-teal">
                      (format!("{} {}", home_content::PIPELINE_STEP_PREFIX, step.num))
                  </span>
                  <span class=(badge_class)>(badge)</span>
              </div>
              <h3 class="mt-3 font-display text-[1.65rem] font-bold leading-tight tracking-tight text-ink sm:text-[1.9rem]">
                  (step.title)
              </h3>
              <p class="mt-3 text-[15px] leading-relaxed text-stone-ink">(step.body)</p>
              <ul class="mt-5 space-y-2.5">
                  for point in step.points {
                      <li class="flex items-start gap-2.5 text-[13.5px] leading-relaxed text-ink/85">
                          (icon_check_circle(cx, "mt-0.5 h-4 w-4 shrink-0 text-brand-teal"))
                          <span>(point)</span>
                      </li>
                  }
              </ul>
              <button
                  type="button"
                  data-inspect=(step.ledger_ref)
                  class="mt-6 inline-flex items-center gap-1.5 font-display text-[13px] font-semibold text-brand-teal underline decoration-brand-teal/30 underline-offset-4 hover:text-ink"
              >
                  (format!("{} →", step.ledger_label))
              </button>
          </div>
          <div class="lg:col-span-6">
              (pipeline_visual(cx, index))
          </div>
      </div>
  })
}

fn pipeline_visual(cx: &Cx, index: usize) -> Child<'_> {
  match index {
    0 => pipeline_visual_write(cx),
    1 => pipeline_visual_validate(cx),
    2 => pipeline_visual_commit(cx),
    3 => pipeline_visual_prepare(cx),
    _ => pipeline_visual_read(cx),
  }
}

fn pipeline_visual_write(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <div class="overflow-hidden rounded-2xl bg-deep p-5 font-mono text-[11.5px] leading-relaxed text-paper/85 sm:p-6">
          <p class="text-paper/40">(home_content::PIPELINE_VIS0_HEAD)</p>
          <div class="mt-3 space-y-1.5">
              <p class="text-brand-north">"notes/"</p>
              <p class="pl-4 text-brand-north">"├── public/"</p>
              <p class="pl-8 text-paper/60">"│   ├── memory/ · rules/ · skills/"</p>
              <p class="pl-4 text-paper/85">"├── internal/"</p>
              <p class="pl-8 text-brand-gold">"│   └── memory/decisions/…md"</p>
              <p class="pl-4 text-paper/85">"└── private/"</p>
              <p class="pl-8 text-paper/60">"    └── memory/ · rules/ · skills/"</p>
          </div>
          <div class="mt-4 rounded-xl bg-paper/[0.06] p-3 text-[10.5px] text-paper/65">
              (home_content::PIPELINE_VIS0_FOOT)
              {" "}
              <span class="text-paper">"public,"</span>
              {" "}
              <span class="text-paper">"internal,"</span>
              {" "}
              <span class="text-paper">"private"</span>
              (home_content::PIPELINE_VIS0_FOOT_B)
          </div>
      </div>
  })
}

fn pipeline_visual_validate(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <div class="rounded-2xl bg-deep p-5 font-mono text-[11.5px] leading-loose text-paper/85 sm:p-6">
          <p class="text-paper/40">(home_content::PIPELINE_VIS1_HEAD)</p>
          <p class="mt-2 overflow-x-auto whitespace-nowrap text-brand-north">
              (home_content::PIPELINE_VIS1_CMD)
          </p>
          <p class="text-paper/65">(home_content::PIPELINE_VIS1_A)</p>
          <p class="text-paper/65">(home_content::PIPELINE_VIS1_B)</p>
          <p class="mt-2 text-brand-north">(home_content::PIPELINE_VIS1_OK)</p>
          <div class="mt-4 rounded-xl border border-brand-gold/25 bg-brand-gold/[0.08] p-3 font-sans text-[12px] leading-relaxed text-paper/80">
              (home_content::PIPELINE_VIS1_NOTE){" "}
              <code class="font-mono text-brand-gold">(home_content::PIPELINE_VIS1_FILE)</code>{" "}
              (home_content::PIPELINE_VIS1_NOTE_B)
          </div>
      </div>
  })
}

fn pipeline_visual_commit(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <div class="rounded-2xl bg-deep p-5 font-mono text-[11.5px] leading-loose text-paper/85 sm:p-6">
          <p class="text-paper/40">(home_content::PIPELINE_VIS2_HEAD)</p>
          <p class="mt-2 text-brand-north">(home_content::PIPELINE_VIS2_CMD)</p>
          <div class="mt-3 space-y-2 border-l-2 border-brand-teal pl-4">
              <p class="text-paper">(home_content::PIPELINE_VIS2_A)</p>
              <p class="text-paper">(home_content::PIPELINE_VIS2_B)</p>
              <p class="text-paper/55">(home_content::PIPELINE_VIS2_C)</p>
          </div>
          <div class="mt-4 flex flex-wrap gap-2 pt-1 font-sans text-[11px]">
              <span class="rounded bg-brand-north/10 px-2 py-1 text-brand-north">"Audit log"</span>
              <span class="rounded bg-brand-north/10 px-2 py-1 text-brand-north">"Plain-text diffs"</span>
              <span class="rounded bg-brand-gold/15 px-2 py-1 text-brand-gold">"Undo with Git"</span>
          </div>
      </div>
  })
}

fn pipeline_visual_prepare(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div class="rounded-2xl border border-ink/15 bg-cream p-4">
              <div class="flex items-center justify-between">
                  <span class="font-mono text-xs font-bold text-ink">"source/"</span>
                  (icon_lock(cx, "h-3.5 w-3.5 text-brand-teal"))
              </div>
              <p class="mt-1 font-mono text-[10px] uppercase tracking-wider text-brand-teal">
                  (home_content::PIPELINE_VIS3_SRC_SUB)
              </p>
              <div class="mt-3 rounded-lg bg-paper p-3 font-mono text-[10.5px] leading-relaxed text-ink">
                  "---"
                  <br/>
                  "id: decision-release-day"
                  <br/>
                  "type: decision"
                  <br/>
                  "---"
                  <br/>
                  "We ship on Tuesdays…"
              </div>
              <p class="mt-3 font-mono text-[10px] text-brand-teal">(home_content::PIPELINE_VIS3_SRC_SHA)</p>
          </div>
          <div class="rounded-2xl border border-dashed border-brand-teal/45 bg-brand-teal/[0.05] p-4">
              <div class="flex items-center justify-between">
                  <span class="font-mono text-xs font-bold text-ink">"mirror/"</span>
                  (icon_refresh_cw(cx, "h-3.5 w-3.5 text-brand-teal"))
              </div>
              <p class="mt-1 font-mono text-[10px] uppercase tracking-wider text-stone-ink">
                  (home_content::PIPELINE_VIS3_MIR_SUB)
              </p>
              <div class="mt-3 rounded-lg bg-paper p-3 font-mono text-[10.5px] leading-relaxed text-ink">
                  "---"
                  <br/>
                  "id: decision-release-day"
                  <br/>
                  <span class="bg-brand-gold/25 text-brand-amber">"+ permalink: …"</span>
                  <br/>
                  "---"
                  <br/>
                  "We ship on Tuesdays…"
              </div>
              <p class="mt-3 font-mono text-[10px] text-stone-ink">(home_content::PIPELINE_VIS3_MIR_NOTE)</p>
          </div>
      </div>
  })
}

fn pipeline_visual_read(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <div class="rounded-2xl bg-deep p-5 font-mono text-[11px] leading-relaxed text-paper/85 sm:p-6">
          <p class="text-paper/40">(home_content::PIPELINE_VIS4_HEAD)</p>
          <pre class="mt-3 overflow-x-auto font-mono text-[11px] leading-relaxed text-brand-north">(home_content::PIPELINE_VIS4_CODE)</pre>
          <div class="mt-4 rounded-xl bg-paper/[0.06] p-3 text-[11px] text-paper/80">
              <p class="text-paper">(home_content::PIPELINE_VIS4_RET)</p>
              <p class="mt-1">(home_content::PIPELINE_VIS4_RET_A)</p>
              <p>(home_content::PIPELINE_VIS4_RET_B)</p>
          </div>
          <p class="mt-3 font-sans text-[11.5px] leading-relaxed text-paper/55">
              (home_content::PIPELINE_VIS4_NOTE_A){" "}
              <code class="font-mono">"bm_read"</code>
              (home_content::PIPELINE_VIS4_NOTE_B)
          </p>
      </div>
  })
}

fn icon_database<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <ellipse cx="12" cy="5" rx="9" ry="3"></ellipse>
          <path d="M3 5v14a9 3 0 0 0 18 0V5"></path>
          <path d="M3 12a9 3 0 0 0 18 0"></path>
      </svg>
  })
}

fn icon_file_edit<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"></path>
          <path d="M14 2v4a2 2 0 0 0 2 2h4"></path>
          <path d="M10 9H8"></path>
          <path d="M16 13H8"></path>
          <path d="M16 17H8"></path>
      </svg>
  })
}

fn icon_git_commit<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <circle cx="12" cy="12" r="3"></circle>
          <line x1="3" x2="9" y1="12" y2="12"></line>
          <line x1="15" x2="21" y1="12" y2="12"></line>
      </svg>
  })
}

fn icon_refresh_cw<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"></path>
          <path d="M21 3v5h-5"></path>
          <path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"></path>
          <path d="M3 21v5h5"></path>
      </svg>
  })
}

fn icon_scan_search<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M3 7V5a2 2 0 0 1 2-2h2"></path>
          <path d="M17 3h2a2 2 0 0 1 2 2v2"></path>
          <path d="M21 17v2a2 2 0 0 1-2 2h-2"></path>
          <path d="M7 21H5a2 2 0 0 1-2-2v-2"></path>
          <circle cx="12" cy="12" r="3"></circle>
      </svg>
  })
}

fn icon_trash<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M3 6h18"></path>
          <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"></path>
          <path d="M8 6V4a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2"></path>
          <line x1="10" x2="10" y1="11" y2="16"></line>
          <line x1="14" x2="14" y1="11" y2="16"></line>
      </svg>
  })
}

fn icon_wrench<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 0-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 0 7.94-7.94l-3.76 3.76z"></path>
      </svg>
  })
}

const CONTEXT_MEMORY_DEFAULT: usize = 2;
const CONTEXT_LANG_DEFAULT: &str = "nix";
const CONTEXT_PATH_DEFAULT_VALUE: &str = "API/nix/sub/flake.nix";

fn glob_match(pattern: &str, value: &str) -> bool {
  glob_match_from(pattern.as_bytes(), value.as_bytes())
}

fn glob_match_from(pattern: &[u8], value: &[u8]) -> bool {
  if pattern.is_empty() {
    return value.is_empty();
  }
  if pattern.len() >= 2 && pattern[0] == b'*' && pattern[1] == b'*' {
    if pattern.len() >= 3 && pattern[2] == b'/' {
      let rest = &pattern[3..];
      if glob_match_from(rest, value) {
        return true;
      }
      for split in 0..=value.len() {
        if value.get(split) == Some(&b'/') && glob_match_from(rest, &value[split + 1..]) {
          return true;
        }
      }
      return false;
    }
    for split in 0..=value.len() {
      if glob_match_from(&pattern[2..], &value[split..]) {
        return true;
      }
    }
    return false;
  }
  if pattern[0] == b'*' {
    for split in 0..=value.len() {
      if split > 0 && value.get(split - 1) == Some(&b'/') {
        break;
      }
      if glob_match_from(&pattern[1..], &value[split..]) {
        return true;
      }
    }
    return false;
  }
  if value.is_empty() || value[0] != pattern[0] {
    return false;
  }
  glob_match_from(&pattern[1..], &value[1..])
}

fn context_rule_match(rule: &home_content::RuleSample, lang: &str, path: &str) -> (bool, String) {
  let mut reasons: Vec<String> = Vec::new();
  if !rule.languages.is_empty() {
    if lang.is_empty() {
      reasons.push("language context missing".to_string());
    } else if lang != rule.languages {
      reasons.push(format!("needs languages: {}", rule.languages));
    }
  }
  if !rule.paths.is_empty() {
    if path.is_empty() {
      reasons.push("path context missing".to_string());
    } else if !glob_match(rule.paths, path) {
      reasons.push(format!("path outside {}", rule.paths));
    }
  }
  let matches = reasons.is_empty();
  (matches, reasons.join(" · "))
}

fn context_memory_json() -> String {
  let mut parts: Vec<String> = Vec::new();
  for item in &home_content::MEMORY_TYPE_INFOS {
    parts.push(format!(
      "{{\"type\":\"{}\",\"definition\":\"{}\",\"folder\":\"{}\",\"snippet\":\"{}\",\"realId\":\"{}\"}}",
      anatomy_json_escape(item.type_name),
      anatomy_json_escape(item.definition),
      anatomy_json_escape(item.folder),
      anatomy_json_escape(item.snippet),
      anatomy_json_escape(item.real_id),
    ));
  }
  format!("[{}]", parts.join(","))
}

fn context_data_json() -> String {
  let mut rules: Vec<String> = Vec::new();
  for rule in &home_content::RULE_SAMPLES {
    rules.push(format!(
      "{{\"id\":\"{}\",\"summary\":\"{}\",\"languages\":\"{}\",\"paths\":\"{}\",\"always\":{},\"file\":\"{}\"}}",
      anatomy_json_escape(rule.id),
      anatomy_json_escape(rule.summary),
      anatomy_json_escape(rule.languages),
      anatomy_json_escape(rule.paths),
      rule.always,
      anatomy_json_escape(rule.file),
    ));
  }
  let mut skills: Vec<String> = Vec::new();
  for skill in &home_content::SKILL_SAMPLES {
    let lines: Vec<String> = skill
      .lines
      .iter()
      .map(|line| format!("\"{}\"", anatomy_json_escape(line)))
      .collect();
    skills.push(format!(
      "{{\"id\":\"{}\",\"title\":\"{}\",\"version\":{},\"status\":\"{}\",\"path\":\"{}\",\"description\":\"{}\",\"lines\":[{}],\"gh\":\"{}\"}}",
      anatomy_json_escape(skill.id),
      anatomy_json_escape(skill.title),
      skill.version,
      anatomy_json_escape(skill.status),
      anatomy_json_escape(skill.path),
      anatomy_json_escape(skill.description),
      lines.join(","),
      anatomy_json_escape(skill.github_url),
    ));
  }
  format!("{{\"rules\":[{}],\"skills\":[{}]}}", rules.join(","), skills.join(","))
}

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
fn home_context_section(cx: &Cx) -> Child<'_> {
  let data_json = context_data_json();
  let memory_json = context_memory_json();
  Child::new(view! {
      <section id="context-types" class="reveal border-y border-ink/10 bg-[#f2eee6] py-24 lg:py-32">
          <div class="mx-auto max-w-[1320px] px-5 sm:px-8 lg:px-10">
              <div class="grid grid-cols-1 items-end gap-8 lg:grid-cols-12">
                  <div class="lg:col-span-7">
                      <p class="font-mono text-[11px] uppercase tracking-[0.18em] text-brand-teal">
                          (home_content::CONTEXT_EYEBROW)
                      </p>
                      <h2 class="mt-3 font-display text-[2.4rem] font-bold leading-[1.05] tracking-[-0.04em] text-ink sm:text-5xl lg:text-[3.3rem]">
                          <span class="block">(home_content::CONTEXT_TITLE_A)</span>
                          <span class="block font-serif font-normal italic leading-[1.08] tracking-[-0.01em] text-brand-teal">
                              (home_content::CONTEXT_TITLE_B)
                          </span>
                      </h2>
                  </div>
                  <div class="lg:col-span-5">
                      <p class="text-[15.5px] leading-relaxed text-stone-ink">
                          (home_content::CONTEXT_INTRO)
                      </p>
                  </div>
              </div>
              <div class="mt-12 grid grid-cols-1 gap-6 lg:grid-cols-3">
                  (context_memory_card(cx))
                  (context_rules_card(cx))
                  (context_skills_card(cx))
              </div>
              (context_fine_print(cx))
              <script id="context-data" type="application/json">(data_json)</script>
              <script id="context-memory-data" type="application/json">(memory_json)</script>
          </div>
      </section>
  })
}

fn context_memory_card(cx: &Cx) -> Child<'_> {
  let mem = &home_content::MEMORY_TYPE_INFOS[CONTEXT_MEMORY_DEFAULT];
  Child::new(view! {
      <div class="flex flex-col overflow-hidden rounded-[24px] border border-ink/12 bg-paper shadow-sm">
          <div class="h-1.5 bg-ink"></div>
          <div class="flex flex-1 flex-col p-6">
              <div class="flex items-center justify-between">
                  <span class="font-mono text-[11px] font-semibold text-muted-ink">
                      (home_content::CONTEXT_MEM_KICKER)
                  </span>
                  (icon_book_open(cx, "h-4 w-4 text-brand-teal"))
              </div>
              <h3 class="mt-3 font-display text-2xl font-bold tracking-tight text-ink">
                  (home_content::CONTEXT_MEM_TITLE)
              </h3>
              <p class="mt-2 text-[13.5px] leading-relaxed text-stone-ink">
                  (home_content::CONTEXT_MEM_BODY_A){" "}
                  <code class="font-mono text-[12px] text-ink">(home_content::CONTEXT_MEM_BODY_PATH)</code>
                  (home_content::CONTEXT_MEM_BODY_B)
                  <code class="font-mono text-[12px]">"bm_search"</code>
                  (home_content::CONTEXT_MEM_BODY_C)
                  <code class="font-mono text-[12px]">"bm_read"</code>
                  (home_content::CONTEXT_MEM_BODY_D)
              </p>
              <div class="mt-5 grid grid-cols-3 gap-1.5">
                  for (index, item) in home_content::MEMORY_TYPE_INFOS.iter().enumerate() {
                      (context_memory_chip(cx, item, index))
                  }
              </div>
              <div id="context-mem-panel" class="mt-4 flex-1 rounded-2xl border border-ink/10 bg-cream p-4">
                  <p id="context-mem-definition" class="text-[13px] font-medium text-ink">(mem.definition)</p>
                  <p id="context-mem-folder" class="mt-1 font-mono text-[10.5px] text-brand-teal">
                      (format!("folder: {}", mem.folder))
                  </p>
                  <div class="mt-3 border-t border-ink/10 pt-3">
                      <p class="font-mono text-[9.5px] uppercase tracking-wider text-muted-ink">
                          (home_content::CONTEXT_MEM_VERBATIM)
                      </p>
                      <p id="context-mem-snippet" class="mt-1.5 text-[12.5px] leading-relaxed text-ink/90">
                          (format!("“{}”", mem.snippet))
                      </p>
                      <p id="context-mem-id" class="mt-1.5 truncate font-mono text-[9.5px] text-muted-ink" title=(mem.real_id)>
                          (format!("id: {}", mem.real_id))
                      </p>
                  </div>
              </div>
              <div class="mt-5 flex flex-wrap items-center justify-between gap-2 border-t border-ink/10 pt-4">
                  <span class="font-mono text-[10px] text-stone-ink">(home_content::CONTEXT_MEM_STORE)</span>
                  <button
                      type="button"
                      data-inspect="category:memory"
                      class="font-display text-[12px] font-semibold text-brand-teal hover:text-ink"
                  >
                      (home_content::CONTEXT_MEM_LEDGER)
                  </button>
              </div>
          </div>
      </div>
  })
}

fn context_memory_chip<'a>(cx: &'a Cx, item: &'static home_content::MemoryTypeInfo, index: usize) -> Child<'a> {
  let active = index == CONTEXT_MEMORY_DEFAULT;
  let class = if active {
    "rounded-lg bg-ink px-2 py-2 font-mono text-[11px] font-medium text-paper transition-colors"
  } else {
    "rounded-lg border border-ink/10 bg-cream px-2 py-2 font-mono text-[11px] font-medium text-stone-ink transition-colors hover:text-ink"
  };
  let _ = cx;
  Child::new(view! {
      <button
          type="button"
          data-context-memory=(format!("{}", index))
          aria-pressed=(if active { "true" } else { "false" })
          class=(class)
      >
          (item.type_name)
      </button>
  })
}

fn context_rules_card(cx: &Cx) -> Child<'_> {
  let mut outcomes: Vec<(&home_content::RuleSample, bool, String)> = home_content::RULE_SAMPLES
    .iter()
    .map(|rule| {
      let (matches, reason) = context_rule_match(rule, CONTEXT_LANG_DEFAULT, CONTEXT_PATH_DEFAULT_VALUE);
      (rule, matches, reason)
    })
    .collect();
  outcomes.sort_by_key(|entry| std::cmp::Reverse(entry.1));
  let matched = outcomes.iter().filter(|(_, m, _)| *m).count();
  Child::new(view! {
      <div class="flex flex-col overflow-hidden rounded-[24px] border border-brand-teal/30 bg-paper shadow-sm ring-1 ring-brand-teal/10">
          <div class="h-1.5 bg-brand-teal"></div>
          <div class="flex flex-1 flex-col p-6">
              <div class="flex items-center justify-between">
                  <span class="font-mono text-[11px] font-semibold text-brand-teal">
                      (home_content::CONTEXT_RULES_KICKER)
                  </span>
                  (icon_compass(cx, "h-4 w-4 text-brand-teal"))
              </div>
              <h3 class="mt-3 font-display text-2xl font-bold tracking-tight text-ink">
                  (home_content::CONTEXT_RULES_TITLE)
              </h3>
              <p class="mt-2 text-[13.5px] leading-relaxed text-stone-ink">
                  (home_content::CONTEXT_RULES_BODY)
              </p>
              <div class="mt-4 rounded-2xl border border-ink/10 bg-cream p-3.5">
                  <p class="font-mono text-[9.5px] uppercase tracking-wider text-muted-ink">
                      (home_content::CONTEXT_RULES_CTX_LABEL)
                  </p>
                  <div id="context-lang-group" class="mt-2 flex flex-wrap gap-1.5">
                      (context_lang_chips(cx))
                  </div>
                  <div id="context-path-group" class="mt-2 flex flex-wrap gap-1.5">
                      (context_path_chips(cx))
                  </div>
              </div>
              <div class="mt-3 flex items-center justify-between font-mono text-[10.5px]">
                  <span class="text-stone-ink">(home_content::CONTEXT_RULES_MATCH_LABEL)</span>
                  <span id="context-rules-count" class="font-semibold text-brand-teal">
                      (format!("{matched} / 6"))
                  </span>
              </div>
              <div id="context-rules-list" class="code-scroll mt-2 max-h-[196px] space-y-1.5 overflow-auto pr-1">
                  for (rule, ok, reason) in &outcomes {
                      (context_rule_row(cx, rule, *ok, reason))
                  }
              </div>
              <div class="mt-4 rounded-xl bg-deep p-3.5 text-paper">
                  <div class="flex items-center justify-between font-mono text-[9.5px] text-paper/60">
                      <span>(home_content::CONTEXT_RULES_CAP_TITLE)</span>
                      <span class="text-brand-north">(home_content::CONTEXT_RULES_CAP_GATE)</span>
                  </div>
                  <div class="mt-2.5 space-y-2 font-mono text-[10px]">
                      <div>
                          <div class="flex justify-between">
                              <span class="text-paper/80">(home_content::CONTEXT_RULES_CAP_A_LABEL)</span>
                              <span class="text-brand-north">(home_content::CONTEXT_RULES_CAP_A_VAL)</span>
                          </div>
                          <div class="mt-1 h-1.5 overflow-hidden rounded-full bg-paper/10">
                              <div class="h-full w-[42.4%] rounded-full bg-brand-north"></div>
                          </div>
                      </div>
                      <div>
                          <div class="flex justify-between">
                              <span class="text-paper/80">(home_content::CONTEXT_RULES_CAP_B_LABEL)</span>
                              <span class="text-brand-north">(home_content::CONTEXT_RULES_CAP_B_VAL)</span>
                          </div>
                          <div class="mt-1 h-1.5 overflow-hidden rounded-full bg-paper/10">
                              <div class="h-full w-[41.7%] rounded-full bg-brand-north"></div>
                          </div>
                      </div>
                  </div>
                  <p class="mt-2 font-sans text-[10px] leading-snug text-paper/55">
                      (home_content::CONTEXT_RULES_CAP_NOTE)
                  </p>
              </div>
              <div class="mt-4 flex flex-wrap items-center justify-between gap-2 pt-1">
                  <span class="rounded bg-brand-amber/10 px-2 py-1 font-mono text-[9.5px] text-brand-amber">
                      (home_content::CONTEXT_RULES_PHASE5)
                  </span>
                  <button
                      type="button"
                      data-inspect="L-23"
                      class="font-display text-[12px] font-semibold text-brand-teal hover:text-ink"
                  >
                      (home_content::CONTEXT_RULES_PAUSED)
                  </button>
              </div>
          </div>
      </div>
  })
}

fn context_lang_chips(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      for value in ["rust", "nix", "shell", ""] {
          (context_lang_chip(cx, value))
      }
  })
}

fn context_lang_chip<'a>(cx: &'a Cx, value: &'static str) -> Child<'a> {
  let active = value == CONTEXT_LANG_DEFAULT;
  let label = if value.is_empty() {
    home_content::CONTEXT_RULES_NO_LANG
  } else {
    value
  };
  let class = if active {
    "rounded-md bg-brand-teal px-2 py-1 font-mono text-[10.5px] text-white transition-colors"
  } else {
    "rounded-md bg-paper px-2 py-1 font-mono text-[10.5px] text-stone-ink transition-colors hover:text-ink"
  };
  let _ = cx;
  Child::new(view! {
      <button
          type="button"
          data-context-lang=(value)
          aria-pressed=(if active { "true" } else { "false" })
          class=(class)
      >
          (label)
      </button>
  })
}

fn context_path_chips(cx: &Cx) -> Child<'_> {
  let _ = cx;
  Child::new(view! {
      for (label, value) in home_content::CONTEXT_RULES_PATH_OPTS {
          (context_path_chip(cx, label, value))
      }
  })
}

fn context_path_chip<'a>(cx: &'a Cx, label: &'static str, value: &'static str) -> Child<'a> {
  let active = value == CONTEXT_PATH_DEFAULT_VALUE;
  let class = if active {
    "rounded-md bg-ink px-2 py-1 font-mono text-[10px] text-paper transition-colors"
  } else {
    "rounded-md bg-paper px-2 py-1 font-mono text-[10px] text-stone-ink transition-colors hover:text-ink"
  };
  let _ = cx;
  Child::new(view! {
      <button
          type="button"
          data-context-path=(value)
          aria-pressed=(if active { "true" } else { "false" })
          class=(class)
      >
          (label)
      </button>
  })
}

fn context_rule_row<'a>(cx: &'a Cx, rule: &'a home_content::RuleSample, ok: bool, reason: &'a str) -> Child<'a> {
  if ok {
    Child::new(view! {
        <div class="rounded-lg border border-brand-teal/30 bg-brand-teal/[0.07] px-2.5 py-2 text-left transition-opacity">
            <div class="flex items-center justify-between gap-2">
                <span class="font-mono text-[10px] font-semibold text-brand-teal">(rule.file)</span>
                if rule.always {
                    <span class="rounded bg-brand-teal/15 px-1 py-0.5 font-mono text-[8.5px] text-brand-teal">
                        (home_content::CONTEXT_RULES_ALWAYS_BADGE)
                    </span>
                }
            </div>
            <p class="mt-0.5 text-[11.5px] leading-snug text-ink/90">(rule.summary)</p>
        </div>
    })
  } else {
    Child::new(view! {
        <div class="rounded-lg border border-transparent bg-ink/[0.03] px-2.5 py-2 text-left opacity-55 transition-opacity">
            <div class="flex items-center justify-between gap-2">
                <span class="font-mono text-[10px] font-semibold text-stone-ink">(rule.file)</span>
                if rule.always {
                    <span class="rounded bg-brand-teal/15 px-1 py-0.5 font-mono text-[8.5px] text-brand-teal">
                        (home_content::CONTEXT_RULES_ALWAYS_BADGE)
                    </span>
                }
            </div>
            <p class="mt-0.5 text-[11.5px] leading-snug text-ink/90">(reason)</p>
        </div>
    })
  }
}

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
fn context_skills_card(cx: &Cx) -> Child<'_> {
  let skill = &home_content::SKILL_SAMPLES[0];
  Child::new(view! {
      <div class="flex flex-col overflow-hidden rounded-[24px] border border-ink/12 bg-paper shadow-sm">
          <div class="h-1.5 border-t-2 border-dashed border-brand-teal"></div>
          <div class="flex flex-1 flex-col p-6">
              <div class="flex items-center justify-between">
                  <span class="font-mono text-[11px] font-semibold text-brand-teal">
                      (home_content::CONTEXT_SKILLS_KICKER)
                  </span>
                  (icon_zap(cx, "h-4 w-4 text-brand-teal"))
              </div>
              <h3 class="mt-3 font-display text-2xl font-bold tracking-tight text-ink">
                  (home_content::CONTEXT_SKILLS_TITLE)
              </h3>
              <p class="mt-2 text-[13.5px] leading-relaxed text-stone-ink">
                  (home_content::CONTEXT_SKILLS_BODY_A){" "}
                  <code class="font-mono text-[11.5px] text-ink">(home_content::CONTEXT_SKILLS_BODY_PATH)</code>
                  (home_content::CONTEXT_SKILLS_BODY_B)
              </p>
              <div class="mt-4 grid grid-cols-2 gap-2">
                  for skill_item in &home_content::SKILL_SAMPLES {
                      (context_skill_button(cx, skill_item))
                  }
              </div>
              <div class="mt-3 rounded-2xl border border-ink/10 bg-cream p-4">
                  <p id="context-skill-path" class="font-mono text-[10px] leading-snug text-brand-teal">(skill.path)</p>
                  <p class="mt-2 text-[12px] leading-snug text-stone-ink">
                      <strong class="font-semibold text-ink">(home_content::CONTEXT_SKILLS_WHEN)</strong>
                      {" "}
                      <span id="context-skill-description">(skill.description)</span>
                  </p>
                  <div id="context-skill-idle" class="mt-3 border-t border-ink/10 pt-3 text-[12px] text-muted-ink">
                      (home_content::CONTEXT_SKILLS_IDLE)
                  </div>
                  <div id="context-skill-source" hidden="" class="mt-3 rounded-xl border border-brand-teal/25 bg-brand-teal/[0.05] p-3">
                      <p class="flex items-center gap-1.5 font-mono text-[10px] font-semibold text-brand-teal">
                          (icon_check(cx, "h-3 w-3"))
                          (home_content::CONTEXT_SKILLS_SRC_HEAD)
                      </p>
                      <ul id="context-skill-lines" class="mt-2 space-y-1.5 text-[12px] leading-snug text-ink/90">
                          for line in skill.lines {
                              <li class="flex gap-1.5">
                                  <span class="text-brand-teal">"·"</span>
                                  <span>(line)</span>
                              </li>
                          }
                      </ul>
                      <a
                          id="context-skill-gh"
                          href=(skill.github_url)
                          target="_blank"
                          rel="noreferrer"
                          class="mt-2.5 inline-flex items-center gap-1 font-mono text-[10px] text-brand-teal underline underline-offset-2 hover:text-ink"
                      >
                          (home_content::CONTEXT_SKILLS_GH)
                          (icon_arrow_up_right(cx, "h-3 w-3"))
                      </a>
                  </div>
                  <div id="context-skill-secrets" hidden="" role="status" class="mt-3 rounded-xl border border-brand-amber/35 bg-brand-amber/[0.08] p-3">
                      <p class="flex items-center gap-1.5 font-mono text-[10px] font-bold text-brand-amber">
                          (icon_circle_slash(cx, "h-3.5 w-3.5"))
                          (home_content::CONTEXT_SKILLS_SECRETS_HEAD)
                      </p>
                      <p class="mt-1.5 text-[12px] leading-relaxed text-ink/90">
                          (home_content::CONTEXT_SKILLS_SECRETS_A){" "}
                          <strong>(home_content::CONTEXT_SKILLS_SECRETS_STRONG)</strong>
                          (home_content::CONTEXT_SKILLS_SECRETS_B)
                      </p>
                      <p class="mt-2 font-mono text-[10px] text-stone-ink">
                          (home_content::CONTEXT_SKILLS_SECRETS_META)
                      </p>
                  </div>
              </div>
              <div class="mt-3 grid grid-cols-2 gap-2">
                  <button
                      id="context-skill-read-btn"
                      type="button"
                      aria-pressed="false"
                      class="inline-flex items-center justify-center gap-1.5 rounded-xl bg-deep px-3 py-2.5 font-display text-[12px] font-semibold text-paper transition-colors hover:bg-brand-teal"
                  >
                      (icon_search(cx, "h-3.5 w-3.5"))
                      (home_content::CONTEXT_SKILLS_READ_SRC)
                  </button>
                  <button
                      id="context-skill-secrets-btn"
                      type="button"
                      aria-pressed="false"
                      class="inline-flex items-center justify-center gap-1.5 rounded-xl border border-ink/20 bg-cream px-3 py-2.5 font-display text-[12px] font-semibold text-ink transition-colors hover:border-brand-amber hover:text-brand-amber"
                  >
                      (icon_key_round(cx, "h-3.5 w-3.5"))
                      (home_content::CONTEXT_SKILLS_RESOLVE)
                  </button>
              </div>
              <div class="mt-auto flex flex-wrap items-center justify-between gap-2 pt-4">
                  <span class="font-mono text-[10px] text-brand-amber">(home_content::CONTEXT_SKILLS_OPEN)</span>
                  <button
                      type="button"
                      data-inspect="query:skill"
                      class="font-display text-[12px] font-semibold text-brand-teal hover:text-ink"
                  >
                      (home_content::CONTEXT_SKILLS_EVIDENCE)
                  </button>
              </div>
          </div>
      </div>
  })
}

fn context_skill_button<'a>(cx: &'a Cx, skill: &'static home_content::SkillSample) -> Child<'a> {
  let active = skill.id == home_content::SKILL_SAMPLES[0].id;
  let class = if active {
    "rounded-xl bg-ink px-3 py-2.5 text-left font-mono text-[11.5px] font-semibold text-paper transition-colors"
  } else {
    "rounded-xl border border-ink/12 bg-cream px-3 py-2.5 text-left font-mono text-[11.5px] font-semibold text-ink transition-colors hover:bg-sand"
  };
  let sub_class = if active {
    "mt-0.5 block font-mono text-[9.5px] font-normal text-brand-north"
  } else {
    "mt-0.5 block font-mono text-[9.5px] font-normal text-muted-ink"
  };
  let _ = cx;
  Child::new(view! {
      <button
          type="button"
          data-context-skill=(skill.id)
          aria-pressed=(if active { "true" } else { "false" })
          class=(class)
      >
          (skill.title)
          <span class=(sub_class)>(format!("v{} · {}", skill.version, skill.status))</span>
      </button>
  })
}

fn context_fine_print(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <div class="mt-6 overflow-hidden rounded-2xl border border-ink/12 bg-paper">
          <details class="group">
              <summary class="flex cursor-pointer list-none items-center justify-between gap-4 px-5 py-4 font-display text-[14px] font-semibold text-ink transition-colors hover:bg-ink/[0.03] sm:px-6">
                  <span class="flex items-center gap-2.5">
                      (icon_lock(cx, "h-4 w-4 text-brand-teal"))
                      (home_content::CONTEXT_FINE_SUMMARY)
                  </span>
                  <span class="font-mono text-[11px] text-brand-teal group-open:hidden">(home_content::CONTEXT_FINE_OPEN)</span>
                  <span class="hidden font-mono text-[11px] text-muted-ink group-open:inline group-open:text-brand-teal">(home_content::CONTEXT_FINE_CLOSE)</span>
              </summary>
              <div class="grid grid-cols-1 gap-6 border-t border-ink/10 px-5 py-5 text-[13px] leading-relaxed text-stone-ink sm:px-6 md:grid-cols-3">
                  <div>
                      <p class="font-semibold text-ink">(home_content::CONTEXT_FINE_1_TITLE)</p>
                      <p class="mt-1.5">
                          (home_content::CONTEXT_FINE_1_A){" "}
                          <code class="font-mono text-[12px] text-ink">(home_content::CONTEXT_FINE_1_CODE)</code>{" "}
                          (home_content::CONTEXT_FINE_1_B)
                      </p>
                  </div>
                  <div>
                      <p class="font-semibold text-ink">(home_content::CONTEXT_FINE_2_TITLE)</p>
                      <p class="mt-1.5">
                          (home_content::CONTEXT_FINE_2_A)
                          {" "}
                          <code class="font-mono text-[12px] text-ink">(home_content::CONTEXT_FINE_2_CODE_A)</code>
                          {" "}
                          (home_content::CONTEXT_FINE_2_B)
                          <code class="font-mono text-[12px]">(home_content::CONTEXT_FINE_2_CODES[0])</code>
                          <span>", "</span>
                          <code class="font-mono text-[12px]">(home_content::CONTEXT_FINE_2_CODES[1])</code>
                          <span>", "</span>
                          <code class="font-mono text-[12px]">(home_content::CONTEXT_FINE_2_CODES[2])</code>
                          (home_content::CONTEXT_FINE_2_C)
                      </p>
                  </div>
                  <div>
                      <p class="font-semibold text-ink">(home_content::CONTEXT_FINE_3_TITLE)</p>
                      <p class="mt-1.5">
                          <code class="font-mono text-[12px] text-ink">(home_content::CONTEXT_FINE_3_CODE)</code>{" "}
                          (home_content::CONTEXT_FINE_3_A){" "}
                          <a
                              href=(home_content::CONTEXT_FINE_3_URL)
                              target="_blank"
                              rel="noreferrer"
                              class="font-semibold text-brand-teal underline underline-offset-2"
                          >
                              (home_content::CONTEXT_FINE_3_LINK)
                          </a>
                      </p>
                  </div>
              </div>
          </details>
      </div>
  })
}

fn icon_arrow_up_right<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M7 7h10v10"></path>
          <path d="M7 17 17 7"></path>
      </svg>
  })
}

fn icon_book_open<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M12 7v14"></path>
          <path d="M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 0 8 0h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1Z"></path>
      </svg>
  })
}

fn icon_circle_slash<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <circle cx="12" cy="12" r="10"></circle>
          <path d="m4.9 4.9 14.2 14.2"></path>
      </svg>
  })
}

fn icon_compass<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <circle cx="12" cy="12" r="10"></circle>
          <path d="m16.24 7.76-2.12 6.36-6.36 2.12 2.12-6.36 6.36-2.12z"></path>
      </svg>
  })
}

fn icon_key_round<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z"></path>
          <circle cx="16.5" cy="7.5" r=".5"></circle>
      </svg>
  })
}

fn icon_search<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <circle cx="11" cy="11" r="8"></circle>
          <path d="m21 21-4.3-4.3"></path>
      </svg>
  })
}

fn icon_zap<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M4 14a1 1 0 0 0 1 1h4"></path>
          <path d="M13 15l-3-3"></path>
          <path d="M13 2 3 14h9l-1 8 10-12h-9l1-8z"></path>
      </svg>
  })
}

fn ledger_bucket_meta(bucket: &str) -> (&'static str, &'static str) {
  for (key, label, definition) in &home_content::LEDGER_BUCKET_LABELS {
    if *key == bucket {
      return (label, definition);
    }
  }
  ("", "")
}

fn ledger_category_label(category: &str) -> &'static str {
  for (key, label) in &home_content::LEDGER_CATEGORY_LABELS {
    if *key == category {
      return label;
    }
  }
  ""
}

fn ledger_demo(ref_: &str) -> Option<(&'static str, &'static str)> {
  for (demo_ref, label, target) in &home_content::LEDGER_DEMOS {
    if *demo_ref == ref_ {
      return Some((label, target));
    }
  }
  None
}

fn ledger_data_json() -> String {
  let mut parts: Vec<String> = Vec::new();
  for item in &home_content::LEDGER_ITEMS {
    let keywords: Vec<String> = item
      .keywords
      .iter()
      .map(|kw| format!("\"{}\"", anatomy_json_escape(kw)))
      .collect();
    let sources: Vec<String> = item
      .sources
      .iter()
      .map(|(label, url)| {
        format!(
          "{{\"label\":\"{}\",\"url\":\"{}\"}}",
          anatomy_json_escape(label),
          anatomy_json_escape(url)
        )
      })
      .collect();
    parts.push(format!(
      "{{\"ref\":\"{}\",\"bucket\":\"{}\",\"sublabel\":\"{}\",\"category\":\"{}\",\"title\":\"{}\",\"summary\":\"{}\",\"boundary\":\"{}\",\"keywords\":[{}],\"sources\":[{}]}}",
      anatomy_json_escape(item.ref_),
      anatomy_json_escape(item.bucket),
      anatomy_json_escape(item.sublabel),
      anatomy_json_escape(item.category),
      anatomy_json_escape(item.title),
      anatomy_json_escape(item.summary),
      anatomy_json_escape(item.boundary),
      keywords.join(","),
      sources.join(","),
    ));
  }
  format!("[{}]", parts.join(","))
}

fn ledger_demo_json() -> String {
  let mut parts: Vec<String> = Vec::new();
  for (demo_ref, label, target) in &home_content::LEDGER_DEMOS {
    parts.push(format!(
      "{{\"ref\":\"{}\",\"label\":\"{}\",\"target\":\"{}\"}}",
      anatomy_json_escape(demo_ref),
      anatomy_json_escape(label),
      anatomy_json_escape(target),
    ));
  }
  format!("[{}]", parts.join(","))
}

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
fn home_ledger_section(cx: &Cx) -> Child<'_> {
  let data_json = ledger_data_json();
  let demo_json = ledger_demo_json();
  let total_count = home_content::LEDGER_ITEMS.len();
  Child::new(view! {
      <section id="ledger" class="reveal bg-cream pb-24 lg:pb-32">
          <div class="mx-auto max-w-[1320px] px-5 sm:px-8 lg:px-10">
              <div class="border-t-2 border-ink pt-10">
                  <div class="flex flex-wrap items-center justify-between gap-3">
                      <p class="font-mono text-[11px] uppercase tracking-[0.18em] text-brand-teal">
                          (home_content::LEDGER_EYEBROW)
                      </p>
                      <div class="flex flex-wrap items-center gap-2 font-mono text-[10px] text-muted-ink">
                          <span class="rounded-full border border-ink/15 bg-paper px-2.5 py-1">
                              (home_content::LEDGER_SNAP_A)
                          </span>
                          <span class="rounded-full border border-brand-teal/25 bg-brand-teal/[0.06] px-2.5 py-1 text-brand-teal">
                              (home_content::LEDGER_SNAP_B)
                          </span>
                      </div>
                  </div>
                  <div class="mt-5 grid grid-cols-1 items-end gap-8 lg:grid-cols-12">
                      <div class="lg:col-span-7">
                          <h2 class="font-display text-[2.6rem] font-bold leading-[1.02] tracking-[-0.045em] text-ink sm:text-6xl lg:text-[4.3rem]">
                              (home_content::LEDGER_TITLE_A){" "}
                              <span class="block font-serif font-normal italic tracking-[-0.01em] text-brand-teal">
                                  (home_content::LEDGER_TITLE_B)
                              </span>
                          </h2>
                      </div>
                      <div class="lg:col-span-5">
                          <p class="text-[15.5px] leading-relaxed text-stone-ink">
                              (home_content::LEDGER_INTRO_A){" "}
                              <strong class="font-semibold text-ink">(home_content::LEDGER_INTRO_STRONG_A)</strong>{" "}
                              (home_content::LEDGER_INTRO_B){" "}
                              <strong class="font-semibold text-ink">(home_content::LEDGER_INTRO_STRONG_B)</strong>
                              (home_content::LEDGER_INTRO_C)
                          </p>
                      </div>
                  </div>
              </div>
              <div class="mt-10 grid grid-cols-1 gap-4 md:grid-cols-3">
                  for lane in [("working", "border-t-brand-teal", "bg-brand-teal text-white"), ("fixture", "border-t-brand-amber", "bg-brand-amber text-white"), ("notshipped", "border-t-ink", "bg-ink text-paper")] {
                      (ledger_lane(cx, lane.0, lane.1, lane.2))
                  }
              </div>
              <div class="mt-6 rounded-2xl border border-ink/12 bg-paper p-4 sm:p-5">
                  <div class="flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
                      <label class="relative flex min-w-0 flex-1 items-center">
                          (icon_search(cx, "pointer-events-none absolute left-3.5 h-4 w-4 text-muted-ink"))
                          <span class="sr-only">(home_content::LEDGER_SEARCH_LABEL)</span>
                          <input
                              id="ledger-search"
                              type="search"
                              placeholder=(home_content::LEDGER_SEARCH_PLACEHOLDER)
                              class="w-full rounded-xl border border-ink/12 bg-cream py-2.5 pl-10 pr-4 text-[13.5px] text-ink placeholder:text-muted-ink/80 focus:border-brand-teal focus:outline-none"
                           />
                      </label>
                      <div role="group" aria-label=(home_content::LEDGER_LANE_GROUP_LABEL) class="flex flex-wrap items-center gap-1 rounded-xl bg-cream p-1">
                          for (key, label) in home_content::LEDGER_BUCKET_OPTS {
                              (ledger_bucket_opt(cx, key, label))
                          }
                      </div>
                  </div>
                  <div class="mt-3 flex flex-wrap items-center justify-between gap-3">
                      <div class="flex flex-wrap gap-1.5">
                          for (key, label) in home_content::LEDGER_CATEGORY_LABELS {
                              (ledger_category_chip(cx, key, label))
                          }
                      </div>
                      <div class="flex items-center gap-3 font-mono text-[11px]">
                          <span class="text-muted-ink">
                              <span id="ledger-shown-count">(format!("{total_count}"))</span>
                              {" "}
                              (home_content::LEDGER_SHOWN_OF)
                              {" "}
                              (format!("{total_count}"))
                              {" "}
                              (home_content::LEDGER_SHOWN)
                          </span>
                          <button
                              id="ledger-expand-btn"
                              type="button"
                              class="text-brand-teal underline decoration-brand-teal/30 underline-offset-4 hover:text-ink"
                          >
                              (home_content::LEDGER_EXPAND)
                          </button>
                          <button
                              id="ledger-reset-btn"
                              type="button"
                              hidden=""
                              class="inline-flex items-center gap-1 text-brand-amber hover:text-ink"
                          >
                              (icon_filter_x(cx, "h-3 w-3"))
                              (home_content::LEDGER_RESET)
                          </button>
                      </div>
                  </div>
              </div>
              <div class="hidden grid-cols-12 gap-4 border-b border-ink/20 px-4 pb-2 pt-6 font-mono text-[10px] uppercase tracking-[0.14em] text-muted-ink lg:grid">
                  <div class="col-span-1">(home_content::LEDGER_COL_REF)</div>
                  <div class="col-span-3">(home_content::LEDGER_COL_TITLE)</div>
                  <div class="col-span-2">(home_content::LEDGER_COL_CLASS)</div>
                  <div class="col-span-6">(home_content::LEDGER_COL_SCOPE)</div>
              </div>
              <div id="ledger-results" class="scroll-mt-24 divide-y divide-ink/12 border-b border-ink/15">
                  for item in &home_content::LEDGER_ITEMS {
                      (ledger_row(cx, item))
                  }
                  <div id="ledger-empty" hidden="" class="py-16 text-center">
                      <p class="font-display text-xl font-semibold text-ink">
                          (home_content::LEDGER_EMPTY_TITLE)
                      </p>
                      <p class="mt-2 text-sm text-stone-ink">
                          (home_content::LEDGER_EMPTY_A)
                          {" "}
                          (format!("{total_count}"))
                          {" "}
                          (home_content::LEDGER_EMPTY_B)
                      </p>
                      <button
                          id="ledger-empty-reset"
                          type="button"
                          class="mt-5 rounded-full bg-deep px-5 py-2.5 font-display text-sm font-semibold text-paper hover:bg-brand-teal"
                      >
                          (home_content::LEDGER_EMPTY_CTA)
                      </button>
                  </div>
              </div>
              <div class="mt-8 grid grid-cols-1 gap-4 lg:grid-cols-12">
                  (ledger_provenance(cx))
                  <div class="rounded-2xl border border-ink/12 bg-paper p-5 lg:col-span-5">
                      <p class="font-mono text-[10px] uppercase tracking-[0.16em] text-muted-ink">
                          (home_content::LEDGER_SOURCES_TITLE)
                      </p>
                      <div class="mt-3 flex flex-wrap gap-2">
                          for (label, url) in home_content::LEDGER_SOURCE_LINKS {
                              <a
                                  href=(url)
                                  target="_blank"
                                  rel="noreferrer"
                                  class="inline-flex items-center gap-1.5 rounded-lg border border-ink/15 bg-cream px-3 py-1.5 font-mono text-[11px] text-ink transition-colors hover:border-brand-teal hover:text-brand-teal"
                              >
                                  (label)
                                  (icon_external_link(cx, "h-3 w-3"))
                              </a>
                          }
                      </div>
                  </div>
              </div>
              <div class="dark-surface mt-8 overflow-hidden rounded-3xl bg-deep p-7 text-paper sm:p-10">
                  <div class="grid grid-cols-1 items-center gap-6 lg:grid-cols-12">
                      <div class="lg:col-span-8">
                          <p class="font-serif text-2xl italic leading-snug text-paper sm:text-[2rem]">
                              (home_content::LEDGER_QUOTE)
                          </p>
                          <p class="mt-3 font-mono text-[10.5px] uppercase tracking-wider text-paper/50">
                              (home_content::LEDGER_QUOTE_META)
                          </p>
                      </div>
                      <div class="flex flex-wrap gap-2 lg:col-span-4 lg:justify-end">
                          <button
                              id="ledger-show-all"
                              type="button"
                              class="rounded-full bg-brand-north px-4 py-2.5 font-display text-[12.5px] font-semibold text-deep transition-opacity hover:opacity-90"
                          >
                              (home_content::LEDGER_SHOW_ALL)
                              {" "}
                              (format!("{total_count}"))
                              {" "}
                              (home_content::LEDGER_SHOW_ALL_B)
                          </button>
                          <a
                              href="#run"
                              class="inline-flex items-center gap-1.5 rounded-full border border-paper/25 px-4 py-2.5 font-display text-[12.5px] font-medium text-paper hover:bg-paper/10"
                          >
                              (home_content::LEDGER_RUN_YOURSELF)
                              (icon_arrow_down_right(cx, "h-3.5 w-3.5"))
                          </a>
                      </div>
                  </div>
              </div>
              <script id="ledger-data" type="application/json">(data_json)</script>
              <script id="ledger-demo-data" type="application/json">(demo_json)</script>
          </div>
      </section>
  })
}

fn ledger_lane<'a>(cx: &'a Cx, bucket: &'static str, accent: &'static str, badge: &'static str) -> Child<'a> {
  let count = home_content::LEDGER_ITEMS.iter().filter(|i| i.bucket == bucket).count();
  let (label, definition) = ledger_bucket_meta(bucket);
  let line = match bucket {
    "working" => home_content::LEDGER_LANE_LINE[0],
    "fixture" => home_content::LEDGER_LANE_LINE[1],
    _ => home_content::LEDGER_LANE_LINE[2],
  };
  let _ = cx;
  Child::new(view! {
      <button
          type="button"
          data-ledger-lane=(bucket)
          aria-pressed="false"
          class=(format!("group relative overflow-hidden rounded-2xl border border-t-4 border-x-ink/12 border-b-ink/12 bg-paper p-5 text-left transition-all hover:-translate-y-0.5 hover:border-x-ink/30 hover:border-b-ink/30 sm:p-6 {accent}"))
      >
          <div class="flex items-start justify-between">
              <div>
                  <span class="font-display text-5xl font-bold tracking-[-0.05em] text-ink">
                      (format!("{count}"))
                  </span>
                  <span class="ml-1.5 font-mono text-xs text-muted-ink">(home_content::LEDGER_LANE_ENTRIES)</span>
              </div>
              <span class=(format!("rounded-full px-2.5 py-1 font-mono text-[9.5px] font-semibold uppercase tracking-wider opacity-80 {badge}"))>
                  <span data-ledger-lane-badge="">(line)</span>
              </span>
          </div>
          <h3 class="mt-3 font-display text-xl font-bold tracking-tight text-ink">(label)</h3>
          <p class="mt-2 text-[13px] leading-relaxed text-stone-ink">(definition)</p>
      </button>
  })
}

fn ledger_bucket_opt<'a>(cx: &'a Cx, key: &'static str, label: &'static str) -> Child<'a> {
  let active = key == "all";
  let class = if active {
    "rounded-lg bg-ink px-3 py-1.5 font-display text-[12px] font-semibold text-paper transition-colors"
  } else {
    "rounded-lg px-3 py-1.5 font-display text-[12px] font-semibold text-stone-ink transition-colors hover:text-ink"
  };
  let _ = cx;
  Child::new(view! {
      <button
          type="button"
          data-ledger-bucket=(key)
          aria-pressed=(if active { "true" } else { "false" })
          class=(class)
      >
          (label)
      </button>
  })
}

fn ledger_category_chip<'a>(cx: &'a Cx, key: &'static str, label: &'static str) -> Child<'a> {
  let active = key == "all";
  let class = if active {
    "rounded-full bg-brand-teal px-3 py-1.5 font-display text-[12px] font-medium text-white transition-colors"
  } else {
    "rounded-full bg-ink/[0.04] px-3 py-1.5 font-display text-[12px] font-medium text-stone-ink transition-colors hover:bg-ink/10 hover:text-ink"
  };
  let _ = cx;
  Child::new(view! {
      <button
          type="button"
          data-ledger-category=(key)
          aria-pressed=(if active { "true" } else { "false" })
          class=(class)
      >
          (label)
      </button>
  })
}

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
fn ledger_row<'a>(cx: &'a Cx, item: &'static home_content::LedgerItem) -> Child<'a> {
  let badge_style = match item.bucket {
    "working" => "bg-brand-teal/12 text-brand-teal border-brand-teal/30",
    "fixture" => "bg-brand-amber/10 text-brand-amber border-brand-amber/30",
    _ => "bg-ink/[0.06] text-ink border-ink/20",
  };
  let dot_class = match item.bucket {
    "working" => "h-2 w-2 shrink-0 rounded-full bg-brand-teal",
    "fixture" => "h-2 w-2 shrink-0 rounded-full border border-brand-amber bg-brand-amber/35",
    _ => "h-2 w-2 shrink-0 rounded-full border border-ink/70 bg-transparent",
  };
  let limit_border = match item.bucket {
    "working" => "border-brand-teal/40",
    "fixture" => "border-brand-amber/50",
    _ => "border-ink/30",
  };
  let demo = ledger_demo(item.ref_);
  let category_label = ledger_category_label(item.category);
  let sources_count = item.sources.len();
  Child::new(view! {
      <article
          data-ledger-ref=(item.ref_)
          data-ledger-bucket=(item.bucket)
          data-ledger-category=(item.category)
          class="px-4 py-5 transition-colors duration-500 hover:bg-paper sm:px-5 lg:grid lg:grid-cols-12 lg:gap-4"
      >
          <div class="flex items-center justify-between lg:col-span-1 lg:block">
              <span class="font-mono text-xs font-semibold text-muted-ink">(item.ref_)</span>
              <span class="font-mono text-[10px] text-muted-ink lg:mt-2 lg:block">(category_label)</span>
          </div>
          <div class="mt-2 lg:col-span-3 lg:mt-0">
              <h3 class="font-display text-[16px] font-semibold leading-snug tracking-tight text-ink">
                  (item.title)
              </h3>
              <div class="mt-2 flex flex-wrap items-center gap-2 lg:hidden">
                  <span class=(format!("inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 font-mono text-[9.5px] font-semibold uppercase tracking-wider {badge_style}"))>
                      <span class=(dot_class)></span>
                      (item.sublabel)
                  </span>
              </div>
          </div>
          <div class="hidden lg:col-span-2 lg:block">
              <span class=(format!("inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-center font-mono text-[9.5px] font-semibold leading-tight {badge_style}"))>
                  <span class=(dot_class)></span>
                  (item.sublabel)
              </span>
          </div>
          <div class="mt-3 lg:col-span-6 lg:mt-0">
              <p class="text-[13.5px] leading-relaxed text-ink/90">(item.summary)</p>
              <div class=(format!("mt-2.5 border-l-2 pl-3 {limit_border}"))>
                  <p class="text-[12.5px] leading-relaxed text-stone-ink">
                      <strong class="font-semibold text-ink">(home_content::LEDGER_LINE_HERE)</strong>
                      {" "}
                      (item.boundary)
                  </p>
              </div>
              <div class="mt-3 flex flex-wrap items-center gap-4">
                  <button
                      type="button"
                      data-ledger-toggle=(item.ref_)
                      aria-expanded="false"
                      class="inline-flex items-center gap-1 font-mono text-[10.5px] font-medium text-brand-teal hover:text-ink"
                  >
                      (icon_chevron_down(cx, "h-3.5 w-3.5 transition-transform"))
                      <span data-ledger-toggle-label="">
                          (format!("{} ({sources_count})", home_content::LEDGER_SOURCES_LABEL))
                      </span>
                  </button>
                  if let Some((_, target)) = demo {
                      <a
                          href=(format!("#{target}"))
                          class="inline-flex items-center gap-1 font-mono text-[10.5px] text-stone-ink underline decoration-ink/20 underline-offset-4 hover:text-brand-teal"
                      >
                          (if target == "run" { home_content::LEDGER_DEMO_SEE_BELOW } else { home_content::LEDGER_DEMO_TRY_PAGE })
                          (icon_arrow_up_right(cx, "h-3 w-3"))
                      </a>
                  }
              </div>
              <div data-ledger-sources=(item.ref_) class="accordion-grid">
                  <div class="accordion-inner">
                      <div class="mt-3 flex flex-wrap items-center gap-2 rounded-xl bg-ink/[0.035] p-3">
                          for (label, url) in item.sources {
                              <a
                                  href=(url)
                                  target="_blank"
                                  rel="noreferrer"
                                  class="inline-flex items-center gap-1.5 rounded-md border border-ink/12 bg-cream px-2.5 py-1 font-mono text-[10.5px] text-ink transition-colors hover:border-brand-teal hover:text-brand-teal"
                              >
                                  (label)
                                  (icon_external_link(cx, "h-3 w-3 text-muted-ink"))
                              </a>
                          }
                          if let Some((demo_label, target)) = demo {
                              <a
                                  href=(format!("#{target}"))
                                  class="ml-auto font-display text-[11.5px] font-semibold text-brand-teal hover:text-ink"
                              >
                                  (demo_label)
                                  {" "}
                                  (if target == "run" { "↓" } else { "↑" })
                              </a>
                          }
                      </div>
                  </div>
              </div>
          </div>
      </article>
  })
}

fn ledger_provenance(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <details class="group rounded-2xl border border-ink/12 bg-paper lg:col-span-7">
          <summary class="flex cursor-pointer list-none items-center justify-between gap-3 px-5 py-4 font-display text-[14px] font-semibold text-ink hover:bg-ink/[0.03]">
              <span class="flex items-center gap-2">
                  (icon_info(cx, "h-4 w-4 text-brand-teal"))
                  (home_content::LEDGER_PROV_SUMMARY)
              </span>
              (icon_chevron_down(cx, "h-4 w-4 text-muted-ink transition-transform group-open:rotate-180"))
          </summary>
          <div class="space-y-3 border-t border-ink/10 px-5 py-4 text-[13px] leading-relaxed text-stone-ink">
              <p>
                  <strong class="text-ink">(home_content::LEDGER_PROV_1_STRONG)</strong>
                  {" "}
                  (home_content::LEDGER_PROV_1)
              </p>
              <p>
                  <strong class="text-ink">(home_content::LEDGER_PROV_2_STRONG)</strong>
                  {" "}
                  (home_content::LEDGER_PROV_2_A)
                  {" "}
                  <code class="font-mono text-xs">"VAULT_ROOT"</code>
                  (home_content::LEDGER_PROV_2_B)
              </p>
              <p>(home_content::LEDGER_PROV_3)</p>
          </div>
      </details>
  })
}

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
fn home_proposal_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section id="proposal-mock" aria-labelledby="proposal-heading" class="reveal bg-cream pb-20 pt-16 lg:pb-24 lg:pt-20">
          <div class="mx-auto max-w-[1320px] px-5 sm:px-8 lg:px-10">
              <div class="overflow-hidden rounded-[28px] border border-ink/12 bg-sand/55">
                  <div class="grid grid-cols-1 items-center lg:grid-cols-12">
                      <div class="p-6 sm:p-10 lg:col-span-5">
                          <span class="inline-flex items-center gap-2 rounded-full border border-brand-amber/30 bg-brand-amber/10 px-3 py-1 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-brand-amber">
                              (home_content::PROPOSAL_BADGE)
                          </span>
                          <h3 id="proposal-heading" class="mt-4 font-display text-3xl font-bold leading-tight tracking-[-0.035em] text-ink sm:text-4xl">
                              (home_content::PROPOSAL_TITLE_A)
                              <br/>
                              <span class="font-serif font-normal italic tracking-normal text-brand-teal">
                                  (home_content::PROPOSAL_TITLE_B)
                              </span>
                          </h3>
                          <p class="mt-4 text-[14.5px] leading-relaxed text-stone-ink">
                              (home_content::PROPOSAL_BODY_A)
                              {" "}
                              <strong class="font-semibold text-ink">(home_content::PROPOSAL_BODY_STRONG)</strong>
                              (home_content::PROPOSAL_BODY_B)
                          </p>
                          <div class="mt-6 flex flex-wrap items-center gap-4">
                              <button
                                  type="button"
                                  data-inspect="L-17"
                                  class="rounded-full bg-ink px-4 py-2.5 font-display text-[13px] font-semibold text-paper transition-colors hover:bg-brand-teal"
                              >
                                  (home_content::PROPOSAL_LEDGER_CTA)
                              </button>
                              <a
                                  href=(home_content::AGENT_WRITE_PATH_URL)
                                  target="_blank"
                                  rel="noreferrer"
                                  class="inline-flex items-center gap-1 font-mono text-[11px] font-medium text-brand-teal underline decoration-brand-teal/30 underline-offset-4 hover:text-ink"
                              >
                                  (home_content::PROPOSAL_DESIGN_NOTE)
                              </a>
                          </div>
                      </div>
                      <div class="p-5 sm:p-8 lg:col-span-7 lg:pl-0">
                          <div class="dark-surface overflow-hidden rounded-2xl bg-deep text-paper shadow-xl ring-1 ring-ink/20">
                              <div class="flex flex-wrap items-center justify-between gap-2 border-b border-paper/10 px-5 py-3.5">
                                  <span class="inline-flex items-center gap-2 font-mono text-[11px] text-paper/75">
                                      (icon_git_pull_request(cx, "h-4 w-4 text-brand-north"))
                                      (home_content::PROPOSAL_MOCK_TITLE)
                                  </span>
                                  <span class="rounded bg-brand-gold/15 px-2 py-0.5 font-mono text-[9.5px] uppercase tracking-wider text-brand-gold">
                                      (home_content::PROPOSAL_MOCK_BADGE)
                                  </span>
                              </div>
                              <div class="px-5 pt-4">
                                  <p class="text-[13px] text-paper/80">
                                      <strong class="font-semibold text-paper">(home_content::PROPOSAL_MOCK_SUGGEST_A)</strong>
                                      {" "}
                                      (home_content::PROPOSAL_MOCK_SUGGEST_B)
                                  </p>
                              </div>
                              <div class="m-5 overflow-x-auto rounded-xl border border-paper/10 bg-[#101816] p-4 font-mono text-[11.5px] leading-relaxed sm:text-[12.5px]">
                                  <p class="text-paper/40">(home_content::PROPOSAL_DIFF_A)</p>
                                  <p class="text-paper/40">(home_content::PROPOSAL_DIFF_B)</p>
                                  <p class="mt-2 text-paper/75">(home_content::PROPOSAL_DIFF_CTX)</p>
                                  <p class="rounded bg-brand-north/10 px-1 text-brand-north">(home_content::PROPOSAL_DIFF_ADD)</p>
                              </div>
                              <div class="flex flex-wrap items-center justify-between gap-3 border-t border-paper/10 px-5 py-4">
                                  <div class="flex items-center gap-2">
                                      <button
                                          type="button"
                                          disabled=""
                                          title=(home_content::PROPOSAL_NOT_LIVE_TITLE)
                                          class="cursor-not-allowed rounded-lg bg-brand-teal/30 px-4 py-2 font-display text-[12px] font-semibold text-paper/45"
                                      >
                                          (home_content::PROPOSAL_APPROVE)
                                      </button>
                                      <button
                                          type="button"
                                          disabled=""
                                          title=(home_content::PROPOSAL_NOT_LIVE_TITLE)
                                          class="cursor-not-allowed rounded-lg border border-paper/10 px-4 py-2 font-display text-[12px] font-semibold text-paper/30"
                                      >
                                          (home_content::PROPOSAL_REJECT)
                                      </button>
                                  </div>
                                  <span class="font-mono text-[10px] text-paper/50">
                                      (home_content::PROPOSAL_NOT_LIVE)
                                  </span>
                              </div>
                          </div>
                      </div>
                  </div>
              </div>
          </div>
      </section>
  })
}

fn quickstart_data_json() -> String {
  let mut parts: Vec<String> = Vec::new();
  for tab in &home_content::QUICKSTART_TABS {
    let lines: Vec<String> = tab
      .lines
      .iter()
      .map(|line| {
        format!(
          "{{\"text\":\"{}\",\"comment\":{}}}",
          anatomy_json_escape(line.text),
          line.comment
        )
      })
      .collect();
    parts.push(format!(
      "{{\"id\":\"{}\",\"label\":\"{}\",\"lines\":[{}],\"copyValue\":\"{}\",\"note\":\"{}\",\"warning\":{}}}",
      anatomy_json_escape(tab.id),
      anatomy_json_escape(tab.label),
      lines.join(","),
      anatomy_json_escape(tab.copy_value),
      anatomy_json_escape(tab.note),
      tab.warning,
    ));
  }
  format!("[{}]", parts.join(","))
}

fn quickstart_display_line(line: &home_content::QuickStartLine) -> &str {
  if line.comment {
    line
      .text
      .strip_prefix("# ")
      .unwrap_or_else(|| line.text.strip_prefix('#').unwrap_or(line.text))
  } else {
    line.text
  }
}

#[allow(clippy::too_many_lines)] // layout declaration; length tracks the design, not logic
fn home_quickstart_section(cx: &Cx) -> Child<'_> {
  let data_json = quickstart_data_json();
  let default_tab = &home_content::QUICKSTART_TABS[0];
  Child::new(view! {
      <section id="run" class="dark-surface survey-grid-dark reveal relative bg-deep text-paper">
          <div aria-hidden="true" class="pointer-events-none absolute inset-0 bg-[radial-gradient(circle_at_14%_18%,rgba(245,208,120,0.08),transparent_42%),radial-gradient(circle_at_88%_40%,rgba(103,232,249,0.08),transparent_45%)]"></div>
          <div class="relative mx-auto max-w-[1320px] px-5 pt-24 sm:px-8 lg:px-10 lg:pt-32">
              <p class="font-mono text-[11px] uppercase tracking-[0.18em] text-brand-north">
                  (home_content::QUICKSTART_EYEBROW)
              </p>
              <div class="mt-6 grid grid-cols-1 items-start gap-12 lg:grid-cols-12 lg:gap-10">
                  <div class="lg:col-span-5">
                      <h2 class="font-serif text-[clamp(4rem,7vw,6.4rem)] italic leading-[0.95] text-brand-gold">
                          (home_content::QUICKSTART_TITLE)
                      </h2>
                      <p class="mt-5 font-display text-xl font-medium tracking-tight text-paper sm:text-2xl">
                          (home_content::QUICKSTART_SUB)
                      </p>
                      <p class="mt-5 max-w-[46ch] text-[15px] leading-relaxed text-paper/70">
                          (home_content::QUICKSTART_BODY)
                      </p>
                      <div class="mt-8 grid grid-cols-2 gap-3">
                          for (label, sub, url) in home_content::QUICKSTART_LINK_TILES {
                              <a
                                  href=(url)
                                  target="_blank"
                                  rel="noreferrer"
                                  class="group rounded-2xl border border-paper/12 bg-paper/[0.04] p-4 transition-all hover:border-brand-north/40 hover:bg-paper/[0.08]"
                              >
                                  <span class="flex items-center justify-between font-display text-[13.5px] font-semibold text-paper">
                                      (label)
                                      (icon_arrow_up_right(cx, "h-3.5 w-3.5 text-brand-north transition-transform group-hover:-translate-y-0.5 group-hover:translate-x-0.5"))
                                  </span>
                                  <span class="mt-1 block font-mono text-[10px] text-paper/50">(sub)</span>
                              </a>
                          }
                      </div>
                      <div class="mt-6 rounded-2xl border border-brand-gold/25 bg-brand-gold/[0.06] p-4">
                          <p class="flex items-center gap-2 font-display text-[13.5px] font-semibold text-brand-gold">
                              (icon_alert_triangle(cx, "h-4 w-4"))
                              (home_content::QUICKSTART_LIMITS_TITLE)
                          </p>
                          <ul class="mt-2.5 space-y-2 text-[12.5px] leading-relaxed text-paper/75">
                              <li>
                                  <strong class="text-paper">(home_content::QUICKSTART_LIMIT_1_STRONG)</strong>
                                  {" "}
                                  (home_content::QUICKSTART_LIMIT_1)
                              </li>
                              <li>
                                  <strong class="text-paper">(home_content::QUICKSTART_LIMIT_2_STRONG)</strong>
                                  {" "}
                                  (home_content::QUICKSTART_LIMIT_2)
                              </li>
                              <li>
                                  (home_content::QUICKSTART_LIMIT_3_A)
                                  {" "}
                                  <code class="font-mono text-[11px] text-paper">(home_content::QUICKSTART_LIMIT_3_CODE)</code>
                                  (home_content::QUICKSTART_LIMIT_3_B)
                              </li>
                          </ul>
                      </div>
                  </div>
                  <div class="lg:col-span-7">
                      <div class="overflow-hidden rounded-[24px] border border-paper/14 bg-[#0f1715] shadow-[0_40px_80px_-40px_rgba(0,0,0,0.8)]">
                          <div class="flex flex-wrap items-center justify-between gap-3 border-b border-paper/10 px-4 py-3 sm:px-6">
                              <div class="flex items-center gap-2 font-mono text-[11px] text-paper/60">
                                  (icon_terminal(cx, "h-3.5 w-3.5 text-brand-north"))
                                  (home_content::QUICKSTART_TERMINAL)
                              </div>
                              <span class="font-mono text-[10px] text-paper/40">(home_content::QUICKSTART_COPY_HINT)</span>
                          </div>
                          <div role="tablist" aria-label=(home_content::QUICKSTART_TABLIST_LABEL) class="flex flex-wrap gap-1.5 border-b border-paper/10 bg-paper/[0.03] px-4 py-2.5 sm:px-6">
                              for tab in &home_content::QUICKSTART_TABS {
                                  (quickstart_tab_button(cx, tab))
                              }
                          </div>
                          <div class="p-5 sm:p-7" role="tabpanel">
                              <div id="quickstart-lines" class="space-y-2.5 font-mono text-[12px] leading-relaxed sm:text-[13.5px]">
                                  for line in default_tab.lines {
                                      (quickstart_line(cx, line))
                                  }
                              </div>
                              <div class="mt-6 flex flex-wrap items-center justify-between gap-3">
                                  <button
                                      id="quickstart-copy-btn"
                                      type="button"
                                      data-copy=(default_tab.copy_value)
                                      data-label-copy=(home_content::QUICKSTART_COPY)
                                      data-label-copied=(home_content::QUICKSTART_COPIED)
                                      aria-live="polite"
                                      class="inline-flex items-center gap-2 rounded-full bg-brand-teal px-5 py-2.5 font-display text-[13px] font-semibold text-white transition-all hover:bg-brand-north hover:text-deep"
                                  >
                                      <span class="copy-icon">(icon_copy(cx, "h-4 w-4"))</span>
                                      <span class="check-icon" hidden="">(icon_check(cx, "h-4 w-4"))</span>
                                      <span class="copy-label">(home_content::QUICKSTART_COPY)</span>
                                  </button>
                                  <a
                                      href=(home_content::REPOSITORY_URL)
                                      target="_blank"
                                      rel="noreferrer"
                                      class="inline-flex items-center gap-2 rounded-full border border-paper/20 px-4 py-2.5 font-display text-[12.5px] font-medium text-paper hover:bg-paper/10"
                                  >
                                      (icon_github(cx, "h-3.5 w-3.5"))
                                      (home_content::QUICKSTART_OPEN_REPO)
                                  </a>
                              </div>
                              <p id="quickstart-note" class="mt-5 rounded-xl bg-paper/[0.05] p-3.5 text-[12.5px] leading-relaxed text-paper/70">
                                  (default_tab.note)
                              </p>
                          </div>
                      </div>
                      <div class="mt-5 rounded-[24px] border border-paper/12 bg-paper/[0.03] p-5 sm:p-6">
                          <p class="font-mono text-[10.5px] uppercase tracking-[0.16em] text-brand-north">
                              (home_content::QUICKSTART_LOCAL_TITLE)
                          </p>
                          <ol class="mt-3 space-y-2.5 text-[13px] leading-relaxed text-paper/80">
                              <li class="flex gap-3">
                                  <span class="font-mono text-xs text-brand-north">"01"</span>
                                  <span>
                                      (home_content::QUICKSTART_STEP_1_A)
                                      {" "}
                                      <strong class="text-paper">(home_content::QUICKSTART_STEP_1_STRONG)</strong>
                                      {" "}
                                      (home_content::QUICKSTART_STEP_1_B)
                                      {" "}
                                      <code class="font-mono text-xs text-paper">(home_content::QUICKSTART_STEP_1_CODE)</code>
                                      {" "}
                                      (home_content::QUICKSTART_STEP_1_C)
                                  </span>
                              </li>
                              <li class="flex gap-3">
                                  <span class="font-mono text-xs text-brand-north">"02"</span>
                                  <span>(home_content::QUICKSTART_STEP_2)</span>
                              </li>
                              <li class="flex gap-3">
                                  <span class="font-mono text-xs text-brand-north">"03"</span>
                                  <span>
                                      (home_content::QUICKSTART_STEP_3_A)
                                      {" "}
                                      <strong class="text-paper">(home_content::QUICKSTART_STEP_3_STRONG)</strong>
                                      {" "}
                                      (home_content::QUICKSTART_STEP_3_B)
                                  </span>
                              </li>
                              <li class="flex gap-3">
                                  <span class="font-mono text-xs text-brand-north">"04"</span>
                                  <span>
                                      (home_content::QUICKSTART_STEP_4_A)
                                      {" "}
                                      <strong class="text-paper">(home_content::QUICKSTART_STEP_4_STRONG)</strong>
                                      (home_content::QUICKSTART_STEP_4_B)
                                  </span>
                              </li>
                          </ol>
                      </div>
                  </div>
              </div>
              <div class="mt-16 border-t border-paper/12 py-10">
                  <div class="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
                      <div>
                          <p class="font-mono text-[10.5px] uppercase tracking-[0.16em] text-paper/50">
                              (home_content::QUICKSTART_EVIDENCE_EYEBROW)
                          </p>
                          <h3 class="mt-2 font-display text-2xl font-bold tracking-tight text-paper">
                              (home_content::QUICKSTART_EVIDENCE_TITLE)
                          </h3>
                      </div>
                      <a
                          href=(home_content::REPOSITORY_ISSUES_URL)
                          target="_blank"
                          rel="noreferrer"
                          class="inline-flex items-center gap-1.5 font-mono text-[11px] text-brand-north hover:text-paper"
                      >
                          (home_content::QUICKSTART_TRACK_ISSUES)
                          (icon_external_link(cx, "h-3 w-3"))
                      </a>
                  </div>
                  <div class="mt-5 flex flex-wrap gap-3">
                      for (name, tag, ref_, strong) in home_content::CLIENT_EVIDENCE {
                          (quickstart_evidence_button(cx, name, tag, ref_, strong))
                      }
                  </div>
              </div>
              <script id="quickstart-data" type="application/json">(data_json)</script>
          </div>
      </section>
  })
}

fn quickstart_tab_button<'a>(cx: &'a Cx, tab: &'static home_content::QuickStartTab) -> Child<'a> {
  let active = tab.id == "direnv";
  let class = if active {
    if tab.warning {
      "rounded-lg bg-brand-gold px-3 py-2 font-display text-[12px] font-semibold text-deep transition-colors"
    } else {
      "rounded-lg bg-paper px-3 py-2 font-display text-[12px] font-semibold text-deep transition-colors"
    }
  } else {
    "rounded-lg px-3 py-2 font-display text-[12px] font-semibold text-paper/65 transition-colors hover:bg-paper/[0.07] hover:text-paper"
  };
  let _ = cx;
  Child::new(view! {
      <button
          type="button"
          role="tab"
          data-quickstart-tab=(tab.id)
          aria-selected=(if active { "true" } else { "false" })
          class=(class)
      >
          (tab.label)
      </button>
  })
}

fn quickstart_line<'a>(cx: &'a Cx, line: &'a home_content::QuickStartLine) -> Child<'a> {
  let glyph = if line.comment { "#" } else { "$" };
  let text_class = if line.comment {
    "whitespace-nowrap text-paper/45"
  } else {
    "whitespace-nowrap text-paper"
  };
  let display = quickstart_display_line(line);
  let _ = cx;
  Child::new(view! {
      <div class="flex items-start gap-3 overflow-x-auto">
          <span class="select-none text-brand-north/60">(glyph)</span>
          <span class=(text_class)>(display)</span>
      </div>
  })
}

fn quickstart_evidence_button<'a>(
  cx: &'a Cx,
  name: &'static str,
  tag: &'static str,
  ref_: &'static str,
  strong: bool,
) -> Child<'a> {
  let button_class = if strong {
    "group flex flex-col items-start rounded-2xl border border-brand-north/30 bg-brand-north/[0.06] px-4 py-3 text-left transition-all hover:-translate-y-0.5 hover:border-brand-north"
  } else {
    "group flex flex-col items-start rounded-2xl border border-brand-gold/30 bg-brand-gold/[0.05] px-4 py-3 text-left transition-all hover:-translate-y-0.5 hover:border-brand-gold"
  };
  let tag_class = if strong {
    "mt-0.5 font-mono text-[10px] text-brand-north/85"
  } else {
    "mt-0.5 font-mono text-[10px] text-brand-gold/85"
  };
  let _ = cx;
  Child::new(view! {
      <button
          type="button"
          data-inspect=(ref_)
          class=(button_class)
      >
          <span class="font-display text-[14px] font-semibold text-paper">(name)</span>
          <span class=(tag_class)>
              (format!("{tag} · {} ", home_content::QUICKSTART_SEE_LEDGER))
          </span>
      </button>
  })
}

fn icon_arrow_down_right<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="m7 7 10 10"></path>
          <path d="M17 7v10H7"></path>
      </svg>
  })
}

fn icon_external_link<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M15 3h6v6"></path>
          <path d="M10 14 21 3"></path>
          <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"></path>
      </svg>
  })
}

fn icon_filter_x<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="M13 5a4 4 0 0 1 4 4v2"></path>
          <path d="M3 3h18"></path>
          <path d="m14.5 11.5-5 5"></path>
          <path d="m9.5 11.5 5 5"></path>
      </svg>
  })
}

fn icon_github<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="currentColor" class=(class) aria-hidden="true">
          <path d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12"></path>
      </svg>
  })
}

fn icon_git_pull_request<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <circle cx="5" cy="6" r="3"></circle>
          <path d="M5 9v12"></path>
          <circle cx="19" cy="18" r="3"></circle>
          <path d="m15 9-3-3 3-3"></path>
          <path d="M12 6h5a2 2 0 0 1 2 2v7"></path>
      </svg>
  })
}

fn icon_info<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <circle cx="12" cy="12" r="10"></circle>
          <path d="M12 16v-4"></path>
          <path d="M12 8h.01"></path>
      </svg>
  })
}

fn icon_terminal<'a>(cx: &'a Cx, class: &'static str) -> Child<'a> {
  Child::new(view! {
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class=(class) aria-hidden="true">
          <path d="m4 17 6-6-6-6"></path>
          <path d="M12 19h8"></path>
      </svg>
  })
}

fn encode_create_vault_params(params: &std::collections::HashMap<String, String>) -> String {
  CREATE_VAULT_KEYS
    .iter()
    .filter_map(|key| {
      params
        .get(*key)
        .filter(|value| !value.trim().is_empty())
        .map(|value| (*key, value))
    })
    .map(|(key, value)| format!("{key}={}", percent_encode(value)))
    .collect::<Vec<_>>()
    .join("&")
}

fn percent_encode(value: &str) -> String {
  use std::fmt::Write as _;

  let mut encoded = String::with_capacity(value.len());
  for byte in value.bytes() {
    match byte {
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => encoded.push(byte as char),
      _ => {
        encoded.push('%');
        let _ = write!(encoded, "{byte:02X}");
      }
    }
  }
  encoded
}

fn shell_create_vault_args(params: &std::collections::HashMap<String, String>) -> String {
  use std::fmt::Write as _;

  let mut args = String::new();
  for key in CREATE_VAULT_KEYS {
    if let Some(value) = params.get(key).filter(|value| !value.trim().is_empty()) {
      let _ = write!(args, " --{key} '{}'", value.replace('\'', "'\\''"));
    }
  }
  args
}

fn powershell_create_vault_args(params: &std::collections::HashMap<String, String>) -> String {
  use std::fmt::Write as _;
  let mut args = String::new();
  for key in CREATE_VAULT_KEYS {
    if let Some(value) = params.get(key).filter(|value| !value.trim().is_empty()) {
      let parameter = match key {
        "name" => "Name",
        "path" => "Path",
        "source" => "Source",
        "seed" => "Seed",
        "url" => "Url",
        "owner" => "Owner",
        "namespace" => "Namespace",
        _ => "Repository",
      };
      let _ = write!(args, " -{parameter} '{}'", value.replace('\'', "''"));
    }
  }
  args
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn installer_script_is_served_from_the_repository_build_script() {
    assert!(INSTALL_SCRIPT.contains("#!/bin/sh"));
    assert!(INSTALL_SCRIPT.contains("craole-cc/source-of-truth.git")); // check-brand allowlist: the installer's real clone URL
    assert!(INSTALL_SCRIPT.contains("VAULT_SETUP_SOURCE"));
    assert!(INSTALL_POWERSHELL.contains("param("));
    assert!(INSTALL_POWERSHELL.contains("VAULT_SETUP_SOURCE"));
    assert!(INSTALL_POWERSHELL.contains("\"-p\", \"cli\""));
  }

  #[test]
  fn deep_link_and_installer_command_carry_the_same_choices() {
    let mut params = std::collections::HashMap::new();
    params.insert("name".to_owned(), "Ada Notes".to_owned());
    params.insert("source".to_owned(), "drive".to_owned());
    params.insert("path".to_owned(), "/home/ada/Google Drive/My Drive/notes".to_owned());
    let link = encode_create_vault_params(&params);
    assert!(link.contains("name=Ada%20Notes"), "{link}");
    assert!(
      link.contains("path=%2Fhome%2Fada%2FGoogle%20Drive%2FMy%20Drive%2Fnotes"),
      "{link}"
    );
    let args = shell_create_vault_args(&params);
    assert!(args.contains("--name 'Ada Notes'"), "{args}");
    assert!(args.contains("--source 'drive'"), "{args}");
    let ps_args = powershell_create_vault_args(&params);
    assert!(ps_args.contains("-Name 'Ada Notes'"), "{ps_args}");
    assert!(ps_args.contains("-Source 'drive'"), "{ps_args}");
  }
}
