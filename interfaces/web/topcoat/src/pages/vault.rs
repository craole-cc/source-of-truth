use {
  crate::{
    __internal::prelude::*,
    pages::layout::{
      site_footer,
      site_header,
    },
  },
  api::{
    Role,
    Visibility,
    grants::{
      Access,
      GrantTarget,
    },
  },
  web_shared::content::{
    ClientSnippets,
    ConnectClient,
    ConnectClientPhase,
    CreatedInvite,
    GrantSummary,
    InviteSummary,
    LocalServicePhase,
    RedeemedInvite,
    SignedInInvite,
    client_snippets,
  },
};
export_module!(pages::vault);

pub(crate) fn routes() -> Router {
  Router::new()
    .route(ROUTE, get(view).post(refresh))
    .route(SETUP_ROUTE, get(setup_view).post(setup_action))
    .route(ADOPT_ROUTE, get(adopt_view).post(adopt_action))
    .route("/vault/starter", axum::routing::post(seed_starter))
    .route("/vault/validate", axum::routing::post(validate_vault))
    .route(SYNC_ROUTE, axum::routing::post(sync_now))
    .route(CONNECT_ROUTE, get(connect_view))
    .route(SHARE_ROUTE, get(sharing_view).post(sharing_action))
    .route(PROPOSALS_ROUTE, get(proposals_view).post(proposals_action))
    .route(INVITE_ROUTE, get(invite_preview_view))
    .route(INVITE_REDEEM_ROUTE, axum::routing::post(invite_redeem_action))
    .route(
      LOGIN_ROUTE,
      get(collaborator_login_view).post(collaborator_sign_in_action),
    )
    .route(GRANT_ROUTE, axum::routing::post(grant_action))
    .route(CONNECT_VERIFY_ROUTE, axum::routing::post(verify_connection))
    .route(CONNECT_CLIENT_ACTION_ROUTE, axum::routing::post(connect_client_action))
    .route(CONNECT_ACTION_ROUTE, axum::routing::post(connect_service_action))
    .route(STATUS_ROUTE, get(index_status))
    .route(STATUS_SCRIPT_ROUTE, get(index_status_script))
    .route(
      ENTRY_ROUTE,
      get(entry_view)
        .post(save_entry)
        .layer(axum::extract::DefaultBodyLimit::max(6 * 1024 * 1024 + 64 * 1024)),
    )
    .route(ROUTE_STYLESHEET, get(stylesheet))
}

pub const ROUTE_STYLESHEET: &str = "/styles/vault.css";
const STATUS_ROUTE: &str = "/vault/status";
const STATUS_SCRIPT_ROUTE: &str = "/vault/status.js";
const SYNC_ROUTE: &str = "/vault/sync";

pub async fn stylesheet() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
    vault_search_content::STYLESHEET,
  )
}

async fn index_status_script() -> impl IntoResponse {
  (
    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
    vault_search_content::STATUS_SCRIPT,
  )
}

async fn index_status(Extension(store): Extension<Guarded<dyn Store>>) -> Response {
  let status = store.status().await;
  if matches!(status.phase, Phase::SettingUp | Phase::Refreshing) {
    return StatusCode::NO_CONTENT.into_response();
  }
  let context = Cx::default();
  let cx = &context;
  render_document(index_controls(&status, cx), cx, "vault index status").await
}

async fn view(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
  axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  match vault.setup_status().await {
    VaultSetupStatus::NotConfigured => {
      let prefill = vault.setup_prefill().await;
      return render_setup(None, notes_available, &prefill).await;
    }
    VaultSetupStatus::Failed { detail } => {
      let status = store.status().await;
      return render_search(notes_url, status, String::new(), Some(Err(detail)), FAILED_TITLE, None).await;
    }
    VaultSetupStatus::Configured { .. } => {}
  }
  let status = store.status().await;
  let query = params.get("q").cloned();
  let results = match query
    .as_deref()
    .filter(|query| !search_waiting(&status) && !query.trim().is_empty())
  {
    Some(query) => match store.search(&principal, Query::new(query.to_owned(), 30)).await {
      Ok(results) => Some(Ok(results)),
      Err(error) => Some(Err(error.message)),
    },
    None => None,
  };
  let sync_status = vault.sync_status().await;
  render_search(
    notes_url,
    status,
    query.unwrap_or_default(),
    results,
    SEARCH_ERROR_TITLE,
    Some(sync_status),
  )
  .await
}

async fn setup_view(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  Extension(store): Extension<Guarded<dyn Store>>,
) -> Response {
  let notes_available = notes_url.is_some();
  match vault.setup_status().await {
    VaultSetupStatus::NotConfigured => {
      let prefill = vault.setup_prefill().await;
      render_setup(None, notes_available, &prefill).await
    }
    VaultSetupStatus::Configured { .. } => (StatusCode::SEE_OTHER, [(header::LOCATION, ROUTE)]).into_response(),
    VaultSetupStatus::Failed { detail } => {
      let status = store.status().await;
      render_search(notes_url, status, String::new(), Some(Err(detail)), FAILED_TITLE, None).await
    }
  }
}

async fn setup_action(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  Extension(store): Extension<Guarded<dyn Store>>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  match vault.setup_status().await {
    VaultSetupStatus::NotConfigured => {}
    VaultSetupStatus::Configured { .. } => {
      return (StatusCode::CONFLICT, [(header::LOCATION, ROUTE)]).into_response();
    }
    VaultSetupStatus::Failed { detail } => {
      let status = store.status().await;
      return render_search(notes_url, status, String::new(), Some(Err(detail)), FAILED_TITLE, None).await;
    }
  }

  let prefill = vault.setup_prefill().await;
  let Some(name) = form.get("name").filter(|value| !value.trim().is_empty()) else {
    return render_setup(Some("Enter a name for this vault.".into()), notes_available, &prefill).await;
  };
  let Some(path) = form.get("path").filter(|value| !value.trim().is_empty()) else {
    return render_setup(
      Some("Enter a local folder for this vault.".into()),
      notes_available,
      &prefill,
    )
    .await;
  };
  if form.get("action").map(String::as_str) == Some("preview") {
    if form.get("source").map(String::as_str) != Some("existing") {
      return render_setup(
        Some("Preview is available only for an existing local Git repository.".into()),
        notes_available,
        &prefill,
      )
      .await;
    }
    let requested = PathBuf::from(path.trim());
    return match vault.adoption_preview(requested).await {
      Ok(preview) => render_adoption_preview(name.trim().to_owned(), preview, SETUP_ROUTE, notes_available).await,
      Err(error) => render_setup(Some(error), notes_available, &prefill).await,
    };
  }
  let source = match setup_source_from_form(&form) {
    Ok(source) => source,
    Err(message) => return render_setup(Some(message), notes_available, &prefill).await,
  };

  let request = VaultSetupRequest {
    name: name.trim().to_owned(),
    path: PathBuf::from(path.trim()),
    source,
  };
  let seed = match form.get("seed").map(String::as_str) {
    None | Some("auto") => None,
    Some("yes") => Some(true),
    Some("no") => Some(false),
    _ => {
      return render_setup(
        Some("Choose whether to add starter entries.".into()),
        notes_available,
        &prefill,
      )
      .await;
    }
  };
  match vault.setup_with_seed(request, seed).await {
    Ok(outcome) => setup_response(outcome, notes_available).await,
    Err(error) => render_setup(Some(error), notes_available, &prefill).await,
  }
}

fn setup_source_from_form(form: &HashMap<String, String>) -> std::result::Result<VaultSetupSource, String> {
  let field = |key: &str| form.get(key).filter(|value| !value.trim().is_empty());
  match form.get("source").map(String::as_str) {
    Some("local") => Ok(VaultSetupSource::Local),
    Some("existing") => {
      if form.get("adopt-confirm").map(String::as_str) != Some("yes") {
        return Err(format!(
          "Preview this repository first, then confirm that existing files will move into a {} folder before this folder becomes your vault.",
          configuration::BACKUP_DIR_NAME
        ));
      }
      Ok(VaultSetupSource::ExistingRepository { confirmed: true })
    }
    Some("clone") => {
      let Some(url) = field("url") else {
        return Err("Enter the repository URL to clone.".into());
      };
      Ok(VaultSetupSource::Clone {
        url: url.trim().to_owned(),
      })
    }
    Some("github") => {
      let Some(owner) = field("owner") else {
        return Err("Enter the GitHub owner or organization.".into());
      };
      let Some(repository) = field("repository") else {
        return Err("Enter a repository name.".into());
      };
      Ok(VaultSetupSource::GitHub {
        owner: owner.trim().to_owned(),
        repository: repository.trim().to_owned(),
      })
    }
    Some("gitlab") => {
      let Some(namespace) = field("namespace") else {
        return Err("Enter the GitLab namespace.".into());
      };
      let Some(repository) = field("repository") else {
        return Err("Enter a repository name.".into());
      };
      Ok(VaultSetupSource::GitLab {
        namespace: namespace.trim().to_owned(),
        repository: repository.trim().to_owned(),
      })
    }
    Some("drive") => Ok(VaultSetupSource::GoogleDrive),
    _ => Err("Choose a vault source.".into()),
  }
}

fn setup_layout<'a>(
  message: Option<&'a str>,
  cx: &'a Cx,
  notes_available: bool,
  prefill: &'a VaultSetupPrefill,
) -> impl View + 'a {
  layout(
    cx,
    "Set up your vault",
    Some("Choose where your private knowledge base should live."),
    ROUTE_STYLESHEET,
    "vault-page",
    view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
            <main class="vault-main vault-entry">
                <h1>"Set up your vault"</h1>
                <p class="vault-description">
                    "Your vault stays on this machine. Choose a name and local folder, pick where it is backed up, then decide whether to seed starter entries."
                </p>
                if let Some(message) = message {
                    <section class="vault-error" role="alert"><p>(message)</p></section>
                }
                (setup_form(cx, prefill))
            </main>
        </div>
        (site_footer(cx, notes_available, true))
    },
  )
}

fn setup_form<'a>(cx: &'a Cx, prefill: &'a VaultSetupPrefill) -> Child<'a> {
  let name_value = prefill.name.clone().unwrap_or_default();
  let path_value = prefill.path.clone().unwrap_or_default();
  let url_value = prefill.url.clone().unwrap_or_default();
  let owner_value = prefill.owner.clone().unwrap_or_default();
  let namespace_value = prefill.namespace.clone().unwrap_or_default();
  let repository_value = prefill.repository.clone().unwrap_or_default();
  let source_is = |expected: &str| prefill.source.as_deref() == Some(expected);
  let seed_is = |expected: &str| prefill.seed.as_deref() == Some(expected);
  Child::new(view! {
      <form class="vault-setup-form" method="post" action=(SETUP_ROUTE)>
          <label for="vault-name">"Vault name"</label>
          <input
              id="vault-name"
              name="name"
              required=(true)
              maxlength="80"
              autocomplete="off"
              value=(name_value.as_str())
          >
          <label for="vault-path">"Local folder"</label>
          <input
              id="vault-path"
              name="path"
              required=(true)
              autocomplete="off"
              placeholder="/home/you/knowledge"
              value=(path_value.as_str())
          >
          <label for="vault-source">"Source"</label>
          <select id="vault-source" name="source">
              <option value="local" selected=(source_is("local"))>"Start a local Git repository"</option>
              <option value="existing" selected=(source_is("existing"))>
                  "Use an existing local Git repository"
              </option>
              <option value="clone" selected=(source_is("clone"))>"Clone an existing repository"</option>
              <option value="github" selected=(source_is("github"))>
                  "Create a private GitHub repository"
              </option>
              <option value="gitlab" selected=(source_is("gitlab"))>
                  "Create a private GitLab repository"
              </option>
              <option value="drive" selected=(source_is("drive"))>
                  "Place the vault in a Google Drive synced folder"
              </option>
          </select>
          <label for="vault-url">"Existing repository URL (clone)"</label>
          <input
              id="vault-url"
              name="url"
              type="text"
              autocomplete="off"
              placeholder="https://git.example.com/group/vault.git"
              value=(url_value.as_str())
          >
          <label for="vault-owner">"GitHub owner or organization"</label>
          <input id="vault-owner" name="owner" autocomplete="off" value=(owner_value.as_str())>
          <label for="vault-namespace">"GitLab namespace"</label>
          <input id="vault-namespace" name="namespace" autocomplete="off" value=(namespace_value.as_str())>
          <label for="vault-repository">"Repository name"</label>
          <input id="vault-repository" name="repository" autocomplete="off" value=(repository_value.as_str())>
          <label for="vault-seed">
              "Seed with common starter rules, skills, and help docs?"
          </label>
          <select id="vault-seed" name="seed">
              <option value="auto" selected=(seed_is("auto"))>
                  "Use saved default (yes for new vaults, no for clones)"
              </option>
              <option value="yes" selected=(seed_is("yes"))>"Yes"</option>
              <option value="no" selected=(seed_is("no"))>"No"</option>
          </select>
          <p class="vault-connect-state">
              (format!("Adoption keeps .git and earlier numbered {} folders in place and moves everything else, including hidden entries and incomplete legacy public, internal, or private folders, into a new {} folder. Same-filesystem moves preserve contents and filesystem metadata. A folder that already has the complete vault layout is refused instead. Nothing is committed or pushed. Choose Preview adoption first to review what will move, then confirm on the preview page.", configuration::BACKUP_DIR_NAME, configuration::BACKUP_DIR_NAME))
          </p>
          <p class="vault-connect-state">
              "New GitHub and GitLab repositories are private. Remote creation uses GITHUB_TOKEN or GITLAB_TOKEN from the server environment. After setup, this app commits changes in the vault's public, internal, and private folders and pushes them to the configured remote, retrying with backoff when it is unreachable. A Google Drive vault needs no remote: choose a folder inside a Drive synced folder (for example ~/Google Drive/My Drive/notes) and Drive carries the files. Nothing leaves this machine except commits to a remote you chose."
          </p>
          <button
              class="vault-button"
              type="submit"
              name="action"
              value="preview"
          >
              "Preview adoption"
          </button>
          <button class="vault-button" type="submit">"Set up vault"</button>
      </form>
  })
}

async fn render_setup(message: Option<String>, notes_available: bool, prefill: &VaultSetupPrefill) -> Response {
  let context = Cx::default();
  let cx = &context;
  render_document(
    setup_layout(message.as_deref(), cx, notes_available, prefill),
    cx,
    "vault setup",
  )
  .await
}

fn adoption_preview_layout<'a>(
  name: &'a str,
  preview: &'a VaultAdoptionPreview,
  action_route: &'a str,
  cx: &'a Cx,
  notes_available: bool,
) -> impl View + 'a {
  let resolved_path = preview.path.display().to_string();
  let backup_path = preview.backup_path.as_ref().map_or_else(
    || "No backup folder is needed; there is nothing to move.".to_owned(),
    |path| path.display().to_string(),
  );
  let entries = if preview.top_level_entries.is_empty() {
    "Nothing to move.".to_owned()
  } else {
    preview.top_level_entries.join(", ")
  };
  let files = preview.files.to_string();
  let directories = preview.directories.to_string();
  let symlinks = preview.symlinks.to_string();
  let bytes = preview.bytes.to_string();
  layout(
    cx,
    "Preview adoption",
    Some("Review what adoption will move before confirming."),
    ROUTE_STYLESHEET,
    "vault-page",
    view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
            <main class="vault-main vault-entry">
                <h1>"Preview adoption"</h1>
                <p class="vault-description">
                    "Nothing has been changed yet. Counts below describe entries at the repository root. Confirming moves each listed top-level entry with its full contents and filesystem metadata into the backup folder, then adds the vault layout. Nothing is committed or pushed."
                </p>
                <dl class="vault-preview">
                    <dt>"Repository"</dt>
                    <dd>(resolved_path.as_str())</dd>
                    <dt>"Backup folder"</dt>
                    <dd>(backup_path.as_str())</dd>
                    <dt>"Entries that will be moved"</dt>
                    <dd>(entries.as_str())</dd>
                    <dt>"Files"</dt>
                    <dd>(files.as_str())</dd>
                    <dt>"Directories"</dt>
                    <dd>(directories.as_str())</dd>
                    <dt>"Symlinks"</dt>
                    <dd>(symlinks.as_str())</dd>
                    <dt>"Bytes"</dt>
                    <dd>(bytes.as_str())</dd>
                </dl>
                <form class="vault-setup-form" method="post" action=(action_route)>
                    <input type="hidden" name="name" value=(name)>
                    <input type="hidden" name="path" value=(resolved_path.as_str())>
                    <input type="hidden" name="source" value="existing">
                    <input type="hidden" name="adopt-confirm" value="yes">
                    <input type="hidden" name="action" value="confirm">
                    <label for="adopt-seed">
                        "Seed with common starter rules, skills, and help docs?"
                    </label>
                    <select id="adopt-seed" name="seed">
                        <option value="auto">
                            "Use saved default (yes when empty)"
                        </option>
                        <option value="yes">"Yes"</option>
                        <option value="no">"No"</option>
                    </select>
                    <button class="vault-button" type="submit">
                        "Confirm adoption"
                    </button>
                </form>
                <p class="vault-connect-state"><a href=(action_route)>"Back"</a></p>
            </main>
        </div>
        (site_footer(cx, notes_available, true))
    },
  )
}

