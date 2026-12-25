//! Bounded producer for a fresh, dedicated public Basic Memory index.
//!
//! The output records point-in-time consistency digests. It is not authenticated provenance.

use crate::__internal::prelude::*;

use {
  crate::vault::{
    public_session_helper as helper,
    public_session_supervisor as supervisor,
    public_verifier,
  },
  serde_json::Value,
  sha2::{
    Digest,
    Sha256,
  },
  std::{
    collections::BTreeMap,
    io::{
      self,
      Read,
      Seek,
      SeekFrom,
      Write,
    },
    os::fd::AsRawFd,
    process::Command,
  },
};
use std::os::unix::process::CommandExt;

use helper::Error as PrepError;
type PrepResult<T> = std::result::Result<T, PrepError>;


const OUTPUT_LIMIT: usize = 128 * 1024;
const MAX_PREPARATION_DURATION: Duration = Duration::from_secs(600);
const ATTESTED_CLEANUP_EXIT: i32 = 74;
const PREPARATION_QUARANTINE: &str = "user.sot-public-preparation-quarantine";

// A failed or cancelled preparation must not make a possibly writable mirror reusable.
// The persistent inode attribute also blocks retries after the process exits unexpectedly.
struct PreparationLease(Option<File>);

impl PreparationLease {
  fn acquire(path: &Path) -> StdResult<Self, String> {
    Self::acquire_with_attribute(path, PREPARATION_QUARANTINE)
  }

  fn acquire_with_attribute(path: &Path, attribute: &str) -> StdResult<Self, String> {
    let path_metadata = fs::symlink_metadata(path).map_err(|error| format!("inspect public mirror: {error}"))?;
    if path_metadata.file_type().is_symlink() || !path_metadata.is_dir() {
      return Err("public mirror must be a real directory".into());
    }
    let file = File::open(path).map_err(|error| format!("open public mirror lease: {error}"))?;
    let opened = file
      .metadata()
      .map_err(|error| format!("inspect public mirror lease: {error}"))?;
    if !opened.is_dir() || opened.dev() != path_metadata.dev() || opened.ino() != path_metadata.ino() {
      return Err("public mirror changed while acquiring its lease".into());
    }
    file
      .try_lock()
      .map_err(|error| format!("public mirror is already being prepared: {error}"))?;
    fsetxattr(&file, attribute, b"preparing", XattrFlags::CREATE)
      .map_err(|error| format!("public mirror is quarantined or cannot be quarantined: {error}"))?;
    file
      .sync_all()
      .map_err(|error| format!("persist public mirror quarantine: {error}"))?;
    Ok(Self(Some(file)))
  }

  fn release_confirmed(&mut self) -> Result<()> {
    let file = self.0.as_ref().expect("confirmed lease must retain its descriptor");
    fremovexattr(file, PREPARATION_QUARANTINE).map_err(|source| Error::Io {
      context: "clear confirmed public mirror quarantine",
      source: source.into(),
    })?;
    file.sync_all().map_err(|source| Error::Io {
      context: "persist cleared public mirror quarantine",
      source,
    })?;
    self.0.take();
    Ok(())
  }
}

impl Drop for PreparationLease {
  fn drop(&mut self) {
    if let Some(file) = self.0.take() {
      forget(file);
    }
  }
}

fn start_preparation_owner(
  command: TokioCommand,
  deadline: Instant,
  input: Vec<u8>,
  lease: PreparationLease,
) -> TokioJoinHandle<Result<super::public_generation::BoundedPublicProcessOutput>> {
  tokio_spawn(async move {
    let mut lease = lease;
    let result = super::public_generation::run_bounded_public_process(command, deadline, &input).await;
    if result
      .as_ref()
      .is_ok_and(|output| output.status.success() || output.status.code() == Some(ATTESTED_CLEANUP_EXIT))
    {
      lease.release_confirmed()?;
    }
    result
  })
}

/// The hidden CLI route that re-enters this preparation pipeline from the
/// running app binary (the same self-exec pattern as `--mcp-relay`).
pub const PREPARATION_ROUTE: &str = "--public-session-preparation";

/// The program and fixed argv prefix that re-enter this preparation pipeline.
///
/// In the shipped app the pipeline re-enters the app binary through the
/// hidden route; the standalone `public-session-prepare` bin routes its whole
/// argv directly. In the engine test profile the harness cannot route either
/// shape, so a hooked child command or the bin cargo builds alongside the
/// tests is used instead (mirroring `relay_interpreter`).
fn preparation_entry(routed: bool) -> PrepResult<(PathBuf, Vec<String>)> {
  #[cfg(test)]
  {
    let _ = routed;
    if let Some(pair) = hooks::child_command_override() {
      return Ok(pair);
    }
    Ok((locate_preparation_bin()?, Vec::new()))
  }
  #[cfg(not(test))]
  {
    let executable = std::env::current_exe().map_err(PrepError::Io)?;
    let prefix = if routed {
      vec![PREPARATION_ROUTE.to_owned()]
    } else {
      Vec::new()
    };
    Ok((executable, prefix))
  }
}

/// Locates the standalone preparation bin cargo builds beside the test
/// harness and refuses a stale one: `cargo test --lib` relinks the test
/// executable on every change but never rebuilds bin targets, so an older
/// bin would silently exercise outdated engine code through the chain.
#[cfg(test)]
pub(super) fn locate_preparation_bin() -> PrepResult<PathBuf> {
  let executable = std::env::current_exe().map_err(PrepError::Io)?;
  let found = executable
    .ancestors()
    .map(|directory| directory.join("public-session-prepare"))
    .find(|candidate| candidate.is_file())
    .ok_or_else(|| {
      PrepError::message(format!(
        "the public-session-prepare bin is missing near {}; \
         run `cargo build --locked -p engine --bins` first",
        executable.display()
      ))
    })?;
  let stale = match (
    std::fs::metadata(&found).and_then(|metadata| metadata.modified()),
    std::fs::metadata(&executable).and_then(|metadata| metadata.modified()),
  ) {
    (Ok(bin_time), Ok(test_time)) => preparation_bin_is_stale(bin_time, test_time),
    _ => false,
  };
  if stale {
    return Err(PrepError::message(format!(
      "the public-session-prepare bin at {} is older than the test executable and would \
       exercise outdated engine code; run `cargo build --locked -p engine --bins` first",
      found.display()
    )));
  }
  Ok(found)
}

/// One minute of tolerance: a workspace test run links bins and test
/// executables within moments of each other, while any real staleness gap
/// (an engine change after the last bin build) is far larger.
#[cfg(test)]
pub(super) fn preparation_bin_is_stale(
  bin_time: std::time::SystemTime,
  test_time: std::time::SystemTime,
) -> bool {
  // A same-session workflow builds the bins first and the lib-test executable
  // afterwards; a full test-profile compile can land many minutes later (ARM
  // hosts especially). Only a bin older than half an hour indicates a stale
  // prebuilt binary from an earlier change.
  const TOLERANCE: std::time::Duration = std::time::Duration::from_secs(1800);
  match test_time.duration_since(bin_time) {
    Ok(gap) => gap > TOLERANCE,
    Err(_) => false,
  }
}

