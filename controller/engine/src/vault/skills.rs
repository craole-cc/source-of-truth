//! Selects bounded summaries of active public skills from the archived vault snapshot.

use {
  crate::{
    __internal::prelude::*,
    vault::{
      MAX_SELECTION_RESULT_BYTES,
      mcp::McpSession,
      snapshot::validate_vault_path,
    },
  },
  std::os::{
    fd::AsRawFd,
    unix::fs::MetadataExt,
  },
};

const MAX_SKILL_RESULTS: usize = 50;
const MAX_SELECTOR_OUTPUT_BYTES: usize = 128_000;
const SELECTOR_TIMEOUT_POLLS: usize = 200;
const MAX_MANIFEST_OUTPUT_BYTES: usize = 4_000_000;
const MAX_MANIFEST_RESULT_BYTES: usize = 4_000_000;
pub(super) const MAX_RESOURCE_RESULT_BYTES: usize = 24 * 1024 * 1024;
const MAX_BUNDLE_FILES: usize = 512;
const MAX_BUNDLE_BYTES: usize = 16 * 1024 * 1024;
const MAX_BUNDLE_DEPTH: usize = 16;
const MAX_BUNDLE_TREE_ENTRIES: usize = 2_048;
const MAX_MATERIALIZER_MANIFEST_BYTES: usize = 4_000_000;
const MAX_SKILL_MATERIALIZATION_TIME: Duration = Duration::from_secs(60);

/// Registration file written alongside materialized bundles for client runtime discovery.
pub(super) const SKILL_REGISTRATION_FILE: &str = "skill-registration.json";

struct SkillResourceInfo {
  uri: String,
  relative_path: String,
  digest: String,
  size: u64,
}

/// Result of fetching skill resources from the broker, including metadata for the registration file.
struct FetchedSkillResources {
  commit: String,
  name: String,
  visibility: String,
  skill_id: String,
  resources: Vec<(String, Vec<u8>)>,
  resource_infos: Vec<SkillResourceInfo>,
}

type PublicProtocolResult = (Value, Vec<(String, Vec<u8>)>, Vec<String>);

pub(super) fn select_summaries(
  vault_root: &Path,
  selector: &Path,
  snapshot_commit: &str,
  skill_id: Option<&str>,
  skill_path: Option<&str>,
  area: Option<&str>,
  version: Option<&str>,
) -> StdResult<Value, String> {
  select_summaries_for_visibility(
    vault_root,
    selector,
    snapshot_commit,
    "public",
    skill_id,
    skill_path,
    area,
    version,
  )
}

#[expect(
  clippy::too_many_arguments,
  reason = "Owner skill selection needs vault, selector, snapshot, visibility, id, path, area, and version bounds"
)]
pub(super) fn select_owner_summaries(
  vault_root: &Path,
  selector: &Path,
  snapshot_commit: &str,
  visibility: &str,
  skill_id: Option<&str>,
  skill_path: Option<&str>,
  area: Option<&str>,
  version: Option<&str>,
) -> StdResult<Value, String> {
  if !matches!(visibility, "internal" | "private") {
    return Err("owner skill selection visibility must be internal or private".into());
  }
  select_summaries_for_visibility(
    vault_root,
    selector,
    snapshot_commit,
    visibility,
    skill_id,
    skill_path,
    area,
    version,
  )
}

#[expect(
  clippy::too_many_arguments,
  reason = "Skill selection needs vault, selector, snapshot, visibility, id, path, area, and version bounds"
)]
fn select_summaries_for_visibility(
  vault_root: &Path,
  selector: &Path,
  snapshot_commit: &str,
  visibility: &str,
  skill_id: Option<&str>,
  skill_path: Option<&str>,
  area: Option<&str>,
  version: Option<&str>,
) -> StdResult<Value, String> {
  let mut command = Command::new("python3");
  command
    .arg("-I")
    .arg("-B")
    .arg(selector.as_os_str())
    .arg("--vault-root")
    .arg(vault_root.as_os_str())
    .arg("--visibility")
    .arg(visibility)
    .stdout(Stdio::piped())
    .stderr(Stdio::null());

  if let Some(area) = area {
    command.arg("--area").arg(area);
  }
  if let Some(version) = version {
    command.arg("--version").arg(version);
  }
  if let Some(skill_id) = skill_id {
    command.arg("--id").arg(skill_id);
  }
  if let Some(skill_path) = skill_path {
    command.arg("--path").arg(skill_path);
  }

  let mut child = command
    .spawn()
    .map_err(|error| format!("skill selector is unavailable: {error}"))?;
  let mut stdout = child
    .stdout
    .take()
    .ok_or_else(|| "skill selector output is unavailable".to_owned())?;
  let stdout_reader = thread::spawn(move || {
    let mut captured = Vec::with_capacity(MAX_SELECTOR_OUTPUT_BYTES + 1);
    let mut buffer = [0_u8; 8_192];
    loop {
      let count = stdout
        .read(&mut buffer)
        .map_err(|error| format!("could not read skill selector output: {error}"))?;
      if count == 0 {
        break;
      }
      let remaining = (MAX_SELECTOR_OUTPUT_BYTES + 1).saturating_sub(captured.len());
      captured.extend_from_slice(&buffer[..count.min(remaining)]);
    }
    Ok::<_, String>(captured)
  });
  let mut exited = false;
  for _ in 0..SELECTOR_TIMEOUT_POLLS {
    match child.try_wait() {
      Ok(Some(_)) => {
        exited = true;
        break;
      }
      Ok(None) => thread::sleep(Duration::from_millis(25)),
      Err(_) => break,
    }
  }
  if !exited {
    let _ = child.kill();
    let _ = child.wait();
    let _ = stdout_reader.join();
    return Err("skill selection exceeded its time limit".into());
  }

  let output = child
    .wait_with_output()
    .map_err(|error| format!("skill selection could not collect its result: {error}"))?;
  let selector_stdout = stdout_reader
    .join()
    .map_err(|_foo| "skill selection output reader failed".to_owned())??;
  if !output.status.success() || selector_stdout.len() > MAX_SELECTOR_OUTPUT_BYTES {
    return Err(format!(
      "skill selection failed; check the active {visibility} skills metadata"
    ));
  }
  format_summaries_for_visibility(&selector_stdout, snapshot_commit, visibility)
}

fn format_summaries(selector_stdout: &[u8], snapshot_commit: &str) -> StdResult<Value, String> {
  format_summaries_for_visibility(selector_stdout, snapshot_commit, "public")
}

fn format_summaries_for_visibility(
  selector_stdout: &[u8],
  snapshot_commit: &str,
  visibility: &str,
) -> StdResult<Value, String> {
  let skills: Vec<Value> = serde_json::from_slice(selector_stdout)
    .map_err(|error| format!("skill selection returned an invalid result: {error}"))?;
  if skills.len() > MAX_SKILL_RESULTS {
    return Err(format!(
      "more than 50 active {visibility} skills match; no partial list was returned"
    ));
  }
  let count = skills.len();
  let summary_text = skills
    .iter()
    .map(|skill| {
      let id = skill
        .get("id")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      let title = skill
        .get("title")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      let description = skill
        .get("description")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      let path = skill
        .get("path")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      let version = skill
        .get("version")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      match (id, title, description, path, version) {
        (Some(id), Some(title), Some(description), Some(path), Some(version)) => {
          Ok(format!("{id} v{version}: {title} — {description} ({path})"))
        }
        _ => Err("skill selector returned a summary without required fields".to_owned()),
      }
    })
    .collect::<StdResult<Vec<_>, _>>()?
    .join("\n");
  let summary_text = format!(
    "{count} matching {visibility} skill summaries\nsnapshot_commit: {snapshot_commit}\nRead a selected path with bm_read exact_source=true and expected_snapshot_commit set to this value.\n{summary_text}"
  );

  let result = json!({
    "content":[{"type":"text","text":summary_text}],
    "structuredContent":{
      "skills":skills,
      "snapshot_commit":snapshot_commit
    }
  });
  let serialized_size = serde_json::to_vec(&result).map_or(usize::MAX, |serialized| serialized.len());
  if serialized_size > MAX_SELECTION_RESULT_BYTES {
    return Err("Skill selection result exceeds the 8192-byte limit; no matching skills were omitted.".into());
  }
  Ok(result)
}

/// Selects summaries from a complete preparation catalog without exposing its source records.
pub(super) fn select_catalog(
  catalog: &[Value],
  snapshot_commit: &str,
  skill_id: Option<&str>,
) -> StdResult<Value, String> {
  let mut summaries = Vec::new();
  for record in catalog {
    let object = record
      .as_object()
      .ok_or_else(|| "public skill catalog contains a non-object record".to_owned())?;
    let id = object
      .get("id")
      .and_then(Value::as_str)
      .ok_or_else(|| "public skill catalog contains a record without an ID".to_owned())?;
    if skill_id.is_some_and(|wanted| wanted != id) {
      continue;
    }
    let mut summary = serde_json::Map::new();
    for field in ["id", "title", "description", "version", "path"] {
      let value = object
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "public skill catalog contains an incomplete summary".to_owned())?;
      summary.insert(field.to_owned(), Value::String(value.to_owned()));
    }
    summaries.push(Value::Object(summary));
    if skill_id.is_none() && summaries.len() > MAX_SKILL_RESULTS {
      return Err("more than 50 active public skills match; no partial list was returned".into());
    }
    if skill_id.is_some() && summaries.len() > 1 {
      return Err("multiple active public skills have the requested id".into());
    }
  }
  let encoded = serde_json::to_vec(&summaries).map_err(|error| format!("encode public skill summaries: {error}"))?;
  format_summaries(&encoded, snapshot_commit)
}

pub(super) fn catalog_contains_path(catalog: &[Value], path: &str) -> bool {
  let mut matching = catalog
    .iter()
    .filter(|record| record.get("path").and_then(Value::as_str) == Some(path));
  let Some(record) = matching.next() else {
    return false;
  };
  if matching.next().is_some() {
    return false;
  }
  let Some(id) = record.get("id").and_then(Value::as_str) else {
    return false;
  };
  catalog
    .iter()
    .filter(|entry| entry.get("id").and_then(Value::as_str) == Some(id))
    .count()
    == 1
}

struct ManifestEntry {
  name: String,
  uri: String,
  frontmatter: Value,
  resources: Vec<ManifestResource>,
}

struct ManifestResource {
  uri: String,
  relative_path: PathBuf,
  digest: String,
  size: u64,
  mime_type: String,
  generated: Option<Vec<u8>>,
  source_bytes: Option<Vec<u8>>,
}

pub(super) fn materialize_public_skill_bundle(
  launcher: &Path,
  requested_name: &str,
  destination: &Path,
) -> StdResult<PathBuf, String> {
  let deadline = Instant::now() + MAX_SKILL_MATERIALIZATION_TIME;
  if !valid_skill_name(requested_name) || !destination.is_absolute() {
    return Err("skill name or destination path is invalid".into());
  }
  if destination.file_name().and_then(OsStr::to_str) != Some(requested_name) {
    return Err("destination directory name must match the selected skill".into());
  }
  let parent = open_materialization_parent(destination)?;
  let fetched = fetch_public_skill_resources(launcher, requested_name, deadline)?;
  ensure_materialization_deadline(deadline)?;
  publish_materialized_resources(&parent, requested_name, fetched.resources.clone(), deadline)?;
  write_skill_registration(&parent, requested_name, &fetched)?;
  Ok(destination.to_path_buf())
}

pub(super) fn materialize_owner_skill_bundle(
  launcher: &Path,
  visibility: &str,
  requested_name: &str,
  destination: &Path,
) -> StdResult<PathBuf, String> {
  let deadline = Instant::now() + MAX_SKILL_MATERIALIZATION_TIME;
  if !matches!(visibility, "internal" | "private") || !valid_skill_name(requested_name) || !destination.is_absolute() {
    return Err("owner skill visibility, name, or destination path is invalid".into());
  }
  if destination.file_name().and_then(OsStr::to_str) != Some(requested_name) {
    return Err("destination directory name must match the selected skill".into());
  }
  let parent = open_materialization_parent(destination)?;
  let fetched = fetch_owner_skill_resources(launcher, visibility, requested_name, deadline)?;
  ensure_materialization_deadline(deadline)?;
  publish_materialized_resources(&parent, requested_name, fetched.resources.clone(), deadline)?;
  write_skill_registration(&parent, requested_name, &fetched)?;
  Ok(destination.to_path_buf())
}

