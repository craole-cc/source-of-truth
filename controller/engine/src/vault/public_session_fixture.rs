//! Rust fixture builders for the ignored public-session host-integration
//! tests.
//!
//! These are the in-process ports of the former Python fixture builders
//! (`tests/prepare-public-session-preparation-fixture.py` and
//! `tests/prepare-public-session-client-fixture.py` together with the shared
//! helpers of `tests/public-session-helper-guarded-probe.py`), deleted per
//! the owner directive to remove all local Python code. Every file written,
//! Git command run, marker string, and digest input is byte-for-byte the
//! contract those scripts produced, so the Rust preparation chain, helper
//! launch, and verifier consume identical fixtures. The namespace preflight
//! runs the `namespace-preflight` role of `supervisor-fixtures` under
//! `unshare(1)` instead of a Python snippet.

use {
  super::{
    public_session_helper::{
      self,
      Root,
    },
    public_session_prepare::write_state_receipt,
  },
  crate::__internal::prelude::*,
  std::{
    collections::BTreeMap,
    fs,
    os::{
      fd::AsRawFd,
      unix::fs::PermissionsExt,
    },
    process::{
      Command,
      Stdio,
    },
  },
};

pub(super) const PUBLIC_NOTE: &str = "synthetic-public-note.md";
pub(super) const PRIVATE_NOTE: &str = "skills/private-companion.md";

fn fixture_error(detail: impl Into<String>) -> String {
  detail.into()
}

/// Resolves a required executable through PATH and requires it to live in the
/// Nix store, exactly like the Python probe's `resolve_executable`.
fn resolve_executable(name: &str) -> std::result::Result<PathBuf, String> {
  let path_os = configuration::external_os("PATH").ok_or_else(|| fixture_error("PATH is not set"))?;
  let found = split_paths(&path_os)
    .map(|directory| directory.join(name))
    .find(|candidate| candidate.is_file())
    .ok_or_else(|| fixture_error(format!("required executable is unavailable: {name}")))?;
  let path = found
    .canonicalize()
    .map_err(|error| fixture_error(format!("could not resolve {name}: {error}")))?;
  let metadata = fs::metadata(&path).map_err(|error| fixture_error(format!("could not stat {name}: {error}")))?;
  if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
    return Err(fixture_error(format!(
      "required executable is not a regular executable: {}",
      path.display()
    )));
  }
  let in_store = path
    .ancestors()
    .nth(3)
    .is_some_and(|ancestor| ancestor == Path::new("/nix/store"));
  if !in_store {
    return Err(fixture_error(format!(
      "required executable is outside the Nix store: {}",
      path.display()
    )));
  }
  Ok(path)
}

/// The Nix system string for the running architecture.
fn current_nix_system() -> std::result::Result<String, String> {
  let arch = match std::env::consts::ARCH {
    "x86_64" => "x86_64",
    "aarch64" => "aarch64",
    other => {
      return Err(fixture_error(format!(
        "unsupported host for pinned Nix outputs: {other}"
      )));
    }
  };
  if !cfg!(target_os = "linux") {
    return Err(fixture_error("unsupported host for pinned Nix outputs"));
  }
  Ok(format!("{arch}-linux"))
}

/// Runs one bounded command and captures (status, stdout, stderr), the Rust
/// shape of the probe's `run_bounded`.
fn run_bounded(argv: &[String], timeout: Duration) -> std::result::Result<(i32, Vec<u8>, Vec<u8>), String> {
  let (program, arguments) = argv
    .split_first()
    .ok_or_else(|| fixture_error("bounded command needs a program"))?;
  let mut child = Command::new(program)
    .args(arguments)
    .env_clear()
    .env("PATH", "/run/current-system/sw/bin:/usr/bin:/bin")
    .env("LANG", "C")
    .env("LC_ALL", "C")
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(|error| fixture_error(format!("could not start {program}: {error}")))?;
  let deadline = Instant::now() + timeout;
  loop {
    match child.try_wait() {
      Ok(Some(_)) => break,
      Ok(None) => {
        if Instant::now() >= deadline {
          let _ = child.kill();
          let _ = child.wait();
          return Err(fixture_error(format!(
            "command exceeded its {}-second deadline: {argv:?}",
            timeout.as_secs()
          )));
        }
        std::thread::sleep(Duration::from_millis(10));
      }
      Err(error) => {
        return Err(fixture_error(format!("could not wait for {program}: {error}")));
      }
    }
  }
  let output = child
    .wait_with_output()
    .map_err(|error| fixture_error(format!("could not collect {program}: {error}")))?;
  Ok((output.status.code().unwrap_or(-1), output.stdout, output.stderr))
}

fn run_checked(argv: &[String], timeout: Duration) -> std::result::Result<Vec<u8>, String> {
  let (status, stdout, stderr) = run_bounded(argv, timeout)?;
  if status != 0 {
    return Err(fixture_error(format!(
      "command failed ({status}): {} {}",
      String::from_utf8_lossy(&stdout),
      String::from_utf8_lossy(&stderr)
    )));
  }
  Ok(stdout)
}

fn nix_output(attribute: &str, nix: &Path) -> std::result::Result<PathBuf, String> {
  let (status, stdout, stderr) = run_bounded(
    &[
      nix.to_string_lossy().into_owned(),
      "eval".to_owned(),
      "--raw".to_owned(),
      attribute.to_owned(),
    ],
    Duration::from_secs(120),
  )?;
  if status != 0 {
    return Err(fixture_error(format!(
      "could not evaluate pinned flake output {attribute}: {}",
      String::from_utf8_lossy(&stderr)
    )));
  }
  let text = String::from_utf8(stdout).map_err(|error| fixture_error(format!("flake output is not UTF-8: {error}")))?;
  Path::new(text.trim())
    .canonicalize()
    .map_err(|error| fixture_error(format!("pinned output is not real: {error}")))
}

/// The realized store path of one pinned flake package for THIS host.
pub(super) fn pinned_output(package: &str, nix: &Path) -> std::result::Result<PathBuf, String> {
  nix_output(&format!(".#packages.{}.{package}.outPath", current_nix_system()?), nix)
}

