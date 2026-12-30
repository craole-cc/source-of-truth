//! Same-origin proxy in front of the loopback `NoteDiscovery` vault.
//!
//! The vault instance serves the whole notes tree. What each visitor sees
//! is decided here, per request and per session:
//!
//! * anonymous — read-only, and only notes whose frontmatter says `visibility: public`, wherever they live in the
//!   vault: write methods bounce to `/login`, everything else is refused as missing, and list/search/graph responses
//!   are filtered to those notes, shown at flat virtual paths (the top folder segment stripped, so `private/rules/x.md`
//!   appears as `rules/x.md`);
//! * signed in (`/login`, credential is the `NoteDiscovery` password setting) — the full vault, editable.
//!
//! With no password configured the login is disabled and every visitor
//! stays anonymous; the proxy then serves the public projection only.
//!
//! `/notes` itself is the site shell page (header/footer) framing the
//! app at `/notes/app`; everything else the frontend asks for is
//! proxied as-is.

use {
  crate::{
    __internal::prelude::*,
    server::NotesGate,
  },
  std::collections::HashSet,
};

const PUBLIC_VISIBILITY: &str = "public";
/// Binary assets carry no frontmatter, so anonymous media still comes
/// from the legacy `public/` tree (shown flat like everything else).
const MEDIA_PREFIX: &str = "public/";
/// How long the anonymous projection index is trusted before the next
/// request rebuilds it (visibility verdicts are cached per note by
/// modified time and size, so rebuilds only refetch changed notes).
const INDEX_TTL: Duration = Duration::from_secs(15);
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
  anon: Arc<Mutex<AnonCache>>,
}

/// The anonymous projection index: virtual (flat) path -> real vault
/// path for every note whose visibility is public, plus public media.
#[derive(Clone, Default)]
struct AnonIndex {
  files: HashMap<String, String>,
}

impl AnonIndex {
  /// The real paths visible to anonymous visitors.
  fn visible(&self) -> HashSet<String> {
    self.files.values().cloned().collect()
  }

  fn resolve(&self, virtual_path: &str) -> Option<String> {
    if let Some(real) = self.files.get(virtual_path) {
      return Some(real.clone());
    }
    // Legacy alias: pre-flattening links used real public/ paths.
    virtual_path
      .strip_prefix(MEDIA_PREFIX)
      .and_then(|stripped| self.files.get(stripped))
      .cloned()
  }
}

#[derive(Default)]
struct AnonCache {
  built_at: Option<Instant>,
  index: AnonIndex,
  /// Real path -> (modified, size, visibility is public).
  verdicts: HashMap<String, (String, String, bool)>,
}

