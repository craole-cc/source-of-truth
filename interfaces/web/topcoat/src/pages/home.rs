use crate::__internal::prelude::*;
export_module!(pages::home);

pub const ROUTE_HOME_STYLESHEET: &str = "/styles/home.css";
pub const ROUTE_HOME_NAV_SCRIPT: &str = "/scripts/home-nav.js";

pub(crate) fn routes() -> Router {
  Router::new()
    .route(ROUTE, get(view))
    .route("/docs", get(docs))
    .route("/presentation", get(presentation))
    .route("/presentation.pdf", get(presentation_pdf))
    .route(ROUTE_HOME_STYLESHEET, get(home_stylesheet))
    .route(ROUTE_HOME_NAV_SCRIPT, get(home_nav_script))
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
  let document = layout(
    cx,
    TITLE,
    Some(home_content::HOME_INTRO),
    ROUTE_HOME_STYLESHEET,
    "antialiased",
    view! {
        <a class="skip-link" href="#main-content">"Skip to content"</a>
        (home_header(cx, notes_available, private_session))
        <main id="main-content">
            (home_hero(cx, notes_available, private_session))
            (home_model_section(cx))
            (home_journey_section(cx))
            (home_architecture_section(cx))
            (home_workflow_section(cx))
            (home_privacy_section(cx, notes_available, private_session))
            (home_status_section(cx))
            (home_resources_section(cx))
        </main>
        (home_footer(cx))
        <script src=(ROUTE_HOME_NAV_SCRIPT) defer=""></script>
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

fn home_header(cx: &Cx, notes_available: bool, private_session: bool) -> Child<'_> {
  Child::new(view! {
      <header class="site-header">
          <a class="brand" href="/" aria-label=(LABEL)>
              <span class="brand-mark" aria-hidden="true">"✳"</span>
              <span>(BRAND)</span>
          </a>
          <nav class="site-nav site-nav-desktop" aria-label="Site navigation">
              for (url, label) in home_content::HOME_NAV {
                  <a href=(url)>(label)</a>
              }
              if notes_available {
                  <a class="site-nav-private" href="/notes">(home_content::NOTES_LINK)</a>
              }
              if private_session {
                  <a class="site-nav-private" href=(vault_search_content::ROUTE)>
                      (vault_search_content::TITLE)
                  </a>
              }
          </nav>
          <details class="site-menu">
              <summary aria-label="Site navigation" aria-controls="mobile-navigation" aria-expanded="false">
                  <span class="site-menu-label">"Menu"</span>
                  <span class="site-menu-icon" aria-hidden="true">
                      <span></span>
                      <span></span>
                      <span></span>
                  </span>
              </summary>
              <nav class="site-nav site-nav-mobile" id="mobile-navigation" aria-label="Site navigation">
                  for (url, label) in home_content::HOME_NAV {
                      <a href=(url)>(label)</a>
                  }
                  if notes_available {
                      <a class="site-nav-private" href="/notes">
                          (home_content::NOTES_LINK)
                      </a>
                  }
                  if private_session {
                      <a class="site-nav-private" href=(vault_search_content::ROUTE)>
                          (vault_search_content::TITLE)
                      </a>
                  }
              </nav>
          </details>
      </header>
  })
}

fn home_hero(cx: &Cx, notes_available: bool, private_session: bool) -> Child<'_> {
  Child::new(view! {
      <section class="hero">
          <div class="hero-copy reveal">
              <p class="eyebrow">
                  <span class="status-dot"></span>
                  (home_content::HOME_EYEBROW)
              </p>
              <h1>(home_content::HOME_HEADLINE)</h1>
              <p class="hero-lead">(home_content::HOME_INTRO)</p>
              <div class="hero-actions">
                  <a class="button" href="/docs">"Start with the developer docs"</a>
        <a class="button-secondary" href="/presentation.pdf" download="source-of-truth.pdf">"Download the overview PDF"</a>
                  if notes_available {
                      <a class="button-secondary" href="/notes">
                          (home_content::NOTES_LINK)
                      </a>
                  }
                  if private_session {
                      <a
                          class="button-secondary private-action"
                          href=(vault_search_content::ROUTE)
                      >
                          (vault_search_content::TITLE)
                      </a>
                  }
              </div>
              <p class="hero-footnote">
                  "Local-first by design"
                  <span>"·"</span>
                  "Markdown is canonical"
                  <span>"·"</span>
                  "Git keeps the history"
              </p>
          </div>
        <aside class="hero-aside reveal" aria-label="Synthetic example of a Markdown entry and an agent reading through the MCP broker">
              <figure class="hero-artifact" aria-label="Synthetic example of a Markdown entry and an agent reading through the MCP broker">
                  <div class="artifact-bar">
                      <span class="artifact-path">"library/internal/decisions/api-versioning.md"</span>
                    <span class="artifact-tag">"Synthetic excerpt"</span>
                  </div>
                  <div class="artifact-split">
                      <div class="artifact-pane">
                          <div class="artifact-pane-label">"Canonical Markdown (Git)"</div>
                          <pre class="code-snippet">"---\nid: decision-api-versioning\ntype: decision\nvisibility: internal\nlifecycle: active\n---\nUse URI path versioning (/v1/) for external HTTP endpoints."</pre>
                      </div>
                      <div class="artifact-pane">
                    <div class="artifact-pane-label">"Agent Read (MCP Broker)"</div>
                        <pre class="code-snippet">"tool: bm_read\naccess: read-only\n\nThe client can search and read entries exposed by the broker."</pre>
                      </div>
                  </div>
                  <figcaption class="artifact-caption">
                        "Synthetic excerpt, not a live file or complete entry. Markdown stays canonical; search indexes and mirrors are derived."
                  </figcaption>
              </figure>
          </aside>
          <a class="scroll-cue" href="#model">
              <span aria-hidden="true">"↓"</span>
              "Scroll to explore"
          </a>
      </section>
  })
}

fn home_model_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="chapter model-section page-section" id="model">
          <div class="section-heading reveal">
              <p class="eyebrow">(home_content::HOME_SECTIONS[0].0)</p>
              <h2>(home_content::HOME_SECTIONS[0].1)</h2>
              <p>(home_content::HOME_SECTIONS[0].2)</p>
          </div>
          <div class="feature-grid">
              for (number, title, description) in home_content::HOME_FEATURES {
                  <article class="feature reveal">
                      <span class="feature-index">(number)</span>
                      <h3>(title)</h3>
                      <p>(description)</p>
                      <span class="feature-rule" aria-hidden="true"></span>
                  </article>
              }
          </div>
          <p class="section-afterword reveal">
              "Your interface may change. The reviewed Markdown and its history stay legible."
          </p>
      </section>
  })
}

