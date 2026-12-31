//! Interactive terminal onboarding for the selected Git vault.

use crate::__internal::prelude::*;

pub async fn setup_missing_vault(config: Option<&Path>, allow_prompt: bool) -> Report<()> {
  if !should_prompt_for_missing_vault(allow_prompt, stdin().is_terminal(), stdout().is_terminal()) {
    return Ok(());
  }
  let root = engine_workspace_root()?;
  match engine_probe_vault_setup(&root, config)? {
    EngineVaultSetupState::Missing { path } => setup_interactive(config, Some(path), None).await,
    EngineVaultSetupState::Ready { .. } => Ok(()),
  }
}

pub async fn setup_command(config: Option<&Path>, seed: Option<bool>) -> Report<()> {
  require_terminal_interactive(stdin().is_terminal(), stdout().is_terminal())?;
  let root = engine_workspace_root()?;
  let selected_path = Some(engine_selected_vault_path(&root, config)?);
  setup_interactive(config, selected_path, seed).await
}

#[expect(
  clippy::too_many_lines,
  reason = "Keep the interactive confirmation and setup sequence together"
)]
async fn setup_interactive(
  config: Option<&Path>,
  selected_path: Option<PathBuf>,
  seed_flag: Option<bool>,
) -> Report<()> {
  require_terminal_interactive(stdin().is_terminal(), stdout().is_terminal())?;

  println!("Set up a {} vault.", configuration::APP_NAME);
  println!("1) Create a local Git repository");
  println!("2) Clone an existing Git remote");
  println!("3) Create a private GitHub repository");
  println!("4) Create a private GitLab project");
  println!("5) Place the vault in a Google Drive synced folder");
  println!("6) Use an existing local Git repository");
  let choice = prompt("Choose 1–6", Some("1"))?;
  if !setup_choice_is_valid(&choice) {
    return Err(miette!("choose 1, 2, 3, 4, 5, or 6"));
  }
  if choice == "5" {
    println!(
      "Enter the vault directory inside your Google Drive synced folder (for example ~/Google Drive/My Drive/notes). Drive carries the files; no Git remote is added."
    );
  }
  let default_path = match selected_path {
    Some(path) => path,
    None => default_setup_path()?,
  };
  let path = prompt("Vault directory", Some(&default_path.display().to_string()))?;
  let path = expand_user_path(&path)?;
  let suggested_name = path
    .file_name()
    .and_then(|name| name.to_str())
    .map(slug)
    .filter(|name| !name.is_empty())
    .ok_or_else(|| miette!("vault directory needs a final path component"))?;
  let name = prompt("Vault config name", Some(&suggested_name))?;
  if !valid_config_name(&name) {
    return Err(miette!(
      "vault name may contain only letters, numbers, hyphens, and underscores"
    ));
  }

  let mut adoption_empty = false;
  let source = match choice.as_str() {
    "1" => EngineVaultSetupSource::Local,
    "2" => EngineVaultSetupSource::Clone {
      url: prompt("Git remote URL", None)?,
    },
    "3" => {
      let owner = prompt("GitHub owner or organization", None)?;
      let repository = prompt("Repository name", Some(&suggested_name))?;
      EngineVaultSetupSource::GitHub { owner, repository }
    }
    "4" => {
      let namespace = prompt("GitLab namespace or group", None)?;
      let repository = prompt("Project name", Some(&suggested_name))?;
      EngineVaultSetupSource::GitLab { namespace, repository }
    }
    "5" => EngineVaultSetupSource::GoogleDrive,
    "6" => {
      let root = engine_workspace_root()?;
      let adopted_path = engine_normalize_vault_setup_path(&root, &path)?;
      engine_validate_vault_config_outside(&adopted_path, config)?;
      let (preview, preview_digest) = engine_preview_vault_adoption_with_snapshot(&root, &path)?;
      adoption_empty = preview.top_level_entries.is_empty();
      println!("{}", adoption_preview_message(&preview));
      if prompt("Type yes to adopt this repository", None)? != "yes" {
        return Err(miette!("adoption cancelled; the repository was not changed"));
      }
      let (confirmed_preview, confirmed_digest) = engine_preview_vault_adoption_with_snapshot(&root, &path)?;
      if confirmed_preview != preview || confirmed_digest != preview_digest {
        return Err(miette!(
          "the repository changed since it was previewed; run setup again and preview it before confirming"
        ));
      }
      EngineVaultSetupSource::ExistingRepository {
        confirmed: true,
        expected_digest: Some(preview_digest),
      }
    }
    _ => unreachable!("setup choice was validated"),
  };

  let built_in_default = match choice.as_str() {
    "2" => false,
    "6" => adoption_empty,
    _ => true,
  };
  let seed = if let Some(seed) = seed_flag {
    seed
  } else {
    let default = engine_vault_seed_default(config)?.unwrap_or(built_in_default);
    let answer = prompt(
      "Seed with common starter rules, skills, and help docs?",
      Some(if default { "Y/n" } else { "y/N" }),
    )?;
    match answer.to_ascii_lowercase().as_str() {
      "y" | "yes" => true,
      "n" | "no" => false,
      "y/n" | "n/y" => default,
      _ => return Err(miette!("enter yes or no")),
    }
  };

  let root = engine_workspace_root()?;
  engine_validate_vault_config_name(config, &name, &path)?;
  let outcome = engine_setup_vault(
    &root,
    EngineVaultSetupRequest {
      name: name.clone(),
      path,
      source,
    },
  )
  .await?;

  if seed {
    let (added, skipped) = engine_seed_starter_vault(&outcome.path)?;
    info!("Starter entries: {added} added, {skipped} skipped.");
    warn!("Vault validation has not run.");
  }

  let config_path = save_vault_config_with_retry(config, &name, &outcome, seed)?;
  info!("Vault ready at {}", outcome.path.display());
  if let Some(backup) = &outcome.backup_path {
    info!("Existing files moved to {}", backup.display());
  }
  if let Some(remote) = &outcome.remote_url {
    info!("Remote: {remote}");
  }
  info!("Configuration saved to {}", config_path.display());
  match engine_sync_vault(&outcome.path).await {
    Ok(sync) => info!("Sync: {}", sync.detail),
    Err(error) => warn!("Sync has not run: {error}"),
  }
  Ok(())
}