/// The namespace descriptors the preflight proves are real namespaces owned
/// by the calling user namespace, exactly like the probe's `namespace_fds`.
fn namespace_fds() -> std::result::Result<(fs::File, fs::File), String> {
  use std::os::unix::fs::MetadataExt as _;
  let mount_fd =
    fs::File::open("/proc/self/ns/mnt").map_err(|_| fixture_error("could not open the mount namespace descriptor"))?;
  let user_fd =
    fs::File::open("/proc/self/ns/user").map_err(|_| fixture_error("could not open the user namespace descriptor"))?;
  if syscalls::namespace_type(mount_fd.as_raw_fd())
    .map_err(|error| fixture_error(format!("namespace type probe failed: {error}")))?
    != syscalls::CLONE_NEWNS
  {
    return Err(fixture_error("parent mount descriptor is not a mount namespace"));
  }
  if syscalls::namespace_type(user_fd.as_raw_fd())
    .map_err(|error| fixture_error(format!("namespace type probe failed: {error}")))?
    != syscalls::CLONE_NEWUSER
  {
    return Err(fixture_error("parent user descriptor is not a user namespace"));
  }
  let owner_fd = syscalls::namespace_owner_userns(mount_fd.as_raw_fd())
    .map_err(|error| fixture_error(format!("could not resolve the mount namespace owner: {error}")))?;
  let owner_stat = fs::File::from(owner_fd)
    .metadata()
    .map_err(|error| fixture_error(format!("could not stat namespace owner: {error}")))?;
  let user_stat = user_fd
    .metadata()
    .map_err(|error| fixture_error(format!("could not stat user namespace: {error}")))?;
  if (owner_stat.dev(), owner_stat.ino()) != (user_stat.dev(), user_stat.ino()) {
    return Err(fixture_error("parent mount namespace owner does not match user FD"));
  }
  Ok((mount_fd, user_fd))
}

/// Runs the fixed unshare preflight with the fixtures bin's
/// `namespace-preflight` role. Returns Ok(false) only for the recognized
/// kernel capability rejection (the historical SKIP path).
#[allow(clippy::too_many_arguments)] // preflight proves several descriptors and the operator ids
fn namespace_preflight(
  unshare: &Path,
  mount_fd: &fs::File,
  user_fd: &fs::File,
  operator_user: u32,
  operator_group: u32,
) -> std::result::Result<bool, String> {
  let role_directory = std::env::temp_dir().join(format!("sot namespace preflight {}", std::process::id()));
  fs::create_dir_all(&role_directory)
    .map_err(|error| fixture_error(format!("could not create role directory: {error}")))?;
  let role = role_directory.join("namespace-preflight");
  let source = super::process_entry::locate_sibling_bin("supervisor-fixtures")?;
  fs::hard_link(&source, &role)
    .or_else(|_| fs::copy(&source, &role).map(|_| ()))
    .map_err(|error| fixture_error(format!("could not install preflight role: {error}")))?;
  let mount_raw = mount_fd.as_raw_fd();
  let user_raw = user_fd.as_raw_fd();
  let mount_was =
    syscalls::get_inheritable(mount_raw).map_err(|error| fixture_error(format!("descriptor probe failed: {error}")))?;
  let user_was =
    syscalls::get_inheritable(user_raw).map_err(|error| fixture_error(format!("descriptor probe failed: {error}")))?;
  for fd in [mount_raw, user_raw] {
    syscalls::set_inheritable(fd, true)
      .map_err(|error| fixture_error(format!("descriptor inheritance failed: {error}")))?;
  }
  let argv = vec![
    unshare.to_string_lossy().into_owned(),
    "--user".to_owned(),
    "--map-root-user".to_owned(),
    "--mount".to_owned(),
    "--propagation".to_owned(),
    "private".to_owned(),
    "--".to_owned(),
    role.to_string_lossy().into_owned(),
    mount_raw.to_string(),
    user_raw.to_string(),
    operator_user.to_string(),
    operator_group.to_string(),
  ];
  let outcome = run_bounded(&argv, Duration::from_secs(15));
  let _ = syscalls::set_inheritable(mount_raw, mount_was);
  let _ = syscalls::set_inheritable(user_raw, user_was);
  let _ = fs::remove_dir_all(&role_directory);
  let (status, stdout, stderr) = outcome?;
  if status == 0 && String::from_utf8_lossy(&stdout).trim() == "NAMESPACE_PREFLIGHT_OK" {
    return Ok(true);
  }
  if String::from_utf8_lossy(&stdout).contains("NAMESPACE_PREFLIGHT_OK") {
    return Err(fixture_error(format!(
      "namespace preflight assertions failed: {}",
      String::from_utf8_lossy(&stderr)
    )));
  }
  let detail = String::from_utf8_lossy(&stderr);
  let trimmed = detail.trim();
  if status != 0
    && String::from_utf8_lossy(&stdout).trim().is_empty()
    && (trimmed == "unshare: unshare failed: Operation not permitted"
      || trimmed == "unshare: unshare failed: Permission denied")
  {
    eprintln!("SKIP: kernel rejected no-mount namespace preflight: {trimmed}");
    return Ok(false);
  }
  if status != 0 {
    return Err(fixture_error(format!(
      "namespace preflight failed unexpectedly: {}{}",
      String::from_utf8_lossy(&stdout),
      detail
    )));
  }
  Err(fixture_error(format!(
    "namespace preflight returned unexpected output: {stdout:?}"
  )))
}

fn set_mode(path: &Path, mode: u32) -> std::result::Result<(), String> {
  fs::set_permissions(path, fs::Permissions::from_mode(mode))
    .map_err(|error| fixture_error(format!("could not set mode on {}: {error}", path.display())))
}

fn create_dir_private(path: &Path) -> std::result::Result<(), String> {
  fs::create_dir_all(path).map_err(|error| fixture_error(format!("could not create {}: {error}", path.display())))?;
  set_mode(path, 0o700)
}

