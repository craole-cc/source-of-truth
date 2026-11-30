use crate::__internal::prelude::*;

pub fn read_registry(path: &Path) -> HashMap<String, String> {
  read_to_string(path)
    .unwrap_or_default()
    .lines()
    .filter_map(|line| {
      line
        .split_once('=')
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
    })
    .collect()
}
pub fn write_registry(path: &Path, content: &str) -> Result<()> {
  let temp = path.with_extension(format!("tmp-{}", ()));
  let mut file = OpenOptions::new()
    .write(true)
    .create_new(true)
    .mode(0o600)
    .open(&temp)
    .into_diagnostic()?;
  let result = (|| -> IOResult<()> {
    file.write_all(content.as_bytes())?;
    rename(&temp, path)
  })();
  if result.is_err() {
    let _ = remove_file(&temp);
  }
  result.into_diagnostic()
}
pub(crate) struct RegistryGuard {
  pub(crate) path: PathBuf,
  pub(crate) pid: u32,
}
impl Drop for RegistryGuard {
  fn drop(&mut self) {
    if matches(&read_registry(&self.path), "PID", "IDENTITY") == Some(self.pid) {
      let _ = remove_file(&self.path);
    }
  }
}
pub(crate) fn matches(reg: &HashMap<String, String>, pid_key: &str, identity_key: &str) -> Option<u32> {
  let pid = reg.get(pid_key)?.parse::<u32>().ok()?;
  if pid <= 1 || identity(pid).as_ref() != reg.get(identity_key) {
    return None;
  }
  Some(pid)
}