#[derive(Clone, Default)]
pub struct Sessions {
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

pub fn authenticated(headers: &header::HeaderMap, sessions: &Sessions) -> bool {
  sessions.valid(cookie_token(headers).as_deref())
}

/// The flat virtual path an anonymous visitor sees for a real vault
/// path: the top folder segment stripped (`private/rules/x.md` ->
/// `rules/x.md`, `public/x.md` -> `x.md`); root-level paths unchanged.
fn virtual_path(real: &str) -> String {
  let real = real.trim_start_matches('/');
  real
    .split_once('/')
    .map_or_else(|| real.to_owned(), |(_top, rest)| rest.to_owned())
}

/// The flat virtual folder for a real folder path (empty at the root).
fn virtual_folder(real: &str) -> String {
  let real = real.trim_start_matches('/');
  real
    .split_once('/')
    .map_or_else(String::new, |(_top, rest)| rest.to_owned())
}

/// Whether a single-note payload's frontmatter marks it public.
/// Absent or unknown visibility is private (fail closed).
fn public_frontmatter(body: &JsonValue) -> bool {
  body
    .get("frontmatter")
    .and_then(|frontmatter| frontmatter.get("visibility"))
    .and_then(JsonValue::as_str)
    .is_some_and(|value| value.trim().eq_ignore_ascii_case(PUBLIC_VISIBILITY))
}

/// The vault path a list entry names: bare strings (folders), the
/// `path` field (notes/search hits/backlinks/templates), or the `id`
/// field (graph nodes).
fn entry_path(value: &JsonValue) -> Option<&str> {
  value
    .as_str()
    .or_else(|| value.get("path").and_then(JsonValue::as_str))
    .or_else(|| value.get("id").and_then(JsonValue::as_str))
}

/// Rewrite one entry to its virtual path when its real path is in the
/// projection; false drops the entry.
fn rewrite_entry(entry: &mut JsonValue, visible: &HashSet<String>) -> bool {
  let Some(real) = entry_path(entry).map(str::to_owned) else {
    return false;
  };
  if !visible.contains(&real) {
    return false;
  }
  let flat = virtual_path(&real);
  if entry.as_str().is_some() {
    *entry = JsonValue::String(flat);
    return true;
  }
  let Some(obj) = entry.as_object_mut() else {
    return false;
  };
  if obj.contains_key("path") {
    obj.insert("path".to_owned(), JsonValue::String(flat.clone()));
  }
  if obj.contains_key("id") {
    obj.insert("id".to_owned(), JsonValue::String(flat));
  }
  if let Some(folder) = obj.get("folder").and_then(JsonValue::as_str).map(str::to_owned) {
    let flat_folder = virtual_folder(&folder);
    obj.insert("folder".to_owned(), JsonValue::String(flat_folder));
  }
  true
}

fn derived_folders(paths: &[String]) -> Vec<String> {
  let mut folders: Vec<String> = Vec::new();
  for path in paths {
    let parts: Vec<&str> = path.split('/').collect();
    for end in 1..parts.len() {
      let folder = parts[..end].join("/");
      if !folders.contains(&folder) {
        folders.push(folder);
      }
    }
  }
  folders.sort();
  folders
}

/// Filter a list/search/graph/backlinks payload to the projection,
/// rewriting paths to their flat virtual form, keeping the shape.
fn anon_transform(body: &JsonValue, visible: &HashSet<String>) -> JsonValue {
  let mut filtered = body.clone();
  let mut note_paths: Vec<String> = Vec::new();
  for key in ["notes", "results", "templates", "backlinks"] {
    let Some(items) = filtered.get_mut(key).and_then(JsonValue::as_array_mut) else {
      continue;
    };
    let mut kept: Vec<JsonValue> = Vec::with_capacity(items.len());
    for mut entry in items.drain(..) {
      if rewrite_entry(&mut entry, visible) {
        if key == "notes"
          && let Some(path) = entry_path(&entry).map(str::to_owned)
        {
          note_paths.push(path);
        }
        kept.push(entry);
      }
    }
    *items = kept;
  }
  if filtered.get("folders").is_some() {
    let folders = derived_folders(&note_paths);
    filtered["folders"] = JsonValue::Array(folders.into_iter().map(JsonValue::String).collect());
  }
  if let Some(nodes) = filtered.get_mut("nodes").and_then(JsonValue::as_array_mut) {
    let mut kept: Vec<JsonValue> = Vec::with_capacity(nodes.len());
    let mut kept_ids: HashSet<String> = HashSet::new();
    for mut node in nodes.drain(..) {
      if rewrite_entry(&mut node, visible) {
        if let Some(id) = entry_path(&node).map(str::to_owned) {
          kept_ids.insert(id);
        }
        kept.push(node);
      }
    }
    *nodes = kept;
    if let Some(edges) = filtered.get_mut("edges").and_then(JsonValue::as_array_mut) {
      let mut kept_edges: Vec<JsonValue> = Vec::with_capacity(edges.len());
      let mut seen: HashSet<String> = HashSet::new();
      for mut edge in edges.drain(..) {
        let endpoint = |key: &str| edge.get(key).and_then(JsonValue::as_str).map(virtual_path);
        let (Some(source), Some(target)) = (endpoint("source"), endpoint("target")) else {
          continue;
        };
        if !kept_ids.contains(&source) || !kept_ids.contains(&target) {
          continue;
        }
        if !seen.insert(format!("{source}\0{target}")) {
          continue;
        }
        if let Some(obj) = edge.as_object_mut() {
          obj.insert("source".to_owned(), JsonValue::String(source));
          obj.insert("target".to_owned(), JsonValue::String(target));
        }
        kept_edges.push(edge);
      }
      *edges = kept_edges;
    }
  }
  filtered
}

/// Filter one note payload: `None` refuses it (not marked public, or
/// shadowed by a same-virtual-path note). Backlinks are projected too.
fn anon_note(body: &JsonValue, visible: &HashSet<String>) -> Option<JsonValue> {
  if !public_frontmatter(body) {
    return None;
  }
  let real = body.get("path").and_then(JsonValue::as_str)?;
  if !visible.contains(real) {
    return None;
  }
  let mut transformed = anon_transform(body, visible);
  if let Some(obj) = transformed.as_object_mut() {
    obj.insert("path".to_owned(), JsonValue::String(virtual_path(real)));
  }
  Some(transformed)
}

fn percent_decode(input: &str) -> String {
  let bytes = input.as_bytes();
  let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
  let mut index = 0;
  while index < bytes.len() {
    if bytes[index] == b'%'
      && index + 2 < bytes.len()
      && let Ok(byte) = u8::from_str_radix(&input[index + 1..index + 3], 16)
    {
      out.push(byte);
      index += 3;
      continue;
    }
    out.push(bytes[index]);
    index += 1;
  }
  String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode_path(path: &str) -> String {
  path
    .split('/')
    .map(|segment| {
      segment
        .bytes()
        .map(|byte| {
          if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            (byte as char).to_string()
          } else {
            format!("%{byte:02X}")
          }
        })
        .collect::<String>()
    })
    .collect::<Vec<String>>()
    .join("/")
}

fn query_param(query: Option<&str>, key: &str) -> Option<String> {
  query?.split('&').find_map(|pair| {
    let (name, value) = pair.split_once('=')?;
    (percent_decode(name) == key).then(|| percent_decode(value))
  })
}

/// The query string with one parameter removed (used to strip the
/// virtual `folder` filter before asking upstream for everything).
fn without_query_param(query: Option<&str>, skip: &str) -> Option<String> {
  let kept: Vec<&str> = query?
    .split('&')
    .filter(|pair| {
      let name = pair.split_once('=').map_or(*pair, |(name, _value)| name);
      percent_decode(name) != skip
    })
    .collect();
  (!kept.is_empty()).then(|| kept.join("&"))
}

const fn is_write(method: &reqwest::Method) -> bool {
  !matches!(
    *method,
    reqwest::Method::GET | reqwest::Method::HEAD | reqwest::Method::OPTIONS
  )
}

/// Anonymous API reads that carry no vault data pass through untouched.
fn passthrough_api(path: &str) -> bool {
  if path == "/api/config" || path == "/api/themes" {
    return true;
  }
  if let Some(theme) = path.strip_prefix("/api/themes/") {
    return !theme.is_empty() && !theme.contains('/');
  }
  path.starts_with("/api/locales")
}

async fn fetch_json(client: &NotesClient, url: &str) -> Option<JsonValue> {
  let response = client.get(url).send().await.ok()?;
  if !response.status().is_success() {
    return None;
  }
  response.json().await.ok()
}

async fn note_is_public(client: &NotesClient, base: &str, real: &str) -> bool {
  let url = format!(
    "{}/api/notes/{}?include_backlinks=false",
    base.trim_end_matches('/'),
    percent_encode_path(real)
  );
  fetch_json(client, &url)
    .await
    .is_some_and(|body| public_frontmatter(&body))
}

fn entry_is_note(entry: &JsonValue, path: &str) -> bool {
  entry
    .get("type")
    .and_then(JsonValue::as_str)
    .map_or_else(|| path.to_lowercase().ends_with(".md"), |kind| kind == "note")
}

/// Build (or reuse) the anonymous projection index from the upstream
/// list. Notes are public when their frontmatter says so (verdicts are
/// cached by path + modified + size); media has no frontmatter and
/// stays with the legacy `public/` tree. First real path wins when
/// two visible files flatten to the same virtual path.
async fn anon_index(state: &ProxyState, base: &str) -> Option<AnonIndex> {
  {
    let cache = state.anon.lock().ok()?;
    if let Some(built) = cache.built_at
      && built.elapsed() < INDEX_TTL
    {
      return Some(cache.index.clone());
    }
  }
  let client = NotesClient::new();
  let url = format!("{}/api/notes", base.trim_end_matches('/'));
  let list = fetch_json(&client, &url).await?;
  let entries = list.get("notes")?.as_array()?;
  let mut candidates: Vec<(String, String, String, bool)> = Vec::with_capacity(entries.len());
  for entry in entries {
    let Some(real) = entry_path(entry).map(str::to_owned) else {
      continue;
    };
    let is_note = entry_is_note(entry, &real);
    let modified = entry
      .get("modified")
      .and_then(JsonValue::as_str)
      .unwrap_or_default()
      .to_owned();
    let size = entry
      .get("size")
      .map_or_else(String::new, std::string::ToString::to_string);
    candidates.push((real, modified, size, is_note));
  }
  candidates.sort();
  let mut verdicts = state
    .anon
    .lock()
    .map_or_else(|_poisoned| HashMap::new(), |cache| cache.verdicts.clone());
  let mut files: HashMap<String, String> = HashMap::new();
  for (real, modified, size, is_note) in candidates {
    let public = if is_note {
      match verdicts.get(&real) {
        Some((seen_modified, seen_size, verdict)) if *seen_modified == modified && *seen_size == size => *verdict,
        _ => {
          let verdict = note_is_public(&client, base, &real).await;
          verdicts.insert(real.clone(), (modified, size, verdict));
          verdict
        }
      }
    } else {
      real.starts_with(MEDIA_PREFIX)
    };
    if public {
      files.entry(virtual_path(&real)).or_insert(real);
    }
  }
  let index = AnonIndex { files };
  if let Ok(mut cache) = state.anon.lock() {
    cache.built_at = Some(Instant::now());
    cache.index = index.clone();
    cache.verdicts = verdicts;
  }
  Some(index)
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

/// Forward one request to the loopback upstream, copying the
/// response headers a browser needs (content type/disposition,
/// ranges, caching). Used for signed-in traffic, the anonymous
/// shell/static surface, and anonymous passthrough endpoints.
async fn forward_passthrough(
  base: &str,
  method: &reqwest::Method,
  headers: &header::HeaderMap,
  path: &str,
  query: Option<&str>,
  body: Vec<u8>,
) -> Response {
  let client = NotesClient::new();
  let joined = format!("{}{}", base.trim_end_matches('/'), path);
  let url = match query {
    Some(query) => format!("{joined}?{query}"),
    None => joined,
  };
  let mut builder = client.request(method.clone(), &url);
  for (name, value) in headers {
    if skip_forward_header(name.as_str()) {
      continue;
    }
    builder = builder.header(name.as_str(), value.as_bytes());
  }
  let Ok(upstream_response) = builder.body(body).send().await else {
    return status(StatusCode::BAD_GATEWAY);
  };
  let code = upstream_response.status();
  let content_type = upstream_response
    .headers()
    .get(header::CONTENT_TYPE)
    .and_then(|value| value.to_str().ok())
    .unwrap_or("application/octet-stream")
    .to_owned();
  let mut builder = axum::response::Response::builder()
    .status(StatusCode::from_u16(code.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY))
    .header(header::CONTENT_TYPE, content_type);
  for name in [
    header::CONTENT_DISPOSITION,
    header::CONTENT_RANGE,
    header::ACCEPT_RANGES,
    header::CACHE_CONTROL,
    header::ETAG,
    header::LAST_MODIFIED,
    header::EXPIRES,
  ] {
    if let Some(value) = upstream_response.headers().get(&name) {
      builder = builder.header(name, value.clone());
    }
  }
  let bytes = upstream_response.bytes().await.unwrap_or_default();
  builder
    .body(axum::body::Body::from(bytes))
    .unwrap_or_else(|_| status(StatusCode::BAD_GATEWAY))
}

fn url_with_query(base: &str, path: &str, query: Option<&str>) -> String {
  let joined = format!("{}{}", base.trim_end_matches('/'), path);
  match query {
    Some(query) => format!("{joined}?{query}"),
    None => joined,
  }
}

/// Anonymous API surface: passthrough endpoints untouched, the note
/// payloads served from the visibility projection at flat paths,
/// everything else refused. Unresolved notes answer 404 — outside
/// the projection a note does not exist for anonymous visitors, and
/// the frontend silently goes home on 404 where other errors toast.
#[allow(clippy::too_many_lines)] // endpoint dispatch; length tracks the API surface, not logic
async fn anon_api(
  state: &ProxyState,
  base: &str,
  method: &reqwest::Method,
  headers: &header::HeaderMap,
  path: &str,
  query: Option<&str>,
  body: Vec<u8>,
) -> Response {
  if passthrough_api(path) {
    return forward_passthrough(base, method, headers, path, query, body).await;
  }
  let handled = path == "/api/notes"
    || path == "/api/search"
    || path == "/api/graph"
    || path == "/api/templates"
    || path.starts_with("/api/notes/")
    || path.starts_with("/api/media/")
    || path.starts_with("/api/export/");
  if !handled {
    return status(StatusCode::FORBIDDEN);
  }
  let Some(index) = anon_index(state, base).await else {
    return status(StatusCode::NOT_FOUND);
  };
  let visible = index.visible();
  let client = NotesClient::new();
  if path == "/api/notes" {
    let url = url_with_query(base, "/api/notes", None);
    let Some(list) = fetch_json(&client, &url).await else {
      return status(StatusCode::NOT_FOUND);
    };
    let mut out = anon_transform(&list, &visible);
    if let Some(folder) = query_param(query, "folder")
      .map(|folder| folder.trim_matches('/').to_owned())
      .filter(|folder| !folder.is_empty())
    {
      let recursive = query_param(query, "recursive").is_none_or(|value| value != "false");
      if let Some(items) = out.get_mut("notes").and_then(JsonValue::as_array_mut) {
        items.retain(|entry| {
          let entry_folder = entry.get("folder").and_then(JsonValue::as_str).unwrap_or_default();
          entry_folder == folder || (recursive && entry_folder.starts_with(&format!("{folder}/")))
        });
        let paths: Vec<String> = items
          .iter()
          .filter_map(|entry| entry_path(entry).map(str::to_owned))
          .collect();
        let folders = derived_folders(&paths);
        if let Some(slot) = out.get_mut("folders") {
          *slot = JsonValue::Array(folders.into_iter().map(JsonValue::String).collect());
        }
      }
    }
    return axum::Json(out).into_response();
  }
  if let Some(rest) = path.strip_prefix("/api/notes/") {
    let flat = percent_decode(rest);
    let Some(real) = index.resolve(&flat) else {
      return status(StatusCode::NOT_FOUND);
    };
    let upstream_path = format!("/api/notes/{}", percent_encode_path(&real));
    let url = url_with_query(base, &upstream_path, query);
    let Ok(response) = client.get(&url).send().await else {
      return status(StatusCode::BAD_GATEWAY);
    };
    let code = response.status();
    if code != StatusCode::OK {
      return status(StatusCode::from_u16(code.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY));
    }
    let Ok(payload) = response.json::<JsonValue>().await else {
      return status(StatusCode::NOT_FOUND);
    };
    return anon_note(&payload, &visible).map_or_else(
      || status(StatusCode::NOT_FOUND),
      |json| axum::Json(json).into_response(),
    );
  }
  if path == "/api/search" {
    let clean = without_query_param(query, "folder");
    let url = url_with_query(base, "/api/search", clean.as_deref());
    let Some(results) = fetch_json(&client, &url).await else {
      return status(StatusCode::NOT_FOUND);
    };
    let mut out = anon_transform(&results, &visible);
    if let Some(folder) = query_param(query, "folder")
      .map(|folder| folder.trim_matches('/').to_owned())
      .filter(|folder| !folder.is_empty())
    {
      let recursive = query_param(query, "recursive").is_none_or(|value| value != "false");
      if let Some(items) = out.get_mut("results").and_then(JsonValue::as_array_mut) {
        items.retain(|entry| {
          let entry_path = entry_path(entry).unwrap_or_default();
          if recursive {
            entry_path == folder || entry_path.starts_with(&format!("{folder}/"))
          } else {
            entry_path.rsplit_once('/').is_some_and(|(parent, _)| parent == folder)
          }
        });
      }
    }
    return axum::Json(out).into_response();
  }
  if path == "/api/graph" {
    let url = url_with_query(base, "/api/graph", query);
    return fetch_json(&client, &url).await.map_or_else(
      || status(StatusCode::NOT_FOUND),
      |graph| axum::Json(anon_transform(&graph, &visible)).into_response(),
    );
  }
  if path == "/api/templates" {
    let url = url_with_query(base, "/api/templates", query);
    return fetch_json(&client, &url).await.map_or_else(
      || status(StatusCode::NOT_FOUND),
      |templates| axum::Json(anon_transform(&templates, &visible)).into_response(),
    );
  }
  for (prefix, upstream_prefix) in [("/api/media/", "/api/media/"), ("/api/export/", "/api/export/")] {
    if let Some(rest) = path.strip_prefix(prefix) {
      let flat = percent_decode(rest);
      let Some(real) = index.resolve(&flat) else {
        return status(StatusCode::NOT_FOUND);
      };
      let upstream_path = format!("{upstream_prefix}{}", percent_encode_path(&real));
      return forward_passthrough(base, method, headers, &upstream_path, query, body).await;
    }
  }
  status(StatusCode::FORBIDDEN)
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

  if !logged_in {
    if is_write(&method) {
      return axum::response::Redirect::to("/login").into_response();
    }
    if path.starts_with("/api/") {
      let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
        return status(StatusCode::BAD_REQUEST);
      };
      return anon_api(
        &state,
        &base,
        &method,
        &parts.headers,
        &path,
        query.as_deref(),
        bytes.to_vec(),
      )
      .await;
    }
    if path.starts_with("/share/") {
      return status(StatusCode::FORBIDDEN);
    }
  }

  let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
    return status(StatusCode::BAD_REQUEST);
  };
  forward_passthrough(&base, &method, &parts.headers, &path, query.as_deref(), bytes.to_vec()).await
}

