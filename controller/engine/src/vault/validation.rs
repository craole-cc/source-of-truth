//! Run the vault validator for the selected working vault.

use crate::__internal::prelude::*;

const VALIDATION_BUDGET: Duration = Duration::from_secs(60);

pub(super) async fn validate(root: &Path, vault: &Path) -> Result<String> {
  let vault = vault.to_path_buf();
  let helpers = root.join("build");
  let task = tokio::task::spawn_blocking(move || content::validate::validate(&vault, &helpers));
  let completed = tokio::time::timeout(VALIDATION_BUDGET, task).await;
  match completed {
    Ok(Ok(Ok(report))) if report.passed() => Ok(report.render().trim_end().to_owned()),
    Ok(Ok(Ok(report))) => Err(Error::VaultValidationFailed {
      detail: report.render().trim().to_owned(),
    }),
    Ok(Ok(Err(error))) => Err(Error::VaultValidationFailed {
      detail: error.to_string(),
    }),
    Ok(Err(_)) | Err(_) => Err(Error::VaultValidationUnavailable),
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