#[allow(clippy::too_many_lines)] // resource fetch is a linear protocol transcript
fn fetch_owner_skill_resources(
  launcher: &Path,
  visibility: &str,
  requested_name: &str,
  deadline: Instant,
) -> StdResult<FetchedSkillResources, String> {
  let session = McpSession::connect_isolated(launcher, deadline).map_err(|error| error.web_message())?;
  let selection = owner_broker_result(
    &session,
    "tools/call",
    &json!({
      "name":"owner_skill_bundles_select",
      "arguments":{"visibility":visibility,"id":format!("skill-{requested_name}")}
    }),
    deadline,
  )?;
  validate_materializer_manifest_size(&selection)?;
  let entry = selection
    .pointer("/structuredContent/skills")
    .and_then(Value::as_array)
    .filter(|skills| skills.len() == 1)
    .and_then(|skills| skills.first())
    .ok_or_else(|| "owner broker did not return exactly the selected skill bundle".to_owned())?;
  validate_owner_active_metadata(entry, requested_name, visibility)?;
  let skill_uri = entry
    .get("uri")
    .and_then(Value::as_str)
    .ok_or_else(|| "selected owner skill manifest has no root URI".to_owned())?;
  let (commit, root_path) = parse_owner_skill_uri(skill_uri, requested_name, visibility)?;
  validate_owner_selection_commit(&selection, &commit)?;
  if root_path != "SKILL.md" {
    return Err("selected owner skill manifest root must be SKILL.md".into());
  }
  let resource_records = entry
    .get("resources")
    .and_then(Value::as_array)
    .filter(|resources| !resources.is_empty() && resources.len() <= MAX_BUNDLE_FILES)
    .ok_or_else(|| "selected owner skill has no bounded resource manifest".to_owned())?;
  let mut resource_paths = HashSet::new();
  let mut resources = Vec::with_capacity(resource_records.len());
  let mut resource_infos = Vec::with_capacity(resource_records.len());
  let mut total_size = 0_u64;
  let mut has_root = false;
  for record in resource_records {
    let uri = record
      .get("uri")
      .and_then(Value::as_str)
      .ok_or_else(|| "owner skill resource has no URI".to_owned())?;
    let (resource_commit, relative_path) = parse_owner_skill_uri(uri, requested_name, visibility)?;
    if resource_commit != commit {
      return Err("owner skill resources do not share one snapshot commit".into());
    }
    if relative_path == "SKILL.md" {
      has_root = true;
    }
    if !resource_paths.insert(relative_path.clone()) {
      return Err("owner skill manifest contains duplicate resource paths".into());
    }
    let size = record
      .get("size")
      .and_then(Value::as_u64)
      .ok_or_else(|| "owner skill resource has an invalid byte size".to_owned())?;
    let digest_value = record
      .get("digest")
      .and_then(Value::as_str)
      .ok_or_else(|| "owner skill resource has no digest".to_owned())?;
    if !valid_sha256(digest_value) || size > MAX_BUNDLE_BYTES as u64 {
      return Err("owner skill resource exceeds its size limit or has an invalid digest".into());
    }
    total_size = total_size
      .checked_add(size)
      .ok_or_else(|| "owner skill bundle byte size overflowed".to_owned())?;
    if total_size > MAX_BUNDLE_BYTES as u64 {
      return Err("owner skill bundle exceeds the 16 MiB materialization limit".into());
    }
    let response = owner_broker_result(&session, "resources/read", &json!({"uri":uri}), deadline)?;
    let contents = response
      .get("contents")
      .and_then(Value::as_array)
      .filter(|contents| contents.len() == 1)
      .and_then(|contents| contents.first())
      .ok_or_else(|| "owner broker resource response must contain exactly one item".to_owned())?;
    if contents.get("uri").and_then(Value::as_str) != Some(uri) {
      return Err("owner broker resource response URI does not match the manifest".into());
    }
    let bytes = match (contents.get("text"), contents.get("blob")) {
      (Some(Value::String(text)), None) => text.as_bytes().to_vec(),
      (None, Some(Value::String(blob))) => BASE64_STANDARD
        .decode(blob)
        .map_err(|error| format!("owner broker returned an invalid binary resource: {error}"))?,
      _ => return Err("owner broker resource response must contain one text or binary value".into()),
    };
    if bytes.len() as u64 != size || digest(&bytes) != digest_value {
      return Err("owner skill resource bytes do not match the manifest digest and size".into());
    }
    resources.push((relative_path.clone(), bytes));
    resource_infos.push(SkillResourceInfo {
      uri: uri.to_owned(),
      relative_path,
      digest: digest_value.to_owned(),
      size,
    });
  }
  if !has_root {
    return Err("owner skill manifest omits its root SKILL.md resource".into());
  }
  validate_root_frontmatter(&resources, entry)?;
  Ok(FetchedSkillResources {
    commit,
    name: requested_name.to_owned(),
    visibility: visibility.to_owned(),
    skill_id: format!("skill-{requested_name}"),
    resources,
    resource_infos,
  })
}

fn open_materialization_parent(destination: &Path) -> StdResult<File, String> {
  let parent_path = destination
    .parent()
    .filter(|path| path.is_absolute())
    .ok_or_else(|| "destination must have an absolute existing parent directory".to_owned())?;
  let filesystem_root = File::open("/").map_err(|error| format!("filesystem root is unavailable: {error}"))?;
  let relative_parent = parent_path
    .strip_prefix("/")
    .map_err(|error| format!("destination parent must be absolute: {error}"))?;
  let parent = if relative_parent.as_os_str().is_empty() {
    filesystem_root
  } else {
    openat2(
      &filesystem_root,
      relative_parent,
      OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
      Mode::empty(),
      ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
    )
    .map(File::from)
    .map_err(|error| format!("destination parent is unavailable or contains a symlink: {error}"))?
  };
  let parent_metadata = parent
    .metadata()
    .map_err(|error| format!("destination parent could not be inspected: {error}"))?;
  if !parent_metadata.is_dir() || parent_metadata.uid() != geteuid().as_raw() || parent_metadata.mode() & 0o022 != 0 {
    return Err("destination parent must be an owner-controlled directory without group or other write access".into());
  }
  Ok(parent)
}

#[allow(clippy::too_many_lines)] // resource fetch is a linear protocol transcript
fn fetch_public_skill_resources(
  launcher: &Path,
  requested_name: &str,
  deadline: Instant,
) -> StdResult<FetchedSkillResources, String> {
  let session = McpSession::connect_isolated(launcher, deadline).map_err(|error| error.web_message())?;
  let listing = broker_result(&session, "skills/list", &json!({}), deadline)?;
  validate_materializer_manifest_size(&listing)?;
  if listing.get("resultType").and_then(Value::as_str) != Some("complete") {
    return Err("broker did not return a complete public skill manifest".into());
  }
  let skills = listing
    .get("skills")
    .and_then(Value::as_array)
    .filter(|skills| skills.len() <= MAX_SKILL_RESULTS)
    .ok_or_else(|| "broker skill manifest is missing or exceeds its result limit".to_owned())?;
  let entry = skills
    .iter()
    .find(|entry| entry.pointer("/frontmatter/name").and_then(Value::as_str) == Some(requested_name))
    .ok_or_else(|| "selected skill is not present in the active public manifest".to_owned())?;
  let skill_uri = entry
    .get("uri")
    .and_then(Value::as_str)
    .ok_or_else(|| "selected skill manifest has no root URI".to_owned())?;
  let (commit, root_path) = parse_skill_uri(skill_uri, requested_name)?;
  if root_path != "SKILL.md" {
    return Err("selected skill manifest root must be SKILL.md".into());
  }
  validate_public_active_metadata(entry, requested_name)?;

  let fetched = broker_result(&session, "skills/get", &json!({"uri":skill_uri}), deadline)?;
  validate_materializer_manifest_size(&fetched)?;
  if fetched.get("skill") != Some(entry) {
    return Err("broker skill detail does not match the listed snapshot manifest".into());
  }
  let resource_records = entry
    .get("resources")
    .and_then(Value::as_array)
    .filter(|resources| !resources.is_empty() && resources.len() <= MAX_BUNDLE_FILES)
    .ok_or_else(|| "selected skill has no bounded resource manifest".to_owned())?;

  let mut resource_paths = HashSet::new();
  let mut resources = Vec::with_capacity(resource_records.len());
  let mut resource_infos = Vec::with_capacity(resource_records.len());
  let mut total_size = 0_u64;
  let mut has_root = false;
  for record in resource_records {
    let uri = record
      .get("uri")
      .and_then(Value::as_str)
      .ok_or_else(|| "skill resource has no URI".to_owned())?;
    let (resource_commit, relative_path) = parse_skill_uri(uri, requested_name)?;
    if resource_commit != commit {
      return Err("skill resources do not share one snapshot commit".into());
    }
    if relative_path == "SKILL.md" {
      has_root = true;
    }
    if !resource_paths.insert(relative_path.clone()) {
      return Err("skill manifest contains duplicate resource paths".into());
    }
    let size = record
      .get("size")
      .and_then(Value::as_u64)
      .ok_or_else(|| "skill resource has an invalid byte size".to_owned())?;
    let digest_value = record
      .get("digest")
      .and_then(Value::as_str)
      .ok_or_else(|| "skill resource has no digest".to_owned())?;
    if !valid_sha256(digest_value) || size > MAX_BUNDLE_BYTES as u64 {
      return Err("skill resource exceeds its size limit or has an invalid digest".into());
    }
    total_size = total_size
      .checked_add(size)
      .ok_or_else(|| "skill bundle byte size overflowed".to_owned())?;
    if total_size > MAX_BUNDLE_BYTES as u64 {
      return Err("skill bundle exceeds the 16 MiB materialization limit".into());
    }

    let response = broker_result(&session, "resources/read", &json!({"uri":uri}), deadline)?;
    let contents = response
      .get("contents")
      .and_then(Value::as_array)
      .filter(|contents| contents.len() == 1)
      .and_then(|contents| contents.first())
      .ok_or_else(|| "broker resource response must contain exactly one item".to_owned())?;
    if contents.get("uri").and_then(Value::as_str) != Some(uri) {
      return Err("broker resource response URI does not match the manifest".into());
    }
    let bytes = match (contents.get("text"), contents.get("blob")) {
      (Some(Value::String(text)), None) => text.as_bytes().to_vec(),
      (None, Some(Value::String(blob))) => BASE64_STANDARD
        .decode(blob)
        .map_err(|error| format!("broker returned an invalid binary resource: {error}"))?,
      _ => return Err("broker resource response must contain one text or binary value".into()),
    };
    if bytes.len() as u64 != size || digest(&bytes) != digest_value {
      return Err("skill resource bytes do not match the manifest digest and size".into());
    }
    resources.push((relative_path.clone(), bytes));
    resource_infos.push(SkillResourceInfo {
      uri: uri.to_owned(),
      relative_path,
      digest: digest_value.to_owned(),
      size,
    });
  }
  if !has_root {
    return Err("skill manifest omits its root SKILL.md resource".into());
  }
  validate_root_frontmatter(&resources, entry)?;
  Ok(FetchedSkillResources {
    commit,
    name: requested_name.to_owned(),
    visibility: "public".to_owned(),
    skill_id: format!("skill-{requested_name}"),
    resources,
    resource_infos,
  })
}

fn publish_materialized_resources(
  parent: &File,
  requested_name: &str,
  resources: Vec<(String, Vec<u8>)>,
  deadline: Instant,
) -> StdResult<(), String> {
  publish_materialized_resources_with_cleanup(parent, requested_name, resources, deadline, remove_materialization_tree)
}

