//! Emit the public projection's file list at a pinned revision (§2.3).
//!
//! Reads NUL-separated repository-relative paths to stdout so shell
//! callers can hand them to `git` without word-splitting hazards.

use {
  clap::Parser,
  content::projection,
  std::{
    io::{
      self,
      Write,
    },
    path::PathBuf,
  },
};

#[derive(Debug, Parser)]
#[command(about = "List the flag-selected public projection files at a pinned revision")]
struct Args {
  /// Git repository work tree that contains the vault.
  #[arg(long)]
  repository: PathBuf,
  /// Full commit object ID to select against.
  #[arg(long)]
  revision: String,
  /// Repository-relative path of the vault; empty when the vault is the repository root.
  #[arg(long, default_value = "")]
  vault_prefix: String,
  /// Git executable to invoke.
  #[arg(long, default_value = "git")]
  git: PathBuf,
}

fn run() -> Result<(), projection::Error> {
  let args = Args::parse();
  let paths = projection::public_paths(&args.git, &args.repository, &args.revision, &args.vault_prefix)?;
  let mut stdout = io::stdout().lock();
  for path in paths {
    stdout
      .write_all(path.as_bytes())
      .and_then(|()| stdout.write_all(b"\0"))
      .map_err(|source| projection::Error::Git(source.to_string()))?;
  }
  stdout
    .flush()
    .map_err(|source| projection::Error::Git(source.to_string()))?;
  Ok(())
}

fn main() -> miette::Result<()> {
  run().map_err(miette::Report::new)
}
