use sot_web_topcoat::serve;

#[tokio::main]
async fn main() -> miette::Result<()> {
  serve().await?;
  Ok(())
}
