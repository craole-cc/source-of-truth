use crate::__internal::prelude::*;

/// Probe 127.0.0.1 on one port with a one-second deadline.
///
/// Exit status matches the retired inline probe in `build/serve.sh`: 0 when
/// something accepts a connection (the port is busy), 1 when it is free or
/// unreachable.
pub fn execute() -> Result<()> {
  let Some(port) = args().nth(1) else {
    return Err(miette!("usage: port-check <port>"));
  };
  let port: u16 = port.parse().into_diagnostic()?;
  let address = SocketAddr::from(([127, 0, 0, 1], port));
  match TcpStream::connect_timeout(&address, Duration::from_secs(1)) {
    Ok(_) => Ok(()),
    Err(_) => std::process::exit(1),
  }
}