pub(super) struct PreparedSessionOutput {
  pub(super) commit: String,
  pub(super) manifest_sha256: String,
  pub(super) closure_manifest_sha256: String,
  pub(super) public_generation: String,
  pub(super) public_mirror: PathBuf,
  pub(super) public_mirror_sha256: String,
  pub(super) state_root: PathBuf,
  pub(super) state_digest: String,
  pub(super) skill_catalog_sha256: String,
  pub(super) bundle_catalog_sha256: String,
  pub(super) rule_catalog_sha256: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PreparationResult {
  schema: String,
  commit: String,
  manifest_sha256: String,
  closure_manifest_sha256: String,
  public_generation: String,
  public_mirror: PathBuf,
  public_mirror_sha256: String,
  state_root: PathBuf,
  state_digest: String,
  skill_catalog_sha256: String,
  bundle_catalog_sha256: String,
  rule_catalog_sha256: String,
}

pub(super) async fn prepare(
  archive: &super::public_generation::VerifiedPublicArchive,
  runtime: &super::public_session_config::PublicServingRuntime,
  deadline: Instant,
) -> StdResult<PreparedSessionOutput, String> {
  let deadline = deadline.min(Instant::now() + MAX_PREPARATION_DURATION);
  let manifest_sha256 = archive.manifest_sha256().await.map_err(|error| error.to_string())?;
  let paths = runtime.preparation_paths(archive, &manifest_sha256)?;
  let input = serde_json::to_vec(&paths.config).map_err(|error| format!("encode preparation config: {error}"))?;
  if input.len() > 64 * 1024 {
    return Err("public preparation config exceeds its byte limit".into());
  }
  let lease = PreparationLease::acquire(archive.mirror_root())?;
  let (program, prefix) = preparation_entry(true).map_err(|error| error.to_string())?;
  let mut command = TokioCommand::new(program);
  command
    .args(prefix)
    .arg("--supervise")
    .arg(&paths.unshare)
    .env_clear()
    .env("LANG", "C")
    .env("LC_ALL", "C")
    .env("PYTHONDONTWRITEBYTECODE", "1");
  // Detaching the owner task on caller cancellation keeps the lease until the helper attests cleanup.
  let owner = start_preparation_owner(command, deadline, input, lease);
  let output = owner
    .await
    .map_err(|error| format!("public preparation owner failed: {error}"))?
    .map_err(|error| format!("bounded public preparation failed: {error}"))?;
  if output.stdout.len() > OUTPUT_LIMIT || output.stderr.len() > OUTPUT_LIMIT {
    return Err("public preparation output exceeded its byte limit".into());
  }
  if !output.status.success() {
    let detail = String::from_utf8_lossy(&output.stderr);
    return Err(format!(
      "public preparation failed ({}): {}",
      output.status,
      detail.chars().take(4096).collect::<String>()
    ));
  }
  let result = parse_result(&output.stdout)?;
  let expected_generation = generation_from_manifest(&manifest_sha256)?;
  if result.commit != archive.commit()
    || result.manifest_sha256 != manifest_sha256
    || result.public_generation != expected_generation
    || result.public_mirror != archive.mirror_root()
    || result.state_root != runtime.state_root()
  {
    return Err("public preparation result does not match the verified archive and runtime".into());
  }
  archive
    .revalidate()
    .await
    .map_err(|error| format!("archive changed during preparation: {error}"))?;
  if archive.manifest_sha256().await.map_err(|error| error.to_string())? != manifest_sha256 {
    return Err("public manifest changed during preparation".into());
  }
  Ok(result)
}

fn parse_result(bytes: &[u8]) -> StdResult<PreparedSessionOutput, String> {
  if bytes.len() > OUTPUT_LIMIT {
    return Err("public preparation result exceeds its byte limit".into());
  }
  let parsed: PreparationResult =
    serde_json::from_slice(bytes).map_err(|error| format!("invalid preparation result JSON: {error}"))?;
  if parsed.schema != "sot-public-session-preparation-result-v1" {
    return Err("unsupported preparation result schema".into());
  }
  let commit = parsed.commit;
  if !matches!(commit.len(), 40 | 64)
    || !commit
      .bytes()
      .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
  {
    return Err("invalid preparation commit".into());
  }
  let manifest_sha256 = parsed.manifest_sha256;
  let closure_manifest_sha256 = parsed.closure_manifest_sha256;
  let public_generation = parsed.public_generation;
  let public_mirror_sha256 = parsed.public_mirror_sha256;
  let state_digest = parsed.state_digest;
  let skill_catalog_sha256 = parsed.skill_catalog_sha256;
  let bundle_catalog_sha256 = parsed.bundle_catalog_sha256;
  let rule_catalog_sha256 = parsed.rule_catalog_sha256;
  for (label, digest) in [
    ("manifest", &manifest_sha256),
    ("closure manifest", &closure_manifest_sha256),
    ("generation", &public_generation),
    ("mirror", &public_mirror_sha256),
    ("state", &state_digest),
    ("skill catalog", &skill_catalog_sha256),
    ("bundle catalog", &bundle_catalog_sha256),
    ("rule catalog", &rule_catalog_sha256),
  ] {
    if digest.len() != 64
      || !digest
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
      return Err(format!("invalid preparation {label} digest"));
    }
  }
  let public_mirror = parsed.public_mirror;
  let state_root = parsed.state_root;
  if !public_mirror.is_absolute() || !state_root.is_absolute() {
    return Err("preparation output paths must be absolute".into());
  }
  Ok(PreparedSessionOutput {
    commit,
    manifest_sha256,
    closure_manifest_sha256,
    public_generation,
    public_mirror,
    public_mirror_sha256,
    state_root,
    state_digest,
    skill_catalog_sha256,
    bundle_catalog_sha256,
    rule_catalog_sha256,
  })
}

fn generation_from_manifest(manifest: &str) -> StdResult<String, String> {
  if manifest.len() != 64
    || !manifest
      .bytes()
      .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
  {
    return Err("invalid manifest digest".into());
  }
  let mut hasher = Sha256::new();
  hasher.update(b"sot-public-generation-v1\0");
  let mut digest_bytes = [0_u8; 32];
  for (index, pair) in manifest.as_bytes().as_chunks::<2>().0.iter().enumerate() {
    let digit = |byte: u8| match byte {
      b'0'..=b'9' => Ok(byte - b'0'),
      b'a'..=b'f' => Ok(byte - b'a' + 10),
      _ => Err("manifest digest must be lowercase hexadecimal".to_owned()),
    };
    digest_bytes[index] = (digit(pair[0])? << 4) | digit(pair[1])?;
  }
  hasher.update(digest_bytes);
  let digest = hasher.finalize();
  let mut encoded = String::with_capacity(64);
  for byte in digest {
    write!(&mut encoded, "{byte:02x}").expect("writing to String cannot fail");
  }
  Ok(encoded)
}

const CONFIG_LIMIT: usize = 64 * 1024;
pub(super) const MANIFEST_LIMIT: usize = 32 * 1024 * 1024;
pub(super) const PREP_COMMAND_TIMEOUT: f64 = 240.0;
pub(super) const VERIFY_TIMEOUT: f64 = 40.0;
pub(super) const CATALOG_LIMIT: usize = 4_000_000;
pub(super) const CATALOG_TIMEOUT: f64 = 10.0;

/// Preserve the pinned Basic Memory runtime's default exclusions. Bundle
/// files are served as verified resources, not indexed or rewritten as
/// vault notes.
pub(super) const INDEX_IGNORE: &[u8] = b".*\n*.db\n*.db-shm\n*.db-wal\nconfig.json\n.git\n.svn\n__pycache__\n*.pyc\n*.pyo\n*.pyd\n.pytest_cache\n.coverage\n*.egg-info\n.tox\n.mypy_cache\n.ruff_cache\n.venv\nvenv\nenv\n.env\nnode_modules\nbuild\ndist\n.cache\n.idea\n.vscode\n.DS_Store\nThumbs.db\ndesktop.ini\n.obsidian\n*.tmp\n*.swp\n*.swo\n*~\npublic/skills/*/**\n";

const PREP_CONFIG_FIELDS: &[&str] = &[
  "schema",
  "resource_root",
  "runtime_python",
  "verifier_home",
  "verifier_timeout_seconds",
  "git_executable",
  "basic_memory",
  "bubblewrap",
  "mount_executable",
  "umount_executable",
  "model_cache",
  "closure_manifest",
  "public_mirror",
  "state_root",
  "repository",
  "public_source",
  "manifest",
  "commit",
  "vault_path",
  "manifest_sha256",
];
const NON_PATH_FIELDS: &[&str] = &[
  "schema",
  "commit",
  "vault_path",
  "manifest_sha256",
  "verifier_timeout_seconds",
];

fn field_set<'a>(fields: &[&'a str]) -> std::collections::BTreeSet<&'a str> {
  fields.iter().copied().collect()
}

/// Reads the bounded preparation config from stdin and validates its exact
/// shape: schema, non-empty strings, absolute paths, digest forms.
pub(super) fn read_config(raw: &[u8]) -> PrepResult<BTreeMap<String, String>> {
  if raw.len() > CONFIG_LIMIT {
    return Err(PrepError::message("preparation config exceeds its byte limit"));
  }
  let text = std::str::from_utf8(raw)
    .map_err(|_| PrepError::message("preparation config is invalid JSON: invalid UTF-8"))?;
  let parsed = helper::parse_unique_object(text).map_err(|error| {
    PrepError::message(format!("preparation config is invalid JSON: {error}"))
  })?;
  if parsed.len() != PREP_CONFIG_FIELDS.len()
    || parsed.keys().any(|key| !PREP_CONFIG_FIELDS.contains(&key.as_str()))
  {
    return Err(PrepError::message("preparation config has missing or unexpected fields"));
  }
  let mut config = BTreeMap::new();
  for (key, value) in parsed {
    let Value::String(text) = value else {
      return Err(PrepError::message(format!(
        "preparation config field {key} must be a non-empty string"
      )));
    };
    config.insert(key, text);
  }
  if config["schema"] != "sot-public-session-preparation-v1" {
    return Err(PrepError::message("preparation config has an unsupported schema"));
  }
  for key in PREP_CONFIG_FIELDS.iter().filter(|key| **key != "schema") {
    let value = &config[*key];
    if value.is_empty() {
      return Err(PrepError::message(format!(
        "preparation config field {key} must be a non-empty string"
      )));
    }
    if !NON_PATH_FIELDS.contains(key) && !Path::new(value).is_absolute() {
      return Err(PrepError::message(format!("preparation path {key} must be absolute")));
    }
  }
  let verifier_timeout = config["verifier_timeout_seconds"]
    .parse::<f64>()
    .map_err(|_| PrepError::message("preparation verifier timeout must be between zero and 30 seconds"))?;
  if !(0.0 < verifier_timeout && verifier_timeout <= 30.0) {
    return Err(PrepError::message("preparation verifier timeout must be between zero and 30 seconds"));
  }
  let commit = &config["commit"];
  if !is_hex_lower(commit, 40) && !is_hex_lower(commit, 64) {
    return Err(PrepError::message("preparation commit must be a full lowercase Git object ID"));
  }
  let manifest_sha256 = &config["manifest_sha256"];
  if !is_hex_lower(manifest_sha256, 64) {
    return Err(PrepError::message("preparation manifest digest must be lowercase SHA-256"));
  }
  let vault_path = Path::new(&config["vault_path"]);
  if vault_path.is_absolute()
    || config["vault_path"].is_empty()
    || vault_path.components().any(|part| {
      matches!(part, std::path::Component::CurDir | std::path::Component::ParentDir)
    })
  {
    return Err(PrepError::message("preparation vault path must be normalized and relative"));
  }
  Ok(config)
}

