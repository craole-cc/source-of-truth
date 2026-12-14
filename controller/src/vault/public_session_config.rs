//! Binds explicit serving runtime paths and generation expectations to a verified public archive.
//!
//! This module creates only a private fixed-helper configuration and `SupervisorInputs`. It does not
//! authenticate an operator, prove that Basic Memory indexed the mirror, validate mount topology, or
//! establish same-user isolation. The generation and digests are local consistency expectations.

use crate::__internal::prelude::*;

const CONFIG_LIMIT: usize = 64 * 1024;
const SKILL_CATALOG_LIMIT: usize = 4_000_000;

/// Operator-selected paths for one public serving runtime and its dedicated writable state.
///
/// Every field is explicit; this type never consults an environment variable, active launcher pointer,
/// or owner-session configuration. The supplied `resource_root` selects fixed helper scripts by path.
pub(super) struct PublicServingRuntime {
  resource_root: PathBuf,
  runtime_python: PathBuf,
  unshare: PathBuf,
  bubblewrap: PathBuf,
  basic_memory: PathBuf,
  model_cache: PathBuf,
  mount_executable: PathBuf,
  umount_executable: PathBuf,
  closure_manifest: PathBuf,
  public_mirror: PathBuf,
  state_root: PathBuf,
  config_path: PathBuf,
}

/// Explicit serving paths grouped as one operator-supplied runtime selection.
pub struct PublicServingRuntimePaths {
  /// Trusted checkout containing the fixed helper resources.
  pub resource_root: PathBuf,
  /// Pinned Python interpreter for preparation and the public helper.
  pub runtime_python: PathBuf,
  /// Pinned unshare executable used by the supervisor.
  pub unshare: PathBuf,
  /// Pinned Bubblewrap executable used by the helper.
  pub bubblewrap: PathBuf,
  /// Pinned Basic Memory executable.
  pub basic_memory: PathBuf,
  /// Pinned embedding model cache.
  pub model_cache: PathBuf,
  /// Pinned mount executable.
  pub mount_executable: PathBuf,
  /// Pinned unmount executable.
  pub umount_executable: PathBuf,
  /// Bounded manifest of the serving runtime closure.
  pub closure_manifest: PathBuf,
  /// Explicit verified public mirror root mounted at `/workspace`.
  pub public_mirror: PathBuf,
  /// Dedicated writable Basic Memory state directory.
  pub state_root: PathBuf,
  /// A fresh target path per installation; configuration files are created exclusively and retained on failure.
  pub config_path: PathBuf,
}

impl PublicServingRuntime {
  pub(super) fn state_root(&self) -> &Path {
    &self.state_root
  }

  /// Stores an explicit path set; filesystem validation runs again when it is bound to an archive.
  pub(super) fn explicit(paths: PublicServingRuntimePaths) -> StdResult<Self, String> {
    for (label, path) in [
      ("resource root", &paths.resource_root),
      ("runtime Python", &paths.runtime_python),
      ("unshare", &paths.unshare),
      ("Bubblewrap", &paths.bubblewrap),
      ("Basic Memory", &paths.basic_memory),
      ("model cache", &paths.model_cache),
      ("mount executable", &paths.mount_executable),
      ("unmount executable", &paths.umount_executable),
      ("closure manifest", &paths.closure_manifest),
      ("public mirror", &paths.public_mirror),
      ("dedicated state", &paths.state_root),
      ("runtime config", &paths.config_path),
    ] {
      if !path.is_absolute() {
        return Err(format!("explicit public serving {label} path must be absolute"));
      }
    }
    Ok(Self {
      resource_root: paths.resource_root,
      runtime_python: paths.runtime_python,
      unshare: paths.unshare,
      bubblewrap: paths.bubblewrap,
      basic_memory: paths.basic_memory,
      model_cache: paths.model_cache,
      mount_executable: paths.mount_executable,
      umount_executable: paths.umount_executable,
      closure_manifest: paths.closure_manifest,
      public_mirror: paths.public_mirror,
      state_root: paths.state_root,
      config_path: paths.config_path,
    })
  }