fn publish_materialized_resources_with_cleanup(
  parent: &File,
  requested_name: &str,
  resources: Vec<(String, Vec<u8>)>,
  deadline: Instant,
  cleanup: fn(&File, &str) -> StdResult<(), String>,
) -> StdResult<(), String> {
  let mut random = [0_u8; 16];
  getrandom(&mut random).map_err(|error| format!("could not allocate a private staging directory: {error}"))?;
  let mut stage_name = String::with_capacity(48);
  write!(stage_name, ".skill-{:032x}.tmp", u128::from_ne_bytes(random)).expect("writing to a string cannot fail");
  let stage_parent = parent
    .try_clone()
    .map_err(|error| format!("could not retain the skill staging parent: {error}"))?;
  mkdirat(parent, stage_name.as_str(), Mode::RUSR | Mode::WUSR | Mode::XUSR)
    .map_err(|error| format!("could not create a private skill staging directory: {error}"))?;
  let mut stage_guard = SkillMaterializationStage {
    parent: stage_parent,
    stage_name: stage_name.clone(),
    committed: false,
  };
  let publication = (|| {
    let stage = File::from(
      openat(
        parent,
        stage_name.as_str(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
      )
      .map_err(|error| format!("could not open the private skill staging directory: {error}"))?,
    );
    for (relative_path, bytes) in resources {
      ensure_materialization_deadline(deadline)?;
      write_materialized_resource(&stage, &relative_path, &bytes)?;
    }
    ensure_materialization_deadline(deadline)?;
    stage
      .sync_all()
      .map_err(|error| format!("could not sync the completed skill bundle: {error}"))?;
    ensure_materialization_deadline(deadline)?;
    renameat_with(
      parent,
      stage_name.as_str(),
      parent,
      requested_name,
      RenameFlags::NOREPLACE,
    )
    .map_err(|error| format!("destination already exists or could not be published atomically: {error}"))?;
    stage_guard.committed = true;
    parent
      .sync_all()
      .map_err(|error| format!("skill bundle was published but its parent directory could not be synced: {error}"))?;
    Ok(())
  })();

  if let Err(primary_error) = publication {
    return match stage_guard.cleanup_with(cleanup) {
      Ok(()) => Err(primary_error),
      Err(cleanup_error) => Err(format!("{primary_error}; staging rollback failed: {cleanup_error}")),
    };
  }
  Ok(())
}

struct SkillMaterializationStage {
  parent: File,
  stage_name: String,
  committed: bool,
}

impl SkillMaterializationStage {
  fn cleanup_with(&mut self, cleanup: fn(&File, &str) -> StdResult<(), String>) -> StdResult<(), String> {
    if self.committed {
      return Ok(());
    }
    cleanup(&self.parent, self.stage_name.as_str())?;
    self.committed = true;
    Ok(())
  }
}

impl Drop for SkillMaterializationStage {
  fn drop(&mut self) {
    if !self.committed {
      let _ = remove_materialization_tree(&self.parent, self.stage_name.as_str());
    }
  }
}

fn remove_materialization_tree(parent: &File, name: &str) -> StdResult<(), String> {
  let directory = File::from(
    openat(
      parent,
      name,
      OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
      Mode::empty(),
    )
    .map_err(|error| format!("could not open the skill staging directory for cleanup: {error}"))?,
  );
  remove_materialization_directory(&directory)?;
  unlinkat(parent, name, AtFlags::REMOVEDIR)
    .map_err(|error| format!("could not remove the skill staging directory: {error}"))
}

fn remove_materialization_directory(directory: &File) -> StdResult<(), String> {
  let entries = read_dir(format!("/proc/self/fd/{}", directory.as_raw_fd()))
    .map_err(|error| format!("could not list the skill staging directory for cleanup: {error}"))?;
  for entry in entries {
    let entry = entry.map_err(|error| format!("could not read the skill staging directory for cleanup: {error}"))?;
    let name = entry.file_name();
    if name == "." || name == ".." {
      continue;
    }
    match openat(
      directory,
      &name,
      OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
      Mode::empty(),
    ) {
      Ok(child) => {
        let child = File::from(child);
        remove_materialization_directory(&child)?;
        unlinkat(directory, &name, AtFlags::REMOVEDIR)
          .map_err(|error| format!("could not remove a skill staging subdirectory: {error}"))?;
      }
      Err(_) => {
        unlinkat(directory, &name, AtFlags::empty())
          .map_err(|error| format!("could not remove a skill staging file: {error}"))?;
      }
    }
  }
  Ok(())
}

/// Writes a `skill-registration.json` file into the published skill directory for native client runtime discovery.
fn write_skill_registration(
  parent: &File,
  requested_name: &str,
  fetched: &FetchedSkillResources,
) -> StdResult<(), String> {
  let destination = File::from(
    openat(
      parent,
      requested_name,
      OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
      Mode::empty(),
    )
    .map_err(|error| format!("could not open the published skill directory for registration: {error}"))?,
  );
  let registration = json!({
    "skill_id": fetched.skill_id,
    "name": fetched.name,
    "visibility": fetched.visibility,
    "snapshot_commit": fetched.commit,
    "resources": fetched.resource_infos.iter().map(|resource| json!({
      "uri": resource.uri,
      "relative_path": resource.relative_path,
      "digest": resource.digest,
      "size": resource.size,
    })).collect::<Vec<_>>()
  });
  let serialized =
    serde_json::to_vec_pretty(&registration).map_err(|error| format!("serialize skill registration: {error}"))?;
  let mut file = File::from(
    openat(
      &destination,
      SKILL_REGISTRATION_FILE,
      OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
      Mode::RUSR | Mode::WUSR,
    )
    .map_err(|error| format!("could not create skill registration file: {error}"))?,
  );
  file
    .write_all(&serialized)
    .and_then(|()| file.sync_all())
    .map_err(|error| format!("could not write or sync skill registration file: {error}"))?;
  Ok(())
}

fn broker_result(session: &McpSession, method: &str, params: &Value, deadline: Instant) -> StdResult<Value, String> {
  let response = session
    .request_method_before(method, params, deadline)
    .map_err(|error| error.web_message())?;
  if response.get("error").is_some() {
    return Err("public skill broker request failed".into());
  }
  response
    .get("result")
    .cloned()
    .ok_or_else(|| "public skill broker returned no result".into())
}

fn owner_broker_result(
  session: &McpSession,
  method: &str,
  params: &Value,
  deadline: Instant,
) -> StdResult<Value, String> {
  let response = session
    .request_method_before(method, params, deadline)
    .map_err(|error| error.web_message())?;
  if response.get("error").is_some() {
    return Err("owner skill broker request failed".into());
  }
  response
    .get("result")
    .cloned()
    .ok_or_else(|| "owner skill broker returned no result".into())
}

fn ensure_materialization_deadline(deadline: Instant) -> StdResult<(), String> {
  if Instant::now() >= deadline {
    return Err("public skill materialization exceeded its overall deadline".into());
  }
  Ok(())
}

fn validate_public_active_metadata(entry: &Value, name: &str) -> StdResult<(), String> {
  validate_active_metadata(entry, name, "public")
}

fn validate_owner_active_metadata(entry: &Value, name: &str, visibility: &str) -> StdResult<(), String> {
  if !matches!(visibility, "internal" | "private") {
    return Err("owner skill visibility must be internal or private".into());
  }
  validate_active_metadata(entry, name, visibility)
}

fn validate_active_metadata(entry: &Value, name: &str, visibility: &str) -> StdResult<(), String> {
  let metadata = entry
    .pointer("/frontmatter/metadata/sot")
    .and_then(Value::as_str)
    .ok_or_else(|| "skill manifest has no metadata".to_owned())?;
  let record: Value =
    serde_json::from_str(metadata).map_err(|error| format!("skill metadata is invalid: {error}"))?;
  if record.get("id").and_then(Value::as_str) != Some(format!("skill-{name}").as_str())
    || record.get("visibility").and_then(Value::as_str) != Some(visibility)
    || record.get("lifecycle").and_then(Value::as_str) != Some("active")
    || record.get("status").and_then(Value::as_str) != Some("active")
  {
    return Err(format!("selected skill is not an active {visibility} skill"));
  }
  Ok(())
}

fn parse_owner_skill_uri(
  uri: &str,
  expected_name: &str,
  expected_visibility: &str,
) -> StdResult<(String, String), String> {
  let remainder = uri
    .strip_prefix("owner-skill://")
    .ok_or_else(|| "owner skill resource URI has an invalid scheme".to_owned())?;
  let mut components = remainder.split('/');
  let commit = components.next().unwrap_or_default();
  let visibility = components.next().unwrap_or_default();
  let name = components.next().unwrap_or_default();
  let path_components = components.collect::<Vec<_>>();
  if !matches!(commit.len(), 40 | 64)
    || !commit
      .bytes()
      .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    || visibility != expected_visibility
    || !matches!(visibility, "internal" | "private")
    || name != expected_name
    || path_components.is_empty()
    || path_components.len() > MAX_BUNDLE_DEPTH
  {
    return Err("owner skill resource URI does not match the selected bundle".into());
  }
  let encoded_path = path_components.join("/");
  let decoded = path_components
    .into_iter()
    .map(decode_owner_uri_component)
    .collect::<StdResult<Vec<_>, _>>()?;
  let path = decoded.join("/");
  if path.len() > 1_024 || encode_uri_path(&path) != encoded_path {
    return Err("owner skill resource URI path exceeds its byte limit".into());
  }
  Ok((commit.to_owned(), path))
}

fn validate_owner_selection_commit(selection: &Value, uri_commit: &str) -> StdResult<(), String> {
  let selection_commit = selection
    .pointer("/structuredContent/snapshot_commit")
    .and_then(Value::as_str)
    .ok_or_else(|| "owner skill selection has no snapshot commit".to_owned())?;
  if selection_commit != uri_commit {
    return Err("owner skill root URI does not match its selected snapshot commit".into());
  }
  Ok(())
}

fn decode_owner_uri_component(component: &str) -> StdResult<String, String> {
  let mut bytes = Vec::with_capacity(component.len());
  let mut encoded = component.bytes();
  while let Some(byte) = encoded.next() {
    if byte == b'%' {
      let high = encoded
        .next()
        .ok_or_else(|| "owner resource URI has an invalid escape".to_owned())?;
      let low = encoded
        .next()
        .ok_or_else(|| "owner resource URI has an invalid escape".to_owned())?;
      let high = (high as char)
        .to_digit(16)
        .ok_or_else(|| "owner resource URI has an invalid escape".to_owned())?;
      let low = (low as char)
        .to_digit(16)
        .ok_or_else(|| "owner resource URI has an invalid escape".to_owned())?;
      bytes.push(
        u8::try_from((high << 4) | low).map_err(|error| format!("owner resource URI escape is invalid: {error}"))?,
      );
    } else {
      bytes.push(byte);
    }
  }
  let decoded = from_utf8(&bytes).map_err(|error| format!("owner resource URI path is not valid UTF-8: {error}"))?;
  if decoded.is_empty()
    || decoded == "."
    || decoded == ".."
    || decoded.contains('/')
    || decoded.contains('\\')
    || decoded.chars().any(char::is_control)
  {
    return Err("owner skill resource URI contains an unsafe path component".into());
  }
  Ok(decoded.to_owned())
}

fn validate_materializer_manifest_size(manifest: &Value) -> StdResult<(), String> {
  let size = serde_json::to_vec(manifest).map_or(usize::MAX, |serialized| serialized.len());
  if size > MAX_MATERIALIZER_MANIFEST_BYTES {
    return Err("broker skill manifest exceeds the 4,000,000-byte delivery limit".into());
  }
  Ok(())
}

fn validate_root_frontmatter(resources: &[(String, Vec<u8>)], entry: &Value) -> StdResult<(), String> {
  let root = resources
    .iter()
    .find(|(path, _)| path == "SKILL.md")
    .map(|(_, bytes)| bytes)
    .ok_or_else(|| "skill manifest omits its root SKILL.md resource".to_owned())?;
  let actual = bundle_frontmatter(root)?;
  let listed = entry
    .get("frontmatter")
    .ok_or_else(|| "skill manifest omits its parsed frontmatter".to_owned())?;
  if &actual != listed {
    return Err("root SKILL.md frontmatter does not match the public skill manifest".into());
  }
  Ok(())
}

fn parse_skill_uri(uri: &str, expected_name: &str) -> StdResult<(String, String), String> {
  let remainder = uri
    .strip_prefix("skill://")
    .ok_or_else(|| "skill resource URI has an invalid scheme".to_owned())?;
  if remainder
    .chars()
    .any(|character| matches!(character, '?' | '#' | '%' | '\\'))
  {
    return Err("skill resource URI contains an unsupported encoded or query path".into());
  }
  let mut components = remainder.split('/');
  let commit = components.next().unwrap_or_default();
  let name = components.next().unwrap_or_default();
  let path_components: Vec<&str> = components.collect();
  if !matches!(commit.len(), 40 | 64)
    || !commit
      .bytes()
      .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    || name != expected_name
    || path_components.is_empty()
    || path_components.len() > MAX_BUNDLE_DEPTH
    || path_components.iter().any(|component| {
      component.is_empty()
        || *component == "."
        || *component == ".."
        || component.starts_with('.')
        || !component
          .bytes()
          .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    })
  {
    return Err("skill resource URI is not a normalized relative bundle path".into());
  }
  let path = path_components.join("/");
  if path.len() > 1_024 {
    return Err("skill resource URI path exceeds its byte limit".into());
  }
  Ok((commit.to_owned(), path))
}

fn valid_sha256(value: &str) -> bool {
  value.strip_prefix("sha256:").is_some_and(|digest| {
    digest.len() == 64
      && digest
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
  })
}

fn write_materialized_resource(root: &File, relative_path: &str, bytes: &[u8]) -> StdResult<(), String> {
  let mut components = relative_path.split('/').peekable();
  let mut directory = root
    .try_clone()
    .map_err(|error| format!("could not duplicate the staging directory handle: {error}"))?;
  let mut directories = vec![
    directory
      .try_clone()
      .map_err(|error| format!("could not duplicate staging handle: {error}"))?,
  ];
  while let Some(component) = components.next() {
    if components.peek().is_none() {
      let mut file = File::from(
        openat(
          &directory,
          component,
          OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
          Mode::RUSR | Mode::WUSR,
        )
        .map_err(|error| format!("could not create a regular skill resource file: {error}"))?,
      );
      file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| format!("could not write or sync a skill resource file: {error}"))?;
      break;
    }
    mkdirat(&directory, component, Mode::RUSR | Mode::WUSR | Mode::XUSR)
      .map_err(|error| format!("could not create a skill resource directory: {error}"))?;
    directory = File::from(
      openat(
        &directory,
        component,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
      )
      .map_err(|error| format!("skill resource directory is unavailable or unsafe: {error}"))?,
    );
    directories.push(
      directory
        .try_clone()
        .map_err(|error| format!("could not duplicate resource directory: {error}"))?,
    );
  }
  for directory in directories.iter().rev() {
    directory
      .sync_all()
      .map_err(|error| format!("could not sync a skill resource directory: {error}"))?;
  }
  Ok(())
}

pub(super) fn protocol_result(
  vault_root: &Path,
  selector: &Path,
  snapshot_commit: &str,
  method: &str,
  requested_uri: Option<&str>,
) -> StdResult<Value, String> {
  let entries = manifest_entries(vault_root, selector, snapshot_commit)?;
  render_protocol_result(vault_root, snapshot_commit, method, requested_uri, &entries, false)
}

/// Builds a public protocol response and retains the exact source bytes that produced it.
pub(super) fn public_protocol_result(
  vault_root: &Path,
  catalog: &[Value],
  bundles: &str,
  snapshot_commit: &str,
  method: &str,
  requested_uri: Option<&str>,
) -> StdResult<PublicProtocolResult, String> {
  if catalog.len() > MAX_SKILL_RESULTS {
    return Err("more than 50 public skills are available; no partial manifest was returned".into());
  }
  let mut names = HashSet::new();
  let mut entries = legacy_manifest_entries(vault_root, snapshot_commit, catalog.to_vec(), &mut names, true)?;
  let mut inactive_roots = Vec::new();
  append_bundle_manifest_entries(
    vault_root,
    snapshot_commit,
    bundles,
    "public",
    None,
    &mut names,
    &mut entries,
    true,
    &mut inactive_roots,
  )?;
  entries.sort_by(|left, right| left.uri.cmp(&right.uri));
  check_public_manifest_limits(&entries)?;
  let mut captured = inactive_roots;
  let mut prefixes = vec!["skills/".to_owned()];
  let mut seen = HashSet::new();
  for (path, _) in &captured {
    if !seen.insert(path.clone()) {
      return Err("public skill manifest contains duplicate source paths".into());
    }
  }
  for resource in entries.iter().flat_map(|entry| &entry.resources) {
    let path = resource
      .relative_path
      .to_str()
      .and_then(|path| path.strip_prefix("public/"))
      .ok_or_else(|| "public skill resource path is invalid".to_owned())?;
    if !seen.insert(path.to_owned()) {
      return Err("public skill manifest contains duplicate source paths".into());
    }
    captured.push((
      path.to_owned(),
      resource
        .source_bytes
        .clone()
        .ok_or_else(|| "public skill manifest lacks captured source bytes".to_owned())?,
    ));
  }
  for entry in &entries {
    if entry
      .resources
      .iter()
      .any(|resource| resource.relative_path.components().count() >= 4)
    {
      prefixes.push(format!("skills/{}/", entry.name));
    }
  }
  let result = render_protocol_result(vault_root, snapshot_commit, method, requested_uri, &entries, true)?;
  Ok((result, captured, prefixes))
}

