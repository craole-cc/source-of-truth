//! TCP port probe for the serve lifecycle helpers.

#[path = "port_check/run.rs"]
mod run;

mod __internal {
  pub mod prelude {
    pub use {
      miette::{
        IntoDiagnostic,
        Result,
        miette,
      },
      std::{
        env::args,
        net::{
          SocketAddr,
          TcpStream,
        },
        time::Duration,
      },
    };
  }
}

fn main() -> miette::Result<()> {
  run::execute()
}
