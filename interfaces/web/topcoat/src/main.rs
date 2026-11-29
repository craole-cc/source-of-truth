use sot_web_topcoat::_prelude::*;

#[tokio::main]
async fn main() -> Report<()> {
  serve().await?;
  Ok(())
}