pub(super) fn owner_bundle_selection_result(
  vault_root: &Path,
  selector: &Path,
  snapshot_commit: &str,
  visibility: &str,
  skill_id: Option<&str>,
) -> StdResult<Value, String> {
  if !matches!(visibility, "internal" | "private") {
    return Err("owner bundle visibility must be internal or private".into());
  }
  let records = validate_owner_bundles(vault_root, selector, visibility)?;
  let mut names = HashSet::new();
  let mut entries = Vec::new();
  append_bundle_manifest_entries(
    vault_root,
    snapshot_commit,
    &records,
    visibility,
    skill_id,
    &mut names,
    &mut entries,
    false,
    &mut Vec::new(),
  )?;
  entries.sort_by(|left, right| left.uri.cmp(&right.uri));
  check_owner_manifest_limits(&entries, visibility)?;
  let skills = entries
    .iter()
    .map(|entry| {
      let mut manifest = manifest_entry_value(entry);
      let name = entry.name.clone();
      let skill_id = format!("skill-{name}");
      manifest["id"] = json!(skill_id);
      manifest["path"] = json!(format!("{visibility}/skills/{name}/SKILL.md"));
      manifest
    })
    .collect::<Vec<_>>();
  let result = json!({
    "content":[{"type":"text","text":format!(
      "{} matching active {visibility} skill bundles\nsnapshot_commit: {snapshot_commit}\nUse the returned owner-skill URI with resources/read.",
      skills.len()
    )}],
    "structuredContent":{"skills":skills,"snapshot_commit":snapshot_commit}
  });
  if serde_json::to_vec(&result).map_or(usize::MAX, |bytes| bytes.len()) > MAX_MANIFEST_RESULT_BYTES {
    return Err("owner skill bundle manifest exceeds its delivery limit; no partial result was returned".into());
  }
  Ok(result)
}

pub(super) fn owner_bundle_protocol_result(
  vault_root: &Path,
  selector: &Path,
  snapshot_commit: &str,
  visibility: &str,
  method: &str,
  requested_uri: Option<&str>,
) -> StdResult<Value, String> {
  if !matches!(visibility, "internal" | "private") {
    return Err("owner bundle visibility must be internal or private".into());
  }
  let skill_id = if matches!(method, "skills/get" | "resources/read") {
    requested_uri
      .and_then(owner_skill_uri_name)
      .map(|name| format!("skill-{name}"))
  } else {
    None
  };
  let records = validate_owner_bundles(vault_root, selector, visibility)?;
  let mut names = HashSet::new();
  let mut entries = Vec::new();
  append_bundle_manifest_entries(
    vault_root,
    snapshot_commit,
    &records,
    visibility,
    skill_id.as_deref(),
    &mut names,
    &mut entries,
    false,
    &mut Vec::new(),
  )?;
  entries.sort_by(|left, right| left.uri.cmp(&right.uri));
  check_owner_manifest_limits(&entries, visibility)?;
  render_protocol_result(vault_root, snapshot_commit, method, requested_uri, &entries, false)
}

fn render_protocol_result(
  vault_root: &Path,
  snapshot_commit: &str,
  method: &str,
  requested_uri: Option<&str>,
  entries: &[ManifestEntry],
  captured: bool,
) -> StdResult<Value, String> {
  let result = match method {
    "skills/list" => json!({
      "resultType":"complete",
      "skills":entries.iter().map(manifest_entry_value).collect::<Vec<_>>()
    }),
    "skills/get" => {
      let uri = requested_uri.ok_or_else(|| "invalid params: skills/get requires a skill URI".to_owned())?;
      let entry = entries
        .iter()
        .find(|entry| entry.uri == uri)
        .ok_or_else(|| uri_error(uri, snapshot_commit))?;
      json!({"resultType":"complete","skill":manifest_entry_value(entry)})
    }
    "resources/list" => json!({
      "resources":entries.iter().flat_map(|entry| entry.resources.iter().map(move |resource| (entry, resource))).map(|(entry, resource)| json!({
        "uri":resource.uri,
        "name":if resource.uri == entry.uri { entry.name.as_str() } else { resource.relative_path.file_name().and_then(OsStr::to_str).unwrap_or("resource") },
        "mimeType":resource.mime_type
      })).collect::<Vec<_>>()
    }),
    "resources/read" => {
      let uri = requested_uri.ok_or_else(|| "invalid params: resources/read requires a resource URI".to_owned())?;
      let resource = entries
        .iter()
        .flat_map(|entry| entry.resources.iter())
        .find(|resource| resource.uri == uri)
        .ok_or_else(|| uri_error(uri, snapshot_commit))?;
      let bytes = match &resource.generated {
        Some(bytes) => bytes.clone(),
        None if captured => resource
          .source_bytes
          .clone()
          .ok_or_else(|| "resource source was not captured".to_owned())?,
        None => read_snapshot_file(vault_root, &resource.relative_path, MAX_BUNDLE_BYTES)?,
      };
      let digest = digest(&bytes);
      if bytes.len() as u64 != resource.size || digest != resource.digest {
        return Err("stale snapshot: resource bytes no longer match the manifest".into());
      }
      let contents = match String::from_utf8(bytes) {
        Ok(text) => json!({"uri":resource.uri,"mimeType":resource.mime_type,"text":text}),
        Err(error) => json!({
          "uri":resource.uri,
          "mimeType":resource.mime_type,
          "blob":BASE64_STANDARD.encode(error.into_bytes())
        }),
      };
      json!({"contents":[contents]})
    }
    _ => return Err("unsupported skill protocol method".into()),
  };
  let size = serde_json::to_vec(&result).map_or(usize::MAX, |serialized| serialized.len());
  let result_limit = if method == "resources/read" {
    MAX_RESOURCE_RESULT_BYTES
  } else {
    MAX_MANIFEST_RESULT_BYTES
  };
  if size > result_limit {
    return Err("skill manifest or resource result exceeds the delivery limit; no partial result was returned".into());
  }
  Ok(result)
}

fn manifest_entries(
  vault_root: &Path,
  selector: &Path,
  snapshot_commit: &str,
) -> StdResult<Vec<ManifestEntry>, String> {
  let summaries = select_manifest_summaries(vault_root, selector)?;
  let mut names = HashSet::new();
  let mut entries = legacy_manifest_entries(vault_root, snapshot_commit, summaries, &mut names, false)?;
  let records = validate_public_bundles(vault_root, selector)?;
  append_bundle_manifest_entries(
    vault_root,
    snapshot_commit,
    &records,
    "public",
    None,
    &mut names,
    &mut entries,
    false,
    &mut Vec::new(),
  )?;
  entries.sort_by(|left, right| left.uri.cmp(&right.uri));
  if entries.len() > 50 {
    return Err("more than 50 public skills are available; no partial manifest was returned".into());
  }
  Ok(entries)
}

fn legacy_manifest_entries(
  vault_root: &Path,
  snapshot_commit: &str,
  summaries: Vec<Value>,
  names: &mut HashSet<String>,
  capture: bool,
) -> StdResult<Vec<ManifestEntry>, String> {
  let mut entries = Vec::new();
  for summary in summaries {
    let name = summary
      .get("id")
      .and_then(Value::as_str)
      .and_then(|id| id.strip_prefix("skill-"))
      .filter(|name| valid_skill_name(name))
      .ok_or_else(|| "legacy skill has an invalid portable name".to_owned())?
      .to_owned();
    if !names.insert(name.clone()) {
      return Err("public skills contain duplicate names; no partial manifest was returned".into());
    }
    let path = summary
      .get("path")
      .and_then(Value::as_str)
      .ok_or_else(|| "legacy skill selector omitted its path".to_owned())?;
    validate_vault_path(path).map_err(|error| error.web_message())?;
    let record = summary
      .get("source_record")
      .cloned()
      .ok_or_else(|| "legacy skill selector omitted its source record".to_owned())?;
    let frontmatter = legacy_frontmatter(&record, &name, &summary)?;
    let source = read_snapshot_file(vault_root, Path::new(path), super::MAX_ENTRY_BYTES)?;
    let body = markdown_body(&source)?;
    let generated = render_legacy_skill(&frontmatter, body);
    let resource = manifest_resource(
      snapshot_commit,
      &name,
      Path::new(path),
      "SKILL.md",
      &generated,
      Some(generated.clone()),
      capture.then_some(source),
    );
    entries.push(ManifestEntry {
      name: name.clone(),
      uri: skill_uri(snapshot_commit, &name, "SKILL.md"),
      frontmatter,
      resources: vec![resource],
    });
    if capture {
      check_public_manifest_limits(&entries)?;
    }
  }
  Ok(entries)
}

fn validate_public_bundles(vault_root: &Path, selector: &Path) -> StdResult<String, String> {
  validate_bundles_for_visibility(vault_root, selector, "public")
}

fn validate_owner_bundles(vault_root: &Path, selector: &Path, visibility: &str) -> StdResult<String, String> {
  if !matches!(visibility, "internal" | "private") {
    return Err("owner bundle visibility must be internal or private".into());
  }
  validate_bundles_for_visibility(vault_root, selector, visibility)
}

fn validate_bundles_for_visibility(vault_root: &Path, selector: &Path, visibility: &str) -> StdResult<String, String> {
  let bundle_validator = selector
    .parent()
    .ok_or_else(|| "skill selector path has no parent".to_owned())?
    .join("validate-skill-bundles.py");
  let mut validator = Command::new("python3");
  validator.arg("-I").arg("-B").arg(&bundle_validator);
  if visibility == "public" {
    validator.arg("--public-records");
  } else {
    validator.arg("--owner-records").arg(visibility);
  }
  validator.arg(vault_root);
  let validator_output = run_bounded_stdout(
    &mut validator,
    MAX_MANIFEST_OUTPUT_BYTES,
    SELECTOR_TIMEOUT_POLLS,
    "public bundle validator",
  )?;
  from_utf8(&validator_output)
    .map(str::to_owned)
    .map_err(|error| format!("public bundle validator returned invalid UTF-8: {error}"))
}

#[expect(
  clippy::too_many_arguments,
  reason = "Manifest assembly needs its bounds and output accumulators"
)]
fn append_bundle_manifest_entries(
  vault_root: &Path,
  snapshot_commit: &str,
  records: &str,
  visibility: &str,
  skill_id: Option<&str>,
  names: &mut HashSet<String>,
  entries: &mut Vec<ManifestEntry>,
  capture: bool,
  inactive_roots: &mut Vec<(String, Vec<u8>)>,
) -> StdResult<(), String> {
  let mut captured_bytes = entries
    .iter()
    .flat_map(|entry| &entry.resources)
    .map(|resource| resource.source_bytes.as_ref().map_or(0, Vec::len))
    .sum::<usize>();
  let mut record_count = 0_usize;
  let mut visited = 0_usize;
  for line in records.lines().filter(|line| !line.is_empty()) {
    record_count = record_count.saturating_add(1);
    if capture && record_count > MAX_BUNDLE_TREE_ENTRIES {
      return Err("public bundle catalog exceeds its entry limit".into());
    }
    let fields = line.split('\t').collect::<Vec<_>>();
    if fields.len() != 5 || fields[1] != "skill" || fields[2] != visibility {
      return Err("skill bundle validator returned an invalid record".into());
    }
    let path = fields[4].split('/').collect::<Vec<_>>();
    if path.len() != 4
      || path[0] != visibility
      || path[1] != "skills"
      || path[3] != "SKILL.md"
      || !valid_skill_name(path[2])
      || fields[0] != format!("skill-{}", path[2])
    {
      return Err("skill bundle validator returned an invalid bundle path or ID".into());
    }
    if skill_id.is_some_and(|skill_id| skill_id != fields[0]) {
      continue;
    }
    if let Some(entry) = bundle_manifest_entry(
      vault_root,
      snapshot_commit,
      fields[4],
      visibility,
      capture,
      &mut captured_bytes,
      &mut visited,
      inactive_roots,
    )? {
      if !names.insert(entry.name.clone()) {
        return Err("public skills contain duplicate names; no partial manifest was returned".into());
      }
      entries.push(entry);
      if capture {
        check_public_manifest_limits(entries)?;
      } else if visibility != "public" && entries.len() > MAX_SKILL_RESULTS {
        return Err(format!(
          "more than 50 active {visibility} skill bundles match; no partial manifest was returned"
        ));
      }
    }
  }
  Ok(())
}

