//! Frontmatter contract for projection selection.
//!
//! The parser walks the YAML event stream and keeps only what selection and
//! the publication gate need: the visibility flag and the identity fields.
//! It fails closed on constructs the vault contract does not use — anchors,
//! aliases, tags, merge keys, duplicate or non-scalar identity fields, and
//! documents that are not a single mapping — mirroring the strict stance of
//! the public mirror content contract (comments and directives included).

use {
  crate::__internal::prelude::*,
  api::Visibility,
};

/// Maximum frontmatter size accepted from an entry (256 KiB).
pub const MAX_FRONTMATTER_BYTES: usize = 256 * 1024;
const MAX_YAML_NODES: usize = 10_000;
const MAX_YAML_DEPTH: usize = 32;

/// The identity fields a projection gate checks on public entries.
#[derive(Debug)]
pub struct Entry {
  /// The visibility flag; absent parses as [`Visibility::Private`].
  pub visibility: Visibility,
  /// The entry id, when present and scalar.
  pub id: Option<String>,
  /// The entry type, when present and scalar.
  pub entry_type: Option<String>,
  /// True when visibility and identity came from the bundle `metadata.sot`
  /// record instead of top-level fields.
  pub from_bundle_record: bool,
}

/// Frontmatter contract failures.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// The document does not open with a frontmatter fence.
  #[error("frontmatter: file must begin with --- on the first line")]
  #[diagnostic(
    code(content::frontmatter::missing_fence),
    help("Start the file with a frontmatter fence.")
  )]
  MissingOpeningFence,
  /// The opening fence has no closing fence.
  #[error("frontmatter: closing fence is missing")]
  #[diagnostic(
    code(content::frontmatter::missing_closing_fence),
    help("Close the frontmatter fence.")
  )]
  MissingClosingFence,
  /// The frontmatter exceeds the byte limit.
  #[error("frontmatter: frontmatter exceeds {MAX_FRONTMATTER_BYTES} bytes")]
  #[diagnostic(
    code(content::frontmatter::byte_limit),
    help("Reduce the frontmatter below the byte limit.")
  )]
  ByteLimit,
  /// The frontmatter contains comments, directives, or other rejected
  /// constructs.
  #[error("frontmatter: {0}")]
  #[diagnostic(
    code(content::frontmatter::unsupported_construct),
    help("Remove the unsupported YAML construct.")
  )]
  UnsupportedConstruct(&'static str),
  /// The YAML stream could not be parsed.
  #[error("frontmatter: {0}")]
  #[diagnostic(code(content::frontmatter::invalid_yaml), help("Fix the YAML syntax and retry."))]
  InvalidYaml(#[source] saphyr_parser::ScanError),
  /// The document is not a single mapping.
  #[error("frontmatter: frontmatter must be a single YAML mapping")]
  #[diagnostic(
    code(content::frontmatter::not_mapping),
    help("Format frontmatter as key: value pairs.")
  )]
  NotMapping,
  /// The mapping contains more nodes than the limit.
  #[error("frontmatter: frontmatter exceeds {MAX_YAML_NODES} YAML nodes")]
  #[diagnostic(code(content::frontmatter::node_limit), help("Reduce the frontmatter complexity."))]
  NodeLimit,
  /// The mapping nests deeper than the limit.
  #[error("frontmatter: frontmatter exceeds {MAX_YAML_DEPTH} levels of nesting")]
  #[diagnostic(code(content::frontmatter::depth_limit), help("Flatten the frontmatter structure."))]
  DepthLimit,
  /// A tracked field appears twice.
  #[error("frontmatter: duplicate `{0}` field")]
  #[diagnostic(
    code(content::frontmatter::duplicate_field),
    help("Keep exactly one occurrence of the field.")
  )]
  DuplicateField(String),
  /// A tracked field holds a collection instead of a string.
  #[error("frontmatter: `{0}` must be a string value")]
  #[diagnostic(
    code(content::frontmatter::field_not_scalar),
    help("Give the field a plain string value.")
  )]
  FieldNotScalar(String),
  /// A key has no value before the mapping ends.
  #[error("frontmatter: `{0}` has no value")]
  #[diagnostic(code(content::frontmatter::missing_value), help("Give the field a value."))]
  MissingValue(String),
  /// The visibility value is not one of the three levels.
  #[error("visibility: must be private, internal, or public, not `{0}`")]
  #[diagnostic(
    code(content::frontmatter::unknown_visibility),
    help("Use private, internal, or public.")
  )]
  UnknownVisibility(String),
  /// The bundle `metadata.sot` value is missing, not a string, or not JSON.
  #[error("metadata.sot must be a single-quoted YAML string containing a JSON object")]
  #[diagnostic(
    code(content::frontmatter::invalid_sot),
    help("Write the sot value as a single-quoted YAML string holding the JSON record.")
  )]
  InvalidSot,
  /// The bundle `metadata.sot` record lacks string id, type, or visibility.
  #[error("metadata.sot record must declare string id, type, and visibility fields")]
  #[diagnostic(
    code(content::frontmatter::sot_record),
    help("Add string id, type, and visibility fields to the JSON record.")
  )]
  SotRecord,
}

