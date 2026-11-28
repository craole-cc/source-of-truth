use std::{env, error::Error, net::Ipv4Addr};

pub(crate) async fn run() -> Result<(), Box<dyn Error>> {
  let port: u16 = env::var("PORT").unwrap_or_else(|_| "4261".into()).parse()?;
  let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
  println!("Source of Truth listening on http://127.0.0.1:{port}");
  axum::serve(listener, crate::routes::router()).await?;
  Ok(())
}