async fn render_adoption_preview(
  name: String,
  preview: VaultAdoptionPreview,
  action_route: &str,
  notes_available: bool,
) -> Response {
  let context = Cx::default();
  let cx = &context;
  render_document(
    adoption_preview_layout(&name, &preview, action_route, cx, notes_available),
    cx,
    "preview adoption",
  )
  .await
}

async fn adopt_view(Extension(notes_url): Extension<Option<String>>) -> Response {
  let notes_available = notes_url.is_some();
  render_adopt(None, notes_available).await
}

async fn adopt_action(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  let Some(name) = form.get("name").filter(|value| !value.trim().is_empty()) else {
    return render_adopt(Some("Enter a name for this vault.".into()), notes_available).await;
  };
  let Some(path) = form.get("path").filter(|value| !value.trim().is_empty()) else {
    return render_adopt(Some("Enter the existing repository folder.".into()), notes_available).await;
  };
  if form.get("action").map(String::as_str) == Some("preview") {
    let requested = PathBuf::from(path.trim());
    return match vault.adoption_preview(requested).await {
      Ok(preview) => render_adoption_preview(name.trim().to_owned(), preview, ADOPT_ROUTE, notes_available).await,
      Err(error) => render_adopt(Some(error), notes_available).await,
    };
  }
  if form.get("adopt-confirm").map(String::as_str) != Some("yes") {
    return render_adopt(Some(
      format!("Preview this repository first, then confirm that existing files will move into a {} folder before this folder becomes your vault.", configuration::BACKUP_DIR_NAME),
    ), notes_available)
    .await;
  }
  let request = VaultSetupRequest {
    name: name.trim().to_owned(),
    path: PathBuf::from(path.trim()),
    source: VaultSetupSource::ExistingRepository { confirmed: true },
  };
  let seed = match form.get("seed").map(String::as_str) {
    None | Some("auto") => None,
    Some("yes") => Some(true),
    Some("no") => Some(false),
    _ => return render_adopt(Some("Choose whether to add starter entries.".into()), notes_available).await,
  };
  match vault.setup_with_seed(request, seed).await {
    Ok(outcome) => setup_response(outcome, notes_available).await,
    Err(error) => render_adopt(Some(error), notes_available).await,
  }
}

fn adopt_layout<'a>(message: Option<&'a str>, cx: &'a Cx, notes_available: bool) -> impl View + 'a {
  layout(
    cx,
    "Adopt an existing repository",
    Some("Switch this app to an existing local Git repository as your vault."),
    ROUTE_STYLESHEET,
    "vault-page",
    view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
            <main class="vault-main vault-entry">
                <h1>"Adopt an existing repository"</h1>
                <p class="vault-description">
                    (format!("Enter the folder of an existing local Git repository. Preview shows what adoption will move into a {} folder inside that repository; confirming switches the selected vault to it and adds starter rules, skills, and internal help docs. Nothing is committed or pushed. A name already used for a different folder cannot be repointed.", configuration::BACKUP_DIR_NAME))
                </p>
                if let Some(message) = message {
                    <section class="vault-error" role="alert"><p>(message)</p></section>
                }
                <form class="vault-setup-form" method="post" action=(ADOPT_ROUTE)>
                    <label for="adopt-name">"Vault name"</label>
                    <input
                        id="adopt-name"
                        name="name"
                        required=(true)
                        maxlength="80"
                        autocomplete="off"
                    >
                    <label for="adopt-path">"Existing repository folder"</label>
                    <input
                        id="adopt-path"
                        name="path"
                        required=(true)
                        autocomplete="off"
                        placeholder="/home/you/existing-repository"
                    >
                    <button
                        class="vault-button"
                        type="submit"
                        name="action"
                        value="preview"
                    >
                        "Preview adoption"
                    </button>
                </form>
                <p class="vault-connect-state">
                    <a href=(ROUTE)>"Back to your vault"</a>
                </p>
            </main>
        </div>
        (site_footer(cx, notes_available, true))
    },
  )
}

async fn render_adopt(message: Option<String>, notes_available: bool) -> Response {
  let context = Cx::default();
  let cx = &context;
  render_document(
    adopt_layout(message.as_deref(), cx, notes_available),
    cx,
    "adopt a repository",
  )
  .await
}

async fn setup_response(outcome: VaultSetupOutcome, notes_available: bool) -> Response {
  let Some((added, skipped)) = outcome.seed_summary else {
    return (StatusCode::SEE_OTHER, [(header::LOCATION, ROUTE)]).into_response();
  };
  let context = Cx::default();
  let cx = &context;
  let message = format!("Starter entries: {added} added, {skipped} skipped.");
  let document = layout(
    cx,
    "Vault ready",
    None,
    ROUTE_STYLESHEET,
    "vault-page",
    view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
            <main class="vault-main vault-entry">
                <h1>"Vault ready"</h1>
                <p>(message)</p>
                <p>
                    "Vault validation has not run."
                </p>
                <a href=(ROUTE)>"Open your vault"</a>
            </main>
        </div>
        (site_footer(cx, notes_available, true))
    },
  );
  render_document(document, cx, "vault setup result").await
}

async fn seed_starter(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
) -> Response {
  let result = vault.seed_starter().await;
  let context = Cx::default();
  let cx = &context;
  let (title, message) = match result {
    Ok(message) => ("Starter entries installed", message),
    Err(error) => ("Could not install starter entries", error),
  };
  let notes_available = notes_url.is_some();
  let document = layout(
    cx,
    title,
    None,
    ROUTE_STYLESHEET,
    "vault-page",
    view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
            <main class="vault-main vault-entry">
                <h1>(title)</h1>
                <p>(message)</p>
                <a href=(ROUTE)>"Back to your vault"</a>
            </main>
        </div>
        (site_footer(cx, notes_available, true))
    },
  );
  render_document(document, cx, "starter entries").await
}

async fn validate_vault(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
) -> Response {
  let result = vault.validate().await;
  let (title, message) = match result {
    Ok(message) => ("Vault validation passed", message),
    Err(error) => ("Vault validation failed", error),
  };
  let context = Cx::default();
  let cx = &context;
  let notes_available = notes_url.is_some();
  let document = layout(
    cx,
    title,
    None,
    ROUTE_STYLESHEET,
    "vault-page",
    view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
            <main class="vault-main vault-entry">
                <h1>(title)</h1>
                <pre>(message)</pre>
                <a href=(ROUTE)>"Back to your vault"</a>
            </main>
        </div>
        (site_footer(cx, notes_available, true))
    },
  );
  render_document(document, cx, "vault validation").await
}

async fn sync_now(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  Extension(store): Extension<Guarded<dyn Store>>,
) -> Response {
  let _ = vault.sync_now().await;
  let status = store.status().await;
  let sync_status = vault.sync_status().await;
  render_search(
    notes_url,
    status,
    String::new(),
    None,
    SEARCH_ERROR_TITLE,
    Some(sync_status),
  )
  .await
}

async fn refresh(
  Extension(notes_url): Extension<Option<String>>,
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
) -> Response {
  match store.refresh(&principal).await {
    Ok(()) => (StatusCode::SEE_OTHER, [(header::LOCATION, ROUTE)]).into_response(),
    Err(error) => {
      let status = store.status().await;
      render_search(
        notes_url,
        status,
        String::new(),
        Some(Err(error.message)),
        REFRESH_ERROR_TITLE,
        None,
      )
      .await
    }
  }
}

async fn render_search(
  notes_url: Option<String>,
  status: Status,
  query: String,
  results: Option<StdResult<Vec<Hit>, String>>,
  error_title: &'static str,
  sync_status: Option<VaultSyncStatus>,
) -> Response {
  let context = Cx::default();
  let cx = &context;
  let waiting = search_waiting(&status);
  let refreshing = status.ready && matches!(status.phase, Phase::Refreshing);
  let sync_line = sync_status.as_ref().map(|status| {
    let label = match status.phase {
      VaultSyncPhase::NotConfigured => "not configured",
      VaultSyncPhase::Synced => "in sync",
      VaultSyncPhase::LocalOnly => "local only",
      VaultSyncPhase::Pending => "waiting to run",
      VaultSyncPhase::Conflict => "needs attention",
      VaultSyncPhase::Failed => "failed",
    };
    status.destination.as_ref().map_or_else(
      || format!("Sync: {label} — {}", status.detail),
      |destination| format!("Sync: {label} to {destination} — {}", status.detail),
    )
  });
  let document = layout_with_refresh(
    cx,
    TITLE,
    Some(DESCRIPTION),
    ROUTE_STYLESHEET,
    "vault-page",
    waiting.then_some(2),
    view! {
        (site_header(cx, notes_url.is_some(), true))
        <div class="vault-shell">
            <main class="vault-main">
                <h1>(TITLE)</h1>
                <p class="vault-description">(DESCRIPTION)</p>
                <form
                    class="vault-search-form"
                    method="get"
                    action=(ROUTE)
                    role="search"
                >
                    <input
                        type="search"
                        name="q"
                        value=(query.as_str())
                        placeholder=(SEARCH_PLACEHOLDER)
                        aria-label=(LABEL)
                        autofocus=(!waiting)
                        disabled=(waiting)
                    >
                    <button class="vault-button" type="submit" disabled=(waiting)>
                        (SEARCH_BUTTON)
                    </button>
                </form>
                <form method="post" action="/vault/starter">
                    <p>
                        "Add the starter rules, skills, and internal help docs. Existing files are kept; the next sync pass commits them."
                    </p>
                    <button class="vault-button" type="submit">
                        "Add starter rules, skills, and docs"
                    </button>
                </form>
                if let Some(sync_line) = &sync_line {
                    <p class="vault-connect-state">(sync_line.as_str())</p>
                    <form method="post" action=(SYNC_ROUTE)>
                        <button class="vault-button" type="submit">"Sync now"</button>
                    </form>
                }
                <form method="post" action="/vault/validate">
                    <button class="vault-button" type="submit">"Validate vault"</button>
                </form>
                <p>
                    <a href=(SHARE_ROUTE)>"Sharing and collaborators"</a>
                </p>
                <p>
                    <a href=(PROPOSALS_ROUTE)>"Agent proposals"</a>
                </p>
                <div id="vault-index-status" data-status-url=(STATUS_ROUTE)>
                    (index_controls(&status, cx))
                </div>
                if refreshing {
                    <script src=(STATUS_SCRIPT_ROUTE) defer=(true)></script>
                }
                if let Some(results) = results {
                    (results_view(results, &query, error_title, cx))
                } else if status.ready && query.trim().is_empty() {
                    <section class="vault-empty">
                        <h2>(PROMPT_TITLE)</h2>
                        <p>(PROMPT_BODY)</p>
                    </section>
                }
            </main>
        </div>
        (site_footer(cx, notes_url.is_some(), true))
    },
  );
  render_document(document, cx, "vault search").await
}

const fn role_label(role: Role) -> &'static str {
  match role {
    Role::Viewer => "viewer",
    Role::Editor => "editor",
    Role::Owner => "owner",
  }
}

const fn role_blurb(role: Role) -> &'static str {
  match role {
    Role::Viewer => "can read public and internal entries",
    Role::Editor => "can read public and internal entries and edit internal ones",
    Role::Owner => "has full access, like the owner",
  }
}

fn role_from_form(value: Option<&String>) -> Role {
  match value.map(String::as_str) {
    Some("editor") => Role::Editor,
    Some("owner") => Role::Owner,
    _ => Role::Viewer,
  }
}

/// Invite lifetime from the sharing form: `day`/`week`/`month` from
/// now, anything else (the `never` option) unexpiring.
fn invite_expiry(form: &HashMap<String, String>) -> Option<u64> {
  let seconds = match form.get("duration").map(String::as_str) {
    Some("day") => 24 * 60 * 60,
    Some("week") => 7 * 24 * 60 * 60,
    Some("month") => 30 * 24 * 60 * 60,
    _ => return None,
  };
  let now = std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map_or(0, |elapsed| elapsed.as_secs());
  Some(now.saturating_add(seconds))
}

/// `YYYY-MM-DD` (UTC) for a Unix timestamp, for invite and session rows.
fn format_unix_date(secs: u64) -> String {
  let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX) + 719_468;
  let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
  let doe = days - era * 146_097;
  let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
  let year_base = yoe + era * 400;
  let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
  let mp = (5 * doy + 2) / 153;
  let day = doy - (153 * mp + 2) / 5 + 1;
  let month = if mp < 10 { mp + 3 } else { mp - 9 };
  let year = if month <= 2 { year_base + 1 } else { year_base };
  format!("{year:04}-{month:02}-{day:02}")
}

fn invite_link_base(headers: &HeaderMap) -> String {
  match headers.get(header::HOST).and_then(|value| value.to_str().ok()) {
    Some(host) if !host.is_empty() => format!("http://{host}"),
    _ => String::new(),
  }
}

fn invite_link(base: &str, opaque: &str) -> String {
  format!("{base}{INVITE_ROUTE}?invite={opaque}")
}

async fn sharing_view(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  Extension(principal): Extension<Principal>,
  headers: HeaderMap,
) -> Response {
  let notes_available = notes_url.is_some();
  if !principal.scopes.admin {
    return sharing_forbidden(notes_available).await;
  }
  render_sharing(vault, None, None, invite_link_base(&headers), notes_available).await
}

async fn sharing_action(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  Extension(principal): Extension<Principal>,
  headers: HeaderMap,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  if !principal.scopes.admin {
    return sharing_forbidden(notes_available).await;
  }
  let base = invite_link_base(&headers);
  match form.get("action").map(String::as_str) {
    Some("create") => {
      let label = form
        .get("label")
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
      let created = vault
        .invite_create(label, role_from_form(form.get("role")), invite_expiry(&form))
        .await;
      render_sharing(vault, Some(created), None, base, notes_available).await
    }
    Some("revoke-invite") => {
      let outcome = match form.get("id") {
        Some(id) => match vault.invite_revoke(id).await {
          Ok(true) => Ok(format!("Invite {id} revoked; its sessions and token are dead.")),
          Ok(false) => Err(format!("Invite {id} was not found.")),
          Err(error) => Err(error),
        },
        None => Err("Missing invite id.".to_owned()),
      };
      render_sharing(vault, None, Some(outcome), base, notes_available).await
    }
    Some("revoke-session") => {
      let outcome = match form.get("id") {
        Some(id) => match vault.revoke_collaborator_session(id).await {
          Ok(true) => Ok(format!("Session {id} revoked.")),
          Ok(false) => Err(format!("Session {id} was not found.")),
          Err(error) => Err(error),
        },
        None => Err("Missing session id.".to_owned()),
      };
      render_sharing(vault, None, Some(outcome), base, notes_available).await
    }
    Some("grant-band") => {
      let outcome = match (
        form.get("subject"),
        form
          .get("visibility")
          .and_then(|value| Visibility::try_parse(value).ok()),
        form.get("access").and_then(|value| Access::parse_label(value)),
      ) {
        (Some(subject), Some(visibility), Some(access)) if !subject.trim().is_empty() => vault
          .grant_create(subject.clone(), GrantTarget::Visibility(visibility), access)
          .await
          .map(|grant| {
            format!(
              "Granted {} access on {}.",
              grant.access.label(),
              grant_target_label(&grant)
            )
          }),
        _ => Err("Choose an invite, a visibility band, and an access level.".to_owned()),
      };
      render_sharing(vault, None, Some(outcome), base, notes_available).await
    }
    Some("revoke-grant") => {
      let outcome = match form.get("id") {
        Some(id) => match vault.grant_revoke(id).await {
          Ok(true) => Ok(format!("Grant {id} revoked.")),
          Ok(false) => Err(format!("Grant {id} was not found.")),
          Err(error) => Err(error),
        },
        None => Err("Missing grant id.".to_owned()),
      };
      render_sharing(vault, None, Some(outcome), base, notes_available).await
    }
    _ => StatusCode::BAD_REQUEST.into_response(),
  }
}