  /// Produces explicit preparation inputs using the fixed helper resource selected by this runtime.
  pub(super) fn preparation_paths(
    &self,
    archive: &super::public_generation::VerifiedPublicArchive,
    manifest_sha256: &str,
  ) -> StdResult<PublicPreparationPaths, String> {
    validate_runtime_paths(archive, self)?;
    validate_sha256("manifest", manifest_sha256)?;
    let verifier = archive.verifier_runtime();
    Ok(PublicPreparationPaths {
      interpreter: self.runtime_python.clone(),
      script: fixed_resource(&self.resource_root, "build/public-session-prepare.py")?,
      unshare: self.unshare.clone(),
      config: json!({
        "schema": "sot-public-session-preparation-v1",
        "resource_root": self.resource_root,
        "runtime_python": self.runtime_python,
        "verifier_python": verifier.interpreter(),
        "verifier_home": verifier.home(),
        "verifier_timeout_seconds": verifier.timeout().as_secs_f64().to_string(),
        "git_executable": archive.git_executable(),
        "basic_memory": self.basic_memory,
        "bubblewrap": self.bubblewrap,
        "mount_executable": self.mount_executable,
        "umount_executable": self.umount_executable,
        "model_cache": self.model_cache,
        "closure_manifest": self.closure_manifest,
        "public_mirror": self.public_mirror,
        "state_root": self.state_root,
        "repository": archive.repository_root(),
        "public_source": archive.source_root(),
        "manifest": archive.manifest_path(),
        "commit": archive.commit(),
        "vault_path": archive.vault_path(),
        "manifest_sha256": manifest_sha256,
      }),
    })
  }
}

/// Fixed paths and private JSON passed through the bounded preparation child's stdin.
pub(super) struct PublicPreparationPaths {
  pub(super) interpreter: PathBuf,
  pub(super) script: PathBuf,
  pub(super) unshare: PathBuf,
  pub(super) config: Value,
}

/// A fixed-helper configuration tied to the verified archive and explicit runtime.
///
/// The helper checks its generation against the configured Git manifest digest and rechecks the closure,
/// mirror, and state digests. These are consistency checks against the values captured during preparation.
pub(super) struct BoundPublicSessionConfig {
  archive: super::public_generation::VerifiedPublicArchive,
  inputs: super::public_session_owner::SupervisorInputs,
  config_path: PathBuf,
  config_bytes: Vec<u8>,
  commit: String,
  manifest_sha256: String,
  public_generation: String,
  skill_catalog: Arc<Vec<Value>>,
  bundle_catalog: Arc<String>,
  rule_catalog: Arc<Vec<Value>>,
}

/// Configuration whose private on-disk file was created and synced successfully.
///
/// Only this type exposes supervisor inputs, so callers cannot obtain a launch input from an
/// unwritten configuration value.
pub(super) struct InstalledPublicSessionConfig {
  inputs: super::public_session_owner::SupervisorInputs,
}

impl InstalledPublicSessionConfig {
  /// Returns the fixed supervisor inputs after successful config-file creation.
  pub(super) fn supervisor_inputs(&self) -> super::public_session_owner::SupervisorInputs {
    super::public_session_owner::SupervisorInputs {
      supervisor: self.inputs.supervisor.clone(),
      unshare: self.inputs.unshare.clone(),
      runtime_python: self.inputs.runtime_python.clone(),
      helper: self.inputs.helper.clone(),
      config: self.inputs.config.clone(),
    }
  }
}

