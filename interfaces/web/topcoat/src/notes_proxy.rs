//! Same-origin proxy in front of the loopback `NoteDiscovery` vault.
//!
//! The vault instance serves the whole notes tree. What each visitor sees
//! is decided here, per request and per session:
//!
//! * anonymous — read-only, and only `public/`: write methods bounce to `/login`, private/internal paths are refused,
//!   list/search/graph responses are filtered down to the public projection;
//! * signed in (`/login`, credential is the `NoteDiscovery` password setting) — the full vault, editable.
//!
//! With no password configured the login is disabled and every visitor
//! stays anonymous; the proxy then serves the public projection only.
//!
//! `/notes` itself is the site shell page (header/footer) framing the
//! app at `/notes/app`; everything else the frontend asks for is
//! proxied as-is.

use crate::{
  __internal::prelude::*,
  server::NotesGate,
};

const PUBLIC_PREFIX: &str = "public/";
const SESSION_COOKIE: &str = configuration::PUBLIC_SESSION_COOKIE;
/// The proxied `NoteDiscovery` app lives here, framed by the `/notes`
/// shell page. The frontend treats any non-root path as a note path on
/// load; this one resolves to a missing note, which it handles by
/// silently showing the homepage.
const NOTES_APP_PATH: &str = "/notes/app";
const SESSION_TTL: Duration = Duration::from_hours(12);
const MAX_SESSIONS: usize = 256;

fn random_token() -> Option<String> {
  let mut bytes = [0u8; 32];
  getrandom::getrandom(&mut bytes).ok()?;
  let mut encoded = String::with_capacity(bytes.len() * 2);
  for byte in bytes {
    let _ = write!(encoded, "{byte:02x}");
  }
  Some(encoded)
}

#[derive(Clone)]
struct ProxyState {
  gate: NotesGate,
  sessions: Sessions,
}

#[derive(Clone, Default)]
struct Sessions {
  tokens: Arc<Mutex<HashMap<String, Instant>>>,
}

impl Sessions {
  fn valid(&self, token: Option<&str>) -> bool {
    let Some(token) = token else { return false };
    let Ok(mut tokens) = self.tokens.lock() else {
      return false;
    };
    tokens.retain(|_, expires| *expires > Instant::now());
    tokens.contains_key(token)
  }

  fn issue(&self) -> Option<String> {
    let token = random_token()?;
    let Ok(mut tokens) = self.tokens.lock() else {
      return None;
    };
    tokens.retain(|_, expires| *expires > Instant::now());
    if tokens.len() >= MAX_SESSIONS {
      return None;
    }
    tokens.insert(token.clone(), Instant::now() + SESSION_TTL);
    Some(token)
  }

  fn revoke(&self, token: Option<&str>) {
    let (Some(token), Ok(mut tokens)) = (token, self.tokens.lock()) else {
      return;
    };
    tokens.remove(token);
  }
}

fn cookie_token(headers: &header::HeaderMap) -> Option<String> {
  let prefix = format!("{SESSION_COOKIE}=");
  for value in &headers.get_all(header::COOKIE) {
    let Ok(cookies) = value.to_str() else { continue };
    for pair in cookies.split(';') {
      if let Some(token) = pair.trim().strip_prefix(&prefix) {
        return Some(token.to_owned());
      }
    }
  }
  None
}

fn password(gate: &NotesGate) -> Option<String> {
  gate
    .password
    .lock()
    .ok()
    .and_then(|value| value.clone())
    .filter(|value| !value.is_empty())
}

fn authenticated(headers: &header::HeaderMap, sessions: &Sessions) -> bool {
  sessions.valid(cookie_token(headers).as_deref())
}

/// A vault-relative path segment is public when it names the `public/`
/// tree (or sits at its root). Anything else — `private/`, `internal/`,
/// unknown top-level folders — is outside the anonymous projection.
fn public_path(path: &str) -> bool {
  path == "public" || path.starts_with(PUBLIC_PREFIX)
}

