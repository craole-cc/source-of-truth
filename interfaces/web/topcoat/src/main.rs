use web_topcoat::_prelude::*;

#[tokio::main]
async fn main() -> Report<()> {
  web_topcoat::server::serve().await?;
  Ok(())
}
