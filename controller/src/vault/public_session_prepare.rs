//! Bounded producer for a fresh, dedicated public Basic Memory index.
//!
//! The output records point-in-time consistency digests. It is not authenticated provenance.

use crate::__internal::prelude::*;

const OUTPUT_LIMIT: usize = 128 * 1024;
const MAX_PREPARATION_DURATION: Duration = Duration::from_secs(600);

pub(super) struct PreparedSessionOutput {
  pub(super) commit: String,
  pub(super) manifest_sha256: String,
  pub(super) closure_manifest_sha256: String,
  pub(super) public_generation: String,
  pub(super) public_mirror: PathBuf,
  pub(super) public_mirror_sha256: String,
  pub(super) state_root: PathBuf,
  pub(super) state_digest: String,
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
  let mut command = TokioCommand::new(&paths.interpreter);
  command
    .arg(&paths.script)
    .arg("--unshare")
    .arg(&paths.unshare)
    .env_clear()
    .env("LANG", "C")
    .env("LC_ALL", "C")
    .env("PYTHONDONTWRITEBYTECODE", "1");
  let output = super::public_generation::run_bounded_public_process(command, deadline, &input)
    .await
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
  for (label, digest) in [
    ("manifest", &manifest_sha256),
    ("closure manifest", &closure_manifest_sha256),
    ("generation", &public_generation),
    ("mirror", &public_mirror_sha256),
    ("state", &state_digest),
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
  fn rejects_extra_fields_and_invalid_digests() {
    let base = r#"{"schema":"sot-public-session-preparation-result-v1","commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","manifest_sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","closure_manifest_sha256":"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff","public_generation":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc","public_mirror":"/mirror","public_mirror_sha256":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd","state_root":"/state","state_digest":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"}"#;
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
