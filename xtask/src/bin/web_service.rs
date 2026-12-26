//! Desktop sign-in startup management for `.serve --service`
//! (replaces `build/web-service.sh`). Manages the per-user systemd
//! unit `sot-vault-search-<sha256(checkout path)>.service`.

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
};

fn fail(message: &str) -> ! {
  eprintln!("web service: {message}");
  std::process::exit(1);
}

fn env_nonempty(name: &str) -> Option<String> {
  env::var(name).ok().filter(|value| !value.is_empty())
}

fn which(program: &str) -> Option<PathBuf> {
  if program.contains('/') {
    let candidate = PathBuf::from(program);
    return is_executable(&candidate).then_some(candidate);
  }
  let path = env::var_os("PATH")?;
  env::split_paths(&path)
    .map(|dir| dir.join(program))
    .find(|candidate| is_executable(candidate))
}

fn is_executable(candidate: &Path) -> bool {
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
}

fn is_symlink(path: &Path) -> bool {
  fs::symlink_metadata(path)
    .map(|meta| meta.file_type().is_symlink())
    .unwrap_or(false)
}

fn resolve_root() -> String {
  if let Some(root) = env_nonempty("PRJ_ROOT") {
    return fs::canonicalize(&root)
      .map(|path| path.to_string_lossy().into_owned())
      .unwrap_or_else(|_| fail("cannot resolve the repository checkout"));
  }
  let argv0 = env::args().next().unwrap_or_default();
  let cwd = env::current_dir().unwrap_or_else(|_| fail("cannot resolve the repository checkout"));
  let parent = Path::new(&argv0).parent().filter(|p| !p.as_os_str().is_empty());
  let script_dir = match parent {
    Some(parent) if parent.is_absolute() => parent.to_path_buf(),
    Some(parent) => cwd.join(parent),
    None => cwd.clone(),
  };
  let joined = script_dir.join("..");
  fs::canonicalize(&joined)
    .map(|path| path.to_string_lossy().into_owned())
    .unwrap_or_else(|_| fail("cannot resolve the repository checkout"))
}

fn sha256_hex(text: &str) -> String {
  let mut child = match Command::new("sha256sum")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .spawn()
  {
    Ok(child) => child,
    Err(_) => fail("cannot hash the repository path"),
  };
  if let Some(mut stdin) = child.stdin.take() {
    if stdin.write_all(text.as_bytes()).is_err() {
      fail("cannot hash the repository path");
    }
  }
  let Ok(output) = child.wait_with_output() else {
    fail("cannot hash the repository path");
  };
  if !output.status.success() {
    fail("cannot hash the repository path");
  }
  let stdout = String::from_utf8_lossy(&output.stdout);
  match stdout.split_whitespace().next() {
    Some(checksum) if !checksum.is_empty() => checksum.to_owned(),
    _ => fail("cannot hash the repository path"),
  }
}

