//! Rust port of `build/select-skills.py`.

use {
  clap::Parser,
  sot_selectors::skills::select,
  std::{
    fmt,
    io::Write,
    path::PathBuf,
  },
};

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
enum Visibility {
  Public,
  Internal,
  Private,
}

impl From<Visibility> for select::Visibility {
  fn from(value: Visibility) -> Self {
    match value {
      Visibility::Public => Self::Public,
      Visibility::Internal => Self::Internal,
      Visibility::Private => Self::Private,
    }
  }
}

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
enum Area {
  Skills,
  Rules,
  Memory,
}

impl From<Area> for select::Area {
  fn from(value: Area) -> Self {
    match value {
      Area::Skills => Self::Skills,
      Area::Rules => Self::Rules,
      Area::Memory => Self::Memory,
    }
  }
}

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
  visibility: Visibility,
  #[arg(long, value_enum, default_value = "skills")]
  area: Area,
  #[arg(long, conflicts_with_all = ["include_record", "id", "path", "visibility", "area"])]
  catalog: bool,
}

fn main() -> miette::Result<()> {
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
    Err(source) => return Err(source).into_diagnostic(),
  };
  run(&args)?;
  Ok(())
}

fn run(args: &Args) -> miette::Result<()> {
  use miette::IntoDiagnostic;
  if args.catalog {
    let bytes = select::catalog_bytes(&args.vault_root)?;
    std::io::stdout().write_all(&bytes).into_diagnostic()?;
    return Ok(());
  }
  let selected = select::select_skills(&select::SelectionRequest {
    vault_root: &args.vault_root,
    include_record: args.include_record,
    skill_id: args.id.as_deref(),
    skill_path: args.path.as_deref(),
    catalog: false,
    visibility: args.visibility.into(),
    area: args.area.into(),
    version: args.version.as_deref(),
  })?;
  let text = serde_json::to_string_pretty(&serde_json::Value::Array(selected)).into_diagnostic()?;
  println!("{text}");
  Ok(())
}
