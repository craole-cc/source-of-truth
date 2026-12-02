//! Interactive terminal onboarding for the selected Git vault.

use crate::__internal::prelude::*;

pub async fn setup_missing_vault(config: Option<&Path>, allow_prompt: bool) -> Report<()> {
  if !should_prompt_for_missing_vault(allow_prompt, stdin().is_terminal(), stdout().is_terminal()) {
    return Ok(());
  }
  let root = controller_workspace_root()?;
  match probe_vault_setup(&root, config)? {
    VaultSetupState::Missing { path } => setup_interactive(config, Some(path)).await,
    VaultSetupState::Ready { .. } => Ok(()),
  }
}

pub async fn setup_command(config: Option<&Path>) -> Report<()> {
  require_terminal_interactive(stdin().is_terminal(), stdout().is_terminal())?;
  let root = controller_workspace_root()?;
  let selected_path = Some(selected_vault_path(&root, config)?);
  setup_interactive(config, selected_path).await
}

async fn setup_interactive(config: Option<&Path>, selected_path: Option<PathBuf>) -> Report<()> {
  require_terminal_interactive(stdin().is_terminal(), stdout().is_terminal())?;

  println!("Set up a Source of Truth vault.");
  println!("1) Create a local Git repository");
  println!("2) Clone an existing Git remote");
  println!("3) Create a private GitHub repository");
  println!("4) Create a private GitLab project");
  let choice = prompt("Choose 1–4", Some("1"))?;
  if !setup_choice_is_valid(&choice) {
    return Err(miette!("choose 1, 2, 3, or 4"));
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

  let source = match choice.as_str() {
    "1" => VaultSetupSource::Local,
    "2" => VaultSetupSource::Clone {
      url: prompt("Git remote URL", None)?,
    },
    "3" => {
      let owner = prompt("GitHub owner or organization", None)?;
      let repository = prompt("Repository name", Some(&suggested_name))?;
      VaultSetupSource::GitHub { owner, repository }
    }
    "4" => {
      let namespace = prompt("GitLab namespace or group", None)?;
      let repository = prompt("Project name", Some(&suggested_name))?;
      VaultSetupSource::GitLab { namespace, repository }
    }
    _ => unreachable!("setup choice was validated"),
  };

  let root = controller_workspace_root()?;
  validate_vault_config_name(config, &name, &path)?;
  let outcome = setup_vault(
    &root,
    VaultSetupRequest {
      name: name.clone(),
      path,
      source,
    },
  )
  .await?;
  let config_path = save_vault_config_with_retry(config, &name, &outcome)?;
  println!("Vault ready at {}", outcome.path.display());
  if let Some(remote) = outcome.remote_url {
    println!("Remote: {remote}");
  }
  println!("Configuration saved to {}", config_path.display());
  Ok(())
}

fn save_vault_config_with_retry(config: Option<&Path>, name: &str, outcome: &VaultSetupOutcome) -> Report<PathBuf> {
  let mut config_file = config.map(Path::to_path_buf);
  loop {
    match save_vault_config(config_file.as_deref(), name, &outcome.path) {
      Ok(path) => return Ok(path),
      Err(error) => {
        let message = partial_save_failure_message(outcome, &error.to_string());
        eprintln!("{message}");
        let retry = prompt(
          "Config file path to retry (enter a path; leave blank to finish without saving)",
          Some(""),
        )?;
        if retry.is_empty() {
          return Err(miette!("{message}"));
        }
        config_file = Some(expand_user_path(&retry)?);
      }
    }
  }
}

fn partial_save_failure_message(outcome: &VaultSetupOutcome, error: &str) -> String {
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

fn setup_choice_is_valid(choice: &str) -> bool {
  matches!(choice, "1" | "2" | "3" | "4")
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

fn prompt(label: &str, default: Option<&str>) -> Report<String> {
  match default {
    Some("") => print!("{label}: "),
    Some(value) => print!("{label} [{value}]: "),
    None => print!("{label}: "),
  }
  stdout()
    .flush()
    .map_err(|error| miette!("could not write prompt: {error}"))?;
  let mut value = String::new();
  stdin()
    .read_line(&mut value)
    .map_err(|error| miette!("could not read response: {error}"))?;
  let value = value.trim();
  if value.is_empty() {
    return default.map(str::to_owned).ok_or_else(|| miette!("{label} is required"));
  }
  Ok(value.to_owned())
}

fn default_setup_path() -> Report<PathBuf> {
  Ok(
    home_dir()
      .ok_or_else(|| miette!("could not determine the home directory"))?
      .join("Source of Truth Vault"),
  )
}

fn expand_user_path(path: &str) -> Report<PathBuf> {
  if path == "~" || path.starts_with("~/") {
    let home = home_dir().ok_or_else(|| miette!("could not determine the home directory"))?;
    let suffix = path.strip_prefix("~/").unwrap_or("");
    return Ok(home.join(suffix));
  }
  let path = PathBuf::from(path);
  if path.is_absolute() {
    return Ok(path);
  }
  Ok(
    std::env::current_dir()
      .map_err(|error| miette!("could not read current directory: {error}"))?
      .join(path),
  )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn setup_rejects_a_missing_or_unknown_choice() {
    for choice in ["", "0", "5", "local"] {
      assert!(!setup_choice_is_valid(choice));
    }
    assert!(setup_choice_is_valid("1"));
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
  fn partial_save_failure_reports_repository_and_safe_recovery() {
    let outcome = VaultSetupOutcome {
      path: PathBuf::from("/tmp/vault"),
      remote_url: Some("https://example.com/owner/repo.git".into()),
    };
    let message = partial_save_failure_message(&outcome, "config was read-only");

    assert!(message.contains("/tmp/vault"));
    assert!(message.contains("https://example.com/owner/repo.git"));
    assert!(message.contains("config was read-only"));
    assert!(message.contains("without repeating GitHub/GitLab repository creation"));
  }
}