const fn visibility_label(visibility: Visibility) -> &'static str {
  match visibility {
    Visibility::Public => "public",
    Visibility::Internal => "internal",
    Visibility::Private => "private",
  }
}

fn grant_target_label(grant: &GrantSummary) -> String {
  match (&grant.entry, grant.visibility) {
    (Some(entry), _) => format!("entry {entry}"),
    (None, Some(band)) => format!("{} band", visibility_label(band)),
    (None, None) => "unknown target".to_owned(),
  }
}

fn subject_label(invites: &[InviteSummary], subject: &str) -> String {
  invites
    .iter()
    .find(|invite| invite.id == subject)
    .and_then(|invite| invite.label.clone())
    .unwrap_or_else(|| subject.to_owned())
}

async fn sharing_forbidden(notes_available: bool) -> Response {
  let context = Cx::default();
  let cx = &context;
  let mut response = render_document(
    layout(
      cx,
      "Sharing",
      None,
      ROUTE_STYLESHEET,
      "vault-page",
      view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
          <main class="vault-main">
            <h1>"Sharing"</h1>
            <section class="vault-error" role="alert">
              <p>"Only the vault owner can manage invites and collaborator sessions."</p>
            </section>
          </main>
        </div>
        (site_footer(cx, notes_available, true))
      },
    ),
    cx,
    "vault sharing",
  )
  .await;
  *response.status_mut() = StatusCode::FORBIDDEN;
  response
}

#[allow(clippy::too_many_lines)]
async fn render_sharing(
  vault: Arc<dyn VaultSearch>,
  created: Option<StdResult<CreatedInvite, String>>,
  notice: Option<StdResult<String, String>>,
  link_base: String,
  notes_available: bool,
) -> Response {
  let invites = vault.invites().await;
  let grants = vault.grants().await;
  let sessions = vault.collaborator_sessions().await;
  let created_link = created
    .as_ref()
    .and_then(|result| result.as_ref().ok())
    .map(|invite| invite_link(&link_base, &invite.opaque));
  let created_error = created.as_ref().and_then(|result| result.as_ref().err());
  let (notice_message, notice_error) = match notice {
    Some(Ok(message)) => (Some(message), None),
    Some(Err(error)) => (None, Some(error)),
    None => (None, None),
  };
  let context = Cx::default();
  let cx = &context;
  let document = layout(
    cx,
    "Sharing",
    Some("Invite collaborators with single-use links (§5.2)."),
    ROUTE_STYLESHEET,
    "vault-page",
    view! {
      (site_header(cx, notes_available, true))
      <div class="vault-shell">
        <main class="vault-main vault-entry">
          <h1>"Sharing"</h1>
          <p class="vault-description">
            "An invite link carries its own credential. Whoever opens it accepts once and gets a browser session plus a personal API token for tools, both under the invite role. Private entries stay owner-only; revoking an invite kills its sessions and token."
          </p>
          if let Some(link) = created_link.as_deref() {
            <section class="vault-notice" role="status">
              <p>"New invite link — copy it now; it is shown only once:"</p>
              <p class="vault-entry-path"><code>(link)</code></p>
            </section>
          }
          if let Some(error) = created_error {
            <section class="vault-error" role="alert">
              <h2>"Could not create the invite"</h2>
              <p>(error)</p>
            </section>
          }
          if let Some(message) = notice_message.as_deref() {
            <p class="vault-notice" role="status">(message)</p>
          }
          if let Some(error) = notice_error.as_deref() {
            <section class="vault-error" role="alert">
              <p>(error)</p>
            </section>
          }
          <form class="vault-sharing-create" method="post" action=(SHARE_ROUTE)>
            <input type="hidden" name="action" value="create">
            <label>
              "Name (optional) "
              <input type="text" name="label" placeholder="Alex">
            </label>
            <label>
              "Role "
              <select name="role">
                <option value="viewer">"Viewer — read only"</option>
                <option value="editor">"Editor — read and write internal"</option>
              </select>
            </label>
            <label>
              "Link expires "
              <select name="duration">
                <option value="day">"After 1 day"</option>
                <option value="week" selected=(true)>"After 1 week"</option>
                <option value="month">"After 1 month"</option>
                <option value="never">"Never"</option>
              </select>
            </label>
            <button class="vault-button" type="submit">"Create invite link"</button>
          </form>
          <h2>"Invites"</h2>
          if invites.is_empty() {
            <p>"No invites yet."</p>
          } else {
            <ul class="vault-sharing-list">
              for invite in &invites {
                <li>
                  <p>
                    <strong>(invite.label.as_deref().unwrap_or(invite.id.as_str()))</strong>
                    " · "
                    (role_label(invite.role))
                    " · created "
                    (format_unix_date(invite.created))
                    " · "
                    if let Some(expires) = invite.expires_at {
                      "expires "
                      (format_unix_date(expires))
                    } else {
                      "never expires"
                    }
                  </p>
                  <p>
                    if let Some(redeemed) = invite.redeemed_at {
                      "Redeemed "
                      (format_unix_date(redeemed))
                      " · "
                      (invite.session_ids.len())
                      " session(s)"
                      if invite.token_id.is_some() {
                        " · token issued"
                      }
                      if let Some(email) = &invite.email {
                        " · sign-in "
                        (email.as_str())
                      }
                    } else {
                      "Awaiting acceptance"
                    }
                  </p>
                  <form method="post" action=(SHARE_ROUTE)>
                    <input type="hidden" name="action" value="revoke-invite">
                    <input type="hidden" name="id" value=(invite.id.as_str())>
                    <button class="vault-button" type="submit">"Revoke invite"</button>
                  </form>
                </li>
              }
            </ul>
          }
          <h2>"Access grants"</h2>
          <p class="vault-description">
            "A grant widens one invited collaborator beyond their role: a single entry (set it on the entry page), or a whole visibility band here. Revoking an invite revokes its grants."
          </p>
          if grants.is_empty() {
            <p>"No grants yet."</p>
          } else {
            <ul class="vault-sharing-list">
              for grant in &grants {
                <li>
                  <p>
                    <strong>(subject_label(&invites, grant.subject.as_str()))</strong>
                    " · "
                    (grant_target_label(grant))
                    " · "
                    (grant.access.label())
                    " · granted "
                    (format_unix_date(grant.created))
                  </p>
                  <form method="post" action=(SHARE_ROUTE)>
                    <input type="hidden" name="action" value="revoke-grant">
                    <input type="hidden" name="id" value=(grant.id.as_str())>
                    <button class="vault-button" type="submit">"Revoke grant"</button>
                  </form>
                </li>
              }
            </ul>
          }
          if invites.is_empty() {
            <p>"Create an invite first, then grant band access here."</p>
          } else {
            <form class="vault-sharing-create" method="post" action=(SHARE_ROUTE)>
              <input type="hidden" name="action" value="grant-band">
              <label>
                "Invite "
                <select name="subject">
                  for invite in &invites {
                    <option value=(invite.id.as_str())>(invite.label.as_deref().unwrap_or(invite.id.as_str()))</option>
                  }
                </select>
              </label>
              <label>
                "Band "
                <select name="visibility">
                  <option value="public">"Public"</option>
                  <option value="internal">"Internal"</option>
                  <option value="private">"Private"</option>
                </select>
              </label>
              <label>
                "Access "
                <select name="access">
                  <option value="read">"Read"</option>
                  <option value="write">"Write"</option>
                </select>
              </label>
              <button class="vault-button" type="submit">"Grant band access"</button>
            </form>
          }
          <h2>"Collaborator sessions"</h2>
          if sessions.is_empty() {
            <p>"No active sessions."</p>
          } else {
            <ul class="vault-sharing-list">
              for session in &sessions {
                <li>
                  <p>
                    (role_label(session.role))
                    " · invite "
                    (session.invite_id.as_str())
                    " · signed in "
                    (format_unix_date(session.created))
                    if let Some(used) = session.last_used {
                      " · last used "
                      (format_unix_date(used))
                    }
                  </p>
                  <form method="post" action=(SHARE_ROUTE)>
                    <input type="hidden" name="action" value="revoke-session">
                    <input type="hidden" name="id" value=(session.id.as_str())>
                    <button class="vault-button" type="submit">"Revoke session"</button>
                  </form>
                </li>
              }
            </ul>
          }
        </main>
      </div>
      (site_footer(cx, notes_available, true))
    },
  );
  render_document(document, cx, "vault sharing").await
}

async fn proposals_view(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  Extension(principal): Extension<Principal>,
  axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  if !principal.scopes.admin {
    return proposals_forbidden(notes_available).await;
  }
  let selected = params.get("proposal").cloned();
  let diff = match &selected {
    Some(id) => Some(vault.proposal_diff(id).await),
    None => None,
  };
  render_proposals(vault, selected, diff, None, notes_available).await
}

async fn proposals_action(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  Extension(principal): Extension<Principal>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  if !principal.scopes.admin {
    return proposals_forbidden(notes_available).await;
  }
  let id = form.get("id").cloned().unwrap_or_default();
  let outcome = match form.get("action").map(String::as_str) {
    Some("approve") => vault
      .proposal_approve(&id)
      .await
      .map(|proposal| match proposal.decision_commit.as_deref() {
        Some(commit) => format!(
          "Proposal {} approved; {commit} landed on the canonical branch.",
          proposal.id
        ),
        None => format!("Proposal {} approved.", proposal.id),
      }),
    Some("reject") => vault
      .proposal_reject(&id)
      .await
      .map(|proposal| format!("Proposal {} rejected; the canonical vault is untouched.", proposal.id)),
    _ => Err("Choose approve or reject.".to_owned()),
  };
  render_proposals(vault, Some(id), None, Some(outcome), notes_available).await
}

async fn proposals_forbidden(notes_available: bool) -> Response {
  let context = Cx::default();
  let cx = &context;
  let mut response = render_document(
    layout(
      cx,
      "Agent proposals",
      None,
      ROUTE_STYLESHEET,
      "vault-page",
      view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
          <main class="vault-main">
            <h1>"Agent proposals"</h1>
            <section class="vault-error" role="alert">
              <p>"Only the vault owner can review agent proposals."</p>
            </section>
          </main>
        </div>
        (site_footer(cx, notes_available, true))
      },
    ),
    cx,
    "vault proposals",
  )
  .await;
  *response.status_mut() = StatusCode::FORBIDDEN;
  response
}

#[allow(clippy::too_many_lines)]
async fn render_proposals(
  vault: Arc<dyn VaultSearch>,
  selected: Option<String>,
  diff: Option<StdResult<String, String>>,
  notice: Option<StdResult<String, String>>,
  notes_available: bool,
) -> Response {
  let proposals = vault.proposals().await;
  let selected_proposal = selected
    .as_deref()
    .and_then(|id| proposals.iter().find(|proposal| proposal.id == id).cloned());
  let (notice_message, notice_error) = match notice {
    Some(Ok(message)) => (Some(message), None),
    Some(Err(error)) => (None, Some(error)),
    None => (None, None),
  };
  let (diff_text, diff_error) = match diff {
    Some(Ok(text)) => (Some(text), None),
    Some(Err(error)) => (None, Some(error)),
    None => (None, None),
  };
  let context = Cx::default();
  let cx = &context;
  let document = layout(
    cx,
    "Agent proposals",
    Some("Review what AI agents proposed; nothing lands until you approve it (§8)."),
    ROUTE_STYLESHEET,
    "vault-page",
    view! {
      (site_header(cx, notes_available, true))
      <div class="vault-shell">
        <main class="vault-main vault-entry">
          <h1>"Agent proposals"</h1>
          <p class="vault-description">
            "Agents propose; the owner decides. Approving lands the change on the canonical branch as an agent-authored commit after re-checking it still applies; rejecting discards the prepared change and leaves the vault untouched. Agents cannot approve their own proposals."
          </p>
          if let Some(message) = notice_message.as_deref() {
            <p class="vault-notice" role="status">(message)</p>
          }
          if let Some(error) = notice_error.as_deref() {
            <section class="vault-error" role="alert">
              <p>(error)</p>
            </section>
          }
          if proposals.is_empty() {
            <p>"No agent proposals yet."</p>
          } else {
            <ul class="vault-sharing-list">
              for proposal in &proposals {
                <li>
                  <p>
                    <strong>(proposal.agent_name.as_str())</strong>
                    " · "
                    (proposal.operation.as_str())
                    " "
                    <a href=(format!("{PROPOSALS_ROUTE}?proposal={}", proposal.id))>(proposal.target_path.as_str())</a>
                    " · "
                    (proposal.status.as_str())
                    " · "
                    (visibility_label(proposal.visibility))
                    " · submitted "
                    (format_unix_date(proposal.created))
                  </p>
                  if let Some(session) = &proposal.session_label {
                    <p>
                      "Session "
                      (session.as_str())
                      if let Some(task) = &proposal.task_label {
                        " · task "
                        (task.as_str())
                      }
                    </p>
                  }
                  if let Some(decided) = proposal.decided_at {
                    <p>
                      "Decided "
                      (format_unix_date(decided))
                      if let Some(commit) = &proposal.decision_commit {
                        " · commit "
                        (commit.as_str())
                      }
                    </p>
                  }
                </li>
              }
            </ul>
          }
          if let Some(id) = selected.as_deref() {
            if let Some(proposal) = selected_proposal {
                <h2>"Selected proposal"</h2>
                <p class="vault-entry-path">(proposal.id.as_str())</p>
                if proposal.status == "pending" {
                  if let Some(text) = diff_text.as_deref() {
                    <pre class="vault-entry-content">(text)</pre>
                  }
                  if let Some(error) = diff_error.as_deref() {
                    <section class="vault-error" role="alert">
                      <p>(error)</p>
                    </section>
                  }
                  <form method="post" action=(PROPOSALS_ROUTE)>
                    <input type="hidden" name="action" value="approve">
                    <input type="hidden" name="id" value=(id)>
                    <button class="vault-button" type="submit">"Approve and land"</button>
                  </form>
                  <form method="post" action=(PROPOSALS_ROUTE)>
                    <input type="hidden" name="action" value="reject">
                    <input type="hidden" name="id" value=(id)>
                    <button class="vault-button" type="submit">"Reject proposal"</button>
                  </form>
                } else {
                  <p>
                    "This proposal is "
                    (proposal.status.as_str())
                    "; there is no diff left to review."
                  </p>
                }
            } else {
                <section class="vault-error" role="alert">
                  <p>"Proposal was not found."</p>
                </section>
            }
          }
        </main>
      </div>
      (site_footer(cx, notes_available, true))
    },
  );
  render_document(document, cx, "vault proposals").await
}

async fn invite_preview_view(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  let opaque = params.get("invite").cloned().unwrap_or_default();
  match vault.invite_preview(&opaque).await {
    // §5.2: previewing never burns the single-use link; only the
    // POST acceptance below redeems it.
    Some(invite) => render_invite_landing(notes_available, &opaque, &invite, None).await,
    None => {
      render_invite_invalid(
        notes_available,
        "This invite link is invalid, expired, or already used.",
      )
      .await
    }
  }
}

