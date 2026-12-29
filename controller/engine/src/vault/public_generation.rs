//! Git-backed verification of an explicitly configured public archive.
//!
//! This module verifies that a supplied source tree, prepared mirror, and manifest correspond to an
//! explicitly supplied Git commit and vault path. It does not validate process topology, construct
//! or validate a Basic Memory launcher, create an MCP session, or authorize broker requests. The
//! verifier subprocess is supervised only within its owned process group; processes that escape
//! that group are outside this narrow helper's contract. The caller explicitly selects the Git
//! executable and repository; system Git configuration remains part of the trusted host setup.

#![cfg_attr(
  not(test),
  expect(
    dead_code,
    reason = "the verified archive prerequisite remains intentionally unwired until topology is supported"
  )
)]

use {
  crate::__internal::prelude::*,
  std::sync::atomic::{
    AtomicU64,
    Ordering,
  },
};

const MAX_VERIFIER_OUTPUT_BYTES: usize = 128 * 1024;
const MAX_MANIFEST_BYTES: u64 = 32 * 1024 * 1024;

/// Monotonic sequence making every verifier pathfile name unique:
/// parallel callers share the process id and a commit's short hash,
/// so pid+commit alone collides (see `write_public_pathfile`).
static PATHFILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Explicit public archive inputs for a Git-backed consistency check.
///
/// Values must come from an intentional trusted configuration path. This type does not establish
/// commit approval or authenticate the repository, and it intentionally has no owner-session or
/// active-pointer input.
#[derive(Clone)]
pub struct PublicArchiveSpec {
  repository: PathBuf,
  commit: String,
  vault_path: String,
  source_root: PathBuf,
  mirror_root: PathBuf,
  manifest: PathBuf,
}

impl PublicArchiveSpec {
  /// Creates an explicit archive specification without consulting an environment or session pointer.
  ///
  /// # Errors
  /// Returns an error when a required path is not absolute or the commit and vault path are empty.
  pub fn explicit(
    repository: PathBuf,
    commit: String,
    vault_path: String,
    source_root: PathBuf,
    mirror_root: PathBuf,
    manifest: PathBuf,
  ) -> Result<Self> {
    for (label, path) in [
      ("repository", repository.as_path()),
      ("public source", source_root.as_path()),
      ("public mirror", mirror_root.as_path()),
      ("manifest", manifest.as_path()),
    ] {
      if !path.is_absolute() {
        return Err(public_archive_error(format!(
          "explicit public archive {label} path must be absolute"
        )));
      }
    }
    if !matches!(commit.len(), 40 | 64)
      || !commit
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
      return Err(public_archive_error(
        "explicit public archive commit must be a full Git object ID",
      ));
    }
    if vault_path.is_empty() || Path::new(&vault_path).is_absolute() {
      return Err(public_archive_error(
        "explicit public archive vault path must be a non-empty relative path",
      ));
    }
    if Path::new(&vault_path).components().any(|component| {
      matches!(
        component,
        Component::CurDir | Component::ParentDir | Component::RootDir | Component::Prefix(_)
      )
    }) {
      return Err(public_archive_error(
        "explicit public archive vault path must not contain dot or parent components",
      ));
    }
    Ok(Self {
      repository,
      commit,
      vault_path,
      source_root,
      mirror_root,
      manifest,
    })
  }

  pub(super) fn repository_root(&self) -> &Path {
    &self.repository
  }

  pub(super) fn source_root(&self) -> &Path {
    &self.source_root
  }

  pub(super) fn mirror_root(&self) -> &Path {
    &self.mirror_root
  }

  pub(super) fn manifest_path(&self) -> &Path {
    &self.manifest
  }
}

/// Explicitly selected runtime for the Git-backed public archive verifier.
///
/// The verifier process itself is the running application binary re-entered
/// through its hidden route (or the standalone verifier bin in tests); the
/// resource root is the fixed code resource root pinned into the verified
/// archive binding, never a script location. This verifier runtime is not a
/// serving runtime.
#[derive(Clone)]
pub struct PublicVerifierRuntime {
  resource_root: PathBuf,
  git_executable: PathBuf,
  home: PathBuf,
  timeout: Duration,
}

