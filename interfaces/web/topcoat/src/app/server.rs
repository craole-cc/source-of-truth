use std::{env, net::Ipv4Addr};

use crate::error::{Error, Result};

pub(crate) async fn run() -> Result<()> {
  let port = match env::var("PORT") {
    Ok(value) => value.parse().map_err(|source| Error::InvalidPort { source })?,
    Err(env::VarError::NotPresent) => 4261,
    Err(source) => return Err(Error::InvalidPortEncoding { source }),
  };
  let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))
    .await
    .map_err(|source| Error::Bind { port, source })?;
  println!("Source of Truth listening on http://127.0.0.1:{port}");
  axum::serve(listener, super::routes::router())
    .await
    .map_err(|source| Error::Serve { source })?;
  Ok(())
}
