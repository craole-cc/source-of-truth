use {
  crate::{
    proc::{
      command,
      identity,
      signal,
    },
    registry::{
      matches,
      read_registry,
    },
  },
  miette::{
    IntoDiagnostic,
    Result,
    miette,
  },
  std::{
    collections::HashMap,
    fs,
    path::Path,
    time::Duration,
  },
  tokio::time::sleep,
};
pub(crate) fn verified_group(reg: &HashMap<String, String>) -> Option<u32> {
  let group = matches(reg, "PGID", "GROUP_IDENTITY")?;
  if command(group).as_ref() != reg.get("GROUP_COMMAND") {
    return None;
  }
  let pgid = if let Ok(stat) = fs::read_to_string(format!("/proc/{group}/stat")) {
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
  if pgid != group {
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
pub(crate) fn existing_notes(path: &Path) -> Option<String> {
  let reg = read_registry(path);
  let port = reg.get("PORT")?.parse().ok()?;
  verified_group(&reg)?;
  if !is_listening(port) {
    return None;
  }
  Some(reg.get("URL")?.clone())
}
pub(crate) async fn stop_legacy(run_dir: &Path) -> Result<()> {
  let web_path = run_dir.join("web.env");
  if !web_path.exists() {
    return Ok(());
  }
  let web = read_registry(&web_path);
  if let Some(group) = verified_group(&web) {
    let status = std::process::Command::new("kill")
      .args(["-TERM", "--", &format!("-{group}")])
      .status()
      .into_diagnostic()?;
    if !status.success() && identity(group).is_some() {
      return Err(miette!("failed to stop previous web server"));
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
      return Err(miette!("previous web server did not stop"));
    }
  }
  let owner_path = run_dir.join("web.env.notes");
  let owner = read_registry(&owner_path);
  let notes_path = run_dir.join("notediscovery.env");
  let notes = read_registry(&notes_path);
  if owner.contains_key("PID") && owner.get("PID") == notes.get("PID") && owner.get("IDENTITY") == notes.get("IDENTITY")
  {
    if let Some(group) = verified_group(&notes) {
      let status = std::process::Command::new("kill")
        .args(["-TERM", "--", &format!("-{group}")])
        .status()
        .into_diagnostic()?;
      if !status.success() && identity(group).is_some() {
        return Err(miette!("failed to stop previous notes server"));
      }
      if let Some(pid) = matches(&notes, "PID", "IDENTITY") {
        signal(pid)?;
      }
    }
    let _ = fs::remove_file(notes_path);
  }
  let _ = fs::remove_file(owner_path);
  let _ = fs::remove_file(web_path);
  Ok(())
}
fn signal(pid: u32) -> Result<()> {
  let status = std::process::Command::new("kill")
    .args(["-TERM", &pid.to_string()])
    .status()
    .into_diagnostic()?;
  if !status.success() && identity(pid).is_some() {
    return Err(miette!("failed to stop process {pid}"));
  }
  Ok(())
}
pub(crate) async fn stop(path: &Path) -> Result<()> {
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
      return Err(miette!("application did not stop"));
    }
  }
  if let Some(pid) = matches(&reg, "NOTES_PID", "NOTES_IDENTITY") {
    signal(pid)?;
    let notes = path.with_file_name("notediscovery.env");
    let entry = read_registry(&notes);
    if entry.get("PID") == reg.get("NOTES_PID") && entry.get("IDENTITY") == reg.get("NOTES_IDENTITY") {
      let _ = fs::remove_file(notes);
    }
  }
  if path.exists() {
    fs::remove_file(path).into_diagnostic()?;
  }
  Ok(())
}