/// Resolves one configured path strictly: canonical, not a symlink, and of
/// the expected kind.
pub(super) fn canonical_path(config: &BTreeMap<String, String>, key: &str, directory: bool) -> PrepResult<PathBuf> {
  let path = PathBuf::from(&config[key]);
  let metadata = std::fs::symlink_metadata(&path)
    .map_err(|error| PrepError::message(format!("configured {key} cannot be resolved: {error}")))?;
  let canonical = std::fs::canonicalize(&path)
    .map_err(|error| PrepError::message(format!("configured {key} cannot be resolved: {error}")))?;
  let normalized: PathBuf = path.components().collect();
  if metadata.file_type().is_symlink() || canonical != normalized {
    return Err(PrepError::message(format!("configured {key} must be canonical and not a symlink")));
  }
  if directory && !metadata.is_dir() {
    return Err(PrepError::message(format!("configured {key} must be a directory")));
  }
  if !directory && !metadata.is_file() {
    return Err(PrepError::message(format!("configured {key} must be a regular file")));
  }
  Ok(path)
}

fn is_hex_lower(value: &str, length: usize) -> bool {
  value.len() == length && value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Reads the public manifest with O_NOFOLLOW and a stability re-check, the
/// SoT `_read_manifest` contract.
pub(super) fn read_manifest(path: &Path) -> PrepResult<Vec<u8>> {
  use std::os::unix::fs::MetadataExt as _;
  let file = File::options()
    .read(true)
    .custom_flags(
      (rustix::fs::OFlags::CLOEXEC | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK)
        .bits() as i32,
    )
    .open(path)
    .map_err(|error| PrepError::message(format!("could not open public manifest safely: {error}")))?;
  let before = file
    .metadata()
    .map_err(|error| PrepError::message(format!("could not open public manifest safely: {error}")))?;
  if !before.is_file() || before.len() > MANIFEST_LIMIT as u64 {
    return Err(PrepError::message("public manifest must be a bounded regular file"));
  }
  let mut chunks = Vec::new();
  let mut reader = &file;
  let mut buffer = [0_u8; 64 * 1024];
  while chunks.len() <= MANIFEST_LIMIT {
      let want = std::cmp::min(buffer.len(), MANIFEST_LIMIT + 1 - chunks.len());
      let count = reader
      .read(&mut buffer[..want])
      .map_err(|error| PrepError::message(format!("could not open public manifest safely: {error}")))?;
    if count == 0 {
      break;
    }
    chunks.extend_from_slice(&buffer[..count]);
  }
  let after = file
    .metadata()
    .map_err(|error| PrepError::message(format!("could not open public manifest safely: {error}")))?;
  let identity = |metadata: &std::fs::Metadata| {
    (metadata.dev(), metadata.ino(), metadata.size(), metadata.mtime_nsec(), metadata.ctime_nsec())
  };
  if chunks.len() > MANIFEST_LIMIT || identity(&before) != identity(&after) {
    return Err(PrepError::message("public manifest changed while being read"));
  }
  Ok(chunks)
}

/// The exit code Python's `Popen.returncode` reports: code, or `-signal`.
fn exit_number(status: ExitStatus) -> i32 {
  use std::os::unix::process::ExitStatusExt as _;
  status.code().unwrap_or_else(|| -status.signal().unwrap_or(0))
}

/// Runs one bounded child: DEVNULL stdin, capped combined stdout/stderr, a
/// hard deadline, preserved bind descriptors, and (optionally) execution
/// through `/proc/self/fd/{executable_fd}`, whose descriptor closes on exec
/// and must not leak into the child image.
pub(super) fn run_bounded(
  argv: &[String],
  env: &BTreeMap<String, String>,
  timeout: f64,
  pass_fds: &[RawFdSafe],
  executable_fd: Option<RawFdSafe>,
  cwd: Option<&Path>,
  output_limit: usize,
) -> PrepResult<(i32, Vec<u8>, Vec<u8>)> {
  // The handoff needs a single-threaded preparer so the inheritable state of
  // shared descriptors cannot race. Test binaries run on harness threads, so
  // the census only gates production callers.
  if executable_fd.is_some() && task_count() != 1 && !cfg!(test) {
    return Err(PrepError::message(
      "executable descriptor handoff requires a single-threaded preparer",
    ));
  }
  #[cfg(test)]
  if let Some(result) =
    hooks::run_bounded_override(argv, env, timeout, pass_fds, executable_fd, cwd, output_limit)
  {
    return result;
  }
  let mut command = match executable_fd {
    Some(fd) => {
      let mut command = Command::new(format!("/proc/self/fd/{}", fd.0));
      command.arg0(&argv[0]);
      command.args(&argv[1..]);
      command
    }
    None => {
      let mut command = Command::new(&argv[0]);
      command.args(&argv[1..]);
      command
    }
  };
  command
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .env_clear();
  for (key, value) in env {
    command.env(key, value);
  }
  if let Some(cwd) = cwd {
    command.current_dir(cwd);
  }
  // Bind descriptors are inherited through exec; the execution descriptor
  // stays CLOEXEC and therefore closes as the kernel completes the exec.
  for fd in pass_fds {
    syscalls::set_inheritable(fd.0, true).map_err(|error| PrepError::Io(error))?;
  }
  let spawned = syscalls::spawn_preexec(
    &mut command,
    &syscalls::Preexec {
      setsid: false,
      pdeathsig: None,
      expected_parent: None,
      ignore_sigchld: false,
    },
  );
  for fd in pass_fds {
    let _ = syscalls::set_inheritable(fd.0, false);
  }
  let mut child = spawned.map_err(|error| PrepError::Io(error))?;
  let child_stdout = child.stdout.take().expect("child stdout");
  let child_stderr = child.stderr.take().expect("child stderr");
  let deadline = Instant::now() + Duration::from_secs_f64(timeout);
  // Owing reader threads collect each pipe to EOF while a shared counter
  // preserves the SoT selector loop's combined-output bound
  // (`sum(map(len, captured)) + len(chunk) > output_limit`).
  let shared_total = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
  let (sender, receiver) =
    std::sync::mpsc::channel::<(usize, std::result::Result<Vec<u8>, String>)>();
  let mut readers = Vec::new();
  for (slot, stream) in [
    (0_usize, Box::new(child_stdout) as Box<dyn Read + Send>),
    (1_usize, Box::new(child_stderr) as Box<dyn Read + Send>),
  ] {
    let sender = sender.clone();
    let shared_total = shared_total.clone();
    readers.push(std::thread::spawn(move || {
      let _ = sender.send((slot, read_capped(stream, &shared_total, output_limit)));
    }));
  }
  drop(sender);
  let mut captured: [Option<Vec<u8>>; 2] = [None, None];
  let outcome = (|| -> PrepResult<(i32, Vec<u8>, Vec<u8>)> {
    loop {
      if shared_total.load(std::sync::atomic::Ordering::Relaxed) > output_limit {
        return Err(PrepError::message("preparation child output exceeded its byte limit"));
      }
      match receiver.try_recv() {
        Ok((slot, result)) => {
          captured[slot] = Some(result.map_err(PrepError::message)?);
          if captured[0].is_some() && captured[1].is_some() {
            break;
          }
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => {
          if Instant::now() >= deadline {
            return Err(PrepError::deadline(format!("child exceeded {timeout}-second deadline")));
          }
          std::thread::sleep(Duration::from_millis(10));
        }
        Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
      }
    }
    let status = loop {
      match child.try_wait() {
        Ok(Some(status)) => break status,
        Ok(None) if Instant::now() >= deadline => {
          return Err(PrepError::deadline(format!("child exceeded {timeout}-second deadline")));
        }
        Ok(None) => std::thread::sleep(Duration::from_millis(10)),
        Err(error) => return Err(PrepError::Io(error)),
      }
    };
    Ok((
      exit_number(status),
      captured[0].take().unwrap_or_default(),
      captured[1].take().unwrap_or_default(),
    ))
  })();
  if outcome.is_err() {
    let _ = child.kill();
    let until = Instant::now() + Duration::from_secs(2);
    loop {
      match child.try_wait() {
        Ok(Some(_)) | Err(_) => break,
        Ok(None) if Instant::now() >= until => break,
        Ok(None) => std::thread::sleep(Duration::from_millis(10)),
      }
    }
  }
  for handle in readers {
    let _ = handle.join();
  }
  outcome
}
/// Reads one pipe to EOF with a hard per-stream memory cap, counting the
/// shared combined total for the bounded runner's overflow check.
fn read_capped(
  mut stream: Box<dyn Read + Send>,
  shared_total: &std::sync::atomic::AtomicUsize,
  limit: usize,
) -> std::result::Result<Vec<u8>, String> {
  let mut captured = Vec::new();
  let mut buffer = [0_u8; 64 * 1024];
  loop {
    match stream.read(&mut buffer) {
      Ok(0) => return Ok(captured),
      Ok(count) => {
        let total = shared_total
          .fetch_add(count, std::sync::atomic::Ordering::Relaxed)
          + count;
        if total > limit || captured.len() + count > limit {
          return Err(String::from("preparation child output exceeded its byte limit"));
        }
        captured.extend_from_slice(&buffer[..count]);
      }
      Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
      Err(error) => return Err(error.to_string()),
    }
  }
}

/// The sources-map key for one bound closure root, matching the SoT
/// `path.name` basename semantics.
fn closure_source_key(path: &Path) -> String {
  format!(
    "closure {}",
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
  )
}

/// Threading census for the executable-descriptor handoff guard, matching
/// the SoT `threading.active_count() != 1` check.
fn task_count() -> usize {
  std::fs::read_to_string("/proc/self/status")
    .ok()
    .and_then(|status| {
      status.lines().find_map(|line| {
        line.strip_prefix("Threads:").and_then(|value| value.trim().parse::<usize>().ok())
      })
    })
    .unwrap_or(1)
}

/// One fixed public resource: a canonical regular file under the resource
/// root, never a symlink.
pub(super) fn fixed_script(resource_root: &Path, relative: &str) -> PrepResult<PathBuf> {
  let path = resource_root.join(relative);
  let metadata = std::fs::symlink_metadata(&path).map_err(|error| {
    PrepError::message(format!("fixed public resource {relative} is not a canonical regular file: {error}"))
  })?;
  let canonical = std::fs::canonicalize(&path).map_err(|error| {
    PrepError::message(format!("fixed public resource {relative} is not a canonical regular file: {error}"))
  })?;
  if metadata.file_type().is_symlink()
    || !metadata.is_file()
    || canonical != path.components().collect::<PathBuf>()
  {
    return Err(PrepError::message(format!(
      "fixed public resource {relative} is not a canonical regular file"
    )));
  }
  Ok(path)
}

/// Capture one fixed selector resource into a sealed memfd without mounting
/// the host checkout.
pub(super) fn sealed_script(resource_root: &Path, name: &str) -> PrepResult<File> {
  let path = fixed_script(resource_root, &format!("build/{name}"))?;
  let content =
    helper::read_bytes_limited(&path, 2_000_000, name, false, true)?;
  let fd = syscalls::memfd_create(name).map_err(PrepError::Io)?;
  let mut file = File::from(fd);
  file.write_all(&content).map_err(|_| PrepError::message(format!("could not capture {name}")))?;
  syscalls::seal_memfd(file.as_raw_fd()).map_err(|_| PrepError::message(format!("could not capture {name}")))?;
  file.seek(SeekFrom::Start(0)).map_err(|_| PrepError::message(format!("could not capture {name}")))?;
  Ok(file)
}

/// A borrowed raw descriptor handed to a child as part of the bind set.
#[derive(Clone, Copy)]
pub(super) struct RawFdSafe(pub(super) i32);

/// Runs one selector with only the captured public source and the fixed
/// runtime, producing a sealed catalog and its digest.
pub(super) fn prepare_skill_catalog(
  config: &BTreeMap<String, String>,
  paths: &BTreeMap<String, PathBuf>,
  sources: &BTreeMap<String, helper::Source>,
  closure: &[PathBuf],
  executable_fd: RawFdSafe,
  environment: &BTreeMap<String, String>,
  state_dir: &Path,
) -> PrepResult<(String, String, String)> {
  let names = ["select-skills.py", "validate-skill-bundles.py", "select-rules.py", "rule-projects.json"];
  let mut scripts: Vec<File> = names
    .iter()
    .map(|name| sealed_script(&paths["resource_root"], name))
    .collect::<PrepResult<Vec<_>>>()?;
  let mut args = vec![
    paths["bubblewrap"].to_string_lossy().into_owned(),
    "--die-with-parent".to_owned(),
    "--unshare-net".to_owned(),
    "--unshare-pid".to_owned(),
    "--new-session".to_owned(),
    "--dir".to_owned(),
    "/nix".to_owned(),
    "--dir".to_owned(),
    "/nix/store".to_owned(),
    "--dir".to_owned(),
    "/scripts".to_owned(),
    "--ro-bind-fd".to_owned(),
    sources["public source"].fd.to_string(),
    "/workspace".to_owned(),
  ];
  for path in closure {
    args.push("--ro-bind-fd".to_owned());
    args.push(sources[&closure_source_key(path)].fd.to_string());
    args.push(path.to_string_lossy().into_owned());
  }
  for (name, fd) in names.iter().zip(scripts.iter()) {
    args.push("--ro-bind-data".to_owned());
    args.push(fd.as_raw_fd().to_string());
    args.push(format!("/scripts/{name}"));
  }
  args.extend(
    [
      "--tmpfs",
      "/tmp",
      "--proc",
      "/proc",
      "--dev",
      "/dev",
      "--chdir",
      "/",
      "--clearenv",
      "--setenv",
      "HOME",
      "/tmp",
      "--setenv",
      "PYTHONDONTWRITEBYTECODE",
      "1",
      "--",
    ]
    .iter()
    .map(|part| (*part).to_owned()),
  );
  args.push(config["runtime_python"].clone());
  args.push("-I".to_owned());
  args.push("-B".to_owned());
  let mut descriptors = vec![RawFdSafe(sources["public source"].fd)];
  descriptors.extend(scripts.iter().map(|fd| RawFdSafe(fd.as_raw_fd())));
  descriptors.extend(
    closure
      .iter()
      .map(|path| RawFdSafe(sources[&closure_source_key(path)].fd)),
  );
  let mut digests = Vec::new();
  for (name, command) in [
    (
      "skill-catalog.json",
      &["/scripts/select-skills.py", "--vault-root", "/workspace", "--catalog"][..],
    ),
    (
      "bundle-catalog.txt",
      &["/scripts/validate-skill-bundles.py", "--public-records", "/workspace"][..],
    ),
    (
      "rule-catalog.json",
      &[
        "/scripts/select-rules.py",
        "--vault-root",
        "/workspace",
        "--catalog",
        "--project-map",
        "/scripts/rule-projects.json",
      ][..],
    ),
  ] {
    for fd in scripts.iter_mut() {
      fd.seek(SeekFrom::Start(0)).map_err(PrepError::Io)?;
    }
    let mut run_args = args.clone();
    run_args.extend(command.iter().map(|part| (*part).to_owned()));
    let (status, stdout, stderr) = run_bounded(
      &run_args,
      environment,
      CATALOG_TIMEOUT,
      &descriptors,
      Some(executable_fd),
      None,
      CATALOG_LIMIT + 4096,
    )?;
    if status != 0 || stdout.len() > CATALOG_LIMIT {
      let detail = String::from_utf8_lossy(&stderr);
      return Err(PrepError::message(format!(
        "public skill catalog preparation failed ({status}): {}",
        &detail[..std::cmp::min(4096, detail.len())]
      )));
    }
    let output = File::options()
      .write(true)
      .create_new(true)
      .mode(0o600)
      .open(state_dir.join(name))
      .map_err(PrepError::Io)?;
    (&output).write_all(&stdout).map_err(PrepError::Io)?;
    digests.push(helper::hex_digest(&sha256_bytes(&stdout)));
  }
  Ok((digests[0].clone(), digests[1].clone(), digests[2].clone()))
}

fn sha256_bytes(bytes: &[u8]) -> Vec<u8> {
  use sha2::{
    Digest,
    Sha256,
  };
  let mut hasher = Sha256::new();
  hasher.update(bytes);
  hasher.finalize().to_vec()
}

/// Builds the explicit archive verifier's arguments one-for-one as the
/// historical Python invocation received them (minus interpreter and script,
/// which the in-process port does not spawn).
pub(super) fn verifier_argv(config: &BTreeMap<String, String>) -> Vec<String> {
  [
    config["repository"].clone(),
    config["commit"].clone(),
    config["vault_path"].clone(),
    config["public_source"].clone(),
    config["public_mirror"].clone(),
    "--prepared-shape".to_owned(),
    "--prepared-project".to_owned(),
    "sot-public".to_owned(),
    "--verify-manifest".to_owned(),
    config["manifest"].clone(),
    "--timeout-seconds".to_owned(),
    config["verifier_timeout_seconds"].clone(),
  ]
  .to_vec()
}

/// The verifier's `git` child environment: the pinned Git's parent on `PATH`,
/// the empty verifier home as `HOME`, a deterministic locale, and the
/// locked-down `GIT_*` surface — the exact environment the historical Python
/// verifier process was launched with.
pub(super) fn verifier_environment(config: &BTreeMap<String, String>) -> BTreeMap<String, String> {
  let git_parent = Path::new(&config["git_executable"])
    .parent()
    .map(|parent| parent.to_string_lossy().into_owned())
    .unwrap_or_default();
  let mut environment = BTreeMap::new();
  for (key, value) in [
    ("PATH", git_parent.as_str()),
    ("HOME", config["verifier_home"].as_str()),
    ("LANG", "C"),
    ("LC_ALL", "C"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_NO_REPLACE_OBJECTS", "1"),
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_ALLOW_PROTOCOL", ""),
    ("PYTHONDONTWRITEBYTECODE", "1"),
    ("PYTHONNOUSERSITE", "1"),
  ] {
    environment.insert(key.to_owned(), value.to_owned());
  }
  environment
}

/// Runs the explicit archive verifier in-process (the ported
/// `verify-public-archive.py`), preserving the historical Python contract:
/// the scrubbed environment above for its `git` children, the explicit
/// `--timeout-seconds` deadline inside the verifier, the same `VERIFY_TIMEOUT`
/// outer bound, and the same `public snapshot verification failed (…)` text
/// on failure (combined stdout + stderr capped at 4096 bytes).
pub(super) fn run_verifier(config: &BTreeMap<String, String>) -> PrepResult<()> {
  let argv = verifier_argv(config);
  let environment = verifier_environment(config);
  let (sender, receiver) = std::sync::mpsc::channel();
  std::thread::spawn(move || {
    let _ = sender.send(run_verifier_in_process(argv, environment));
  });
  match receiver.recv_timeout(std::time::Duration::from_secs_f64(VERIFY_TIMEOUT)) {
    Ok(Ok(())) => Ok(()),
    Ok(Err(detail)) => Err(PrepError::message(detail)),
    Err(_) => Err(PrepError::deadline(format!(
      "child exceeded {VERIFY_TIMEOUT}-second deadline"
    ))),
  }
}

/// One in-process verifier pass; runs on its own thread so the
/// `VERIFY_TIMEOUT` bound can still fail closed like the historical child
/// process did.
fn run_verifier_in_process(
  argv: Vec<String>,
  environment: BTreeMap<String, String>,
) -> std::result::Result<(), String> {
  let previous = public_verifier::set_git_environment_overlay(Some(environment));
  let mut stdin = io::empty();
  let mut stdout: Vec<u8> = Vec::new();
  let outcome = match public_verifier::parse_args(&argv) {
    Ok(args) => public_verifier::run_with(&args, &mut stdin, &mut stdout),
    Err(error) => Err(error),
  };
  public_verifier::set_git_environment_overlay(previous);
  match outcome {
    Ok(()) => Ok(()),
    Err(error) => {
      let mut detail = stdout;
      detail.extend_from_slice(format!("public archive verification failed: {error}\n").as_bytes());
      let detail = String::from_utf8_lossy(&detail);
      Err(format!(
        "public snapshot verification failed (1): {}",
        &detail[..std::cmp::min(4096, detail.len())]
      ))
    }
  }
}

/// Writes the exclusive, private `sot-basic-memory-state-v2` receipt and
/// syncs it and its directory.
pub(super) fn write_state_receipt(
  state_dir: &Path,
  generation: &str,
  manifest_sha256: &str,
  mirror_sha256: &str,
  closure_sha256: &str,
) -> PrepResult<()> {
  let mut receipt = BTreeMap::new();
  for (key, value) in [
    ("schema", "sot-basic-memory-state-v2"),
    ("closure_manifest_sha256", closure_sha256),
    ("public_generation", generation),
    ("public_manifest_sha256", manifest_sha256),
    ("public_mirror_sha256", mirror_sha256),
    ("project", "sot-public"),
    ("project_root", "/workspace"),
    ("config_dir", "/state/config"),
    ("home", "/state/home"),
  ] {
    receipt.insert(key.to_owned(), Value::String(value.to_owned()));
  }
  // `canonical_json` already terminates with exactly one newline, matching
  // the historical `json.dumps(...) + "\n"` receipt bytes.
  let encoded = helper::canonical_json(&Value::Object(receipt.into_iter().collect()));
  let file = File::options()
    .write(true)
    .create_new(true)
    .custom_flags((rustix::fs::OFlags::CLOEXEC | rustix::fs::OFlags::NOFOLLOW).bits() as i32)
    .mode(0o600)
    .open(state_dir.join("sot-public-state.json"))
    .map_err(PrepError::Io)?;
  (&file).write_all(encoded.as_bytes()).map_err(PrepError::Io)?;
  (&file).sync_all().map_err(PrepError::Io)?;
  File::open(state_dir).and_then(|directory| directory.sync_all()).map_err(PrepError::Io)?;
  Ok(())
}

/// Validates the full preparation topology and runs the bounded indexing,
/// mirroring `_prepare`.
pub(super) fn run_preparation(config: &BTreeMap<String, String>) -> PrepResult<BTreeMap<String, String>> {
  let directory_keys = [
    "resource_root",
    "model_cache",
    "public_mirror",
    "state_root",
    "repository",
    "public_source",
    "verifier_home",
  ];
  let mut paths: BTreeMap<String, PathBuf> = BTreeMap::new();
  for key in PREP_CONFIG_FIELDS {
    if NON_PATH_FIELDS.contains(key) {
      continue;
    }
    paths.insert(
      (*key).to_owned(),
      canonical_path(config, key, directory_keys.contains(key))?,
    );
  }
  for key in [
    "runtime_python",
    "git_executable",
    "basic_memory",
    "bubblewrap",
    "mount_executable",
    "umount_executable",
  ] {
    use std::os::unix::fs::MetadataExt as _;
    let metadata = std::fs::metadata(&paths[key]).map_err(PrepError::Io)?;
    if metadata.mode() & 0o111 == 0 {
      return Err(PrepError::message(format!("configured {key} must be executable")));
    }
  }
  if paths["basic_memory"].file_name() != Some(std::ffi::OsStr::new("basic-memory")) {
    return Err(PrepError::message("Basic Memory executable selection is invalid"));
  }
  if paths["git_executable"].file_name() != Some(std::ffi::OsStr::new("git")) {
    return Err(PrepError::message("Git executable selection is invalid"));
  }
  if std::fs::read_dir(&paths["verifier_home"])
    .map_err(PrepError::Io)?
    .next()
    .is_some()
  {
    return Err(PrepError::message("explicit public verifier home must be empty"));
  }
  let manifest_bytes = read_manifest(&paths["manifest"])?;
  let manifest_sha256 = helper::hex_digest(&sha256_bytes(&manifest_bytes));
  if manifest_sha256 != config["manifest_sha256"] {
    return Err(PrepError::message("public manifest does not match the expected digest"));
  }
  run_verifier(config)?;
  if helper::hex_digest(&sha256_bytes(&read_manifest(&paths["manifest"])?)) != manifest_sha256 {
    return Err(PrepError::message("public manifest changed during pre-index verification"));
  }
  let store = helper::store();
  let mut roots: Vec<PathBuf> = Vec::new();
  for key in ["runtime_python", "basic_memory", "bubblewrap", "model_cache"] {
    let root = helper::store_root(&paths[key], &store)?;
    if !roots.contains(&root) {
      roots.push(root);
    }
  }
  roots.sort();
  let (closure, closure_sha256) =
    helper::closure(&paths["closure_manifest"], &roots, &store, None)?;
  helper::check_closure_links(&closure, &store)?;
  index_verified_sources(config, &paths, &closure, &manifest_sha256, &closure_sha256)
}

/// Captures the topology, then indexes inside the captured view, cleaning
/// the scratch mounts in every outcome.
fn index_verified_sources(
  config: &BTreeMap<String, String>,
  paths: &BTreeMap<String, PathBuf>,
  closure: &[PathBuf],
  manifest_sha256: &str,
  closure_sha256: &str,
) -> PrepResult<BTreeMap<String, String>> {
  let mut topology: BTreeMap<String, (PathBuf, String)> = [
    ("repository", "repository", "directory"),
    ("public source", "public_source", "directory"),
    ("public mirror", "public_mirror", "directory"),
    ("dedicated state", "state_root", "directory"),
    ("verifier home", "verifier_home", "directory"),
  ]
  .iter()
  .map(|(label, key, kind)| ((*label).to_owned(), (paths[*key].clone(), (*kind).to_owned())))
  .collect();
  if paths["resource_root"] != paths["repository"] {
    topology.insert(
      "verifier resources".to_owned(),
      (paths["resource_root"].clone(), "directory".to_owned()),
    );
  }
  for path in closure {
    let kind = if path.is_dir() { "directory" } else { "file" };
    topology.insert(
      closure_source_key(path),
      (path.clone(), kind.to_owned()),
    );
  }
  prepare_tmpfs_scratch(&paths["mount_executable"])?;
  let (mut sources, mountinfo, mut scratch) =
    capture_topology(&topology, &paths["mount_executable"], &paths["umount_executable"])?;
  let outcome = (|| -> PrepResult<BTreeMap<String, String>> {
    let state_source = &sources["dedicated state"];
    let state_dir = PathBuf::from(&paths["state_root"]);
    index(
      config,
      paths,
      closure,
      manifest_sha256,
      closure_sha256,
      &sources,
      &mountinfo,
      &state_dir,
    )
    .map(|result| {
      let _ = state_source;
      result
    })
  })();
  helper::cleanup_sources(&mut sources, &mut scratch, &paths["umount_executable"])?;
  outcome
}

/// Reads the closure manifest and returns `(sha-256 hex digest, byte length,
/// mtime)`. The digest must match `closure_from_bytes`, which hashes the
/// content before hex-encoding it.
fn closure_fingerprint(path: &Path) -> PrepResult<(String, u64, (i64, i64))> {
  use std::os::unix::fs::MetadataExt as _;
  let bytes = helper::read_closure_manifest(path)?;
  let metadata = std::fs::metadata(path).map_err(PrepError::Io)?;
  Ok((
    helper::hex_digest(&sha256_bytes(&bytes)),
    bytes.len() as u64,
    (metadata.mtime(), metadata.mtime_nsec()),
  ))
}

/// Fails with a stage-specific diagnostic when the closure manifest bytes
/// differ from the pinned digest.
fn assert_closure_unchanged(path: &Path, closure_sha256: &str, stage: &str) -> PrepResult<()> {
  let (digest, len, mtime) = closure_fingerprint(path)?;
  if digest != closure_sha256 {
    return Err(PrepError::message(format!(
      "Nix closure manifest changed {stage} (path {}, pinned {}, now {} over {} bytes, mtime {}.{:09})",
      path.display(),
      closure_sha256,
      digest,
      len,
      mtime.0,
      mtime.1
    )));
  }
  Ok(())
}

/// The bounded indexing core: state-root checks, home/config/cache layout,
/// `.bmignore`, the two Basic Memory preparation commands, the sealed
/// selector catalogs, and the post-index verifications.
fn index(
  config: &BTreeMap<String, String>,
  paths: &BTreeMap<String, PathBuf>,
  closure: &[PathBuf],
  manifest_sha256: &str,
  closure_sha256: &str,
  sources: &BTreeMap<String, helper::Source>,
  mountinfo: &str,
  state_dir: &Path,
) -> PrepResult<BTreeMap<String, String>> {
  use std::os::unix::fs::MetadataExt as _;
  let state_metadata = std::fs::metadata(state_dir).map_err(PrepError::Io)?;
  if state_metadata.uid() != syscalls::effective_uid()
    || state_metadata.mode() & 0o077 != 0
  {
    return Err(PrepError::message("dedicated public state root must be caller-owned and private"));
  }
  if std::fs::read_dir(state_dir).map_err(PrepError::Io)?.next().is_some() {
    return Err(PrepError::message("dedicated public state root must be empty before preparation"));
  }
  helper::assert_captured_topology(sources, mountinfo)?;
  let mut environment = BTreeMap::new();
  let bubblewrap_parent = Path::new(&config["bubblewrap"])
    .parent()
    .map(|parent| parent.to_string_lossy().into_owned())
    .unwrap_or_default();
  for (key, value) in [
    ("PATH", bubblewrap_parent.as_str()),
    ("LANG", "C"),
    ("LC_ALL", "C"),
    ("PYTHONDONTWRITEBYTECODE", "1"),
  ] {
    environment.insert(key.to_owned(), value.to_owned());
  }
  let mut storage_fds = vec![
    RawFdSafe(sources["public mirror"].fd),
    RawFdSafe(sources["dedicated state"].fd),
  ];
  for path in closure {
    storage_fds.push(RawFdSafe(
      sources[&closure_source_key(path)].fd,
    ));
  }
  let closure_names: Vec<String> = closure.iter().map(|path| path.to_string_lossy().into_owned()).collect();
  for key in ["runtime_python", "basic_memory"] {
    drop(helper::open_checked_executable(
      &helper::Config(config.clone()),
      key,
      sources,
      None,
    )?);
  }
  let executable =
    helper::open_checked_executable(&helper::Config(config.clone()), "bubblewrap", sources, None)?;
  let executable_fd = RawFdSafe(executable.as_raw_fd());
  let indexed = (|| -> PrepResult<(String, String, String)> {
    for name in ["home", "config", "cache"] {
      std::fs::create_dir(state_dir.join(name)).map_err(PrepError::Io)?;
      std::fs::set_permissions(state_dir.join(name), std::fs::Permissions::from_mode(0o700))
        .map_err(PrepError::Io)?;
    }
    let config_dir = state_dir.join("config");
    let ignore = File::options()
      .write(true)
      .create_new(true)
      .mode(0o600)
      .open(config_dir.join(".bmignore"))
      .map_err(PrepError::Io)?;
    (&ignore).write_all(INDEX_IGNORE).map_err(PrepError::Io)?;
    assert_closure_unchanged(&paths["closure_manifest"], closure_sha256, "before Basic Memory project add")?;
    for (stage, command) in [
      (
        "during Basic Memory project add",
        &["project", "add", "sot-public", "/workspace", "--default", "--no-wait", "--local"][..],
      ),
      ("during Basic Memory project index", &["project", "index", "sot-public"][..]),
    ] {
      helper::assert_captured_topology(sources, mountinfo)?;
      let argv = helper::fixed_bwrap_argv(
        &helper::Config(config.clone()),
        sources,
        &closure_names,
        Some(command),
      )?;
      let (status, stdout, stderr) = run_bounded(
        &argv,
        &environment,
        PREP_COMMAND_TIMEOUT,
        &storage_fds,
        Some(executable_fd),
        None,
        OUTPUT_LIMIT,
      )?;
      if status != 0 {
        let mut detail = stdout.clone();
        detail.extend_from_slice(&stderr);
        let detail = String::from_utf8_lossy(&detail);
        return Err(PrepError::message(format!(
          "Basic Memory index preparation failed ({status}): {}",
          &detail[..std::cmp::min(4096, detail.len())]
        )));
      }
      assert_closure_unchanged(&paths["closure_manifest"], closure_sha256, stage)?;
    }
    helper::assert_captured_topology(sources, mountinfo)?;
    let catalogs =
      prepare_skill_catalog(config, paths, sources, closure, executable_fd, &environment, state_dir);
    assert_closure_unchanged(&paths["closure_manifest"], closure_sha256, "during skill catalog preparation")?;
    catalogs
  })();
  drop(executable);
  let (catalog_sha256, bundle_catalog_sha256, rule_catalog_sha256) = indexed?;

  if helper::hex_digest(&sha256_bytes(&read_manifest(&paths["manifest"])?)) != manifest_sha256 {
    return Err(PrepError::message("public manifest changed during indexing"));
  }
  assert_closure_unchanged(&paths["closure_manifest"], closure_sha256, "during index verification")?;
  run_verifier(config)?;
  if helper::hex_digest(&sha256_bytes(&read_manifest(&paths["manifest"])?)) != manifest_sha256 {
    return Err(PrepError::message("public manifest changed during post-index verification"));
  }
  assert_closure_unchanged(&paths["closure_manifest"], closure_sha256, "during post-index verification")?;
  let generation = helper::generation_from_manifest(manifest_sha256)?;
  helper::assert_captured_topology(sources, mountinfo)?;
  let mirror_sha256 = helper::bound_tree_digest(
    helper::Root::Fd(sources["public mirror"].fd),
    &generation,
    "public mirror",
  )?;
  write_state_receipt(state_dir, &generation, manifest_sha256, &mirror_sha256, closure_sha256)?;
  let state_digest = helper::bound_tree_digest(helper::Root::Fd(sources["dedicated state"].fd), &generation, "dedicated state")?;
  let mut result = BTreeMap::new();
  for (key, value) in [
    ("schema", "sot-public-session-preparation-result-v1".to_owned()),
    ("commit", config["commit"].clone()),
    ("manifest_sha256", manifest_sha256.to_owned()),
    ("closure_manifest_sha256", closure_sha256.to_owned()),
    ("public_generation", generation),
    ("public_mirror", paths["public_mirror"].to_string_lossy().into_owned()),
    ("public_mirror_sha256", mirror_sha256),
    ("state_root", paths["state_root"].to_string_lossy().into_owned()),
    ("state_digest", state_digest),
    ("skill_catalog_sha256", catalog_sha256),
    ("bundle_catalog_sha256", bundle_catalog_sha256),
    ("rule_catalog_sha256", rule_catalog_sha256),
  ] {
    result.insert(key.to_owned(), value);
  }
  Ok(result)
}

/// Re-executes this binary inside the caller-selected namespace, keeping the
/// outer namespace descriptors for the handoff check.
pub(super) fn enter_namespace(unshare: &Path, routed: bool) -> PrepResult<()> {
  let metadata = std::fs::symlink_metadata(unshare).map_err(|error| {
    PrepError::message(format!("configured unshare must be a canonical executable file: {error}"))
  })?;
  let canonical = std::fs::canonicalize(unshare).map_err(|error| {
    PrepError::message(format!("configured unshare must be a canonical executable file: {error}"))
  })?;
  if !unshare.is_absolute()
    || canonical != unshare.components().collect::<PathBuf>()
    || !metadata.is_file()
  {
    return Err(PrepError::message("configured unshare must be a canonical executable file"));
  }
  let outer_mount_fd = File::options()
    .read(true)
    .open("/proc/self/ns/mnt")
    .map_err(PrepError::Io)?;
  let outer_user_fd = File::options()
    .read(true)
    .open("/proc/self/ns/user")
    .map_err(PrepError::Io)?;
  let mount_raw = outer_mount_fd.as_raw_fd();
  let user_raw = outer_user_fd.as_raw_fd();
  syscalls::set_inheritable(mount_raw, true).map_err(PrepError::Io)?;
  syscalls::set_inheritable(user_raw, true).map_err(PrepError::Io)?;
  let (program, prefix) = preparation_entry(routed)?;
  let mut argv = vec![
    unshare.to_string_lossy().into_owned(),
    "--user".to_owned(),
    "--map-root-user".to_owned(),
    "--mount".to_owned(),
    "--propagation".to_owned(),
    "private".to_owned(),
    "--".to_owned(),
    program.to_string_lossy().into_owned(),
  ];
  argv.extend(prefix);
  argv.extend([
    "--namespaced".to_owned(),
    mount_raw.to_string(),
    user_raw.to_string(),
    syscalls::effective_uid().to_string(),
    syscalls::effective_gid().to_string(),
  ]);
  let error = Command::new(&argv[0])
    .args(&argv[1..])
    .env_clear()
    .env("LANG", "C")
    .env("LC_ALL", "C")
    .env("PYTHONDONTWRITEBYTECODE", "1")
    .exec();
  Err(PrepError::message(format!("{error}")))
}

/// Attests that the preparation's owned descendants have exited before
/// success, mirroring the SoT `_supervise_preparation`.
pub(super) fn supervise_preparation(unshare: &str, routed: bool) -> PrepResult<i32> {
  syscalls::set_child_subreaper().map_err(PrepError::Io)?;
  let (program, prefix) = preparation_entry(routed)?;
  let mut command = Command::new(program);
  command
    .args(&prefix)
    .arg("--unshare")
    .arg(unshare)
    .stdin(Stdio::inherit())
    .stdout(Stdio::inherit())
    .stderr(Stdio::inherit());
  let parent_pid = std::process::id() as i32;
  let mut child = syscalls::spawn_preexec(
    &mut command,
    &syscalls::Preexec {
      setsid: true,
      pdeathsig: Some(9),
      expected_parent: Some(parent_pid),
      ignore_sigchld: false,
    },
  )
  .map_err(PrepError::Io)?;
  let child_pid = child.id() as i32;
  let cleanup = (|| -> PrepResult<i32> {
    while !supervisor::leader_exit_info(child_pid).map_err(|error| PrepError::message(error.to_string()))? {
      std::thread::sleep(Duration::from_millis(20));
    }
    // Keep the leader unreaped while signalling its original group, so its
    // PID cannot be reused.
    supervisor::signal_owned_group(child_pid, 9, true, false)
      .map_err(|error| PrepError::message(error.to_string()))?;
    let status = child.wait().map_err(PrepError::Io)?;
    if !supervisor::reap_owned_descendants(Instant::now() + Duration::from_secs_f64(supervisor::REAP_GRACE_SECONDS)) {
      return Err(PrepError::message("preparation descendants did not exit before the cleanup deadline"));
    }
    let status = exit_number(status);
    if status != 0 {
      eprintln!("preparation failed ({status}); owned descendants were reaped");
      return Ok(supervisor::ATTESTED_CLEANUP_EXIT);
    }
    Ok(0)
  })();
  if cleanup.is_err() && child.try_wait().map_err(PrepError::Io)?.is_none() {
    let _ = supervisor::leader_exit_info(child_pid);
    let _ = supervisor::signal_owned_group(child_pid, 9, true, false);
    let until = Instant::now() + Duration::from_secs_f64(supervisor::REAP_GRACE_SECONDS);
    loop {
      match child.try_wait() {
        Ok(Some(_)) | Err(_) => break,
        Ok(None) if Instant::now() >= until => break,
        Ok(None) => std::thread::sleep(Duration::from_millis(10)),
      }
    }
  }
  cleanup
}

/// The `main()` contract: dedicated process group, fixed argv routing, and
/// the bounded preparation with its result on stdout.
pub(crate) fn run_main(argv: &[String]) -> PrepResult<i32> {
  if syscalls::getpgrp() != std::process::id() as i32 {
    return Err(PrepError::message("public session preparation requires a dedicated process group"));
  }
  let (argv, routed) = match argv.split_first() {
    Some((first, rest)) if first == PREPARATION_ROUTE => (rest, true),
    _ => (argv, false),
  };
  if argv.len() == 2 && argv[0] == "--supervise" {
    return supervise_preparation(&argv[1], routed);
  }
  if argv.len() == 2 && argv[0] == "--unshare" {
    enter_namespace(Path::new(&argv[1]), routed)?;
    return Ok(0);
  }
  if argv.len() != 5
    || argv[0] != "--namespaced"
    || !argv[1..].iter().all(|arg| arg.is_ascii() && arg.bytes().all(|byte| byte.is_ascii_digit()))
  {
    return Err(PrepError::message("expected fixed preparation namespace handoff"));
  }
  let numbers: Vec<i32> = argv[1..]
    .iter()
    .map(|arg| arg.parse::<i32>().unwrap_or(-1))
    .collect();
  let (outer_mount_fd, outer_user_fd, operator_uid, operator_gid) =
    (numbers[0], numbers[1], numbers[2] as u32, numbers[3] as u32);
  if outer_mount_fd.min(outer_user_fd) <= 2 || outer_mount_fd == outer_user_fd {
    return Err(PrepError::message(
      "preparation namespace descriptors must be distinct and outside standard I/O",
    ));
  }
  let mut raw = Vec::new();
  io::stdin()
    .take(CONFIG_LIMIT as u64 + 1)
    .read_to_end(&mut raw)
    .map_err(PrepError::Io)?;
  let config = read_config(&raw)?;
  let resource_root = canonical_path(&config, "resource_root", true)?;
  let checked = (|| -> PrepResult<()> {
    helper::assert_namespace(outer_mount_fd, outer_user_fd, operator_uid, operator_gid)?;
    Ok(())
  })();
  let _ = syscalls::close(outer_mount_fd);
  let _ = syscalls::close(outer_user_fd);
  checked?;
  let _ = resource_root;
  helper::assert_private_propagation(&helper::read_text_limited(
    Path::new("/proc/self/mountinfo"),
    helper::MOUNTINFO_LIMIT,
    "mountinfo",
  )?)?;
  let result = run_preparation(&config)?;
  // `canonical_json` already appends exactly one trailing newline.
  let encoded = helper::canonical_json(&Value::Object(
    result
      .into_iter()
      .map(|(key, value)| (key, Value::String(value)))
      .collect(),
  ))
  .into_bytes();
  if encoded.len() > OUTPUT_LIMIT {
    return Err(PrepError::message("preparation result exceeded its output limit"));
  }
  io::stdout().write_all(&encoded).map_err(PrepError::Io)?;
  io::stdout().flush().map_err(PrepError::Io)?;
  Ok(0)
}

/// The `__main__` contract: report bounded failures to stderr and exit.
pub fn preparation_main(argv: &[String]) -> i32 {
  match run_main(argv) {
    Ok(status) => status,
    Err(error) => {
      eprintln!("public session preparation failed closed: {error}");
      1
    }
  }
}

/// Runs the fixed tmpfs scratch preparation for topology capture, with a
/// test seam mirroring the SoT helper mock.
fn prepare_tmpfs_scratch(path: &Path) -> PrepResult<()> {
  #[cfg(test)]
  if let Some(result) = hooks::prepare_tmpfs_scratch_override(path) {
    return result;
  }
  helper::prepare_tmpfs_scratch(path)
}

/// Captures the verified source topology, with a test seam mirroring the SoT
/// helper mock.
fn capture_topology(
  topology: &BTreeMap<String, (PathBuf, String)>,
  mount: &Path,
  umount: &Path,
) -> PrepResult<(BTreeMap<String, helper::Source>, String, helper::Scratch)> {
  #[cfg(test)]
  if let Some(result) = hooks::capture_topology_override(topology, mount, umount) {
    return result;
  }
  helper::capture_topology(topology, mount, umount)
}

/// Test seams for the SoT cases that patch `_run_bounded`, the helper, and
/// the preparation child command.
#[cfg(test)]
pub(super) mod hooks {
  use super::*;

  type RunBoundedHook = Box<
    dyn FnMut(
      &[String],
      &BTreeMap<String, String>,
      f64,
      &[RawFdSafe],
      Option<RawFdSafe>,
      Option<&Path>,
      usize,
    ) -> PrepResult<(i32, Vec<u8>, Vec<u8>)>,
  >;

  thread_local! {
    static RUN_BOUNDED: std::cell::RefCell<Option<RunBoundedHook>> =
      const { std::cell::RefCell::new(None) };
    static CHILD_COMMAND: std::cell::RefCell<Option<(PathBuf, Vec<String>)>> =
      const { std::cell::RefCell::new(None) };
    static PREPARE_TMPFS_SCRATCH: std::cell::RefCell<Option<Box<dyn FnMut(&Path) -> PrepResult<()>>>> =
      const { std::cell::RefCell::new(None) };
    static CAPTURE_TOPOLOGY: std::cell::RefCell<
      Option<
        Box<
          dyn FnMut(
            &BTreeMap<String, (PathBuf, String)>,
            &Path,
            &Path,
          ) -> PrepResult<(BTreeMap<String, helper::Source>, String, helper::Scratch)>,
        >,
      >,
    > = const { std::cell::RefCell::new(None) };
  }

  pub(super) fn set_run_bounded(hook: RunBoundedHook) {
    RUN_BOUNDED.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  #[allow(clippy::too_many_arguments)]
  pub(super) fn run_bounded_override(
    argv: &[String],
    env: &BTreeMap<String, String>,
    timeout: f64,
    pass_fds: &[RawFdSafe],
    executable_fd: Option<RawFdSafe>,
    cwd: Option<&Path>,
    output_limit: usize,
  ) -> Option<PrepResult<(i32, Vec<u8>, Vec<u8>)>> {
    RUN_BOUNDED.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed
        .as_mut()
        .map(|hook| hook(argv, env, timeout, pass_fds, executable_fd, cwd, output_limit))
    })
  }

  pub(super) fn set_child_command(command: (PathBuf, Vec<String>)) {
    CHILD_COMMAND.with(|cell| *cell.borrow_mut() = Some(command));
  }

  pub(super) fn child_command_override() -> Option<(PathBuf, Vec<String>)> {
    CHILD_COMMAND.with(|cell| cell.borrow().clone())
  }

  pub(super) fn set_prepare_tmpfs_scratch(hook: Box<dyn FnMut(&Path) -> PrepResult<()>>) {
    PREPARE_TMPFS_SCRATCH.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn prepare_tmpfs_scratch_override(path: &Path) -> Option<PrepResult<()>> {
    PREPARE_TMPFS_SCRATCH.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(path))
    })
  }

  pub(super) fn set_capture_topology(
    hook: Box<
      dyn FnMut(
        &BTreeMap<String, (PathBuf, String)>,
        &Path,
        &Path,
      ) -> PrepResult<(BTreeMap<String, helper::Source>, String, helper::Scratch)>,
    >,
  ) {
    CAPTURE_TOPOLOGY.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn capture_topology_override(
    topology: &BTreeMap<String, (PathBuf, String)>,
    mount: &Path,
    umount: &Path,
  ) -> Option<PrepResult<(BTreeMap<String, helper::Source>, String, helper::Scratch)>> {
    CAPTURE_TOPOLOGY.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(topology, mount, umount))
    })
  }
}