impl BoundPublicSessionConfig {
  /// Revalidates the archive and binds its exact manifest digest to an explicit serving runtime.
  ///
  /// The path and digest checks are point-in-time consistency checks. They do not authenticate the
  /// selected repository, make mutable state immutable, or validate descriptor/mount alias topology.
  pub(super) async fn bind(
    archive: &super::public_generation::VerifiedPublicArchive,
    runtime: PublicServingRuntime,
    preparation: super::public_session_prepare::PreparedSessionOutput,
  ) -> StdResult<Self, String> {
    validate_runtime_paths(archive, &runtime)?;
    let manifest_sha256 = archive
      .manifest_sha256()
      .await
      .map_err(|error| format!("could not bind verified manifest bytes: {error}"))?;
    let public_generation = generation_from_manifest(&manifest_sha256)?;
    let archive_commit = archive.commit().to_owned();
    if preparation.commit != archive_commit
      || preparation.manifest_sha256 != manifest_sha256
      || preparation.public_generation != public_generation
      || preparation.public_mirror != runtime.public_mirror
      || preparation.state_root != runtime.state_root
    {
      return Err("prepared public index does not match the verified archive and runtime".into());
    }
    let mut skill_catalog = read_skill_catalog(&runtime.state_root, &preparation.skill_catalog_sha256)?;
    let mut sources = Vec::with_capacity(skill_catalog.len());
    for record in &skill_catalog {
      let path = record
        .get("path")
        .and_then(Value::as_str)
        .and_then(|path| path.strip_prefix("public/"))
        .filter(|path| path.starts_with("skills/") && !path["skills/".len()..].contains('/'))
        .ok_or_else(|| "invalid prepared standalone skill path".to_owned())?;
      let bytes = record
        .get("source_bytes")
        .and_then(Value::as_str)
        .ok_or_else(|| "prepared standalone skill source is missing".to_owned())?;
      let bytes = BASE64_STANDARD
        .decode(bytes)
        .map_err(|error| format!("invalid prepared standalone skill source: {error}"))?;
      sources.push((path.to_owned(), bytes));
      if !record.get("active").is_some_and(Value::is_boolean) {
        return Err("prepared standalone skill status is invalid".into());
      }
    }
    archive
      .verify_public_entries_with_prefixes(&sources, &["@standalone-skills".to_owned()])
      .await
      .map_err(|error| format!("prepared standalone skill catalog failed Git verification: {error}"))?;
    skill_catalog.retain(|record| record.get("active").and_then(Value::as_bool) == Some(true));
    let bundle_catalog = read_bundle_catalog(&runtime.state_root, &preparation.bundle_catalog_sha256)?;
    let rule_catalog = read_rule_catalog(&runtime.state_root, &preparation.rule_catalog_sha256)?;
    let helper_path = fixed_resource(&runtime.resource_root, "build/public-session-helper.py")?;
    let supervisor_path = fixed_resource(&runtime.resource_root, "build/public-session-supervisor.py")?;
    let config = json!({
      "mount_executable": runtime.mount_executable,
      "umount_executable": runtime.umount_executable,
      "bubblewrap": runtime.bubblewrap,
      "runtime_python": runtime.runtime_python,
      "basic_memory": runtime.basic_memory,
      "model_cache": runtime.model_cache,
      "public_mirror": runtime.public_mirror,
      "state_root": runtime.state_root,
      "repository": archive.repository_root(),
      "public_source": archive.source_root(),
      "closure_manifest": runtime.closure_manifest,
      "closure_manifest_sha256": preparation.closure_manifest_sha256,
      "public_generation": public_generation,
      "public_manifest_sha256": manifest_sha256,
      "public_mirror_sha256": preparation.public_mirror_sha256,
      "state_digest": preparation.state_digest,
    });
    let config_bytes = serde_json::to_vec(&config).map_err(|error| format!("encode public runtime config: {error}"))?;
    if config_bytes.len() > CONFIG_LIMIT {
      return Err("public runtime config exceeds its byte limit".into());
    }
    Ok(Self {
      inputs: super::public_session_owner::SupervisorInputs {
        supervisor: supervisor_path,
        unshare: runtime.unshare,
        runtime_python: runtime.runtime_python,
        helper: helper_path,
        config: runtime.config_path.clone(),
      },
      config_path: runtime.config_path,
      config_bytes,
      archive: archive.clone(),
      commit: archive_commit,
      manifest_sha256,
      public_generation,
      skill_catalog: Arc::new(skill_catalog),
      bundle_catalog: Arc::new(bundle_catalog),
      rule_catalog: Arc::new(rule_catalog),
    })
  }