fn adoption_preview_message(preview: &EngineVaultAdoptionPreview) -> String {
  let backup = preview.backup_path.as_ref().map_or_else(
    || "no existing files need to move".to_owned(),
    |backup| {
      format!(
        "{} will be moved to {}",
        preview.top_level_entries.join(", "),
        backup.display()
      )
    },
  );
  format!(
    "Adoption preview for {}: {} root files, {} root directories, and {} root symlinks ({} root-file bytes). Each listed entry, including its full contents and filesystem metadata, moves into the backup folder; .git and earlier numbered {backup_dirs} folders stay in place. A folder that already has the complete vault layout is refused instead. Nothing is committed or pushed. ({backup})",
    preview.path.display(),
    preview.files,
    preview.directories,
    preview.symlinks,
    preview.bytes,
    backup_dirs = configuration::BACKUP_DIR_NAME,
  )
}

fn save_vault_config_with_retry(
  config: Option<&Path>,
  name: &str,
  outcome: &EngineVaultSetupOutcome,
  seed: bool,
) -> Report<PathBuf> {
  let mut config_file = config.map(Path::to_path_buf);
  loop {
    match engine_save_vault_config_with_seed(config_file.as_deref(), name, &outcome.path, Some(seed)) {
      Ok(path) => return Ok(path),
      Err(error) => {
        let message = partial_save_failure_message(outcome, &error.to_string());
        error!("{message}");
        let retry = match prompt(
          "Config file path to retry (enter a path; leave blank to finish without saving)",
          Some(""),
        ) {
          Ok(retry) => retry,
          Err(retry) => {
            return Err(
              Error::vault_config_retry_failed(
                outcome.path.clone(),
                outcome.remote_url.clone(),
                Box::new(error),
                retry,
              )
              .into(),
            );
          }
        };
        if retry.is_empty() {
          return Err(
            Error::vault_config_save_incomplete(outcome.path.clone(), outcome.remote_url.clone(), Box::new(error))
              .into(),
          );
        }
        config_file = Some(match expand_user_path(&retry) {
          Ok(path) => path,
          Err(retry) => {
            return Err(
              Error::vault_config_retry_failed(
                outcome.path.clone(),
                outcome.remote_url.clone(),
                Box::new(error),
                retry,
              )
              .into(),
            );
          }
        });
      }
    }
  }
}

