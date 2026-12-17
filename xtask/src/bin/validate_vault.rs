//! Validate the selected vault's entry contracts.
use std::{
  env,
  path::PathBuf,
  process::ExitCode,
};

/// The checkout root, overridable with `PRJ_ROOT` like the shell validator.
fn project_root() -> PathBuf {
  env::var_os("PRJ_ROOT").map_or_else(
    || {
      PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask has a workspace parent")
        .to_path_buf()
    },
    PathBuf::from,
  )
}

fn usage() -> ExitCode {
  eprintln!("usage: validate-vault [--config FILE | --vault-root PATH]");
  ExitCode::from(2)
}

fn main() -> ExitCode {
  let args: Vec<String> = env::args().skip(1).collect();
  let (explicit, config) = match args.as_slice() {
    [] => (None, None),
    [flag, value] if flag == "--config" => (None, Some(PathBuf::from(value))),
    [flag, value] if flag == "--vault-root" => (Some(PathBuf::from(value)), None),
    _ => return usage(),
  };

  let root = match content::validate::select_vault_root(&project_root(), explicit.as_deref(), config.as_deref()) {
    Ok(root) => root,
    Err(error) => {
      eprintln!("{error}");
      return ExitCode::FAILURE;
    }
  };

  let helpers = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../build");
  let report = match content::validate::validate(&root, &helpers) {
    Ok(report) => report,
    Err(error) => {
      eprintln!("{error}");
      return ExitCode::FAILURE;
    }
  };

  print!("{}", report.render());
  if report.passed() {
    ExitCode::SUCCESS
  } else {
    ExitCode::FAILURE
  }
}
