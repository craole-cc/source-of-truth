use {
  crate::__internal::prelude::*,
  sot_web_shared::content::{
    ConnectClient,
    ConnectClientPhase,
    LocalServicePhase,
  },
};
export_module!(pages::vault);

pub(crate) fn routes() -> Router {
  Router::new()
    .route(ROUTE, get(view).post(refresh))
    .route(CONNECT_ROUTE, get(connect_view))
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

async fn index_status(Extension(vault): Extension<Arc<dyn VaultSearch>>) -> Response {
  let status = vault.status().await;
  if matches!(status.phase, VaultPhase::SettingUp | VaultPhase::Refreshing) {
    return StatusCode::NO_CONTENT.into_response();
  }
  let context = Cx::default();
  let cx = &context;
  render_document(index_controls(&status, cx), cx, "vault index status").await
}

async fn view(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
) -> Response {
  let status = vault.status().await;
  let query = params.get("q").cloned();
  let results = match query
    .as_deref()
    .filter(|query| !search_waiting(&status) && !query.trim().is_empty())
  {
    Some(query) => match vault.search(query.to_owned(), 30).await {
      Ok(results) => Some(Ok(results)),
      Err(error) => Some(Err(error)),
    },
    None => None,
  };
  render_search(
    notes_url,
    status,
    query.unwrap_or_default(),
    results,
    SEARCH_ERROR_TITLE,
  )
  .await
}

async fn refresh(Extension(vault): Extension<Arc<dyn VaultSearch>>) -> Response {
  match vault.refresh().await {
    Ok(()) => (StatusCode::SEE_OTHER, [(header::LOCATION, ROUTE)]).into_response(),
    Err(error) => {
      let status = vault.status().await;
      render_search(None, status, String::new(), Some(Err(error)), REFRESH_ERROR_TITLE).await
    }
  }
}

async fn render_search(
  notes_url: Option<String>,
  status: VaultStatus,
  query: String,
  results: Option<StdResult<Vec<VaultSearchResult>, String>>,
  error_title: &'static str,
) -> Response {
  let context = Cx::default();
  let cx = &context;
  let waiting = search_waiting(&status);
  let refreshing = status.ready && matches!(status.phase, VaultPhase::Refreshing);
  let document = layout_with_refresh(
    cx,
    TITLE,
    Some(DESCRIPTION),
    ROUTE_STYLESHEET,
    "vault-page",
    waiting.then_some(2),
    view! {
        <div class="vault-shell">
            <header class="vault-header">
                <a class="brand vault-brand" href="/" aria-label=(home_content::LABEL)>
                    <span class="brand-mark" aria-hidden="true">"✳"</span>
                    <span>(BRAND)</span>
                </a>
                <nav class="header-actions" aria-label="Local navigation">
                    <a href="/">(HOME_LINK)</a>
                    <a href=(CONNECT_ROUTE)>(CONNECT_LABEL)</a>
                    if notes_url.is_some() {
                        <a href="/notes">(NOTES_LINK)</a>
                    }
                </nav>
            </header>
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
    },
  );
  render_document(document, cx, "vault search").await
}

async fn connect_view(Extension(vault): Extension<Arc<dyn VaultSearch>>) -> Response {
  render_connect(vault, None, None).await
}

async fn verify_connection(Extension(vault): Extension<Arc<dyn VaultSearch>>) -> Response {
  let result = vault.verify_connection().await;
  render_connect(vault, Some(result), None).await
}

async fn connect_client_action(
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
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
  render_connect(vault, None, Some(outcome)).await
}

async fn connect_service_action(
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let outcome = match form.get("action").map(String::as_str) {
    Some("enable") => vault.local_service_action(true).await,
    Some("disable") => vault.local_service_action(false).await,
    _ => return StatusCode::BAD_REQUEST.into_response(),
  };
  render_connect(vault, None, Some(outcome)).await
}

// Keep the complete connection page in one view template so per-client policy remains visible together.
#[allow(clippy::too_many_lines)]
async fn render_connect(
  vault: Arc<dyn VaultSearch>,
  verification: Option<StdResult<String, String>>,
  action_result: Option<StdResult<String, String>>,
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
  let (codex, pi, hermes, hermes_home_manager, copilot) = client_configs(command.as_deref());
  let action_message = action_result.as_ref().and_then(|result| result.as_ref().ok());
  let action_error = action_result.as_ref().and_then(|result| result.as_ref().err());
  let client_status = |client| clients.iter().find(|status| status.client == client);
  let codex_status = client_status(ConnectClient::Codex);
  let pi_status = client_status(ConnectClient::Pi);
  let hermes_status = client_status(ConnectClient::Hermes);
  let copilot_status = client_status(ConnectClient::Copilot);
  let context = Cx::default();
  let cx = &context;
  let document = layout(
    cx,
    "Connect an app",
    Some("Connect an MCP client to the app-managed read-only vault."),
    ROUTE_STYLESHEET,
    "vault-page",
    view! {
        <div class="vault-shell">
            <header class="vault-header">
                <a class="brand vault-brand" href="/" aria-label=(home_content::LABEL)>
                    <span class="brand-mark" aria-hidden="true">"✳"</span>
                    <span>(BRAND)</span>
                </a>
                <nav class="header-actions" aria-label="Local navigation">
                    <a href=(ROUTE)>(TITLE)</a>
                </nav>
            </header>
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
                            "Home Manager owns this Hermes profile, and its source-of-truth name is already in use. Review the declared MCP settings, update or remove that entry, activate Home Manager, then run /reload mcp."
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
            </main>
        </div>
    },
  );
  render_document(document, cx, "connect app").await
}

fn client_configs(command: Option<&str>) -> (String, String, String, String, String) {
  let json_command = command
    .map(serde_json::to_string)
    .transpose()
    .unwrap_or(None)
    .unwrap_or_else(|| "\"<start Vault Search first>\"".into());
  let toml_command = command.map_or_else(|| "\"<start Vault Search first>\"".into(), toml_string);
  let codex = format!("[mcp_servers.source_of_truth]\ncommand = {toml_command}\nargs = []");
  let pi = format!(
    "{{\n  \"mcpServers\": {{\n    \"source-of-truth\": {{\n      \"command\": {json_command},\n      \"args\": []\n    }}\n  }}\n}}"
  );
  let hermes = format!("mcp_servers:\n  source-of-truth:\n    command: {json_command}\n    args: []");
  let nix_command = command.map_or_else(|| nix_string("<start Vault Search first>"), nix_string);
  let hermes_home_manager =
    format!("settings.mcp_servers.\"source-of-truth\" = {{\n  command = {nix_command};\n  args = [];\n}};");
  let copilot = format!(
    "{{\n  \"mcpServers\": {{\n    \"source-of-truth\": {{\n      \"type\": \"stdio\",\n      \"command\": {json_command},\n      \"args\": []\n    }}\n  }}\n}}"
  );
  (codex, pi, hermes, hermes_home_manager, copilot)
}

fn toml_string(value: &str) -> String {
  format!(
    "\"{}\"",
    value.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
  )
}

fn nix_string(value: &str) -> String {
  let mut escaped = String::with_capacity(value.len() + 2);
  escaped.push('"');
  let mut characters = value.chars().peekable();
  while let Some(character) = characters.next() {
    match character {
      '\\' => escaped.push_str("\\\\"),
      '"' => escaped.push_str("\\\""),
      '\n' => escaped.push_str("\\n"),
      '\r' => escaped.push_str("\\r"),
      '\t' => escaped.push_str("\\t"),
      '$' if characters.peek() == Some(&'{') => escaped.push_str("\\$"),
      other => escaped.push(other),
    }
  }
  escaped.push('"');
  escaped
}

async fn entry_view(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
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
      vault.edit(path.clone()).await,
      Some(path),
      search_query,
      None,
      StatusCode::OK,
    )
    .await;
  }
  let saved = params.get("saved").is_some_and(|value| value == "1");
  render_entry(notes_url, vault.read(path).await, search_query, saved).await
}

