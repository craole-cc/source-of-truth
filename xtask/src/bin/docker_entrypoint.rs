//! Container entrypoint (replaces `docker/entrypoint.sh`).
//!
//! Establishes the vault environment (defaults, legacy vault-layout
//! migration, seed copy, git initialization, backend package
//! discovery), reports Bubblewrap availability, then execs the app
//! headless. Like the shell version, unexpected command failures
//! abort startup with the failing command's exit status.

use std::{
  env,
  fs,
  os::unix::fs::{
    OpenOptionsExt,
    PermissionsExt,
  },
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

const MIGRATION_ID: &str = "app-docker-content-migration-v1";
const LEGACY_MIGRATION_ID: &str = "source-of-truth-docker-content-migration-v1";

fn fail(message: &str) -> ! {
  eprintln!("{message}");
  std::process::exit(1);
}

fn env_or(name: &str, default: &str) -> String {
  match env::var(name) {
    Ok(value) if !value.is_empty() => value,
    _ => default.to_owned(),
  }
}

fn git_user_name() -> String {
  env_or("APP_GIT_USER_NAME", "Docker")
}

fn git_user_email() -> String {
  env_or("APP_GIT_USER_EMAIL", "docker@app.local")
}

fn lexists(path: &Path) -> bool {
  fs::symlink_metadata(path).is_ok()
}

fn is_symlink(path: &Path) -> bool {
  fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// Runs a command inheriting stdio; on failure exits with its
/// status (127 when it cannot be spawned), mirroring `set -e`.
fn run_checked(argv: &[String]) {
  match Command::new(&argv[0]).args(&argv[1..]).status() {
    Ok(status) if status.success() => {}
    Ok(status) => std::process::exit(status.code().unwrap_or(1)),
    Err(error) => {
      eprintln!("{error}");
      std::process::exit(127);
    }
  }
}

/// Captures stdout (stderr inherited); failure exits like `set -e`
/// inside a command substitution assignment.
fn git_capture(root: &Path, args: &[&str]) -> String {
  let output = Command::new("git")
    .arg("-C")
    .arg(root)
    .args(args)
    .stderr(Stdio::inherit())
    .output();
  match output {
    Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
      .trim_end_matches('\n')
      .to_owned(),
    Ok(output) => std::process::exit(output.status.code().unwrap_or(1)),
    Err(error) => {
      eprintln!("{error}");
      std::process::exit(127);
    }
  }
}

fn git_verify_head(root: &Path) -> bool {
  Command::new("git")
    .args(["-C"])
    .arg(root)
    .args(["rev-parse", "--verify", "HEAD"])
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status()
    .is_ok_and(|status| status.success())
}

fn git_status_dirty(root: &Path) -> bool {
  let output = Command::new("git")
    .arg("-C")
    .arg(root)
    .args(["status", "--porcelain", "--untracked-files=all", "--ignored"])
    .output();
  match output {
    Ok(output) => !String::from_utf8_lossy(&output.stdout).trim().is_empty(),
    Err(_) => false,
  }
}

fn git_head_empty(root: &Path) -> bool {
  !git_verify_head(root)
}

/// Entry names in shell glob order: `*`, then `.[!.]*`, then `..?*`,
/// byte-sorted within each group.
fn root_entry_names(dir: &Path) -> Vec<String> {
  let mut plain: Vec<String> = Vec::new();
  let mut dot: Vec<String> = Vec::new();
  let mut dotdot: Vec<String> = Vec::new();
  let Ok(entries) = fs::read_dir(dir) else {
    return Vec::new();
  };
  for entry in entries.flatten() {
    let name = entry.file_name().to_string_lossy().into_owned();
    if !name.starts_with('.') {
      plain.push(name);
    } else if name.starts_with("..") {
      if name.len() > 2 {
        dotdot.push(name);
      }
    } else {
      dot.push(name);
    }
  }
  plain.sort();
  dot.sort();
  dotdot.sort();
  plain.extend(dot);
  plain.extend(dotdot);
  plain
}

fn contains_symlink(path: &Path) -> bool {
  let Ok(meta) = fs::symlink_metadata(path) else {
    return false;
  };
  if meta.file_type().is_symlink() {
    return true;
  }
  if !meta.is_dir() {
    return false;
  }
  let Ok(entries) = fs::read_dir(path) else {
    return false;
  };
  entries.flatten().any(|entry| contains_symlink(&entry.path()))
}

fn read_lines(path: &Path) -> Vec<String> {
  fs::read_to_string(path).map_or_else(|_| Vec::new(), |text| text.lines().map(str::to_owned).collect())
}

fn move_entry(source: &Path, destination: &Path) {
  if let Err(error) = fs::rename(source, destination) {
    eprintln!("{error}");
    std::process::exit(1);
  }
}

#[allow(clippy::too_many_lines)] // migration sequence; steps mirror the shell entrypoint
fn migrate_legacy_vault_layout(root: &Path) {
  if root != Path::new("/notes") {
    return;
  }
  if is_symlink(root) {
    fail(&format!(
      "Docker: cannot migrate legacy vault: default root {} is a symlink.",
      root.display()
    ));
  }
  let legacy_vault = root.join("library");
  let mut marker = root.join(".git/app-docker-content-migration");
  let legacy_marker = root.join(".git/sot-docker-content-migration");
  if !lexists(&marker) && lexists(&legacy_marker) {
    marker = legacy_marker;
  }
  if is_symlink(&root.join(".git")) {
    if lexists(&legacy_vault) {
      fail(&format!(
        "Docker: cannot migrate legacy vault: {}/.git is a symlink.",
        root.display()
      ));
    }
    return;
  }
  if !root.join(".git").is_dir() {
    return;
  }

  if lexists(&marker) {
    if is_symlink(&marker) || !marker.is_file() {
      fail("Docker: cannot resume legacy vault migration: marker is not a regular file.");
    }
    let marker_id = read_lines(&marker).into_iter().next().unwrap_or_default();
    if marker_id != MIGRATION_ID && marker_id != LEGACY_MIGRATION_ID {
      fail("Docker: cannot resume legacy vault migration: marker is invalid.");
    }
    if !git_verify_head(root) {
      fail("Docker: cannot resume legacy vault migration without an existing Git commit.");
    }
  } else {
    // A root-level public directory identifies the current layout, even
    // when a user also has an unrelated library directory.
    if lexists(&root.join("public")) {
      return;
    }
    if is_symlink(&legacy_vault) {
      fail(&format!(
        "Docker: cannot migrate legacy vault: {} is a symlink.",
        legacy_vault.display()
      ));
    }
    if !legacy_vault.is_dir() || !legacy_vault.join("public").is_dir() {
      return;
    }
    for name in root_entry_names(root) {
      if name != ".git" && name != "library" {
        fail(&format!(
          "Docker: cannot migrate legacy vault: unexpected root entry: {}",
          root.join(&name).display()
        ));
      }
    }
    if contains_symlink(&legacy_vault) {
      fail("Docker: cannot migrate legacy vault containing symlinks.");
    }
    if !git_verify_head(root) {
      fail("Docker: cannot migrate legacy vault without an existing Git commit.");
    }
    if git_status_dirty(root) {
      fail("Docker: cannot migrate legacy vault with uncommitted changes; commit or back up the volume first.");
    }
    // The line-based marker is deliberately limited to ordinary path names.
    let names = root_entry_names(&legacy_vault);
    for name in &names {
      if matches!(name.as_str(), "." | ".." | ".git" | "library") {
        fail(&format!(
          "Docker: cannot migrate legacy vault: reserved root entry: {name}"
        ));
      }
      if name.contains('\n') {
        fail("Docker: cannot migrate legacy vault: a root entry contains a newline.");
      }
      let destination = root.join(name);
      if lexists(&destination) {
        fail(&format!(
          "Docker: cannot migrate legacy vault: destination already exists: {}",
          destination.display()
        ));
      }
    }
    let marker_tmp = PathBuf::from(format!("{}.tmp", marker.display()));
    let mut content = format!("{MIGRATION_ID}\n");
    for name in &names {
      content.push_str(name);
      content.push('\n');
    }
    let written = {
      let mut options = fs::OpenOptions::new();
      options.write(true).create(true).truncate(true).mode(0o600);
      options.open(&marker_tmp).and_then(|mut file| {
        use std::io::Write as _;
        file.write_all(content.as_bytes())
      })
    };
    if written.is_err() {
      std::process::exit(1);
    }
    move_entry(&marker_tmp, &marker);
  }

  if root_entry_names(root)
    .into_iter()
    .filter(|name| name != ".git" && name != "library")
    .any(|name| is_symlink(&root.join(&name)))
  {
    fail("Docker: cannot resume legacy vault migration with a symlink at the root.");
  }
  if is_symlink(&legacy_vault) {
    fail(&format!(
      "Docker: cannot resume legacy vault migration: {} is a symlink.",
      legacy_vault.display()
    ));
  }
  let marker_names: Vec<String> = read_lines(&marker).into_iter().skip(1).collect();
  for name in root_entry_names(root) {
    if name == ".git" || name == "library" {
      continue;
    }
    if !marker_names.iter().any(|recorded| recorded == &name) {
      fail(&format!(
        "Docker: cannot resume legacy vault migration: unexpected root entry: {}",
        root.join(&name).display()
      ));
    }
  }

  // Resume only children recorded before the first move. A destination
  // already present alongside its source is ambiguous and stops
  // without overwriting.
  for name in &marker_names {
    if name.is_empty() {
      continue;
    }
    if name.contains('/') || matches!(name.as_str(), "." | ".." | ".git" | "library") {
      fail("Docker: cannot resume legacy vault migration: invalid marker entry.");
    }
    let source = legacy_vault.join(name);
    let destination = root.join(name);
    let source_exists = lexists(&source);
    let destination_exists = lexists(&destination);
    if source_exists && destination_exists {
      fail(&format!(
        "Docker: cannot resume legacy vault migration: source and destination both exist for {name}."
      ));
    }
    if source_exists && contains_symlink(&source) {
      fail(&format!(
        "Docker: cannot resume legacy vault migration: source contains symlinks: {}.",
        source.display()
      ));
    }
    if destination_exists && contains_symlink(&destination) {
      fail(&format!(
        "Docker: cannot resume legacy vault migration: destination contains symlinks: {}.",
        destination.display()
      ));
    }
    if source_exists {
      move_entry(&source, &destination);
    } else if !destination_exists {
      fail(&format!(
        "Docker: cannot resume legacy vault migration: both source and destination are missing for {name}."
      ));
    }
  }
  if legacy_vault.is_dir()
    && let Err(error) = fs::remove_dir(&legacy_vault)
  {
    eprintln!("{error}");
    std::process::exit(1);
  }

  run_checked(&[
    "git".to_owned(),
    "-C".to_owned(),
    root.to_string_lossy().into_owned(),
    "add".to_owned(),
    "-A".to_owned(),
  ]);
  let head_tree = git_capture(root, &["rev-parse", "HEAD^{tree}"]);
  let index_tree = git_capture(root, &["write-tree"]);
  if head_tree != index_tree {
    run_checked(&[
      "git".to_owned(),
      "-C".to_owned(),
      root.to_string_lossy().into_owned(),
      "-c".to_owned(),
      format!("user.name={}", git_user_name()),
      "-c".to_owned(),
      format!("user.email={}", git_user_email()),
      "commit".to_owned(),
      "-m".to_owned(),
      "Migrate Docker vault root to notes".to_owned(),
    ]);
  }
  if let Err(error) = fs::remove_file(&marker) {
    eprintln!("{error}");
    std::process::exit(1);
  }
}

fn copy_tree_contents(source: &Path, destination: &Path) {
  let entries = match fs::read_dir(source) {
    Ok(entries) => entries,
    Err(error) => {
      eprintln!("{error}");
      std::process::exit(1);
    }
  };
  for entry in entries.flatten() {
    let from = entry.path();
    let to = destination.join(entry.file_name());
    let Ok(meta) = fs::symlink_metadata(&from) else {
      continue;
    };
    let result = if meta.file_type().is_symlink() {
      match fs::read_link(&from) {
        Ok(target) => {
          #[cfg(unix)]
          {
            std::os::unix::fs::symlink(&target, &to)
          }
          #[cfg(not(unix))]
          {
            fs::write(&to, target.as_os_str().as_encoded_bytes())
          }
        }
        Err(error) => Err(error),
      }
    } else if meta.is_dir() {
      fs::create_dir(&to).and_then(|()| {
        copy_tree_contents(&from, &to);
        fs::set_permissions(&to, meta.permissions())
      })
    } else if meta.is_file() {
      fs::copy(&from, &to)
        .map(|_| ())
        .and_then(|()| fs::set_permissions(&to, meta.permissions()))
    } else {
      Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "unsupported file type in seed",
      ))
    };
    if let Err(error) = result {
      eprintln!("{error}");
      std::process::exit(1);
    }
  }
}

