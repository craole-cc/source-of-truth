//! `.serve` entry point (replaces `build/web.sh`; a thin shim keeps
//! the historical path for the generated wrapper, the systemd unit,
//! and the watch/restart wiring).
//!
//! Parses `--detach`/`--det*` (removed from the argument list) and
//! `--headless` (kept), prints the configured vault, then either
//! starts the app detached and polls the startup log, or execs the
//! app / the web-service binary.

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
  time::{
    Duration,
    SystemTime,
    UNIX_EPOCH,
  },
};

const USAGE: &str = "Usage: .serve [--restart] [--browser | --headless [--tailscale] [--detach]] | --stop | --service [enable [--tailscale] | disable | status] | --help";
const LISTENER_PREFIXES: [&str; 4] = [
  "Public Source of Truth (Notes): ",
  "Local Source of Truth (Vault Search): ",
  "Published tailnet port ",
  "Tailnet publishing skipped:",
];
const VAULT_LISTENER: &str = "Local Source of Truth (Vault Search): ";
const NOTES_LISTENER: &str = "Public Source of Truth (Notes): ";

fn env_nonempty(name: &str) -> Option<String> {
  env::var(name).ok().filter(|value| !value.is_empty())
}

fn exec_argv(argv: &[String]) -> ! {
  #[cfg(unix)]
  {
    use std::os::unix::process::CommandExt;
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]);
    let error = command.exec();
    eprintln!("{}", error);
  }
  #[cfg(not(unix))]
  {
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]);
    match command.status() {
      Ok(status) => std::process::exit(status.code().unwrap_or(1)),
      Err(error) => eprintln!("{error}"),
    }
  }
  std::process::exit(1);
}

fn cargo_argv(extra: &[String]) -> Vec<String> {
  let mut argv = vec![
    "cargo".to_owned(),
    "run".to_owned(),
    "--locked".to_owned(),
    "--".to_owned(),
  ];
  argv.extend(extra.iter().cloned());
  argv
}

fn print_matching_lines(log_file: &Path) {
  let Ok(text) = fs::read_to_string(log_file) else {
    return;
  };
  for line in text.lines() {
    if LISTENER_PREFIXES.iter().any(|prefix| line.starts_with(prefix)) {
      println!("{line}");
    }
  }
}

fn log_has_both_listeners(log_file: &Path) -> bool {
  let Ok(text) = fs::read_to_string(log_file) else {
    return false;
  };
  let mut vault = false;
  let mut notes = false;
  for line in text.lines() {
    if line.starts_with(VAULT_LISTENER) {
      vault = true;
    }
    if line.starts_with(NOTES_LISTENER) {
      notes = true;
    }
  }
  vault && notes
}

struct Rng(u64);

impl Rng {
  fn next(&mut self) -> u64 {
    // xorshift64 star
    let mut x = self.0;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    self.0 = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
  }
}

fn random_suffix(rng: &mut Rng) -> String {
  const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
  let mut suffix = String::with_capacity(8);
  for _ in 0..8 {
    suffix.push(CHARS[(rng.next() % 62) as usize] as char);
  }
  suffix
}

fn make_log_file(state_dir: &Path) -> Option<PathBuf> {
  let seed = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|d| d.as_nanos() as u64)
    .unwrap_or(0)
    ^ ((std::process::id() as u64) << 32)
    ^ 0x9E37_79B9_7F4A_7C15;
  let mut rng = Rng(seed | 1);
  for _ in 0..64 {
    let candidate = state_dir.join(format!("serve.{}.log", random_suffix(&mut rng)));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
      use std::os::unix::fs::OpenOptionsExt;
      options.mode(0o600);
    }
    match options.open(&candidate) {
      Ok(_) => return Some(candidate),
      Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
      Err(_) => return None,
    }
  }
  None
}