fn home_journey_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="chapter journey-section page-section" id="example">
          <div class="section-heading reveal">
              <p class="eyebrow">"A CONCRETE JOURNEY"</p>
              <h2>"From a decision to an answer."</h2>
              <p>
                  "Follow one small decision through the files, Git, search index, and read-only access path. The example illustrates the workflow; it is not a live client trace."
              </p>
          </div>
          <ol class="journey-list">
              for (number, title, description) in home_content::HOME_JOURNEY {
                  <li class="journey-item reveal">
                      <span class="journey-number">(number)</span>
                      <h3>(title)</h3>
                      <p>(description)</p>
                  </li>
              }
          </ol>
      </section>
  })
}

fn home_architecture_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="chapter architecture-section page-section" id="architecture">
          <div class="section-heading section-heading-left reveal">
              <p class="eyebrow">(home_content::HOME_SECTIONS[1].0)</p>
              <h2>(home_content::HOME_SECTIONS[1].1)</h2>
              <p>(home_content::HOME_SECTIONS[1].2)</p>
          </div>
          <div class="arch-flow" role="region" aria-label="Source of Truth architecture">
              <section class="arch-tier">
                  <h3 class="arch-tier-label">"1. Canonical source"</h3>
                  <div class="arch-nodes arch-nodes-2">
                      <article class="arch-node">
                          <h4>"Markdown vault (library/)"</h4>
                          <p>"Plain Markdown with YAML frontmatter, arranged by public, internal, and private visibility."</p>
                      </article>
                      <article class="arch-node">
                          <h4>"Git repository (HEAD)"</h4>
                          <p>"Records committed changes and supplies the source snapshot used to prepare search."</p>
                      </article>
                  </div>
              </section>
              <p class="arch-connector"><span aria-hidden="true">"↓ "</span>"Working files to browser · committed snapshot to index"<span aria-hidden="true">" ↓"</span></p>
              <section class="arch-tier">
                  <h3 class="arch-tier-label">"2. Derived interfaces and index"</h3>
                  <div class="arch-nodes arch-nodes-3">
                      <article class="arch-node">
                          <h4>"Vault Search"</h4>
                          <p>"Local search includes working-copy changes so people can inspect and edit drafts."</p>
                      </article>
                      <article class="arch-node">
                          <h4>"Public Notes"</h4>
                          <p>"A separate browser interface serves the public area only when configured."</p>
                      </article>
                      <article class="arch-node">
                          <h4>"Prepared Basic Memory mirror"</h4>
                          <p>"Preparation builds a derived mirror and search index; the prepared mirror is exposed read-only for agent access."</p>
                      </article>
                  </div>
              </section>
              <p class="arch-connector"><span aria-hidden="true">"↓ "</span>"Read-only MCP through the owner broker"<span aria-hidden="true">" ↓"</span></p>
              <section class="arch-tier">
                  <h3 class="arch-tier-label">"3. Agent access"</h3>
                  <div class="arch-nodes arch-nodes-2">
                      <article class="arch-node">
                          <h4>"Local MCP broker"</h4>
                          <p>"Provides search and read tools to connected clients. It runs as the same user and does not isolate clients from one another."</p>
                      </article>
                      <article class="arch-node">
                          <h4>"Connected agents"</h4>
                          <p>"Clients can retrieve entries within the broker’s available scope. Cross-client skill acceptance remains under verification."</p>
                      </article>
                  </div>
              </section>
          </div>
          <div class="arch-distinction reveal">
              <div class="distinction-box">
                  <strong>"Canonical vs. derived"</strong>
                  "Markdown tracked in Git is authoritative; mirrors and indexes can be rebuilt."
              </div>
              <div class="distinction-box">
                  <strong>"Working copy vs. committed snapshot"</strong>
                  "People can search uncommitted edits locally; broker reads use a prepared Git snapshot."
              </div>
              <div class="distinction-box">
                  <strong>"Access vs. isolation"</strong>
                  "The broker is read-only, but same-user isolation has not been established."
              </div>
          </div>
      </section>
  })
}