fn establish_environment(root: &Path, cache: &Path, python: &Path) -> PathBuf {
  for dir in [root, Path::new("/state"), cache] {
    if let Err(error) = fs::create_dir_all(dir) {
      eprintln!("{error}");
      std::process::exit(1);
    }
  }
  migrate_legacy_vault_layout(root);

  let vault_is_empty = if root.is_dir() {
    fs::read_dir(root).map_or(true, |mut entries| entries.next().is_none())
  } else {
    true
  };
  let git_initialized = root.join(".git").is_dir() && git_verify_head(root);

  if vault_is_empty && !git_initialized {
    if let Err(error) = fs::create_dir_all(root) {
      eprintln!("{error}");
      std::process::exit(1);
    }
    copy_tree_contents(Path::new("/seed/notes"), root);
  }

  let root_arg = root.to_string_lossy().into_owned();
  if !git_initialized {
    run_checked(&["git".to_owned(), "-C".to_owned(), root_arg.clone(), "init".to_owned()]);
    run_checked(&[
      "git".to_owned(),
      "-C".to_owned(),
      root_arg.clone(),
      "config".to_owned(),
      "user.name".to_owned(),
      git_user_name(),
    ]);
    run_checked(&[
      "git".to_owned(),
      "-C".to_owned(),
      root_arg.clone(),
      "config".to_owned(),
      "user.email".to_owned(),
      git_user_email(),
    ]);
  }
  if git_head_empty(root) {
    run_checked(&[
      "git".to_owned(),
      "-C".to_owned(),
      root_arg.clone(),
      "add".to_owned(),
      ".".to_owned(),
    ]);
  }
  if git_head_empty(root) {
    run_checked(&[
      "git".to_owned(),
      "-C".to_owned(),
      root_arg,
      "-c".to_owned(),
      format!("user.name={}", git_user_name()),
      "-c".to_owned(),
      format!("user.email={}", git_user_email()),
      "commit".to_owned(),
      "-m".to_owned(),
      "Initialize Docker sample vault".to_owned(),
    ]);
  }

  let venv_root = python.parent().and_then(Path::parent).map_or_default(Path::to_path_buf);
  let lib_dir = venv_root.join("lib");
  let mut python_dirs: Vec<PathBuf> = Vec::new();
  if let Ok(entries) = fs::read_dir(&lib_dir) {
    for entry in entries.flatten() {
      let name = entry.file_name().to_string_lossy().into_owned();
      if name.starts_with("python") && entry.path().is_dir() {
        python_dirs.push(entry.path());
      }
    }
  }
  python_dirs.sort();
  let mut discovered: Option<PathBuf> = None;
  for python_dir in &python_dirs {
    let site_packages = python_dir.join("site-packages");
    if site_packages.join("backend").is_dir() {
      discovered = Some(site_packages);
      break;
    }
  }
  let Some(discovered) = discovered else {
    fail(&format!(
      "Docker: cannot locate the installed backend package under {}.",
      venv_root.display()
    ));
  };
  discovered
}

