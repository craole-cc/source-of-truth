//! Foreground server lifecycle helpers (replaces `build/serve.sh`).
//!
//! Subcommands:
//! - `run <name> <port> <url> -- <command...>` — spawn the command in its own session (via a `--serve-group` leader),
//!   record the launcher/group identities in `<cache>/run/<name>.env`, wait, and clean up on exit or SIGINT/SIGTERM.
//! - `--serve-group <command...>` — group-leader shim: run the command and exit with its status.
//! - `stop <name>` — stop a recorded instance (stale registries are removed without signalling anything).
//! - `running <name>` — print `SERVE_*` assignments and exit 0 when the instance is running, else exit 1 (removing
//!   stale files).
//! - `pick-port <original> <explicit>` — validate/pick a free port.
//!
//! The registry file format is unchanged from the shell version so
//! the app binary's own `--stop` handling stays compatible.
//!
//! Unlike the shell version (which trapped INT/TERM to kill the
//! group), this binary installs no signal handlers — the workspace
//! forbids unsafe code, so there is no safe sigaction. If the
//! launcher is signalled, the group keeps running and the leftover
//! registry is recovered by `running`/`stop` (the dead-launcher
//! case the shell logic already handles).

use std::{
  env,
  fs,
  io::Write as _,
  path::{
    Path,
    PathBuf,
  },
  process::{
    Command,
    ExitCode,
    Stdio,
  },
  sync::atomic::{
    AtomicBool,
    Ordering,
  },
  time::Duration,
};

type Result<T> = std::result::Result<T, String>;

fn env_nonempty(name: &str) -> Option<String> {
  env::var(name).ok().filter(|value| !value.is_empty())
}

fn resolve_root() -> String {
  if let Some(root) = env_nonempty("PRJ_ROOT") {
    return root;
  }
  if let Ok(output) = Command::new("git").args(["rev-parse", "--show-toplevel"]).output() {
    if output.status.success() {
      let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
      if !text.is_empty() {
        return text;
      }
    }
  }
  env::current_dir()
    .map(|path| path.to_string_lossy().into_owned())
    .unwrap_or_default()
}

fn registry_path(name: &str) -> PathBuf {
  let cache = env_nonempty("PRJ_CACHE").unwrap_or_else(|| format!("{}/.cache", resolve_root()));
  Path::new(&cache).join("run").join(format!("{name}.env"))
}

fn path_has_executable(program: &str) -> bool {
  let Some(path) = env::var_os("PATH") else {
    return false;
  };
  env::split_paths(&path).any(|dir| {
    let candidate = dir.join(program);
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt;
      candidate
        .metadata()
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
      candidate.is_file()
    }
  })
}