async fn save_entry(
  Extension(notes_url): Extension<Option<String>>,
  Extension(vault): Extension<Arc<dyn VaultSearch>>,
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
  match vault.save(path.clone(), revision.clone(), body.clone()).await {
    Ok(entry) => (
      StatusCode::SEE_OTHER,
      [(header::LOCATION, format!("{}&saved=1", entry_link(&entry.path, &search_query)))],
    )
      .into_response(),
    Err(VaultSaveError::Conflict) => render_editor(
      notes_url,
      vault.edit(path.clone()).await,
      Some(path),
      search_query,
      Some((body, revision, "This entry changed since you opened it. Your submitted text is preserved below. Copy it before reloading the latest version.".to_owned())),
      StatusCode::CONFLICT,
    )
    .await,
    Err(VaultSaveError::Failure(error)) => render_editor(
      notes_url,
      vault.edit(path.clone()).await,
      Some(path),
      search_query,
      Some((body, revision, error)),
      StatusCode::INTERNAL_SERVER_ERROR,
    )
    .await,
  }
}

async fn render_entry(
  notes_url: Option<String>,
  entry: StdResult<VaultEntry, String>,
  search_query: String,
  saved: bool,
) -> Response {
  let (entry_title, entry_path, entry_markdown, entry_error) = match entry {
    Ok(entry) => (Some(entry.title), Some(entry.path), Some(entry.content), None),
    Err(error) => (None, None, None, Some(error)),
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
        <div class="vault-shell">
            <header class="vault-header">
                <a class="brand vault-brand" href="/" aria-label=(home_content::LABEL)>
                    <span class="brand-mark" aria-hidden="true">"✳"</span>
                    <span>(BRAND)</span>
                </a>
                <nav class="header-actions" aria-label="Local navigation">
                    <a href="/">(HOME_LINK)</a>
                    <a href=(CONNECT_ROUTE)>(CONNECT_LABEL)</a>
                    if notes_url.is_some() {
                        <a href="/notes">(NOTES_LINK)</a>
                    }
                </nav>
            </header>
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
                    <a class="vault-edit-link" href=(edit_link(path, &search_query))>
                        "Edit entry"
                    </a>
                    <pre class="vault-entry-content">(markdown)</pre>
                }
                if saved && entry_error.is_none() {
                    <p class="vault-notice" role="status">"Changes saved."</p>
                }
                if let Some(error) = entry_error {
                    <section class="vault-error" role="alert">
                        <h2>(ENTRY_ERROR_TITLE)</h2>
                        <p>(error)</p>
                    </section>
                }
            </main>
        </div>
    },
  );
  render_document(document, cx, "vault entry").await
}

