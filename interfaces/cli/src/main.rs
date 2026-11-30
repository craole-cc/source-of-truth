use sot_controller::Report;

#[tokio::main]
async fn main() -> Report<()> {
  sot_cli::main().await
}
