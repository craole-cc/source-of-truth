//! TCP fixture used by the watcher regression suite.

#[path = "watch_test_fixture/run.rs"]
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
          TcpListener,
          TcpStream,
        },
      },
    };
  }
}

fn main() -> miette::Result<()> {
  run::execute()
}