#[expect(
  clippy::too_many_arguments,
  reason = "Entry verification shares the manifest bounds and accumulators"
)]
fn bundle_manifest_entry(
  vault_root: &Path,
  snapshot_commit: &str,
  skill_path: &str,
  visibility: &str,
  capture: bool,
  captured_bytes: &mut usize,
  visited: &mut usize,
  inactive_roots: &mut Vec<(String, Vec<u8>)>,
) -> StdResult<Option<ManifestEntry>, String> {
  let skill_path = Path::new(skill_path);
  let bundle_root = skill_path
    .parent()
    .ok_or_else(|| "skill bundle path is invalid".to_owned())?;
  let name = bundle_root
    .file_name()
    .and_then(OsStr::to_str)
    .ok_or_else(|| "public bundle name is invalid".to_owned())?
    .to_owned();
  if !valid_skill_name(&name) {
    return Err("skill bundle has an invalid name".into());
  }
  let skill_bytes = read_snapshot_file(vault_root, skill_path, MAX_BUNDLE_BYTES)?;
  if capture {
    *captured_bytes = captured_bytes.saturating_add(skill_bytes.len());
    if *captured_bytes > MAX_BUNDLE_BYTES {
      return Err("skill manifest exceeds its aggregate resource limit".into());
    }
  }
  let frontmatter = bundle_frontmatter(&skill_bytes)?;
  if frontmatter.get("name").and_then(Value::as_str) != Some(name.as_str()) {
    return Err("skill bundle frontmatter name does not match its directory".into());
  }
  let sot = frontmatter
    .pointer("/metadata/sot")
    .and_then(Value::as_str)
    .and_then(|value| serde_json::from_str::<Value>(value).ok())
    .ok_or_else(|| "skill bundle metadata is invalid".to_owned())?;
  if sot.get("visibility").and_then(Value::as_str) != Some(visibility) {
    return Err("skill bundle visibility does not match its placement".into());
  }
  if sot.get("lifecycle").and_then(Value::as_str) != Some("active")
    || sot.get("status").and_then(Value::as_str) != Some("active")
  {
    if capture {
      let relative = skill_path
        .to_str()
        .and_then(|path| path.strip_prefix(&format!("{visibility}/")))
        .ok_or_else(|| "invalid skill bundle root".to_owned())?;
      inactive_roots.push((relative.to_owned(), skill_bytes));
    }
    return Ok(None);
  }
  let paths = if capture {
    bundle_resource_paths_with_budget(vault_root, bundle_root, visited)?
  } else {
    bundle_resource_paths(vault_root, bundle_root)?
  };
  if paths.len() > MAX_BUNDLE_FILES {
    return Err("skill bundle exceeds the 512-resource limit".into());
  }
  let resources = bundle_manifest_resources(
    vault_root,
    snapshot_commit,
    &name,
    bundle_root,
    &skill_bytes,
    paths,
    capture,
    captured_bytes,
  )?;
  let mut resources = resources;
  if visibility != "public" {
    let bundle_root = Path::new(visibility).join("skills").join(&name);
    for resource in &mut resources {
      let relative_path = resource
        .relative_path
        .strip_prefix(&bundle_root)
        .map_err(|error| format!("owner skill resource path escaped its bundle: {error}"))?
        .to_str()
        .ok_or_else(|| "owner skill resource path is not UTF-8".to_owned())?;
      resource.uri = owner_skill_uri(snapshot_commit, visibility, &name, relative_path);
    }
  }
  let root_skill_uri = if visibility == "public" {
    skill_uri(snapshot_commit, &name, "SKILL.md")
  } else {
    owner_skill_uri(snapshot_commit, visibility, &name, "SKILL.md")
  };
  if resources
    .iter()
    .filter(|resource| resource.uri == root_skill_uri)
    .count()
    != 1
  {
    return Err("skill bundle manifest must contain one root SKILL.md".into());
  }
  Ok(Some(ManifestEntry {
    name,
    uri: root_skill_uri,
    frontmatter,
    resources,
  }))
}

#[expect(
  clippy::too_many_arguments,
  reason = "Resource verification shares the manifest bounds and accumulators"
)]
fn bundle_manifest_resources(
  vault_root: &Path,
  snapshot_commit: &str,
  name: &str,
  bundle_root: &Path,
  skill_bytes: &[u8],
  paths: Vec<PathBuf>,
  capture: bool,
  captured_bytes: &mut usize,
) -> StdResult<Vec<ManifestResource>, String> {
  let mut resources = Vec::with_capacity(paths.len());
  let mut total_size = 0_u64;
  for path in paths {
    let bytes = read_snapshot_file(vault_root, &path, MAX_BUNDLE_BYTES)?;
    if capture && path != bundle_root.join("SKILL.md") {
      *captured_bytes = captured_bytes.saturating_add(bytes.len());
      if *captured_bytes > MAX_BUNDLE_BYTES {
        return Err("public skill manifest exceeds its aggregate resource limit".into());
      }
    }
    total_size = total_size.saturating_add(bytes.len() as u64);
    if total_size > MAX_BUNDLE_BYTES as u64 {
      return Err("public skill bundle exceeds the 16 MiB resource limit".into());
    }
    let relative = path
      .strip_prefix(bundle_root)
      .map_err(|error| format!("public bundle resource escaped its root: {error}"))?;
    if relative == Path::new("SKILL.md") && bytes != skill_bytes {
      return Err("public bundle SKILL.md changed while creating its manifest".into());
    }
    let uri_path = relative
      .to_str()
      .ok_or_else(|| "skill resource path is not UTF-8".to_owned())?;
    resources.push(manifest_resource(
      snapshot_commit,
      name,
      &path,
      uri_path,
      &bytes,
      None,
      capture.then(|| bytes.clone()),
    ));
  }
  Ok(resources)
}

fn select_manifest_summaries(vault_root: &Path, selector: &Path) -> StdResult<Vec<Value>, String> {
  let mut command = Command::new("python3");
  command
    .arg("-I")
    .arg("-B")
    .arg(selector.as_os_str())
    .arg("--vault-root")
    .arg(vault_root.as_os_str())
    .arg("--include-record")
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
  let mut child = command
    .spawn()
    .map_err(|error| format!("skill selector is unavailable: {error}"))?;
  let mut stdout = child
    .stdout
    .take()
    .ok_or_else(|| "skill selector output is unavailable".to_owned())?;
  let reader = thread::spawn(move || {
    let mut captured = Vec::with_capacity(MAX_MANIFEST_OUTPUT_BYTES + 1);
    let mut buffer = [0_u8; 8_192];
    loop {
      let count = stdout
        .read(&mut buffer)
        .map_err(|error| format!("could not read skill manifest selector output: {error}"))?;
      if count == 0 {
        break;
      }
      let remaining = (MAX_MANIFEST_OUTPUT_BYTES + 1).saturating_sub(captured.len());
      captured.extend_from_slice(&buffer[..count.min(remaining)]);
    }
    Ok::<_, String>(captured)
  });
  let mut exited = false;
  for _ in 0..SELECTOR_TIMEOUT_POLLS {
    match child.try_wait() {
      Ok(Some(_)) => {
        exited = true;
        break;
      }
      Ok(None) => thread::sleep(Duration::from_millis(25)),
      Err(_) => break,
    }
  }
  if !exited {
    let _ = child.kill();
    let _ = child.wait();
    let _ = reader.join();
    return Err("skill manifest selection exceeded its time limit".into());
  }
  let status = child
    .wait()
    .map_err(|error| format!("skill manifest selector did not exit: {error}"))?;
  let output = reader
    .join()
    .map_err(|_foo| "skill manifest reader failed".to_owned())??;
  if !status.success() || output.len() > MAX_MANIFEST_OUTPUT_BYTES {
    return Err("public skill selection failed; no partial manifest was returned".into());
  }
  serde_json::from_slice(&output)
    .map_err(|error| format!("skill selector returned an invalid manifest source: {error}"))
}

fn run_bounded_stdout(
  command: &mut Command,
  maximum: usize,
  timeout_polls: usize,
  description: &str,
) -> StdResult<Vec<u8>, String> {
  command.stdout(Stdio::piped()).stderr(Stdio::null());
  let mut child = command
    .spawn()
    .map_err(|error| format!("{description} is unavailable: {error}"))?;
  let mut stdout = child
    .stdout
    .take()
    .ok_or_else(|| format!("{description} output is unavailable"))?;
  let reader = thread::spawn(move || {
    let mut captured = Vec::with_capacity(maximum.saturating_add(1));
    let mut buffer = [0_u8; 8_192];
    loop {
      let count = stdout
        .read(&mut buffer)
        .map_err(|error| format!("could not read bounded validator output: {error}"))?;
      if count == 0 {
        break;
      }
      let remaining = maximum.saturating_add(1).saturating_sub(captured.len());
      captured.extend_from_slice(&buffer[..count.min(remaining)]);
    }
    Ok::<_, String>(captured)
  });
  let mut exited = false;
  for _ in 0..timeout_polls {
    match child.try_wait() {
      Ok(Some(_)) => {
        exited = true;
        break;
      }
      Ok(None) => thread::sleep(Duration::from_millis(25)),
      Err(_) => break,
    }
  }
  if !exited {
    let _ = child.kill();
    let _ = child.wait();
    let _ = reader.join();
    return Err(format!("{description} exceeded its time limit"));
  }
  let status = child
    .wait()
    .map_err(|error| format!("{description} did not exit: {error}"))?;
  let output = reader.join().map_err(|_foo| format!("{description} reader failed"))??;
  if !status.success() || output.len() > maximum {
    return Err(format!(
      "{description} failed or exceeded its output limit; no partial result was returned"
    ));
  }
  Ok(output)
}

fn legacy_frontmatter(record: &Value, name: &str, summary: &Value) -> StdResult<Value, String> {
  let record =
    serde_json::to_string(record).map_err(|error| format!("could not encode legacy skill metadata: {error}"))?;
  let description = summary
    .get("description")
    .and_then(Value::as_str)
    .ok_or_else(|| "legacy skill selector omitted its description".to_owned())?;
  Ok(json!({
    "name":name,
    "description":description,
    "metadata":{"sot":record}
  }))
}

fn render_legacy_skill(frontmatter: &Value, body: &[u8]) -> Vec<u8> {
  let name = frontmatter.get("name").and_then(Value::as_str).unwrap_or_default();
  let description = frontmatter
    .get("description")
    .and_then(Value::as_str)
    .unwrap_or_default();
  let sot = frontmatter
    .pointer("/metadata/sot")
    .and_then(Value::as_str)
    .unwrap_or_default();
  let mut generated = format!(
    "---\nname: {}\ndescription: {}\nmetadata:\n  sot: {}\n---\n",
    yaml_single_quote(name),
    yaml_single_quote(description),
    yaml_single_quote(sot)
  )
  .into_bytes();
  generated.extend_from_slice(body);
  generated
}

fn markdown_body(source: &[u8]) -> StdResult<&[u8], String> {
  let mut offset = 0;
  let mut line_number = 0;
  for line in source.split_inclusive(|byte| *byte == b'\n') {
    line_number += 1;
    let line_end = offset + line.len();
    let value = line.strip_suffix(b"\n").unwrap_or(line);
    let value = value.strip_suffix(b"\r").unwrap_or(value);
    if line_number == 1 {
      if value != b"---" {
        return Err("legacy skill is missing frontmatter".into());
      }
    } else if value == b"---" {
      return Ok(&source[line_end..]);
    }
    offset = line_end;
  }
  Err("legacy skill has unterminated frontmatter".into())
}

fn bundle_frontmatter(source: &[u8]) -> StdResult<Value, String> {
  let source = from_utf8(source).map_err(|error| format!("bundle SKILL.md is not valid UTF-8: {error}"))?;
  let mut lines = source.lines();
  if lines.next() != Some("---") {
    return Err("bundle SKILL.md has invalid frontmatter".into());
  }
  let mut fields = serde_json::Map::new();
  let mut metadata = serde_json::Map::new();
  let mut metadata_seen = false;
  let mut closed = false;
  for line in lines {
    if line == "---" {
      closed = true;
      break;
    }
    if line.is_empty() || line.trim_start().starts_with('#') {
      continue;
    }
    if let Some(value) = line.strip_prefix("  sot:") {
      if !metadata_seen || metadata.contains_key("sot") {
        return Err("bundle metadata has a misplaced or duplicate field".into());
      }
      metadata.insert("sot".into(), Value::String(yaml_scalar(value.trim())?));
      continue;
    }
    if line.starts_with("  ") {
      return Err("bundle metadata contains an unsupported field".into());
    }
    let (key, value) = line
      .split_once(':')
      .ok_or_else(|| "bundle frontmatter contains an invalid field".to_owned())?;
    if key == "metadata" {
      if metadata_seen || !value.trim().is_empty() {
        return Err("bundle frontmatter has a duplicate or invalid metadata field".into());
      }
      metadata_seen = true;
      continue;
    }
    if fields.contains_key(key) {
      return Err("bundle frontmatter contains a duplicate field".into());
    }
    let parsed = yaml_scalar(value.trim())?;
    let json_value =
      if matches!(key, "user-invocable" | "disable-model-invocation") && matches!(parsed.as_str(), "true" | "false") {
        Value::Bool(parsed == "true")
      } else {
        Value::String(parsed)
      };
    fields.insert(key.to_owned(), json_value);
  }
  if !closed {
    return Err("bundle SKILL.md has unterminated frontmatter".into());
  }
  if !metadata.contains_key("sot") {
    return Err("bundle frontmatter is missing metadata.sot".into());
  }
  fields.insert("metadata".into(), Value::Object(metadata));
  Ok(Value::Object(fields))
}

fn yaml_scalar(value: &str) -> StdResult<String, String> {
  if let Some(inner) = value.strip_prefix('\'').and_then(|inner| inner.strip_suffix('\'')) {
    if inner.replace("''", "").contains('\'') {
      return Err("bundle frontmatter has an invalid quoted value".into());
    }
    return Ok(inner.replace("''", "'"));
  }
  if value.starts_with('"') {
    return serde_json::from_str(value)
      .map_err(|error| format!("bundle frontmatter has an invalid quoted value: {error}"));
  }
  Ok(value.to_owned())
}