#[cfg(test)]
#[path = "public_session_prepare_tests.rs"]
mod preparation_tests;

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn unsupported_quarantine_attribute_fails_closed() {
    let root = temp_dir().join(format!("preparation-xattr-{}-{:?}", id(), Instant::now()));
    create_dir_all(&root).expect("create mirror fixture");
    assert!(PreparationLease::acquire_with_attribute(&root, "invalid-namespace.attribute").is_err());
    let mut lease = PreparationLease::acquire(&root).expect("valid attribute remains available");
    lease.release_confirmed().expect("release valid lease");
    remove_dir_all(root).expect("remove mirror fixture");
  }

  #[tokio::test]
  async fn killed_owner_leaves_mirror_quarantined() {
    if let Some(root) = configuration::env_os("TEST_KILLED_LEASE_ROOT") {
      let root = PathBuf::from(root);
      let _lease = PreparationLease::acquire(&root).expect("acquire child lease");
      write(root.join("ready"), b"ready").expect("signal child readiness");
      pending::<()>().await;
      return;
    }
    let root = temp_dir().join(format!("preparation-killed-{}-{:?}", id(), Instant::now()));
    create_dir_all(&root).expect("create mirror fixture");
    let mut child = TokioCommand::new(env::current_exe().expect("test executable"))
      .args([
        "--exact",
        "vault::public_session_prepare::tests::killed_owner_leaves_mirror_quarantined",
      ])
      .env(configuration::env_key("TEST_KILLED_LEASE_ROOT"), &root)
      .spawn()
      .expect("start lease owner fixture");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !root.join("ready").exists() {
      assert!(Instant::now() < deadline, "lease owner did not become ready");
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
    child.kill().await.expect("kill lease owner");
    child.wait().await.expect("reap lease owner");
    assert!(
      PreparationLease::acquire(&root).is_err(),
      "killed owner must leave a quarantine"
    );
    remove_dir_all(root).expect("remove quarantined synthetic fixture");
  }

  #[tokio::test]
  async fn cancelled_caller_keeps_mirror_locked_until_owner_finishes() {
    let root = temp_dir().join(format!("preparation-lease-{}-{:?}", id(), Instant::now()));
    create_dir_all(&root).expect("create mirror fixture");
    let lease = PreparationLease::acquire(&root).expect("acquire mirror lease");
    let mut command = TokioCommand::new("sh");
    command.args(["-c", "sleep 0.3"]);
    let owner = start_preparation_owner(command, Instant::now() + Duration::from_secs(5), Vec::new(), lease);
    drop(owner);
    assert!(
      PreparationLease::acquire(&root).is_err(),
      "cancelled caller must not release the mirror"
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
      if let Ok(mut lease) = PreparationLease::acquire(&root) {
        lease.release_confirmed().expect("release completed lease");
        break;
      }
      assert!(Instant::now() < deadline, "completed owner did not release its mirror");
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
    remove_dir_all(root).expect("remove mirror fixture");
  }

  #[tokio::test]
  async fn unconfirmed_preparation_quarantines_mirror_inode() {
    let root = temp_dir().join(format!("preparation-failure-{}-{:?}", id(), Instant::now()));
    create_dir_all(&root).expect("create mirror fixture");
    let lease = PreparationLease::acquire(&root).expect("acquire mirror lease");
    let mut command = TokioCommand::new("sh");
    command.args(["-c", "exit 1"]);
    let output = start_preparation_owner(command, Instant::now() + Duration::from_secs(5), Vec::new(), lease)
      .await
      .expect("join owner")
      .expect("run preparation fixture");
    assert!(!output.status.success());
    assert!(
      PreparationLease::acquire(&root).is_err(),
      "unconfirmed cleanup must retain the mirror lock"
    );
    remove_dir_all(root).expect("unlink fixture without reusing the quarantined inode");
  }

  #[tokio::test]
  async fn attested_failed_preparation_releases_mirror_without_hiding_failure() {
    let root = temp_dir().join(format!("preparation-attested-{}-{:?}", id(), Instant::now()));
    create_dir_all(&root).expect("create mirror fixture");
    let lease = PreparationLease::acquire(&root).expect("acquire mirror lease");
    let mut command = TokioCommand::new("sh");
    command.args(["-c", "echo original-failure >&2; exit 74"]);
    let output = start_preparation_owner(command, Instant::now() + Duration::from_secs(5), Vec::new(), lease)
      .await
      .expect("join owner")
      .expect("run preparation fixture");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("original-failure"));
    let mut lease = PreparationLease::acquire(&root).expect("attested failure releases mirror lease");
    lease.release_confirmed().expect("release confirmed lease");
    remove_dir_all(root).expect("remove mirror fixture");
  }

  #[test]
  fn rejects_extra_fields_and_invalid_digests() {
    let base = r#"{"schema":"sot-public-session-preparation-result-v1","commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","manifest_sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","closure_manifest_sha256":"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff","public_generation":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc","public_mirror":"/mirror","public_mirror_sha256":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd","state_root":"/state","state_digest":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee","skill_catalog_sha256":"9999999999999999999999999999999999999999999999999999999999999999","bundle_catalog_sha256":"8888888888888888888888888888888888888888888888888888888888888888","rule_catalog_sha256":"7777777777777777777777777777777777777777777777777777777777777777"}"#;
    assert!(parse_result(base.as_bytes()).is_ok());
    let extra = base.replace('}', ",\"extra\":true}");
    assert!(parse_result(extra.as_bytes()).is_err());
    let duplicate = base.replacen("\"schema\":", "\"schema\":\"unexpected\",\"schema\":", 1);
    assert!(parse_result(duplicate.as_bytes()).is_err());
    let bad = base.replace(&"d".repeat(64), &"x".repeat(64));
    assert!(parse_result(bad.as_bytes()).is_err());
    let bad_closure = base.replace(&"f".repeat(64), &"F".repeat(64));
    assert!(parse_result(bad_closure.as_bytes()).is_err());
  }
}