fn home_workflow_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="chapter workflow-section page-section" id="workflow">
          <div class="section-heading reveal">
              <p class="eyebrow">(home_content::HOME_SECTIONS[2].0)</p>
              <h2>(home_content::HOME_SECTIONS[2].1)</h2>
              <p>(home_content::HOME_SECTIONS[2].2)</p>
          </div>
          <ol class="workflow-list">
              for (number, title, description) in home_content::HOME_STEPS {
                  <li class="workflow-item reveal">
                      <span class="workflow-number">(number)</span>
                      <div>
                          <h3>(title)</h3>
                          <p>(description)</p>
                      </div>
                  </li>
              }
          </ol>
          <div class="start-callout reveal">
              <span class="callout-label">"A developer checkout"</span>
              <p>
                  "Enter the Nix development environment, then start the local app with"
                  <code>".web"</code>
                  ". The app opens a browser only on first use; Vault Search prepares its private index when you open it."
              </p>
              <a href="/docs">"Setup details and prerequisites →"</a>
          </div>
      </section>
  })
}

fn home_privacy_section(cx: &Cx, notes_available: bool, private_session: bool) -> Child<'_> {
  Child::new(view! {
      <section class="chapter privacy-section page-section" id="privacy">
          <div class="section-heading section-heading-left reveal">
              <p class="eyebrow">(home_content::HOME_SECTIONS[3].0)</p>
              <h2>(home_content::HOME_SECTIONS[3].1)</h2>
              <p>(home_content::HOME_SECTIONS[3].2)</p>
          </div>
          <div class="privacy-grid">
              <article class="privacy-card public-card reveal">
                  <span class="privacy-symbol" aria-hidden="true">"↗"</span>
                  <p class="eyebrow">"PUBLIC"</p>
                  <h3>"Made for sharing"</h3>
                  <p>
                      "The public notes interface serves the public area only. Public references can point to a private entry without copying its contents."
                  </p>
                  if notes_available {
                      <a href="/notes">"Open public notes →"</a>
                  } else {
                      <span class="availability-note">
                          "Public notes link not configured"
                      </span>
                  }
              </article>
            <article class="privacy-card internal-card reveal">
                <span class="privacy-symbol" aria-hidden="true">"⌂"</span>
                <p class="eyebrow">"INTERNAL"</p>
                <h3>"Shared with repository collaborators"</h3>
                <p>
                    "Internal entries are stored in the shared repository. People with access to that checkout can read them; review visibility before sharing the project."
                </p>
                <span class="availability-note">"Visibility follows repository access"</span>
            </article>
              <article class="privacy-card private-card reveal">
                  <span class="privacy-symbol" aria-hidden="true">"⌑"</span>
                  <p class="eyebrow">"PRIVATE WORKSPACE"</p>
                  <h3>"Kept in your local session"</h3>
                  <p>
                      "Vault Search uses a separate local browser session and per-checkout mirror. The owner broker reads the vault for clients you explicitly connect."
                  </p>
                  if private_session {
                      <a href=(vault_search_content::ROUTE)>
                          (vault_search_content::TITLE)
                          " →"
                      </a>
                  } else {
                      <span class="availability-note">
                          "Available from the local app"
                      </span>
                  }
              </article>
          </div>
          <aside class="boundary reveal">
              <span class="boundary-icon" aria-hidden="true">"!"</span>
              <div>
                  <h3>"Access is deliberate. Isolation is still being verified."</h3>
                  <p>(home_content::HOME_BOUNDARY)</p>
              </div>
          </aside>
      </section>
  })
}