impl PublicVerifierRuntime {
  /// Creates an explicitly configured verifier runtime.
  ///
  /// # Errors
  /// Returns an error when a required executable or directory path is not absolute or the deadline is invalid.
  pub fn explicit(resource_root: PathBuf, git_executable: PathBuf, home: PathBuf, timeout: Duration) -> Result<Self> {
    for (label, path) in [
      ("resource root", resource_root.as_path()),
      ("Git executable", git_executable.as_path()),
      ("home", home.as_path()),
    ] {
      if !path.is_absolute() {
        return Err(public_archive_error(format!(
          "explicit public verifier {label} path must be absolute"
        )));
      }
    }
    if timeout.is_zero() || timeout > Duration::from_secs(30) {
      return Err(public_archive_error(
        "explicit public verifier timeout must be between 0 and 30 seconds",
      ));
    }
    Ok(Self {
      resource_root,
      git_executable,
      home,
      timeout,
    })
  }

  pub(super) fn resource_root(&self) -> &Path {
    &self.resource_root
  }

  pub(super) fn git_executable(&self) -> &Path {
    &self.git_executable
  }

  pub(super) fn home(&self) -> &Path {
    &self.home
  }

  pub(super) const fn timeout(&self) -> Duration {
    self.timeout
  }
}

/// A manifest that has been checked against its explicitly supplied Git commit.
///
/// This proves only the verifier's Git/source/mirror correspondence at the time of each check. It
/// does not prove topology stability, launch safety, session identity, or public-only broker access.
#[derive(Clone)]
pub struct VerifiedPublicArchive {
  inputs: Box<ArchiveInputs>,
}

#[derive(Clone)]
struct ArchiveInputs {
  spec: PublicArchiveSpec,
  runtime: PublicVerifierRuntime,
}

impl VerifiedPublicArchive {
  /// Verifies the explicit manifest and returns a revalidatable binding to its inputs.
  ///
  /// # Errors
  /// Returns an error if inputs are malformed, the bounded verifier process fails, or verification
  /// output exceeds configured limits.
  pub async fn verify(spec: PublicArchiveSpec, runtime: PublicVerifierRuntime) -> Result<Self> {
    validate_inputs(&spec, &runtime)?;
    run_verifier(&spec, &runtime, VerificationInput::None).await?;
    Ok(Self {
      inputs: Box::new(ArchiveInputs { spec, runtime }),
    })
  }

  /// Rechecks the same explicit Git/source/mirror/manifest binding.
  ///
  /// # Errors
  /// Returns an error if the verifier cannot complete successfully or the binding has changed.
  pub async fn revalidate(&self) -> Result<()> {
    validate_inputs(&self.inputs.spec, &self.inputs.runtime)?;
    run_verifier(&self.inputs.spec, &self.inputs.runtime, VerificationInput::None).await
  }

  /// Returns the explicitly supplied Git commit identifier.
  pub fn commit(&self) -> &str {
    &self.inputs.spec.commit
  }

  /// Returns the explicitly configured repository root.
  pub(super) fn repository_root(&self) -> &Path {
    &self.inputs.spec.repository
  }

  /// Returns the explicitly verified public source root.
  pub(super) fn source_root(&self) -> &Path {
    &self.inputs.spec.source_root
  }

  /// Returns the prepared public mirror root bound by this verifier input.
  pub(super) fn mirror_root(&self) -> &Path {
    &self.inputs.spec.mirror_root
  }

  /// Returns the manifest path whose bytes are revalidated for generation binding.
  pub(super) fn manifest_path(&self) -> &Path {
    &self.inputs.spec.manifest
  }

  /// Returns the vault subtree path selected by the explicit verifier input.
  pub(super) fn vault_path(&self) -> &str {
    &self.inputs.spec.vault_path
  }

  /// Returns the explicitly configured Git executable used for manifest verification.
  pub(super) fn git_executable(&self) -> &Path {
    &self.inputs.runtime.git_executable
  }

  /// Returns the fixed code resource root used to verify this archive.
  pub(super) fn resource_root(&self) -> &Path {
    &self.inputs.runtime.resource_root
  }

  /// Returns the runtime that verified the archive for preparation rechecks.
  pub(super) fn verifier_runtime(&self) -> &PublicVerifierRuntime {
    &self.inputs.runtime
  }

  /// Returns the digest of stable manifest bytes checked by the verifier on both sides of the read.
  ///
  /// This is a local consistency binding, not a signature or approval proof. Same-user changes can
  /// race filesystem checks, and the caller must retain this value as its immutable expectation.
  pub(super) async fn manifest_sha256(&self) -> Result<String> {
    self.revalidate().await?;
    let first = read_stable_manifest(&self.inputs.spec.manifest)?;
    self.revalidate().await?;
    let second = read_stable_manifest(&self.inputs.spec.manifest)?;
    if first != second {
      return Err(public_archive_error("public manifest changed while binding its digest"));
    }
    Ok(hex_digest(&Sha256::digest(first)))
  }