/// The vault path a list entry names: bare strings (folders), the
/// `path` field (notes/search hits), or the `id` field (graph nodes).
fn entry_path(value: &JsonValue) -> Option<&str> {
  value
    .as_str()
    .or_else(|| value.get("path").and_then(JsonValue::as_str))
    .or_else(|| value.get("id").and_then(JsonValue::as_str))
}

/// True when a JSON value stays inside the projection.
fn keeps_path(value: &JsonValue) -> bool {
  entry_path(value).is_some_and(|path| public_path(path.trim_start_matches('/')))
}

/// Drop non-public entries from a vault list payload, keeping its shape.
fn filter_list(body: &JsonValue) -> JsonValue {
  let mut filtered = body.clone();
  for key in ["notes", "folders", "results"] {
    if let Some(items) = filtered.get_mut(key).and_then(JsonValue::as_array_mut) {
      items.retain(keeps_path);
    }
  }
  if let Some(nodes) = filtered.get_mut("nodes").and_then(JsonValue::as_array_mut) {
    nodes.retain(keeps_path);
    let kept: Vec<String> = nodes
      .iter()
      .filter_map(|node| entry_path(node).map(str::to_owned))
      .collect();
    if let Some(edges) = filtered.get_mut("edges").and_then(JsonValue::as_array_mut) {
      edges.retain(|edge| {
        ["source", "target"].iter().all(|key| {
          edge
            .get(*key)
            .and_then(JsonValue::as_str)
            .is_some_and(|path| kept.iter().any(|kept| kept == path))
        })
      });
    }
  }
  if let Some(backlinks) = filtered.get_mut("backlinks").and_then(JsonValue::as_array_mut) {
    backlinks.retain(keeps_path);
  }
  filtered
}

const fn is_write(method: &reqwest::Method) -> bool {
  !matches!(
    *method,
    reqwest::Method::GET | reqwest::Method::HEAD | reqwest::Method::OPTIONS
  )
}

/// The vault-relative path an `/api/...` request addresses, if it has one.
fn api_note_path(path: &str) -> &str {
  for prefix in [
    "/api/notes/",
    "/api/media/",
    "/api/export/",
    "/api/share/",
    "/api/tags/",
  ] {
    if let Some(rest) = path.strip_prefix(prefix) {
      return rest.split('/').next().unwrap_or(rest);
    }
  }
  ""
}

/// API segments anonymous reads must never reach, whatever the allowlist
/// says. Search and graph are absent: their payloads are path-filtered
/// to the public projection instead of refused.
const PRIVATE_TAGS: [&str; 16] = [
  "/api/archive",
  "/api/folders",
  "/api/plugins",
  "/api/shared-notes",
  "/api/share-slug",
  "/api/stats",
  "/api/tags",
  "/api/tags-match",
  "/api/index/stats",
  "/api/mcp",
  "/api/admin",
  "/api/internal",
  "/api/users",
  "/api/settings",
  "/api/system",
  "/api/auth",
];

/// Anonymous reads are confined to the note/media payloads (public-filtered).
fn anonymous_api_allowed(path: &str) -> bool {
  if path == "/api/config" {
    return true;
  }
  if let Some(rest) = path.strip_prefix("/api/notes") {
    return rest.is_empty() || rest.starts_with('/');
  }
  if let Some(rest) = path.strip_prefix("/api/media") {
    return rest.is_empty() || rest.starts_with('/');
  }
  if let Some(rest) = path.strip_prefix("/api/export/") {
    return public_path(rest);
  }
  if let Some(rest) = path.strip_prefix("/api/templates") {
    return rest.is_empty() || rest.starts_with('/');
  }
  if path.starts_with("/api/locales") || path == "/api/search" || path == "/api/graph" {
    return true;
  }
  if path == "/api/themes" {
    return true;
  }
  if let Some(theme) = path.strip_prefix("/api/themes/") {
    return !theme.is_empty() && !theme.contains('/');
  }
  false
}