fn partial_save_failure_message(outcome: &EngineVaultSetupOutcome, error: &str) -> String {
  let remote = outcome
    .remote_url
    .as_deref()
    .map_or_else(String::new, |url| format!("\nRemote: {url}"));
  format!(
    "Repository setup succeeded at {}.{remote}\nConfiguration was not saved: {error}\nThe repository was left in place and was not pushed. Enter a config path to retry saving without repeating GitHub/GitLab repository creation, or leave the next prompt blank to stop.",
    outcome.path.display()
  )
}

fn require_terminal_interactive(input: bool, output: bool) -> Report<()> {
  if !input || !output {
    return Err(miette!("vault setup needs an interactive terminal"));
  }
  Ok(())
}

/// Applies a `sourceoftruth://create-vault?...` deep link to the wizard
/// prefill the engine keeps for the session this process is about to open.
/// Unknown keys are ignored; values are percent-decoded (`+` is a space).
pub fn apply_create_vault_url(url: &str) -> bool {
  let Some((_, query)) = url.split_once('?') else {
    return false;
  };
  let mut prefill = web_shared::content::VaultSetupPrefill::EMPTY;
  for pair in query.split('&') {
    let Some((key, value)) = pair.split_once('=') else {
      continue;
    };
    let value = percent_decode(value);
    match key {
      "name" => prefill.name = Some(value),
      "path" => prefill.path = Some(value),
      "source" => prefill.source = Some(value),
      "seed" => prefill.seed = Some(value),
      "url" => prefill.url = Some(value),
      "owner" => prefill.owner = Some(value),
      "namespace" => prefill.namespace = Some(value),
      "repository" => prefill.repository = Some(value),
      _ => {}
    }
  }
  let offered = prefill != web_shared::content::VaultSetupPrefill::EMPTY;
  if offered {
    engine_vault_setup_operations_offer_setup_prefill(prefill);
  }
  offered
}

fn percent_decode(value: &str) -> String {
  const fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
      b'0'..=b'9' => Some(byte - b'0'),
      b'a'..=b'f' => Some(byte - b'a' + 10),
      b'A'..=b'F' => Some(byte - b'A' + 10),
      _ => None,
    }
  }
  let bytes = value.as_bytes();
  let mut decoded: Vec<u8> = Vec::with_capacity(bytes.len());
  let mut index = 0;
  while index < bytes.len() {
    match bytes[index] {
      b'+' => {
        decoded.push(b' ');
        index += 1;
      }
      b'%' if index + 2 < bytes.len() => {
        if let (Some(high), Some(low)) = (hex_digit(bytes[index + 1]), hex_digit(bytes[index + 2])) {
          decoded.push((high << 4) | low);
          index += 3;
        } else {
          decoded.push(b'%');
          index += 1;
        }
      }
      byte => {
        decoded.push(byte);
        index += 1;
      }
    }
  }
  String::from_utf8_lossy(&decoded).into_owned()
}

fn setup_choice_is_valid(choice: &str) -> bool {
  matches!(choice, "1" | "2" | "3" | "4" | "5" | "6")
}

fn valid_config_name(name: &str) -> bool {
  !name.is_empty()
    && name
      .bytes()
      .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
}

fn slug(value: &str) -> String {
  let mut slug = String::new();
  for character in value.chars() {
    if character.is_ascii_alphanumeric() {
      slug.push(character.to_ascii_lowercase());
    } else if !slug.is_empty() && !slug.ends_with('-') {
      slug.push('-');
    }
  }
  slug.trim_matches('-').to_owned()
}

const fn should_prompt_for_missing_vault(allow_prompt: bool, input: bool, output: bool) -> bool {
  allow_prompt && input && output
}

fn prompt(label: &str, default: Option<&str>) -> Result<String> {
  match default {
    None | Some("") => print!("{label}: "),
    Some(value) => print!("{label} [{value}]: "),
  }
  stdout().flush().map_err(Error::PromptWrite)?;
  let mut value = String::new();
  stdin().read_line(&mut value).map_err(Error::PromptRead)?;
  let value = value.trim();
  if value.is_empty() {
    return default
      .map(str::to_owned)
      .ok_or_else(|| Error::PromptRequired { label: label.into() });
  }
  Ok(value.to_owned())
}

fn default_setup_path() -> Report<PathBuf> {
  Ok(
    home_dir()
      .ok_or_else(|| miette!("could not determine the home directory"))?
      .join(format!("{} Vault", configuration::APP_NAME)),
  )
}