  /// Checks one response body against the exact Git blob named by the verified public manifest.
  ///
  /// # Errors
  /// Returns an error if the path is unsafe, archive inputs changed, the manifest no longer matches
  /// the pinned Git tree, or the supplied bytes differ from that path's Git blob.
  pub(super) async fn verify_public_entry(&self, path: &str, bytes: &[u8]) -> Result<()> {
    let relative = Path::new(path);
    if relative.is_absolute()
      || relative.as_os_str().is_empty()
      || relative
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
      return Err(public_archive_error(
        "served public entry path is not a normalized relative path",
      ));
    }
    run_verifier(
      &self.inputs.spec,
      &self.inputs.runtime,
      VerificationInput::Entry(path, bytes),
    )
    .await
  }

  /// Verifies a bounded collection of captured public bytes in one Git-backed verifier run.
  pub(super) async fn verify_public_entries(&self, entries: &[(String, Vec<u8>)]) -> Result<()> {
    self.verify_public_entries_with_prefixes(entries, &[]).await
  }

  /// Also verifies that the captured paths cover every Git entry under each bundle prefix.
  pub(super) async fn verify_public_entries_with_prefixes(
    &self,
    entries: &[(String, Vec<u8>)],
    prefixes: &[String],
  ) -> Result<()> {
    if entries.len() > 512 {
      return Err(public_archive_error("served public batch exceeds its entry limit"));
    }
    let mut seen = HashSet::new();
    let mut total = 0_usize;
    let mut records = Vec::with_capacity(entries.len());
    for (path, bytes) in entries {
      let relative = Path::new(path);
      if path.len() > 1024
        || relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative
          .components()
          .any(|component| !matches!(component, Component::Normal(_)))
        || !seen.insert(path)
      {
        return Err(public_archive_error(
          "served public batch contains an invalid or duplicate path",
        ));
      }
      total = total.saturating_add(bytes.len());
      if total > 16 * 1024 * 1024 {
        return Err(public_archive_error(
          "served public batch exceeds its decoded byte limit",
        ));
      }
      records.push(json!({"path":path,"data":BASE64_STANDARD.encode(bytes)}));
    }
    let batch =
      serde_json::to_vec(&records).map_err(|error| public_archive_error(format!("encode public batch: {error}")))?;
    if batch.len() > 24_000_000 {
      return Err(public_archive_error(
        "served public batch exceeds its encoded byte limit",
      ));
    }
    run_verifier(
      &self.inputs.spec,
      &self.inputs.runtime,
      VerificationInput::Batch(&batch, prefixes),
    )
    .await
  }
}

fn read_stable_manifest(path: &Path) -> Result<Vec<u8>> {
  let mut file = OpenOptions::new()
    .read(true)
    .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
    .open(path)
    .map_err(|source| Error::File {
      context: "could not open verified public manifest without following links",
      path: path.to_path_buf(),
      source,
    })?;
  let before = file.metadata().map_err(|source| Error::File {
    context: "could not inspect verified public manifest",
    path: path.to_path_buf(),
    source,
  })?;
  if !before.is_file() || before.len() > MAX_MANIFEST_BYTES {
    return Err(public_archive_error(
      "verified public manifest is not a bounded regular file",
    ));
  }
  let capacity = usize::try_from(before.len()).map_err(|error| {
    public_archive_error(format!(
      "verified public manifest size does not fit this target: {error}"
    ))
  })?;
  let mut bytes = Vec::with_capacity(capacity);
  (&mut file)
    .take(MAX_MANIFEST_BYTES + 1)
    .read_to_end(&mut bytes)
    .map_err(|source| Error::File {
      context: "could not read verified public manifest",
      path: path.to_path_buf(),
      source,
    })?;
  let after = file.metadata().map_err(|source| Error::File {
    context: "could not reinspect verified public manifest",
    path: path.to_path_buf(),
    source,
  })?;
  if bytes.len() as u64 > MAX_MANIFEST_BYTES
    || (
      before.dev(),
      before.ino(),
      before.size(),
      before.mtime(),
      before.ctime(),
    ) != (after.dev(), after.ino(), after.size(), after.mtime(), after.ctime())
  {
    return Err(public_archive_error(
      "verified public manifest changed while it was read",
    ));
  }
  Ok(bytes)
}

