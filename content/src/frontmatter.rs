//! Frontmatter contract for projection selection.
//!
//! The parser walks the YAML event stream and keeps only what selection and
//! the publication gate need: the visibility flag and the identity fields.
//! It fails closed on constructs the vault contract does not use — anchors,
//! aliases, tags, merge keys, duplicate or non-scalar identity fields, and
//! documents that are not a single mapping — mirroring the strict stance of
//! the public mirror content contract (comments and directives included).

use {
  api::Visibility,
  std::collections::HashSet,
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

fn walk(source: &str) -> Result<Entry, Error> {
  use saphyr_parser::{
    Event,
    Parser,
  };

  let mut entry = Entry {
    visibility: Visibility::default(),
    id: None,
    entry_type: None,
  };
  let mut seen: HashSet<String> = HashSet::new();
  let mut pending: Option<String> = None;
  let mut depth = 0usize;
  let mut nodes = 0usize;
  let mut documents = 0usize;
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
        scalar(&mut entry, &mut seen, &mut pending, depth, text.into_owned())?;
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
          collection_value(&mut pending)?;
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
        if depth == 1 && pending.is_some() {
          return Err(Error::MissingValue(pending.take().unwrap_or_default()));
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
  Ok(entry)
}

fn scalar(
  entry: &mut Entry,
  seen: &mut HashSet<String>,
  pending: &mut Option<String>,
  depth: usize,
  text: String,
) -> Result<(), Error> {
  if depth == 0 {
    return Err(Error::NotMapping);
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
      *pending = Some(text);
    }
    Some(key) => record(entry, &key, &text)?,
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
}

macros::export_module!(frontmatter);
