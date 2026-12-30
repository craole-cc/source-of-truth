use crate::__internal::prelude::*;

pub fn verified_group(reg: &HashMap<String, String>) -> Option<u32> {
  let group = matches(reg, "PGID", "GROUP_IDENTITY")?;
  if command(group).as_ref() != reg.get("GROUP_COMMAND") {
    return None;
  }
  let actual_group = if let Ok(stat) = read_to_string(format!("/proc/{group}/stat")) {
    stat
      .rsplit_once(") ")?
      .1
      .split_whitespace()
      .nth(2)?
      .parse::<u32>()
      .ok()?
  } else {
    ps_field(group, "pgid=")?.parse::<u32>().ok()?
  };
  if actual_group != group {
    return None;
  }
  let pid = reg.get("PID").and_then(|v| v.parse::<u32>().ok())?;
  if identity(pid).is_some()
    && (matches(reg, "PID", "IDENTITY").is_none() || command(pid).as_ref() != reg.get("COMMAND"))
  {
    return None;
  }
  Some(group)
}
pub fn existing_notes(path: &Path, vault: &Path) -> Result<(Option<String>, Option<String>)> {
  let reg = read_registry(path);
  let Some((group, port, url)) =
    verified_group(&reg).and_then(|group| Some((group, reg.get("PORT")?.parse().ok()?, reg.get("URL")?.clone())))
  else {
    return Ok((None, None));
  };
  if !is_listening(port) {
    return Ok((None, None));
  }
  let environ = read(format!("/proc/{group}/environ")).unwrap_or_default();
  let env_value = |name: &[u8]| -> Option<String> {
    environ
      .split(|byte| *byte == 0)
      .find_map(|entry| entry.strip_prefix(name))
      .and_then(|value| std::str::from_utf8(value).ok())
      .map(str::to_owned)
  };
  let selected = env_value(b"NOTES_DIR=").and_then(|dir| Path::new(&dir).canonicalize().ok());
  let expected = vault.canonicalize().ok();
  if selected.is_none() || selected != expected {
    return Err(Error::ExistingNotesVaultMismatch);
  }
  let password = env_value(b"AUTHENTICATION_PASSWORD=").filter(|value| !value.is_empty());
  Ok((Some(url), password))
}
pub fn is_running(path: &Path) -> bool {
  matches(&read_registry(path), "PID", "IDENTITY").is_some()
}
pub async fn stop_legacy(run_dir: &Path) -> Result<()> {
  let web_path = run_dir.join("web.env");
  if !web_path.exists() {
    return Ok(());
  }
  let web = read_registry(&web_path);
  if let Some(group) = verified_group(&web) {
    let status = Command::new("kill")
      .args(["-TERM", "--", &format!("-{group}")])
      .status()?;
    if !status.success() && identity(group).is_some() {
      return Err(Error::FailedToStopLegacyWeb);
    }
    if let Some(pid) = matches(&web, "PID", "IDENTITY") {
      signal(pid)?;
    }
    for _ in 0..100 {
      if identity(group).is_none() {
        break;
      }
      sleep(Duration::from_millis(100)).await;
    }
    if identity(group).is_some() {
      return Err(Error::LegacyWebDidNotStop);
    }
  }
  let owner_path = run_dir.join("web.env.notes");
  let owner = read_registry(&owner_path);
  let notes_path = run_dir.join(NOTES_REGISTRY_FILE);
  let notes = read_registry(&notes_path);
  if owner.contains_key("PID") && owner.get("PID") == notes.get("PID") && owner.get("IDENTITY") == notes.get("IDENTITY")
  {
    if let Some(group) = verified_group(&notes) {
      let status = Command::new("kill")
        .args(["-TERM", "--", &format!("-{group}")])
        .status()?;
      if !status.success() && identity(group).is_some() {
        return Err(Error::FailedToStopLegacyNotes);
      }
      if let Some(pid) = matches(&notes, "PID", "IDENTITY") {
        signal(pid)?;
      }
    }
    let _ = remove_file(notes_path);
  }
  let _ = remove_file(owner_path);
  let _ = remove_file(web_path);
  Ok(())
}
pub async fn stop(path: &Path) -> Result<()> {
  let reg = read_registry(path);
  if let Some(pid) = matches(&reg, "PID", "IDENTITY") {
    signal(pid)?;
    for _ in 0..100 {
      if identity(pid).is_none() {
        break;
      }
      sleep(Duration::from_millis(100)).await;
    }
    if identity(pid).is_some() {
      return Err(Error::ApplicationDidNotStop);
    }
  }
  if let Some(pid) = matches(&reg, "NOTES_PID", "NOTES_IDENTITY") {
    signal(pid)?;
    let notes = path.with_file_name(NOTES_REGISTRY_FILE);
    let entry = read_registry(&notes);
    if entry.get("PID") == reg.get("NOTES_PID") && entry.get("IDENTITY") == reg.get("NOTES_IDENTITY") {
      let _ = remove_file(notes);
    }
  }
  if read_registry(path) == reg {
    match remove_file(path) {
      Ok(()) => (),
      Err(error) if error.kind() == ErrorKind::NotFound => (),
      Err(error) => return Err(error.into()),
    }
  }
  Ok(())
}