fn run_detached(root: &str, remaining: &[String]) -> u8 {
  let state_home = match env_nonempty("XDG_STATE_HOME") {
    Some(value) => value,
    None => match env_nonempty("HOME") {
      Some(home) => format!("{home}/.local/state"),
      None => {
        eprintln!("HOME is not set");
        return 2;
      }
    },
  };
  let state_dir = PathBuf::from(format!("{state_home}/sot"));
  {
    #[cfg(unix)]
    {
      use std::os::unix::fs::DirBuilderExt;
      let mut builder = fs::DirBuilder::new();
      builder.recursive(true).mode(0o777);
      if builder.create(&state_dir).is_err() {
        return 1;
      }
    }
    #[cfg(not(unix))]
    {
      if fs::create_dir_all(&state_dir).is_err() {
        return 1;
      }
    }
  }
  let Some(log_file) = make_log_file(&state_dir) else {
    return 1;
  };
  let log_handle = match fs::OpenOptions::new().write(true).open(&log_file) {
    Ok(handle) => handle,
    Err(_) => return 1,
  };
  let error_handle = match log_handle.try_clone() {
    Ok(handle) => handle,
    Err(_) => return 1,
  };
  let mut argv = vec![
    "nohup".to_owned(),
    "setsid".to_owned(),
    "cargo".to_owned(),
    "run".to_owned(),
    "--locked".to_owned(),
    "--".to_owned(),
    "--open".to_owned(),
  ];
  argv.extend(remaining.iter().cloned());
  let mut child = match Command::new(&argv[0])
    .args(&argv[1..])
    .stdin(Stdio::null())
    .stdout(Stdio::from(log_handle))
    .stderr(Stdio::from(error_handle))
    .current_dir(root)
    .spawn()
  {
    Ok(child) => child,
    Err(_) => {
      eprintln!("Startup failed; check {}", log_file.display());
      return 1;
    }
  };
  println!("Starting in the background. Log: {}", log_file.display());
  let _ = std::io::stdout().flush();
  for _ in 0..30 {
    if log_has_both_listeners(&log_file) {
      println!("App listeners started; vault indexing may still be in progress.");
      print_matching_lines(&log_file);
      return 0;
    }
    match child.try_wait() {
      Ok(Some(status)) => {
        if status.success() {
          println!("Startup command exited; the app may already be running.");
          print_matching_lines(&log_file);
          return 0;
        }
        eprintln!("Startup failed; check {}", log_file.display());
        return 1;
      }
      Ok(None) => {}
      Err(_) => {
        eprintln!("Startup failed; check {}", log_file.display());
        return 1;
      }
    }
    std::thread::sleep(Duration::from_secs(1));
  }
  println!("Startup is still in progress; check the log for status.");
  0
}

fn run() -> u8 {
  let Some(root) = env_nonempty("PRJ_ROOT") else {
    eprintln!("PRJ_ROOT is not set; load the project environment first");
    return 2;
  };
  if env::set_current_dir(&root).is_err() {
    eprintln!("cannot change directory to {root}");
    return 1;
  }
  let args: Vec<String> = env::args().skip(1).collect();
  let mut detach = false;
  let mut headless = false;
  let mut remaining: Vec<String> = Vec::new();
  for argument in &args {
    if argument.starts_with("--det") {
      detach = true;
    } else {
      if argument == "--headless" {
        headless = true;
      }
      remaining.push(argument.clone());
    }
  }

  let service_like = matches!(
    remaining.first().map(String::as_str),
    Some("--service" | "--help" | "--stop")
  );
  if !service_like {
    let toolchain = format!("{root}/build/toolchain.sh");
    match Command::new(&toolchain).args(["vault-root", &root]).output() {
      Ok(output) if output.status.success() => {
        let vault = String::from_utf8_lossy(&output.stdout);
        let vault = vault.trim_end_matches('\n');
        println!("Configured vault: {vault}");
        println!("A running app may use an earlier selection until restarted.");
      }
      _ => {
        eprintln!("Could not resolve the configured vault; startup was not attempted.");
        return 1;
      }
    }
  }

  if detach {
    if !headless {
      eprintln!("Detached startup requires --headless.");
      return 2;
    }
    for argument in &remaining {
      if !matches!(argument.as_str(), "--headless" | "--tailscale" | "--restart") {
        eprintln!("Unsupported detached option: {argument}");
        return 2;
      }
    }
    return run_detached(&root, &remaining);
  }

  match remaining.first().map(String::as_str) {
    Some("--service") => {
      let mut argv = vec![
        "cargo".to_owned(),
        "run".to_owned(),
        "-q".to_owned(),
        "--locked".to_owned(),
        "-p".to_owned(),
        "xtask".to_owned(),
        "--bin".to_owned(),
        "web-service".to_owned(),
        "--".to_owned(),
      ];
      argv.extend(remaining[1..].iter().cloned());
      exec_argv(&argv);
    }
    Some("--help") => {
      println!("{USAGE}");
      0
    }
    Some("--stop") => {
      if remaining.len() != 1 {
        return 2;
      }
      exec_argv(&cargo_argv(&["--stop".to_owned()]));
    }
    None => exec_argv(&cargo_argv(&["--open".to_owned()])),
    Some(_) => {
      let mut extra = vec!["--open".to_owned()];
      extra.extend(remaining.iter().cloned());
      exec_argv(&cargo_argv(&extra));
    }
  }
}

fn main() -> ExitCode {
  ExitCode::from(run())
}