/// Parse one entry's frontmatter.
///
/// # Errors
///
/// Returns an [`Error`] when the document has no valid single-mapping
/// frontmatter, uses a rejected YAML construct, or carries an unknown
/// `visibility` value.
pub fn parse(source: &str) -> Result<Entry, Error> {
  let frontmatter = split_frontmatter(source)?;
  if frontmatter.len() > MAX_FRONTMATTER_BYTES {
    return Err(Error::ByteLimit);
  }
  for line in frontmatter.lines() {
    let trimmed = line.trim_end_matches(['\r', ' ', '\t']);
    if trimmed == "..." || trimmed.starts_with('%') {
      return Err(Error::UnsupportedConstruct(
        "document markers and directives are unsupported",
      ));
    }
  }
  if frontmatter.contains('#') {
    return Err(Error::UnsupportedConstruct("comments are unsupported"));
  }
  walk(frontmatter)
}

fn split_frontmatter(source: &str) -> Result<&str, Error> {
  let mut lines = source.split_inclusive('\n');
  let opening = lines.next().ok_or(Error::MissingOpeningFence)?;
  if opening.trim_end_matches(['\n', '\r']) != "---" {
    return Err(Error::MissingOpeningFence);
  }
  let mut offset = opening.len();
  while offset < source.len() {
    let line_end = source[offset..]
      .find('\n')
      .map_or(source.len(), |relative| offset + relative);
    if source[offset..line_end].trim_end_matches('\r') == "---" {
      return Ok(&source[opening.len()..offset]);
    }
    if line_end == source.len() {
      break;
    }
    offset = line_end + 1;
  }
  Err(Error::MissingClosingFence)
}

