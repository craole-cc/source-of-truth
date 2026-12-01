//! Read the workspace toolchain and emit shell defaults.
use sot_configuration::{
  __internal::prelude::*,
  toolchain::Toolchain,
};

fn run() -> Result<()> {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .ok_or(Error::MissingWorkspaceMetadata("workspace root"))?;
  let toolchain = Toolchain::load(root)?;
  match args().nth(1).as_deref() {
    Some("describe") => println!("{}", toolchain.describe()?),
    Some("env") => {
      let vault = root.join(DEFAULT_VAULT_ROOT);
      let vault = vault
        .to_str()
        .ok_or(Error::MissingWorkspaceMetadata("Unicode vault path"))?;
      let quoted = vault.replace('\'', "'\\''");
      println!("if [ \"${{SOT_VAULT_ROOT+set}}\" != set ]; then export SOT_VAULT_ROOT='{quoted}'; fi");
    }
    Some("check") => {
      toolchain.check()?;
      println!("Rust toolchain matches {}", toolchain.channel());
    }
    _ => return Err(Error::Toolchain("usage: toolchain {describe|env|check}".into())),
  }
  Ok(())
}

fn run_report() -> Report<()> {
  run().map_err(miette::Report::new)
}

fn main() {
  if let Err(report) = run_report() {
    error!(report = ?report, "workspace toolchain failed");
    exit(1);
  }
}