#[cfg(test)]
mod closure_digest_tests {
  /// The drift check must hash the manifest content exactly the way
  /// `closure_from_bytes` does. The original port hex-encoded the raw file
  /// bytes instead of their SHA-256, so the check failed unconditionally the
  /// first time any host run ever reached it (2026-12-24, TheOracle).
  #[test]
  fn closure_fingerprint_hashes_content_and_detects_real_changes() {
    let path = std::env::temp_dir().join(format!(
      "sot-closure-fingerprint-{}-{}",
      std::process::id(),
      std::time::Instant::now().elapsed().as_nanos()
    ));
    std::fs::write(&path, b"/nix/store/abc-tool\n").expect("write manifest");
    let (digest, len, _) = super::closure_fingerprint(&path).expect("fingerprint");
    assert_eq!(len, 20);
    // The fingerprint is the SHA-256 of the content, hex-encoded — exactly
    // the digest `closure_from_bytes` pins (never the hex of the raw bytes).
    let expected = super::helper::hex_digest(&super::sha256_bytes(b"/nix/store/abc-tool\n"));
    assert_eq!(digest, expected);
    super::assert_closure_unchanged(&path, &expected, "in the regression test")
      .expect("unchanged file passes");
    std::fs::write(&path, b"/nix/store/abc-toolX\n").expect("rewrite manifest");
    let error = super::assert_closure_unchanged(&path, &expected, "in the regression test")
      .expect_err("changed file fails");
    let message = format!("{error:?}");
    assert!(message.contains("changed in the regression test"), "{message}");
    std::fs::remove_file(&path).ok();
  }
}