fn validate_inputs(spec: &PublicArchiveSpec, runtime: &PublicVerifierRuntime) -> Result<()> {
  for (label, path, directory) in [
    ("repository", spec.repository.as_path(), true),
    ("public source", spec.source_root.as_path(), true),
    ("public mirror", spec.mirror_root.as_path(), true),
    ("manifest", spec.manifest.as_path(), false),
    ("resource root", runtime.resource_root.as_path(), true),
    ("Git executable", runtime.git_executable.as_path(), false),
    ("home", runtime.home.as_path(), true),
  ] {
    let metadata = fs::symlink_metadata(path).map_err(|source| Error::File {
      context: "could not inspect explicit public verifier input",
      path: path.to_path_buf(),
      source,
    })?;
    if metadata.file_type().is_symlink() || (directory && !metadata.is_dir()) || (!directory && !metadata.is_file()) {
      return Err(public_archive_error(format!(
        "explicit public verifier {label} has an unsupported file type"
      )));
    }
  }
  if fs::read_dir(&runtime.home)
    .map_err(|source| Error::File {
      context: "could not inspect explicit public verifier home",
      path: runtime.home.clone(),
      source,
    })?
    .next()
    .is_some()
  {
    return Err(public_archive_error("explicit public verifier home must be empty"));
  }
  {
    let (label, path) = ("Git executable", runtime.git_executable.as_path());
    let metadata = fs::symlink_metadata(path).map_err(|source| Error::File {
      context: "could not inspect explicit public verifier executable",
      path: path.to_path_buf(),
      source,
    })?;
    if metadata.permissions().mode() & 0o111 == 0 {
      return Err(public_archive_error(format!(
        "explicit public verifier {label} must be executable"
      )));
    }
  }
  if runtime.git_executable.file_name() != Some(OsStr::new("git")) {
    return Err(public_archive_error(
      "explicit Git executable must be named git because the verifier resolves it through PATH",
    ));
  }
  let git_directory = runtime
    .git_executable
    .parent()
    .ok_or_else(|| public_archive_error("explicit Git executable has no parent directory"))?;
  if git_directory.as_os_str().as_bytes().contains(&b':') {
    return Err(public_archive_error(
      "explicit Git directory cannot contain a PATH separator",
    ));
  }
  Ok(())
}

/// Write the content crate's flag-selected projection pairs for the
/// verifier's `--public-paths`, so verification never shells out to cargo.
pub fn write_public_pathfile(
  repository: &Path,
  commit: &str,
  vault_path: &str,
  git: &Path,
) -> std::result::Result<PathBuf, String> {
  let trimmed = vault_path.strip_suffix('/').unwrap_or(vault_path);
  let prefix = if trimmed == "." { "" } else { trimmed };
  let staged = content::projection::select(git, repository, commit, prefix, "public")
    .map_err(|error| format!("public projection selection failed: {error}"))?;
  let mut stream = Vec::new();
  for entry in &staged {
    stream.extend_from_slice(entry.repository_path.as_bytes());
    stream.push(0);
    stream.extend_from_slice(entry.staged_path.as_bytes());
    stream.push(0);
  }
  let short_commit = &commit[..commit.len().min(12)];
  let sequence = PATHFILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
  let path = std::env::temp_dir().join(format!(
    "public-paths-{}-{short_commit}-{sequence}.bin",
    std::process::id()
  ));
  std::fs::write(&path, stream).map_err(|error| format!("could not write the public pathlist: {error}"))?;
  Ok(path)
}

/// Test-only override for the verifier process command, so timeout and
/// process-group semantics stay testable without a scriptable interpreter.
///
/// The override is thread-local: each `#[tokio::test]` drives a
/// current-thread runtime on its own test thread, so parallel tests never
/// observe another test's stand-in.
#[cfg(test)]
pub(super) mod verifier_hooks {
  use std::cell::RefCell;

  thread_local! {
    static OVERRIDE: RefCell<Option<(std::path::PathBuf, Vec<String>)>> =
      const { RefCell::new(None) };
  }

  /// Installs a verifier stand-in for one test and clears it on drop, even
  /// when the test panics.
  pub(in crate::vault) fn override_guard(program: std::path::PathBuf, prefix: Vec<String>) -> OverrideGuard {
    OVERRIDE.with(|slot| *slot.borrow_mut() = Some((program, prefix)));
    OverrideGuard
  }

  pub(in crate::vault) struct OverrideGuard;

  impl Drop for OverrideGuard {
    fn drop(&mut self) {
      OVERRIDE.with(|slot| *slot.borrow_mut() = None);
    }
  }

  pub(super) fn override_command() -> Option<(std::path::PathBuf, Vec<String>)> {
    OVERRIDE.with(|slot| slot.borrow().clone())
  }
}