/// Headers never forwarded upstream: hop-by-hop headers, plus
/// `accept-encoding` — the loopback client does not decode gzip, so
/// the upstream must answer with identity encoding (a gzipped body
/// relabelled as HTML renders as garbage in the browser).
fn skip_forward_header(name: &str) -> bool {
  matches!(
    name,
    "host" | "content-length" | "cookie" | "connection" | "transfer-encoding" | "accept-encoding"
  )
}

fn status(code: StatusCode) -> Response {
  code.into_response()
}

fn upstream(gate: &NotesGate) -> Option<String> {
  gate
    .upstream
    .lock()
    .ok()
    .and_then(|value| value.clone())
    .filter(|value| !value.is_empty())
}

async fn proxy(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  request: axum::extract::Request,
) -> Response {
  let gate = &state.gate;
  let sessions = &state.sessions;
  let Some(base) = upstream(gate) else {
    return status(StatusCode::BAD_GATEWAY);
  };
  let (parts, body) = request.into_parts();
  let logged_in = authenticated(&parts.headers, sessions);
  let method = parts.method.clone();
  let path = parts.uri.path().to_owned();
  let query = parts.uri.query().map(str::to_owned);
  let is_api = path.starts_with("/api/");

  if !logged_in {
    if is_write(&method) {
      return axum::response::Redirect::to("/login").into_response();
    }
    if is_api {
      let note = api_note_path(&path);
      if !note.is_empty() && !public_path(note) {
        // 404, not 403: outside the projection a note simply does not
        // exist for anonymous visitors (no existence oracle), and the
        // frontend silently goes home on 404 where 403 surfaced as a
        // "failed to load note" toast.
        return status(StatusCode::NOT_FOUND);
      }
      if PRIVATE_TAGS.iter().any(|tag| path.starts_with(tag)) {
        return status(StatusCode::FORBIDDEN);
      }
      if !anonymous_api_allowed(&path) {
        return status(StatusCode::FORBIDDEN);
      }
    } else if path.starts_with("/share/") {
      return status(StatusCode::FORBIDDEN);
    }
  }

  let client = NotesClient::new();
  let joined = format!("{}{}", base.trim_end_matches('/'), path);
  let url = match query {
    Some(query) => format!("{joined}?{query}"),
    None => joined,
  };
  let mut builder = client.request(method.clone(), &url);
  for (name, value) in &parts.headers {
    if skip_forward_header(name.as_str()) {
      continue;
    }
    builder = builder.header(name.as_str(), value.as_bytes());
  }
  let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
    return status(StatusCode::BAD_REQUEST);
  };
  let Ok(upstream_response) = builder.body(bytes).send().await else {
    return status(StatusCode::BAD_GATEWAY);
  };
  let code = upstream_response.status();
  let content_type = upstream_response
    .headers()
    .get(header::CONTENT_TYPE)
    .and_then(|value| value.to_str().ok())
    .unwrap_or("application/octet-stream")
    .to_owned();
  let builder = axum::response::Response::builder()
    .status(StatusCode::from_u16(code.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY))
    .header(header::CONTENT_TYPE, &content_type);
  if code == StatusCode::OK && !logged_in && is_api && content_type.contains("json") {
    let text = upstream_response.text().await.unwrap_or_default();
    let filtered = serde_json::from_str::<JsonValue>(&text)
      .ok()
      .and_then(|json| filter_head(&json, &path));
    return filtered.map_or_else(
      || status(StatusCode::NOT_FOUND),
      |json| axum::Json(json).into_response(),
    );
  }
  let bytes = upstream_response.bytes().await.unwrap_or_default();
  builder
    .body(axum::body::Body::from(bytes))
    .unwrap_or_else(|_| status(StatusCode::BAD_GATEWAY))
}

