use crate::__internal::prelude::*;

/// The current notes URL, shared with the process that manages `NoteDiscovery`.
pub type NotesUrl = Arc<Mutex<Option<String>>>;

/// One OAuth provider's client credentials (Google or GitHub sign-in).
#[derive(Debug)]
pub struct OAuthProvider {
  pub client_id: String,
  pub client_secret: String,
}

/// OAuth sign-in configuration for the public site.
///
/// Read from the environment by the engine. A provider without
/// credentials is not offered on the login page. The allowlists,
/// when non-empty, restrict which provider accounts may sign in
/// (Google by email, GitHub by login); empty lets any account the
/// provider authenticates in, scoped to its own vault namespace by
/// the notes proxy.
#[derive(Debug)]
pub struct OAuthConfig {
  pub google: Option<OAuthProvider>,
  pub github: Option<OAuthProvider>,
  pub allowed_emails: Vec<String>,
  pub allowed_github_users: Vec<String>,
  /// Public base URL for OAuth redirects (`https://sot.craole.cc`);
  /// derived from the request host when unset.
  pub base_url: Option<String>,
}

/// Passwordless email sign-in configuration: the sender identity
/// and the SMTP relay sign-in links are delivered through.
///
/// Read from the environment by the engine. Email sign-in is
/// offered only when both `from` and `host` are set; `starttls`
/// upgrades the connection before authenticating when the relay
/// advertises it (the usual submission port is 587).
pub struct EmailConfig {
  pub from: Option<String>,
  pub host: Option<String>,
  pub port: u16,
  pub username: Option<String>,
  pub password: Option<String>,
  pub starttls: bool,
}

impl EmailConfig {
  /// Whether the login page offers email sign-in links.
  #[must_use]
  pub const fn enabled(&self) -> bool {
    self.from.is_some() && self.host.is_some()
  }
}

impl std::fmt::Debug for EmailConfig {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter
      .debug_struct("EmailConfig")
      .field("from", &self.from)
      .field("host", &self.host)
      .field("port", &self.port)
      .field("username", &self.username)
      .field("password", &self.password.as_ref().map(|_| "<redacted>"))
      .field("starttls", &self.starttls)
      .finish()
  }
}

/// Shared state for the public notes proxy.
///
/// The loopback `NoteDiscovery` upstream (whole vault), the
/// owner-login password it gates on (None or empty disables
/// password login; anonymous traffic stays read-only), the OAuth
/// configuration for member sign-in, and the email configuration
/// for passwordless sign-in links.
pub struct NotesGate {
  pub(crate) upstream: NotesUrl,
  pub(crate) password: Arc<Mutex<Option<String>>>,
  pub(crate) oauth: Arc<OAuthConfig>,
  pub(crate) mail: Arc<EmailConfig>,
}

impl Clone for NotesGate {
  fn clone(&self) -> Self {
    Self {
      upstream: self.upstream.clone(),
      password: self.password.clone(),
      oauth: self.oauth.clone(),
      mail: self.mail.clone(),
    }
  }
}

impl NotesGate {
  #[must_use]
  pub const fn new(
    upstream: NotesUrl,
    password: Arc<Mutex<Option<String>>>,
    oauth: Arc<OAuthConfig>,
    mail: Arc<EmailConfig>,
  ) -> Self {
    Self {
      upstream,
      password,
      oauth,
      mail,
    }
  }
}

/// Insert the public sign-in state for the site header, from the same
/// session store the notes proxy gates on.
async fn signed_in_extension(
  State(sessions): State<crate::notes_proxy::Sessions>,
  mut request: Request,
  next: Next,
) -> Response {
  let signed_in = crate::notes_proxy::signed_in_state(request.headers(), &sessions);
  request
    .extensions_mut()
    .insert(crate::pages::layout::SignedIn(Some(signed_in)));
  next.run(request).await
}

async fn current_notes_url(State(notes): State<NotesUrl>, mut request: Request, next: Next) -> Response {
  let url = notes.lock().ok().and_then(|value| value.clone());
  request.extensions_mut().insert(url);
  next.run(request).await
}

/// Per-request principal resolution for the local router (§5.2).
struct PrincipalResolver {
  tokens: Option<api::tokens::TokenStore>,
  sessions: Option<api::sessions::SessionStore>,
}

impl Clone for PrincipalResolver {
  fn clone(&self) -> Self {
    Self {
      tokens: self.tokens.clone(),
      sessions: self.sessions.clone(),
    }
  }
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
  headers.get_all(header::COOKIE).iter().find_map(|value| {
    value.to_str().ok().and_then(|value| {
      value.split(';').find_map(|cookie| {
        cookie
          .trim()
          .split_once('=')
          .and_then(|(key, value)| (key == name && !value.is_empty()).then(|| value.to_owned()))
      })
    })
  })
}