// One stateful saphyr event loop; splitting it would obscure the walk.
#[allow(clippy::too_many_lines)]
fn walk(source: &str) -> Result<Entry, Error> {
  use saphyr_parser::{
    Event,
    Parser,
  };

  let mut entry = Entry {
    visibility: Visibility::default(),
    id: None,
    entry_type: None,
    from_bundle_record: false,
  };
  let mut seen: HashSet<String> = HashSet::new();
  let mut pending: Option<String> = None;
  let mut depth = 0usize;
  let mut nodes = 0usize;
  let mut documents = 0usize;
  let mut visibility_seen = false;
  let mut name_seen = false;
  let mut description_seen = false;
  let mut metadata_count = 0usize;
  let mut in_metadata = false;
  let mut sot_pending = false;
  let mut sot_text: Option<String> = None;
  let mut root_closed = false;

  for event in Parser::new_from_str(source) {
    let (event, _span) = event.map_err(Error::InvalidYaml)?;
    match event {
      Event::StreamStart | Event::StreamEnd | Event::Nothing => {}
      Event::DocumentStart(explicit) => {
        documents += 1;
        if explicit || documents > 1 || root_closed {
          return Err(Error::UnsupportedConstruct(
            "multiple or explicit YAML documents are unsupported",
          ));
        }
      }
      Event::DocumentEnd => {
        if !root_closed {
          return Err(Error::NotMapping);
        }
      }
      Event::Alias(_) => return Err(Error::UnsupportedConstruct("aliases are unsupported")),
      Event::Scalar(text, _style, anchor, tag) => {
        nodes = count(nodes)?;
        if anchor != 0 || tag.is_some() {
          return Err(Error::UnsupportedConstruct("anchors and tags are unsupported"));
        }
        scalar(
          &mut entry,
          &mut seen,
          &mut pending,
          &mut WalkerCapture {
            visibility: &mut visibility_seen,
            name: &mut name_seen,
            description: &mut description_seen,
            metadata_count: &mut metadata_count,
            in_metadata: &mut in_metadata,
            sot_pending: &mut sot_pending,
            sot_text: &mut sot_text,
          },
          depth,
          text.into_owned(),
        )?;
      }
      Event::SequenceStart(anchor, tag) => {
        nodes = count(nodes)?;
        if anchor != 0 || tag.is_some() {
          return Err(Error::UnsupportedConstruct("anchors and tags are unsupported"));
        }
        if depth == 0 {
          return Err(Error::NotMapping);
        }
        collection_value(&mut pending)?;
        if sot_pending {
          return Err(Error::InvalidSot);
        }
        depth += 1;
        if depth > MAX_YAML_DEPTH {
          return Err(Error::DepthLimit);
        }
      }
      Event::MappingStart(anchor, tag) => {
        nodes = count(nodes)?;
        if anchor != 0 || tag.is_some() {
          return Err(Error::UnsupportedConstruct("anchors and tags are unsupported"));
        }
        if depth > 0 {
          let metadata_map = depth == 1 && pending.as_deref() == Some("metadata");
          collection_value(&mut pending)?;
          if sot_pending {
            return Err(Error::InvalidSot);
          }
          if metadata_map {
            in_metadata = true;
          }
        }
        depth += 1;
        if depth > MAX_YAML_DEPTH {
          return Err(Error::DepthLimit);
        }
      }
      Event::SequenceEnd | Event::MappingEnd => {
        if depth == 0 {
          return Err(Error::NotMapping);
        }
        depth -= 1;
        if depth == 2 {
          sot_pending = false;
        }
        if depth == 1 {
          in_metadata = false;
          if pending.is_some() {
            return Err(Error::MissingValue(pending.take().unwrap_or_default()));
          }
        }
        if depth == 0 {
          if pending.is_some() {
            return Err(Error::MissingValue(pending.take().unwrap_or_default()));
          }
          root_closed = true;
        }
      }
    }
  }
  if !root_closed {
    return Err(Error::NotMapping);
  }
  resolve_bundle_record(
    &mut entry,
    visibility_seen,
    name_seen,
    description_seen,
    metadata_count,
    sot_text,
  )?;
  Ok(entry)
}

/// A bundle's `SKILL.md` carries its vault fields inside the `metadata.sot`
/// JSON record instead of top-level frontmatter (schema.md: the Agent Skills
/// subset forbids top-level `visibility`, and the sot record's required
/// entry fields carry it). When — and only when — the file is shaped like an
/// Agent Skills document (`name` and `description` present) with no
/// top-level `visibility`, the record's `id`, `type`, and `visibility`
/// become the entry's flag. A top-level `visibility` always wins and the
/// record is then ignored entirely, preserving the historical note
/// semantics; a sot value without the Agent Skills shape keeps the
/// historical tolerance and stays private.
fn resolve_bundle_record(
  entry: &mut Entry,
  visibility_seen: bool,
  name_seen: bool,
  description_seen: bool,
  metadata_count: usize,
  sot_text: Option<String>,
) -> Result<(), Error> {
  if visibility_seen || !name_seen || !description_seen {
    return Ok(());
  }
  let Some(raw) = sot_text else {
    return Ok(());
  };
  if metadata_count > 1 {
    return Err(Error::DuplicateField("metadata".to_owned()));
  }
  let record = crate::bundles::json::parse(&raw).map_err(|_| Error::InvalidSot)?;
  let (Some(id), Some(entry_type), Some(visibility_raw)) = (
    record.get("id").and_then(|value| value.as_str()),
    record.get("type").and_then(|value| value.as_str()),
    record.get("visibility").and_then(|value| value.as_str()),
  ) else {
    return Err(Error::SotRecord);
  };
  entry.visibility =
    Visibility::try_parse(visibility_raw).map_err(|_| Error::UnknownVisibility(visibility_raw.to_owned()))?;
  entry.id = Some(id.to_owned());
  entry.entry_type = Some(entry_type.to_owned());
  entry.from_bundle_record = true;
  Ok(())
}