#[cfg(test)]
mod state_receipt_round_trip_tests {
  /// The receipt writer and the serving helper's reader must agree byte for
  /// byte: the historical Python receipt was `json.dumps(...) + "\n"` with
  /// exactly one trailing newline, and the Rust writer briefly appended a
  /// second one, which the helper rejected as non-canonical on the first
  /// host run that ever started a real session (2026-12-24, TheOracle).
  #[test]
  fn written_state_receipt_reads_back_as_canonical() {
    let state_dir = std::env::temp_dir().join(format!(
      "sot-receipt-round-trip-{}-{}",
      std::process::id(),
      std::time::Instant::now().elapsed().as_nanos()
    ));
    std::fs::create_dir(&state_dir).expect("state dir");
    let digest = "a".repeat(64);
    super::write_state_receipt(&state_dir, &digest, &digest, &digest, &digest).expect("write receipt");
    let raw = std::fs::read(state_dir.join("sot-public-state.json")).expect("read raw");
    assert_eq!(raw.iter().filter(|byte| **byte == b'\n').count(), 1, "exactly one trailing newline");
    let document = super::helper::read_state_receipt(&state_dir).expect("helper accepts the receipt");
    assert_eq!(document["schema"], serde_json::Value::String("sot-basic-memory-state-v2".to_owned()));
    std::fs::remove_dir_all(&state_dir).ok();
  }
}
