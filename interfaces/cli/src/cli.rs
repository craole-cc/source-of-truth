use {
  miette::miette,
  std::env::args,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
  Stop,
  Restart,
  Run,
  Help,
}
pub(crate) fn parse() -> miette::Result<Command> {
  match args().nth(1).as_deref() {
    Some("--stop") => Ok(Command::Stop),
    Some("--restart") => Ok(Command::Restart),
    Some("--help") => Ok(Command::Help),
    Some(other) => Err(miette!("unknown option: {other}")),
    None => Ok(Command::Run),
  }
}
