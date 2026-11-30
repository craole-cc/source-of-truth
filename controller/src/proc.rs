use std::{
  fs,
  net::{
    Ipv4Addr,
    SocketAddrV4,
    TcpStream,
  },
  time::Duration,
};
pub fn identity(pid: u32) -> Option<String> {
  if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
    let fields: Vec<_> = stat.rsplit_once(") ")?.1.split_whitespace().collect();
    if fields.first()? == &"Z" {
      return None;
    }
    return Some(fields.get(19)?.to_string());
  }
  let state = ps_field(pid, "stat=")?;
  if state.starts_with('Z') {
    return None;
  }
  ps_field(pid, "lstart=")
}
pub fn ps_field(pid: u32, field: &str) -> Option<String> {
  let output = std::process::Command::new("ps")
    .args(["-o", field, "-p", &pid.to_string()])
    .output()
    .ok()?;
  if !output.status.success() {
    return None;
  }
  let value = String::from_utf8(output.stdout).ok()?.trim().to_owned();
  (!value.is_empty()).then_some(value)
}
pub fn command(pid: u32) -> Option<String> {
  fs::read(format!("/proc/{pid}/cmdline")).map_or_else(
    |_| ps_field(pid, "args="),
    |bytes| Some(String::from_utf8_lossy(&bytes).replace('\0', " ").trim_end().to_owned()),
  )
}
pub fn is_listening(port: u16) -> bool {
  TcpStream::connect_timeout(
    &SocketAddrV4::new(Ipv4Addr::LOCALHOST, port).into(),
    Duration::from_millis(200),
  )
  .is_ok()
}
pub fn signal(pid: u32) -> crate::Result<()> {
  let status = std::process::Command::new("kill")
    .args(["-TERM", &pid.to_string()])
    .status()
    .map_err(|source| crate::Error::RunSignal { pid, source })?;
  if !status.success() && identity(pid).is_some() {
    return Err(crate::Error::SignalFailed { pid });
  }
  Ok(())
}