fn collapse(text: &str) -> String {
  text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn ps_output(args: &[&str], pid: u32) -> String {
  let mut argv: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
  argv.push(pid.to_string());
  match Command::new("ps").args(&argv).stderr(Stdio::null()).output() {
    Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
    Err(_) => String::new(),
  }
}

fn proc_command(pid: u32) -> String {
  if let Ok(bytes) = fs::read(format!("/proc/{pid}/cmdline")) {
    let text = String::from_utf8_lossy(&bytes).replace('\0', " ");
    return collapse(&text);
  }
  collapse(&ps_output(&["-o", "args=", "-p"], pid))
}

fn proc_fields_after_comm(pid: u32) -> Option<Vec<String>> {
  let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
  let rest = match stat.rfind(')') {
    Some(index) => &stat[index + 1..],
    None => &stat[..],
  };
  Some(rest.split_whitespace().map(str::to_owned).collect())
}

fn proc_identity(pid: u32) -> String {
  if let Some(fields) = proc_fields_after_comm(pid) {
    // Overall field 22 (starttime); the shell stripped fields 1-2.
    return fields.get(19).cloned().unwrap_or_default();
  }
  let text = ps_output(&["-o", "lstart=", "-p"], pid);
  text.lines().next().unwrap_or("").trim_start_matches(' ').to_owned()
}

fn proc_state(pid: u32) -> String {
  if let Some(fields) = proc_fields_after_comm(pid) {
    return fields.first().cloned().unwrap_or_default();
  }
  let text = ps_output(&["-o", "stat=", "-p"], pid);
  text.split_whitespace().next().unwrap_or("").to_owned()
}

fn proc_pgid(pid: u32) -> Option<u32> {
  // /proc stat field 5 (pgrp) first; ps fallback for non-Linux.
  if let Some(fields) = proc_fields_after_comm(pid) {
    if let Some(pgid) = fields.get(2).and_then(|field| field.parse().ok()) {
      return Some(pgid);
    }
  }
  let text = ps_output(&["-o", "pgid=", "-p"], pid);
  text.split_whitespace().next().and_then(|field| field.parse().ok())
}

fn kill_binary(pid: &str, signal: &str) -> bool {
  Command::new("kill")
    .args([&format!("-{signal}"), "--", pid])
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status()
    .map(|status| status.success())
    .unwrap_or(false)
}

fn proc_alive(pid: u32) -> bool {
  if pid == 0 || !kill_binary(&pid.to_string(), "0") {
    return false;
  }
  let state = proc_state(pid);
  !state.is_empty() && !state.starts_with('Z')
}

fn kill_signal(pid: i32, signal: &str) -> bool {
  kill_binary(&pid.to_string(), signal)
}

#[derive(Clone)]
struct Registry {
  pid: u32,
  port: String,
  url: String,
  command: String,
  identity: String,
  group: u32,
  group_command: String,
  group_identity: String,
}

fn registry_value<'a>(lines: &'a [&'a str], key: &str) -> Option<&'a str> {
  for line in lines {
    if let Some((found, value)) = line.split_once('=') {
      if found == key {
        return Some(value);
      }
    }
  }
  None
}

fn all_digits(value: &str) -> bool {
  !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn serve_read(name: &str) -> Option<Registry> {
  let text = fs::read_to_string(registry_path(name)).ok()?;
  let lines: Vec<&str> = text.lines().collect();
  let pid_text = registry_value(&lines, "PID")?;
  let port = registry_value(&lines, "PORT")?.to_owned();
  let url = registry_value(&lines, "URL")?.to_owned();
  let command = registry_value(&lines, "COMMAND")?.to_owned();
  let identity = registry_value(&lines, "IDENTITY")?.to_owned();
  let group_text = registry_value(&lines, "PGID")?;
  let group_command = registry_value(&lines, "GROUP_COMMAND")?.to_owned();
  let group_identity = registry_value(&lines, "GROUP_IDENTITY")?.to_owned();
  if !all_digits(pid_text) || !all_digits(&port) || !all_digits(group_text) {
    return None;
  }
  let pid: u64 = pid_text.parse().ok()?;
  let group: u64 = group_text.parse().ok()?;
  let port_number: u64 = port.parse().ok()?;
  if pid <= 1 || group <= 1 || !(1..=65535).contains(&port_number) {
    return None;
  }
  if url.is_empty()
    || command.is_empty()
    || identity.is_empty()
    || group_command.is_empty()
    || group_identity.is_empty()
  {
    return None;
  }
  Some(Registry {
    pid: pid as u32,
    port,
    url,
    command,
    identity,
    group: group as u32,
    group_command,
    group_identity,
  })
}

fn serve_matches(pid: u32, command: &str, identity: &str) -> bool {
  proc_alive(pid) && proc_command(pid) == command && proc_identity(pid) == identity
}

fn group_matches(registry: &Registry) -> bool {
  serve_matches(registry.group, &registry.group_command, &registry.group_identity)
    && proc_pgid(registry.group) == Some(registry.group)
}

static PORT_WARNING_SHOWN: AtomicBool = AtomicBool::new(false);

fn port_busy(port: u16) -> bool {
  if path_has_executable("ss") {
    let result = Command::new("ss")
      .args(["-ltnH", &format!("sport = :{port}")])
      .stderr(Stdio::null())
      .output();
    if let Ok(output) = result {
      if output.status.success() {
        return !output.stdout.is_empty();
      }
    }
  }
  if path_has_executable("nc") {
    return Command::new("nc")
      .args(["-z", "127.0.0.1", &port.to_string()])
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .status()
      .map(|status| status.success())
      .unwrap_or(false);
  }
  if let Some(root) = env_nonempty("PRJ_ROOT") {
    if path_has_executable("cargo") {
      let manifest = format!("{root}/Cargo.toml");
      return Command::new("cargo")
        .args([
          "run",
          "--quiet",
          "--manifest-path",
          &manifest,
          "-p",
          "xtask",
          "--bin",
          "port-check",
          "--",
          &port.to_string(),
        ])
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    }
  }
  if !PORT_WARNING_SHOWN.swap(true, Ordering::SeqCst) {
    eprintln!("warning: ss, nc, and the cargo port-check fallback are unavailable; assuming ports are free");
  }
  false
}

fn port_holder(port: u16) -> String {
  if path_has_executable("ss") {
    if let Ok(output) = Command::new("ss")
      .args(["-ltnpH", &format!("sport = :{port}")])
      .stderr(Stdio::null())
      .output()
    {
      let text = String::from_utf8_lossy(&output.stdout);
      for line in text.lines() {
        if let Some(index) = line.find("users:(") {
          return line[index..].to_owned();
        }
      }
    }
  }
  "unknown process".to_owned()
}

fn normalize_port(value: &str) -> Option<u16> {
  if !all_digits(value) {
    return None;
  }
  // Mirror dash printf %d: a leading zero means octal.
  let parsed: i64 = if value.len() > 1 && value.starts_with('0') {
    i64::from_str_radix(value, 8).ok()?
  } else {
    value.parse().ok()?
  };
  if (1..=65535).contains(&parsed) {
    Some(parsed as u16)
  } else {
    None
  }
}

fn pick_port(original: &str, explicit: &str) -> u8 {
  let Some(start) = normalize_port(original) else {
    eprintln!("PORT must be an integer from 1 through 65535");
    return 1;
  };
  if !explicit.is_empty() {
    if port_busy(start) {
      let holder = port_holder(start);
      eprintln!("port {start} busy ({holder}); unset PORT or choose another port");
      return 1;
    }
    println!("{start}");
    return 0;
  }
  let limit = (start as u32 + 20).min(65535) as u16;
  let mut port = start;
  while port_busy(port) {
    if port >= limit {
      eprintln!("no free port between {start} and {limit}");
      return 1;
    }
    let holder = port_holder(port);
    eprintln!("port {port} busy ({holder}), using {}", port + 1);
    port += 1;
  }
  println!("{port}");
  0
}

fn check_running(name: &str) -> Option<Registry> {
  let file = registry_path(name);
  if !file.is_file() {
    return None;
  }
  if let Some(mut registry) = serve_read(name) {
    let port = registry.port.parse::<u16>().unwrap_or(0);
    if group_matches(&registry) && port > 0 && port_busy(port) {
      if serve_matches(registry.pid, &registry.command, &registry.identity) {
        return Some(registry);
      }
      // A dead launcher can leave its server alive; preserve the
      // registry for stop.
      if !proc_alive(registry.pid) {
        registry.pid = registry.group;
        return Some(registry);
      }
    }
  }
  let _ = fs::remove_file(&file);
  None
}

fn shell_quote(value: &str) -> String {
  format!("'{}'", value.replace('\'', "'\\''"))
}

fn run_running(name: &str) -> u8 {
  match check_running(name) {
    Some(registry) => {
      for (key, value) in [
        ("SERVE_PID", registry.pid.to_string()),
        ("SERVE_PORT", registry.port.clone()),
        ("SERVE_URL", registry.url.clone()),
        ("SERVE_COMMAND", registry.command.clone()),
        ("SERVE_IDENTITY", registry.identity.clone()),
        ("SERVE_GROUP", registry.group.to_string()),
        ("SERVE_GROUP_COMMAND", registry.group_command.clone()),
        ("SERVE_GROUP_IDENTITY", registry.group_identity.clone()),
      ] {
        println!("{key}={}", shell_quote(&value));
      }
      0
    }
    None => 1,
  }
}

fn run_stop(name: &str) -> u8 {
  let file = registry_path(name);
  let Some(registry) = serve_read(name) else {
    let _ = fs::remove_file(&file);
    println!("{name} is not running");
    return 0;
  };
  if proc_alive(registry.pid) && !serve_matches(registry.pid, &registry.command, &registry.identity) {
    let _ = fs::remove_file(&file);
    println!("{name} registry is stale; no process signalled");
    return 0;
  }
  if !group_matches(&registry) {
    let _ = fs::remove_file(&file);
    println!("{name} registry is stale; no process signalled");
    return 0;
  }
  // Both the group leader and, when present, the launcher were verified.
  kill_signal(-(registry.group as i32), "TERM");
  if serve_matches(registry.pid, &registry.command, &registry.identity) {
    kill_signal(registry.pid as i32, "TERM");
  }
  for _ in 0..5 {
    if !group_matches(&registry) {
      break;
    }
    std::thread::sleep(Duration::from_secs(1));
  }
  if group_matches(&registry) {
    kill_signal(-(registry.group as i32), "KILL");
  }
  let _ = fs::remove_file(&file);
  println!("stopped {name} (pid {})", registry.pid);
  0
}

fn status_code(status: std::process::ExitStatus) -> u8 {
  if let Some(code) = status.code() {
    return code.clamp(0, 255) as u8;
  }
  #[cfg(unix)]
  {
    use std::os::unix::process::ExitStatusExt;
    if let Some(signal) = status.signal() {
      return (128 + signal) as u8;
    }
  }
  1
}

fn run_group(command: &[String]) -> u8 {
  let Some((program, rest)) = command.split_first() else {
    return 127;
  };
  match Command::new(program).args(rest).status() {
    Ok(status) => status_code(status),
    Err(_) => 127,
  }
}

fn date_stamp() -> Option<String> {
  let output = Command::new("date").args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output().ok()?;
  if !output.status.success() {
    return None;
  }
  let text = String::from_utf8_lossy(&output.stdout)
    .trim_end_matches('\n')
    .to_owned();
  if text.is_empty() { None } else { Some(text) }
}

fn cleanup_registry(name: &str, self_pid: u32) {
  if let Some(registry) = serve_read(name) {
    if registry.pid == self_pid {
      let _ = fs::remove_file(registry_path(name));
    }
  }
}

fn run_serve(name: &str, port: &str, url: &str, command: &[String]) -> Result<u8> {
  if !path_has_executable("setsid") {
    eprintln!("serve: setsid is required to manage server processes");
    return Ok(1);
  }
  let file = registry_path(name);
  if let Some(parent) = file.parent() {
    if fs::create_dir_all(parent).is_err() {
      return Ok(1);
    }
  }
  let self_pid = std::process::id();
  let self_command = proc_command(self_pid);
  let self_identity = proc_identity(self_pid);
  if self_command.is_empty() || self_identity.is_empty() {
    eprintln!("serve: cannot identify launcher process");
    return Ok(1);
  }

  let exe = env::current_exe().map_err(|error| error.to_string())?;
  let mut leader = match Command::new("setsid")
    .arg(&exe)
    .arg("--serve-group")
    .args(command)
    .spawn()
  {
    Ok(child) => child,
    Err(_) => {
      eprintln!("serve: cannot establish server process group");
      return Ok(1);
    }
  };
  let child_pid = leader.id();

  let (group_command, group_identity) = {
    // The recorded group command must come from the post-exec
    // leader image. A sample taken in the exec window still shows
    // the `setsid` argv, which never matches afterwards, so require
    // two consecutive identical samples before accepting.
    let mut ready: Option<(String, String)> = None;
    let mut previous: Option<(String, String)> = None;
    for _ in 0..=200 {
      let alive = leader.try_wait().map(|status| status.is_none()).unwrap_or(false);
      if !alive {
        break;
      }
      let command_now = proc_command(child_pid);
      let identity_now = proc_identity(child_pid);
      if proc_pgid(child_pid) == Some(child_pid)
        && command_now.contains("--serve-group ")
        && !command_now.starts_with("setsid ")
        && !identity_now.is_empty()
      {
        let sample = (command_now, identity_now);
        if previous.as_ref() == Some(&sample) {
          ready = Some(sample);
          break;
        }
        previous = Some(sample);
      } else {
        previous = None;
      }
      std::thread::sleep(Duration::from_millis(25));
    }
    match ready {
      Some(pair) => pair,
      None => {
        eprintln!("serve: cannot establish server process group");
        kill_signal(child_pid as i32, "TERM");
        let _ = leader.wait();
        return Ok(1);
      }
    }
  };

  let Some(started) = date_stamp() else {
    kill_signal(-(child_pid as i32), "TERM");
    let _ = leader.wait();
    return Ok(1);
  };

  let tmp = PathBuf::from(format!("{}.{}.tmp", file.to_string_lossy(), self_pid));
  let content = format!(
    "PID={self_pid}\nPORT={port}\nURL={url}\nSTARTED={started}\nCOMMAND={self_command}\nIDENTITY={self_identity}\nPGID={child_pid}\nGROUP_COMMAND={group_command}\nGROUP_IDENTITY={group_identity}\n"
  );
  let written = {
    #[cfg(unix)]
    {
      use std::os::unix::fs::OpenOptionsExt;
      fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut handle| handle.write_all(content.as_bytes()))
    }
    #[cfg(not(unix))]
    {
      fs::write(&tmp, &content)
    }
  };
  let installed = written.is_ok() && fs::rename(&tmp, &file).is_ok();
  if !installed {
    let _ = fs::remove_file(&tmp);
    kill_signal(-(child_pid as i32), "TERM");
    let _ = leader.wait();
    return Ok(1);
  }

  println!("\nServing at {url}\n");
  let _ = std::io::stdout().flush();

  loop {
    match leader.try_wait() {
      Ok(Some(status)) => {
        cleanup_registry(name, self_pid);
        return Ok(status_code(status));
      }
      Ok(None) => std::thread::sleep(Duration::from_millis(50)),
      Err(_) => {
        cleanup_registry(name, self_pid);
        return Ok(1);
      }
    }
  }
}

fn run(args: &[String]) -> Result<u8> {
  match args.first().map(String::as_str) {
    Some("--serve-group") => Ok(run_group(&args[1..])),
    Some("run") => {
      if args.len() < 5 || args[4] != "--" {
        eprintln!("serve: usage: serve run <name> <port> <url> -- <command...>");
        return Ok(1);
      }
      run_serve(&args[1], &args[2], &args[3], &args[5..])
    }
    Some("stop") if args.len() == 2 => Ok(run_stop(&args[1])),
    Some("running") if args.len() == 2 => Ok(run_running(&args[1])),
    Some("pick-port") if args.len() == 3 => Ok(pick_port(&args[1], &args[2])),
    _ => {
      eprintln!(
        "serve: usage: serve <run <name> <port> <url> -- <command...> | stop <name> | running <name> | pick-port <port> <explicit>>"
      );
      Ok(1)
    }
  }
}

fn main() -> ExitCode {
  let args: Vec<String> = env::args().skip(1).collect();
  match run(&args) {
    Ok(code) => ExitCode::from(code),
    Err(error) => {
      if error.starts_with("serve:") {
        eprintln!("{error}");
      } else {
        eprintln!("serve: {error}");
      }
      ExitCode::from(1)
    }
  }
}