/// Resolves the verifier process: the running binary re-entered through its
/// hidden route in the shipped app, the standalone verifier bin in tests, or
/// a test-installed stand-in.
pub(super) fn resolve_verifier_command() -> std::result::Result<(PathBuf, Vec<String>), String> {
  #[cfg(test)]
  if let Some(pair) = verifier_hooks::override_command() {
    return Ok(pair);
  }
  super::process_entry::self_exec_entry("public-verifier", super::public_verifier::VERIFIER_ROUTE, None)
}

fn public_archive_error(detail: impl Into<String>) -> Error {
  Error::PublicArchiveVerification { detail: detail.into() }
}

fn hex_digest(bytes: &[u8]) -> String {
  let mut output = String::with_capacity(bytes.len() * 2);
  for byte in bytes {
    let _ = write!(&mut output, "{byte:02x}");
  }
  output
}

struct CapturedOutput {
  bytes: Vec<u8>,
}

struct VerifierOutput {
  status: ExitStatus,
  stdout: CapturedOutput,
  stderr: CapturedOutput,
}

pub(super) struct BoundedPublicProcessOutput {
  pub(super) status: ExitStatus,
  pub(super) stdout: Vec<u8>,
  pub(super) stderr: Vec<u8>,
}

/// Runs one fixed public-session helper under the same bounded process-group contract as the verifier.
pub(super) async fn run_bounded_public_process(
  command: TokioCommand,
  deadline: Instant,
  stdin_data: &[u8],
) -> Result<BoundedPublicProcessOutput> {
  let output = run_bounded_command_until(command, deadline, Some(stdin_data)).await?;
  Ok(BoundedPublicProcessOutput {
    status: output.status,
    stdout: output.stdout.bytes,
    stderr: output.stderr.bytes,
  })
}

enum VerificationInput<'a> {
  None,
  Entry(&'a str, &'a [u8]),
  Batch(&'a [u8], &'a [String]),
}

#[expect(
  clippy::too_many_lines,
  reason = "The verifier command carries its explicit selection inputs."
)]
fn run_verifier<'a>(
  spec: &'a PublicArchiveSpec,
  runtime: &'a PublicVerifierRuntime,
  input: VerificationInput<'a>,
) -> impl Future<Output = Result<()>> + Send + 'a {
  Box::pin(async move {
    let deadline = Instant::now() + runtime.timeout;
    let mut root_command = TokioCommand::new(&runtime.git_executable);
    root_command
      .env_clear()
      .env("HOME", &runtime.home)
      .env("GIT_NO_REPLACE_OBJECTS", "1")
      .env("GIT_TERMINAL_PROMPT", "0")
      .env("GIT_NO_LAZY_FETCH", "1")
      .env("GIT_ALLOW_PROTOCOL", "")
      .arg("-C")
      .arg(&spec.repository)
      .arg("rev-parse")
      .arg("--show-toplevel");
    let root_output = run_bounded_command_until(root_command, deadline, None).await?;
    if !root_output.status.success() {
      return Err(public_archive_error(format!(
        "could not identify the explicit Git repository root: {}",
        String::from_utf8_lossy(&root_output.stderr.bytes)
      )));
    }
    let repository = spec.repository.canonicalize().map_err(|source| Error::File {
      context: "could not resolve explicit public archive repository",
      path: spec.repository.clone(),
      source,
    })?;
    let mut expected_root = repository.as_os_str().as_bytes().to_vec();
    expected_root.push(b'\n');
    if root_output.stdout.bytes != expected_root {
      return Err(public_archive_error(
        "explicit repository path does not name the selected Git worktree root",
      ));
    }

    let git_directory = runtime
      .git_executable
      .parent()
      .ok_or_else(|| public_archive_error("explicit Git executable has no parent directory"))?;
    let (verifier_program, verifier_prefix) = resolve_verifier_command().map_err(public_archive_error)?;
    let mut command = TokioCommand::new(verifier_program);
    command
      .env_clear()
      .env("PATH", git_directory)
      .env("HOME", &runtime.home)
      .env("GIT_NO_REPLACE_OBJECTS", "1")
      .env("GIT_TERMINAL_PROMPT", "0")
      .env("GIT_NO_LAZY_FETCH", "1")
      .env("GIT_ALLOW_PROTOCOL", "")
      .current_dir(&spec.repository)
      .args(&verifier_prefix)
      .arg(&spec.repository)
      .arg(&spec.commit)
      .arg(&spec.vault_path)
      .arg(&spec.source_root)
      .arg(&spec.mirror_root)
      .arg("--public-paths")
      .arg(
        write_public_pathfile(
          &spec.repository,
          &spec.commit,
          &spec.vault_path,
          &runtime.git_executable,
        )
        .map_err(public_archive_error)?,
      )
      .arg("--prepared-shape")
      .arg("--prepared-project")
      .arg("sot-public")
      .arg("--verify-manifest")
      .arg(&spec.manifest)
      .arg("--timeout-seconds")
      .arg(runtime.timeout.as_secs_f64().to_string())
      .stdout(Stdio::piped())
      .stderr(Stdio::piped());
    let input = match input {
      VerificationInput::None => None,
      VerificationInput::Entry(path, bytes) => {
        command
          .arg("--verify-entry")
          .arg(path)
          .arg("--verify-entry-size")
          .arg(bytes.len().to_string());
        Some(bytes)
      }
      VerificationInput::Batch(bytes, prefixes) => {
        command.arg("--verify-batch-size").arg(bytes.len().to_string());
        for prefix in prefixes {
          command.arg("--verify-complete-prefix").arg(prefix);
        }
        Some(bytes)
      }
    };
    let output = run_bounded_command_until(command, deadline, input).await?;
    if !output.status.success() {
      return Err(public_archive_error(format!(
        "public Git manifest verification failed: {}{}",
        String::from_utf8_lossy(&output.stderr.bytes),
        String::from_utf8_lossy(&output.stdout.bytes)
      )));
    }
    Ok(())
  })
}

