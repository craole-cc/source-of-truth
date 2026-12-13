//! Persist the UID authorized to use the `OpenBot` vault connection.
//!
//! The caller must supply the app's private, owner-controlled state directory.

use crate::__internal::prelude::*;

const GRANT_FILE: &str = "openbot-vault-grant";

pub(super) fn grant_file_present(state_dir: &Path) -> bool {
  fs::symlink_metadata(state_dir.join(GRANT_FILE)).is_ok()
}

pub(super) fn account_uid() -> StdResult<u32, String> {
  let result = Command::new("id")
    .args(["-u", "openbot"])
    .output()
    .map_err(|error| format!("could not look up the OpenBot account: {error}"))?;
  if !result.status.success() {
    return Err("The OpenBot system account is unavailable.".into());
  }
  let uid = from_utf8(&result.stdout)
    .map_err(|error| format!("OpenBot account lookup returned invalid text: {error}"))?
    .trim()
    .parse::<u32>()
    .map_err(|error| format!("OpenBot account lookup returned an invalid UID: {error}"))?;
  if uid == 0 {
    return Err("The OpenBot account must not be the root account.".into());
  }
  Ok(uid)
}

/// Read the grant, failing closed if it is missing, malformed, or unsafe.
pub(super) fn granted_uid(state_dir: &Path) -> Option<u32> {
  let mut file = OpenOptions::new()
    .read(true)
    .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
    .open(state_dir.join(GRANT_FILE))
    .ok()?;
  let metadata = file.metadata().ok()?;
  if !metadata.is_file() || metadata.uid() != geteuid().as_raw() || metadata.mode() & 0o077 != 0 || metadata.len() > 11
  {
    return None;
  }
  let mut value = String::new();
  file.read_to_string(&mut value).ok()?;
  value.trim().parse().ok()
}

/// Create a grant without replacing an existing file.
pub(super) fn grant(state_dir: &Path, uid: u32) -> StdResult<(), String> {
  let mut nonce = [0_u8; 16];
  getrandom(&mut nonce).map_err(|error| format!("could not create grant nonce: {error}"))?;
  let mut suffix = String::new();
  for byte in nonce {
    write!(&mut suffix, "{byte:02x}").expect("writing to a string cannot fail");
  }
  let temporary = state_dir.join(format!(".{GRANT_FILE}-{suffix}"));
  let mut file = OpenOptions::new()
    .write(true)
    .create_new(true)
    .mode(0o600)
    .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
    .open(&temporary)
    .map_err(|error| format!("could not create OpenBot grant: {error}"))?;
  let result = file
    .write_all(format!("{uid}\n").as_bytes())
    .map_err(|error| format!("could not write OpenBot grant: {error}"))
    .and_then(|()| {
      fs::hard_link(&temporary, state_dir.join(GRANT_FILE))
        .map_err(|error| format!("could not publish OpenBot grant: {error}"))
    });
  drop(file);
  let _ = fs::remove_file(temporary);
  result
}

/// Remove an existing regular grant, leaving unexpected files untouched.
pub(super) fn revoke(state_dir: &Path) -> StdResult<(), String> {
  let path = state_dir.join(GRANT_FILE);
  match fs::symlink_metadata(&path) {
    Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
    Err(error) => return Err(format!("could not inspect OpenBot grant: {error}")),
    Ok(metadata) if !metadata.is_file() || metadata.uid() != geteuid().as_raw() => {
      return Err("refusing to remove an unsafe OpenBot grant".into());
    }
    Ok(_) => {}
  }
  fs::remove_file(path).map_err(|error| format!("could not revoke OpenBot grant: {error}"))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn grant_is_persistent_and_revocable() {
    let path = temp_dir().join(format!("sot-openbot-grant-{}-{}", id(), rand_suffix()));
    fs::create_dir(&path).expect("create isolated state");
    assert_eq!(granted_uid(&path), None);
    grant(&path, 1234).expect("grant access");
    assert_eq!(granted_uid(&path), Some(1234));
    assert!(grant(&path, 1235).is_err());
    assert_eq!(granted_uid(&path), Some(1234));
    revoke(&path).expect("revoke access");
    assert_eq!(granted_uid(&path), None);
    revoke(&path).expect("repeat revocation");
    fs::remove_dir(&path).expect("remove isolated state");
  }

  #[test]
  fn malformed_or_public_grants_are_not_authorized() {
    let path = temp_dir().join(format!("sot-openbot-grant-{}-{}", id(), rand_suffix()));
    fs::create_dir(&path).expect("create isolated state");
    let grant_path = path.join(GRANT_FILE);
    fs::write(&grant_path, "not a uid\n").expect("write malformed grant");
    set_permissions(&grant_path, Permissions::from_mode(0o600)).expect("secure grant");
    assert_eq!(granted_uid(&path), None);
    fs::write(&grant_path, "1234\n").expect("write valid grant");
    set_permissions(&grant_path, Permissions::from_mode(0o644)).expect("make grant public");
    assert_eq!(granted_uid(&path), None);
    revoke(&path).expect("remove fixture grant");
    fs::remove_dir(&path).expect("remove isolated state");
  }

  #[test]
  fn symlink_grant_is_neither_read_nor_removed() {
    let path = temp_dir().join(format!("sot-openbot-grant-{}-{}", id(), rand_suffix()));
    fs::create_dir(&path).expect("create isolated state");
    let target = path.join("target");
    fs::write(&target, "1234\n").expect("write target");
    symlink(&target, path.join(GRANT_FILE)).expect("create symlink");
    assert_eq!(granted_uid(&path), None);
    assert!(revoke(&path).is_err());
    assert!(target.exists());
    fs::remove_file(path.join(GRANT_FILE)).expect("remove fixture symlink");
    fs::remove_file(target).expect("remove fixture target");
    fs::remove_dir(path).expect("remove isolated state");
  }

  fn rand_suffix() -> String {
    let mut bytes = [0_u8; 8];
    getrandom(&mut bytes).expect("random fixture name");
    let mut suffix = String::new();
    for byte in bytes {
      write!(&mut suffix, "{byte:02x}").expect("writing to a string cannot fail");
    }
    suffix
  }
}
