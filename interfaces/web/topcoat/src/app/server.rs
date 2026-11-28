use crate::{
  app::routes::router,
  error::{Error, Result},
};
use std::{
  env::{VarError, var},
  net::Ipv4Addr,
};
use tokio::net::TcpListener;

pub(crate) async fn run() -> Result<()> {
  let port = match var("PORT") {
    Ok(value) => value
      .parse()
      .map_err(|source| Error::InvalidPort { source })?,
    Err(VarError::NotPresent) => 4261,
    Err(source) => return Err(Error::InvalidPortEncoding { source }),
  };
  let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
    .await
    .map_err(|source| Error::Bind { port, source })?;
  println!("Source of Truth listening on http://127.0.0.1:{port}");
  axum::serve(listener, router())
    .await
    .map_err(|source| Error::Serve { source })?;
  Ok(())
}
