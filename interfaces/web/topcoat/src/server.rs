use crate::__internal::prelude::*;

/// The current notes URL, shared with the process that manages `NoteDiscovery`.
pub type NotesUrl = Arc<Mutex<Option<String>>>;

async fn current_notes_url(State(notes): State<NotesUrl>, mut request: Request, next: Next) -> Response {
  let url = notes.lock().ok().and_then(|value| value.clone());
  request.extensions_mut().insert(url);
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
  let tokens = configuration::tokens_path(config).map(api::tokens::TokenStore::at);
  Router::new()
    .route("/", get(home::local_view))
    .route("/docs", get(home::local_docs))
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
    .layer(Extension(Principal::owner()))
    // §3.4 JSON surface: same store; the principal arrives per request
    // from the bearer middleware (§4.1), defaulting to the owner.
    .merge(api::http::router(store, Principal::owner(), tokens))
}

pub fn router(notes_url: Option<String>) -> Router {
  dynamic_router(Arc::new(Mutex::new(notes_url)))
}

fn dynamic_router(notes_url: NotesUrl) -> Router {
  Router::new()
    .merge(home::routes())
    .merge(notes::routes())
    .merge(shared::routes())
    .layer(from_fn_with_state(notes_url, current_notes_url))
}

/// Serve the public site with notes read from the committed public projection.
///
/// # Errors
/// Returns an error when the listener fails.
pub async fn serve_projected(listener: TcpListener, root: PathBuf, config: Option<PathBuf>) -> Result<()> {
  let router = Router::new()
    .merge(home::routes())
    .merge(crate::public_notes::routes(root, config))
    .merge(shared::routes())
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