fn write_note(path: &Path, body: &str) -> std::result::Result<(), String> {
  if let Some(parent) = path.parent() {
    fs::create_dir_all(parent).map_err(|error| fixture_error(format!("could not create note parent: {error}")))?;
  }
  fs::write(path, body).map_err(|error| fixture_error(format!("could not write {}: {error}", path.display())))
}

fn copy_tree(from: &Path, to: &Path) -> std::result::Result<(), String> {
  fs::create_dir_all(to).map_err(|error| fixture_error(format!("could not create tree target: {error}")))?;
  for entry in fs::read_dir(from).map_err(|error| fixture_error(format!("could not read tree source: {error}")))? {
    let entry = entry.map_err(|error| fixture_error(format!("tree entry failed: {error}")))?;
    let target = to.join(entry.file_name());
    let metadata = entry
      .metadata()
      .map_err(|error| fixture_error(format!("tree metadata failed: {error}")))?;
    if metadata.is_dir() {
      copy_tree(&entry.path(), &target)?;
    } else {
      fs::copy(entry.path(), &target).map_err(|error| fixture_error(format!("tree copy failed: {error}")))?;
    }
  }
  Ok(())
}

/// The probe's `create_public_snapshot`: writes the synthetic vault, commits
/// it, and copies the public tree into the source and mirror roots. Returns
/// the commit id.
fn create_public_snapshot(
  git: &Path,
  repository: &Path,
  source_root: &Path,
  mirror_root: &Path,
  public_marker: &str,
  private_marker: &str,
  include_skill: bool,
) -> std::result::Result<String, String> {
  let vault = repository.join("library");
  let public = vault.join("public");
  let private = vault.join("private");
  fs::create_dir_all(&public).map_err(|error| fixture_error(format!("could not create public vault: {error}")))?;
  fs::create_dir_all(private.join("skills"))
    .map_err(|error| fixture_error(format!("could not create private vault: {error}")))?;
  write_note(
    &public.join(PUBLIC_NOTE),
    &format!(
      "---\npermalink: sot-fixtures/synthetic-public-note\nid: synthetic-public-note\ntype: note\nvisibility: public\n---\n\n# Synthetic Public Note\n\nPublic marker: {public_marker}\n"
    ),
  )?;
  write_note(
    &private.join(PRIVATE_NOTE),
    &format!(
      "---\nid: skill-private-companion\ntype: skill\ntitle: Synthetic Private Companion\ncreated: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\nvisibility: private\nlifecycle: active\nstatus: active\ndescription: Synthetic private companion.\ntools: []\nagents: [pi, claude]\nsecrets: []\nversion: 1\ntags: []\n---\n\n{private_marker}\n"
    ),
  )?;
  if include_skill {
    write_note(
      &public.join("rules/synthetic.md"),
      "---\nid: rule-synthetic\ntype: rule\ntitle: Synthetic Rule\ncreated: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: active\ntags: []\nversion: 1\nscope: {projects: [sample-project], languages: [rust]}\nsummary: Synthetic scoped rule.\n---\n\nSynthetic rule body.\n",
    )?;
    write_note(
      &public.join("skills/synthetic.md"),
      "---\nid: skill-synthetic\ntype: skill\ntitle: Synthetic Skill\ncreated: \"2026-12-03\"\nmodified: \"2026-12-03\"\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: active\nstatus: active\ndescription: Synthetic fixture skill.\ntools: []\nagents: [pi, claude]\nsecrets: []\ncompanion: skill-private-companion\nversion: 1\ntags: []\n---\n\nSynthetic skill body.\n",
    )?;
    let bundle = public.join("skills/synthetic-bundle");
    fs::create_dir_all(bundle.join("references"))
      .map_err(|error| fixture_error(format!("could not create bundle tree: {error}")))?;
    write_note(&bundle.join("SKILL.md"), &synthetic_bundle_skill_md())?;
    write_note(
      &bundle.join("references/guide.md"),
      "---\nid: guide-synthetic-bundle\ntype: note\nvisibility: public\n---\n\nSynthetic sidecar content.\n",
    )?;
  }
  let git_text = git.to_string_lossy().into_owned();
  let repository_text = repository.to_string_lossy().into_owned();
  run_checked(
    &[
      git_text.clone(),
      "-C".to_owned(),
      repository_text.clone(),
      "init".to_owned(),
      "--quiet".to_owned(),
    ],
    Duration::from_secs(20),
  )?;
  run_checked(
    &[
      git_text.clone(),
      "-C".to_owned(),
      repository_text.clone(),
      "add".to_owned(),
      "library".to_owned(),
    ],
    Duration::from_secs(20),
  )?;
  run_checked(
    &[
      git_text.clone(),
      "-C".to_owned(),
      repository_text.clone(),
      "-c".to_owned(),
      "user.name=Synthetic Public Probe".to_owned(),
      "-c".to_owned(),
      "user.email=public-probe@example.invalid".to_owned(),
      "commit".to_owned(),
      "--quiet".to_owned(),
      "-m".to_owned(),
      "synthetic public generation".to_owned(),
    ],
    Duration::from_secs(20),
  )?;
  let commit = run_checked(
    &[
      git_text,
      "-C".to_owned(),
      repository_text,
      "rev-parse".to_owned(),
      "HEAD".to_owned(),
    ],
    Duration::from_secs(20),
  )?;
  let commit = String::from_utf8(commit)
    .map_err(|error| fixture_error(format!("commit id is not UTF-8: {error}")))?
    .trim()
    .to_owned();
  copy_tree(&public, &source_root.join("public"))?;
  copy_tree(&public, &mirror_root.join("public"))?;
  Ok(commit)
}