async fn run_bounded_command(command: TokioCommand, timeout_after: Duration) -> Result<VerifierOutput> {
  run_bounded_command_until(command, Instant::now() + timeout_after, None).await
}

fn run_bounded_command_until(
  mut command: TokioCommand,
  deadline: Instant,
  stdin_data: Option<&[u8]>,
) -> impl Future<Output = Result<VerifierOutput>> + Send + '_ {
  Box::pin(async move {
    if Instant::now() >= deadline {
      return Err(public_archive_error(
        "public archive verifier deadline expired before process start",
      ));
    }
    command
      .stdin(if stdin_data.is_some() {
        Stdio::piped()
      } else {
        Stdio::null()
      })
      .stdout(Stdio::piped())
      .stderr(Stdio::piped());
    command.as_std_mut().process_group(0);
    let mut child = command.spawn().map_err(|source| Error::Io {
      context: "could not start explicit public archive verifier",
      source,
    })?;
    let pid = child
      .id()
      .ok_or_else(|| public_archive_error("public archive verifier has no process ID"))?;
    let mut process_group = ProcessGroupGuard::new(pid)?;
    let stdout = child
      .stdout
      .take()
      .ok_or_else(|| public_archive_error("public archive verifier stdout is unavailable"))?;
    let stderr = child
      .stderr
      .take()
      .ok_or_else(|| public_archive_error("public archive verifier stderr is unavailable"))?;
    let stdin = if stdin_data.is_some() {
      Some(
        child
          .stdin
          .take()
          .ok_or_else(|| public_archive_error("public archive verifier stdin is unavailable"))?,
      )
    } else {
      None
    };
    let read_result = Box::pin(timeout_at(deadline.into(), async {
      if let (Some(mut stdin), Some(data)) = (stdin, stdin_data) {
        let write = async {
          stdin.write_all(data).await.map_err(|source| Error::Io {
            context: "could not send served public entry to verifier",
            source,
          })?;
          drop(stdin);
          Ok::<(), Error>(())
        };
        let (stdout, stderr, ()) = try_join!(capture_output(stdout), capture_output(stderr), write)?;
        Ok((stdout, stderr))
      } else {
        let (stdout, stderr) = try_join!(capture_output(stdout), capture_output(stderr))?;
        Ok((stdout, stderr))
      }
    }))
    .await;
    let (stdout, stderr) = match read_result {
      Ok(Ok(output)) => output,
      Ok(Err(error)) => return Err(error),
      Err(_) => {
        return Err(public_archive_error(
          "public archive verifier exceeded its process and pipe deadline",
        ));
      }
    };

    // Keep the direct child unreaped until both owned pipes have closed and waitid confirms exit.
    // If timeout, overflow, or cancellation occurs above, the armed guard still has an unreused
    // process-group ID to signal. On success, terminate remaining group members before reaping.
    wait_for_leader_exit(&mut process_group, deadline).await?;
    process_group.terminate_and_disarm()?;
    let remaining = deadline.saturating_duration_since(Instant::now());
    let status = match timeout(remaining, child.wait()).await {
      Ok(Ok(status)) => status,
      Ok(Err(error)) => {
        return Err(Error::Io {
          context: "could not wait for public archive verifier",
          source: error,
        });
      }
      Err(_) => {
        return Err(public_archive_error(
          "public archive verifier exceeded its process and pipe deadline",
        ));
      }
    };
    Ok(VerifierOutput { status, stdout, stderr })
  })
}