/// Filter an anonymous API payload to the public projection. `None`
/// refuses the payload outright (e.g. a non-public single note).
fn filter_head(json: &JsonValue, path: &str) -> Option<JsonValue> {
  if path == "/api/notes" || path == "/api/search" || path == "/api/graph" {
    return Some(filter_list(json));
  }
  if path.starts_with("/api/notes/") {
    return keeps_path(json).then(|| filter_list(json));
  }
  if path.starts_with("/api/tags/") {
    return Some(json.clone());
  }
  if path.starts_with("/api/media/") || path.starts_with("/api/export/") || path.starts_with("/api/templates") {
    return Some(json.clone());
  }
  Some(json.clone())
}

async fn login_page(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  headers: header::HeaderMap,
) -> Response {
  if authenticated(&headers, &state.sessions) {
    return axum::response::Redirect::to("/notes").into_response();
  }
  Html(login_markup(false)).into_response()
}

async fn login_submit(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let password_value = password(&state.gate);
  let submitted = form.get("password").map_or("", String::as_str);
  let matches = password_value
    .as_ref()
    .is_some_and(|expected| bool::from(expected.as_bytes().ct_eq(submitted.as_bytes())));
  if !matches {
    return Html(login_markup(true)).into_response();
  }
  let Some(token) = state.sessions.issue() else {
    return status(StatusCode::SERVICE_UNAVAILABLE);
  };
  let cookie = format!(
    "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}",
    SESSION_TTL.as_secs()
  );
  let mut response = axum::response::Redirect::to("/notes").into_response();
  if let Ok(value) = header::HeaderValue::try_from(cookie) {
    response.headers_mut().insert(header::SET_COOKIE, value);
  }
  response
}