/// Resolve who is calling: a verified bearer token (§4.1), the
/// owner's loopback browser session, or a collaborator session
/// cookie (§5.2). An unresolvable collaborator cookie is anonymous,
/// never the owner — fail closed. With no credential at all the
/// owner default applies, as before: the page gate has already
/// turned cookieless browser requests away.
async fn resolve_request_principal(
  State(resolver): State<PrincipalResolver>,
  mut request: Request,
  next: Next,
) -> Response {
  let headers = request.headers();
  let principal = if let Some(authorization) = headers.get(header::AUTHORIZATION) {
    let opaque = authorization
      .to_str()
      .ok()
      .and_then(|value| value.strip_prefix("Bearer "))
      .unwrap_or_default();
    // The §3.4 API layer verifies bearer credentials itself and
    // fails closed with 401; resolving here too gives page handlers
    // the token role. Without a token store there is nothing to
    // verify against, so the owner placeholder stands (the API
    // layer still 401s, and the page gate keeps bearer requests off
    // the pages).
    resolver.tokens.as_ref().map_or_else(Principal::owner, |store| {
      store.verify(opaque).unwrap_or_else(Principal::anonymous)
    })
  } else if cookie_value(headers, configuration::SESSION_COOKIE).is_some() {
    Principal::owner()
  } else if let Some(value) = cookie_value(headers, configuration::COLLABORATOR_SESSION_COOKIE) {
    resolver
      .sessions
      .as_ref()
      .and_then(|store| store.resolve(&value))
      .map_or_else(Principal::anonymous, |record| {
        Principal::session_for_invite(record.id, record.invite_id, record.role)
      })
  } else {
    Principal::owner()
  };
  request.extensions_mut().insert(principal);
  next.run(request).await
}

/// Builds the router for the authenticated, local-only browser session.
///
/// This router is separate from [`router`], so the public server never exposes
/// vault routes or receives a vault service.
pub(crate) fn local_router(
  notes_url: NotesUrl,
  vault: Arc<dyn VaultSearch>,
  store: Guarded<dyn Store>,
  config: Option<&Path>,
) -> Router {
  // §4.1: tokens live beside the configuration file the server was
  // started with; no config location means no store, and a presented
  // bearer credential then fails closed with 401.
  // §4.1 tokens and §5.2 collaborator sessions live beside the
  // configuration file the server was started with; no config
  // location means no store, and a presented credential then fails
  // closed (401 in the API layer, anonymous in the pages).
  let tokens = configuration::tokens_path(config).map(api::tokens::TokenStore::at);
  let resolver = PrincipalResolver {
    tokens: tokens.clone(),
    sessions: configuration::sessions_path(config).map(api::sessions::SessionStore::at),
  };
  Router::new()
    .route("/", get(home::local_view))
    .route("/docs", get(home::local_docs))
    .route("/create-your-vault", get(home::local_create_your_vault))
    .route("/presentation", get(home::presentation))
    .route("/presentation.pdf", get(home::presentation_pdf))
    .route(home::ROUTE_HOME_STYLESHEET, get(home::home_stylesheet))
    .route(home::ROUTE_HOME_NAV_SCRIPT, get(home::home_nav_script))
    .merge(home::font_routes())
    .merge(notes::routes())
    .merge(shared::routes())
    .merge(vault::routes())
    .layer(from_fn_with_state(notes_url, current_notes_url))
    .layer(Extension(vault))
    .layer(Extension(store.clone()))
    .layer(from_fn_with_state(resolver.clone(), resolve_request_principal))
    // §3.4 JSON surface: same store, same per-request principal
    // resolution (the API layer still verifies bearer credentials
    // itself and fails closed with 401).
    .merge(
      api::http::router(store, Principal::owner(), tokens)
        .layer(from_fn_with_state(resolver, resolve_request_principal)),
    )
}

pub fn router(notes_url: Option<String>) -> Router {
  dynamic_router(Arc::new(Mutex::new(notes_url)))
}

fn dynamic_router(notes_url: NotesUrl) -> Router {
  Router::new()
    .route("/vault", get(notes::view))
    .merge(home::routes())
    .merge(notes::routes())
    .merge(shared::routes())
    .layer(from_fn_with_state(notes_url, current_notes_url))
}

/// Serve the public site. Notes are the proxied `NoteDiscovery` vault:
/// anonymous visitors get the read-only public projection, sessions
/// established through `/login` get the full vault (see `notes_proxy`).
///
/// # Errors
/// Returns an error when the listener fails.
pub async fn serve_projected(listener: TcpListener, gate: NotesGate) -> Result<()> {
  let sessions = crate::notes_proxy::Sessions::default();
  let router = Router::new()
    .merge(home::routes())
    .merge(crate::notes_proxy::routes_with_sessions(gate, sessions.clone()))
    .merge(shared::routes())
    .layer(from_fn_with_state(sessions, signed_in_extension))
    .layer(from_fn_with_state(
      Arc::new(Mutex::new(Some("/notes".to_owned()))),
      current_notes_url,
    ));
  axum::serve(listener, router)
    .await
    .map_err(|source| Error::Serve { source })?;
  Ok(())
}

/// Starts the web server on the configured port.
///
/// # Errors
///
/// Returns an error if the server port is invalid or unavailable, or if serving fails.
pub async fn serve() -> Result<()> {
  let port = server_port()?;
  let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
    .await
    .map_err(|source| Error::Bind { port, source })?;
  let notes_url = configuration::env("NOTES_URL").ok().filter(|url| !url.is_empty());
  serve_on(listener, notes_url).await
}

/// Starts the web server on the provided listener.
///
/// # Errors
///
/// Returns an error if the listener address cannot be read or if serving fails.
pub async fn serve_on(listener: TcpListener, notes_url: Option<String>) -> Result<()> {
  serve_on_dynamic(listener, Arc::new(Mutex::new(notes_url))).await
}

/// Starts the public web server with a dynamically updated notes URL.
///
/// # Errors
/// Returns an error if the listener address cannot be read or serving fails.
pub async fn serve_on_dynamic(listener: TcpListener, notes_url: NotesUrl) -> Result<()> {
  println!(
    "Public {} (Notes): http://{}/",
    configuration::APP_NAME,
    listener.local_addr().map_err(|source| Error::Serve { source })?
  );
  axum::serve(listener, dynamic_router(notes_url))
    .await
    .map_err(|source| Error::Serve { source })?;
  Ok(())
}

export_module!(server);