async fn wait_for_leader_exit(process_group: &mut ProcessGroupGuard, deadline: Instant) -> Result<()> {
  loop {
    if Instant::now() >= deadline {
      return Err(public_archive_error(
        "public archive verifier exceeded its process and pipe deadline",
      ));
    }
    let status = match waitid(
      WaitId::Pid(process_group.pid),
      WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
    ) {
      Ok(status) => status,
      Err(error) if error == Errno::CHILD => {
        process_group.disarm();
        return Err(Error::PublicArchiveWait(error));
      }
      Err(error) => return Err(Error::PublicArchiveWait(error)),
    };
    if status.is_some() {
      return Ok(());
    }
    sleep(Duration::from_millis(5).min(deadline.saturating_duration_since(Instant::now()))).await;
  }
}

async fn capture_output<R: AsyncRead + Unpin>(mut reader: R) -> Result<CapturedOutput> {
  let mut bytes = Vec::new();
  let mut buffer = [0_u8; 8_192];
  loop {
    let count = reader.read(&mut buffer).await.map_err(|source| Error::Io {
      context: "could not read public archive verifier output",
      source,
    })?;
    if count == 0 {
      break;
    }
    let remaining = MAX_VERIFIER_OUTPUT_BYTES.saturating_sub(bytes.len());
    if count > remaining {
      return Err(public_archive_error(
        "public archive verifier output exceeded its configured byte limit",
      ));
    }
    bytes.extend_from_slice(&buffer[..count]);
  }
  Ok(CapturedOutput { bytes })
}

struct ProcessGroupGuard {
  pid: Pid,
  armed: bool,
}

impl ProcessGroupGuard {
  fn new(child_pid: u32) -> Result<Self> {
    let child_pid = i32::try_from(child_pid)
      .ok()
      .and_then(Pid::from_raw)
      .ok_or_else(|| public_archive_error("public archive verifier process ID is invalid"))?;
    Ok(Self {
      pid: child_pid,
      armed: true,
    })
  }

  const fn disarm(&mut self) {
    self.armed = false;
  }

  fn terminate_and_disarm(&mut self) -> Result<()> {
    match kill_process_group(self.pid, Signal::KILL) {
      Ok(()) => {
        self.armed = false;
        Ok(())
      }
      Err(error) if error == Errno::SRCH => {
        self.armed = false;
        Ok(())
      }
      Err(error) => Err(Error::PublicArchiveSignal(error)),
    }
  }
}

