//! Select scoped rules or capture a public catalog from a vault.

use {
  clap::Parser,
  sot_selectors::rules::select,
  std::fmt,
};

struct MachineHandler;

impl miette::ReportHandler for MachineHandler {
  fn debug(&self, diagnostic: &dyn miette::Diagnostic, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let code = diagnostic.code().map(|code| code.to_string());
    write!(
      f,
      "{}",
      serde_json::json!({ "code": code, "message": diagnostic.to_string() })
    )
  }
}

#[derive(Parser)]
#[command(about = "Select active rule entry paths for an explicit project and task context.")]
struct Args {
  #[arg(long)]
  vault_root: std::path::PathBuf,
  #[arg(long)]
  project: Option<String>,
  #[arg(long)]
  catalog: bool,
  #[arg(long, default_value = concat!(env!("CARGO_MANIFEST_DIR"), "/../build/rule-projects.json"))]
  project_map: std::path::PathBuf,
  #[arg(long)]
  language: Option<String>,
  #[arg(long)]
  path: Option<String>,
  #[arg(long)]
  task: Option<String>,
  #[arg(long, default_value_t = 50)]
  limit: usize,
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
    Err(error) => return Err(error).into_diagnostic(),
  };
  let value = select::run(&select::Request {
    vault: &args.vault_root,
    map: &args.project_map,
    project: args.project.as_deref(),
    language: args.language.as_deref(),
    source_path: args.path.as_deref(),
    task: args.task.as_deref(),
    limit: args.limit,
    catalog: args.catalog,
  })?;
  let mut output = std::io::stdout().lock();
  serde_json::to_writer_pretty(&mut output, &value).into_diagnostic()?;
  std::io::Write::write_all(&mut output, b"\n").into_diagnostic()?;
  Ok(())
}
