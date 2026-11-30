use {
  miette::miette,
  sot_controller::prelude::{
    controller_app_restart,
    controller_app_run,
    controller_app_stop,
  },
  std::env::args,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
  Run,
  Stop,
  Restart,
  Help,
}

fn parse() -> miette::Result<Command> {
  match args().nth(1).as_deref() {
    Some("--stop") => Ok(Command::Stop),
    Some("--restart") => Ok(Command::Restart),
    Some("--help" | "-h") => Ok(Command::Help),
    Some(other) => Err(miette!("unknown option: {other}")),
    None => Ok(Command::Run),
  }
}

/// Parse and execute the unified application's command-line arguments.
///
/// # Errors
///
/// Returns an error for an unknown argument or a failed lifecycle operation.
pub async fn main() -> miette::Result<()> {
  match parse()? {
    Command::Help => {
      println!("Usage: cargo run -- [--restart | --stop | --help]");
    }
    Command::Stop => {
      controller_app_stop().await?;
      println!("Stopped Source of Truth");
    }
    Command::Run => controller_app_run().await?,
    Command::Restart => controller_app_restart().await?,
  }
  Ok(())
}
