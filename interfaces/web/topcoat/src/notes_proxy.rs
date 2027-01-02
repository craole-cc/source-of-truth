//! Same-origin proxy in front of the loopback `NoteDiscovery` vault.
//!
//! The vault instance serves the whole notes tree. What each visitor sees
//! is decided here, per request and per session:
//!
//! * anonymous — read-only, and only notes whose frontmatter says `visibility: public`, wherever they live in the
//!   vault: write methods bounce to `/login`, everything else is refused as missing, and list/search/graph responses
//!   are filtered to those notes, shown at flat virtual paths (the top folder segment stripped, so `private/rules/x.md`
//!   appears as `rules/x.md`);
//! * owner (`/login` password) — the full vault, editable;
//! * member (Google/GitHub OAuth at `/auth/<provider>`) — their own vault namespace (`users/<provider>/<slug>/`,
//!   editable, shown at the root), the public notes read-only, and notes whose frontmatter `shared_with` names them,
//!   read-only.
//!
//! With no sign-in method configured the login page says so and every
//! visitor stays anonymous; the proxy then serves the public
//! projection only.
//!
//! `/notes` itself is the site shell page (header/footer) framing the
//! app at `/notes/app`; everything else the frontend asks for is
//! proxied as-is.

use {
  crate::{
    __internal::prelude::*,
    server::{
      EmailConfig,
      NotesGate,
      OAuthConfig,
      OAuthProvider,
    },
  },
  base64::Engine as _,
  std::collections::HashSet,
  tokio::io::{
    AsyncBufReadExt as _,
    AsyncRead,
    AsyncWrite,
    AsyncWriteExt as _,
    BufReader,
  },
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

/// Outstanding email sign-in links: token -> (email, expiry).
/// Tokens are consumed on use; mirrors the in-memory session store.
type EmailTokens = Arc<Mutex<HashMap<String, (String, Instant)>>>;

#[derive(Clone)]
struct ProxyState {
  gate: NotesGate,
  sessions: Sessions,
  anon: Arc<Mutex<AnonCache>>,
  email_tokens: EmailTokens,
  /// In-flight OAuth states: state value -> (provider, expiry).
  /// Consumed on the callback; mirrors the in-memory session store.
  oauth_states: Arc<Mutex<HashMap<String, (Provider, Instant)>>>,
}

/// The anonymous projection index: virtual (flat) path -> real vault
/// path for every note whose visibility is public, plus public media.
#[derive(Clone, Default)]
struct AnonIndex {
  files: HashMap<String, String>,
  /// Every vault file with its sharing metadata, sorted by real
  /// path; member projections are derived from this per request.
  entries: Vec<VaultEntry>,
}

/// One vault file in the shared index.
#[derive(Clone, Default)]
struct VaultEntry {
  real: String,
  /// Marked `visibility: public` (media: under the `public/` tree).
  public: bool,
  /// Lowercased `shared_with` frontmatter keys (empty for media).
  shared_with: Vec<String>,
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
  /// Real path -> (modified, size, visibility is public, `shared_with` keys).
  verdicts: HashMap<String, (String, String, bool, Vec<String>)>,
}

/// Who a session belongs to: the site owner (password sign-in, the
/// full vault) or a member signed in with Google/GitHub (their own
/// vault namespace, plus public and shared-with-them notes).
#[derive(Clone, Debug, PartialEq, Eq)]
enum SessionIdentity {
  Owner,
  Member(MemberIdentity),
}

/// A sign-in provider a member can use: Google or GitHub OAuth, or
/// a passwordless email link (the email address is the identity).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Provider {
  Google,
  GitHub,
  Email,
}

impl Provider {
  /// The URL/namespace segment naming this provider.
  const fn path(self) -> &'static str {
    match self {
      Self::Google => "google",
      Self::GitHub => "github",
      Self::Email => "email",
    }
  }

  /// The provider name shown on account pages.
  const fn label(self) -> &'static str {
    match self {
      Self::Google => "Google",
      Self::GitHub => "GitHub",
      Self::Email => "Email",
    }
  }
}

/// A signed-in member's provider identity. The vault namespace is
/// derived once at sign-in: `users/<provider>/<slug>/`, the slug from
/// the email local part (Google) or the login (GitHub).
#[derive(Clone, Debug, PartialEq, Eq)]
struct MemberIdentity {
  provider: Provider,
  subject: String,
  email: Option<String>,
  login: Option<String>,
  name: Option<String>,
  namespace: String,
}

impl MemberIdentity {
  fn new(
    provider: Provider,
    subject: String,
    email: Option<String>,
    login: Option<String>,
    name: Option<String>,
  ) -> Self {
    let slug_source = match provider {
      Provider::Google | Provider::Email => email.as_deref().map_or_else(
        || subject.clone(),
        |address| {
          address
            .split_once('@')
            .map_or_else(|| address.to_owned(), |(local, _)| local.to_owned())
        },
      ),
      Provider::GitHub => login.clone().unwrap_or_else(|| subject.clone()),
    };
    let namespace = format!("{}/{}", provider.path(), sanitize_slug(&slug_source));
    Self {
      provider,
      subject,
      email,
      login,
      name,
      namespace,
    }
  }

  /// The vault prefix holding this member's own notes.
  fn space_prefix(&self) -> String {
    format!("users/{}/", self.namespace)
  }

  /// The `shared_with` frontmatter keys that unlock other people's
  /// notes for this member: the Google email, or the GitHub login
  /// (bare or `github:`-prefixed). All lowercase; frontmatter values
  /// are normalized the same way when parsed.
  fn share_keys(&self) -> Vec<String> {
    match self.provider {
      Provider::Google | Provider::Email => self
        .email
        .as_ref()
        .map_or_else(Vec::new, |email| vec![email.trim().to_lowercase()]),
      Provider::GitHub => self.login.as_ref().map_or_else(Vec::new, |login| {
        let login = login.trim().to_lowercase();
        vec![login.clone(), format!("github:{login}")]
      }),
    }
  }

  /// The label shown in the header avatar (initials): profile name,
  /// else email, else login.
  fn display_label(&self) -> Option<String> {
    self
      .name
      .as_ref()
      .filter(|value| !value.trim().is_empty())
      .or(self.email.as_ref())
      .or(self.login.as_ref())
      .cloned()
  }
}

/// A namespace slug from an identity fragment: lowercase ASCII
/// alphanumerics, `-` and `_` kept, everything else becomes `-`.
fn sanitize_slug(source: &str) -> String {
  let mut slug = String::with_capacity(source.len());
  for ch in source.chars() {
    if ch.is_ascii_alphanumeric() {
      slug.extend(ch.to_lowercase());
    } else if matches!(ch, '-' | '_') {
      slug.push(ch);
    } else {
      slug.push('-');
    }
  }
  let slug = slug.trim_matches('-');
  if slug.is_empty() {
    "user".to_owned()
  } else {
    slug.to_owned()
  }
}

#[derive(Clone, Default)]
pub struct Sessions {
  tokens: Arc<Mutex<HashMap<String, (Instant, SessionIdentity)>>>,
}

impl Sessions {
  fn valid(&self, token: Option<&str>) -> bool {
    self.identity_of(token).is_some()
  }

  fn issue(&self, identity: SessionIdentity) -> Option<String> {
    let token = random_token()?;
    let Ok(mut tokens) = self.tokens.lock() else {
      return None;
    };
    tokens.retain(|_, (expires, _)| *expires > Instant::now());
    if tokens.len() >= MAX_SESSIONS {
      return None;
    }
    tokens.insert(token.clone(), (Instant::now() + SESSION_TTL, identity));
    Some(token)
  }

