#[tokio::main]
async fn main() -> miette::Result<()> {
  sot_cli::main().await
}
