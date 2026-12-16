//! Run the existing vault validator for the selected working vault.

use crate::__internal::prelude::*;

pub(super) async fn validate(root: &Path, vault: &Path) -> Result<String> {
  let mut command = TokioCommand::new("sh");
  command
    .arg(root.join("build/validate-vault.sh"))
    .arg("--vault-root")
    .arg(vault)
    .current_dir(root)
    .env("PRJ_ROOT", root)
    .env(
      "BACKUP_DIRS",
      format!("{},{}", configuration::BACKUP_DIR_NAME, configuration::LEGACY_BACKUP_DIR_NAME),
    );
  let output =
    super::public_generation::run_bounded_public_process(command, Instant::now() + Duration::from_secs(60), &[])
      .await?;
  let text = if output.stdout.is_empty() {
    &output.stderr
  } else {
    &output.stdout
  };
  let detail = String::from_utf8_lossy(text).trim().to_owned();
  if output.status.success() {
    Ok(detail)
  } else if detail.is_empty() {
    Err(Error::VaultValidationUnavailable)
  } else {
    Err(Error::VaultValidationFailed { detail })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[tokio::test]
  async fn validates_an_isolated_vault_and_reports_invalid_entries() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
      .parent()
      .expect("controller directory")
      .parent()
      .expect("workspace root");
    let vault = temp_dir().join(format!(
      "validation-{}-{}",
      id(),
      SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after epoch")
        .as_nanos()
    ));
    fs::create_dir_all(vault.join("public/memory")).expect("create synthetic vault");
    assert_eq!(
      validate(root, &vault).await.expect("valid vault"),
      "vault: 0 entries valid"
    );
    fs::write(vault.join("public/memory/invalid.md"), "invalid").expect("create invalid entry");
    let error = validate(root, &vault).await.expect_err("invalid vault");
    assert_eq!(
      error.code().map(|code| code.to_string()).as_deref(),
      Some("engine::vault_validation_failed")
    );
    assert!(error.to_string().contains("violation"));
    fs::remove_dir_all(vault).expect("remove synthetic vault");
  }
}