  /// Returns the immutable explicit commit selected for this launch configuration.
  pub(super) fn commit(&self) -> &str {
    &self.commit
  }

  /// Returns the manifest byte digest checked against the selected Git tree.
  pub(super) fn manifest_sha256(&self) -> &str {
    &self.manifest_sha256
  }

  /// Returns the helper's generation domain derived from the manifest digest.
  pub(super) fn public_generation(&self) -> &str {
    &self.public_generation
  }

  pub(super) fn skill_catalog(&self) -> Arc<Vec<Value>> {
    Arc::clone(&self.skill_catalog)
  }

  pub(super) fn rule_catalog(&self) -> Arc<Vec<Value>> {
    Arc::clone(&self.rule_catalog)
  }

  pub(super) fn bundle_catalog(&self) -> Arc<String> {
    Arc::clone(&self.bundle_catalog)
  }

  /// Revalidates the archive expectation, then creates and syncs the config exclusively with owner-only permissions.
  ///
  /// # Errors
  /// Fails if the parent is not an existing private directory, the destination already exists,
  /// or writing/syncing the bounded config fails. A partial file is retained on write failure, so callers must
  /// use a fresh target path for a retry rather than replacing it.
  pub(super) async fn write_config(self) -> StdResult<InstalledPublicSessionConfig, String> {
    let manifest_sha256 = self
      .archive
      .manifest_sha256()
      .await
      .map_err(|error| format!("revalidate manifest before writing runtime config: {error}"))?;
    if self.archive.commit() != self.commit || manifest_sha256 != self.manifest_sha256 {
      return Err("public session config is stale for the verified archive".into());
    }
    write_private_config(&self.config_path, &self.config_bytes)
      .map(|()| InstalledPublicSessionConfig { inputs: self.inputs })
  }
}

fn read_skill_catalog(state_root: &Path, expected_digest: &str) -> StdResult<Vec<Value>, String> {
  let bytes = read_verified_catalog(state_root, "skill-catalog.json", expected_digest)?;
  let catalog: Vec<Value> = serde_json::from_slice(&bytes)
    .map_err(|error| format!("prepared public skill catalog is invalid JSON: {error}"))?;
  if catalog.len() > 2_048 {
    return Err("prepared public skill catalog exceeds its entry limit".into());
  }
  Ok(catalog)
}

fn read_rule_catalog(state_root: &Path, expected_digest: &str) -> StdResult<Vec<Value>, String> {
  let bytes = read_verified_catalog(state_root, "rule-catalog.json", expected_digest)?;
  let catalog: Vec<Value> =
    serde_json::from_slice(&bytes).map_err(|error| format!("prepared public rule catalog is invalid JSON: {error}"))?;
  if catalog.len() > 2_048 {
    return Err("prepared public rule catalog exceeds its entry limit".into());
  }
  Ok(catalog)
}

fn read_bundle_catalog(state_root: &Path, expected_digest: &str) -> StdResult<String, String> {
  let bytes = read_verified_catalog(state_root, "bundle-catalog.txt", expected_digest)?;
  let catalog = String::from_utf8(bytes).map_err(|error| format!("prepared bundle catalog is not UTF-8: {error}"))?;
  if catalog.lines().count() > 2_048 {
    return Err("prepared public bundle catalog exceeds its entry limit".into());
  }
  Ok(catalog)
}

