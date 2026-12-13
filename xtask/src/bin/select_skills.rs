//! Rust port of `build/select-skills.py`.

#[path = "select_skills/common.rs"]
mod common;
#[path = "select_skills/fields.rs"]
mod fields;
#[path = "select_skills/record.rs"]
mod record;
#[path = "select_skills/select.rs"]
mod select;

use {
  clap::Parser,
  common::{
    DEFAULT_AREA,
    SelResult,
    err,
  },
  std::{
    io::Write,
    path::PathBuf,
  },
};

#[derive(Parser, Debug)]
#[command(about = "Select bounded summaries for active public skills from a vault snapshot.")]
struct Args {
  #[arg(long, value_name = "VAULT_ROOT")]
  vault_root: PathBuf,
  #[arg(long)]
  include_record: bool,
  #[arg(long)]
  id: Option<String>,
  #[arg(long)]
  version: Option<String>,
  #[arg(long)]
  path: Option<String>,
  #[arg(long, default_value = "public")]
  visibility: String,
  #[arg(long, default_value_t = String::from(DEFAULT_AREA))]
  area: String,
  #[arg(long)]
  catalog: bool,
}

fn main() {
  let args = Args::parse();
  if let Err(error) = run(&args) {
    eprintln!("select-skills: {error}");
    std::process::exit(1);
  }
}

fn run(args: &Args) -> SelResult<()> {
  if args.catalog {
    if args.include_record
      || args.id.is_some()
      || args.path.is_some()
      || args.visibility != "public"
      || args.area != DEFAULT_AREA
    {
      return Err(err("catalog cannot be combined with selection options"));
    }
    let bytes = select::catalog_bytes(&args.vault_root)?;
    std::io::stdout().write_all(&bytes).map_err(|e| err(e.to_string()))?;
    return Ok(());
  }
  let selected = select::select_skills(
    &args.vault_root,
    args.include_record,
    args.id.as_deref(),
    args.path.as_deref(),
    false,
    &args.visibility,
    &args.area,
    args.version.as_deref(),
  )?;
  let text = serde_json::to_string_pretty(&serde_json::Value::Array(selected)).map_err(|e| err(e.to_string()))?;
  println!("{text}");
  Ok(())
}