fn expand_user_path(path: &str) -> Result<PathBuf> {
  if path == "~" || path.starts_with("~/") {
    let home = home_dir().ok_or(Error::MissingHome)?;
    let suffix = path.strip_prefix("~/").unwrap_or("");
    return Ok(home.join(suffix));
  }
  let path = PathBuf::from(path);
  if path.is_absolute() {
    return Ok(path);
  }
  Ok(current_dir().map_err(Error::CurrentDirectory)?.join(path))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn create_vault_deep_link_is_applied_and_decoded() {
    assert!(apply_create_vault_url(
      "sourceoftruth://create-vault?name=Ada+Notes&source=drive&seed=no&path=%2Fhome%2Fada%2FGoogle%20Drive%2Fnotes&bogus=1"
    ));
    assert!(!apply_create_vault_url("sourceoftruth://create-vault"));
    assert!(!apply_create_vault_url("sourceoftruth://create-vault?bogus=1"));
    assert_eq!(percent_decode("Ada+Notes%21"), "Ada Notes!");
    assert_eq!(percent_decode("%2Fhome%2Fada"), "/home/ada");
    assert_eq!(percent_decode("100%"), "100%");
  }

  #[test]
  fn setup_rejects_a_missing_or_unknown_choice() {
    for choice in ["", "0", "7", "local"] {
      assert!(!setup_choice_is_valid(choice));
    }
    assert!(setup_choice_is_valid("1"));
    assert!(setup_choice_is_valid("5"));
    assert!(setup_choice_is_valid("6"));
  }

  #[test]
  fn setup_config_names_are_safe() {
    assert!(valid_config_name("personal_vault-1"));
    assert!(!valid_config_name(""));
    assert!(!valid_config_name("../private"));
  }

  #[test]
  fn setup_refuses_noninteractive_streams() {
    assert!(require_terminal_interactive(false, true).is_err());
    assert!(require_terminal_interactive(true, false).is_err());
    assert!(require_terminal_interactive(true, true).is_ok());
  }

  #[test]
  fn setup_never_prompts_for_headless_startup() {
    assert!(!should_prompt_for_missing_vault(false, true, true));
    assert!(!should_prompt_for_missing_vault(true, false, true));
    assert!(!should_prompt_for_missing_vault(true, true, false));
  }

  #[test]
  fn adoption_preview_message_states_root_counts_and_backup() {
    let preview = EngineVaultAdoptionPreview {
      path: PathBuf::from("/tmp/existing-repository"),
      backup_path: Some(PathBuf::from(format!(
        "/tmp/existing-repository/{}",
        configuration::BACKUP_DIR_NAME
      ))),
      top_level_entries: vec!["notes.txt".into(), "old".into()],
      files: 3,
      directories: 1,
      symlinks: 1,
      bytes: 42,
    };
    let message = adoption_preview_message(&preview);

    assert!(
      message.contains(&format!("/tmp/existing-repository/{}", configuration::BACKUP_DIR_NAME)),
      "{message}"
    );
    assert!(message.contains("notes.txt, old"), "{message}");
    assert!(
      message.contains("3 root files, 1 root directories, and 1 root symlinks (42 root-file bytes)"),
      "{message}"
    );
    assert!(message.contains("filesystem metadata"), "{message}");
    assert!(message.contains("Nothing is committed or pushed"), "{message}");
  }

  #[test]
  fn adoption_preview_message_handles_an_empty_repository() {
    let preview = EngineVaultAdoptionPreview {
      path: PathBuf::from("/tmp/empty-repository"),
      backup_path: None,
      top_level_entries: Vec::new(),
      files: 0,
      directories: 0,
      symlinks: 0,
      bytes: 0,
    };
    let message = adoption_preview_message(&preview);

    assert!(message.contains("no existing files need to move"), "{message}");
  }

  #[test]
  fn partial_save_failure_reports_repository_and_safe_recovery() {
    let outcome = EngineVaultSetupOutcome {
      path: PathBuf::from("/tmp/vault"),
      remote_url: Some("https://example.com/owner/repo.git".into()),
      backup_path: None,
    };
    let message = partial_save_failure_message(&outcome, "config was read-only");

    assert!(message.contains("/tmp/vault"));
    assert!(message.contains("https://example.com/owner/repo.git"));
    assert!(message.contains("config was read-only"));
    assert!(message.contains("without repeating GitHub/GitLab repository creation"));
  }
}
