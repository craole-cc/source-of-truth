mod common;

pub mod prelude {
  pub use {
    crate::common::*,
    sot_cli::prelude::*,
    std::{
      fs,
      os::unix::fs::PermissionsExt,
      path::{
        Path,
        PathBuf,
      },
      process::Command,
      time::{
        SystemTime,
        UNIX_EPOCH,
      },
    },
  };
}

use prelude::*;

#[test]
fn cli_materializes_synthetic_internal_and_private_bundles() {
  let fixture = SyntheticOwnerBroker::new();
  for (visibility, name, expected_root, expected_sidecar) in [
    (
      "internal",
      "staff-bundle",
      "Synthetic internal bundle body.",
      "Synthetic internal bundle sidecar.",
    ),
    (
      "private",
      "account-bundle",
      "Synthetic private bundle body.",
      "Synthetic private bundle sidecar.",
    ),
  ] {
    let destination = fixture.output_root.join(name);
    let output = Command::new(env!("CARGO_BIN_EXE_sot-cli"))
      .args([
        "--materialize-owner-skill",
        name,
        "--visibility",
        visibility,
        "--launcher",
      ])
      .arg(&fixture.launcher)
      .args(["--destination"])
      .arg(&destination)
      .output()
      .expect("run the CLI process against the synthetic owner broker");

    assert!(
      output.status.success(),
      "CLI failed: {}",
      String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains(&format!("Materialized {visibility} skill {name}")));
    assert!(
      String::from_utf8(fs::read(destination.join("SKILL.md")).expect("read materialized synthetic root"))
        .expect("synthetic skill is UTF-8")
        .contains(expected_root)
    );
    assert_eq!(
      String::from_utf8(
        fs::read(destination.join("references/guide.md")).expect("read materialized synthetic sidecar")
      )
      .expect("synthetic sidecar is UTF-8"),
      format!("{expected_sidecar}\n")
    );
  }
}
