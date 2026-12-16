//! Bounded producer for a fresh, dedicated public Basic Memory index.
//!
//! The output records point-in-time consistency digests. It is not authenticated provenance.

use crate::__internal::prelude::*;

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
  let mut command = TokioCommand::new(&paths.interpreter);
  command
    .arg(&paths.script)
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

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn unsupported_quarantine_attribute_fails_closed() {
    let root = temp_dir().join(format!("sot-preparation-xattr-{}-{:?}", id(), Instant::now()));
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
    let root = temp_dir().join(format!("sot-preparation-killed-{}-{:?}", id(), Instant::now()));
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
    let root = temp_dir().join(format!("sot-preparation-lease-{}-{:?}", id(), Instant::now()));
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
    let root = temp_dir().join(format!("sot-preparation-failure-{}-{:?}", id(), Instant::now()));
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
    let root = temp_dir().join(format!("sot-preparation-attested-{}-{:?}", id(), Instant::now()));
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
