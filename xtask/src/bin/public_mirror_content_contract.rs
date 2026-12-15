//! Rust port of the public mirror content contract audit.
//!
//! The audit reports every public Markdown entry that fails plain parsing
//! or generated-permalink classification, as JSON on stdout. This binary
//! is the test-side replacement; the public archive runtime still calls
//! the Python verifier until its caller is ported separately.

#[path = "public_mirror_content_contract/common.rs"]
mod common;
// Comparison and classification helpers are the binary's test-side API
// (and the future runtime contract); the CLI audit path uses only part of
// them, so dead-code lints are scoped off for these modules.
#[path = "public_mirror_content_contract/contract.rs"]
#[allow(dead_code)]
mod contract;
#[path = "public_mirror_content_contract/document.rs"]
#[allow(dead_code)]
mod document;
#[path = "public_mirror_content_contract/error.rs"]
#[allow(dead_code)]
mod error;
#[path = "public_mirror_content_contract/frontmatter.rs"]
mod frontmatter;
#[path = "public_mirror_content_contract/value.rs"]
#[allow(dead_code)]
mod value;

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

fn main() -> error::Report<()> {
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
    Err(source) => return Err(error::Error::InvalidArguments(source).into()),
  };
  let audit = contract::audit_sample_vault(&args.vault_root)?;
  let text = serde_json::to_string_pretty(&serde_json::json!({
    "count": audit.count,
    "unsupported": audit.unsupported,
    "parse_errors": audit.parse_errors,
    "unclassified": audit.unclassified,
  }))
  .map_err(error::Error::EncodeJson)?;
  println!("{text}");
  Ok(())
}
