//! Rust port of the public mirror content contract audit.
//!
//! The audit reports every public Markdown entry that fails plain parsing
//! or generated-permalink classification, as JSON on stdout. This binary
//! is the test-side replacement; the public archive runtime still calls
//! the Python verifier until its caller is ported separately.

use content::markdown_contract as contract;
use content::markdown_contract::Error as ContractError;

use {
  clap::Parser,
  std::{
    fmt,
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
#[command(about = "Audit public Markdown against the mirror content contract.")]
struct Args {
  #[arg(long, value_name = "VAULT_ROOT")]
  vault_root: PathBuf,
}

fn main() -> miette::Result<()> {
  use miette::IntoDiagnostic;

  miette::set_hook(Box::new(|_| Box::new(MachineHandler))).into_diagnostic()?;
  let args = match Args::try_parse() {
    Ok(args) => args,
    Err(source)
      if matches!(
        source.kind(),
        clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
      ) =>
    {
      source.print().into_diagnostic()?;
      return Ok(());
    }
    Err(source) => {
      return Err(ContractError::InvalidArguments(source).into());
    }
  };
  let audit = contract::audit_sample_vault(&args.vault_root)?;
  let text = serde_json::to_string_pretty(&serde_json::json!({
    "count": audit.count,
    "unsupported": audit.unsupported,
    "parse_errors": audit.parse_errors,
    "unclassified": audit.unclassified,
  }))
  .map_err(ContractError::EncodeJson)?;
  println!("{text}");
  Ok(())
}