fn json_escape(value: &str) -> String {
  value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn unit_quote(value: &str) -> String {
  let escaped = value.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%");
  format!("\"{escaped}\"")
}

fn unit_path(value: &str) -> String {
  let mut out = String::with_capacity(value.len());
  for ch in value.chars() {
    match ch {
      '\\' => out.push_str("\\x5c"),
      ' ' => out.push_str("\\x20"),
      '"' => out.push_str("\\x22"),
      '%' => out.push_str("%%"),
      other => out.push(other),
    }
  }
  out
}

struct Service {
  root: String,
  config_home: PathBuf,
  unit_dir: PathBuf,
  unit: String,
  unit_file: PathBuf,
}

impl Service {
  fn new() -> Service {
    let root = resolve_root();
    let config_home = match env_nonempty("XDG_CONFIG_HOME") {
      Some(value) => PathBuf::from(value),
      None => match env_nonempty("HOME") {
        Some(home) => PathBuf::from(format!("{home}/.config")),
        None => {
          eprintln!("HOME is not set");
          std::process::exit(2);
        }
      },
    };
    let checksum = sha256_hex(&root);
    let unit = format!("sot-vault-search-{checksum}.service");
    let unit_dir = config_home.join("systemd").join("user");
    let unit_file = unit_dir.join(&unit);
    Service {
      root,
      config_home,
      unit_dir,
      unit,
      unit_file,
    }
  }

  fn manager_available(&self) -> bool {
    which("systemctl").is_some()
      && self
        .systemctl(&["--user", "show-environment"], false)
        .is_ok_and(|status| status.success())
  }

  /// Runs systemctl with output suppressed, returning the exit status.
  fn systemctl(&self, args: &[&str], capture: bool) -> std::io::Result<std::process::ExitStatus> {
    let mut command = Command::new("systemctl");
    command.args(args).stderr(Stdio::null());
    if capture {
      command.stdout(Stdio::piped());
    } else {
      command.stdout(Stdio::null());
    }
    command.status()
  }

  fn systemctl_ok(&self, args: &[&str]) -> bool {
    self
      .systemctl(args, false)
      .map(|status| status.success())
      .unwrap_or(false)
  }

  fn systemctl_capture(&self, args: &[&str]) -> String {
    let mut command = Command::new("systemctl");
    command.args(args).stderr(Stdio::null());
    match command.output() {
      Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
      Err(_) => String::new(),
    }
  }

  fn toolchain_vault(&self) -> Option<String> {
    let toolchain = format!("{}/build/toolchain.sh", self.root);
    let output = Command::new(&toolchain)
      .args(["vault-root", &self.root])
      .output()
      .ok()?;
    if !output.status.success() {
      return None;
    }
    Some(
      String::from_utf8_lossy(&output.stdout)
        .trim_end_matches('\n')
        .to_owned(),
    )
  }

  fn status(&self, json: bool) {
    let mut supported = false;
    let mut installed = false;
    let mut enabled = false;
    let mut active = false;
    if self.manager_available() {
      supported = true;
      installed = self.unit_file.is_file();
      enabled = self.systemctl_ok(&["--user", "is-enabled", &self.unit]);
      let state = self.systemctl_capture(&["--user", "show", &self.unit, "--property=ActiveState", "--value"]);
      let state = state.trim_end_matches(['\n', '\r']);
      active = state == "active";
    }
    let render = |value: bool| if value { "true" } else { "false" };
    if json {
      println!(
        "{{\"supported\":{},\"installed\":{},\"enabled\":{},\"active\":{},\"unit\":\"{}\"}}",
        render(supported),
        render(installed),
        render(enabled),
        render(active),
        json_escape(&self.unit)
      );
      return;
    }
    match self.toolchain_vault() {
      Some(vault) => {
        println!("Configured vault: {vault}");
        println!("A running app may use an earlier selection until restarted.");
      }
      None => eprintln!("Configured vault: unavailable"),
    }
    if !supported {
      println!("User systemd manager is unavailable.");
      return;
    }
    println!(
      "Desktop sign-in startup: {}",
      if enabled { "enabled" } else { "disabled" }
    );
    println!("Service file: {}", if installed { "installed" } else { "missing" });
    println!("Service process: {}", if active { "active" } else { "inactive" });
    println!("Unit: {}", self.unit);
  }

  fn write_unit(&self, tailnet: bool) {
    let nix = which("nix").filter(|path| path.is_absolute());
    let Some(nix) = nix else {
      fail("Nix must be available in PATH before enabling desktop startup");
    };
    let systemctl = which("systemctl").filter(|path| path.is_absolute());
    if systemctl.is_none() {
      fail("systemctl is unavailable");
    }
    let systemd_dir = self.config_home.join("systemd");
    if is_symlink(&systemd_dir) {
      fail(&format!(
        "refusing symlinked systemd configuration directory: {}",
        systemd_dir.display()
      ));
    }
    if is_symlink(&self.unit_dir) {
      fail(&format!(
        "refusing symlinked user unit directory: {}",
        self.unit_dir.display()
      ));
    }
    if fs::create_dir_all(&self.unit_dir).is_err() {
      fail(&format!("cannot create {}", self.unit_dir.display()));
    }
    if fs::symlink_metadata(&self.unit_file).is_ok() {
      if is_symlink(&self.unit_file) {
        fail(&format!("refusing symlinked unit file: {}", self.unit_file.display()));
      }
      let expected = format!("# Managed by Source of Truth: {}", self.root);
      let first_line = fs::read_to_string(&self.unit_file)
        .ok()
        .and_then(|text| text.lines().next().map(str::to_owned));
      if first_line.as_deref() != Some(expected.as_str()) {
        fail(&format!(
          "refusing to replace an unmanaged unit file: {}",
          self.unit_file.display()
        ));
      }
    }

    let tailnet_suffix = if tailnet { " --tailscale" } else { "" };
    let content = format!(
      "# Managed by Source of Truth: {root}\n\
       [Unit]\n\
       Description=Source of Truth private Vault Search\n\
       After=graphical-session.target\n\
       PartOf=graphical-session.target\n\
       \n\
       [Service]\n\
       Type=simple\n\
       WorkingDirectory={workdir}\n\
       Environment=PRJ_ROOT={root_quoted}\n\
       Environment=PRJ_SCRIPTS={scripts_quoted}\n\
       ExecStart={nix} {develop} {no_lock} {root_quoted} {command_flag} {web_quoted} --headless{tailnet_suffix}\n\
       Restart=on-failure\n\
       RestartSec=5s\n\
       TimeoutStopSec=20s\n\
       \n\
       [Install]\n\
       WantedBy=graphical-session.target\n",
      root = self.root,
      workdir = unit_path(&self.root),
      root_quoted = unit_quote(&self.root),
      scripts_quoted = unit_quote(&format!("{}/build", self.root)),
      nix = unit_quote(&nix.to_string_lossy()),
      develop = unit_quote("develop"),
      no_lock = unit_quote("--no-write-lock-file"),
      command_flag = unit_quote("--command"),
      web_quoted = unit_quote(&format!("{}/build/web.sh", self.root)),
      tailnet_suffix = tailnet_suffix,
    );

    let temporary = PathBuf::from(format!("{}.{}.tmp", self.unit_file.display(), std::process::id()));
    let write_result = fs::write(&temporary, &content);
    if write_result.is_err() {
      let _ = fs::remove_file(&temporary);
      fail("could not write the unit file");
    }
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt;
      if fs::set_permissions(&temporary, fs::Permissions::from_mode(0o644)).is_err() {
        let _ = fs::remove_file(&temporary);
        fail("could not set unit permissions");
      }
    }
    if fs::rename(&temporary, &self.unit_file).is_err() {
      let _ = fs::remove_file(&temporary);
      fail("could not install the unit file");
    }
  }

  fn enable(&self, tailnet: bool) {
    if !self.manager_available() {
      fail("the per-user systemd manager is unavailable");
    }
    self.write_unit(tailnet);
    if !self.systemctl_ok(&["--user", "daemon-reload"]) {
      fail("systemd could not reload user units");
    }
    if !self.systemctl_ok(&["--user", "enable", &self.unit]) {
      fail("systemd could not enable desktop startup");
    }
    if tailnet {
      println!(
        "Enabled desktop sign-in startup with tailnet publishing ({}).",
        self.unit
      );
    } else {
      println!(
        "Enabled quiet desktop sign-in startup ({}). It starts at the next desktop sign-in.",
        self.unit
      );
    }
  }

  fn disable(&self) {
    if !self.manager_available() {
      fail("the per-user systemd manager is unavailable");
    }
    if self.systemctl_ok(&["--user", "is-enabled", &self.unit]) {
      if !self.systemctl_ok(&["--user", "disable", &self.unit]) {
        fail("systemd could not disable desktop startup");
      }
    }
    println!(
      "Disabled future desktop sign-in startup ({}). The current app keeps running.",
      self.unit
    );
  }
}

