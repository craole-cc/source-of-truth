//! Selects bounded summaries of active public skills from the archived vault snapshot.

use crate::{
  __internal::prelude::*,
  vault::MAX_SELECTION_RESULT_BYTES,
};

const MAX_SKILL_RESULTS: usize = 50;
const MAX_SELECTOR_OUTPUT_BYTES: usize = 128_000;
const SELECTOR_TIMEOUT_POLLS: usize = 200;

pub(super) fn select_summaries(vault_root: &Path, selector: &Path, snapshot_commit: &str) -> StdResult<Value, String> {
  let mut command = Command::new("python3");
  command
    .arg("-I")
    .arg("-B")
    .arg(selector.as_os_str())
    .arg("--vault-root")
    .arg(vault_root.as_os_str())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());

  let mut child = command
    .spawn()
    .map_err(|_| "skill selector is unavailable".to_owned())?;
  let mut stdout = child
    .stdout
    .take()
    .ok_or_else(|| "skill selector output is unavailable".to_owned())?;
  let stdout_reader = thread::spawn(move || {
    let mut captured = Vec::with_capacity(MAX_SELECTOR_OUTPUT_BYTES + 1);
    let mut buffer = [0_u8; 8_192];
    loop {
      let count = stdout
        .read(&mut buffer)
        .map_err(|_| "could not read skill selector output".to_owned())?;
      if count == 0 {
        break;
      }
      let remaining = (MAX_SELECTOR_OUTPUT_BYTES + 1).saturating_sub(captured.len());
      captured.extend_from_slice(&buffer[..count.min(remaining)]);
    }
    Ok::<_, String>(captured)
  });
  let mut exited = false;
  for _ in 0..SELECTOR_TIMEOUT_POLLS {
    match child.try_wait() {
      Ok(Some(_)) => {
        exited = true;
        break;
      }
      Ok(None) => thread::sleep(Duration::from_millis(25)),
      Err(_) => break,
    }
  }
  if !exited {
    let _ = child.kill();
    let _ = child.wait();
    let _ = stdout_reader.join();
    return Err("skill selection exceeded its time limit".into());
  }

  let output = child
    .wait_with_output()
    .map_err(|_| "skill selection could not collect its result".to_owned())?;
  let selector_stdout = stdout_reader
    .join()
    .map_err(|_| "skill selection output reader failed".to_owned())??;
  if !output.status.success() || selector_stdout.len() > MAX_SELECTOR_OUTPUT_BYTES {
    return Err("skill selection failed; check the active public skills metadata".into());
  }
  format_summaries(&selector_stdout, snapshot_commit)
}

fn format_summaries(selector_stdout: &[u8], snapshot_commit: &str) -> StdResult<Value, String> {
  let skills: Vec<Value> =
    serde_json::from_slice(selector_stdout).map_err(|_| "skill selection returned an invalid result".to_owned())?;
  if skills.len() > MAX_SKILL_RESULTS {
    return Err("more than 50 active public skills match; no partial list was returned".into());
  }
  let count = skills.len();
  let summary_text = skills
    .iter()
    .map(|skill| {
      let id = skill
        .get("id")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      let title = skill
        .get("title")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      let description = skill
        .get("description")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      let path = skill
        .get("path")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      let version = skill
        .get("version")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      match (id, title, description, path, version) {
        (Some(id), Some(title), Some(description), Some(path), Some(version)) => {
          Ok(format!("{id} v{version}: {title} — {description} ({path})"))
        }
        _ => Err("skill selector returned a summary without required fields".to_owned()),
      }
    })
    .collect::<StdResult<Vec<_>, _>>()?
    .join("\n");
  let summary_text = format!("{count} matching public skill summaries\n{summary_text}");

  let result = json!({
    "content":[{"type":"text","text":summary_text}],
    "structuredContent":{
      "skills":skills,
      "snapshot_commit":snapshot_commit
    }
  });
  let serialized_size = serde_json::to_vec(&result).map_or(usize::MAX, |serialized| serialized.len());
  if serialized_size > MAX_SELECTION_RESULT_BYTES {
    return Err("Skill selection result exceeds the 8192-byte limit; no matching skills were omitted.".into());
  }
  Ok(result)
}
