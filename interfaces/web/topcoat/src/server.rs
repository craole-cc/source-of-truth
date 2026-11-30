use crate::__internal::prelude::*;

pub fn router(notes_url: Option<String>) -> Router {
  Router::new()
    .merge(home::routes())
    .merge(notes::routes())
    .merge(shared::routes())
    .layer(Extension(notes_url))
}

/// Starts the Source of Truth web server on the configured port.
///
/// # Errors
///
/// Returns an error if the server port is invalid or unavailable, or if serving fails.
pub async fn serve() -> Result<()> {
  let port = server_port()?;
  let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
    .await
    .map_err(|source| Error::Bind { port, source })?;
  let notes_url = var("SOT_NOTES_URL").ok().filter(|url| !url.is_empty());
  serve_on(listener, notes_url).await
}

/// Starts the Source of Truth web server on the provided listener.
///
/// # Errors
///
/// Returns an error if the listener address cannot be read or if serving fails.
pub async fn serve_on(listener: TcpListener, notes_url: Option<String>) -> Result<()> {
  println!(
    "Source of Truth listening on http://{}",
    listener.local_addr().map_err(|source| Error::Serve { source })?
  );
  axum::serve(listener, router(notes_url))
    .await
    .map_err(|source| Error::Serve { source })?;
  Ok(())
}

export_module!(server);
