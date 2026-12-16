//! Read the workspace toolchain and emit shell defaults.
use configuration::{
  __internal::prelude::*,
  toolchain::Toolchain,
  vault::select_vault_with_config,
};

fn run() -> Result<()> {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .ok_or(Error::MissingWorkspaceMetadata("workspace root"))?;
  let toolchain = Toolchain::load(root)?;
  match args().nth(1).as_deref() {
    Some("describe") => println!("{}", toolchain.describe()?),
    Some("env") => println!("# Vault selection is resolved at runtime; no environment defaults to export."),
    Some("vault-root") => {
      let root = args().nth(2).map_or_else(|| root.to_path_buf(), PathBuf::from);
      let config = args().nth(3).map(PathBuf::from);
      let choice = select_vault_with_config(&root, config.as_deref())?;
      println!("{}", choice.path.display());
    }
    Some("backup-dirs") => {
      println!("{}", BACKUP_DIR_NAME);
      println!("{}", LEGACY_BACKUP_DIR_NAME);
    }
    Some("check") => {
      toolchain.check()?;
      println!("Rust toolchain matches {}", toolchain.channel());
    }
    _ => {
      return Err(Error::InvalidToolchainCommand);
    }
  }
  Ok(())
}

fn run_report() -> Report<()> {
  run().map_err(miette::Report::new)
}

fn main() {
  if let Err(report) = run_report() {
    eprintln!("{report:?}");
    exit(1);
  }
}
