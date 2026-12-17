//! Emit the public projection's file list at a pinned revision (§2.3).
//!
//! With `--output` the projection is materialized under
//! `output/public/`; with `--pathlist` a NUL-delimited stream of
//! `repository-path\0staged-path\0` pairs is written so orchestrators can
//! hand repository paths to `git` and staged paths to the verifier
//! without word-splitting hazards.

use {
  clap::Parser,
  content::projection,
  std::{
    fs,
    io::{
      self,
      Write,
    },
    path::PathBuf,
  },
};

#[derive(Debug, Parser)]
#[command(about = "Select the flag-based public projection at a pinned revision")]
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
  /// Directory that receives the staged `public/` tree.
  #[arg(long)]
  output: Option<PathBuf>,
  /// Write `repository-path\0staged-path\0` pairs to this file.
  #[arg(long)]
  pathlist: Option<PathBuf>,
  /// Public area directory name inside the vault (required with --output or --pathlist).
  #[arg(long)]
  public_area: Option<String>,
  /// Git executable to invoke.
  #[arg(long, default_value = "git")]
  git: PathBuf,
}

fn run() -> Result<(), projection::Error> {
  let args = Args::parse();
  if args.output.is_some() || args.pathlist.is_some() {
    if args.public_area.is_none() {
      return Err(projection::Error::VaultPrefix);
    }
  } else if args.public_area.is_some() {
    return Err(projection::Error::VaultPrefix);
  }
  let area = args.public_area.as_deref().unwrap_or_default();
  let staged = match &args.output {
    Some(output) => projection::materialize(
      &args.git,
      &args.repository,
      &args.revision,
      &args.vault_prefix,
      area,
      output,
    )?,
    None => match area {
      "" => projection::public_paths(&args.git, &args.repository, &args.revision, &args.vault_prefix)?
        .into_iter()
        .map(|path| projection::Staged {
          repository_path: path.clone(),
          staged_path: path,
        })
        .collect(),
      _ => projection::select(&args.git, &args.repository, &args.revision, &args.vault_prefix, area)?,
    },
  };
  if let Some(pathlist) = &args.pathlist {
    let mut pairs = Vec::with_capacity(staged.len() * 2);
    for entry in &staged {
      pairs.push(entry.repository_path.as_bytes());
      pairs.push(entry.staged_path.as_bytes());
    }
    let mut stream = Vec::new();
    for part in pairs {
      stream.extend_from_slice(part);
      stream.push(0);
    }
    fs::write(pathlist, stream).map_err(|source| projection::Error::Git(source.to_string()))?;
  }
  if args.output.is_none() && args.pathlist.is_none() {
    let mut stdout = io::stdout().lock();
    for entry in &staged {
      stdout
        .write_all(entry.repository_path.as_bytes())
        .and_then(|()| stdout.write_all(b"\0"))
        .map_err(|source| projection::Error::Git(source.to_string()))?;
    }
    stdout
      .flush()
      .map_err(|source| projection::Error::Git(source.to_string()))?;
  }
  Ok(())
}

fn main() -> miette::Result<()> {
  run().map_err(miette::Report::new)
}