impl Drop for ProcessGroupGuard {
  fn drop(&mut self) {
    if self.armed {
      let _ = kill_process_group(self.pid, Signal::KILL);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(0);

  #[tokio::test]
  async fn bounded_runner_preserves_spawn_error_source() {
    let root = test_root();
    let missing_executable = root.join("missing-executable");
    let Err(error) = run_bounded_command(TokioCommand::new(missing_executable), Duration::from_secs(1)).await else {
      panic!("a nonexistent executable must fail to spawn");
    };
    assert!(matches!(error, Error::Io { source, .. } if source.kind() == ErrorKind::NotFound));
    fs::remove_dir(&root).expect("remove empty verifier runner test directory");
  }

  #[tokio::test]
  async fn bounded_runner_does_not_spawn_after_deadline() {
    let root = test_root();
    let missing_executable = root.join("missing-executable");
    assert!(!missing_executable.exists());
    let expired = Instant::now()
      .checked_sub(Duration::from_millis(1))
      .expect("monotonic clock supports a past deadline");
    let Err(error) = run_bounded_command_until(TokioCommand::new(missing_executable), expired, None).await else {
      panic!("an expired deadline must prevent process startup");
    };
    assert!(
      matches!(error, Error::PublicArchiveVerification { ref detail } if detail == "public archive verifier deadline expired before process start"),
      "unexpected expired-deadline result: {error}"
    );
    fs::remove_dir(&root).expect("remove empty verifier runner test directory");
  }

  #[tokio::test]
  async fn bounded_runner_kills_exited_leader_group_when_descendant_holds_pipes() {
    let root = test_root();
    let ready = root.join("descendant.pid");
    let script = concat!(
      "sleep 30 &\n",
      "child=$!\n",
      "start=$(awk '{print $22}' \"/proc/$child/stat\")\n",
      "printf '%s %s' \"$child\" \"$start\" > \"$FIXTURE_READY\"\n",
      "exit 0\n",
    );
    let mut command = shell_command(script);
    command.env("FIXTURE_READY", &ready);
    let result = run_bounded_command(command, Duration::from_secs(2)).await;
    assert!(
      result.is_err_and(|error| error.to_string().contains("exceeded its process and pipe deadline")),
      "an exited leader with an inherited descendant pipe must hit the deadline"
    );
    let (pid, start_time) = wait_for_identity(&ready).await;
    await_termination(pid, &start_time).await;
    fs::remove_file(&ready).expect("remove descendant readiness marker");
    fs::remove_dir(&root).expect("remove empty verifier runner test directory");
  }

  #[tokio::test]
  async fn bounded_runner_waits_for_leader_after_both_pipes_close() {
    let script = "exec 1>&- 2>&-\nsleep 0.1";
    let started = Instant::now();
    let result = run_bounded_command(shell_command(script), Duration::from_secs(2)).await;
    let output = result.expect("a leader that closes pipes then exits successfully should pass");
    assert!(output.status.success());
    assert!(started.elapsed() >= Duration::from_millis(80));
  }

  #[tokio::test]
  async fn bounded_runner_fails_immediately_on_output_overflow() {
    let script = format!(
      "head -c {} /dev/zero | tr '\\0' x\nsleep 30",
      MAX_VERIFIER_OUTPUT_BYTES + 1
    );
    let started = Instant::now();
    let result = run_bounded_command(shell_command(&script), Duration::from_secs(10)).await;
    assert!(result.is_err_and(|error| error.to_string().contains("exceeded its configured byte limit")));
    assert!(
      started.elapsed() < Duration::from_secs(3),
      "overflow should fail before the process deadline"
    );
  }

  #[tokio::test]
  async fn cancellation_kills_the_owned_process_group_and_pipe_reads() {
    let root = test_root();
    let ready = root.join("descendant.pid");
    let script = concat!(
      "sleep 30 &\n",
      "child=$!\n",
      "start=$(awk '{print $22}' \"/proc/$child/stat\")\n",
      "printf '%s %s' \"$child\" \"$start\" > \"$FIXTURE_READY\"\n",
      "sleep 30\n",
    );
    let mut command = shell_command(script);
    command.env("FIXTURE_READY", &ready);
    let runner = spawn(run_bounded_command(command, Duration::from_secs(10)));
    let (pid, start_time) = wait_for_identity(&ready).await;
    runner.abort();
    let _ = runner.await;
    await_termination(pid, &start_time).await;
    fs::remove_file(&ready).expect("remove descendant readiness marker");
    fs::remove_dir(&root).expect("remove empty verifier runner test directory");
  }

  fn shell_command(script: &str) -> TokioCommand {
    let sh = env::split_paths(&configuration::external_os("PATH").expect("test PATH is set"))
      .map(|directory| directory.join("sh"))
      .find(|candidate| candidate.is_file())
      .expect("sh is available");
    let mut command = TokioCommand::new(sh);
    command.arg("-c").arg(script);
    command
  }

  fn test_root() -> PathBuf {
    let id = NEXT_TEST_ID.fetch_add(1, Ordering::Relaxed);
    let root = env::temp_dir().join(format!("public-verifier-{}-{id}", std::process::id()));
    fs::create_dir(&root).expect("create unique verifier runner test directory");
    root
  }

  async fn wait_for_identity(path: &Path) -> (u32, String) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
      if let Ok(value) = fs::read_to_string(path)
        && let Some((pid, start_time)) = value.split_once(' ')
        && let (Ok(pid), true) = (pid.parse(), !start_time.is_empty())
      {
        return (pid, start_time.to_owned());
      }
      assert!(
        Instant::now() < deadline,
        "child process should publish its ready marker"
      );
      sleep(Duration::from_millis(10)).await;
    }
  }

  async fn await_termination(pid: u32, original_start_time: &str) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
      if process_identity(pid).is_none_or(|(state, start_time)| state == 'Z' || start_time != original_start_time) {
        return;
      }
      assert!(
        Instant::now() < deadline,
        "the original descendant should stop after process-group kill"
      );
      sleep(Duration::from_millis(10)).await;
    }
  }

  fn process_identity(pid: u32) -> Option<(char, String)> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields = stat.rsplit_once(") ")?.1.split_whitespace().collect::<Vec<_>>();
    let state = fields.first()?.chars().next()?;
    let start_time = (*fields.get(19)?).to_owned();
    Some((state, start_time))
  }
}