fn home_status_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="chapter status-section page-section" id="status">
          <div class="section-heading reveal">
              <p class="eyebrow">(home_content::HOME_SECTIONS[4].0)</p>
              <h2>(home_content::HOME_SECTIONS[4].1)</h2>
              <p>(home_content::HOME_SECTIONS[4].2)</p>
          </div>
          <div class="delivery-grid">
              for (label, title, description) in home_content::HOME_DELIVERY {
                  <article class="delivery-card reveal">
                      <span class="delivery-label">(label)</span>
                      <h3>(title)</h3>
                      <p>(description)</p>
                  </article>
              }
          </div>
      </section>
  })
}

fn home_resources_section(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <section class="resources-section page-section" id="resources">
          <div class="section-heading reveal">
              <p class="eyebrow">"NEXT STEPS"</p>
              <h2>"See the details."</h2>
              <p>
                  "Use the implementation docs to set up a working copy, and the presentation when you want to share the architecture."
              </p>
          </div>
          <div class="resource-grid">
              for (url, label, title, description, action) in home_content::HOME_RESOURCES {
                  <a class="resource reveal" href=(url)>
                      <span class="eyebrow">(label)</span>
                      <h3>(title)</h3>
                      <p>(description)</p>
                      <span class="resource-link">(action)</span>
                  </a>
              }
          </div>
      </section>
  })
}

fn home_footer(cx: &Cx) -> Child<'_> {
  Child::new(view! {
      <footer class="site-footer">
          <a class="brand" href="/">
              <span class="brand-mark" aria-hidden="true">"✳"</span>
              <span>(BRAND)</span>
          </a>
          <p>"Knowledge stays in files you can read and review."</p>
          <a href="https://github.com/craole-cc/source-of-truth">
              "View the repository ↗"
          </a>
      </footer>
  })
}
