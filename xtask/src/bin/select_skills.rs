//! Rust port of `build/select-skills.py`.

#[path = "select_skills/common.rs"]
mod common;
#[path = "select_skills/error.rs"]
mod error;
#[path = "select_skills/fields.rs"]
mod fields;
#[path = "select_skills/record.rs"]
mod record;
#[path = "select_skills/select.rs"]
mod select;

use {
  clap::Parser,
  common::{
    SelResult,
    err,
  },
  std::{
    fmt,
    io::Write,
    path::PathBuf,
  },
};

struct MachineHandler;

impl miette::ReportHandler for MachineHandler {
  fn debug(&self, diagnostic: &dyn miette::Diagnostic, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let code = diagnostic.code().map(|code| code.to_string());
    let message = diagnostic.to_string();
    write!(f, "{}", serde_json::json!({ "code": code, "message": message }))
  }
}

#[derive(Parser, Debug)]
#[command(about = "Select bounded summaries for active public skills from a vault snapshot.")]
struct Args {
  #[arg(long, value_name = "VAULT_ROOT")]
  vault_root: PathBuf,
  #[arg(long)]
  include_record: bool,
  #[arg(long, conflicts_with = "path")]
  id: Option<String>,
  #[arg(long, requires = "id")]
  version: Option<String>,
  #[arg(long)]
  path: Option<String>,
  #[arg(long, value_enum, default_value = "public")]
  visibility: select::Visibility,
  #[arg(long, value_enum, default_value = "skills")]
  area: select::Area,
  #[arg(long, conflicts_with_all = ["include_record", "id", "path", "visibility", "area"])]
  catalog: bool,
}

fn main() -> error::Report<()> {
  use miette::IntoDiagnostic;

  miette::set_hook(Box::new(|_| Box::new(MachineHandler))).into_diagnostic()?;
  let args = match Args::try_parse() {
    Ok(args) => args,
    Err(error)
      if matches!(
        error.kind(),
        clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
      ) =>
    {
      error.print().into_diagnostic()?;
      return Ok(());
    }
    Err(source) => return Err(error::Error::InvalidArguments(source).into()),
  };
  run(&args)?;
  Ok(())
}

fn run(args: &Args) -> SelResult<()> {
  if args.catalog {
    let bytes = select::catalog_bytes(&args.vault_root)?;
    std::io::stdout().write_all(&bytes).map_err(|e| err(e.to_string()))?;
    return Ok(());
  }
  let selected = select::select_skills(select::SelectionRequest {
    vault_root: &args.vault_root,
    include_record: args.include_record,
    skill_id: args.id.as_deref(),
    skill_path: args.path.as_deref(),
    catalog: false,
    visibility: args.visibility,
    area: args.area,
    version: args.version.as_deref(),
  })?;
  let text = serde_json::to_string_pretty(&serde_json::Value::Array(selected)).map_err(|e| err(e.to_string()))?;
  println!("{text}");
  Ok(())
}