fn read_verified_catalog(state_root: &Path, name: &str, expected_digest: &str) -> StdResult<Vec<u8>, String> {
  let bytes = super::skills::read_snapshot_file(state_root, Path::new(name), SKILL_CATALOG_LIMIT)?;
  let mut digest = String::with_capacity(64);
  for byte in Sha256::digest(&bytes) {
    write!(&mut digest, "{byte:02x}").expect("writing to a string cannot fail");
  }
  if digest != expected_digest {
    return Err("prepared public skill catalog does not match its captured digest".into());
  }
  Ok(bytes)
}

fn validate_runtime_paths(
  archive: &super::public_generation::VerifiedPublicArchive,
  runtime: &PublicServingRuntime,
) -> StdResult<(), String> {
  let root = canonical_dir(&runtime.resource_root, "resource root")?;
  if root != runtime.resource_root {
    return Err("public runtime resource root must be canonical".into());
  }
  if runtime.resource_root != archive.resource_root() {
    return Err("serving helper resources differ from the verified archive runtime".into());
  }
  if canonical_dir(&runtime.public_mirror, "public mirror")? != archive.mirror_root() {
    return Err("serving public mirror does not match the verified archive input".into());
  }
  for (label, path) in [
    ("runtime Python", &runtime.runtime_python),
    ("unshare", &runtime.unshare),
    ("Bubblewrap", &runtime.bubblewrap),
    ("Basic Memory", &runtime.basic_memory),
    ("mount executable", &runtime.mount_executable),
    ("unmount executable", &runtime.umount_executable),
  ] {
    canonical_file(path, label, true)?;
  }
  for (label, path) in [
    ("offline model", &runtime.model_cache),
    ("closure manifest", &runtime.closure_manifest),
    ("dedicated state", &runtime.state_root),
  ] {
    if label == "closure manifest" {
      canonical_file(path, label, false)?;
    } else {
      canonical_dir(path, label)?;
    }
  }
  let state = symlink_metadata(&runtime.state_root).map_err(|error| format!("inspect dedicated state: {error}"))?;
  if state.uid() != geteuid().as_raw() || state.permissions().mode() & 0o077 != 0 {
    return Err("dedicated public state root must be caller-owned and private".into());
  }
  let state_protected_roots = [
    runtime.resource_root.as_path(),
    runtime.public_mirror.as_path(),
    runtime.model_cache.as_path(),
    runtime.closure_manifest.as_path(),
    archive.repository_root(),
    archive.source_root(),
    archive.mirror_root(),
    archive.manifest_path(),
  ];
  if state_protected_roots
    .iter()
    .any(|root| paths_overlap(&runtime.state_root, root))
  {
    return Err("dedicated public state root overlaps an archive or runtime input".into());
  }
  let config_parent = runtime
    .config_path
    .parent()
    .ok_or_else(|| "runtime config path has no parent".to_owned())?;
  if canonical_dir(config_parent, "runtime config parent")? != config_parent {
    return Err("runtime config parent path must be canonical".into());
  }
  let protected_roots = [
    runtime.resource_root.as_path(),
    runtime.public_mirror.as_path(),
    runtime.state_root.as_path(),
    archive.repository_root(),
    archive.source_root(),
    archive.mirror_root(),
    runtime.model_cache.as_path(),
  ];
  if protected_roots.iter().any(|root| paths_overlap(config_parent, root)) {
    return Err("runtime config parent overlaps a verified archive or runtime input".into());
  }
  Ok(())
}

fn write_private_config(path: &Path, contents: &[u8]) -> StdResult<(), String> {
  let parent = path
    .parent()
    .ok_or_else(|| "public runtime config has no parent directory".to_owned())?;
  let parent_metadata = symlink_metadata(parent).map_err(|error| format!("inspect config parent: {error}"))?;
  if parent_metadata.file_type().is_symlink()
    || !parent_metadata.is_dir()
    || parent_metadata.permissions().mode() & 0o077 != 0
    || parent_metadata.uid() != geteuid().as_raw()
  {
    return Err("public runtime config parent must be caller-owned and private".into());
  }
  if parent
    .canonicalize()
    .map_err(|error| format!("resolve config parent: {error}"))?
    != parent
  {
    return Err("public runtime config parent path must be canonical".into());
  }
  let mut options = OpenOptions::new();
  options
    .write(true)
    .create_new(true)
    .mode(0o600)
    .custom_flags(OFlags::NOFOLLOW.bits().cast_signed());
  let mut file = options
    .open(path)
    .map_err(|error| format!("create private public runtime config: {error}"))?;
  file
    .write_all(contents)
    .and_then(|()| file.sync_all())
    .map_err(|error| format!("write private public runtime config; partial file retained: {error}"))
}