async fn login_page(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  headers: header::HeaderMap,
) -> Response {
  if authenticated(&headers, &state.sessions) {
    return axum::response::Redirect::to("/notes").into_response();
  }
  Html(login_markup(false, password(&state.gate).is_none())).into_response()
}

async fn login_submit(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let password_value = password(&state.gate);
  let Some(expected) = password_value.as_ref() else {
    return Html(login_markup(false, true)).into_response();
  };
  let submitted = form.get("password").map_or("", String::as_str);
  if !bool::from(expected.as_bytes().ct_eq(submitted.as_bytes())) {
    return Html(login_markup(true, false)).into_response();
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

fn login_markup(failed: bool, unavailable: bool) -> String {
  let note = if unavailable {
    "<p class=\"login-error\">Password sign-in isn't set up on this site yet.</p>"
  } else if failed {
    "<p class=\"login-error\">That password didn't match. Try again.</p>"
  } else {
    ""
  };
  let form = if unavailable {
    ""
  } else {
    "<form method=\"post\" action=\"/login\"><label for=\"pw\">Password</label><input id=\"pw\" name=\"password\" type=\"password\" autocomplete=\"current-password\" required autofocus><button type=\"submit\">Sign in</button></form>"
  };
  format!(
    "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Sign in · Memory</title><link rel=\"stylesheet\" href=\"/styles/app.css\"><style>body{{font-family:var(--font-display,serif);background:var(--bg-cream,#faf6ef);color:var(--ink-primary,#1c1917);margin:0;display:grid;place-items:center;min-height:100vh}}.login-card{{background:#fff;border:1px solid #e7e0d4;border-radius:16px;padding:2rem;width:min(92vw,360px);box-shadow:0 12px 32px rgb(28 25 23 / .08)}}.login-card h1{{font-size:1.4rem;margin:.2rem 0 .4rem}}.login-card p{{color:#57534e;margin:.2rem 0 1rem}}.login-error{{color:#b91c1c!important}}label{{display:block;font-size:.85rem;margin-bottom:.35rem}}input{{width:100%;padding:.6rem .7rem;border:1px solid #d6d3cb;border-radius:10px;font:inherit}}button{{margin-top:1rem;width:100%;padding:.65rem;border:0;border-radius:10px;background:var(--teal-600,#0f766e);color:#fff;font:inherit;cursor:pointer}}</style></head><body><main class=\"login-card\"><h1>Memory</h1><p>Sign in to open the full vault. Without signing in you can browse the public notes.</p>{note}{form}</main></body></html>"
  )
}

/// The public Memory page: our site chrome around the proxied app.
async fn notes_page(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  headers: header::HeaderMap,
) -> Response {
  let signed_in = authenticated(&headers, &state.sessions);
  crate::pages::notes::render_shell(NOTES_APP_PATH, false, Some(signed_in)).await
}

pub fn routes_with_sessions(gate: NotesGate, sessions: Sessions) -> Router {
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
      sessions,
      anon: Arc::new(Mutex::new(AnonCache::default())),
    })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn virtual_paths_strip_the_top_folder() {
    assert_eq!(virtual_path("private/rules/x.md"), "rules/x.md");
    assert_eq!(virtual_path("public/x.md"), "x.md");
    assert_eq!(virtual_path("internal/deep/nested/y.md"), "deep/nested/y.md");
    assert_eq!(virtual_path("x.md"), "x.md");
    assert_eq!(virtual_folder("private/rules"), "rules");
    assert_eq!(virtual_folder("public"), "");
    assert_eq!(virtual_folder("rules"), "");
  }

  #[test]
  fn visibility_frontmatter_decides_the_projection() {
    assert!(public_frontmatter(
      &serde_json::json!({"frontmatter": {"visibility": "public"}})
    ));
    assert!(public_frontmatter(
      &serde_json::json!({"frontmatter": {"visibility": "Public"}})
    ));
    assert!(!public_frontmatter(
      &serde_json::json!({"frontmatter": {"visibility": "internal"}})
    ));
    assert!(!public_frontmatter(&serde_json::json!({"frontmatter": {}})));
    assert!(!public_frontmatter(&serde_json::json!({"path": "public/a.md"})));
  }

  #[test]
  fn list_transform_filters_by_visibility_and_flattens() {
    let visible: HashSet<String> = ["public/a.md", "private/rules/b.md", "public/img/logo.png"]
      .iter()
      .map(|path| (*path).to_owned())
      .collect();
    let body = serde_json::json!({
      "notes": [
        {"path": "public/a.md", "folder": "public", "type": "note"},
        {"path": "private/rules/b.md", "folder": "private/rules", "type": "note"},
        {"path": "internal/c.md", "folder": "internal", "type": "note"},
        {"path": "public/img/logo.png", "folder": "public/img", "type": "image"}
      ],
      "folders": ["public", "private/rules", "internal"],
      "results": [{"path": "private/rules/b.md"}, {"path": "internal/c.md"}]
    });
    let transformed = anon_transform(&body, &visible);
    let notes = transformed["notes"].as_array().expect("notes");
    assert_eq!(notes.len(), 3);
    assert_eq!(notes[0]["path"], "a.md");
    assert_eq!(notes[0]["folder"], "");
    assert_eq!(notes[1]["path"], "rules/b.md");
    assert_eq!(notes[1]["folder"], "rules");
    assert_eq!(notes[2]["path"], "img/logo.png");
    assert_eq!(
      transformed["folders"].as_array().expect("folders"),
      &vec![
        JsonValue::String("img".to_owned()),
        JsonValue::String("rules".to_owned())
      ]
    );
    let results = transformed["results"].as_array().expect("results");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["path"], "rules/b.md");
  }

  #[test]
  fn graph_transform_drops_private_nodes_and_rewrites_edges() {
    let visible: HashSet<String> = ["public/a.md", "private/b.md"]
      .iter()
      .map(|path| (*path).to_owned())
      .collect();
    let body = serde_json::json!({
      "nodes": [{"id": "public/a.md"}, {"id": "private/b.md"}, {"id": "internal/c.md"}],
      "edges": [
        {"source": "public/a.md", "target": "private/b.md"},
        {"source": "public/a.md", "target": "internal/c.md"}
      ]
    });
    let transformed = anon_transform(&body, &visible);
    let nodes = transformed["nodes"].as_array().expect("nodes");
    assert_eq!(nodes.len(), 2);
    assert_eq!(nodes[0]["id"], "a.md");
    assert_eq!(nodes[1]["id"], "b.md");
    let edges = transformed["edges"].as_array().expect("edges");
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0]["source"], "a.md");
    assert_eq!(edges[0]["target"], "b.md");
  }

  #[test]
  fn note_transform_requires_public_visibility() {
    let visible: HashSet<String> = ["private/x.md", "public/a.md"]
      .iter()
      .map(|path| (*path).to_owned())
      .collect();
    let body = serde_json::json!({
      "path": "private/x.md",
      "frontmatter": {"visibility": "public"},
      "backlinks": [{"path": "public/a.md"}, {"path": "internal/secret.md"}]
    });
    let transformed = anon_note(&body, &visible).expect("public note");
    assert_eq!(transformed["path"], "x.md");
    let backlinks = transformed["backlinks"].as_array().expect("backlinks");
    assert_eq!(backlinks.len(), 1);
    assert_eq!(backlinks[0]["path"], "a.md");

    let private_body = serde_json::json!({
      "path": "private/x.md",
      "frontmatter": {"visibility": "private"}
    });
    assert!(anon_note(&private_body, &visible).is_none());
  }

  #[test]
  fn passthrough_api_surface_is_the_vault_free_endpoints() {
    assert!(passthrough_api("/api/config"));
    assert!(passthrough_api("/api/themes"));
    assert!(passthrough_api("/api/themes/ocean"));
    assert!(passthrough_api("/api/locales/en"));
    assert!(!passthrough_api("/api/themes/a/b"));
    assert!(!passthrough_api("/api/notes"));
    assert!(!passthrough_api("/api/admin/x"));
    assert!(!passthrough_api("/api/tags"));
  }

  #[test]
  fn percent_paths_round_trip() {
    assert_eq!(percent_decode("rules/my%20note.md"), "rules/my note.md");
    assert_eq!(percent_encode_path("rules/my note.md"), "rules/my%20note.md");
    assert_eq!(percent_decode(percent_encode_path("a b/c#d.md").as_str()), "a b/c#d.md");
  }

  #[test]
  fn index_resolve_prefers_exact_then_legacy_public() {
    let index = AnonIndex {
      files: [
        ("rules/x.md".to_owned(), "private/rules/x.md".to_owned()),
        ("y.md".to_owned(), "public/y.md".to_owned()),
      ]
      .into_iter()
      .collect(),
    };
    assert_eq!(index.resolve("rules/x.md").as_deref(), Some("private/rules/x.md"));
    assert_eq!(index.resolve("public/y.md").as_deref(), Some("public/y.md"));
    assert_eq!(index.resolve("nope.md"), None);
  }

  #[test]
  fn login_markup_hides_the_form_when_sign_in_is_not_set_up() {
    let configured = login_markup(false, false);
    assert!(configured.contains("<form method=\"post\" action=\"/login\">"));
    let unavailable = login_markup(false, true);
    assert!(unavailable.contains("isn't set up on this site yet"));
    assert!(!unavailable.contains("<form"));
  }

  #[test]
  fn upstream_is_never_offered_encodings() {
    assert!(skip_forward_header("accept-encoding"));
    assert!(skip_forward_header("cookie"));
    assert!(skip_forward_header("host"));
    assert!(!skip_forward_header("accept"));
    assert!(!skip_forward_header("content-type"));
  }
}