async fn invite_redeem_action(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  let opaque = form.get("invite").cloned().unwrap_or_default();
  let email = form.get("email").filter(|value| !value.trim().is_empty()).cloned();
  let password = form.get("password").filter(|value| !value.is_empty()).cloned();
  match vault.invite_redeem(&opaque, email, password).await {
    Ok(redeemed) => {
      let mut response = render_invite_welcome(notes_available, &redeemed).await;
      let cookie = format!(
        "{}={}; Path=/; HttpOnly; SameSite=Lax",
        configuration::COLLABORATOR_SESSION_COOKIE,
        redeemed.session_cookie
      );
      response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).expect("session cookie contains only token characters"),
      );
      response
    }
    Err(error) => match vault.invite_preview(&opaque).await {
      // The link is still live (e.g. the chosen password was too
      // short): let the collaborator fix the form and retry.
      Some(invite) => render_invite_landing(notes_available, &opaque, &invite, Some(error.as_str())).await,
      None => render_invite_invalid(notes_available, &error).await,
    },
  }
}

async fn render_invite_landing(
  notes_available: bool,
  opaque: &str,
  invite: &InviteSummary,
  error: Option<&str>,
) -> Response {
  let blurb = role_blurb(invite.role);
  let who = invite.label.as_deref().unwrap_or("The vault owner");
  let context = Cx::default();
  let cx = &context;
  let error_notice = match error {
    Some(message) => Child::new(view! {
      <section class="vault-error" role="alert">
        <p>(message)</p>
      </section>
    }),
    None => Child::new(view! { <span></span> }),
  };
  render_document(
    layout(
      cx,
      "Vault invitation",
      None,
      ROUTE_STYLESHEET,
      "vault-page",
      view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
          <main class="vault-main">
            <h1>"You are invited"</h1>
            <p class="vault-description">
              (who)
              " invited you to collaborate on this vault. As "
              (role_label(invite.role))
              ", you "
              (blurb)
              "."
            </p>
            <p>
              "Choose the email and password you will sign in with later — this link works once, your password keeps working. Accepting also shows a personal API token for your tools. Keep the token secret — anyone holding it has your role."
            </p>
            (error_notice)
            <form method="post" action=(INVITE_REDEEM_ROUTE)>
              <input type="hidden" name="invite" value=(opaque)>
              <label for="invite-email">"Email"</label>
              <input
                  id="invite-email"
                  name="email"
                  type="email"
                  required=(true)
                  autocomplete="email"
              >
              <label for="invite-password">"Password (8+ characters)"</label>
              <input
                  id="invite-password"
                  name="password"
                  type="password"
                  required=(true)
                  minlength="8"
                  autocomplete="new-password"
              >
              <button class="vault-button" type="submit">"Accept invitation"</button>
            </form>
            <p>
              "Already accepted an invite on this device? "
              <a href=(LOGIN_ROUTE)>"Sign in"</a>
              "."
            </p>
          </main>
        </div>
        (site_footer(cx, notes_available, true))
      },
    ),
    cx,
    "vault invitation",
  )
  .await
}

async fn render_invite_invalid(notes_available: bool, message: &str) -> Response {
  let context = Cx::default();
  let cx = &context;
  render_document(
    layout(
      cx,
      "Vault invitation",
      None,
      ROUTE_STYLESHEET,
      "vault-page",
      view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
          <main class="vault-main">
            <h1>"Invitation unavailable"</h1>
            <section class="vault-error" role="alert">
              <p>(message)</p>
            </section>
            <p>"Ask the vault owner for a fresh invite link."</p>
            <p>
              "Already have sign-in credentials? "
              <a href=(LOGIN_ROUTE)>"Sign in"</a>
              "."
            </p>
          </main>
        </div>
        (site_footer(cx, notes_available, true))
      },
    ),
    cx,
    "vault invitation",
  )
  .await
}

async fn render_invite_welcome(notes_available: bool, redeemed: &RedeemedInvite) -> Response {
  let blurb = role_blurb(redeemed.role);
  let name = redeemed.label.as_deref().unwrap_or("there");
  let context = Cx::default();
  let cx = &context;
  let email_notice = match &redeemed.email {
    Some(email) => Child::new(view! {
      <p>
        "You can sign in again later with "
        (email.as_str())
        " and the password you just chose."
      </p>
    }),
    None => Child::new(view! { <span></span> }),
  };
  render_document(
    layout(
      cx,
      "Welcome",
      None,
      ROUTE_STYLESHEET,
      "vault-page",
      view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
          <main class="vault-main">
            <h1>"Welcome"</h1>
            <p class="vault-description">
              (name)
              ", you now have "
              (role_label(redeemed.role))
              " access: you "
              (blurb)
              "."
            </p>
            <section class="vault-notice" role="status">
              <p>"Your API token (shown once — store it somewhere safe):"</p>
              <p class="vault-entry-path"><code>(redeemed.token_opaque.as_str())</code></p>
            </section>
            (email_notice)
            <p>
              <a href=(ROUTE)>"Open the vault"</a>
            </p>
          </main>
        </div>
        (site_footer(cx, notes_available, true))
      },
    ),
    cx,
    "vault invitation",
  )
  .await
}

async fn collaborator_login_view(Extension(notes_url): Extension<Option<String>>) -> Response {
  render_collaborator_login(notes_url.is_some(), None).await
}

async fn collaborator_sign_in_action(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  let email = form.get("email").cloned().unwrap_or_default();
  let password = form.get("password").cloned().unwrap_or_default();
  match vault.collaborator_sign_in(email, password).await {
    Ok(signed_in) => {
      let mut response = render_signin_welcome(notes_available, &signed_in).await;
      let cookie = format!(
        "{}={}; Path=/; HttpOnly; SameSite=Lax",
        configuration::COLLABORATOR_SESSION_COOKIE,
        signed_in.session_cookie
      );
      response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).expect("session cookie contains only token characters"),
      );
      response
    }
    Err(error) => render_collaborator_login(notes_available, Some(error.as_str())).await,
  }
}

async fn render_collaborator_login(notes_available: bool, error: Option<&str>) -> Response {
  let context = Cx::default();
  let cx = &context;
  let error_notice = match error {
    Some(message) => Child::new(view! {
      <section class="vault-error" role="alert">
        <p>(message)</p>
      </section>
    }),
    None => Child::new(view! { <span></span> }),
  };
  render_document(
    layout(
      cx,
      "Sign in",
      None,
      ROUTE_STYLESHEET,
      "vault-page",
      view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
          <main class="vault-main">
            <h1>"Sign in"</h1>
            <p class="vault-description">
              "Use the email and password you chose when you accepted your invite."
            </p>
            (error_notice)
            <form method="post" action=(LOGIN_ROUTE)>
              <label for="login-email">"Email"</label>
              <input
                  id="login-email"
                  name="email"
                  type="email"
                  required=(true)
                  autocomplete="email"
              >
              <label for="login-password">"Password"</label>
              <input
                  id="login-password"
                  name="password"
                  type="password"
                  required=(true)
                  autocomplete="current-password"
              >
              <button class="vault-button" type="submit">"Sign in"</button>
            </form>
          </main>
        </div>
        (site_footer(cx, notes_available, true))
      },
    ),
    cx,
    "collaborator sign-in",
  )
  .await
}

async fn render_signin_welcome(notes_available: bool, signed_in: &SignedInInvite) -> Response {
  let blurb = role_blurb(signed_in.role);
  let name = signed_in.label.as_deref().unwrap_or("there");
  let context = Cx::default();
  let cx = &context;
  render_document(
    layout(
      cx,
      "Welcome back",
      None,
      ROUTE_STYLESHEET,
      "vault-page",
      view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
          <main class="vault-main">
            <h1>"Welcome back"</h1>
            <p class="vault-description">
              (name)
              ", signed in as "
              (signed_in.email.as_str())
              ". You have "
              (role_label(signed_in.role))
              " access: you "
              (blurb)
              "."
            </p>
            <p>
              <a href=(ROUTE)>"Open the vault"</a>
            </p>
          </main>
        </div>
        (site_footer(cx, notes_available, true))
      },
    ),
    cx,
    "collaborator sign-in",
  )
  .await
}

async fn connect_view(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
) -> Response {
  let notes_available = notes_url.is_some();
  render_connect(vault, None, None, notes_available).await
}

async fn verify_connection(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
) -> Response {
  let notes_available = notes_url.is_some();
  let result = vault.verify_connection().await;
  render_connect(vault, Some(result), None, notes_available).await
}

async fn connect_client_action(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  let Some(client) = form.get("client").and_then(|value| ConnectClient::from_id(value)) else {
    return StatusCode::BAD_REQUEST.into_response();
  };
  let install = match form.get("action").map(String::as_str) {
    Some("install") if form.get("grant").map(String::as_str) == Some("yes") => true,
    Some("install") => return StatusCode::FORBIDDEN.into_response(),
    Some("remove") => false,
    _ => return StatusCode::BAD_REQUEST.into_response(),
  };
  let outcome = vault.connect_client_action(client, install).await;
  render_connect(vault, None, Some(outcome), notes_available).await
}

async fn connect_service_action(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  let outcome = match form.get("action").map(String::as_str) {
    Some("enable") => vault.local_service_action(true).await,
    Some("disable") => vault.local_service_action(false).await,
    _ => return StatusCode::BAD_REQUEST.into_response(),
  };
  render_connect(vault, None, Some(outcome), notes_available).await
}