  /// The identity a session token belongs to (expired tokens are
  /// pruned and read as signed out).
  fn identity_of(&self, token: Option<&str>) -> Option<SessionIdentity> {
    let token = token?;
    let Ok(mut tokens) = self.tokens.lock() else {
      return None;
    };
    tokens.retain(|_, (expires, _)| *expires > Instant::now());
    tokens.get(token).map(|(_, identity)| identity.clone())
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

/// The header sign-in state for a request: owner sessions have no
/// profile label; member sessions carry their display label.
pub fn signed_in_state(headers: &header::HeaderMap, sessions: &Sessions) -> crate::pages::layout::SignedInState {
  match sessions.identity_of(cookie_token(headers).as_deref()) {
    Some(SessionIdentity::Owner) => crate::pages::layout::SignedInState::In(None),
    Some(SessionIdentity::Member(member)) => crate::pages::layout::SignedInState::In(member.display_label()),
    None => crate::pages::layout::SignedInState::Out,
  }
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

/// The `shared_with` frontmatter keys of a single-note payload,
/// normalized to lowercase trim; absent or malformed is empty.
fn shared_with_frontmatter(body: &JsonValue) -> Vec<String> {
  fn one(value: &JsonValue) -> Option<String> {
    value
      .as_str()
      .map(|single| single.trim().to_lowercase())
      .filter(|single| !single.is_empty())
  }
  match body
    .get("frontmatter")
    .and_then(|frontmatter| frontmatter.get("shared_with"))
  {
    Some(JsonValue::Array(items)) => items.iter().filter_map(one).collect(),
    Some(single) => one(single).into_iter().collect(),
    None => Vec::new(),
  }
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

/// One note's sharing verdict from its upstream payload: public
/// visibility plus the normalized `shared_with` keys.
async fn note_verdict(client: &NotesClient, base: &str, real: &str) -> (bool, Vec<String>) {
  let url = format!(
    "{}/api/notes/{}?include_backlinks=false",
    base.trim_end_matches('/'),
    percent_encode_path(real)
  );
  fetch_json(client, &url).await.map_or_else(
    || (false, Vec::new()),
    |body| (public_frontmatter(&body), shared_with_frontmatter(&body)),
  )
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
  let mut entries: Vec<VaultEntry> = Vec::with_capacity(candidates.len());
  for (real, modified, size, is_note) in candidates {
    let (public, shared_with) = if is_note {
      match verdicts.get(&real) {
        Some((seen_modified, seen_size, verdict, shared)) if *seen_modified == modified && *seen_size == size => {
          (*verdict, shared.clone())
        }
        _ => {
          let verdict = note_verdict(&client, base, &real).await;
          verdicts.insert(real.clone(), (modified, size, verdict.0, verdict.1.clone()));
          verdict
        }
      }
    } else {
      (real.starts_with(MEDIA_PREFIX), Vec::new())
    };
    if public {
      files.entry(virtual_path(&real)).or_insert_with(|| real.clone());
    }
    entries.push(VaultEntry {
      real,
      public,
      shared_with,
    });
  }
  let index = AnonIndex { files, entries };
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

/// A member's slice of the vault: their own namespace prefix and the
/// `shared_with` keys that unlock other people's notes for them.
#[derive(Clone)]
struct MemberSpace {
  prefix: String,
  keys: Vec<String>,
}

impl MemberSpace {
  fn new(member: &MemberIdentity) -> Self {
    Self {
      prefix: member.space_prefix(),
      keys: member.share_keys(),
    }
  }

  fn is_own(&self, real: &str) -> bool {
    real.starts_with(&self.prefix)
  }

  /// Whether a note is shared with this member by its frontmatter.
  fn is_shared(&self, entry: &VaultEntry) -> bool {
    entry
      .shared_with
      .iter()
      .any(|key| self.keys.iter().any(|own| own == key))
  }

  /// The virtual path a vault entry has in this member's projection:
  /// own notes lose the namespace prefix, public and shared notes
  /// lose the top folder (like the anonymous projection); `None`
  /// hides the entry entirely.
  fn virtual_of(&self, entry: &VaultEntry) -> Option<String> {
    if let Some(rest) = entry.real.strip_prefix(&self.prefix) {
      return Some(rest.to_owned());
    }
    if entry.public || self.is_shared(entry) {
      return Some(virtual_path(&entry.real));
    }
    None
  }

  /// The real path a member write targets: the namespace prefix plus
  /// the client path (already-prefixed paths stay; other users'
  /// namespaces and `..` escapes are refused).
  fn write_target(&self, client_path: &str) -> Option<String> {
    let cleaned = client_path.trim_start_matches('/');
    if cleaned.is_empty() || cleaned.split('/').any(|part| part == "..") {
      return None;
    }
    if cleaned.starts_with(&self.prefix) {
      return Some(cleaned.to_owned());
    }
    if cleaned.starts_with("users/") {
      return None;
    }
    Some(format!("{}{cleaned}", self.prefix))
  }
}

/// virtual -> real for one member. Own notes win collisions, then
/// public, then shared; entries are sorted by real path (first wins
/// within a tier).
fn member_files(index: &AnonIndex, space: &MemberSpace) -> HashMap<String, String> {
  let mut files = HashMap::new();
  for tier in 0..3 {
    for entry in &index.entries {
      let entry_tier = if space.is_own(&entry.real) {
        0
      } else if entry.public {
        1
      } else if space.is_shared(entry) {
        2
      } else {
        continue;
      };
      if entry_tier != tier {
        continue;
      }
      if let Some(flat) = space.virtual_of(entry) {
        files.entry(flat).or_insert_with(|| entry.real.clone());
      }
    }
  }
  files
}

fn member_resolve(files: &HashMap<String, String>, virtual_path: &str) -> Option<String> {
  if let Some(real) = files.get(virtual_path) {
    return Some(real.clone());
  }
  // Legacy alias: pre-flattening links used real public/ paths.
  virtual_path
    .strip_prefix(MEDIA_PREFIX)
    .and_then(|stripped| files.get(stripped))
    .cloned()
}

/// real -> virtual for the member's visible (winning) entries.
fn member_virtual_map(files: &HashMap<String, String>) -> HashMap<String, String> {
  files.iter().map(|(flat, real)| (real.clone(), flat.clone())).collect()
}

/// The virtual form of a real folder in a member's projection: own
/// folders lose the namespace prefix, others lose the top segment.
fn member_folder_virtual(space: &MemberSpace, real_folder: &str) -> String {
  let folder = real_folder.trim_start_matches('/');
  let ns = space.prefix.trim_end_matches('/');
  if let Some(rest) = folder.strip_prefix(ns)
    && (rest.is_empty() || rest.starts_with('/'))
  {
    return rest.trim_start_matches('/').to_owned();
  }
  virtual_folder(real_folder)
}

/// real folder -> virtual folder for every folder of a visible entry.
fn member_folder_map(
  index: &AnonIndex,
  space: &MemberSpace,
  files: &HashMap<String, String>,
) -> HashMap<String, String> {
  let winners: HashSet<&String> = files.values().collect();
  let mut map = HashMap::new();
  for entry in &index.entries {
    if !winners.contains(&entry.real) {
      continue;
    }
    let mut parts: Vec<&str> = entry.real.split('/').collect();
    parts.pop();
    for end in 1..=parts.len() {
      let folder = parts[..end].join("/");
      map
        .entry(folder.clone())
        .or_insert_with(|| member_folder_virtual(space, &folder));
    }
  }
  map
}

/// Rewrite one entry to its member-virtual path when visible;
/// false drops the entry.
fn member_rewrite_entry(
  entry: &mut JsonValue,
  virtual_of: &HashMap<String, String>,
  folder_of: &HashMap<String, String>,
) -> bool {
  let Some(real) = entry_path(entry).map(str::to_owned) else {
    return false;
  };
  let Some(flat) = virtual_of.get(&real).cloned() else {
    return false;
  };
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
    let flat_folder = folder_of
      .get(&folder)
      .cloned()
      .unwrap_or_else(|| virtual_folder(&folder));
    obj.insert("folder".to_owned(), JsonValue::String(flat_folder));
  }
  true
}

/// Filter a list/search/graph/backlinks payload to a member's
/// projection, rewriting paths to their member-virtual form.
fn member_transform(
  body: &JsonValue,
  virtual_of: &HashMap<String, String>,
  folder_of: &HashMap<String, String>,
) -> JsonValue {
  let mut filtered = body.clone();
  let mut note_paths: Vec<String> = Vec::new();
  for key in ["notes", "results", "templates", "backlinks"] {
    let Some(items) = filtered.get_mut(key).and_then(JsonValue::as_array_mut) else {
      continue;
    };
    let mut kept: Vec<JsonValue> = Vec::with_capacity(items.len());
    for mut entry in items.drain(..) {
      if member_rewrite_entry(&mut entry, virtual_of, folder_of) {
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
      if member_rewrite_entry(&mut node, virtual_of, folder_of)
        && let Some(id) = entry_path(&node).map(str::to_owned)
      {
        kept_ids.insert(id);
        kept.push(node);
      }
    }
    *nodes = kept;
    if let Some(edges) = filtered.get_mut("edges").and_then(JsonValue::as_array_mut) {
      let mut kept_edges: Vec<JsonValue> = Vec::with_capacity(edges.len());
      let mut seen: HashSet<String> = HashSet::new();
      for mut edge in edges.drain(..) {
        let endpoint = |key: &str| {
          edge
            .get(key)
            .and_then(JsonValue::as_str)
            .and_then(|real| virtual_of.get(real))
            .cloned()
        };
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

/// Filter one note payload to a member's projection: `None` refuses
/// it (not in their slice of the vault).
fn member_note(
  body: &JsonValue,
  virtual_of: &HashMap<String, String>,
  folder_of: &HashMap<String, String>,
) -> Option<JsonValue> {
  let real = body.get("path").and_then(JsonValue::as_str)?;
  let flat = virtual_of.get(real)?;
  let mut transformed = member_transform(body, virtual_of, folder_of);
  if let Some(obj) = transformed.as_object_mut() {
    obj.insert("path".to_owned(), JsonValue::String(flat.clone()));
  }
  Some(transformed)
}

/// Forward one member write to the upstream, rewriting the JSON
/// response's path fields (`path`, `oldPath`, `newPath`) from real
/// vault paths back to the member's virtual form.
async fn member_forward_write(
  base: &str,
  method: &reqwest::Method,
  headers: &header::HeaderMap,
  path: &str,
  query: Option<&str>,
  body: Vec<u8>,
  space: &MemberSpace,
) -> Response {
  let client = NotesClient::new();
  let url = url_with_query(base, path, query);
  let mut request = client.request(method.clone(), url);
  for (name, value) in headers {
    if skip_forward_header(name.as_str()) || name.as_str().eq_ignore_ascii_case("content-length") {
      continue;
    }
    request = request.header(name, value);
  }
  let Ok(response) = request.body(body).send().await else {
    return status(StatusCode::BAD_GATEWAY);
  };
  let status_code = StatusCode::from_u16(response.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
  let Ok(bytes) = response.bytes().await else {
    return status(StatusCode::BAD_GATEWAY);
  };
  if let Ok(mut payload) = serde_json::from_slice::<JsonValue>(&bytes) {
    for field in ["path", "oldPath", "newPath"] {
      let flat = payload
        .get(field)
        .and_then(JsonValue::as_str)
        .and_then(|real| real.strip_prefix(&space.prefix))
        .map(str::to_owned);
      if let (Some(flat), Some(obj)) = (flat, payload.as_object_mut()) {
        obj.insert(field.to_owned(), JsonValue::String(flat));
      }
    }
    let mut response = axum::Json(payload).into_response();
    *response.status_mut() = status_code;
    return response;
  }
  let mut response = axum::response::Response::new(axum::body::Body::from(bytes));
  *response.status_mut() = status_code;
  response
}

/// Member writes stay inside their own namespace: note save, update,
/// delete and move, and folder creation. Everything else is refused.
async fn member_write(
  base: &str,
  method: &reqwest::Method,
  headers: &header::HeaderMap,
  path: &str,
  query: Option<&str>,
  body: Vec<u8>,
  space: &MemberSpace,
) -> Response {
  if path == "/api/notes/move" {
    let Ok(mut payload) = serde_json::from_slice::<JsonValue>(&body) else {
      return status(StatusCode::BAD_REQUEST);
    };
    let (Some(old), Some(new)) = (
      payload.get("oldPath").and_then(JsonValue::as_str).map(str::to_owned),
      payload.get("newPath").and_then(JsonValue::as_str).map(str::to_owned),
    ) else {
      return status(StatusCode::BAD_REQUEST);
    };
    let (Some(old_real), Some(new_real)) = (space.write_target(&old), space.write_target(&new)) else {
      return status(StatusCode::FORBIDDEN);
    };
    if let Some(obj) = payload.as_object_mut() {
      obj.insert("oldPath".to_owned(), JsonValue::String(old_real));
      obj.insert("newPath".to_owned(), JsonValue::String(new_real));
    }
    let body = payload.to_string().into_bytes();
    return member_forward_write(base, method, headers, path, query, body, space).await;
  }
  if path == "/api/folders" && *method == reqwest::Method::POST {
    let Ok(mut payload) = serde_json::from_slice::<JsonValue>(&body) else {
      return status(StatusCode::BAD_REQUEST);
    };
    let Some(client_path) = payload.get("path").and_then(JsonValue::as_str).map(str::to_owned) else {
      return status(StatusCode::BAD_REQUEST);
    };
    let Some(real) = space.write_target(&client_path) else {
      return status(StatusCode::FORBIDDEN);
    };
    if let Some(obj) = payload.as_object_mut() {
      obj.insert("path".to_owned(), JsonValue::String(real));
    }
    let body = payload.to_string().into_bytes();
    return member_forward_write(base, method, headers, path, query, body, space).await;
  }
  if let Some(rest) = path.strip_prefix("/api/notes/")
    && rest != "replace"
  {
    let client_path = percent_decode(rest);
    let Some(real) = space.write_target(&client_path) else {
      return status(StatusCode::FORBIDDEN);
    };
    let upstream_path = format!("/api/notes/{}", percent_encode_path(&real));
    return member_forward_write(base, method, headers, &upstream_path, query, body, space).await;
  }
  status(StatusCode::FORBIDDEN)
}

/// A signed-in member's API dispatch: their own namespace is
/// read/write at virtual paths; public and shared-with-them notes
/// are read-only; everything else is refused as missing.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)] // endpoint dispatch; length tracks the API surface, not logic
async fn member_api(
  state: &ProxyState,
  base: &str,
  member: &MemberIdentity,
  method: &reqwest::Method,
  headers: &header::HeaderMap,
  path: &str,
  query: Option<&str>,
  body: Vec<u8>,
) -> Response {
  if !path.starts_with("/api/") {
    return forward_passthrough(base, method, headers, path, query, body).await;
  }
  if passthrough_api(path) {
    return if is_write(method) {
      status(StatusCode::FORBIDDEN)
    } else {
      forward_passthrough(base, method, headers, path, query, body).await
    };
  }
  let handled = path == "/api/notes"
    || path == "/api/notes/move"
    || path == "/api/folders"
    || path == "/api/search"
    || path == "/api/graph"
    || path == "/api/templates"
    || path.starts_with("/api/notes/")
    || path.starts_with("/api/folders/")
    || path.starts_with("/api/media/")
    || path.starts_with("/api/export/");
  if !handled {
    return status(StatusCode::FORBIDDEN);
  }
  let space = MemberSpace::new(member);
  if is_write(method) {
    return member_write(base, method, headers, path, query, body, &space).await;
  }
  let Some(index) = anon_index(state, base).await else {
    return status(StatusCode::NOT_FOUND);
  };
  let files = member_files(&index, &space);
  let virtual_of = member_virtual_map(&files);
  let folder_of = member_folder_map(&index, &space, &files);
  let client = NotesClient::new();
  if path == "/api/notes" {
    let url = url_with_query(base, "/api/notes", None);
    let Some(list) = fetch_json(&client, &url).await else {
      return status(StatusCode::NOT_FOUND);
    };
    let mut out = member_transform(&list, &virtual_of, &folder_of);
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
    let Some(real) = member_resolve(&files, &flat) else {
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
    return member_note(&payload, &virtual_of, &folder_of).map_or_else(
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
    let mut out = member_transform(&results, &virtual_of, &folder_of);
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
      |graph| axum::Json(member_transform(&graph, &virtual_of, &folder_of)).into_response(),
    );
  }
  if path == "/api/templates" {
    let url = url_with_query(base, "/api/templates", query);
    return fetch_json(&client, &url).await.map_or_else(
      || status(StatusCode::NOT_FOUND),
      |templates| axum::Json(member_transform(&templates, &virtual_of, &folder_of)).into_response(),
    );
  }
  for (prefix, upstream_prefix) in [("/api/media/", "/api/media/"), ("/api/export/", "/api/export/")] {
    if let Some(rest) = path.strip_prefix(prefix) {
      let flat = percent_decode(rest);
      let Some(real) = member_resolve(&files, &flat) else {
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
  let identity = sessions.identity_of(cookie_token(&parts.headers).as_deref());
  let method = parts.method.clone();
  let path = parts.uri.path().to_owned();
  let query = parts.uri.query().map(str::to_owned);

  if identity.is_none() {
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

  if let Some(SessionIdentity::Member(member)) = identity {
    if path.starts_with("/share/") {
      return status(StatusCode::FORBIDDEN);
    }
    let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
      return status(StatusCode::BAD_REQUEST);
    };
    return member_api(
      &state,
      &base,
      &member,
      &method,
      &parts.headers,
      &path,
      query.as_deref(),
      bytes.to_vec(),
    )
    .await;
  }

  let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
    return status(StatusCode::BAD_REQUEST);
  };
  forward_passthrough(&base, &method, &parts.headers, &path, query.as_deref(), bytes.to_vec()).await
}

/// Mint a session for `identity` and redirect to the vault with the
/// session cookie set (shared by password and OAuth sign-in).
fn session_response(state: &ProxyState, identity: SessionIdentity) -> Response {
  let Some(token) = state.sessions.issue(identity) else {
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

/// The login page model for the methods this deployment has
/// configured: password, Google, GitHub.
fn login_view(state: &ProxyState, failed: bool, oauth_failed: bool, email_notice: EmailNotice) -> LoginView {
  LoginView {
    failed,
    oauth_failed,
    email_notice,
    password: password(&state.gate).is_some(),
    google: state.gate.oauth.google.is_some(),
    github: state.gate.oauth.github.is_some(),
    email: state.gate.mail.enabled(),
  }
}

async fn login_page(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
  headers: header::HeaderMap,
) -> Response {
  if authenticated(&headers, &state.sessions) {
    return axum::response::Redirect::to("/notes").into_response();
  }
  let oauth_failed = params.get("oauth").is_some_and(|value| value == "failed");
  let email_notice = match params.get("email").map(String::as_str) {
    Some("sent") => EmailNotice::Sent,
    Some("failed") => EmailNotice::Failed,
    Some("invalid") => EmailNotice::Invalid,
    _ => EmailNotice::None,
  };
  Html(login_markup(&login_view(&state, false, oauth_failed, email_notice))).into_response()
}

async fn login_submit(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  let Some(expected) = password(&state.gate) else {
    return Html(login_markup(&login_view(&state, false, false, EmailNotice::None))).into_response();
  };
  let submitted = form.get("password").map_or("", String::as_str);
  if !bool::from(expected.as_bytes().ct_eq(submitted.as_bytes())) {
    return Html(login_markup(&login_view(&state, true, false, EmailNotice::None))).into_response();
  }
  session_response(&state, SessionIdentity::Owner)
}

/// How long an email sign-in link stays valid.
const EMAIL_TOKEN_TTL: Duration = Duration::from_mins(15);
const MAX_EMAIL_TOKENS: usize = 256;

/// Trim and lowercase an email address for a sign-in link, or
/// `None` when it does not look like one mailbox address.
fn normalize_email(raw: &str) -> Option<String> {
  let email = raw.trim().to_lowercase();
  if email.is_empty() || email.len() > 254 || email.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
    return None;
  }
  let (local, domain) = email.split_once('@')?;
  if local.is_empty()
    || local.starts_with('.')
    || local.ends_with('.')
    || domain.is_empty()
    || domain.contains('@')
    || !domain.contains('.')
    || domain.starts_with('.')
    || domain.ends_with('.')
  {
    return None;
  }
  Some(email)
}

fn email_token_store(tokens: &EmailTokens, email: &str) -> Option<String> {
  let value = random_token()?;
  let Ok(mut tokens) = tokens.lock() else {
    return None;
  };
  let now = Instant::now();
  tokens.retain(|_, (_, expires)| *expires > now);
  if tokens.len() >= MAX_EMAIL_TOKENS {
    return None;
  }
  tokens.insert(value.clone(), (email.to_owned(), now + EMAIL_TOKEN_TTL));
  Some(value)
}

/// Consume a sign-in token: the email it was issued for, once.
fn email_token_take(tokens: &EmailTokens, value: &str) -> Option<String> {
  let Ok(mut tokens) = tokens.lock() else {
    return None;
  };
  match tokens.remove(value) {
    Some((email, expires)) if expires > Instant::now() => Some(email),
    _ => None,
  }
}

fn sign_in_message(from: &str, to: &str, link: &str) -> String {
  format!(
    "From: {from}\r\nTo: {to}\r\nSubject: Sign in to {brand}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHello,\r\n\r\nUse this link to sign in to {brand}. It works once and expires in 15 minutes:\r\n\r\n{link}\r\n\r\nIf you didn't ask for this, just ignore this email.\r\n",
    brand = configuration::APP_NAME
  )
}

/// Escape DATA lines beginning with a dot, as SMTP requires.
fn dot_stuff(message: &str) -> String {
  let mut stuffed = String::with_capacity(message.len() + 8);
  for line in message.lines() {
    if line.starts_with('.') {
      stuffed.push('.');
    }
    stuffed.push_str(line);
    stuffed.push_str("\r\n");
  }
  stuffed
}

/// The bare address inside a `MAIL_FROM` sender (`Name <a@b>` or `a@b`).
fn envelope_address(from: &str) -> Option<String> {
  let candidate = from
    .split('<')
    .nth(1)
    .and_then(|rest| rest.split('>').next())
    .unwrap_or(from)
    .trim();
  if candidate.contains('@') && !candidate.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
    Some(candidate.to_owned())
  } else {
    None
  }
}

/// One lock-step SMTP conversation. Replies are read a line at a
/// time; `250-` continuations run until a `250 ` final line.
struct SmtpConn<S> {
  reader: BufReader<S>,
}

impl<S> SmtpConn<S>
where
  S: AsyncRead + AsyncWrite + Unpin,
{
  async fn read_reply(&mut self) -> std::result::Result<(u16, String), String> {
    let mut text = String::new();
    loop {
      let mut line = String::new();
      let read = self
        .reader
        .read_line(&mut line)
        .await
        .map_err(|error| error.to_string())?;
      if read == 0 {
        return Err("the mail server closed the connection".to_owned());
      }
      text.push_str(&line);
      let code: u16 = line
        .get(..3)
        .and_then(|digits| digits.parse().ok())
        .ok_or_else(|| format!("bad mail-server reply: {line:?}"))?;
      if line.as_bytes().get(3) != Some(&b'-') {
        return Ok((code, text));
      }
    }
  }

  async fn write_raw(&mut self, bytes: &str) -> std::result::Result<(), String> {
    self
      .reader
      .get_mut()
      .write_all(bytes.as_bytes())
      .await
      .map_err(|error| error.to_string())?;
    self.reader.get_mut().flush().await.map_err(|error| error.to_string())
  }

  /// Send one command and require one of its reply codes. The
  /// label (never the command itself) goes into error text, so
  /// AUTH payloads stay out of logs.
  async fn expect(&mut self, command: &str, label: &str, codes: &[u16]) -> std::result::Result<String, String> {
    self.write_raw(command).await?;
    let (code, text) = self.read_reply().await?;
    if codes.contains(&code) {
      Ok(text)
    } else {
      Err(format!("mail server answered {code} to {label}: {}", text.trim()))
    }
  }
}

fn tls_client_config() -> rustls::ClientConfig {
  rustls::ClientConfig::builder()
    .with_root_certificates(rustls::RootCertStore {
      roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    })
    .with_no_client_auth()
}

/// The authenticated part of the conversation, once the transport
/// (plain or STARTTLS-wrapped) is up.
async fn smtp_finish<S>(
  conn: &mut SmtpConn<S>,
  config: &EmailConfig,
  from: &str,
  to: &str,
  message: &str,
) -> std::result::Result<(), String>
where
  S: AsyncRead + AsyncWrite + Unpin,
{
  if let Some(username) = &config.username {
    conn.expect("AUTH LOGIN\r\n", "AUTH LOGIN", &[334]).await?;
    let user = base64::engine::general_purpose::STANDARD.encode(username);
    conn
      .expect(&format!("{user}\r\n"), "AUTH LOGIN username", &[334])
      .await?;
    let pass = base64::engine::general_purpose::STANDARD.encode(config.password.as_deref().unwrap_or_default());
    conn
      .expect(&format!("{pass}\r\n"), "AUTH LOGIN password", &[235])
      .await?;
  }
  conn
    .expect(&format!("MAIL FROM:<{from}>\r\n"), "MAIL FROM", &[250])
    .await?;
  conn
    .expect(&format!("RCPT TO:<{to}>\r\n"), "RCPT TO", &[250, 251])
    .await?;
  conn.expect("DATA\r\n", "DATA", &[354]).await?;
  conn.write_raw(&format!("{}.\r\n", dot_stuff(message))).await?;
  let (code, text) = conn.read_reply().await?;
  if code != 250 {
    return Err(format!("mail server refused the message with {code}: {}", text.trim()));
  }
  let _ = conn.write_raw("QUIT\r\n").await;
  Ok(())
}

/// Connect, optionally upgrade with STARTTLS, and deliver `message`.
async fn smtp_dialogue(
  config: &EmailConfig,
  from: &str,
  to: &str,
  message: &str,
  ehlo_domain: &str,
) -> std::result::Result<(), String> {
  let host = config.host.as_deref().ok_or("SMTP_HOST is not set")?;
  let tcp = tokio::net::TcpStream::connect((host, config.port))
    .await
    .map_err(|error| format!("connecting to {host}: {error}"))?;
  let mut conn = SmtpConn {
    reader: BufReader::new(tcp),
  };
  let (code, text) = conn.read_reply().await?;
  if code != 220 {
    return Err(format!("mail server greeting was {code}: {}", text.trim()));
  }
  let extensions = conn.expect(&format!("EHLO {ehlo_domain}\r\n"), "EHLO", &[250]).await?;
  if !config.starttls {
    return smtp_finish(&mut conn, config, from, to, message).await;
  }
  if !extensions.to_lowercase().contains("starttls") {
    return Err("the mail server does not offer STARTTLS".to_owned());
  }
  conn.expect("STARTTLS\r\n", "STARTTLS", &[220]).await?;
  let tcp = conn.reader.into_inner();
  let server_name = rustls::pki_types::ServerName::try_from(host.to_owned()).map_err(|error| error.to_string())?;
  let tls = tokio_rustls::TlsConnector::from(Arc::new(tls_client_config()))
    .connect(server_name, tcp)
    .await
    .map_err(|error| error.to_string())?;
  let mut conn = SmtpConn {
    reader: BufReader::new(tls),
  };
  conn.expect(&format!("EHLO {ehlo_domain}\r\n"), "EHLO", &[250]).await?;
  smtp_finish(&mut conn, config, from, to, message).await
}

/// Deliver one sign-in link, with a bounded wait for the relay.
async fn send_sign_in_email(config: &EmailConfig, to: &str, link: &str) -> std::result::Result<(), String> {
  let from = config.from.as_deref().ok_or("MAIL_FROM is not set")?;
  let envelope = envelope_address(from).ok_or_else(|| format!("MAIL_FROM {from:?} has no address"))?;
  let ehlo_domain = envelope.split('@').nth(1).unwrap_or("localhost");
  let message = sign_in_message(from, to, link);
  tokio::time::timeout(
    Duration::from_secs(15),
    smtp_dialogue(config, &envelope, to, &message, ehlo_domain),
  )
  .await
  .unwrap_or_else(|_| Err("sending the email timed out".to_owned()))
}

fn email_redirect(notice: &str) -> Response {
  axum::response::Redirect::to(format!("/login?email={notice}").as_str()).into_response()
}

/// `POST /auth/email`: mint a one-time link and mail it. The reply
/// to the browser only says whether the mail left, never whether
/// the address has an account (none exist to enumerate).
async fn email_link_start(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  headers: header::HeaderMap,
  axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> Response {
  if !state.gate.mail.enabled() {
    return status(StatusCode::NOT_FOUND);
  }
  let Some(email) = form.get("email").and_then(|value| normalize_email(value)) else {
    return email_redirect("invalid");
  };
  let Some(token) = email_token_store(&state.email_tokens, &email) else {
    return email_redirect("failed");
  };
  let Some(base) = public_base_url(&headers, state.gate.oauth.base_url.as_deref()) else {
    return email_redirect("failed");
  };
  let link = format!("{base}/auth/email/callback?token={token}");
  match send_sign_in_email(&state.gate.mail, &email, &link).await {
    Ok(()) => email_redirect("sent"),
    Err(error) => {
      eprintln!("sign-in email to {email} failed: {error}");
      email_redirect("failed")
    }
  }
}

/// `GET /auth/email/callback?token=…`: the link's landing. A live
/// token becomes a member session for its email (own vault, same
/// tier as OAuth members); anything else bounces to `/login`.
async fn email_callback(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
) -> Response {
  let Some(email) = params
    .get("token")
    .and_then(|token| email_token_take(&state.email_tokens, token))
  else {
    return email_redirect("invalid");
  };
  let member = MemberIdentity::new(Provider::Email, email.clone(), Some(email), None, None);
  if !oauth_allowed(&state.gate.oauth, &member) {
    return oauth_failed();
  }
  session_response(&state, SessionIdentity::Member(member))
}

/// Percent-encode one query/form component (everything outside the
/// unreserved set is encoded; space is `%20`, accepted by both
/// providers in authorize URLs and token request bodies).
fn query_encode(value: &str) -> String {
  let mut encoded = String::with_capacity(value.len());
  for byte in value.bytes() {
    match byte {
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
        encoded.push(byte as char);
      }
      _ => {
        let _ = write!(encoded, "%{byte:02X}");
      }
    }
  }
  encoded
}

fn form_encode(pairs: &[(&str, &str)]) -> String {
  pairs
    .iter()
    .map(|(key, value)| format!("{}={}", query_encode(key), query_encode(value)))
    .collect::<Vec<String>>()
    .join("&")
}

const fn provider_config(oauth: &OAuthConfig, provider: Provider) -> Option<&OAuthProvider> {
  match provider {
    Provider::Google => oauth.google.as_ref(),
    Provider::GitHub => oauth.github.as_ref(),
    Provider::Email => None,
  }
}

/// The public base URL (`https://sot.craole.cc`): the configured
/// base URL when set, else derived from the request host (forwarded
/// proto honored; plain localhost stays http for local development).
fn public_base_url(headers: &header::HeaderMap, base_url: Option<&str>) -> Option<String> {
  if let Some(base) = base_url.map(str::trim).filter(|base| !base.is_empty()) {
    return Some(base.trim_end_matches('/').to_owned());
  }
  let host = headers.get(header::HOST)?.to_str().ok()?.trim();
  if host.is_empty() {
    return None;
  }
  let forwarded = header::HeaderName::from_static("x-forwarded-proto");
  let proto = headers
    .get(&forwarded)
    .and_then(|value| value.to_str().ok())
    .map(str::trim)
    .filter(|value| matches!(*value, "http" | "https"))
    .unwrap_or_else(|| {
      if host.starts_with("localhost") || host.starts_with("127.0.0.1") {
        "http"
      } else {
        "https"
      }
    });
  Some(format!("{proto}://{host}"))
}

/// The redirect URI registered with the provider for its callback.
fn oauth_redirect_uri(headers: &header::HeaderMap, provider: Provider, base_url: Option<&str>) -> Option<String> {
  Some(format!(
    "{}/auth/{}/callback",
    public_base_url(headers, base_url)?,
    provider.path()
  ))
}

fn oauth_authorize_url(provider: Provider, client_id: &str, redirect_uri: &str, state: &str) -> String {
  let (base, scope) = match provider {
    Provider::Google => ("https://accounts.google.com/o/oauth2/v2/auth", "openid email profile"),
    Provider::GitHub => ("https://github.com/login/oauth/authorize", "read:user user:email"),
    // Email sign-in has no authorize redirect; oauth_start only
    // ever runs for the OAuth providers above.
    Provider::Email => ("", ""),
  };
  let mut pairs = vec![
    ("client_id", client_id),
    ("redirect_uri", redirect_uri),
    ("response_type", "code"),
    ("scope", scope),
    ("state", state),
  ];
  if provider == Provider::Google {
    pairs.push(("access_type", "online"));
    pairs.push(("prompt", "select_account"));
  }
  format!("{base}?{}", form_encode(&pairs))
}

/// How long an OAuth state stays valid while the member signs in at
/// the provider.
const OAUTH_STATE_TTL: Duration = Duration::from_mins(10);

fn oauth_state_store(state: &ProxyState, provider: Provider) -> Option<String> {
  let value = random_token()?;
  let Ok(mut states) = state.oauth_states.lock() else {
    return None;
  };
  let now = Instant::now();
  states.retain(|_, (_, expires)| *expires > now);
  if states.len() >= 256 {
    return None;
  }
  states.insert(value.clone(), (provider, now + OAUTH_STATE_TTL));
  Some(value)
}

fn oauth_state_take(state: &ProxyState, provider: Provider, value: &str) -> bool {
  let Ok(mut states) = state.oauth_states.lock() else {
    return false;
  };
  matches!(states.remove(value), Some((owner, expires)) if owner == provider && expires > Instant::now())
}

#[allow(clippy::unused_async)] // shared by both provider handlers, which await it
async fn oauth_start(state: &ProxyState, headers: &header::HeaderMap, provider: Provider) -> Response {
  let (Some(config), Some(redirect_uri)) = (
    provider_config(&state.gate.oauth, provider),
    oauth_redirect_uri(headers, provider, state.gate.oauth.base_url.as_deref()),
  ) else {
    return status(StatusCode::NOT_FOUND);
  };
  let Some(value) = oauth_state_store(state, provider) else {
    return status(StatusCode::SERVICE_UNAVAILABLE);
  };
  let url = oauth_authorize_url(provider, &config.client_id, &redirect_uri, &value);
  axum::response::Redirect::to(url.as_str()).into_response()
}

async fn google_start(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  headers: header::HeaderMap,
) -> Response {
  oauth_start(&state, &headers, Provider::Google).await
}

async fn github_start(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  headers: header::HeaderMap,
) -> Response {
  oauth_start(&state, &headers, Provider::GitHub).await
}

/// Exchange an authorization code for an access token. Form-encoded
/// by hand: the workspace reqwest has no `form` feature, and the
/// values involved may contain reserved characters.
async fn oauth_exchange_code(
  client: &NotesClient,
  provider: Provider,
  config: &OAuthProvider,
  code: &str,
  redirect_uri: &str,
) -> Option<String> {
  let url = match provider {
    Provider::Google => "https://oauth2.googleapis.com/token",
    Provider::GitHub => "https://github.com/login/oauth/access_token",
    Provider::Email => "",
  };
  let body = form_encode(&[
    ("client_id", &config.client_id),
    ("client_secret", &config.client_secret),
    ("code", code),
    ("redirect_uri", redirect_uri),
    ("grant_type", "authorization_code"),
  ]);
  let mut request = client
    .post(url)
    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
    .header(header::USER_AGENT, configuration::APP_NAME)
    .body(body);
  if provider == Provider::GitHub {
    request = request.header(header::ACCEPT, "application/json");
  }
  let payload = request.send().await.ok()?.json::<JsonValue>().await.ok()?;
  if payload.get("error").is_some() {
    return None;
  }
  payload.get("access_token")?.as_str().map(str::to_owned)
}

/// The member identity behind an access token: Google userinfo
/// (verified email required) or the GitHub profile.
async fn oauth_member_identity(client: &NotesClient, provider: Provider, access_token: &str) -> Option<MemberIdentity> {
  let url = match provider {
    Provider::Google => "https://openidconnect.googleapis.com/v1/userinfo",
    Provider::GitHub => "https://api.github.com/user",
    Provider::Email => "",
  };
  let payload = client
    .get(url)
    .bearer_auth(access_token)
    .header(header::USER_AGENT, configuration::APP_NAME)
    .send()
    .await
    .ok()?
    .json::<JsonValue>()
    .await
    .ok()?;
  match provider {
    Provider::Google => {
      if payload.get("email_verified").and_then(JsonValue::as_bool) != Some(true) {
        return None;
      }
      let subject = payload.get("sub")?.as_str()?.to_owned();
      let email = payload.get("email")?.as_str()?.to_owned();
      let name = payload.get("name").and_then(JsonValue::as_str).map(str::to_owned);
      Some(MemberIdentity::new(provider, subject, Some(email), None, name))
    }
    Provider::GitHub => {
      let subject = payload.get("id")?.to_string();
      let login = payload.get("login")?.as_str()?.to_owned();
      let name = payload.get("name").and_then(JsonValue::as_str).map(str::to_owned);
      Some(MemberIdentity::new(provider, subject, None, Some(login), name))
    }
    Provider::Email => None,
  }
}

/// The configured allowlist, when non-empty, decides who may sign in;
/// empty lets any account the provider authenticates in.
fn oauth_allowed(oauth: &OAuthConfig, member: &MemberIdentity) -> bool {
  match member.provider {
    Provider::Google | Provider::Email => {
      oauth.allowed_emails.is_empty()
        || member.email.as_ref().is_some_and(|email| {
          oauth
            .allowed_emails
            .iter()
            .any(|allowed| allowed.trim().eq_ignore_ascii_case(email.trim()))
        })
    }
    Provider::GitHub => {
      oauth.allowed_github_users.is_empty()
        || member.login.as_ref().is_some_and(|login| {
          oauth
            .allowed_github_users
            .iter()
            .any(|allowed| allowed.trim().eq_ignore_ascii_case(login.trim()))
        })
    }
  }
}

fn oauth_failed() -> Response {
  axum::response::Redirect::to("/login?oauth=failed").into_response()
}

async fn oauth_callback(
  state: &ProxyState,
  headers: &header::HeaderMap,
  params: &HashMap<String, String>,
  provider: Provider,
) -> Response {
  let (Some(config), Some(redirect_uri), Some(code), Some(state_value)) = (
    provider_config(&state.gate.oauth, provider),
    oauth_redirect_uri(headers, provider, state.gate.oauth.base_url.as_deref()),
    params.get("code"),
    params.get("state"),
  ) else {
    return oauth_failed();
  };
  if !oauth_state_take(state, provider, state_value) {
    return oauth_failed();
  }
  let client = NotesClient::new();
  let Some(access_token) = oauth_exchange_code(&client, provider, config, code, &redirect_uri).await else {
    return oauth_failed();
  };
  let Some(member) = oauth_member_identity(&client, provider, &access_token).await else {
    return oauth_failed();
  };
  if !oauth_allowed(&state.gate.oauth, &member) {
    return oauth_failed();
  }
  session_response(state, SessionIdentity::Member(member))
}

async fn google_callback(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
  headers: header::HeaderMap,
) -> Response {
  oauth_callback(&state, &headers, &params, Provider::Google).await
}

async fn github_callback(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
  headers: header::HeaderMap,
) -> Response {
  oauth_callback(&state, &headers, &params, Provider::GitHub).await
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

/// The state of the last email-link attempt, echoed on `/login`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EmailNotice {
  None,
  Sent,
  Failed,
  Invalid,
}

/// What the login page offers: which sign-in methods this deployment
/// has configured, and whether the last attempt failed.
#[allow(clippy::struct_excessive_bools)] // independent sign-in methods; the markup stays a pure function of them
struct LoginView {
  failed: bool,
  oauth_failed: bool,
  email_notice: EmailNotice,
  password: bool,
  google: bool,
  github: bool,
  email: bool,
}

const GOOGLE_MARK: &str = "<svg viewBox=\"0 0 48 48\" aria-hidden=\"true\"><path fill=\"#FFC107\" d=\"M43.611 20.083H42V20H24v8h11.303c-1.649 4.657-5.247 8-11.303 8-6.627 0-12-5.373-12-12s5.373-12 12-12c3.059 0 5.842 1.154 7.961 3.039l5.657-5.657C34.046 6.053 29.268 4 24 4 12.955 4 4 12.955 4 24s8.955 20 20 20 20-8.955 20-20c0-1.341-.138-2.65-.389-3.917z\"/><path fill=\"#FF3D00\" d=\"M6.306 14.691l6.571 4.819C14.655 15.108 18.961 12 24 12c3.059 0 5.842 1.154 7.961 3.039l5.657-5.657C34.046 6.053 29.268 4 24 4 16.318 4 9.656 8.337 6.306 14.691z\"/><path fill=\"#4CAF50\" d=\"M43.611 20.083H42V20H24v8h11.303c-.792 2.237-2.231 4.166-4.087 5.571-.001-.001.002-.001.003-.002l6.19 5.238C36.971 39.205 44 34 44 24c0-1.341-.138-2.65-.389-3.917z\"/><path fill=\"#1976D2\" d=\"M6.306 14.691C4.903 17.458 4 20.58 4 24c0 3.42.903 6.542 2.306 9.309l6.522-5.025C12.275 26.552 12 24.343 12 24s.275-2.552.828-4.284l-6.522-5.025z\"/></svg>";
const GITHUB_MARK: &str = "<svg viewBox=\"0 0 20 20\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M10 1.8C5.47 1.8 1.8 5.47 1.8 10C1.8 13.62 4.15 16.7 7.41 17.78C7.82 17.85 7.97 17.6 7.97 17.39C7.97 17.2 7.96 16.69 7.96 16.02C5.68 16.51 5.2 14.92 5.2 14.92C4.83 13.97 4.29 13.72 4.29 13.72C3.55 13.21 4.35 13.22 4.35 13.22C5.17 13.28 5.6 14.06 5.6 14.06C6.33 15.31 7.51 14.95 7.99 14.74C8.06 14.21 8.28 13.85 8.51 13.65C6.69 13.44 4.78 12.74 4.78 9.6C4.78 8.7 5.1 7.97 5.63 7.4C5.54 7.19 5.26 6.36 5.71 5.23C5.71 5.23 6.4 5.01 7.96 6.07C8.62 5.89 9.31 5.8 10 5.8C10.69 5.8 11.38 5.89 12.04 6.07C13.6 5.01 14.29 5.23 14.29 5.23C14.74 6.36 14.46 7.19 14.37 7.4C14.9 7.97 15.22 8.7 15.22 9.6C15.22 12.75 13.3 13.44 11.48 13.64C11.77 13.89 12.03 14.39 12.03 15.16C12.03 16.26 12.02 17.14 12.02 17.39C12.02 17.61 12.17 17.86 12.59 17.78C15.85 16.69 18.2 13.62 18.2 10C18.2 5.47 14.53 1.8 10 1.8Z\"/></svg>";

fn login_markup(view: &LoginView) -> String {
  let configured = view.password || view.google || view.github || view.email;
  let note = if !configured {
    "<p class=\"login-error\">Sign-in isn't set up on this site yet.</p>"
  } else if matches!(view.email_notice, EmailNotice::Invalid) {
    "<p class=\"login-error\">That email address doesn't look right.</p>"
  } else if matches!(view.email_notice, EmailNotice::Failed) {
    "<p class=\"login-error\">That email couldn't be sent. Try again in a bit.</p>"
  } else if view.oauth_failed {
    "<p class=\"login-error\">That sign-in didn't complete. Try again.</p>"
  } else if view.failed {
    "<p class=\"login-error\">That password didn't match. Try again.</p>"
  } else if matches!(view.email_notice, EmailNotice::Sent) {
    "<p class=\"login-note\">Check your email for a sign-in link. It works once and expires in 15 minutes.</p>"
  } else {
    ""
  };
  let mut oauth = String::new();
  if view.google {
    let _ = write!(
      oauth,
      "<a class=\"oauth-btn\" href=\"/auth/google\" aria-label=\"Continue with Google\" title=\"Continue with Google\">{GOOGLE_MARK}</a>"
    );
  }
  if view.github {
    let _ = write!(
      oauth,
      "<a class=\"oauth-btn\" href=\"/auth/github\" aria-label=\"Continue with GitHub\" title=\"Continue with GitHub\">{GITHUB_MARK}</a>"
    );
  }
  let mut blocks = Vec::new();
  if !oauth.is_empty() {
    blocks.push(format!("<div class=\"oauth-row\">{oauth}</div>"));
  }
  if view.email {
    blocks.push(
      "<form method=\"post\" action=\"/auth/email\"><label for=\"em\">Email address</label><input id=\"em\" name=\"email\" type=\"email\" autocomplete=\"email\" placeholder=\"Enter your email address\" required><button class=\"login-primary\" type=\"submit\">Continue</button></form>".to_owned(),
    );
  }
  if view.password {
    blocks.push(
      "<form method=\"post\" action=\"/login\"><label for=\"pw\">Password</label><input id=\"pw\" name=\"password\" type=\"password\" autocomplete=\"current-password\" required><button class=\"login-secondary\" type=\"submit\">Sign in</button></form>".to_owned(),
    );
  }
  let body = blocks.join("<div class=\"login-divider\">or</div>");
  let foot = if view.email {
    "<p class=\"login-foot\">New here? <a href=\"/create-your-vault\">Create your own vault on your machine</a> — signing in here only opens this showcase vault.<br><a href=\"/notes\">Browse public notes</a></p>"
  } else {
    "<p class=\"login-foot\"><a href=\"/notes\">Browse public notes</a></p>"
  };
  format!(
    "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Sign in · Memory</title><link rel=\"stylesheet\" href=\"/styles/app.css\"><style>:root{{--login-bg:#faf6ef;--login-card:#fffdf9;--login-ink:#1c1917;--login-muted:#6b625c;--login-border:#e4ddd2;--login-soft:#e6f4f1}}@media (prefers-color-scheme:dark){{:root:not([data-theme=\"light\"]){{--login-bg:#17201e;--login-card:#202b28;--login-ink:#f7f5f0;--login-muted:#c2cbc7;--login-border:#31403c;--login-soft:#0c5e57}}}}html[data-theme=\"dark\"]{{--login-bg:#17201e;--login-card:#202b28;--login-ink:#f7f5f0;--login-muted:#c2cbc7;--login-border:#31403c;--login-soft:#0c5e57}}body{{font-family:var(--font-ui,Inter,sans-serif);background:var(--login-bg);color:var(--login-ink);margin:0;display:grid;place-items:center;min-height:100vh;padding:1.5rem}}.login-card{{background:var(--login-card);border:1px solid var(--login-border);border-radius:20px;padding:2rem 1.75rem;width:min(92vw,400px);box-shadow:0 24px 60px rgb(28 25 23/.25)}}.login-card h1{{font-size:1.5rem;margin:0 0 .4rem;text-align:center}}.login-sub{{text-align:center;color:var(--login-muted);margin:0 0 1.25rem!important;font-size:.95rem}}.login-error{{color:#dc2626!important;text-align:center}}.login-note{{color:#0f766e;text-align:center}}label{{display:block;font-size:.9rem;margin:0 0 .4rem;font-weight:600}}input{{width:100%;padding:.7rem .8rem;border:1px solid var(--login-border);border-radius:10px;font:inherit;background:var(--login-card);color:var(--login-ink)}}input:focus{{outline:2px solid #0f766e;outline-offset:1px}}.login-primary{{margin-top:.8rem;width:100%;padding:.7rem;border:0;border-radius:10px;background:#0f766e;color:#fff;font:inherit;font-weight:600;cursor:pointer}}.login-primary:hover{{background:#0a4c46}}.login-secondary{{margin-top:.8rem;width:100%;padding:.65rem;border-radius:10px;background:transparent;border:1px solid var(--login-border);color:var(--login-ink);font:inherit;font-weight:600;cursor:pointer}}.login-secondary:hover{{background:var(--login-soft)}}.oauth-row{{display:flex;gap:.6rem}}.oauth-btn{{flex:1;display:flex;align-items:center;justify-content:center;height:52px;border:1px solid var(--login-border);border-radius:12px;background:var(--login-card);color:var(--login-ink)}}.oauth-btn:hover{{background:var(--login-soft)}}.oauth-btn svg{{width:24px;height:24px}}.login-divider{{display:flex;align-items:center;gap:.9rem;margin:1.1rem 0;color:var(--login-muted);font-size:.85rem}}.login-divider::before,.login-divider::after{{content:\"\";flex:1;border-top:1px solid var(--login-border)}}.login-foot{{text-align:center;color:var(--login-muted);font-size:.9rem;margin:1.1rem 0 0!important;line-height:1.6}}.login-foot a{{color:#0e7490}}</style></head><body><main class=\"login-card\"><h1>Sign in</h1><p class=\"login-sub\">Sign in to open this showcase vault.</p>{note}{body}{foot}</main></body></html>"
  )
}

/// The public Memory page: our site chrome around the proxied app.
async fn notes_page(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  headers: header::HeaderMap,
) -> Response {
  let signed_in = signed_in_state(&headers, &state.sessions);
  crate::pages::notes::render_shell(NOTES_APP_PATH, false, Some(signed_in)).await
}

/// Which account page the avatar menu opened.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AccountKind {
  Profile,
  Settings,
}

fn non_empty(value: Option<&str>) -> Option<String> {
  value.map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
}

/// The sign-in methods this deployment offers, for the settings page.
fn configured_methods(view: &LoginView) -> String {
  let mut methods = Vec::new();
  if view.password {
    methods.push("Password");
  }
  if view.google {
    methods.push("Google");
  }
  if view.github {
    methods.push("GitHub");
  }
  if view.email {
    methods.push("Email link");
  }
  if methods.is_empty() {
    "None configured".to_owned()
  } else {
    methods.join(", ")
  }
}

fn profile_rows(identity: Option<&SessionIdentity>) -> Vec<(&'static str, String)> {
  match identity {
    None => vec![
      ("Status", "Signed out".to_owned()),
      ("Account", "Not signed in".to_owned()),
      ("Access", "Public notes only".to_owned()),
    ],
    Some(SessionIdentity::Owner) => vec![
      ("Status", "Signed in".to_owned()),
      ("Account", "Site owner".to_owned()),
      ("Access", "Full vault".to_owned()),
      ("Vault", "All notes".to_owned()),
    ],
    Some(SessionIdentity::Member(member)) => {
      let mut rows = vec![
        ("Status", "Signed in".to_owned()),
        ("Provider", member.provider.label().to_owned()),
      ];
      if let Some(name) = non_empty(member.name.as_deref()) {
        rows.push(("Name", name));
      }
      if let Some(email) = non_empty(member.email.as_deref()) {
        rows.push(("Email", email));
      }
      if let Some(login) = non_empty(member.login.as_deref()) {
        rows.push(("GitHub login", login));
      }
      rows.push((
        "Access",
        "Your vault, public notes, and notes shared with you".to_owned(),
      ));
      rows.push(("Vault space", member.space_prefix()));
      rows
    }
  }
}

fn settings_rows(identity: Option<&SessionIdentity>, methods: &str) -> Vec<(&'static str, String)> {
  match identity {
    None => vec![
      ("Sign-in method", "Not signed in".to_owned()),
      ("Available sign-in methods", methods.to_owned()),
      ("Vault access", "Public notes only".to_owned()),
      ("Session", "None".to_owned()),
    ],
    Some(SessionIdentity::Owner) => vec![
      ("Sign-in method", "Password".to_owned()),
      ("Available sign-in methods", methods.to_owned()),
      ("Vault access", "Full vault".to_owned()),
      ("Session", "This browser session".to_owned()),
    ],
    Some(SessionIdentity::Member(member)) => vec![
      ("Sign-in method", member.provider.label().to_owned()),
      ("Available sign-in methods", methods.to_owned()),
      (
        "Vault access",
        "Your vault, public notes, and notes shared with you".to_owned(),
      ),
      ("Vault space", member.space_prefix()),
      ("Session", "This browser session".to_owned()),
    ],
  }
}

/// The account page behind the avatar menu's Profile/Settings items:
/// the site chrome around who is signed in (or that nobody is) and
/// what that sign-in reaches.
async fn account_page(state: &ProxyState, headers: &header::HeaderMap, kind: AccountKind) -> Response {
  let identity = state.sessions.identity_of(cookie_token(headers).as_deref());
  let signed_in = signed_in_state(headers, &state.sessions);
  let (title, heading, intro, rows) = match kind {
    AccountKind::Profile => (
      "Profile",
      "Profile",
      "Who is signed in on this browser, and what that sign-in can reach.",
      profile_rows(identity.as_ref()),
    ),
    AccountKind::Settings => (
      "Settings",
      "Settings",
      "The sign-in behind this browser session and the vault access it carries.",
      settings_rows(
        identity.as_ref(),
        &configured_methods(&login_view(state, false, false, EmailNotice::None)),
      ),
    ),
  };
  let is_signed_in = identity.is_some();
  let first_action = if is_signed_in {
    "Open your vault"
  } else {
    "Browse public notes"
  };
  let context = Cx::default();
  let cx = &context;
  let document = layout(
    cx,
    title,
    None,
    crate::pages::notes::ROUTE_NOTES_STYLESHEET,
    "account-page",
    view! {
        (crate::pages::layout::site_header_signed_in(cx, true, false, Some(signed_in)))
        <main class="account-main">
            <h1>(heading)</h1>
            <p class="account-intro">(intro)</p>
            <dl class="account-rows">
                for row in &rows {
                    <div class="account-row">
                        <dt>(row.0)</dt>
                        <dd>(row.1.as_str())</dd>
                    </div>
                }
            </dl>
            <div class="account-actions">
                <a class="account-action" href="/notes">(first_action)</a>
                if is_signed_in {
                    <a class="account-action account-action-secondary" href="/logout">"Sign out"</a>
                } else {
                    <a class="account-action account-action-secondary" href="/login">"Sign in"</a>
                }
            </div>
        </main>
        (crate::pages::layout::site_footer(cx, true, false))
    },
  );
  match document.single().await {
    Ok(page) => Html(page.render(cx)).into_response(),
    Err(error) => {
      eprintln!("account page rendering failed: {error}");
      StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
  }
}

async fn profile_page(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  headers: header::HeaderMap,
) -> Response {
  account_page(&state, &headers, AccountKind::Profile).await
}

async fn settings_page(
  axum::extract::State(state): axum::extract::State<ProxyState>,
  headers: header::HeaderMap,
) -> Response {
  account_page(&state, &headers, AccountKind::Settings).await
}

pub fn routes_with_sessions(gate: NotesGate, sessions: Sessions) -> Router {
  Router::new()
    .route("/login", get(login_page).post(login_submit))
    .route("/logout", get(logout).post(logout))
    .route("/auth/google", get(google_start))
    .route("/auth/google/callback", get(google_callback))
    .route("/auth/github", get(github_start))
    .route("/auth/github/callback", get(github_callback))
    .route("/auth/email", axum::routing::post(email_link_start))
    .route("/auth/email/callback", get(email_callback))
    .route("/notes", get(notes_page))
    // Public /vault is the same framed app: the real vault-search
    // page (vault::routes) exists only on the local router, which
    // has a vault service; without this route the proxy fallback
    // served the bare NoteDiscovery app with no site chrome.
    .route("/vault", get(notes_page))
    .route("/profile", get(profile_page))
    .route("/settings", get(settings_page))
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
      email_tokens: Arc::new(Mutex::new(HashMap::new())),
      oauth_states: Arc::new(Mutex::new(HashMap::new())),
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
      entries: vec![],
    };
    assert_eq!(index.resolve("rules/x.md").as_deref(), Some("private/rules/x.md"));
    assert_eq!(index.resolve("public/y.md").as_deref(), Some("public/y.md"));
    assert_eq!(index.resolve("nope.md"), None);
  }

  fn test_login_view(password: bool, google: bool, github: bool) -> LoginView {
    LoginView {
      failed: false,
      oauth_failed: false,
      email_notice: EmailNotice::None,
      password,
      google,
      github,
      email: false,
    }
  }

  #[test]
  fn login_markup_hides_everything_when_sign_in_is_not_set_up() {
    let markup = login_markup(&test_login_view(false, false, false));
    assert!(markup.contains("isn't set up on this site yet"));
    assert!(!markup.contains("<form"));
    assert!(!markup.contains("href=\"/auth/google\""));
  }

  #[test]
  fn login_markup_offers_password_and_oauth_per_configuration() {
    let password_only = login_markup(&test_login_view(true, false, false));
    assert!(password_only.contains("<form method=\"post\" action=\"/login\">"));
    assert!(!password_only.contains("href=\"/auth/google\""));
    let oauth_only = login_markup(&test_login_view(false, true, true));
    assert!(!oauth_only.contains("<form"));
    assert!(oauth_only.contains("href=\"/auth/google\""));
    assert!(
      oauth_only.contains("aria-label=\"Continue with Google\""),
      "{oauth_only}"
    );
    assert!(oauth_only.contains("href=\"/auth/github\""));
    let mut failed = test_login_view(false, true, false);
    failed.oauth_failed = true;
    assert!(login_markup(&failed).contains("didn't complete"));
  }

  #[test]
  fn login_markup_offers_email_link_and_says_what_happened() {
    let mut view = test_login_view(false, false, false);
    view.email = true;
    let markup = login_markup(&view);
    assert!(
      markup.contains("<form method=\"post\" action=\"/auth/email\">"),
      "{markup}"
    );
    assert!(markup.contains("type=\"email\""), "{markup}");
    assert!(markup.contains("Enter your email address"), "{markup}");
    assert!(markup.contains(">Continue<"), "{markup}");
    view.email_notice = EmailNotice::Sent;
    assert!(login_markup(&view).contains("Check your email for a sign-in link"));
    view.email_notice = EmailNotice::Failed;
    assert!(login_markup(&view).contains("couldn't be sent"));
    view.email_notice = EmailNotice::Invalid;
    assert!(login_markup(&view).contains("doesn't look right"));
    let mut methods_view = test_login_view(true, true, false);
    methods_view.email = true;
    assert_eq!(configured_methods(&methods_view), "Password, Google, Email link");
  }

  #[test]
  fn email_addresses_normalize_or_do_not() {
    assert_eq!(
      normalize_email("  Ada@Example.COM ").as_deref(),
      Some("ada@example.com")
    );
    assert_eq!(normalize_email("ada"), None);
    assert_eq!(normalize_email("ada@example"), None);
    assert_eq!(normalize_email("@example.com"), None);
    assert_eq!(normalize_email("ada@"), None);
    assert_eq!(normalize_email("ada lovelace@example.com"), None);
    assert_eq!(normalize_email("ada@@example.com"), None);
  }

  #[test]
  fn email_tokens_are_single_use() {
    let tokens: EmailTokens = Arc::new(Mutex::new(HashMap::new()));
    let token = email_token_store(&tokens, "ada@example.com").expect("store");
    assert_eq!(email_token_take(&tokens, "nope"), None);
    assert_eq!(email_token_take(&tokens, &token).as_deref(), Some("ada@example.com"));
    assert_eq!(email_token_take(&tokens, &token), None);
  }

  #[tokio::test]
  async fn vault_path_renders_the_site_shell_not_the_bare_app() {
    use tower::ServiceExt as _;

    let gate = NotesGate::new(
      Arc::new(Mutex::new(Some("/notes/app".to_owned()))),
      Arc::new(Mutex::new(None)),
      Arc::new(OAuthConfig {
        google: None,
        github: None,
        allowed_emails: Vec::new(),
        allowed_github_users: Vec::new(),
        base_url: None,
      }),
      Arc::new(EmailConfig {
        from: None,
        host: None,
        port: 0,
        username: None,
        password: None,
        starttls: false,
      }),
    );
    let app = routes_with_sessions(gate, Sessions::default());
    let request = axum::http::Request::builder()
      .uri("/vault")
      .body(axum::body::Body::empty())
      .expect("request");
    let response = app.oneshot(request).await.expect("response");
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
      .await
      .expect("body");
    let html = String::from_utf8(bytes.to_vec()).expect("html");
    assert!(html.contains("topbar"), "site header present: {html}");
    assert!(html.contains("notes-frame"), "framed app present: {html}");
    assert!(html.contains("/notes/app"), "app framed at /notes/app: {html}");
  }

  #[test]
  fn sign_in_message_carries_the_link_and_dot_stuffs() {
    let message = sign_in_message(
      "login@example.org",
      "ada@example.com",
      "https://sot.test/auth/email/callback?token=x",
    );
    assert!(message.contains("To: ada@example.com"), "{message}");
    assert!(message.contains("token=x"), "{message}");
    assert_eq!(dot_stuff("one\r\n.two\r\n"), "one\r\n..two\r\n");
  }

  #[tokio::test]
  async fn sign_in_email_speaks_smtp_to_a_plain_relay() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind relay");
    let port = listener.local_addr().expect("relay addr").port();
    let relay = tokio::spawn(async move {
      let (stream, _) = listener.accept().await.expect("accept");
      let mut conn = BufReader::new(stream);
      let mut seen: Vec<String> = Vec::new();
      let _ = conn.get_mut().write_all(b"220 relay.test ready\r\n").await;
      let _ = conn.get_mut().flush().await;
      let mut in_data = false;
      loop {
        let mut line = String::new();
        match conn.read_line(&mut line).await {
          Ok(0) | Err(_) => break,
          Ok(_) => {}
        }
        let trimmed = line.trim().to_owned();
        seen.push(trimmed.clone());
        let reply: Option<&[u8]> = if in_data {
          if trimmed == "." {
            in_data = false;
            Some(b"250 queued\r\n")
          } else {
            None
          }
        } else if trimmed.starts_with("EHLO") {
          Some(b"250 relay.test\r\n")
        } else if trimmed.starts_with("MAIL FROM") || trimmed.starts_with("RCPT TO") {
          Some(b"250 ok\r\n")
        } else if trimmed == "DATA" {
          in_data = true;
          Some(b"354 go ahead\r\n")
        } else if trimmed == "QUIT" {
          Some(b"221 bye\r\n")
        } else {
          Some(b"250 ok\r\n")
        };
        if let Some(reply) = reply {
          let _ = conn.get_mut().write_all(reply).await;
          let _ = conn.get_mut().flush().await;
        }
        if trimmed == "QUIT" {
          break;
        }
      }
      seen
    });
    let config = EmailConfig {
      from: Some(format!("{} <login@example.org>", configuration::APP_NAME)),
      host: Some("127.0.0.1".to_owned()),
      port,
      username: None,
      password: None,
      starttls: false,
    };
    send_sign_in_email(
      &config,
      "ada@example.com",
      "https://sot.test/auth/email/callback?token=abc",
    )
    .await
    .expect("send");
    let seen = relay.await.expect("relay task");
    assert!(seen.iter().any(|line| line.starts_with("EHLO")), "{seen:?}");
    assert!(
      seen.iter().any(|line| line == "MAIL FROM:<login@example.org>"),
      "{seen:?}"
    );
    assert!(seen.iter().any(|line| line == "RCPT TO:<ada@example.com>"), "{seen:?}");
    assert!(seen.iter().any(|line| line.contains("token=abc")), "{seen:?}");
    assert_eq!(seen.last().map(String::as_str), Some("QUIT"));
  }

  #[test]
  fn profile_rows_describe_owner_member_and_signed_out() {
    assert!(profile_rows(None).contains(&("Status", "Signed out".to_owned())));
    assert!(profile_rows(Some(&SessionIdentity::Owner)).contains(&("Account", "Site owner".to_owned())));
    let member = MemberIdentity::new(
      Provider::Google,
      "123".to_owned(),
      Some("Ada.Lovelace@Example.com".to_owned()),
      None,
      Some("Ada Lovelace".to_owned()),
    );
    let rows = profile_rows(Some(&SessionIdentity::Member(member)));
    assert!(rows.contains(&("Provider", "Google".to_owned())), "{rows:?}");
    assert!(rows.contains(&("Name", "Ada Lovelace".to_owned())), "{rows:?}");
    assert!(
      rows.contains(&("Email", "Ada.Lovelace@Example.com".to_owned())),
      "{rows:?}"
    );
    assert!(
      rows.contains(&("Vault space", "users/google/ada-lovelace/".to_owned())),
      "{rows:?}"
    );
  }

  #[test]
  fn settings_rows_name_the_current_sign_in_method() {
    assert_eq!(
      configured_methods(&test_login_view(true, true, false)),
      "Password, Google"
    );
    assert_eq!(
      configured_methods(&test_login_view(false, false, false)),
      "None configured"
    );
    let methods = configured_methods(&test_login_view(true, false, true));
    assert!(
      settings_rows(Some(&SessionIdentity::Owner), &methods).contains(&("Sign-in method", "Password".to_owned()))
    );
    let member = MemberIdentity::new(Provider::GitHub, "42".to_owned(), None, Some("AdaL".to_owned()), None);
    let rows = settings_rows(Some(&SessionIdentity::Member(member)), &methods);
    assert!(rows.contains(&("Sign-in method", "GitHub".to_owned())), "{rows:?}");
    assert!(
      rows.contains(&("Vault space", "users/github/adal/".to_owned())),
      "{rows:?}"
    );
    assert!(settings_rows(None, &methods).contains(&("Sign-in method", "Not signed in".to_owned())));
  }

  #[test]
  fn member_sessions_carry_their_identity() {
    let sessions = Sessions::default();
    let member = MemberIdentity::new(
      Provider::GitHub,
      "42".to_owned(),
      None,
      Some("Ada".to_owned()),
      Some("Ada Lovelace".to_owned()),
    );
    let token = sessions.issue(SessionIdentity::Member(member)).expect("issue");
    let identity = sessions.identity_of(Some(&token));
    assert!(matches!(identity, Some(SessionIdentity::Member(_))));
    assert!(sessions.valid(Some(&token)));
    sessions.revoke(Some(&token));
    assert!(!sessions.valid(Some(&token)));
  }

  #[test]
  fn member_namespaces_and_share_keys_follow_the_provider() {
    let google = MemberIdentity::new(
      Provider::Google,
      "123".to_owned(),
      Some("Ada.Lovelace@Example.com".to_owned()),
      None,
      None,
    );
    assert_eq!(google.namespace, "google/ada-lovelace");
    assert_eq!(google.space_prefix(), "users/google/ada-lovelace/");
    assert_eq!(google.share_keys(), vec!["ada.lovelace@example.com".to_owned()]);
    let github = MemberIdentity::new(Provider::GitHub, "42".to_owned(), None, Some("AdaL".to_owned()), None);
    assert_eq!(github.namespace, "github/adal");
    assert_eq!(github.share_keys(), vec!["adal".to_owned(), "github:adal".to_owned()]);
    assert_eq!(github.display_label().as_deref(), Some("AdaL"));
  }

  #[test]
  fn member_projection_prefers_own_then_public_then_shared() {
    let space = MemberSpace {
      prefix: "users/github/adal/".to_owned(),
      keys: vec!["adal".to_owned()],
    };
    let index = AnonIndex {
      files: HashMap::new(),
      entries: vec![
        VaultEntry {
          real: "internal/secret.md".into(),
          public: false,
          shared_with: vec![],
        },
        VaultEntry {
          real: "internal/shared.md".into(),
          public: false,
          shared_with: vec!["adal".into()],
        },
        VaultEntry {
          real: "private/rules/x.md".into(),
          public: true,
          shared_with: vec![],
        },
        VaultEntry {
          real: "users/github/adal/rules/x.md".into(),
          public: false,
          shared_with: vec![],
        },
        VaultEntry {
          real: "users/github/adal/todo.md".into(),
          public: false,
          shared_with: vec![],
        },
        VaultEntry {
          real: "users/github/bob/todo.md".into(),
          public: false,
          shared_with: vec![],
        },
      ],
    };
    let files = member_files(&index, &space);
    assert_eq!(
      files.get("rules/x.md").map(String::as_str),
      Some("users/github/adal/rules/x.md")
    );
    assert_eq!(
      files.get("todo.md").map(String::as_str),
      Some("users/github/adal/todo.md")
    );
    assert_eq!(files.get("shared.md").map(String::as_str), Some("internal/shared.md"));
    assert_eq!(member_resolve(&files, "secret.md"), None);
    assert_eq!(
      member_resolve(&files, "public/todo.md").as_deref(),
      Some("users/github/adal/todo.md")
    );
  }

  #[test]
  fn member_write_targets_stay_in_the_namespace() {
    let space = MemberSpace {
      prefix: "users/github/adal/".to_owned(),
      keys: vec![],
    };
    assert_eq!(
      space.write_target("todo.md").as_deref(),
      Some("users/github/adal/todo.md")
    );
    assert_eq!(
      space.write_target("/rules/x.md").as_deref(),
      Some("users/github/adal/rules/x.md")
    );
    assert_eq!(
      space.write_target("users/github/adal/x.md").as_deref(),
      Some("users/github/adal/x.md")
    );
    assert_eq!(space.write_target("users/github/bob/x.md"), None);
    assert_eq!(space.write_target("../escape.md"), None);
    assert_eq!(space.write_target("a/../../escape.md"), None);
    assert_eq!(space.write_target(""), None);
  }

  #[test]
  fn shared_with_frontmatter_normalizes_keys() {
    let body: JsonValue = serde_json::json!({"frontmatter": {"shared_with": ["Ada@Example.COM", " gh:Bob ", ""]}});
    assert_eq!(
      shared_with_frontmatter(&body),
      vec!["ada@example.com".to_owned(), "gh:bob".to_owned()]
    );
    let single: JsonValue = serde_json::json!({"frontmatter": {"shared_with": "Ada@Example.com"}});
    assert_eq!(shared_with_frontmatter(&single), vec!["ada@example.com".to_owned()]);
    let missing: JsonValue = serde_json::json!({"frontmatter": {}});
    assert_eq!(shared_with_frontmatter(&missing), Vec::<String>::new());
  }

  #[test]
  fn oauth_authorize_urls_carry_state_and_redirect() {
    let google = oauth_authorize_url(
      Provider::Google,
      "cid",
      "https://sot.craole.cc/auth/google/callback",
      "st ate",
    );
    assert!(
      google.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"),
      "{google}"
    );
    assert!(google.contains("state=st%20ate"), "{google}");
    assert!(
      google.contains("redirect_uri=https%3A%2F%2Fsot.craole.cc%2Fauth%2Fgoogle%2Fcallback"),
      "{google}"
    );
    let github = oauth_authorize_url(
      Provider::GitHub,
      "cid",
      "https://sot.craole.cc/auth/github/callback",
      "xyz",
    );
    assert!(
      github.starts_with("https://github.com/login/oauth/authorize?"),
      "{github}"
    );
    assert!(github.contains("scope=read%3Auser%20user%3Aemail"), "{github}");
  }

  #[test]
  fn oauth_redirect_uri_prefers_the_configured_base() {
    let mut headers = header::HeaderMap::new();
    headers.insert(header::HOST, header::HeaderValue::from_static("example.com"));
    assert_eq!(
      oauth_redirect_uri(&headers, Provider::Google, Some("https://sot.craole.cc/")).as_deref(),
      Some("https://sot.craole.cc/auth/google/callback")
    );
    assert_eq!(
      oauth_redirect_uri(&headers, Provider::GitHub, None).as_deref(),
      Some("https://example.com/auth/github/callback")
    );
    let mut local = header::HeaderMap::new();
    local.insert(header::HOST, header::HeaderValue::from_static("localhost:4261"));
    assert_eq!(
      oauth_redirect_uri(&local, Provider::Google, None).as_deref(),
      Some("http://localhost:4261/auth/google/callback")
    );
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