/// The Rust verifier process invocation that replaces the probe's
/// `verify_public_snapshot` (which spawned the Python verifier): same argv,
/// same scrubbed environment, the verifier bin in place of interpreter+script.
#[allow(clippy::too_many_arguments)] // mirrors the probe's invocation arguments
fn verify_public_snapshot(
  git: &Path,
  repository: &Path,
  commit: &str,
  source_root: &Path,
  mirror_root: &Path,
  manifest: &Path,
  write_manifest: bool,
  prepared_project: &str,
) -> std::result::Result<(), String> {
  let verifier = super::process_entry::locate_sibling_bin("public-verifier")?;
  let git_directory = git
    .parent()
    .ok_or_else(|| fixture_error("Git executable has no parent directory"))?;
  let mut command = Command::new(&verifier);
  command
    .env_clear()
    .env("PATH", git_directory)
    .env("LANG", "C")
    .env("LC_ALL", "C")
    .env("GIT_TERMINAL_PROMPT", "0")
    .current_dir(repository)
    .arg(repository)
    .arg(commit)
    .arg("library")
    .arg(source_root)
    .arg(mirror_root)
    .arg("--prepared-shape")
    .arg("--prepared-project")
    .arg(prepared_project);
  if write_manifest {
    command.arg("--manifest-out").arg(manifest);
  } else {
    command.arg("--verify-manifest").arg(manifest);
  }
  let argv_display = format!("{command:?}");
  let output = command
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(|error| fixture_error(format!("could not start verifier fixture: {error}")))?
    .wait_with_output()
    .map_err(|error| fixture_error(format!("could not collect verifier fixture: {error}")))?;
  if !output.status.success() {
    return Err(fixture_error(format!(
      "verifier fixture failed ({status}): {}{} [{argv_display}]",
      String::from_utf8_lossy(&output.stdout),
      String::from_utf8_lossy(&output.stderr),
      status = output.status
    )));
  }
  Ok(())
}

fn sha256_hex(bytes: &[u8]) -> String {
  use sha2::Digest as _;
  let digest = sha2::Sha256::digest(bytes);
  let mut output = String::with_capacity(64);
  for byte in digest {
    use std::fmt::Write as _;
    let _ = write!(output, "{byte:02x}");
  }
  output
}