// Keep the complete connection page in one view template so per-client policy remains visible together.
#[allow(clippy::too_many_lines)]
async fn render_connect(
  vault: Arc<dyn VaultSearch>,
  verification: Option<StdResult<String, String>>,
  action_result: Option<StdResult<String, String>>,
  notes_available: bool,
) -> Response {
  let command = vault.connection_command().await;
  let connection_error = vault.connection_error().await;
  let clients = vault.connect_clients().await;
  let service = vault.local_service_status().await;
  let (verification_message, verification_error) = match verification {
    Some(Ok(message)) => (Some(message), None),
    Some(Err(error)) => (None, Some(error)),
    None => (None, None),
  };
  // §4.2: one snippet implementation shared with `cli mcp install --print`.
  let ClientSnippets {
    codex,
    pi,
    hermes,
    hermes_home_manager,
    copilot,
    vscode,
  } = client_snippets(command.as_deref());
  let action_message = action_result.as_ref().and_then(|result| result.as_ref().ok());
  let action_error = action_result.as_ref().and_then(|result| result.as_ref().err());
  let client_status = |client| clients.iter().find(|status| status.client == client);
  let openbot_status = client_status(ConnectClient::OpenBot);
  let codex_status = client_status(ConnectClient::Codex);
  let pi_status = client_status(ConnectClient::Pi);
  let hermes_status = client_status(ConnectClient::Hermes);
  let copilot_status = client_status(ConnectClient::Copilot);
  let vscode_status = client_status(ConnectClient::Vscode);
  let context = Cx::default();
  let cx = &context;
  let document = layout(
    cx,
    "Connect an app",
    Some("Connect an MCP client to the app-managed read-only vault."),
    ROUTE_STYLESHEET,
    "vault-page",
    view! {
        (site_header(cx, notes_available, true))
        <div class="vault-shell">
            <main class="vault-main vault-entry">
                <h1>"Connect an app"</h1>
                <p class="vault-description">
                    "Connect an installed agent to search and read the app-managed read-only vault. The same connection stays current when you refresh the index."
                </p>
                if let Some(command) = command.as_deref() {
                    <p class="vault-entry-path">
                        "Stable command: "
                        (command)
                    </p>
                    <form
                        class="vault-connect-verify"
                        method="post"
                        action=(CONNECT_VERIFY_ROUTE)
                    >
                        <button class="vault-button" type="submit">
                            "Verify connection"
                        </button>
                    </form>
                } else {
                    if let Some(error) = connection_error.as_deref() {
                        <section class="vault-error" role="alert">
                            <h2>"The local connection is unavailable"</h2>
                            <p>(error)</p>
                        </section>
                    } else {
                        <section class="vault-status" role="status">
                            <p>
                                "Open Vault Search first to prepare the local connection."
                            </p>
                        </section>
                    }
                }
                if let Some(message) = verification_message.as_deref() {
                    <p class="vault-notice" role="status">(message)</p>
                }
                if let Some(error) = verification_error.as_deref() {
                    <section class="vault-error" role="alert">
                        <h2>"Connection could not be verified"</h2>
                        <p>(error)</p>
                    </section>
                }
                if let Some(message) = action_message {
                    <p class="vault-notice" role="status">(message)</p>
                }
                if let Some(error) = action_error {
                    <section class="vault-error" role="alert">
                        <h2>"Could not update the connection"</h2>
                        <p>(error)</p>
                    </section>
                }
                <section class="vault-connect-service">
                    <h2>"Start Vault Search at sign-in"</h2>
                    <p>(service.detail.as_str())</p>
                    if !matches!(
                        service.phase,
                        LocalServicePhase::Unsupported | LocalServicePhase::Failed,
                    ) {
                        <form
                            class="vault-connect-verify"
                            method="post"
                            action=(CONNECT_ACTION_ROUTE)
                        >
                            if !service.enabled {
                                <input type="hidden" name="action" value="enable">
                                <button class="vault-button" type="submit">
                                    "Enable autostart"
                                </button>
                            } else {
                                <input type="hidden" name="action" value="disable">
                                <button
                                    class="vault-button vault-button-secondary"
                                    type="submit"
                                >
                                    "Disable autostart"
                                </button>
                            }
                        </form>
                    }
                </section>
                <section class="vault-connect-client">
                    <h2>"OpenBot"</h2>
                    <p>
                        "Grant the OpenBot system account read-only access to committed vault entries, including private entries. Then ask an OpenBot agent to configure this launcher as a stdio MCP server and test it."
                    </p>
                    <p>
                        "Revoking access blocks new requests; a request already in progress may finish."
                    </p>
                    if let Some(status) = openbot_status {
                        <p class="vault-connect-state">(status.detail.as_str())</p>
                        if matches!(status.phase, ConnectClientPhase::Ready) {
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="openbot">
                                <input type="hidden" name="action" value="install">
                                <label>
                                    <input
                                        type="checkbox"
                                        name="grant"
                                        value="yes"
                                        required=(true)
                                    >
                                    <span>
                                        "Allow the OpenBot account to read all committed vault entries, including private entries."
                                    </span>
                                </label>
                                <button class="vault-button" type="submit">
                                    "Grant OpenBot access"
                                </button>
                            </form>
                        } else if matches!(
                                status.phase,
                                ConnectClientPhase::Installed
                                    | ConnectClientPhase::Conflict,
                            )
                            && status.removable {
                            if matches!(status.phase, ConnectClientPhase::Installed)
                                && status.managed {
                                <form
                                    class="vault-connect-install"
                                    method="post"
                                    action=(CONNECT_CLIENT_ACTION_ROUTE)
                                >
                                    <input type="hidden" name="client" value="openbot">
                                    <input type="hidden" name="action" value="install">
                                    <input type="hidden" name="grant" value="yes">
                                    <button class="vault-button" type="submit">
                                        "Connect and verify OpenBot"
                                    </button>
                                </form>
                            }
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="openbot">
                                <input type="hidden" name="action" value="remove">
                                <button
                                    class="vault-button vault-button-secondary"
                                    type="submit"
                                >
                                    "Revoke OpenBot access"
                                </button>
                            </form>
                            <pre class="vault-entry-content">
                                (status.config_path.as_str())
                            </pre>
                        }
                    }
                </section>
                <section class="vault-connect-client">
                    <h2>"Codex"</h2>
                    <p>
                        "User-level config, shared by Codex desktop, CLI, and IDE extension."
                    </p>
                    if let Some(status) = codex_status {
                        <p class="vault-connect-state">(status.detail.as_str())</p>
                        <p class="vault-entry-path">(status.config_path.as_str())</p>
                        if matches!(status.phase, ConnectClientPhase::Ready) {
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="codex">
                                <input type="hidden" name="action" value="install">
                                <label>
                                    <input
                                        type="checkbox"
                                        name="grant"
                                        value="yes"
                                        required=(true)
                                    >
                                    <span>
                                        "Allow Codex to read all committed vault entries, including private entries."
                                    </span>
                                </label>
                                <button
                                    class="vault-button"
                                    type="submit"
                                    disabled=(command.is_none())
                                >
                                    "Connect Codex"
                                </button>
                            </form>
                        } else if matches!(status.phase, ConnectClientPhase::Installed)
                            && status.removable {
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="codex">
                                <input type="hidden" name="action" value="remove">
                                <button
                                    class="vault-button vault-button-secondary"
                                    type="submit"
                                >
                                    "Disconnect Codex"
                                </button>
                            </form>
                        }
                    }
                    if codex_status.is_some_and(
                        |status| matches!(status.phase, ConnectClientPhase::Conflict),
                    ) {
                        <p class="vault-connect-state">
                            "The Codex server name is already used by another command. No setup snippet is shown so it cannot overwrite that entry. Rename or remove the existing entry yourself after reviewing its use."
                        </p>
                    } else {
                        <p>
                            "Manual setup: merge this entry into the user config above and preserve other MCP servers. Restart Codex after saving."
                        </p>
                        <pre class="vault-entry-content">(codex)</pre>
                    }
                </section>
                <section class="vault-connect-client">
                    <h2>"Pi"</h2>
                    <p>
                        "User-level config. Reload an active Pi session after connecting."
                    </p>
                    if let Some(status) = pi_status {
                        <p class="vault-connect-state">(status.detail.as_str())</p>
                        <p class="vault-entry-path">(status.config_path.as_str())</p>
                        if matches!(status.phase, ConnectClientPhase::Ready) {
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="pi">
                                <input type="hidden" name="action" value="install">
                                <label>
                                    <input
                                        type="checkbox"
                                        name="grant"
                                        value="yes"
                                        required=(true)
                                    >
                                    <span>
                                        "Allow Pi to read all committed vault entries, including private entries."
                                    </span>
                                </label>
                                <button
                                    class="vault-button"
                                    type="submit"
                                    disabled=(command.is_none())
                                >
                                    "Connect Pi"
                                </button>
                            </form>
                        } else if matches!(status.phase, ConnectClientPhase::Installed)
                            && status.removable {
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="pi">
                                <input type="hidden" name="action" value="remove">
                                <button
                                    class="vault-button vault-button-secondary"
                                    type="submit"
                                >
                                    "Disconnect Pi"
                                </button>
                            </form>
                        }
                    }
                    if pi_status.is_some_and(
                        |status| matches!(status.phase, ConnectClientPhase::Conflict),
                    ) {
                        <p class="vault-connect-state">
                            "The Pi server name is already used by another command. No setup snippet is shown so it cannot overwrite that entry. Rename or remove the existing entry yourself after reviewing its use."
                        </p>
                    } else {
                        <p>
                            "Manual setup: merge this entry under mcpServers in the user config above and preserve other MCP servers. Run /reload in an active Pi session."
                        </p>
                        <pre class="vault-entry-content">(pi)</pre>
                    }
                </section>
                <section class="vault-connect-client">
                    <h2>"Hermes"</h2>
                    <p>
                        "Hermes MCP connection for the active profile. Start a new session or reload MCP after setup."
                    </p>
                    if let Some(status) = hermes_status {
                        <p class="vault-connect-state">(status.detail.as_str())</p>
                        <p class="vault-entry-path">(status.config_path.as_str())</p>
                        if matches!(status.phase, ConnectClientPhase::Ready) {
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="hermes">
                                <input type="hidden" name="action" value="install">
                                <label>
                                    <input
                                        type="checkbox"
                                        name="grant"
                                        value="yes"
                                        required=(true)
                                    >
                                    <span>
                                        "Allow Hermes to read all committed vault entries, including private entries."
                                    </span>
                                </label>
                                <button
                                    class="vault-button"
                                    type="submit"
                                    disabled=(command.is_none())
                                >
                                    "Connect Hermes"
                                </button>
                            </form>
                        } else if matches!(status.phase, ConnectClientPhase::Installed)
                            && status.removable {
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="hermes">
                                <input type="hidden" name="action" value="remove">
                                <button
                                    class="vault-button vault-button-secondary"
                                    type="submit"
                                >
                                    "Disconnect Hermes"
                                </button>
                            </form>
                        }
                    }
                    if hermes_status.is_some_and(
                        |status| {
                            status.managed
                                && matches!(status.phase, ConnectClientPhase::Conflict)
                        },
                    ) {
                        <p class="vault-connect-state">
                            "Home Manager owns this Hermes profile, and its configured MCP server name is already in use. Review the declared MCP settings, update or remove that entry, activate Home Manager, then run /reload mcp."
                        </p>
                    } else if hermes_status.is_some_and(
                        |status| matches!(status.phase, ConnectClientPhase::Conflict),
                    ) {
                        <p class="vault-connect-state">
                            "The Hermes server name is already used by another command or has custom arguments. No setup snippet is shown so it cannot overwrite that entry. Rename or remove the existing entry yourself after reviewing its use."
                        </p>
                    } else if hermes_status.is_some_and(
                        |status| {
                            status.managed
                                && matches!(status.phase, ConnectClientPhase::Unavailable)
                        },
                    ) {
                        <p>
                            "Home Manager manages this Hermes config. Add this entry to the declared settings.mcp_servers for your Hermes profile, activate Home Manager, then run /reload mcp in Hermes."
                        </p>
                        if command.is_some() {
                            <pre class="vault-entry-content">(hermes_home_manager)</pre>
                        } else {
                            <p class="vault-connect-state">
                                "Open Vault Search and wait for the stable command to appear above. Use that path as the command in this declaration."
                            </p>
                        }
                    } else if hermes_status.is_some_and(|status| !status.managed) {
                        <p>
                            "Manual setup: merge this entry under mcp_servers in the user config above and preserve other MCP servers. Start a new session or run /reload mcp."
                        </p>
                        <pre class="vault-entry-content">(hermes)</pre>
                    }
                </section>
                <section class="vault-connect-client">
                    <h2>"VS Code Copilot Global"</h2>
                    <p>
                        "This installs into Copilot’s global config for this account. The VS Code editor-managed MCP profile is separate."
                    </p>
                    <p>
                        <a href="vscode://chat-customizations/open?page=mcp-servers">
                            "Open VS Code MCP settings, then choose Global > Copilot Global"
                        </a>
                    </p>
                    if let Some(status) = copilot_status {
                        <p class="vault-connect-state">(status.detail.as_str())</p>
                        <p class="vault-entry-path">(status.config_path.as_str())</p>
                        if matches!(status.phase, ConnectClientPhase::Ready) {
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="copilot">
                                <input type="hidden" name="action" value="install">
                                <label>
                                    <input
                                        type="checkbox"
                                        name="grant"
                                        value="yes"
                                        required=(true)
                                    >
                                    <span>
                                        "Allow Copilot to read all committed vault entries, including private entries."
                                    </span>
                                </label>
                                <button
                                    class="vault-button"
                                    type="submit"
                                    disabled=(command.is_none())
                                >
                                    "Connect Copilot"
                                </button>
                            </form>
                        } else if matches!(status.phase, ConnectClientPhase::Installed)
                            && status.removable {
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="copilot">
                                <input type="hidden" name="action" value="remove">
                                <button
                                    class="vault-button vault-button-secondary"
                                    type="submit"
                                >
                                    "Disconnect Copilot"
                                </button>
                            </form>
                        }
                    }
                    if copilot_status.is_some_and(
                        |status| matches!(status.phase, ConnectClientPhase::Conflict),
                    ) {
                        <p class="vault-connect-state">
                            "The Copilot Global server name is already used by another command or transport. No setup snippet is shown so it cannot overwrite that entry. Rename or remove the existing entry yourself after reviewing its use."
                        </p>
                    } else {
                        <p>
                            "Manual setup: merge this entry under mcpServers in Copilot Global, preserving other MCP servers. Restart or reload the Copilot session after saving."
                        </p>
                        <pre class="vault-entry-content">(copilot)</pre>
                    }
                </section>
                <section class="vault-connect-client">
                    <h2>"VS Code"</h2>
                    <p>
                        "This installs the portable MCP entry into this workspace’s .mcp.json (top-level mcpServers), the format VS Code and Copilot sessions read. Your account-wide connection stays in the Copilot config above."
                    </p>
                    if let Some(status) = vscode_status {
                        <p class="vault-connect-state">(status.detail.as_str())</p>
                        <p class="vault-entry-path">(status.config_path.as_str())</p>
                        if matches!(status.phase, ConnectClientPhase::Ready) {
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="vscode">
                                <input type="hidden" name="action" value="install">
                                <label>
                                    <input
                                        type="checkbox"
                                        name="grant"
                                        value="yes"
                                        required=(true)
                                    >
                                    <span>
                                        "Allow VS Code to read all committed vault entries, including private entries."
                                    </span>
                                </label>
                                <button
                                    class="vault-button"
                                    type="submit"
                                    disabled=(command.is_none())
                                >
                                    "Connect VS Code"
                                </button>
                            </form>
                        } else if matches!(status.phase, ConnectClientPhase::Installed)
                            && status.removable {
                            <form
                                class="vault-connect-install"
                                method="post"
                                action=(CONNECT_CLIENT_ACTION_ROUTE)
                            >
                                <input type="hidden" name="client" value="vscode">
                                <input type="hidden" name="action" value="remove">
                                <button
                                    class="vault-button vault-button-secondary"
                                    type="submit"
                                >
                                    "Disconnect VS Code"
                                </button>
                            </form>
                        }
                    }
                    if vscode_status.is_some_and(
                        |status| matches!(status.phase, ConnectClientPhase::Conflict),
                    ) {
                        <p class="vault-connect-state">
                            "The workspace .mcp.json server name is already used by another command. No setup snippet is shown so it cannot overwrite that entry. Rename or remove the existing entry yourself after reviewing its use."
                        </p>
                    } else {
                        <p>
                            "Manual setup: merge this entry under mcpServers in the workspace .mcp.json, preserving other MCP servers. Reload the workspace after saving."
                        </p>
                        <pre class="vault-entry-content">(vscode)</pre>
                    }
                </section>
            </main>
        </div>
        (site_footer(cx, notes_available, true))
    },
  );
  render_document(document, cx, "connect app").await
}

async fn load_draft(store: &Guarded<dyn Store>, principal: &Principal, path: &str) -> StdResult<Draft, String> {
  let entry = store
    .read(principal, EntryId::new(path))
    .await
    .map_err(|error| error.message)?;
  let (_, body) = split_markdown(&entry.content);
  Ok(Draft {
    id: entry.id,
    title: entry.title,
    body: body.to_owned(),
    revision: Some(entry.revision),
    base: None,
    visibility: entry.visibility,
    source: entry.source,
  })
}

async fn entry_view(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
  axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
) -> Response {
  let path = params.get("path").cloned().unwrap_or_default();
  let search_query = params.get("q").cloned().unwrap_or_default();
  if path.is_empty() {
    return StatusCode::BAD_REQUEST.into_response();
  }
  if params.get("edit").is_some_and(|value| value == "1") {
    return render_editor(
      notes_url,
      load_draft(&store, &principal, &path).await,
      Some(path),
      search_query,
      None,
      StatusCode::OK,
    )
    .await;
  }
  let saved = params.get("saved").is_some_and(|value| value == "1");
  entry_page(notes_url, vault, &store, &principal, &path, &search_query, saved, None).await
}

/// Data behind the owner-only share widget on the entry page (§6).
struct SharePanel {
  invites: Vec<InviteSummary>,
  entry_grants: Vec<GrantSummary>,
}

#[allow(clippy::too_many_arguments)]
async fn entry_page(
  notes_url: Option<String>,
  vault: Arc<dyn VaultSearch>,
  store: &Guarded<dyn Store>,
  principal: &Principal,
  path: &str,
  search_query: &str,
  saved: bool,
  notice: Option<StdResult<String, String>>,
) -> Response {
  let share_panel = if principal.scopes.admin {
    let invites = vault.invites().await;
    let entry_grants = vault
      .grants()
      .await
      .into_iter()
      .filter(|grant| grant.entry.as_deref() == Some(path))
      .collect();
    Some(SharePanel { invites, entry_grants })
  } else {
    None
  };
  let entry = store
    .read(principal, EntryId::new(path))
    .await
    .map_err(|error| error.message);
  render_entry(notes_url, entry, search_query.to_owned(), saved, share_panel, notice).await
}

/// Entry-page sharing (§6): grant or revoke one entry's per-entry
/// grants. Owner-only, like the sharing page itself.
async fn grant_action(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let notes_available = notes_url.is_some();
  if !principal.scopes.admin {
    return sharing_forbidden(notes_available).await;
  }
  let entry = form.get("entry").cloned().unwrap_or_default();
  let search_query = form.get("q").cloned().unwrap_or_default();
  if entry.is_empty() {
    return StatusCode::BAD_REQUEST.into_response();
  }
  let notice = match form.get("action").map(String::as_str) {
    Some("grant") => {
      match (
        form.get("subject"),
        form.get("access").and_then(|value| Access::parse_label(value)),
      ) {
        (Some(subject), Some(access)) if !subject.trim().is_empty() => vault
          .grant_create(subject.clone(), GrantTarget::Entry(entry.clone()), access)
          .await
          .map(|grant| format!("Shared with {} access.", grant.access.label())),
        _ => Err("Choose an invite and an access level.".to_owned()),
      }
    }
    Some("revoke") => match form.get("id") {
      Some(id) => match vault.grant_revoke(id).await {
        Ok(true) => Ok("Grant revoked.".to_owned()),
        Ok(false) => Err(format!("Grant {id} was not found.")),
        Err(error) => Err(error),
      },
      None => Err("Missing grant id.".to_owned()),
    },
    _ => return StatusCode::BAD_REQUEST.into_response(),
  };
  entry_page(
    notes_url,
    vault,
    &store,
    &principal,
    &entry,
    &search_query,
    false,
    Some(notice),
  )
  .await
}

async fn save_entry(
  Extension(notes_url): Extension<Option<String>>,
  Extension(store): Extension<Guarded<dyn Store>>,
  Extension(principal): Extension<Principal>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let path = form.get("path").cloned().unwrap_or_default();
  let search_query = form.get("q").cloned().unwrap_or_default();
  let revision = form.get("revision").cloned().unwrap_or_default();
  let Some(body) = form.get("body").cloned() else {
    return StatusCode::BAD_REQUEST.into_response();
  };
  if path.is_empty() || revision.is_empty() {
    return StatusCode::BAD_REQUEST.into_response();
  }
  // The form carries no visibility input: updates are gated on the
  // entry's stored visibility, and a create after a delete fails
  // closed at the most restrictive claim (§3.3).
  let draft = Draft {
    id: EntryId::new(&path),
    title: String::new(),
    body: body.clone(),
    revision: Some(Revision::new(&revision)),
    base: None,
    visibility: Visibility::Private,
    source: form.get("source").cloned().filter(|value| !value.is_empty()),
  };
  match store.save(&principal, draft).await {
    Ok(entry) => (
      StatusCode::SEE_OTHER,
      [(header::LOCATION, format!("{}&saved=1", entry_link(entry.id.as_str(), &search_query)))],
    )
      .into_response(),
    Err(error) if error.code == ErrorCode::RevisionConflict => render_editor(
      notes_url,
      load_draft(&store, &principal, &path).await,
      Some(path),
      search_query,
      Some((body, revision, "This entry changed since you opened it. Your submitted text is preserved below. Copy it before reloading the latest version.".to_owned())),
      StatusCode::CONFLICT,
    )
    .await,
    Err(error) => render_editor(
      notes_url,
      load_draft(&store, &principal, &path).await,
      Some(path),
      search_query,
      Some((body, revision, error.message)),
      StatusCode::INTERNAL_SERVER_ERROR,
    )
    .await,
  }
}