fn execute_process(exports: &[(&str, &str)]) -> ! {
  let bwrap = Path::new("/usr/bin/bwrap");
  let executable = bwrap.is_file() && fs::metadata(bwrap).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0);
  if executable {
    let probe = Command::new(bwrap)
      .args([
        "--unshare-pid",
        "--unshare-net",
        "--die-with-parent",
        "--ro-bind",
        "/",
        "/",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--",
        "/usr/bin/true",
      ])
      .stdin(Stdio::null())
      .stderr(Stdio::null())
      .status();
    match probe {
      Ok(status) if status.success() => {
        println!("Docker: Bubblewrap PID and network isolation available.");
      }
      _ => {
        eprintln!("Docker: Bubblewrap PID and network isolation unavailable; Vault Search will fail.");
      }
    }
  } else {
    eprintln!("Docker: Bubblewrap unavailable; Vault Search cannot prepare an isolated index.");
  }

  #[cfg(unix)]
  {
    use std::os::unix::process::CommandExt;
    let mut command = Command::new("/usr/local/bin/app");
    command.args(["--open", "--headless"]).envs(exports.iter().copied());
    let error = command.exec();
    eprintln!("{error}");
    std::process::exit(127);
  }
  #[cfg(not(unix))]
  {
    let mut command = Command::new("/usr/local/bin/app");
    command.args(["--open", "--headless"]).envs(exports.iter().copied());
    match command.status() {
      Ok(status) => std::process::exit(status.code().unwrap_or(1)),
      Err(error) => {
        eprintln!("{error}");
        std::process::exit(127);
      }
    }
  }
}

