use crate::prelude::*;

pub async fn serve() -> Result<()> {
  let port = configuration::server_port().map_err(|source| Error::InvalidPort { source })?;
  let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
    .await
    .map_err(|source| Error::Bind { port, source })?;
  println!("Source of Truth listening on http://127.0.0.1:{port}");
  axum::serve(listener, router())
    .await
    .map_err(|source| Error::Serve { source })?;
  Ok(())
}