fn collect_bundle_resource_paths(
  directory: &Path,
  vault_root: &Path,
  depth: usize,
  paths: &mut Vec<PathBuf>,
  total_bytes: &mut u64,
  visited: &mut usize,
) -> StdResult<(), String> {
  if depth > MAX_BUNDLE_DEPTH {
    return Err("public skill bundle exceeds the path depth limit".into());
  }
  let mut entries = Vec::new();
  for entry in read_dir(directory).map_err(|error| format!("public skill bundle directory cannot be read: {error}"))? {
    *visited = visited.saturating_add(1);
    if *visited > MAX_BUNDLE_TREE_ENTRIES {
      return Err("public skill bundle exceeds its tree entry limit".into());
    }
    entries.push(entry.map_err(|error| format!("public skill bundle directory cannot be read: {error}"))?);
  }
  entries.sort_by_key(DirEntry::file_name);
  for entry in entries {
    let path = entry.path();
    let metadata =
      symlink_metadata(&path).map_err(|error| format!("public bundle path changed during validation: {error}"))?;
    if metadata.file_type().is_symlink() {
      return Err("public bundle contains a symlink".into());
    }
    if metadata.is_dir() {
      collect_bundle_resource_paths(&path, vault_root, depth + 1, paths, total_bytes, visited)?;
    } else if metadata.is_file() {
      *total_bytes = total_bytes.saturating_add(metadata.len());
      if *total_bytes > MAX_BUNDLE_BYTES as u64 || paths.len() >= MAX_BUNDLE_FILES {
        return Err("public skill bundle exceeds its resource limits".into());
      }
      let relative = path
        .strip_prefix(vault_root)
        .map_err(|error| format!("public bundle path escaped the snapshot: {error}"))?
        .to_path_buf();
      paths.push(relative);
    } else {
      return Err("public bundle contains a non-regular resource".into());
    }
  }
  Ok(())
}

fn bundle_resource_paths(vault_root: &Path, bundle_root: &Path) -> StdResult<Vec<PathBuf>, String> {
  bundle_resource_paths_with_budget(vault_root, bundle_root, &mut 0)
}

fn bundle_resource_paths_with_budget(
  vault_root: &Path,
  bundle_root: &Path,
  visited: &mut usize,
) -> StdResult<Vec<PathBuf>, String> {
  let mut paths = Vec::new();
  let mut total_bytes = 0_u64;
  collect_bundle_resource_paths(
    &vault_root.join(bundle_root),
    vault_root,
    0,
    &mut paths,
    &mut total_bytes,
    visited,
  )?;
  paths.sort();
  Ok(paths)
}

fn manifest_resource(
  snapshot_commit: &str,
  name: &str,
  snapshot_path: &Path,
  uri_path: &str,
  bytes: &[u8],
  generated: Option<Vec<u8>>,
  source_bytes: Option<Vec<u8>>,
) -> ManifestResource {
  let uri = skill_uri(snapshot_commit, name, uri_path);
  ManifestResource {
    uri,
    relative_path: snapshot_path.to_path_buf(),
    digest: digest(bytes),
    size: bytes.len() as u64,
    mime_type: mime_type(snapshot_path),
    generated,
    source_bytes,
  }
}

fn check_public_manifest_limits(entries: &[ManifestEntry]) -> StdResult<(), String> {
  if entries.len() > MAX_SKILL_RESULTS {
    return Err("more than 50 public skills are available; no partial manifest was returned".into());
  }
  let mut count = 0_usize;
  let mut total = 0_usize;
  for resource in entries.iter().flat_map(|entry| &entry.resources) {
    count = count.saturating_add(1);
    total = total.saturating_add(resource.source_bytes.as_ref().map_or(0, Vec::len));
    if count > MAX_BUNDLE_FILES || total > MAX_BUNDLE_BYTES {
      return Err("public skill manifest exceeds its aggregate resource limit".into());
    }
  }
  Ok(())
}

fn check_owner_manifest_limits(entries: &[ManifestEntry], visibility: &str) -> StdResult<(), String> {
  if entries.len() > MAX_SKILL_RESULTS {
    return Err(format!(
      "more than 50 active {visibility} skill bundles match; no partial manifest was returned"
    ));
  }
  let mut count = 0_usize;
  let mut total = 0_u64;
  for resource in entries.iter().flat_map(|entry| &entry.resources) {
    count = count.saturating_add(1);
    total = total.saturating_add(resource.size);
    if count > MAX_BUNDLE_FILES || total > MAX_BUNDLE_BYTES as u64 {
      return Err(format!(
        "active {visibility} bundle catalog exceeds its aggregate 512-resource or 16-MiB limit"
      ));
    }
  }
  Ok(())
}

fn manifest_entry_value(entry: &ManifestEntry) -> Value {
  json!({
    "uri":entry.uri,
    "frontmatter":entry.frontmatter,
    "resources":entry.resources.iter().map(|resource| json!({
      "uri":resource.uri,
      "digest":resource.digest,
      "size":resource.size
    })).collect::<Vec<_>>()
  })
}

pub(super) fn read_snapshot_file(vault_root: &Path, path: &Path, limit: usize) -> StdResult<Vec<u8>, String> {
  let filesystem_root = File::open("/").map_err(|error| format!("filesystem root is unavailable: {error}"))?;
  let relative_root = vault_root
    .strip_prefix("/")
    .map_err(|error| format!("active snapshot source root must be absolute: {error}"))?;
  let root = if relative_root.as_os_str().is_empty() {
    filesystem_root
  } else {
    openat2(
      &filesystem_root,
      relative_root,
      OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
      Mode::empty(),
      ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
    )
    .map(File::from)
    .map_err(|error| format!("active snapshot source root is unavailable or unsafe: {error}"))?
  };
  let file = openat2(
    &root,
    path,
    OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
    Mode::empty(),
    ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
  )
  .map(File::from)
  .map_err(|error| format!("requested snapshot resource is unavailable or unsafe: {error}"))?;
  let metadata = file
    .metadata()
    .map_err(|error| format!("requested snapshot resource could not be inspected: {error}"))?;
  if !metadata.is_file() || metadata.len() > limit as u64 {
    return Err("requested snapshot resource exceeds its size limit".into());
  }
  let capacity = usize::try_from(metadata.len())
    .map_err(|error| format!("requested snapshot resource exceeds the addressable size: {error}"))?;
  let mut bytes = Vec::with_capacity(capacity);
  file
    .take(limit.saturating_add(1) as u64)
    .read_to_end(&mut bytes)
    .map_err(|error| format!("requested snapshot resource could not be read: {error}"))?;
  if bytes.len() > limit || bytes.len() as u64 != metadata.len() {
    return Err("requested snapshot resource changed while being read".into());
  }
  Ok(bytes)
}

fn valid_skill_name(name: &str) -> bool {
  !name.is_empty()
    && name.len() <= 64
    && name.split('-').all(|part| {
      !part.is_empty()
        && part
          .bytes()
          .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    })
    && (name.as_bytes()[0].is_ascii_lowercase() || name.as_bytes()[0].is_ascii_digit())
}

fn skill_uri(snapshot_commit: &str, name: &str, path: &str) -> String {
  format!("skill://{snapshot_commit}/{name}/{}", encode_uri_path(path))
}

fn owner_skill_uri(snapshot_commit: &str, visibility: &str, name: &str, path: &str) -> String {
  format!(
    "owner-skill://{snapshot_commit}/{visibility}/{name}/{}",
    encode_uri_path(path)
  )
}

pub(super) fn owner_skill_uri_visibility(uri: &str) -> Option<&'static str> {
  let remainder = uri.strip_prefix("owner-skill://")?;
  let mut components = remainder.split('/');
  let commit = components.next()?;
  let visibility = components.next()?;
  let name = components.next()?;
  let path = components.collect::<Vec<_>>();
  if uri.chars().any(|character| matches!(character, '?' | '#' | '\\'))
    || !matches!(visibility, "internal" | "private")
    || !matches!(commit.len(), 40 | 64)
    || !commit
      .bytes()
      .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    || !valid_skill_name(name)
    || path.is_empty()
    || path.len() > MAX_BUNDLE_DEPTH
    || path.iter().any(|part| {
      part.is_empty()
        || *part == "."
        || *part == ".."
        || !part
          .bytes()
          .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'~' | b'%'))
    })
  {
    return None;
  }
  if path.join("/").len() > 1_024 {
    return None;
  }
  Some(if visibility == "internal" {
    "internal"
  } else {
    "private"
  })
}

fn owner_skill_uri_name(uri: &str) -> Option<&str> {
  let mut components = uri.strip_prefix("owner-skill://")?.split('/');
  components.next()?;
  components.next()?;
  let name = components.next()?;
  valid_skill_name(name).then_some(name)
}

fn encode_uri_path(path: &str) -> String {
  path
    .bytes()
    .map(|byte| match byte {
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => char::from(byte).to_string(),
      _ => format!("%{byte:02X}"),
    })
    .collect()
}

fn uri_error(uri: &str, snapshot_commit: &str) -> String {
  let uri_commit = uri
    .strip_prefix("skill://")
    .or_else(|| uri.strip_prefix("owner-skill://"))
    .and_then(|value| value.split('/').next());
  if uri_commit.is_some_and(|commit| commit != snapshot_commit) {
    "stale snapshot: skill URI belongs to a different vault commit".into()
  } else if uri.starts_with("owner-skill://") {
    "invalid params: URI does not identify a listed owner skill bundle resource".into()
  } else {
    "invalid params: URI does not identify a listed public skill resource".into()
  }
}

fn digest(bytes: &[u8]) -> String {
  let mut value = String::from("sha256:");
  for byte in Sha256::digest(bytes) {
    write!(&mut value, "{byte:02x}").expect("writing to a string cannot fail");
  }
  value
}

fn mime_type(path: &Path) -> String {
  match path
    .extension()
    .and_then(OsStr::to_str)
    .map(str::to_ascii_lowercase)
    .as_deref()
  {
    Some("md" | "markdown") => "text/markdown",
    Some("txt") => "text/plain",
    Some("json") => "application/json",
    Some("html" | "htm") => "text/html",
    Some("css") => "text/css",
    Some("js" | "mjs") => "text/javascript",
    Some("sh") => "text/x-shellscript",
    Some("svg") => "image/svg+xml",
    Some("png") => "image/png",
    Some("jpg" | "jpeg") => "image/jpeg",
    Some("pdf") => "application/pdf",
    _ => "application/octet-stream",
  }
  .to_owned()
}

