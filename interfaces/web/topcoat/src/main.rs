use sot_web_topcoat::_prelude::*;

#[tokio::main]
async fn main() -> Report<()> {
  sot_web_topcoat::server::serve().await?;
  Ok(())
}
