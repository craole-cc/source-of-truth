use {
  miette::miette,
  sot_controller::prelude::{
    Report,
    controller_app_open,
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
  Open { restart: bool },
  Help,
}

fn parse() -> Report<Command> {
  let mut arguments = args().skip(1);
  match arguments.next().as_deref() {
    Some("--stop") => Ok(Command::Stop),
    Some("--open") => match (arguments.next().as_deref(), arguments.next()) {
      (None, _) => Ok(Command::Open { restart: false }),
      (Some("--restart"), None) => Ok(Command::Open { restart: true }),
      _ => Err(miette!("usage: --open [--restart]")),
    },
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
pub async fn main() -> Report<()> {
  match parse()? {
    Command::Help => {
      println!("Usage: cargo run -- [--open [--restart] | --restart | --stop | --help]");
    }
    Command::Stop => {
      controller_app_stop().await?;
      println!("Stopped Source of Truth");
    }
    Command::Run => controller_app_run().await?,
    Command::Restart => controller_app_restart().await?,
    Command::Open { restart } => controller_app_open(restart).await?,
  }
  Ok(())
}
