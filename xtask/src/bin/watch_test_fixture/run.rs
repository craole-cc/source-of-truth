use crate::__internal::prelude::*;

pub fn execute() -> Result<()> {
  let mut arguments = args().skip(1);
  let mode = arguments.next().ok_or_else(|| miette!("missing fixture mode"))?;
  let port: u16 = arguments
    .next()
    .ok_or_else(|| miette!("missing port"))?
    .parse()
    .into_diagnostic()?;
  if arguments.next().is_some() {
    return Err(miette!("unexpected fixture argument"));
  }
  match mode.as_str() {
    "serve" => {
      let listener = TcpListener::bind(("127.0.0.1", port)).into_diagnostic()?;
      for connection in listener.incoming() {
        drop(connection.into_diagnostic()?);
      }
      Ok(())
    }
    "check" => {
      TcpStream::connect(("127.0.0.1", port)).into_diagnostic()?;
      Ok(())
    }
    _ => Err(miette!("unknown fixture mode")),
  }
}