/// State the walker collects for the bundle `metadata.sot` route.
struct WalkerCapture<'a> {
  visibility: &'a mut bool,
  name: &'a mut bool,
  description: &'a mut bool,
  metadata_count: &'a mut usize,
  in_metadata: &'a mut bool,
  sot_pending: &'a mut bool,
  sot_text: &'a mut Option<String>,
}

fn scalar(
  entry: &mut Entry,
  seen: &mut HashSet<String>,
  pending: &mut Option<String>,
  capture: &mut WalkerCapture<'_>,
  depth: usize,
  text: String,
) -> Result<(), Error> {
  if depth == 0 {
    return Err(Error::NotMapping);
  }
  if depth == 2 && *capture.in_metadata {
    // Only the `sot` scalar is meaningful inside the metadata mapping;
    // everything else at this depth keeps the historical tolerance.
    if *capture.sot_pending {
      *capture.sot_text = Some(text);
      *capture.sot_pending = false;
    } else if text == "sot" {
      *capture.sot_pending = true;
    }
    return Ok(());
  }
  if depth > 1 {
    return Ok(());
  }
  if text == "<<" {
    return Err(Error::UnsupportedConstruct("merge keys are unsupported"));
  }
  match pending.take() {
    None => {
      if matches!(text.as_str(), "visibility" | "id" | "type") && !seen.insert(text.clone()) {
        return Err(Error::DuplicateField(text));
      }
      match text.as_str() {
        "name" => *capture.name = true,
        "description" => *capture.description = true,
        "metadata" => *capture.metadata_count += 1,
        _ => {}
      }
      *pending = Some(text);
    }
    Some(key) => {
      if key == "visibility" {
        *capture.visibility = true;
      }
      record(entry, &key, &text)?;
    }
  }
  Ok(())
}

fn collection_value(pending: &mut Option<String>) -> Result<(), Error> {
  match pending.take() {
    Some(key) if matches!(key.as_str(), "visibility" | "id" | "type") => Err(Error::FieldNotScalar(key)),
    _ => Ok(()),
  }
}

fn record(entry: &mut Entry, key: &str, value: &str) -> Result<(), Error> {
  match key {
    "visibility" => {
      entry.visibility = Visibility::try_parse(value).map_err(|_| Error::UnknownVisibility(value.to_owned()))?;
    }
    "id" => entry.id = Some(value.to_owned()),
    "type" => entry.entry_type = Some(value.to_owned()),
    _ => {}
  }
  Ok(())
}