/// The owner-only per-entry share widget (§6) on the entry page.
fn entry_share_widget<'a>(cx: &'a Cx, panel: &'a SharePanel, path: &'a str, search_query: &'a str) -> Child<'a> {
  Child::new(view! {
      <section class="vault-share">
          <h2>"Shared with"</h2>
          if panel.entry_grants.is_empty() {
              <p>"No per-entry shares yet — access follows the visibility band."</p>
          } else {
              <ul class="vault-sharing-list">
                  for grant in &panel.entry_grants {
                      <li>
                          <p>
                              <strong>(subject_label(&panel.invites, grant.subject.as_str()))</strong>
                              " · "
                              (grant.access.label())
                          </p>
                          <form method="post" action=(GRANT_ROUTE)>
                              <input type="hidden" name="action" value="revoke">
                              <input type="hidden" name="entry" value=(path)>
                              <input type="hidden" name="q" value=(search_query)>
                              <input type="hidden" name="id" value=(grant.id.as_str())>
                              <button class="vault-button" type="submit">"Revoke"</button>
                          </form>
                      </li>
              }
          </ul>
      }
      if panel.invites.is_empty() {
          <p>"Create an invite on the Sharing page, then share this entry with them."</p>
      } else {
          <form method="post" action=(GRANT_ROUTE)>
              <input type="hidden" name="action" value="grant">
              <input type="hidden" name="entry" value=(path)>
              <input type="hidden" name="q" value=(search_query)>
              <label>
                  "Share with "
                  <select name="subject">
                      for invite in &panel.invites {
                          <option value=(invite.id.as_str())>(invite.label.as_deref().unwrap_or(invite.id.as_str()))</option>
                      }
                  </select>
              </label>
              <label>
                  "Access "
                  <select name="access">
                      <option value="read">"Read"</option>
                      <option value="write">"Write"</option>
                  </select>
              </label>
              <button class="vault-button" type="submit">"Share entry"</button>
          </form>
      }
    </section>
  })
}

async fn render_entry(
  notes_url: Option<String>,
  entry: StdResult<Entry, String>,
  search_query: String,
  saved: bool,
  share_panel: Option<SharePanel>,
  notice: Option<StdResult<String, String>>,
) -> Response {
  let (entry_title, entry_path, entry_markdown, entry_source, entry_error) = match entry {
    Ok(entry) => (
      Some(entry.title),
      Some(entry.id.into_string()),
      Some(entry.content),
      entry.source,
      None,
    ),
    Err(error) => (None, None, None, None, Some(error)),
  };
  let context = Cx::default();
  let cx = &context;
  let document = layout(
    cx,
    TITLE,
    Some(DESCRIPTION),
    ROUTE_STYLESHEET,
    "vault-page",
    view! {
        (site_header(cx, notes_url.is_some(), true))
        <div class="vault-shell">
            <main class="vault-main vault-entry">
                <a class="vault-back" href=(back_link(&search_query))>
                    "← "
                    (BACK_TO_RESULTS)
                </a>
                if let (Some(title), Some(path), Some(markdown)) = (
                    entry_title,
                    entry_path.as_deref(),
                    entry_markdown,
                ) {
                    <p class="vault-kicker">(SOURCE_LABEL)</p>
                    <h1>(title)</h1>
                    <p class="vault-entry-path">(path)</p>
                    if let Some(source_name) = &entry_source {
                        <p class="vault-entry-source">
                            "Source: "
                            (source_name)
                        </p>
                    }
                    <a class="vault-edit-link" href=(edit_link(path, &search_query))>
                        "Edit entry"
                    </a>
                    if let Some(panel) = &share_panel {
                        (entry_share_widget(cx, panel, path, &search_query))
                    }
                    <pre class="vault-entry-content">(markdown)</pre>
                }
                if saved && entry_error.is_none() {
                    <p class="vault-notice" role="status">"Changes saved."</p>
                }
                if let Some(Ok(message)) = &notice {
                    <p class="vault-notice" role="status">(message)</p>
                }
                if let Some(Err(error)) = &notice {
                    <section class="vault-error" role="alert">
                        <p>(error)</p>
                    </section>
                }
                if let Some(error) = entry_error {
                    <section class="vault-error" role="alert">
                        <h2>(ENTRY_ERROR_TITLE)</h2>
                        <p>(error)</p>
                    </section>
                }
            </main>
        </div>
        (site_footer(cx, notes_url.is_some(), true))
    },
  );
  render_document(document, cx, "vault entry").await
}

async fn render_editor(
  notes_url: Option<String>,
  draft: StdResult<Draft, String>,
  fallback_path: Option<String>,
  search_query: String,
  submitted: Option<(String, String, String)>,
  response_status: StatusCode,
) -> Response {
  let (title, draft_path, draft_body, draft_revision, draft_source, load_error) = match draft {
    Ok(draft) => (
      Some(draft.title),
      Some(draft.id.into_string()),
      Some(draft.body),
      Some(draft.revision.map_or_else(String::new, Revision::into_string)),
      draft.source,
      None,
    ),
    Err(error) => (None, fallback_path, None, None, None, Some(error)),
  };
  let path = draft_path.as_deref();
  let body = submitted
    .as_ref()
    .map(|(body, _, _)| body.as_str())
    .or(draft_body.as_deref());
  let revision = submitted
    .as_ref()
    .map(|(_, revision, _)| revision.as_str())
    .or(draft_revision.as_deref());
  let error = submitted
    .as_ref()
    .map(|(_, _, error)| error.as_str())
    .or(load_error.as_deref());
  let context = Cx::default();
  let cx = &context;
  let editor = EditorContent {
    title: title.as_deref(),
    path,
    body,
    revision,
    error,
    source: draft_source.as_deref(),
    search_query: &search_query,
    notes_available: notes_url.is_some(),
  };
  let document = layout(
    cx,
    TITLE,
    Some(DESCRIPTION),
    ROUTE_STYLESHEET,
    "vault-page",
    editor_content(cx, &editor),
  );
  let response = render_document(document, cx, "vault editor").await;
  if response.status() == StatusCode::OK {
    (response_status, response).into_response()
  } else {
    response
  }
}

struct EditorContent<'a> {
  title: Option<&'a str>,
  path: Option<&'a str>,
  body: Option<&'a str>,
  revision: Option<&'a str>,
  error: Option<&'a str>,
  source: Option<&'a str>,
  search_query: &'a str,
  notes_available: bool,
}

fn editor_content<'a>(cx: &'a Cx, content: &EditorContent<'a>) -> impl View + 'a {
  let EditorContent {
    title,
    path,
    body,
    revision,
    error,
    source,
    search_query,
    notes_available,
  } = *content;
  view! {
      (site_header(cx, notes_available, true))
      <div class="vault-shell">
          <main class="vault-main vault-entry">
              <a class="vault-back" href=(back_link(search_query))>
                  "← "
                  (BACK_TO_RESULTS)
              </a>
              <p class="vault-kicker">"LOCAL EDITOR"</p>
              if let Some(title) = title {
                  <h1>(title)</h1>
              } else {
                  <h1>"Edit vault entry"</h1>
              }
              if let Some(path) = path {
                  <p class="vault-entry-path">(path)</p>
              }
              <p class="vault-description">
                  "Edit the Markdown body. Frontmatter and visibility settings are preserved."
              </p>
              if let Some(error) = error {
                  <section class="vault-error" role="alert">
                      <h2>"Changes were not saved"</h2>
                      <p>(error)</p>
                      if let Some(path) = path {
                          <a
                              class="vault-reload-link"
                              href=(edit_link(path, search_query))
                          >
                              "Discard this draft and load the latest version"
                          </a>
                      }
                  </section>
              }
              if let (Some(path), Some(body), Some(revision)) = (path, body, revision) {
                  <form class="vault-editor-form" method="post" action=(ENTRY_ROUTE)>
                      <input type="hidden" name="path" value=(path)>
                      <input type="hidden" name="q" value=(search_query)>
                      <input type="hidden" name="revision" value=(revision)>
                      if let Some(source_name) = source {
                          <input type="hidden" name="source" value=(source_name)>
                      }
                      <label for="vault-body">"Markdown body"</label>
                      <textarea id="vault-body" name="body" rows="24" spellcheck="false">
                          "\n"
                          (body)
                      </textarea>
                      <div class="vault-editor-actions">
                          <a class="vault-cancel" href=(entry_link(path, search_query))>
                              "Cancel"
                          </a>
                          <button class="vault-button" type="submit">
                              "Save changes"
                          </button>
                      </div>
                  </form>
              }
          </main>
      </div>
      (site_footer(cx, notes_available, true))
  }
}

const fn search_waiting(status: &Status) -> bool {
  !status.ready && matches!(status.phase, Phase::SettingUp | Phase::Refreshing)
}

fn index_controls<'a>(status: &'a Status, cx: &'a Cx) -> Child<'a> {
  Child::new(view! {
      (status_view(status, cx))
      if status.ready || matches!(status.phase, Phase::Failed) {
          <form class="vault-refresh" method="post" action=(ROUTE)>
              if status.ready {
                  <span>(status_caption(status, cx))</span>
              }
              <button
                  type="submit"
                  disabled=(matches!(status.phase, Phase::Refreshing))
              >
                  (refresh_label(status.ready))
              </button>
          </form>
      }
  })
}

fn status_view<'a>(status: &'a Status, cx: &'a Cx) -> Child<'a> {
  match &status.phase {
    Phase::SettingUp if !status.ready => Child::new(view! {
        <section class="vault-status" role="status" aria-live="polite">
            <h2>(SETUP_TITLE)</h2>
            <p>(NOT_READY_HINT)</p>
        </section>
    }),
    Phase::SettingUp => Child::new(view! {
        <section class="vault-status" role="status" aria-live="polite">
            <h2>(SETUP_TITLE)</h2>
            <p>(STALE_LABEL)</p>
        </section>
    }),
    Phase::Failed if !status.ready => Child::new(view! {
        <section class="vault-status error" role="alert">
            <h2>(FAILED_TITLE)</h2>
            <p>(status.last_error.as_deref().unwrap_or(FAILED_BODY))</p>
            <p>(WORKING_SEARCH_HINT)</p>
        </section>
    }),
    Phase::Failed => Child::new(view! {
        <section class="vault-status error" role="status">
            <h2>(STALE_LABEL)</h2>
            <p>(status.last_error.as_deref().unwrap_or(FAILED_BODY))</p>
        </section>
    }),
    Phase::Refreshing if !status.ready => Child::new(view! {
        <section class="vault-status" role="status" aria-live="polite">
            <h2>(SETUP_TITLE)</h2>
            <p>(NOT_READY_HINT)</p>
        </section>
    }),
    Phase::Refreshing => Child::new(view! {
        <section class="vault-status" role="status" aria-live="polite">
            <h2>(REFRESHING_LABEL)</h2>
            <p>(STALE_LABEL)</p>
        </section>
    }),
    Phase::Ready => Child::new(view! { <p class="vault-status" role="status">(READY_LABEL)</p> }),
  }
}

fn status_caption<'a>(status: &'a Status, cx: &'a Cx) -> Child<'a> {
  if let Some(commit) = status.source_commit.as_deref() {
    Child::new(view! {
        "Index source: "
        (commit)
    })
  } else {
    Child::new(view! { "Refresh when you want to check for new changes." })
  }
}

const fn refresh_label(ready: bool) -> &'static str {
  if ready { REFRESH_BUTTON } else { RETRY_BUTTON }
}

fn results_view<'a>(
  results: StdResult<Vec<Hit>, String>,
  query: &'a str,
  error_title: &'a str,
  cx: &'a Cx,
) -> Child<'a> {
  match results {
    Ok(results) if results.is_empty() => Child::new(view! {
        <section class="vault-empty">
            <h2>(EMPTY_TITLE)</h2>
            <p>(EMPTY_BODY)</p>
        </section>
    }),
    Ok(results) => Child::new(view! {
        <section class="vault-results" aria-live="polite">
            <h2>
                (RESULT_COUNT)
                " · "
                (results.len())
            </h2>
            <div class="vault-result-list">
                for result in results {
                    <a class="vault-result" href=(entry_link(result.id.as_str(), query))>
                        <h3>(result.title)</h3>
                        <p>(result.snippet)</p>
                        <p class="vault-path">(result.id.as_str())</p>
                        if let Some(source) = &result.source {
                            <p class="vault-source">(source)</p>
                        }
                    </a>
                }
            </div>
        </section>
    }),
    Err(error) => Child::new(view! {
        <section class="vault-error" role="alert">
            <h2>(error_title)</h2>
            <p>(error)</p>
        </section>
    }),
  }
}