fn yaml_single_quote(value: &str) -> String {
  format!("'{}'", value.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn snapshot_pin_is_visible_in_text_for_owner_and_public_selection() {
    let records = vec![
      json!({"id":"skill-example", "title":"Example", "description":"Example skill",
      "version":"1", "path":"public/skills/example.md"}),
    ];
    let encoded = serde_json::to_vec(&records).expect("encode fixture");
    let owner = format_summaries(&encoded, "owner-commit").expect("owner selection");
    let public = select_catalog(&records, "public-commit", Some("skill-example")).expect("public selection");
    for (response, commit) in [(owner, "owner-commit"), (public, "public-commit")] {
      let text = response
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .expect("text content");
      assert!(text.contains(&format!("snapshot_commit: {commit}")));
      assert!(text.contains("expected_snapshot_commit"));
      assert_eq!(response["structuredContent"]["snapshot_commit"], commit);
      assert!(serde_json::to_vec(&response).expect("encoded response").len() <= MAX_SELECTION_RESULT_BYTES);
    }
  }

  #[test]
  fn public_protocol_combines_standalone_and_bundle_sources() {
    let root = temp_dir().join(format!("public-skills-{}-{:?}", id(), Instant::now()));
    let bundle = root.join("public/skills/synthetic-bundle");
    create_dir_all(bundle.join("references")).expect("create bundle fixture");
    write(
      root.join("public/skills/synthetic.md"),
      b"---\nid: skill-synthetic\n---\n\nSynthetic skill body.\n",
    )
    .expect("write standalone fixture");
    write(bundle.join("SKILL.md"), b"---\nname: synthetic-bundle\ndescription: Synthetic bundle for public delivery.\nmetadata:\n  sot: '{\"visibility\":\"public\",\"lifecycle\":\"active\",\"status\":\"active\"}'\n---\n\nRead the synthetic reference.\n")
      .expect("write bundle fixture");
    write(
      bundle.join("references/guide.md"),
      b"---\n- opaque resource\n---\n\nSynthetic sidecar content.\n",
    )
    .expect("write sidecar fixture");
    let catalog = vec![json!({"id":"skill-synthetic", "path":"public/skills/synthetic.md",
      "description":"Synthetic fixture skill.", "source_record":{"id":"skill-synthetic"}})];
    let (listing, captured, prefixes) = public_protocol_result(
      &root,
      &catalog,
      "skill-synthetic-bundle\tskill\tpublic\t\tpublic/skills/synthetic-bundle/SKILL.md",
      "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      "skills/list",
      None,
    )
    .expect("list standalone and bundle");
    assert!(listing.to_string().contains("synthetic/SKILL.md"));
    assert_eq!(captured.len(), 3);
    assert!(prefixes.contains(&"skills/synthetic-bundle/".to_owned()));
    remove_dir_all(root).expect("remove public skill fixture");
  }

  #[test]
  fn inactive_bundle_root_is_captured_for_verification() {
    let root = temp_dir().join(format!("inactive-bundle-{}-{:?}", id(), Instant::now()));
    let bundle = root.join("public/skills/example");
    create_dir_all(&bundle).expect("create bundle fixture");
    let source = b"---\nname: example\ndescription: Example\nmetadata:\n  sot: '{\"visibility\":\"public\",\"lifecycle\":\"active\",\"status\":\"draft\"}'\n---\n\nBody\n";
    write(bundle.join("SKILL.md"), source).expect("write bundle fixture");
    let (_, captured, prefixes) = public_protocol_result(
      &root,
      &[],
      "skill-example\tskill\tpublic\t\tpublic/skills/example/SKILL.md",
      "commit",
      "skills/list",
      None,
    )
    .expect("build inactive bundle result");
    assert_eq!(captured, vec![("skills/example/SKILL.md".to_owned(), source.to_vec())]);
    assert_eq!(prefixes, vec!["skills/".to_owned()]);
    remove_dir_all(root).expect("remove bundle fixture");
  }

  #[test]
  fn bundle_catalog_rejects_paths_and_ids_outside_public_bundles() {
    for record in [
      "skill-example\tskill\tpublic\t\tprivate/skills/example/SKILL.md",
      "skill-other\tskill\tpublic\t\tpublic/skills/example/SKILL.md",
      "skill-example\trule\tpublic\t\tpublic/skills/example/SKILL.md",
      "skill-example\tskill\tpublic\t\tpublic/skills/example/../SKILL.md",
    ] {
      assert!(
        append_bundle_manifest_entries(
          Path::new("/unused"),
          "commit",
          record,
          "public",
          None,
          &mut HashSet::new(),
          &mut Vec::new(),
          true,
          &mut Vec::new()
        )
        .is_err()
      );
    }
  }

  #[test]
  fn owner_bundle_catalog_enforces_aggregate_manifest_limits() {
    let entry = |resource_count: usize, resource_size: u64| ManifestEntry {
      name: "synthetic".into(),
      uri: "owner-skill://commit/private/synthetic/SKILL.md".into(),
      frontmatter: json!({}),
      resources: (0..resource_count)
        .map(|_| ManifestResource {
          uri: "owner-skill://commit/private/synthetic/resource".into(),
          relative_path: PathBuf::from("private/skills/synthetic/resource"),
          digest: "sha256:0000000000000000000000000000000000000000000000000000000000000000".into(),
          size: resource_size,
          mime_type: "application/octet-stream".into(),
          generated: None,
          source_bytes: None,
        })
        .collect(),
    };

    assert!(check_owner_manifest_limits(&[entry(MAX_BUNDLE_FILES + 1, 1)], "private").is_err());
    assert!(check_owner_manifest_limits(&[entry(2, (MAX_BUNDLE_BYTES / 2 + 1) as u64)], "internal").is_err());
  }

  #[test]
  fn bundle_resource_scan_bounds_empty_directories() {
    let root = temp_dir().join(format!("bundle-tree-{}-{:?}", id(), Instant::now()));
    let bundle = root.join("public/skills/example");
    create_dir_all(&bundle).expect("create bundle fixture");
    for index in 0..=MAX_BUNDLE_TREE_ENTRIES {
      create_dir(bundle.join(format!("empty-{index}"))).expect("create empty directory");
    }
    assert!(bundle_resource_paths(&root, Path::new("public/skills/example")).is_err());
    let mut prior_visits = MAX_BUNDLE_TREE_ENTRIES - 1;
    assert!(bundle_resource_paths_with_budget(&root, Path::new("public/skills/example"), &mut prior_visits).is_err());
    remove_dir_all(root).expect("remove bundle fixture");
  }

  #[test]
  fn complete_catalog_supports_exact_selection_over_list_limit() {
    let mut catalog = (0..55)
      .map(|number| {
        json!({
          "id": format!("skill-item-{number}"), "title":"Synthetic", "description":"Synthetic skill",
          "version":"1", "path":format!("public/skills/item-{number}.md"),
          "source_record":{"secrets":["PRIVATE_RECORD_CANARY"]}
        })
      })
      .collect::<Vec<_>>();
    assert!(select_catalog(&catalog, "commit", None).is_err());
    let selected = select_catalog(&catalog, "commit", Some("skill-item-2")).expect("exact selection");
    assert_eq!(selected["structuredContent"]["skills"][0]["id"], "skill-item-2");
    assert!(!selected.to_string().contains("PRIVATE_RECORD_CANARY"));
    assert!(catalog_contains_path(&catalog, "public/skills/item-2.md"));
    catalog.push(catalog[2].clone());
    assert!(!catalog_contains_path(&catalog, "public/skills/item-2.md"));
    assert!(select_catalog(&catalog, "commit", Some("skill-item-2")).is_err());
    assert!(select_catalog(&catalog, "commit", Some("skill-missing")).is_ok());
  }

  #[test]
  fn materializer_accepts_only_bounded_normalized_skill_uris() {
    let commit = "a".repeat(40);
    assert_eq!(
      parse_skill_uri(&format!("skill://{commit}/sample-bundle/SKILL.md"), "sample-bundle"),
      Ok((commit.clone(), "SKILL.md".into()))
    );
    for uri in [
      format!("skill://{commit}/sample-bundle/../private.md"),
      format!("skill://{commit}/sample-bundle/%2e%2e/private.md"),
      format!("skill://{commit}/sample-bundle//reference.md"),
      format!("skill://{commit}/sample-bundle/.hidden"),
      format!("skill://{commit}/sample-bundle/a\\b"),
      format!("skill://{commit}/other-name/SKILL.md"),
      format!("skill://{commit}/sample-bundle/SKILL.md?raw=1"),
    ] {
      assert!(parse_skill_uri(&uri, "sample-bundle").is_err(), "rejected {uri}");
    }
  }

  #[test]
  fn materializer_accepts_only_public_active_metadata() {
    let entry = json!({
      "frontmatter":{"metadata":{"sot":"{\"id\":\"skill-sample-bundle\",\"visibility\":\"public\",\"lifecycle\":\"active\",\"status\":\"active\"}"}}
    });
    assert!(validate_public_active_metadata(&entry, "sample-bundle").is_ok());
    for field in ["visibility", "lifecycle", "status"] {
      let mut invalid = entry.clone();
      let mut record: Value = serde_json::from_str(
        invalid
          .pointer("/frontmatter/metadata/sot")
          .and_then(Value::as_str)
          .expect("metadata exists"),
      )
      .expect("metadata JSON");
      record[field] = Value::String("private".into());
      invalid["frontmatter"]["metadata"]["sot"] = Value::String(record.to_string());
      assert!(validate_public_active_metadata(&invalid, "sample-bundle").is_err());
    }
  }

  #[test]
  fn owner_materializer_uris_bind_visibility_and_decode_safe_paths() {
    let commit = "a".repeat(40);
    let uri = format!("owner-skill://{commit}/private/example-bundle/.notes/quick%20start.md");
    assert_eq!(
      parse_owner_skill_uri(&uri, "example-bundle", "private").expect("safe encoded owner path"),
      (commit.clone(), ".notes/quick start.md".to_owned())
    );
    assert!(parse_owner_skill_uri(&uri, "example-bundle", "internal").is_err());
    assert!(parse_owner_skill_uri(&uri.replace("%20", "%2F"), "example-bundle", "private").is_err());
    assert!(parse_owner_skill_uri(&uri.replace("%20", "%2e0"), "example-bundle", "private").is_err());
    assert!(parse_owner_skill_uri(&format!("{uri}?query"), "example-bundle", "private").is_err());
    assert!(parse_owner_skill_uri(&format!("{uri}#fragment"), "example-bundle", "private").is_err());
    let selection = json!({"structuredContent":{"snapshot_commit":commit}});
    assert!(validate_owner_selection_commit(&selection, &"a".repeat(40)).is_ok());
    assert!(validate_owner_selection_commit(&selection, &"b".repeat(40)).is_err());
    assert!(
      parse_owner_skill_uri(
        &uri.replace("quick%20start.md", "%2E%2E%2Fsecret"),
        "example-bundle",
        "private"
      )
      .is_err()
    );
  }

  #[test]
  fn owner_materializer_requires_matching_active_visibility_metadata() {
    let make_entry = |visibility: &str, lifecycle: &str| {
      let sot = json!({
        "id":"skill-example-bundle","visibility":visibility,"lifecycle":lifecycle,"status":"active"
      });
      json!({"frontmatter":{"metadata":{"sot":serde_json::to_string(&sot).expect("encode metadata")}}})
    };
    assert!(validate_owner_active_metadata(&make_entry("private", "active"), "example-bundle", "private").is_ok());
    assert!(validate_owner_active_metadata(&make_entry("internal", "active"), "example-bundle", "private").is_err());
    assert!(validate_owner_active_metadata(&make_entry("private", "draft"), "example-bundle", "private").is_err());
  }

  fn owner_materializer_fixture_launcher(base: &Path, visibility: &str, fault: Option<&str>) -> PathBuf {
    let name = "example-bundle";
    let commit = "a".repeat(40);
    let other_commit = "b".repeat(40);
    let root_uri = owner_skill_uri(&commit, visibility, name, "SKILL.md");
    let sidecar_uri = match fault {
      Some("resource-commit") => owner_skill_uri(&other_commit, visibility, name, "references/guide.md"),
      Some("resource-visibility") => owner_skill_uri(
        &commit,
        if visibility == "private" { "internal" } else { "private" },
        name,
        "references/guide.md",
      ),
      _ => owner_skill_uri(&commit, visibility, name, "references/guide.md"),
    };
    let metadata = json!({
      "id":format!("skill-{name}"),"type":"skill","title":"Synthetic fixture","created":"2026-12-10",
      "modified":"2026-12-10","author":"manual","source_tool":"manual","visibility":visibility,
      "lifecycle":"active","tags":[],"version":1,"status":"active","tools":[],"agents":[],"secrets":[]
    });
    let encoded_metadata = serde_json::to_string(&metadata).expect("encode fixture metadata");
    let root_bytes = format!(
      "---\nname: {name}\ndescription: Synthetic owner materializer fixture.\nmetadata:\n  sot: '{encoded_metadata}'\n---\n\nSynthetic root.\n"
    )
    .into_bytes();
    let sidecar_bytes = b"Synthetic owner sidecar.\n".to_vec();
    let mut root_digest = digest(&root_bytes);
    let mut sidecar_digest = digest(&sidecar_bytes);
    let sidecar_size = if fault == Some("sidecar-size") {
      sidecar_bytes.len() + 1
    } else {
      sidecar_bytes.len()
    };
    if fault == Some("root-digest") {
      root_digest = digest(b"wrong root bytes");
    }
    if fault == Some("sidecar-digest") {
      sidecar_digest = digest(b"wrong sidecar bytes");
    }
    let entry = json!({
      "uri":root_uri,
      "frontmatter":{"name":name,"description":"Synthetic owner materializer fixture.","metadata":{"sot":encoded_metadata}},
      "resources":[
        {"uri":root_uri,"digest":root_digest,"size":root_bytes.len()},
        {"uri":sidecar_uri,"digest":sidecar_digest,"size":sidecar_size}
      ]
    });
    let selected_commit = if fault == Some("selection-commit") {
      &other_commit
    } else {
      &commit
    };
    let selection = json!({
      "content":[{"type":"text","text":format!("1 matching active {visibility} skill bundle\nsnapshot_commit: {selected_commit}")}],
      "structuredContent":{"skills":[entry],"snapshot_commit":selected_commit}
    });
    let response_uri = if fault == Some("response-uri") {
      owner_skill_uri(&commit, visibility, name, "references/other.md")
    } else {
      sidecar_uri.clone()
    };
    let resources = json!({
      root_uri.clone():{"uri":root_uri,"text":String::from_utf8(root_bytes).expect("root is UTF-8")},
      sidecar_uri:{"uri":response_uri,"text":String::from_utf8(sidecar_bytes).expect("sidecar is UTF-8")}
    });
    let fixture = json!({"selection":selection,"resources":resources});
    let script = owner_materializer_broker_script(&fixture);
    let broker_script = base.join("synthetic-owner-broker.py");
    write(&broker_script, script).expect("write synthetic owner broker");
    let launcher = base.join("synthetic-owner-broker");
    write(
      &launcher,
      format!("#!/bin/sh\nexec python3 -I -B '{}'\n", broker_script.display()),
    )
    .expect("write synthetic owner broker launcher");
    set_permissions(&launcher, Permissions::from_mode(0o700)).expect("make synthetic owner broker executable");
    launcher
  }

  fn owner_materializer_broker_script(fixture: &Value) -> String {
    let encoded_fixture = serde_json::to_string(fixture).expect("encode fake broker fixture");
    let encoded_fixture_literal = serde_json::to_string(&encoded_fixture).expect("quote fake broker fixture");
    r#"#!/usr/bin/env python3
import json, sys
fixture = json.loads(__FIXTURE__)
for line in sys.stdin:
    try:
        request = json.loads(line)
    except Exception:
        continue
    if "id" not in request:
        continue
    method = request.get("method")
    params = request.get("params", {})
    if method == "initialize":
        result = {"protocolVersion":"2024-11-05","capabilities":{"tools":{"listChanged":False},"resources":{"listChanged":False}},"serverInfo":{"name":"synthetic-owner-fixture","version":"1"}}
    elif method == "tools/list":
        result = {"tools":[{"name":"bm_search"},{"name":"bm_read"}]}
    elif method == "tools/call" and params.get("name") == "owner_skill_bundles_select":
        result = fixture["selection"]
    elif method == "resources/read":
        result = {"contents":[fixture["resources"][params.get("uri")]]} if params.get("uri") in fixture["resources"] else None
    else:
        result = None
    response = {"jsonrpc":"2.0","id":request["id"]}
    if result is None:
        response["error"] = {"code":-32601,"message":"unsupported synthetic request"}
    else:
        response["result"] = result
    print(json.dumps(response, separators=(",", ":")), flush=True)
"#
    .replace("__FIXTURE__", &encoded_fixture_literal)
  }

  #[test]
  fn owner_materializer_rejects_snapshot_and_resource_mismatches_before_publication() {
    for fault in [
      "selection-commit",
      "resource-commit",
      "resource-visibility",
      "root-digest",
      "sidecar-digest",
      "sidecar-size",
      "response-uri",
    ] {
      let base = temp_dir().join(format!("owner-materializer-{fault}-{}", id()));
      let parent = base.join("output");
      create_dir_all(&parent).expect("create controlled destination parent");
      let launcher = owner_materializer_fixture_launcher(&base, "private", Some(fault));
      let destination = parent.join("example-bundle");
      let result = materialize_owner_skill_bundle(&launcher, "private", "example-bundle", &destination);
      assert!(result.is_err(), "fault {fault} must reject materialization");
      assert!(!destination.exists(), "fault {fault} must not publish a destination");
      assert_eq!(
        read_dir(&parent).expect("read failed publication parent").count(),
        0,
        "fault {fault} must leave no staged bundle"
      );
      remove_dir_all(base).expect("remove synthetic fixture");
    }
  }

  #[test]
  fn owner_materializer_accepts_internal_visibility_through_the_broker_protocol() {
    let base = temp_dir().join(format!("owner-materializer-internal-{}", id()));
    let parent = base.join("output");
    create_dir_all(&parent).expect("create controlled destination parent");
    set_permissions(&parent, Permissions::from_mode(0o700)).expect("secure controlled destination parent");
    let launcher = owner_materializer_fixture_launcher(&base, "internal", None);
    let destination = parent.join("example-bundle");
    let materialized = materialize_owner_skill_bundle(&launcher, "internal", "example-bundle", &destination)
      .expect("explicit internal visibility materializes");
    assert_eq!(materialized, destination);
    assert_eq!(
      read(destination.join("references/guide.md")).expect("read materialized internal sidecar"),
      b"Synthetic owner sidecar.\n"
    );
    remove_dir_all(base).expect("remove synthetic fixture");
  }

  #[test]
  fn materializer_requires_root_frontmatter_to_match_the_manifest() {
    let root = b"---\nname: sample-bundle\ndescription: Synthetic bundle.\nmetadata:\n  sot: '{\"id\":\"skill-sample-bundle\",\"visibility\":\"public\",\"lifecycle\":\"active\",\"status\":\"active\"}'\n---\nBody.\n";
    let frontmatter = bundle_frontmatter(root).expect("parse synthetic root frontmatter");
    let entry = json!({"frontmatter":frontmatter});
    let resources = vec![("SKILL.md".to_owned(), root.to_vec())];
    assert!(validate_root_frontmatter(&resources, &entry).is_ok());

    let inconsistent_roots = [
      &b"---\nname: attacker-skill\ndescription: Synthetic bundle.\nmetadata:\n  sot: '{\"id\":\"skill-sample-bundle\",\"visibility\":\"public\",\"lifecycle\":\"active\",\"status\":\"active\"}'\n---\nBody.\n"[..],
      &b"---\nname: sample-bundle\ndescription: Altered description.\nmetadata:\n  sot: '{\"id\":\"skill-sample-bundle\",\"visibility\":\"public\",\"lifecycle\":\"active\",\"status\":\"active\"}'\n---\nBody.\n"[..],
      &b"---\nname: sample-bundle\ndescription: Synthetic bundle.\nmetadata:\n  sot: '{\"id\":\"skill-sample-bundle\",\"visibility\":\"private\",\"lifecycle\":\"active\",\"status\":\"active\"}'\n---\nBody.\n"[..],
    ];
    for root in inconsistent_roots {
      let resources = vec![("SKILL.md".to_owned(), root.to_vec())];
      assert!(
        validate_root_frontmatter(&resources, &entry).is_err(),
        "a root with inconsistent parsed frontmatter must fail"
      );
    }
  }

  #[test]
  fn bundle_frontmatter_rejects_unclosed_and_duplicate_fields() {
    let valid_metadata = "metadata:\n  sot: '{\"id\":\"skill-sample-bundle\"}'\n";
    let invalid_frontmatter = [
      format!("---\nname: sample-bundle\n{valid_metadata}"),
      format!("---\nname: sample-bundle\nname: attacker-skill\n{valid_metadata}---\n"),
      "---\nname: sample-bundle\nmetadata:\n  sot: '{\"id\":\"first\"}'\n  sot: '{\"id\":\"second\"}'\n---\n".into(),
      format!("---\nname: sample-bundle\n{valid_metadata}metadata:\n  sot: '{{}}'\n---\n"),
    ];

    for frontmatter in invalid_frontmatter {
      assert!(
        bundle_frontmatter(frontmatter.as_bytes()).is_err(),
        "invalid frontmatter is rejected"
      );
    }
  }

  #[test]
  fn materializer_rejects_oversized_manifest_responses() {
    let oversized = json!({"padding":"x".repeat(MAX_MATERIALIZER_MANIFEST_BYTES + 1)});
    assert!(validate_materializer_manifest_size(&oversized).is_err());
  }

  #[test]
  fn materializer_overall_deadline_stops_sequential_mcp_requests_and_kills_launcher() {
    let base = temp_dir().join(format!(
      "skill-deadline-{}-{}",
      id(),
      SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after UNIX epoch")
        .as_nanos()
    ));
    create_dir_all(&base).expect("create slow launcher fixture");
    let launcher = base.join("slow-launcher.py");
    let pid_path = base.join("launcher.pid");
    let calls_path = base.join("calls.log");
    let script = r#"#!/usr/bin/env python3
import hashlib, json, os, sys, time
pid_path = __PID_PATH__
calls_path = __CALLS_PATH__
with open(pid_path, "w", encoding="utf-8") as output:
    output.write(str(os.getpid()))
name = "sample-bundle"
commit = "c" * 40
sot = {"id":"skill-sample-bundle","type":"skill","title":"Slow fixture","created":"2026-12-03","modified":"2026-12-03","author":"manual","source_tool":"manual","visibility":"public","lifecycle":"active","tags":[],"version":1,"status":"active","tools":[],"agents":[],"secrets":[]}
meta_text = json.dumps(sot, separators=(",", ":"))
root = ("---\nname: sample-bundle\ndescription: Slow synthetic fixture.\nmetadata:\n  sot: '" + meta_text + "'\n---\nRead the reference.\n").encode()
root_uri = f"skill://{commit}/{name}/SKILL.md"
resource_bytes = {root_uri:root}
for index in range(20):
    uri = f"skill://{commit}/{name}/references/guide-{index}.md"
    resource_bytes[uri] = f"Synthetic reference {index}.\n".encode()
manifest_resources = [{"uri":uri,"digest":"sha256:"+hashlib.sha256(data).hexdigest(),"size":len(data)} for uri, data in resource_bytes.items()]
entry = {"uri":root_uri,"frontmatter":{"name":name,"description":"Slow synthetic fixture.","metadata":{"sot":meta_text}},"resources":manifest_resources}
for line in sys.stdin:
    try:
        request = json.loads(line)
    except Exception:
        continue
    if "id" not in request:
        continue
    method = request.get("method")
    params = request.get("params", {})
    with open(calls_path, "a", encoding="utf-8") as output:
        output.write(method + "\n")
    time.sleep(0.05)
    if method == "initialize":
        result = {"protocolVersion":"2024-11-05","capabilities":{"tools":{"listChanged":False},"resources":{"listChanged":False}},"serverInfo":{"name":"slow-fixture","version":"1"}}
    elif method == "tools/list":
        result = {"tools":[{"name":"bm_search"},{"name":"bm_read"}]}
    elif method == "skills/list":
        result = {"resultType":"complete","skills":[entry]}
    elif method == "skills/get":
        result = {"skill":entry} if params.get("uri") == root_uri else None
    elif method == "resources/read":
        resource_uri = params.get("uri")
        result = {"contents":[{"uri":resource_uri,"text":resource_bytes[resource_uri].decode()}]} if resource_uri in resource_bytes else None
    else:
        result = None
    response = {"jsonrpc":"2.0","id":request["id"]}
    if result is None:
        response["error"] = {"code":-32601,"message":"unsupported synthetic request"}
    else:
        response["result"] = result
    print(json.dumps(response, separators=(",", ":")), flush=True)
"#
    .replace(
      "__PID_PATH__",
      &serde_json::to_string(pid_path.to_str().expect("fixture path is UTF-8")).expect("encode pid path"),
    )
    .replace(
      "__CALLS_PATH__",
      &serde_json::to_string(calls_path.to_str().expect("fixture path is UTF-8")).expect("encode call log path"),
    );
    write(&launcher, script).expect("write slow launcher");
    set_permissions(&launcher, Permissions::from_mode(0o700)).expect("make slow launcher executable");

    let started = Instant::now();
    let result = fetch_public_skill_resources(&launcher, "sample-bundle", Instant::now() + Duration::from_millis(700));
    let elapsed = started.elapsed();
    let pid = read_to_string(&pid_path).expect("slow launcher wrote its process ID");
    let call_count = read_to_string(&calls_path)
      .expect("slow launcher recorded requests")
      .lines()
      .count();
    let process_remains = Path::new(&format!("/proc/{pid}")).exists();
    remove_dir_all(&base).expect("remove slow launcher fixture");

    assert!(
      result.is_err_and(|error| error.contains("overall deadline")),
      "slow sequential MCP requests must hit the overall deadline"
    );
    assert!(elapsed < Duration::from_secs(2), "deadline returned after {elapsed:?}");
    assert!(
      call_count >= 5,
      "deadline test should cover sequential MCP requests: {call_count}"
    );
    assert!(
      !process_remains,
      "slow MCP launcher must be terminated and reaped after timeout"
    );
  }

  #[test]
  fn materialization_cleanup_uses_the_open_parent_after_path_replacement() {
    let base = temp_dir().join(format!("skill-cleanup-{}", std::process::id()));
    let parent_path = base.join("output");
    let moved_parent_path = base.join("moved-output");
    create_dir_all(parent_path.join(".skill-stage").join("nested")).expect("create original stage");
    write(parent_path.join(".skill-stage/nested/resource.md"), b"staged").expect("write staged resource");
    let parent = File::open(&parent_path).expect("open original stage parent");
    let guard = SkillMaterializationStage {
      parent,
      stage_name: ".skill-stage".into(),
      committed: false,
    };

    rename(&parent_path, &moved_parent_path).expect("move original stage parent");
    create_dir_all(parent_path.join(".skill-stage")).expect("create replacement parent and stage");
    write(parent_path.join(".skill-stage/keep.txt"), b"replacement").expect("write replacement sentinel");

    drop(guard);

    assert!(
      !moved_parent_path.join(".skill-stage").exists(),
      "original stage is cleaned through its parent handle"
    );
    assert_eq!(
      read(parent_path.join(".skill-stage/keep.txt")).expect("replacement sentinel remains"),
      b"replacement"
    );
    remove_dir_all(base).expect("remove cleanup fixture");
  }

  fn fail_materialization_cleanup(_parent: &File, _name: &str) -> StdResult<(), String> {
    Err("could not remove the skill staging directory".into())
  }

  #[test]
  fn materialization_reports_cleanup_failure_without_replacing_primary_error_or_leaving_staged_data() {
    let base = temp_dir().join(format!("skill-cleanup-failure-{}", id()));
    let parent_path = base.join("output");
    create_dir_all(&parent_path).expect("create controlled output parent");
    let parent = File::open(&parent_path).expect("open controlled output parent");
    let private_bytes = b"SYNTHETIC-PRIVATE-SKILL-CANARY";
    let error = publish_materialized_resources_with_cleanup(
      &parent,
      "example-bundle",
      vec![
        ("references/guide.md".into(), private_bytes.to_vec()),
        ("references/other.md".into(), b"second resource".to_vec()),
      ],
      Instant::now() + Duration::from_secs(60),
      fail_materialization_cleanup,
    )
    .expect_err("duplicate resource directory creation must fail publication");

    assert!(error.contains("could not create a skill resource directory"));
    assert!(error.contains("staging rollback failed: could not remove the skill staging directory"));
    assert!(!error.contains("SYNTHETIC-PRIVATE-SKILL-CANARY"));
    assert_eq!(read_dir(&parent_path).expect("read output parent").count(), 0);
    remove_dir_all(base).expect("remove rollback fixture");
  }

  #[test]
  fn snapshot_root_symlink_replacement_is_rejected() {
    let base = temp_dir().join(format!("skill-root-{}", std::process::id()));
    let vault = base.join("library");
    let outside = base.join("outside");
    let resource = Path::new("public/skills/sample/SKILL.md");
    create_dir_all(vault.join(resource).parent().expect("resource parent")).expect("create snapshot fixture");
    create_dir_all(&outside).expect("create outside fixture");
    write(vault.join(resource), b"synthetic").expect("write snapshot resource");
    assert_eq!(
      read_snapshot_file(&vault, resource, 64).expect("read pinned file"),
      b"synthetic"
    );

    rename(&vault, base.join("original-library")).expect("move snapshot directory");
    std::os::unix::fs::symlink(&outside, &vault).expect("replace source root with symlink");
    assert!(read_snapshot_file(&vault, resource, 64).is_err());
    remove_dir_all(base).expect("remove symlink fixture");
  }

  #[test]
  fn bounded_validator_process_is_terminated_on_timeout() {
    let mut command = Command::new("python3");
    command.arg("-I").arg("-B").arg("-c").arg("import time; time.sleep(2)");
    let result = run_bounded_stdout(&mut command, 128, 1, "synthetic validator");
    assert!(result.unwrap_err().contains("time limit"));
  }
}