const fn count(nodes: usize) -> Result<usize, Error> {
  let next = nodes + 1;
  if next > MAX_YAML_NODES {
    return Err(Error::NodeLimit);
  }
  Ok(next)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn parses_visibility_identity_and_defaults() {
    let entry = parse("---\nid: fact-a\ntype: fact\nvisibility: public\n---\nbody\n").unwrap();
    assert_eq!(entry.visibility, Visibility::Public);
    assert_eq!(entry.id.as_deref(), Some("fact-a"));
    assert_eq!(entry.entry_type.as_deref(), Some("fact"));
    let entry = parse("---\nid: fact-a\ntype: fact\n---\n").unwrap();
    assert_eq!(entry.visibility, Visibility::Private);
  }

  #[test]
  fn quoted_visibility_parses() {
    let entry = parse("---\nvisibility: \"public\"\n---\n").unwrap();
    assert_eq!(entry.visibility, Visibility::Public);
  }

  #[test]
  fn unknown_visibility_is_an_error() {
    let error = parse("---\nvisibility: banana\n---\n").unwrap_err();
    assert!(error.to_string().contains("must be private, internal, or public"));
  }

  #[test]
  fn missing_and_unterminated_fences_fail() {
    assert!(matches!(parse("bare text\n"), Err(Error::MissingOpeningFence)));
    assert!(matches!(parse("---\nid: a\n"), Err(Error::MissingClosingFence)));
  }

  #[test]
  fn non_mapping_and_constructs_fail() {
    assert!(matches!(parse("---\n- one\n- two\n---\n"), Err(Error::NotMapping)));
    assert!(matches!(
      parse("---\nbase: &anchor\n---\n"),
      Err(Error::UnsupportedConstruct(_))
    ));
    assert!(matches!(
      parse("---\n# comment\n---\n"),
      Err(Error::UnsupportedConstruct(_))
    ));
    assert!(matches!(
      parse("---\nvisibility: public\nvisibility: private\n---\n"),
      Err(Error::DuplicateField(_))
    ));
  }

  #[test]
  fn collection_valued_visibility_fails() {
    assert!(matches!(
      parse("---\nvisibility: [public]\n---\n"),
      Err(Error::FieldNotScalar(_))
    ));
  }

  #[test]
  fn untracked_collection_values_are_fine() {
    let entry = parse("---\ntags: [a, b]\nscope:\n  languages: [rust]\n---\n").unwrap();
    assert_eq!(entry.visibility, Visibility::Private);
  }

  const BUNDLE_SKILL: &str = "---\nname: synthetic-bundle\ndescription: A synthetic bundle.\nmetadata:\n  sot: '{\"id\":\"skill-synthetic-bundle\",\"type\":\"skill\",\"title\":\"Synthetic bundle\",\"created\":\"2026-12-03\",\"modified\":\"2026-12-03\",\"author\":\"manual\",\"source_tool\":\"manual\",\"visibility\":\"public\",\"lifecycle\":\"active\",\"tags\":[],\"version\":1,\"status\":\"active\",\"tools\":[],\"agents\":[\"pi\"],\"secrets\":[]}'\n---\nBody.\n";

  #[test]
  fn bundle_record_supplies_visibility_and_identity() {
    let entry = parse(BUNDLE_SKILL).unwrap();
    assert_eq!(entry.visibility, Visibility::Public);
    assert_eq!(entry.id.as_deref(), Some("skill-synthetic-bundle"));
    assert_eq!(entry.entry_type.as_deref(), Some("skill"));
    assert!(entry.from_bundle_record);
  }

  #[test]
  fn top_level_visibility_wins_over_the_bundle_record() {
    let source = "---\nname: synthetic-bundle\ndescription: A synthetic bundle.\nvisibility: private\nmetadata:\n  sot: '{\"id\":\"skill-synthetic-bundle\",\"type\":\"skill\",\"visibility\":\"public\"}'\n---\nBody.\n";
    let entry = parse(source).unwrap();
    assert_eq!(entry.visibility, Visibility::Private);
    assert!(!entry.from_bundle_record);
    assert!(entry.id.is_none());
  }

  #[test]
  fn malformed_bundle_records_fail_closed_when_the_route_applies() {
    let bad_json = "---\nname: b\ndescription: d\nmetadata:\n  sot: 'not json'\n---\n";
    assert!(matches!(parse(bad_json), Err(Error::InvalidSot)));
    let missing_fields = "---\nname: b\ndescription: d\nmetadata:\n  sot: '{\"id\":\"x\"}'\n---\n";
    assert!(matches!(parse(missing_fields), Err(Error::SotRecord)));
    let bad_visibility = "---\nname: b\ndescription: d\nmetadata:\n  sot: '{\"id\":\"x\",\"type\":\"skill\",\"visibility\":\"banana\"}'\n---\n";
    assert!(matches!(parse(bad_visibility), Err(Error::UnknownVisibility(_))));
  }

  #[test]
  fn sot_without_the_agent_skills_shape_stays_private() {
    let no_name =
      "---\ndescription: d\nmetadata:\n  sot: '{\"id\":\"x\",\"type\":\"skill\",\"visibility\":\"public\"}'\n---\n";
    let entry = parse(no_name).unwrap();
    assert_eq!(entry.visibility, Visibility::Private);
    assert!(!entry.from_bundle_record);
  }
}

macros::export_module!(frontmatter);