fn paths_overlap(left: &Path, right: &Path) -> bool {
  left.starts_with(right) || right.starts_with(left)
}

fn fixed_resource(root: &Path, relative: &str) -> StdResult<PathBuf, String> {
  let candidate = root.join(relative);
  canonical_file(&candidate, "fixed helper resource", false)?;
  Ok(candidate)
}

fn canonical_dir(path: &Path, label: &str) -> StdResult<PathBuf, String> {
  let metadata = symlink_metadata(path).map_err(|error| format!("inspect {label}: {error}"))?;
  if metadata.file_type().is_symlink() || !metadata.is_dir() {
    return Err(format!("{label} must be a regular directory, not a symlink"));
  }
  let canonical = path
    .canonicalize()
    .map_err(|error| format!("resolve {label}: {error}"))?;
  if canonical != path {
    return Err(format!("{label} path must be canonical"));
  }
  Ok(canonical)
}

fn canonical_file(path: &Path, label: &str, executable: bool) -> StdResult<(), String> {
  let metadata = symlink_metadata(path).map_err(|error| format!("inspect {label}: {error}"))?;
  if metadata.file_type().is_symlink() || !metadata.is_file() {
    return Err(format!("{label} must be a regular file, not a symlink"));
  }
  if executable && metadata.permissions().mode() & 0o111 == 0 {
    return Err(format!("{label} must be executable"));
  }
  if path
    .canonicalize()
    .map_err(|error| format!("resolve {label}: {error}"))?
    != path
  {
    return Err(format!("{label} path must be canonical"));
  }
  Ok(())
}

fn validate_sha256(label: &str, value: &str) -> StdResult<(), String> {
  if value.len() != 64
    || !value
      .bytes()
      .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
  {
    return Err(format!("{label} expectation must be a lowercase SHA-256 digest"));
  }
  Ok(())
}

fn generation_from_manifest(manifest_sha256: &str) -> StdResult<String, String> {
  validate_sha256("manifest", manifest_sha256)?;
  let manifest_bytes = (0..64)
    .step_by(2)
    .map(|offset| u8::from_str_radix(&manifest_sha256[offset..offset + 2], 16))
    .collect::<core::result::Result<Vec<_>, _>>()
    .map_err(|error| format!("decode manifest SHA-256: {error}"))?;
  let mut digest = Sha256::new();
  digest.update(b"sot-public-generation-v1\0");
  digest.update(manifest_bytes);
  Ok(hex_digest(&digest.finalize()))
}