async fn render_document(document: impl View, cx: &Cx, label: &str) -> Response {
  match document.single().await {
    Ok(page) => Html(page.render(cx)).into_response(),
    Err(error) => {
      eprintln!("{label} rendering failed: {error}");
      StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
  }
}

fn entry_link(path: &str, query: &str) -> String {
  let mut serializer = form_urlencoded::Serializer::new(String::new());
  serializer.append_pair("path", path).append_pair("q", query);
  let query = serializer.finish();
  format!("{ENTRY_ROUTE}?{query}")
}

fn edit_link(path: &str, query: &str) -> String {
  let mut serializer = form_urlencoded::Serializer::new(String::new());
  serializer
    .append_pair("path", path)
    .append_pair("q", query)
    .append_pair("edit", "1");
  format!("{ENTRY_ROUTE}?{}", serializer.finish())
}

fn back_link(query: &str) -> String {
  let mut serializer = form_urlencoded::Serializer::new(String::new());
  serializer.append_pair("q", query);
  let query = serializer.finish();
  format!("{ROUTE}?{query}")
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    axum::{
      body::Body,
      http::Request,
    },
    std::sync::Mutex,
    tower::ServiceExt,
    web_shared::content::ProposalOverview,
  };

  type CreatedInviteRecord = (Option<String>, Role, Option<u64>);

  struct MockVault {
    setup_status: VaultSetupStatus,
    prefill: VaultSetupPrefill,
    validation_error: Option<String>,
    setup_requests: Mutex<Vec<VaultSetupRequest>>,
    preview_requests: Mutex<Vec<PathBuf>>,
    created_invites: Mutex<Vec<CreatedInviteRecord>>,
    proposals_data: Vec<ProposalOverview>,
    proposal_decisions: Mutex<Vec<(String, String)>>,
    stored_grants: Mutex<Vec<GrantSummary>>,
    redeemed: Mutex<bool>,
  }

  impl MockVault {
    fn new(setup_status: VaultSetupStatus) -> Self {
      Self {
        setup_status,
        prefill: VaultSetupPrefill::EMPTY,
        validation_error: None,
        setup_requests: Mutex::new(Vec::new()),
        preview_requests: Mutex::new(Vec::new()),
        created_invites: Mutex::new(Vec::new()),
        proposals_data: Vec::new(),
        proposal_decisions: Mutex::new(Vec::new()),
        stored_grants: Mutex::new(Vec::new()),
        redeemed: Mutex::new(false),
      }
    }
  }

  fn pending_proposal() -> ProposalOverview {
    ProposalOverview {
      id: "prop-1".to_owned(),
      agent_name: "researcher".to_owned(),
      agent_id: "agent-1".to_owned(),
      operation: "create".to_owned(),
      target_path: "internal/memory/facts/smoke.md".to_owned(),
      visibility: Visibility::Internal,
      area: "memory".to_owned(),
      status: "pending".to_owned(),
      created: 1_700_000_000,
      decided_at: None,
      decision_commit: None,
      session_label: Some("s-1".to_owned()),
      task_label: None,
    }
  }

  impl VaultSearch for MockVault {
    fn setup_status(&self) -> VaultFuture<'_, VaultSetupStatus> {
      let status = self.setup_status.clone();
      Box::pin(async move { status })
    }

    fn setup_prefill(&self) -> VaultFuture<'_, VaultSetupPrefill> {
      let prefill = self.prefill.clone();
      Box::pin(async move { prefill })
    }

    fn setup(&self, request: VaultSetupRequest) -> VaultFuture<'_, StdResult<VaultSetupOutcome, String>> {
      self.setup_requests.lock().expect("setup request lock").push(request);
      Box::pin(async {
        Ok(VaultSetupOutcome {
          path: PathBuf::from("/vault"),
          remote_url: None,
          backup_path: None,
          seed_summary: None,
        })
      })
    }

    fn adoption_preview(&self, path: PathBuf) -> VaultFuture<'_, StdResult<VaultAdoptionPreview, String>> {
      self
        .preview_requests
        .lock()
        .expect("preview request lock")
        .push(path.clone());
      Box::pin(async move {
        Ok(VaultAdoptionPreview {
          backup_path: Some(path.join(configuration::BACKUP_DIR_NAME)),
          path,
          top_level_entries: vec!["notes.txt".into(), "old".into()],
          files: 3,
          directories: 2,
          symlinks: 1,
          bytes: 42,
        })
      })
    }

    fn seed_starter(&self) -> VaultFuture<'_, StdResult<String, String>> {
      Box::pin(async { Ok("21 entries added".into()) })
    }

    fn validate(&self) -> VaultFuture<'_, StdResult<String, String>> {
      let error = self.validation_error.clone();
      Box::pin(async move { error.map_or_else(|| Ok("vault: 21 entries valid".into()), Err) })
    }
    fn grant_create(
      &self,
      subject: String,
      target: GrantTarget,
      access: Access,
    ) -> VaultFuture<'_, StdResult<GrantSummary, String>> {
      let summary = {
        let mut grants = self.stored_grants.lock().expect("grants lock");
        let (entry, visibility) = match target {
          GrantTarget::Entry(id) => (Some(id), None),
          GrantTarget::Visibility(band) => (None, Some(band)),
        };
        let summary = GrantSummary {
          id: format!("testgrant{}", grants.len() + 1),
          subject,
          entry,
          visibility,
          access,
          created: 1_700_000_000,
        };
        grants.push(summary.clone());
        summary
      };
      Box::pin(async move { Ok(summary) })
    }

    fn grants(&self) -> VaultFuture<'_, Vec<GrantSummary>> {
      let grants = self.stored_grants.lock().expect("grants lock").clone();
      Box::pin(async move { grants })
    }

    fn grant_revoke(&self, id: &str) -> VaultFuture<'_, StdResult<bool, String>> {
      let removed = {
        let mut grants = self.stored_grants.lock().expect("grants lock");
        let before = grants.len();
        grants.retain(|grant| grant.id != id);
        grants.len() != before
      };
      Box::pin(async move { Ok(removed) })
    }

    fn proposals(&self) -> VaultFuture<'_, Vec<ProposalOverview>> {
      let proposals = self.proposals_data.clone();
      Box::pin(async move { proposals })
    }

    fn proposal_diff(&self, id: &str) -> VaultFuture<'_, StdResult<String, String>> {
      let id = id.to_owned();
      let found = self.proposals_data.iter().any(|proposal| proposal.id == id);
      Box::pin(async move {
        if found {
          Ok("+PROPOSED body\n".to_owned())
        } else {
          Err(format!("proposal {id} not found"))
        }
      })
    }

    fn proposal_approve(&self, id: &str) -> VaultFuture<'_, StdResult<ProposalOverview, String>> {
      let id = id.to_owned();
      self
        .proposal_decisions
        .lock()
        .expect("proposal decisions lock")
        .push(("approve".to_owned(), id.clone()));
      let overview = self.proposals_data.iter().find(|proposal| proposal.id == id).cloned();
      Box::pin(async move {
        let mut overview = overview.ok_or_else(|| format!("proposal {id} not found"))?;
        overview.status = "approved".to_owned();
        overview.decision_commit = Some("abc123".to_owned());
        Ok(overview)
      })
    }

    fn proposal_reject(&self, id: &str) -> VaultFuture<'_, StdResult<ProposalOverview, String>> {
      let id = id.to_owned();
      self
        .proposal_decisions
        .lock()
        .expect("proposal decisions lock")
        .push(("reject".to_owned(), id.clone()));
      let overview = self.proposals_data.iter().find(|proposal| proposal.id == id).cloned();
      Box::pin(async move {
        let mut overview = overview.ok_or_else(|| format!("proposal {id} not found"))?;
        overview.status = "rejected".to_owned();
        Ok(overview)
      })
    }

    fn invite_create(
      &self,
      label: Option<String>,
      role: Role,
      expires_at: Option<u64>,
    ) -> VaultFuture<'_, StdResult<CreatedInvite, String>> {
      self
        .created_invites
        .lock()
        .expect("created invites lock")
        .push((label, role, expires_at));
      Box::pin(async move {
        Ok(CreatedInvite {
          id: "testinvite".into(),
          opaque: "v1.testinvite.testsecret".into(),
          role,
          expires_at,
        })
      })
    }

    fn invite_preview(&self, opaque: &str) -> VaultFuture<'_, Option<InviteSummary>> {
      let hit = opaque == "v1.testinvite.testsecret";
      Box::pin(async move {
        hit.then_some(InviteSummary {
          id: "testinvite".into(),
          label: Some("Alex".into()),
          role: Role::Editor,
          created: 1_700_000_000,
          expires_at: None,
          redeemed_at: None,
          session_ids: Vec::new(),
          token_id: None,
          email: None,
        })
      })
    }

    fn invite_redeem(
      &self,
      opaque: &str,
      _email: Option<String>,
      _password: Option<String>,
    ) -> VaultFuture<'_, StdResult<RedeemedInvite, String>> {
      let accepted = {
        let mut redeemed = self.redeemed.lock().expect("redeemed lock");
        let accepted = opaque == "v1.testinvite.testsecret" && !*redeemed;
        if accepted {
          *redeemed = true;
        }
        accepted
      };
      let result = accepted.then_some(RedeemedInvite {
        session_cookie: "v1.testsession.testsecret".into(),
        token_opaque: "v1.testtoken.testsecret".into(),
        role: Role::Editor,
        label: Some("Alex".into()),
        email: Some("alex@example.com".into()),
      });
      Box::pin(async move { result.ok_or_else(|| "This invite link is invalid or has expired.".to_owned()) })
    }

    fn collaborator_sign_in(
      &self,
      email: String,
      password: String,
    ) -> VaultFuture<'_, StdResult<SignedInInvite, String>> {
      let accepted = email == "alex@example.com" && password == "correct horse battery";
      let result = accepted.then_some(SignedInInvite {
        session_cookie: "v1.testsession.testsecret".into(),
        email,
        role: Role::Editor,
        label: Some("Alex".into()),
      });
      Box::pin(async move { result.ok_or_else(|| "Email or password is incorrect.".to_owned()) })
    }

    fn invites(&self) -> VaultFuture<'_, Vec<InviteSummary>> {
      Box::pin(async {
        vec![InviteSummary {
          id: "testinvite".into(),
          label: Some("Alex".into()),
          role: Role::Editor,
          created: 1_700_000_000,
          expires_at: Some(1_800_000_000),
          redeemed_at: None,
          session_ids: Vec::new(),
          token_id: None,
          email: None,
        }]
      })
    }
  }

  /// Test double for the entry store the pages run on.
  struct MockStore;

  impl Store for MockStore {
    fn search(&self, _principal: &Principal, _query: Query) -> VaultFuture<'_, StdResult<Vec<Hit>, ApiError>> {
      Box::pin(std::future::ready(Ok(Vec::new())))
    }

    fn read(&self, _principal: &Principal, id: EntryId) -> VaultFuture<'_, StdResult<Entry, ApiError>> {
      Box::pin(std::future::ready(Ok(Entry {
        id,
        title: "Note".into(),
        content: "---\ntitle: Note\n---\nBody\n".into(),
        revision: Revision::new("rev-1"),
        visibility: Visibility::Private,
        source: None,
      })))
    }

    fn save(&self, _principal: &Principal, draft: Draft) -> VaultFuture<'_, StdResult<Entry, ApiError>> {
      let entry = Entry {
        id: draft.id,
        title: draft.title,
        content: draft.body,
        revision: Revision::new("rev-2"),
        visibility: draft.visibility,
        source: None,
      };
      Box::pin(std::future::ready(Ok(entry)))
    }

    fn set_visibility(
      &self,
      _principal: &Principal,
      id: EntryId,
      to: Visibility,
      _revision: Revision,
    ) -> VaultFuture<'_, StdResult<Entry, ApiError>> {
      let entry = Entry {
        id,
        title: "Note".into(),
        content: "---\ntitle: Note\n---\nBody\n".into(),
        revision: Revision::new("rev-2"),
        visibility: to,
        source: None,
      };
      Box::pin(std::future::ready(Ok(entry)))
    }

    fn delete(&self, _principal: &Principal, _id: EntryId) -> VaultFuture<'_, StdResult<(), ApiError>> {
      Box::pin(std::future::ready(Ok(())))
    }

    fn status(&self) -> VaultFuture<'_, Status> {
      Box::pin(std::future::ready(Status {
        phase: Phase::Failed,
        ready: false,
        last_error: None,
        source_commit: None,
      }))
    }

    fn refresh(&self, _principal: &Principal) -> VaultFuture<'_, StdResult<(), ApiError>> {
      Box::pin(std::future::ready(Ok(())))
    }
  }

  fn app(vault: Arc<dyn VaultSearch>) -> Router {
    // The annotation matters: `Extension<Guarded<MockStore>>` would not
    // satisfy a handler that extracts `Extension<Guarded<dyn Store>>`.
    let store: Guarded<dyn Store> = Guarded::new(Arc::new(MockStore));
    routes()
      .layer(Extension(None::<String>))
      .layer(Extension(vault))
      .layer(Extension(store))
      .layer(Extension(Principal::owner()))
  }

  fn app_as(vault: Arc<dyn VaultSearch>, principal: Principal) -> Router {
    let store: Guarded<dyn Store> = Guarded::new(Arc::new(MockStore));
    routes()
      .layer(Extension(None::<String>))
      .layer(Extension(vault))
      .layer(Extension(store))
      .layer(Extension(principal))
  }

  async fn body_text(response: Response) -> String {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
      .await
      .expect("response body");
    String::from_utf8(bytes.to_vec()).expect("HTML body")
  }

  fn site_nav<'a>(html: &'a str, class: &str) -> &'a str {
    let marker = format!("<nav class=\"{class}\"");
    let start = html.find(&marker).expect("navigation start");
    let end = html[start..].find("</nav>").expect("navigation end") + start;
    &html[start..end]
  }

  async fn request(app: Router, method: &str, uri: &str, body: &str) -> Response {
    app
      .oneshot(
        Request::builder()
          .method(method)
          .uri(uri)
          .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
          .body(Body::from(body.to_owned()))
          .expect("request"),
      )
      .await
      .expect("router response")
  }

  #[tokio::test]
  async fn openbot_grant_requires_explicit_confirmation() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/vault"),
      remote_url: None,
    }));
    let response = request(
      app(vault),
      "POST",
      CONNECT_CLIENT_ACTION_ROUTE,
      "client=openbot&action=install",
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
  }

  #[tokio::test]
  async fn starter_action_reports_the_result() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/vault"),
      remote_url: None,
    }));
    let response = request(app(vault), "POST", "/vault/starter", "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("Starter entries installed"));
    assert!(html.contains("21 entries added"));
  }

  #[tokio::test]
  async fn validation_action_reports_the_result() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/vault"),
      remote_url: None,
    }));
    let response = request(app(vault), "POST", "/vault/validate", "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("Vault validation passed"));
    assert!(html.contains("vault: 21 entries valid"));
  }

  #[tokio::test]
  async fn validation_action_reports_and_escapes_failure() {
    let mut vault = MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/vault"),
      remote_url: None,
    });
    vault.validation_error = Some("invalid <entry>".into());
    let response = request(app(Arc::new(vault)), "POST", "/vault/validate", "").await;
    let html = body_text(response).await;
    assert!(html.contains("Vault validation failed"));
    assert!(html.contains("invalid &lt;entry&gt;"));
    assert!(!html.contains("invalid <entry>"));
  }

  #[tokio::test]
  async fn missing_setup_status_shows_setup_form() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::NotConfigured));
    let response = request(app(vault), "GET", ROUTE, "").await;

    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("Set up your vault"));
    assert!(html.contains("name=\"source\""));
    assert!(html.contains("Create a private GitHub repository"));
    assert!(html.contains("Create a private GitLab repository"));
    assert!(html.contains("Google Drive synced folder"));
  }

  #[tokio::test]
  async fn setup_prefill_from_the_front_door_prepopulates_the_wizard() {
    let mut mock = MockVault::new(VaultSetupStatus::NotConfigured);
    mock.prefill = VaultSetupPrefill {
      name: Some("Ada Notes".into()),
      path: Some("/home/ada/Google Drive/My Drive/notes".into()),
      source: Some("drive".into()),
      seed: Some("no".into()),
      ..VaultSetupPrefill::EMPTY
    };
    let vault: Arc<dyn VaultSearch> = Arc::new(mock);
    let response = request(app(vault), "GET", ROUTE, "").await;

    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("value=\"Ada Notes\""), "{html}");
    assert!(html.contains("/home/ada/Google Drive/My Drive/notes"), "{html}");
    assert!(html.contains("value=\"drive\" selected"), "{html}");
    assert!(html.contains("value=\"no\" selected"), "{html}");
  }

  #[tokio::test]
  async fn unrelated_setup_error_is_shown_without_setup_form() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::Failed {
      detail: "vault configuration could not be read".into(),
    }));
    let response = request(app(vault), "GET", ROUTE, "").await;

    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("vault configuration could not be read"));
    assert!(!html.contains("name=\"source\""));
  }

  #[tokio::test]
  async fn valid_setup_forms_are_mapped_and_submitted() {
    let cases = [
      (
        "name=Notes&path=%2Ftmp%2Fnotes&source=local",
        VaultSetupRequest {
          name: "Notes".into(),
          path: PathBuf::from("/tmp/notes"),
          source: VaultSetupSource::Local,
        },
      ),
      (
        "name=Notes&path=%2Ftmp%2Fnotes&source=existing&adopt-confirm=yes",
        VaultSetupRequest {
          name: "Notes".into(),
          path: PathBuf::from("/tmp/notes"),
          source: VaultSetupSource::ExistingRepository { confirmed: true },
        },
      ),
      (
        "name=Notes&path=%2Ftmp%2Fnotes&source=clone&url=https%3A%2F%2Fexample.test%2Fnotes.git",
        VaultSetupRequest {
          name: "Notes".into(),
          path: PathBuf::from("/tmp/notes"),
          source: VaultSetupSource::Clone {
            url: "https://example.test/notes.git".into(),
          },
        },
      ),
      (
        "name=Notes&path=%2Ftmp%2Fnotes&source=github&owner=team&repository=notes",
        VaultSetupRequest {
          name: "Notes".into(),
          path: PathBuf::from("/tmp/notes"),
          source: VaultSetupSource::GitHub {
            owner: "team".into(),
            repository: "notes".into(),
          },
        },
      ),
      (
        "name=Notes&path=%2Ftmp%2Fnotes&source=gitlab&namespace=team&repository=notes",
        VaultSetupRequest {
          name: "Notes".into(),
          path: PathBuf::from("/tmp/notes"),
          source: VaultSetupSource::GitLab {
            namespace: "team".into(),
            repository: "notes".into(),
          },
        },
      ),
      (
        "name=Notes&path=%2Ftmp%2Fnotes&source=drive",
        VaultSetupRequest {
          name: "Notes".into(),
          path: PathBuf::from("/tmp/notes"),
          source: VaultSetupSource::GoogleDrive,
        },
      ),
    ];

    for (body, expected) in cases {
      let mock = Arc::new(MockVault::new(VaultSetupStatus::NotConfigured));
      let vault: Arc<dyn VaultSearch> = mock.clone();
      let response = request(app(vault), "POST", SETUP_ROUTE, body).await;

      assert_eq!(response.status(), StatusCode::SEE_OTHER);
      assert_eq!(response.headers()[header::LOCATION], ROUTE);
      assert_eq!(*mock.setup_requests.lock().expect("setup request lock"), vec![expected]);
    }
  }

  #[tokio::test]
  async fn invalid_setup_form_reports_missing_provider_fields_without_invocation() {
    let mock = Arc::new(MockVault::new(VaultSetupStatus::NotConfigured));
    let response = request(
      app(mock.clone()),
      "POST",
      SETUP_ROUTE,
      "name=Notes&path=%2Ftmp%2Fnotes&source=github&repository=notes",
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert!(
      body_text(response)
        .await
        .contains("Enter the GitHub owner or organization.")
    );
    assert!(mock.setup_requests.lock().expect("setup request lock").is_empty());
  }

  #[tokio::test]
  async fn unconfirmed_adoption_is_refused_without_invocation() {
    let mock = Arc::new(MockVault::new(VaultSetupStatus::NotConfigured));
    let response = request(
      app(mock.clone()),
      "POST",
      SETUP_ROUTE,
      "name=Notes&path=%2Ftmp%2Fnotes&source=existing",
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert!(body_text(response).await.contains(&format!(
      "Preview this repository first, then confirm that existing files will move into a {} folder",
      configuration::BACKUP_DIR_NAME
    )));
    assert!(mock.setup_requests.lock().expect("setup request lock").is_empty());
  }

  #[tokio::test]
  async fn adoption_preview_shows_resolved_inventory_without_invoking_setup() {
    let mock = Arc::new(MockVault::new(VaultSetupStatus::NotConfigured));
    let response = request(
      app(mock.clone()),
      "POST",
      SETUP_ROUTE,
      "name=Notes&path=%2Ftmp%2Fnotes&source=existing&action=preview",
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(body.contains("/tmp/notes"), "{body}");
    assert!(
      body.contains(&format!("/tmp/notes/{}", configuration::BACKUP_DIR_NAME)),
      "{body}"
    );
    assert!(body.contains("notes.txt, old"), "{body}");
    assert!(body.contains("Confirm adoption"), "{body}");
    assert_eq!(
      *mock.preview_requests.lock().expect("preview request lock"),
      vec![PathBuf::from("/tmp/notes")]
    );
    assert!(mock.setup_requests.lock().expect("setup request lock").is_empty());
  }

  #[tokio::test]
  async fn adoption_preview_is_only_for_existing_repositories() {
    let mock = Arc::new(MockVault::new(VaultSetupStatus::NotConfigured));
    let response = request(
      app(mock.clone()),
      "POST",
      SETUP_ROUTE,
      "name=Notes&path=%2Ftmp%2Fnotes&source=local&action=preview",
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert!(
      body_text(response)
        .await
        .contains("Preview is available only for an existing local Git repository.")
    );
    assert!(mock.preview_requests.lock().expect("preview request lock").is_empty());
    assert!(mock.setup_requests.lock().expect("setup request lock").is_empty());
  }

  #[tokio::test]
  async fn configured_vault_page_links_to_adoption() {
    let mock = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/tmp/current-vault"),
      remote_url: None,
    }));
    let vault: Arc<dyn VaultSearch> = mock.clone();
    let response = request(app(vault), "GET", ROUTE, "").await;

    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(body.contains(ADOPT_ROUTE), "{body}");
    assert!(body.contains("Adopt a repository"), "{body}");
  }

  #[tokio::test]
  async fn adoption_preview_and_confirm_work_when_configured() {
    let mock = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/tmp/current-vault"),
      remote_url: None,
    }));
    let preview_response = request(
      app(mock.clone()),
      "POST",
      ADOPT_ROUTE,
      "name=Adopted&path=%2Ftmp%2Fnotes&action=preview",
    )
    .await;

    assert_eq!(preview_response.status(), StatusCode::OK);
    let body = body_text(preview_response).await;
    assert!(
      body.contains(&format!("/tmp/notes/{}", configuration::BACKUP_DIR_NAME)),
      "{body}"
    );
    assert!(body.contains("Confirm adoption"), "{body}");
    assert!(mock.setup_requests.lock().expect("setup request lock").is_empty());

    let confirm_response = request(
      app(mock.clone()),
      "POST",
      ADOPT_ROUTE,
      "name=Adopted&path=%2Ftmp%2Fnotes&source=existing&adopt-confirm=yes&action=confirm",
    )
    .await;

    assert_eq!(confirm_response.status(), StatusCode::SEE_OTHER);
    assert_eq!(confirm_response.headers()[header::LOCATION], ROUTE);
    assert_eq!(
      *mock.setup_requests.lock().expect("setup request lock"),
      vec![VaultSetupRequest {
        name: "Adopted".into(),
        path: PathBuf::from("/tmp/notes"),
        source: VaultSetupSource::ExistingRepository { confirmed: true },
      }]
    );
  }

  #[tokio::test]
  async fn adoption_confirm_without_preview_is_refused_when_configured() {
    let mock = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/tmp/current-vault"),
      remote_url: None,
    }));
    let response = request(
      app(mock.clone()),
      "POST",
      ADOPT_ROUTE,
      "name=Adopted&path=%2Ftmp%2Fnotes&action=confirm",
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert!(
      body_text(response)
        .await
        .contains("Preview this repository first, then confirm")
    );
    assert!(mock.setup_requests.lock().expect("setup request lock").is_empty());
  }

  #[tokio::test]
  async fn proposals_page_lists_pending_proposal_with_diff_and_decision_forms() {
    let vault = Arc::new(MockVault {
      proposals_data: vec![pending_proposal()],
      ..MockVault::new(VaultSetupStatus::Configured {
        path: PathBuf::from("/vault"),
        remote_url: None,
      })
    });
    let uri = format!("{PROPOSALS_ROUTE}?proposal=prop-1");
    let response = request(app(vault.clone()), "GET", &uri, "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("researcher"), "agent listed: {html}");
    assert!(html.contains("internal/memory/facts/smoke.md"), "target listed");
    assert!(html.contains("+PROPOSED body"), "diff shown");
    assert!(html.contains("Approve and land"), "approve form shown");
    assert!(html.contains("Reject proposal"), "reject form shown");
  }

  #[tokio::test]
  async fn proposals_page_is_owner_only() {
    let vault = Arc::new(MockVault {
      proposals_data: vec![pending_proposal()],
      ..MockVault::new(VaultSetupStatus::Configured {
        path: PathBuf::from("/vault"),
        remote_url: None,
      })
    });
    let viewer = Principal::session("session-1", Role::Viewer);
    let response = request(app_as(vault, viewer), "GET", PROPOSALS_ROUTE, "").await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let html = body_text(response).await;
    assert!(
      html.contains("Only the vault owner can review agent proposals."),
      "{html}"
    );
  }

  #[tokio::test]
  async fn proposal_approve_and_reject_post_to_the_service() {
    let vault = Arc::new(MockVault {
      proposals_data: vec![pending_proposal()],
      ..MockVault::new(VaultSetupStatus::Configured {
        path: PathBuf::from("/vault"),
        remote_url: None,
      })
    });
    let response = request(app(vault.clone()), "POST", PROPOSALS_ROUTE, "action=approve&id=prop-1").await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("approved"), "approval notice: {html}");
    assert!(html.contains("abc123"), "decision commit shown: {html}");
    let response = request(app(vault.clone()), "POST", PROPOSALS_ROUTE, "action=reject&id=prop-1").await;
    assert_eq!(response.status(), StatusCode::OK);
    let decisions = vault.proposal_decisions.lock().expect("decisions lock").clone();
    assert_eq!(
      decisions,
      vec![
        ("approve".to_owned(), "prop-1".to_owned()),
        ("reject".to_owned(), "prop-1".to_owned()),
      ]
    );
  }

  #[tokio::test]
  async fn sharing_page_is_owner_only() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/vault"),
      remote_url: None,
    }));
    let viewer = Principal::session("session-1", Role::Viewer);
    let response = request(app_as(vault.clone(), viewer), "GET", SHARE_ROUTE, "").await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let response = request(app(vault), "GET", SHARE_ROUTE, "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("Create invite link"), "{html}");
    assert!(html.contains("Alex"), "{html}");
  }

  #[tokio::test]
  async fn owner_creates_invite_and_the_link_shows_once() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/vault"),
      remote_url: None,
    }));
    let response = request(
      app(vault.clone()),
      "POST",
      SHARE_ROUTE,
      "action=create&label=Alex&role=editor&duration=week",
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("/vault/invite?invite=v1.testinvite.testsecret"), "{html}");
    let created = vault.created_invites.lock().expect("created invites lock").clone();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].0.as_deref(), Some("Alex"));
    assert_eq!(created[0].1, Role::Editor);
    assert!(created[0].2.is_some(), "a week-long invite expires");
  }

  #[tokio::test]
  async fn preview_does_not_burn_the_invite_but_redeem_sets_the_session_cookie() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/vault"),
      remote_url: None,
    }));
    let response = request(
      app(vault.clone()),
      "GET",
      "/vault/invite?invite=v1.testinvite.testsecret",
      "",
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("Accept invitation"), "{html}");
    assert!(
      !*vault.redeemed.lock().expect("redeemed lock"),
      "previewing must not redeem"
    );

    let response = request(
      app(vault.clone()),
      "POST",
      INVITE_REDEEM_ROUTE,
      "invite=v1.testinvite.testsecret",
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response
      .headers()
      .get(header::SET_COOKIE)
      .and_then(|value| value.to_str().ok())
      .unwrap_or_default()
      .to_owned();
    assert!(
      cookie.contains(&format!(
        "{}=v1.testsession.testsecret",
        configuration::COLLABORATOR_SESSION_COOKIE
      )),
      "{cookie}"
    );
    let html = body_text(response).await;
    assert!(html.contains("v1.testtoken.testsecret"), "{html}");
    assert!(*vault.redeemed.lock().expect("redeemed lock"));

    // Single use: the second redemption is refused.
    let response = request(
      app(vault),
      "POST",
      INVITE_REDEEM_ROUTE,
      "invite=v1.testinvite.testsecret",
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("invalid or has expired"), "{html}");
  }

  #[tokio::test]
  async fn collaborator_signs_in_with_email_and_password_after_the_link_is_gone() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/vault"),
      remote_url: None,
    }));
    // The sign-in page renders without any session (the gate lets it
    // through pre-session; here the router alone is exercised).
    let response = request(app(vault.clone()), "GET", LOGIN_ROUTE, "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("Sign in"), "{html}");
    assert!(html.contains("name=\"email\""), "{html}");
    assert!(html.contains("name=\"password\""), "{html}");

    // A wrong password re-renders the form with the refusal and sets
    // no cookie.
    let response = request(
      app(vault.clone()),
      "POST",
      LOGIN_ROUTE,
      "email=alex%40example.com&password=wrong-password",
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().get(header::SET_COOKIE).is_none());
    let html = body_text(response).await;
    assert!(html.contains("Email or password is incorrect."), "{html}");

    // The right password signs in: fresh session cookie, welcome
    // page, and no tool token shown a second time.
    let response = request(
      app(vault),
      "POST",
      LOGIN_ROUTE,
      "email=alex%40example.com&password=correct+horse+battery",
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response
      .headers()
      .get(header::SET_COOKIE)
      .and_then(|value| value.to_str().ok())
      .unwrap_or_default()
      .to_owned();
    assert!(
      cookie.contains(&format!(
        "{}=v1.testsession.testsecret",
        configuration::COLLABORATOR_SESSION_COOKIE
      )),
      "{cookie}"
    );
    let html = body_text(response).await;
    assert!(html.contains("Welcome back"), "{html}");
    assert!(html.contains("alex@example.com"), "{html}");
    assert!(!html.contains("v1.testtoken.testsecret"), "{html}");
  }

  #[tokio::test]
  async fn sharing_page_lists_grants_and_the_owner_can_grant_a_band() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/vault"),
      remote_url: None,
    }));
    let response = request(
      app(vault.clone()),
      "POST",
      SHARE_ROUTE,
      "action=grant-band&subject=testinvite&visibility=private&access=write",
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("Access grants"), "{html}");
    assert!(html.contains("private band"), "{html}");
    assert!(html.contains("Granted write access"), "{html}");
    let grants = vault.stored_grants.lock().expect("grants lock").clone();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].subject, "testinvite");
    assert_eq!(grants[0].visibility, Some(Visibility::Private));
    assert_eq!(grants[0].access, Access::Write);
  }

  #[tokio::test]
  async fn entry_share_widget_is_admin_only_and_grants_the_entry() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::Configured {
      path: PathBuf::from("/vault"),
      remote_url: None,
    }));
    let response = request(app(vault.clone()), "GET", "/vault/entry?path=private%2Fplan.md", "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("Shared with"), "{html}");
    assert!(html.contains("Share entry"), "{html}");

    let response = request(
      app(vault.clone()),
      "POST",
      GRANT_ROUTE,
      "action=grant&entry=private%2Fplan.md&subject=testinvite&access=read",
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("Shared with read access."), "{html}");
    let grants = vault.stored_grants.lock().expect("grants lock").clone();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].entry.as_deref(), Some("private/plan.md"));
    assert_eq!(grants[0].access, Access::Read);

    // Collaborators never see the widget and cannot post to it.
    let viewer = Principal::session("session-1", Role::Viewer);
    let response = request(
      app_as(vault.clone(), viewer),
      "GET",
      "/vault/entry?path=private%2Fplan.md",
      "",
    )
    .await;
    // The mock store serves the (private) entry to the Guarded gate
    // only as its visibility allows; the widget must not render.
    let html = body_text(response).await;
    assert!(!html.contains("Share entry"), "{html}");
    let response = request(
      app_as(vault, Principal::session("session-2", Role::Editor)),
      "POST",
      GRANT_ROUTE,
      "action=grant&entry=private%2Fplan.md&subject=testinvite&access=write",
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
  }

  #[tokio::test]
  async fn local_router_mounts_the_api_v1_surface() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::NotConfigured));
    let router = local_router(
      Arc::new(Mutex::new(None)),
      vault,
      Guarded::new(Arc::new(MockStore)),
      None,
    );
    let response = request(router, "GET", "/api/v1/status", "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("ready"), "{html}");

    let vault = Arc::new(MockVault::new(VaultSetupStatus::NotConfigured));
    let router = local_router(
      Arc::new(Mutex::new(None)),
      vault,
      Guarded::new(Arc::new(MockStore)),
      None,
    );
    let response = request(router, "GET", "/api/v1/whoami", "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(body.contains("\"admin\":true"), "{body}");
  }

  #[tokio::test]
  async fn local_router_serves_developer_pages() {
    let vault = Arc::new(MockVault::new(VaultSetupStatus::NotConfigured));
    let router = local_router(
      Arc::new(Mutex::new(None)),
      vault.clone(),
      Guarded::new(Arc::new(MockStore)),
      None,
    );
    let response = request(router, "GET", "/", "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    for class in ["nav-cluster", "mobile-drawer"] {
      let nav = site_nav(&html, class);
      assert!(nav.contains("href=\"/vault\""), "{class}");
      assert!(!nav.contains("href=\"/notes\""), "{class}");
    }

    let router = local_router(
      Arc::new(Mutex::new(Some("https://notes.example.test".into()))),
      vault.clone(),
      Guarded::new(Arc::new(MockStore)),
      None,
    );
    let response = request(router, "GET", "/", "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    for class in ["nav-cluster", "mobile-drawer"] {
      let nav = site_nav(&html, class);
      assert!(nav.contains("href=\"/vault\""), "{class}");
      assert!(nav.contains("href=\"/notes\""), "{class}");
    }

    for (path, marker) in [("/docs", "Developer guide"), ("/presentation", configuration::APP_NAME)] {
      let router = local_router(
        Arc::new(Mutex::new(None)),
        vault.clone(),
        Guarded::new(Arc::new(MockStore)),
        None,
      );
      let response = request(router, "GET", path, "").await;
      assert_eq!(response.status(), StatusCode::OK);
      assert!(body_text(response).await.contains(marker));
    }

    // /docs carries the shared topnav and footer, not the export's own header.
    let router = local_router(
      Arc::new(Mutex::new(None)),
      vault.clone(),
      Guarded::new(Arc::new(MockStore)),
      None,
    );
    let response = request(router, "GET", "/docs", "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("class=\"topbar\""), "{html}");
    assert!(html.contains("class=\"site-footer\""), "{html}");
    assert!(html.contains("/styles/app.css"), "{html}");
    assert!(
      !html.contains("<header>"),
      "the export's own header was not replaced: {html}"
    );
    let router = local_router(
      Arc::new(Mutex::new(None)),
      vault,
      Guarded::new(Arc::new(MockStore)),
      None,
    );
    let response = request(router, "GET", "/presentation.pdf", "").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/pdf");
  }
}
