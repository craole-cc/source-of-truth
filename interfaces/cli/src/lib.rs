use {
  miette::miette,
  sot_controller::prelude::{
    Report,
    controller_app_open,
    controller_app_open_headless,
    controller_app_open_with_browser,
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
  Open {
    restart: bool,
    browser: bool,
    headless: bool,
  },
  Help,
}

fn parse() -> Report<Command> {
  let mut arguments = args().skip(1);
  match arguments.next().as_deref() {
    Some("--stop") => Ok(Command::Stop),
    Some("--open") => {
      let mut restart = false;
      let mut browser = false;
      let mut headless = false;
      for argument in arguments {
        match argument.as_str() {
          "--restart" if !restart => restart = true,
          "--browser" if !browser => browser = true,
          "--headless" if !headless => headless = true,
          _ => return Err(miette!("usage: --open [--restart] [--browser | --headless]")),
        }
      }
      if browser && headless {
        return Err(miette!("--browser and --headless cannot be combined"));
      }
      Ok(Command::Open {
        restart,
        browser,
        headless,
      })
    }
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
      println!("Usage: cargo run -- [--open [--restart] [--browser | --headless] | --restart | --stop | --help]");
    }
    Command::Stop => {
      controller_app_stop().await?;
      println!("Stopped Source of Truth");
    }
    Command::Run => controller_app_run().await?,
    Command::Restart => controller_app_restart().await?,
    Command::Open {
      restart,
      browser,
      headless,
    } => {
      if browser {
        controller_app_open_with_browser(restart).await?;
      } else if headless {
        controller_app_open_headless(restart).await?;
      } else {
        controller_app_open(restart).await?;
      }
    }
  }
  Ok(())
}