async fn render_editor(
  notes_url: Option<String>,
  draft: StdResult<VaultDraft, String>,
  fallback_path: Option<String>,
  search_query: String,
  submitted: Option<(String, String, String)>,
  response_status: StatusCode,
) -> Response {
  let (title, draft_path, draft_body, draft_revision, load_error) = match draft {
    Ok(draft) => (
      Some(draft.title),
      Some(draft.path),
      Some(draft.body),
      Some(draft.revision),
      None,
    ),
    Err(error) => (None, fallback_path, None, None, Some(error)),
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
    search_query,
    notes_available,
  } = *content;
  view! {
    <div class="vault-shell">
        <header class="vault-header">
            <a class="brand vault-brand" href="/" aria-label=(home_content::LABEL)>
                <span class="brand-mark" aria-hidden="true">"✳"</span>
                <span>(BRAND)</span>
            </a>
            <nav class="header-actions" aria-label="Local navigation">
                <a href="/">(HOME_LINK)</a>
                if notes_available {
                    <a href="/notes">(NOTES_LINK)</a>
                }
            </nav>
        </header>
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
}
}

const fn search_waiting(status: &VaultStatus) -> bool {
  !status.ready && matches!(status.phase, VaultPhase::SettingUp | VaultPhase::Refreshing)
}

fn index_controls<'a>(status: &'a VaultStatus, cx: &'a Cx) -> Child<'a> {
  Child::new(view! {
    (status_view(status, cx))
    if status.ready || matches!(status.phase, VaultPhase::Failed) {
        <form class="vault-refresh" method="post" action=(ROUTE)>
            if status.ready {
                <span>(status_caption(status, cx))</span>
            }
            <button
                type="submit"
                disabled=(matches!(status.phase, VaultPhase::Refreshing))
            >
                (refresh_label(status.ready))
            </button>
        </form>
    }
})
}

fn status_view<'a>(status: &'a VaultStatus, cx: &'a Cx) -> Child<'a> {
  match &status.phase {
    VaultPhase::SettingUp if !status.ready => Child::new(view! {
        <section class="vault-status" role="status" aria-live="polite">
            <h2>(SETUP_TITLE)</h2>
            <p>(NOT_READY_HINT)</p>
        </section>
    }),
    VaultPhase::SettingUp => Child::new(view! {
        <section class="vault-status" role="status" aria-live="polite">
            <h2>(SETUP_TITLE)</h2>
            <p>(STALE_LABEL)</p>
        </section>
    }),
    VaultPhase::Failed if !status.ready => Child::new(view! {
        <section class="vault-status error" role="alert">
            <h2>(FAILED_TITLE)</h2>
            <p>(status.last_error.as_deref().unwrap_or(FAILED_BODY))</p>
            <p>(WORKING_SEARCH_HINT)</p>
        </section>
    }),
    VaultPhase::Failed => Child::new(view! {
        <section class="vault-status error" role="status">
            <h2>(STALE_LABEL)</h2>
            <p>(status.last_error.as_deref().unwrap_or(FAILED_BODY))</p>
        </section>
    }),
    VaultPhase::Refreshing if !status.ready => Child::new(view! {
        <section class="vault-status" role="status" aria-live="polite">
            <h2>(SETUP_TITLE)</h2>
            <p>(NOT_READY_HINT)</p>
        </section>
    }),
    VaultPhase::Refreshing => Child::new(view! {
        <section class="vault-status" role="status" aria-live="polite">
            <h2>(REFRESHING_LABEL)</h2>
            <p>(STALE_LABEL)</p>
        </section>
    }),
    VaultPhase::Ready => Child::new(view! { <p class="vault-status" role="status">(READY_LABEL)</p> }),
  }
}

fn status_caption<'a>(status: &'a VaultStatus, cx: &'a Cx) -> Child<'a> {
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
  results: StdResult<Vec<VaultSearchResult>, String>,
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
                    <a class="vault-result" href=(entry_link(&result.path, query))>
                        <h3>(result.title)</h3>
                        <p>(result.snippet)</p>
                        <p class="vault-path">(result.path)</p>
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