fn run() -> u8 {
  let args: Vec<String> = env::args().skip(1).collect();
  let service = Service::new();
  match args.first().map(String::as_str) {
    Some("--help" | "-h") => {
      println!("Usage: .serve --service [enable [--tailscale] | disable | status [--json]]");
      println!("Enable quiet startup at desktop sign-in, disable it, or show its status.");
      println!("--tailscale publishes the public app on the tailnet using its bound port.");
      0
    }
    Some("status") | None => {
      if args.len() > 2 {
        fail("usage: status [--json]");
      }
      match args.get(1).map(String::as_str) {
        None => service.status(false),
        Some("--json") => service.status(true),
        Some(_) => fail("usage: status [--json]"),
      }
      0
    }
    Some("enable") => {
      let tailnet = match args.get(1).map(String::as_str) {
        None => false,
        Some("--tailscale") => true,
        Some(_) => fail("usage: enable [--tailscale]"),
      };
      if args.len() > 2 {
        fail("usage: enable [--tailscale]");
      }
      service.enable(tailnet);
      0
    }
    Some("disable") => {
      if args.len() != 1 {
        fail("usage: disable");
      }
      service.disable();
      0
    }
    Some(_) => fail("usage: .serve --service [enable | disable | status [--json]]"),
  }
}

fn main() -> ExitCode {
  ExitCode::from(run())
}