async fn logout(axum::extract::State(state): axum::extract::State<ProxyState>, headers: header::HeaderMap) -> Response {
  state.sessions.revoke(cookie_token(&headers).as_deref());
  let mut response = axum::response::Redirect::to("/notes").into_response();
  if let Ok(value) =
    header::HeaderValue::try_from(format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0"))
  {
    response.headers_mut().insert(header::SET_COOKIE, value);
  }
  response
}

fn login_markup(failed: bool) -> String {
  let note = if failed {
    "<p class=\"login-error\">That password didn't match. Try again.</p>"
  } else {
    ""
  };
  format!(
    "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Sign in · Memory</title><link rel=\"stylesheet\" href=\"/styles/app.css\"><style>body{{font-family:var(--font-display,serif);background:var(--bg-cream,#faf6ef);color:var(--ink-primary,#1c1917);margin:0;display:grid;place-items:center;min-height:100vh}}.login-card{{background:#fff;border:1px solid #e7e0d4;border-radius:16px;padding:2rem;width:min(92vw,360px);box-shadow:0 12px 32px rgb(28 25 23 / .08)}}.login-card h1{{font-size:1.4rem;margin:.2rem 0 .4rem}}.login-card p{{color:#57534e;margin:.2rem 0 1rem}}.login-error{{color:#b91c1c!important}}label{{display:block;font-size:.85rem;margin-bottom:.35rem}}input{{width:100%;padding:.6rem .7rem;border:1px solid #d6d3cb;border-radius:10px;font:inherit}}button{{margin-top:1rem;width:100%;padding:.65rem;border:0;border-radius:10px;background:var(--teal-600,#0f766e);color:#fff;font:inherit;cursor:pointer}}</style></head><body><main class=\"login-card\"><h1>Memory</h1><p>Sign in to open the full vault. Without signing in you can browse the public notes.</p>{note}<form method=\"post\" action=\"/login\"><label for=\"pw\">Password</label><input id=\"pw\" name=\"password\" type=\"password\" autocomplete=\"current-password\" required autofocus><button type=\"submit\">Sign in</button></form></main></body></html>"
  )
}

/// The public Memory page: our site chrome around the proxied app.
async fn notes_page() -> Response {
  crate::pages::notes::render_shell(NOTES_APP_PATH, false).await
}

pub fn routes(gate: NotesGate) -> Router {
  Router::new()
    .route("/login", get(login_page).post(login_submit))
    .route("/logout", get(logout).post(logout))
    .route("/notes", get(notes_page))
    .route(
      crate::pages::notes::ROUTE_NOTES_STYLESHEET,
      get(crate::pages::notes::notes_stylesheet),
    )
    .route(NOTES_APP_PATH, axum::routing::any(proxy))
    .fallback(axum::routing::any(proxy))
    .with_state(ProxyState {
      gate,
      sessions: Sessions::default(),
    })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn public_projection_is_public_only() {
    assert!(public_path("public"));
    assert!(public_path("public/index.md"));
    assert!(!public_path("private/secret.md"));
    assert!(!public_path("internal/notes.md"));
    assert!(!public_path(""));
  }

  #[test]
  fn anonymous_api_surface_is_the_note_payloads() {
    assert!(anonymous_api_allowed("/api/config"));
    assert!(anonymous_api_allowed("/api/notes"));
    assert!(anonymous_api_allowed("/api/notes/public/a.md"));
    assert!(anonymous_api_allowed("/api/media/public/a.png"));
    assert!(anonymous_api_allowed("/api/export/public/a.md"));
    assert!(anonymous_api_allowed("/api/templates"));
    assert!(anonymous_api_allowed("/api/locales/en"));
    assert!(anonymous_api_allowed("/api/themes"));
    assert!(anonymous_api_allowed("/api/themes/ocean"));
    assert!(!anonymous_api_allowed("/api/admin/x"));
    assert!(anonymous_api_allowed("/api/search"));
    assert!(anonymous_api_allowed("/api/graph"));
    assert!(!anonymous_api_allowed("/api/tags"));
    assert!(!anonymous_api_allowed("/api/archive"));
    assert!(!anonymous_api_allowed("/api/folders"));
  }

  #[test]
  fn list_filtering_drops_private_entries() {
    let body = serde_json::json!({
      "notes": [{"path": "public/a.md"}, {"path": "private/b.md"}],
      "folders": ["public", "private"],
      "results": [{"path": "public/a.md"}, {"path": "internal/c.md"}]
    });
    let filtered = filter_list(&body);
    assert_eq!(filtered["notes"].as_array().expect("notes").len(), 1);
    assert_eq!(filtered["folders"].as_array().expect("folders").len(), 1);
    assert_eq!(filtered["results"].as_array().expect("results").len(), 1);
  }

  #[test]
  fn graph_filtering_drops_private_edges() {
    let body = serde_json::json!({
      "nodes": [{"id": "public/a.md"}, {"id": "private/b.md"}],
      "edges": [{"source": "public/a.md", "target": "private/b.md"}, {"source": "public/a.md", "target": "public/a.md"}]
    });
    let filtered = filter_list(&body);
    assert_eq!(filtered["nodes"].as_array().expect("nodes").len(), 1);
    assert_eq!(filtered["edges"].as_array().expect("edges").len(), 1);
  }

  #[test]
  fn upstream_is_never_offered_encodings() {
    assert!(skip_forward_header("accept-encoding"));
    assert!(skip_forward_header("cookie"));
    assert!(skip_forward_header("host"));
    assert!(!skip_forward_header("accept"));
    assert!(!skip_forward_header("content-type"));
  }

  #[test]
  fn private_note_path_is_refused_for_anonymous() {
    assert_eq!(api_note_path("/api/notes/private/secret.md"), "private");
    assert_eq!(api_note_path("/api/notes/public/a.md"), "public");
    assert_eq!(api_note_path("/api/notes"), "");
    assert!(!public_path(api_note_path("/api/notes/private/secret.md")));
  }
}