fn string_path(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

/// Enumerates the pinned runtime closure and writes the store-paths manifest.
fn write_closure_manifest(
  nix: &Path,
  config_dir: &Path,
  runtime: &Path,
  model_cache: &Path,
  bubblewrap: &Path,
) -> std::result::Result<(PathBuf, Vec<PathBuf>), String> {
  let bubblewrap_root = bubblewrap
    .parent()
    .and_then(Path::parent)
    .ok_or_else(|| fixture_error("Bubblewrap executable has no store package root"))?;
  let stdout = run_checked(
    &[
      nix.to_string_lossy().into_owned(),
      "path-info".to_owned(),
      "--recursive".to_owned(),
      runtime.to_string_lossy().into_owned(),
      model_cache.to_string_lossy().into_owned(),
      bubblewrap_root.to_string_lossy().into_owned(),
    ],
    Duration::from_secs(60),
  )?;
  let text =
    String::from_utf8(stdout).map_err(|error| fixture_error(format!("closure output is not UTF-8: {error}")))?;
  let mut closure: Vec<PathBuf> = text
    .lines()
    .map(PathBuf::from)
    .collect::<std::collections::BTreeSet<_>>()
    .into_iter()
    .collect();
  closure.sort();
  if closure.is_empty()
    || closure
      .iter()
      .any(|path| path.parent() != Some(Path::new("/nix/store")))
  {
    return Err(fixture_error("runtime closure has paths outside /nix/store"));
  }
  let manifest = config_dir.join("store-paths");
  let mut body = String::new();
  for path in &closure {
    body.push_str(&path.to_string_lossy());
    body.push('\n');
  }
  fs::write(&manifest, body).map_err(|error| fixture_error(format!("could not write closure manifest: {error}")))?;
  Ok((manifest, closure))
}

fn write_launcher(generation: &Path) -> std::result::Result<(), String> {
  let launcher = generation.join("serve-mcp.sh");
  fs::write(&launcher, "#!/bin/sh\nexit 0\n")
    .map_err(|error| fixture_error(format!("could not write launcher: {error}")))?;
  set_mode(&launcher, 0o700)
}

fn replace_marker(note: &Path, old: &str, new: &str) -> std::result::Result<(), String> {
  let body = fs::read_to_string(note).map_err(|error| fixture_error(format!("could not read note: {error}")))?;
  fs::write(note, body.replace(old, new)).map_err(|error| fixture_error(format!("could not rewrite note: {error}")))
}

/// The preparation builder's `refresh_inputs`: a second synthetic generation
/// with refreshed canary markers.
fn refresh_inputs(
  base: &Path,
  first: &serde_json::Map<String, Value>,
  git: &Path,
) -> std::result::Result<Value, String> {
  let repository = PathBuf::from(first["repository"].as_str().expect("repository field"));
  let public_marker = "REFRESH_PUBLIC_CANARY_f42e194577d65397b12c";
  let private_marker = "REFRESH_PRIVATE_CANARY_e35aa666386658235e1d";
  let old_public = first["public_marker"].as_str().expect("public marker");
  let old_private = first["private_marker"].as_str().expect("private marker");
  replace_marker(
    &repository.join("library/public").join(PUBLIC_NOTE),
    old_public,
    public_marker,
  )?;
  replace_marker(
    &repository.join("library/private").join(PRIVATE_NOTE),
    old_private,
    private_marker,
  )?;
  let repository_text = repository.to_string_lossy().into_owned();
  run_checked(
    &[
      git.to_string_lossy().into_owned(),
      "-C".to_owned(),
      repository_text.clone(),
      "-c".to_owned(),
      "user.name=Synthetic Public Probe".to_owned(),
      "-c".to_owned(),
      "user.email=public-probe@example.invalid".to_owned(),
      "commit".to_owned(),
      "--quiet".to_owned(),
      "--all".to_owned(),
      "-m".to_owned(),
      "second synthetic public generation".to_owned(),
    ],
    Duration::from_secs(20),
  )?;
  let commit = run_checked(
    &[
      git.to_string_lossy().into_owned(),
      "-C".to_owned(),
      repository_text,
      "rev-parse".to_owned(),
      "HEAD".to_owned(),
    ],
    Duration::from_secs(20),
  )?;
  let commit = String::from_utf8(commit)
    .map_err(|error| fixture_error(format!("refresh commit is not UTF-8: {error}")))?
    .trim()
    .to_owned();
  let snapshot_state = PathBuf::from(first["snapshot_state"].as_str().expect("snapshot state"));
  let generation = snapshot_state.join(format!("source-of-truth-memory.{commit}"));
  let source = generation.join("source/library");
  let mirror = base.join("refresh-mirror");
  let state = base.join("refresh-state");
  create_dir_private(&state)?;
  copy_tree(&repository.join("library/public"), &source.join("public"))?;
  copy_tree(&repository.join("library/public"), &mirror.join("public"))?;
  write_note(&generation.join("snapshot.commit"), &format!("{commit}\n"))?;
  write_launcher(&generation)?;
  let config_dir = PathBuf::from(first["config"].as_str().expect("config"))
    .parent()
    .expect("config dir")
    .to_path_buf();
  let manifest = config_dir.join("refresh-tree.manifest.json");
  verify_public_snapshot(
    git,
    &repository,
    &commit,
    &source,
    &mirror,
    &manifest,
    true,
    "sot-public",
  )?;
  let mut refreshed = first.clone();
  for (key, value) in [
    ("commit", commit),
    ("source", string_path(&source)),
    ("mirror", string_path(&mirror)),
    ("state", string_path(&state)),
    ("manifest", string_path(&manifest)),
    ("config", string_path(&config_dir.join("refresh-runtime.json"))),
    ("public_marker", public_marker.to_owned()),
    ("private_marker", private_marker.to_owned()),
  ] {
    refreshed.insert(key.to_owned(), Value::String(value));
  }
  Ok(Value::Object(refreshed))
}

/// Builds the preparation fixture inputs in-process. Returns `None` only for
/// the recognized namespace-preflight rejection (the historical exit-77 SKIP).
pub(super) fn preparation_fixture(base: &Path, root: &Path, include_refresh: bool) -> Option<Value> {
  match build_preparation_fixture(base, root, include_refresh) {
    Ok(Some(fixture)) => Some(fixture),
    Ok(None) => None,
    Err(error) => panic!(
      "fixture builder failed: {error}. Retained fixture at {}",
      base.display()
    ),
  }
}

#[allow(clippy::too_many_lines)] // fixture assembly; one build sequence
fn build_preparation_fixture(
  base: &Path,
  root: &Path,
  include_refresh: bool,
) -> std::result::Result<Option<Value>, String> {
  if syscalls::effective_uid() == 0 || configuration::external_os("IN_NIX_SHELL").is_none() {
    return Err(fixture_error("run as an unprivileged user inside nix develop"));
  }
  let nix = resolve_executable("nix")?;
  let runtime = pinned_output("basic-memory-runtime-prototype", &nix)?;
  let model_cache = pinned_output("fastembed-model-cache-prototype", &nix)?;
  let bubblewrap = resolve_executable("bwrap")?;
  let unshare = resolve_executable("unshare")?;
  let mount = resolve_executable("mount")?;
  let umount = resolve_executable("umount")?;
  let git = resolve_executable("git")?;
  if !base.is_dir()
    || fs::read_dir(base)
      .map_err(|error| fixture_error(format!("could not inspect fixture root: {error}")))?
      .next()
      .is_some()
  {
    return Err(fixture_error("fixture root must exist and be empty"));
  }
  let (mount_fd, user_fd) = namespace_fds()?;
  if !namespace_preflight(
    &unshare,
    &mount_fd,
    &user_fd,
    syscalls::effective_uid(),
    syscalls::effective_gid(),
  )? {
    return Ok(None);
  }
  let runtime_python = runtime.join("bin/python");
  let runtime_python = runtime_python
    .canonicalize()
    .map_err(|error| fixture_error(format!("runtime python is not real: {error}")))?;
  let basic_memory = runtime.join("bin/basic-memory");
  let basic_memory = basic_memory
    .canonicalize()
    .map_err(|error| fixture_error(format!("basic memory is not real: {error}")))?;
  let repository = base.join("repository");
  let source_staging = base.join("source-staging");
  let mirror = base.join("mirror");
  let state = base.join("state");
  let config_dir = base.join("config");
  let snapshot_state = base.join("snapshot-state");
  let broker_state = base.join("broker-state");
  for directory in [
    &repository,
    &source_staging,
    &mirror,
    &state,
    &config_dir,
    &snapshot_state,
  ] {
    create_dir_private(directory)?;
  }
  let public_marker = "PREP_PUBLIC_CANARY_46fb37a1409a48bb9ff0";
  let private_marker = "PREP_PRIVATE_CANARY_343d3a98cce2485999e2";
  let commit = create_public_snapshot(
    &git,
    &repository,
    &source_staging,
    &mirror,
    public_marker,
    private_marker,
    true,
  )?;
  let generation = snapshot_state.join(format!("source-of-truth-memory.{commit}"));
  let source = generation.join("source/library");
  fs::create_dir_all(source.parent().expect("source parent"))
    .map_err(|error| fixture_error(format!("could not create generation source: {error}")))?;
  fs::rename(&source_staging, &source)
    .map_err(|error| fixture_error(format!("could not place generation source: {error}")))?;
  write_note(&generation.join("snapshot.commit"), &format!("{commit}\n"))?;
  write_launcher(&generation)?;
  let manifest = config_dir.join("public-tree.manifest.json");
  verify_public_snapshot(
    &git,
    &repository,
    &commit,
    &source,
    &mirror,
    &manifest,
    true,
    "sot-public",
  )?;
  let (closure, _closure_paths) = write_closure_manifest(&nix, &config_dir, &runtime, &model_cache, &bubblewrap)?;
  let config_path = config_dir.join("public-runtime.json");
  // The Python builder stored `ROOT` resolved; preparation refuses a
  // non-canonical resource root, so resolve it here too.
  let resource_root = root
    .canonicalize()
    .map_err(|error| fixture_error(format!("resource root is not real: {error}")))?;
  let mut first = serde_json::Map::new();
  for (key, value) in [
    ("repository", string_path(&repository)),
    ("source", string_path(&source)),
    ("mirror", string_path(&mirror)),
    ("manifest", string_path(&manifest)),
    ("commit", commit),
    ("state", string_path(&state)),
    ("resource_root", string_path(&resource_root)),
    ("runtime_python", string_path(&runtime_python)),
    ("git", string_path(&git)),
    ("unshare", string_path(&unshare)),
    ("bubblewrap", string_path(&bubblewrap)),
    ("basic_memory", string_path(&basic_memory)),
    ("model_cache", string_path(&model_cache)),
    ("mount", string_path(&mount)),
    ("umount", string_path(&umount)),
    ("closure", string_path(&closure)),
    ("config", string_path(&config_path)),
    ("snapshot_state", string_path(&snapshot_state)),
    ("broker_state", string_path(&broker_state)),
    ("public_marker", public_marker.to_owned()),
    ("private_marker", private_marker.to_owned()),
  ] {
    first.insert(key.to_owned(), Value::String(value));
  }
  let mut fixture = first.clone();
  if include_refresh {
    let refreshed = refresh_inputs(base, &first, &git)?;
    fixture.insert("refresh".to_owned(), refreshed);
  }
  Ok(Some(Value::Object(fixture)))
}

/// Builds the client fixture inputs in-process: pinned runtime, synthetic
/// generation, prepared Basic Memory state, sealed receipt, and the fixed
/// serving configuration the real Rust helper launches against.
pub(super) fn client_fixture(base: &Path, _root: &Path) -> Option<Value> {
  match build_client_fixture(base) {
    Ok(Some(fixture)) => Some(fixture),
    Ok(None) => None,
    Err(error) => panic!(
      "fixture preparation failed: {error}. Retained fixture at {}",
      base.display()
    ),
  }
}

#[allow(clippy::too_many_lines)] // fixture assembly; one build sequence
fn build_client_fixture(base: &Path) -> std::result::Result<Option<Value>, String> {
  if syscalls::effective_uid() == 0 {
    return Err(fixture_error(
      "run the real public-session fixture as an unprivileged user",
    ));
  }
  if configuration::external_os("IN_NIX_SHELL").is_none() {
    return Err(fixture_error("run the real public-session fixture in nix develop"));
  }
  let nix = resolve_executable("nix")?;
  let runtime = pinned_output("basic-memory-runtime-prototype", &nix)?;
  let model_cache = pinned_output("fastembed-model-cache-prototype", &nix)?;
  let bubblewrap = resolve_executable("bwrap")?;
  let unshare = resolve_executable("unshare")?;
  let mount = resolve_executable("mount")?;
  let umount = resolve_executable("umount")?;
  let git = resolve_executable("git")?;
  require_same_package(&[&mount, &umount], "util-linux-2.42.2-mount")?;
  require_same_package(&[&unshare], "util-linux-2.42.2-bin")?;
  require_same_package(&[&nix], "nix-2.35.6")?;
  let (bwrap_status, bwrap_stdout, bwrap_stderr) = run_bounded(
    &[bubblewrap.to_string_lossy().into_owned(), "--version".to_owned()],
    Duration::from_secs(10),
  )?;
  let mut version = bwrap_stdout;
  version.extend_from_slice(&bwrap_stderr);
  if bwrap_status != 0 || !String::from_utf8_lossy(&version).contains("0.11.2") {
    return Err(fixture_error("Bubblewrap is not the pinned 0.11.2 executable"));
  }
  let runtime_python = runtime
    .join("bin/python")
    .canonicalize()
    .map_err(|error| fixture_error(format!("runtime python is not real: {error}")))?;
  let basic_memory = runtime
    .join("bin/basic-memory")
    .canonicalize()
    .map_err(|error| fixture_error(format!("basic memory is not real: {error}")))?;
  let (closure_manifest_path, closure) =
    write_closure_manifest(&nix, &base.join("config"), &runtime, &model_cache, &bubblewrap).or_else(|_| {
      // The config directory does not exist yet on the first call site.
      create_dir_private(&base.join("config"))?;
      write_closure_manifest(&nix, &base.join("config"), &runtime, &model_cache, &bubblewrap)
    })?;
  let (mount_fd, user_fd) = namespace_fds()?;
  if !namespace_preflight(
    &unshare,
    &mount_fd,
    &user_fd,
    syscalls::effective_uid(),
    syscalls::effective_gid(),
  )? {
    return Ok(None);
  }
  if !base.is_dir()
    || fs::read_dir(base)
      .map_err(|error| fixture_error(format!("could not inspect fixture root: {error}")))?
      .next()
      .is_some()
  {
    return Err(fixture_error("Rust fixture root must already exist and be empty"));
  }
  let repository = base.join("repository");
  let source = base.join("source");
  let mirror = base.join("mirror");
  let state = base.join("state");
  let config_dir = base.join("config");
  for directory in [&repository, &source, &mirror, &state, &config_dir] {
    create_dir_private(directory)?;
  }
  let _ = &closure_manifest_path;
  let closure_manifest = config_dir.join("store-paths");
  // Rewrite the closure manifest inside the final config directory (the
  // first enumeration above ran against a not-yet-created directory).
  let mut body = String::new();
  for path in &closure {
    body.push_str(&path.to_string_lossy());
    body.push('\n');
  }
  fs::write(&closure_manifest, body)
    .map_err(|error| fixture_error(format!("could not write closure manifest: {error}")))?;
  let closure_digest = sha256_hex(
    &fs::read(&closure_manifest).map_err(|error| fixture_error(format!("could not read closure manifest: {error}")))?,
  );
  let public_marker = "RUST_PUBLIC_MCP_CANARY_4d85d86258b744509e90";
  let private_marker = "RUST_PRIVATE_COMPANION_CANARY_2509ff78c0d64f7480dd";
  let commit = create_public_snapshot(
    &git,
    &repository,
    &source,
    &mirror,
    public_marker,
    private_marker,
    false,
  )?;
  let manifest = config_dir.join("public-tree.manifest.json");
  verify_public_snapshot(
    &git,
    &repository,
    &commit,
    &source,
    &mirror,
    &manifest,
    true,
    "sot-fixtures",
  )?;
  let manifest_digest = sha256_hex(
    &fs::read(&manifest).map_err(|error| fixture_error(format!("could not read public manifest: {error}")))?,
  );
  let mut generation_input = b"sot-public-generation-v1\0".to_vec();
  for pair in manifest_digest.as_bytes().chunks(2) {
    let text =
      std::str::from_utf8(pair).map_err(|error| fixture_error(format!("manifest digest is not UTF-8: {error}")))?;
    generation_input.push(
      u8::from_str_radix(text, 16).map_err(|error| fixture_error(format!("manifest digest is not hex: {error}")))?,
    );
  }
  let generation = sha256_hex(&generation_input);
  let public_mirror = mirror.join("public");
  prepare_basic_memory(
    &bubblewrap,
    &runtime_python,
    &basic_memory,
    &model_cache,
    &closure,
    &public_mirror,
    &state,
  )?;
  verify_public_snapshot(
    &git,
    &repository,
    &commit,
    &source,
    &mirror,
    &manifest,
    false,
    "sot-fixtures",
  )?;
  let mirror_digest =
    public_session_helper::bound_tree_digest(&Root::Path(&public_mirror), &generation, "public mirror")
      .map_err(|error| fixture_error(format!("public mirror digest failed: {error}")))?;
  write_state_receipt(&state, &generation, &manifest_digest, &mirror_digest, &closure_digest)
    .map_err(|error| fixture_error(format!("could not write state receipt: {error}")))?;
  let state_digest = public_session_helper::bound_tree_digest(&Root::Path(&state), &generation, "dedicated state")
    .map_err(|error| fixture_error(format!("state digest failed: {error}")))?;
  let config_path = config_dir.join("public-runtime.json");
  let mut config_values: BTreeMap<String, String> = BTreeMap::new();
  for (key, value) in [
    ("mount_executable", string_path(&mount)),
    ("umount_executable", string_path(&umount)),
    ("bubblewrap", string_path(&bubblewrap)),
    ("runtime_python", string_path(&runtime_python)),
    ("basic_memory", string_path(&basic_memory)),
    ("model_cache", string_path(&model_cache)),
    ("public_mirror", string_path(&public_mirror)),
    ("state_root", string_path(&state)),
    ("repository", string_path(&repository)),
    ("public_source", string_path(&source)),
    ("closure_manifest", string_path(&closure_manifest)),
    ("closure_manifest_sha256", closure_digest),
    ("public_generation", generation),
    ("public_manifest_sha256", manifest_digest),
    ("public_mirror_sha256", mirror_digest),
    ("state_digest", state_digest),
  ] {
    config_values.insert(key.to_owned(), value);
  }
  let config_bytes = serde_json::to_vec(&config_values)
    .map_err(|error| fixture_error(format!("could not encode serving config: {error}")))?;
  fs::write(&config_path, config_bytes)
    .map_err(|error| fixture_error(format!("could not write serving config: {error}")))?;
  set_mode(&config_path, 0o600)?;
  let mut fixture = serde_json::Map::new();
  for (key, value) in [
    ("unshare", string_path(&unshare)),
    ("config", string_path(&config_path)),
    ("public_marker", public_marker.to_owned()),
    ("private_marker", private_marker.to_owned()),
  ] {
    fixture.insert(key.to_owned(), Value::String(value));
  }
  Ok(Some(Value::Object(fixture)))
}

fn require_same_package(paths: &[&Path], package_suffix: &str) -> std::result::Result<(), String> {
  let mut roots = std::collections::BTreeSet::new();
  for path in paths {
    let root = path
      .parent()
      .and_then(Path::parent)
      .ok_or_else(|| fixture_error("fixed tool has no package root"))?;
    roots.insert(root.to_path_buf());
  }
  if roots.len() != 1 {
    return Err(fixture_error("fixed tools do not share one Nix package output"));
  }
  let root = roots.into_iter().next().expect("one root");
  let name = root
    .file_name()
    .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
  if !name.ends_with(package_suffix) {
    return Err(fixture_error(format!(
      "fixed tools do not come from *-{package_suffix}: {}",
      root.display()
    )));
  }
  Ok(())
}

/// The probe's `prepare_basic_memory`: pinned Basic Memory indexes the
/// disposable public mirror inside a private Bubblewrap environment.
#[allow(clippy::too_many_arguments)] // pinned-tool invocation arguments
fn prepare_basic_memory(
  bwrap: &Path,
  runtime: &Path,
  basic_memory: &Path,
  model_cache: &Path,
  closure: &[PathBuf],
  mirror: &Path,
  state: &Path,
) -> std::result::Result<(), String> {
  for directory in [state.join("home"), state.join("config"), state.join("cache")] {
    fs::create_dir_all(&directory)
      .map_err(|error| fixture_error(format!("could not create state directory: {error}")))?;
  }
  for command in [
    vec![
      "project".to_owned(),
      "add".to_owned(),
      "sot-public".to_owned(),
      "/workspace".to_owned(),
      "--default".to_owned(),
      "--no-wait".to_owned(),
      "--local".to_owned(),
    ],
    vec!["project".to_owned(), "index".to_owned(), "sot-public".to_owned()],
  ] {
    let argv = prep_bwrap(
      bwrap,
      runtime,
      basic_memory,
      model_cache,
      closure,
      mirror,
      state,
      &command,
    )?;
    let (status, stdout, stderr) = run_bounded(&argv, Duration::from_secs(240))?;
    if status != 0 {
      return Err(fixture_error(format!(
        "synthetic Basic Memory preparation failed ({status}): {} {}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
      )));
    }
  }
  Ok(())
}

#[allow(clippy::too_many_arguments)]
fn prep_bwrap(
  bwrap: &Path,
  runtime: &Path,
  basic_memory: &Path,
  model_cache: &Path,
  closure: &[PathBuf],
  mirror: &Path,
  state: &Path,
  command: &[String],
) -> std::result::Result<Vec<String>, String> {
  let mut argv = vec![
    string_path(bwrap),
    "--dir".to_owned(),
    "/nix".to_owned(),
    "--dir".to_owned(),
    "/nix/store".to_owned(),
  ];
  for root in closure {
    argv.push("--ro-bind".to_owned());
    argv.push(string_path(root));
    argv.push(string_path(root));
  }
  let runtime_parent = runtime
    .parent()
    .map(string_path)
    .ok_or_else(|| fixture_error("runtime python has no parent"))?;
  for part in [
    // Basic Memory's initial project index adds frontmatter to files. This
    // is a disposable synthetic tree; the helper launch itself uses the
    // public mirror read-only.
    "--bind".to_owned(),
    string_path(mirror),
    "/workspace".to_owned(),
    "--bind".to_owned(),
    string_path(state),
    "/state".to_owned(),
    "--tmpfs".to_owned(),
    "/tmp".to_owned(),
    "--proc".to_owned(),
    "/proc".to_owned(),
    "--dev".to_owned(),
    "/dev".to_owned(),
    "--unshare-net".to_owned(),
    "--unshare-pid".to_owned(),
    "--die-with-parent".to_owned(),
    "--new-session".to_owned(),
    "--chdir".to_owned(),
    "/".to_owned(),
    "--clearenv".to_owned(),
    "--setenv".to_owned(),
    "PATH".to_owned(),
    runtime_parent,
    "--setenv".to_owned(),
    "HOME".to_owned(),
    "/state/home".to_owned(),
    "--setenv".to_owned(),
    "BASIC_MEMORY_CONFIG_DIR".to_owned(),
    "/state/config".to_owned(),
    "--setenv".to_owned(),
    "BASIC_MEMORY_FORCE_LOCAL".to_owned(),
    "true".to_owned(),
    "--setenv".to_owned(),
    "BASIC_MEMORY_CLOUD_MODE".to_owned(),
    "0".to_owned(),
    "--setenv".to_owned(),
    "BASIC_MEMORY_AUTO_UPDATE".to_owned(),
    "false".to_owned(),
    "--setenv".to_owned(),
    "XDG_CACHE_HOME".to_owned(),
    "/state/cache".to_owned(),
    "--setenv".to_owned(),
    "FASTEMBED_CACHE_PATH".to_owned(),
    string_path(model_cache),
    "--setenv".to_owned(),
    "HF_HUB_OFFLINE".to_owned(),
    "1".to_owned(),
    "--setenv".to_owned(),
    "TRANSFORMERS_OFFLINE".to_owned(),
    "1".to_owned(),
    "--setenv".to_owned(),
    "TOKENIZERS_PARALLELISM".to_owned(),
    "false".to_owned(),
    "--setenv".to_owned(),
    "PYTHONDONTWRITEBYTECODE".to_owned(),
    "1".to_owned(),
    "--".to_owned(),
    string_path(basic_memory),
  ] {
    argv.push(part);
  }
  argv.extend(command.iter().cloned());
  Ok(argv)
}

/// The synthetic bundle's SKILL.md, shared between the fixture builder and
/// its regression test.
///
/// Agent Skills frontmatter allows only the documented subset (name,
/// description, license, compatibility, allowed-tools, argument-hint,
/// user-invocable, disable-model-invocation, context, metadata.sot); vault
/// fields such as id/type/visibility live inside the metadata.sot mapping.
fn synthetic_bundle_skill_md() -> String {
  let metadata = "{\"id\":\"skill-synthetic-bundle\",\"type\":\"skill\",\"title\":\"Synthetic bundle\",\"created\":\"2026-12-03\",\"modified\":\"2026-12-03\",\"author\":\"manual\",\"source_tool\":\"manual\",\"visibility\":\"public\",\"lifecycle\":\"active\",\"tags\":[],\"version\":1,\"status\":\"active\",\"tools\":[],\"agents\":[\"pi\",\"claude\"],\"secrets\":[]}";
  format!(
    "---\nname: synthetic-bundle\ndescription: Use when asked whether synthetic public bundle delivery succeeded.\nmetadata:\n  sot: '{metadata}'\n---\n\nFor these checks, read `references/guide.md` relative to the directory containing this SKILL.md. Report the exact synthetic marker from the reference and do not guess.\n"
  )
}

#[cfg(test)]
mod tests {
  /// The fixture's synthetic bundle must satisfy the real in-process Agent
  /// Skills validator, exercised through the exact entry point the skill
  /// catalog step uses; the legacy Python-era bundle carried id/type/
  /// visibility in the frontmatter and was rejected the first time the
  /// strict catalog step ever ran (on `TheOracle`, 2026-12-24).
  #[test]
  fn synthetic_bundle_frontmatter_satisfies_the_real_validator() {
    let root = std::env::temp_dir().join(format!(
      "bundle-schema-{}-{}",
      std::process::id(),
      std::time::Instant::now().elapsed().as_nanos()
    ));
    let bundle = root.join("public/skills/synthetic-bundle");
    std::fs::create_dir_all(bundle.join("references")).expect("bundle tree");
    std::fs::write(bundle.join("SKILL.md"), super::synthetic_bundle_skill_md()).expect("skill md");
    std::fs::write(
      bundle.join("references/guide.md"),
      "---\nid: guide-synthetic-bundle\ntype: note\nvisibility: public\n---\n\nSynthetic sidecar content.\n",
    )
    .expect("guide");
    let records =
      content::bundles::public_records(&root).expect("synthetic bundle must satisfy the real Agent Skills validator");
    assert!(records.contains("synthetic-bundle"));
    std::fs::remove_dir_all(&root).ok();
  }
}