fn main() -> ExitCode {
  let root_value = env_or("APP_VAULT_ROOT", "/notes");
  let state_dir_value = env_or("APP_VAULT_STATE_DIR", "/state/vault-index");
  let cache_value = env_or("PRJ_CACHE", "/state/cache");
  let python_value = env_or("NOTEDISCOVERY_PYTHON", "/opt/app/venv/bin/python");

  let root = PathBuf::from(&root_value);
  let cache = PathBuf::from(&cache_value);
  let python = PathBuf::from(&python_value);
  let discovered = establish_environment(&root, &cache, &python);
  let discovered_value = discovered.to_string_lossy().into_owned();
  // The shell version exported these for the app; passing them on the
  // exec command keeps the same environment without mutating ours.
  let exports: [(&str, &str); 5] = [
    ("APP_VAULT_ROOT", root_value.as_str()),
    ("APP_VAULT_STATE_DIR", state_dir_value.as_str()),
    ("PRJ_CACHE", cache_value.as_str()),
    ("NOTEDISCOVERY_PYTHON", python_value.as_str()),
    ("NOTEDISCOVERY_SRC", discovered_value.as_str()),
  ];
  execute_process(&exports)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn detects_unborn_and_committed_head() {
    let dir = std::env::temp_dir().join(format!("app-docker-head-{}", std::process::id()));
    fs::create_dir(&dir).expect("create test directory");
    assert!(Command::new("git").arg("init").arg(&dir).status().unwrap().success());
    assert!(git_head_empty(&dir));
    assert!(
      Command::new("git")
        .arg("-C")
        .arg(&dir)
        .args([
          "-c",
          "user.name=Test",
          "-c",
          "user.email=test@example.invalid",
          "commit",
          "--allow-empty",
          "-m",
          "test"
        ])
        .status()
        .unwrap()
        .success()
    );
    assert!(!git_head_empty(&dir));
    fs::remove_dir_all(dir).expect("remove test directory");
  }
}
