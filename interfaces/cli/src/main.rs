use engine::Report;

#[tokio::main]
async fn main() -> Report<()> {
  cli::main().await
}