fn hex_digest(bytes: &[u8]) -> String {
  let mut output = String::with_capacity(bytes.len() * 2);
  for byte in bytes {
    let _ = write!(&mut output, "{byte:02x}");
  }
  output
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    std::os::unix::fs::symlink,
  };

  #[test]
  fn prepared_catalog_rejects_tampering_and_symlinks() {
    let root = temp_dir().join(format!("sot-catalog-{}-{:?}", id(), Instant::now()));
    create_dir_all(&root).expect("create catalog fixture");
    let catalog = root.join("skill-catalog.json");
    write(&catalog, b"[]\n").expect("write catalog");
    let expected = "37517e5f3dc66819f61f5a7bb8ace1921282415f10551d2defa5c3eb0985b570";
    assert_eq!(read_skill_catalog(&root, expected).expect("read catalog").len(), 0);
    write(&catalog, b"[1]\n").expect("tamper catalog");
    assert!(read_skill_catalog(&root, expected).is_err());
    remove_file(&catalog).expect("remove catalog");
    symlink("/dev/null", &catalog).expect("create catalog symlink");
    assert!(read_skill_catalog(&root, expected).is_err());
    remove_dir_all(root).expect("remove catalog fixture");
  }

  #[test]
  fn generation_uses_the_helper_manifest_domain() {
    let manifest = "a".repeat(64);
    let got = generation_from_manifest(&manifest).expect("derive generation");
    let bytes = vec![0xaa; 32];
    let mut expected = Sha256::new();
    expected.update(b"sot-public-generation-v1\0");
    expected.update(bytes);
    assert_eq!(got, hex_digest(&expected.finalize()));
  }

  #[test]
  fn generation_rejects_noncanonical_manifest_digests() {
    assert!(generation_from_manifest(&"A".repeat(64)).is_err());
    assert!(generation_from_manifest(&"a".repeat(63)).is_err());
  }

  #[test]
  fn private_config_is_exclusive_and_owner_only() {
    let parent = temp_dir().join(format!("sot-public-config-{}", id()));
    create_dir(&parent).expect("create config directory");
    set_permissions(&parent, Permissions::from_mode(0o700)).expect("make config directory private");
    let path = parent.join("runtime.json");
    write_private_config(&path, b"{\"public_generation\":\"test\"}\n").expect("write config");
    let metadata = symlink_metadata(&path).expect("config metadata");
    assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
    assert!(
      write_private_config(&path, b"{}\n").is_err(),
      "existing config is not replaced"
    );
    remove_file(&path).expect("remove config");
    remove_dir(parent).expect("remove fixture");
  }

  #[test]
  fn config_parent_rejects_symlink_aliases() {
    let root = temp_dir().join(format!("sot-public-config-alias-{}", id()));
    let real = root.join("real");
    create_dir_all(real.join("nested")).expect("create real config directory");
    set_permissions(&real, Permissions::from_mode(0o700)).expect("make target private");
    set_permissions(real.join("nested"), Permissions::from_mode(0o700)).expect("make nested target private");
    let alias = root.join("alias");
    symlink(&real, &alias).expect("create parent symlink");
    assert!(write_private_config(&alias.join("nested/runtime.json"), b"{}\n").is_err());
    assert!(!real.join("nested/runtime.json").exists());
    remove_file(alias).expect("remove test symlink");
    remove_dir(real.join("nested")).expect("remove nested config directory");
    remove_dir(real).expect("remove real config directory");
    remove_dir(root).expect("remove fixture");
  }

  #[test]
  fn config_path_overlap_detects_ancestor_and_descendant_aliases() {
    assert!(paths_overlap(Path::new("/input/config"), Path::new("/input")));
    assert!(paths_overlap(Path::new("/input"), Path::new("/input/config")));
    assert!(!paths_overlap(Path::new("/input/config"), Path::new("/mirror")));
  }

  #[test]
  fn fixed_helper_path_rejects_symlinks() {
    let root = temp_dir().join(format!("sot-public-resource-{}", id()));
    create_dir_all(root.join("build")).expect("create resource fixture");
    let helper = root.join("build/public-session-helper.py");
    write(&helper, "# fixed helper\n").expect("write helper");
    assert_eq!(
      fixed_resource(&root, "build/public-session-helper.py"),
      Ok(helper.clone())
    );
    let target = root.join("build/target.py");
    write(&target, "# target\n").expect("write target");
    remove_file(&helper).expect("remove helper");
    symlink(&target, &helper).expect("symlink helper");
    assert!(fixed_resource(&root, "build/public-session-helper.py").is_err());
    remove_file(helper).expect("remove symlink");
    remove_file(target).expect("remove target");
    remove_dir(root.join("build")).expect("remove build fixture");
    remove_dir(root).expect("remove resource fixture");
  }
}
