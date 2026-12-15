use sot_engine::Report;

#[tokio::main]
async fn main() -> Report<()> {
  sot_cli::main().await
}
