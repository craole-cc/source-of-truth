//! Strict frontmatter parsing over the YAML parser's event stream.
//!
//! The event loop mirrors the Python contract: comments, anchors, aliases,
//! tags, directives, document markers, merge keys, duplicate keys,
//! non-string keys, and node, depth, and byte limits fail closed instead of
//! being resolved away by the parser.

#[allow(unused_imports)]
use crate::__internal::prelude::*;
use {
  super::{
    common::{
      Error,
      MAX_FRONTMATTER_BYTES,
      MAX_YAML_DEPTH,
      MAX_YAML_NODES,
      Result,
    },
    value::{
      TypedValue,
      resolve_plain_scalar,
    },
  },
  saphyr_parser::{
    Event,
    Parser,
    ScalarStyle,
  },
};

enum Frame {
  Seq(Vec<TypedValue>),
  Map {
    entries: Vec<(String, TypedValue)>,
    pending: Option<TypedValue>,
  },
}

fn push_value(stack: &mut [Frame], root: &mut Option<TypedValue>, value: TypedValue) -> Result<()> {
  match stack.last_mut() {
    None => {
      if root.is_some() {
        return Err(Error::YamlTruncated);
      }
      *root = Some(value);
    }
    Some(Frame::Seq(items)) => {
      items.push(value);
    }
    Some(Frame::Map { entries, pending }) => {
      if let Some(key) = pending.take() {
        let TypedValue::Text(name) = key else {
          return Err(Error::NonStringKey);
        };
        if entries.iter().any(|(existing, _)| *existing == name) {
          return Err(Error::DuplicateKey { key: name });
        }
        entries.push((name, value));
      } else {
        *pending = Some(value);
      }
    }
  }
  Ok(())
}

const fn check_collection(anchor: usize, tag: Option<&saphyr_parser::Tag>) -> Result<()> {
  if anchor != 0 || tag.is_some() {
    return Err(Error::UnsupportedYamlConstruct);
  }
  Ok(())
}

const fn count_node(nodes: &mut usize) -> Result<()> {
  *nodes += 1;
  if *nodes > MAX_YAML_NODES {
    return Err(Error::YamlNodeLimit);
  }
  Ok(())
}

/// Parse frontmatter source into its root mapping.
pub fn parse_frontmatter(source: &str) -> Result<TypedValue> {
  if source.len() > MAX_FRONTMATTER_BYTES {
    return Err(Error::FrontmatterByteLimit);
  }
  if source.contains('#') {
    return Err(Error::CommentsUnsupported);
  }
  // The event stream cannot tell an explicit document end from an implicit
  // one, and a column-zero directive always opens an explicit document, so
  // reject both markers by line before parsing. Indented copies (block
  // scalar content) are unaffected.
  for line in source.lines() {
    let trimmed = line.trim_end_matches(['\r', ' ', '\t']);
    if trimmed == "..." || trimmed.starts_with('%') {
      return Err(Error::UnsupportedYamlConstruct);
    }
  }

  let mut stack: Vec<Frame> = Vec::new();
  let mut root: Option<TypedValue> = None;
  let mut nodes = 0usize;
  let mut depth = 0usize;

  for event in Parser::new_from_str(source) {
    let (event, _span) = event.map_err(|source| Error::YamlParse { source })?;
    match event {
      Event::StreamStart | Event::StreamEnd | Event::DocumentEnd | Event::Nothing => {}
      Event::DocumentStart(explicit) => {
        if explicit {
          return Err(Error::UnsupportedYamlConstruct);
        }
      }
      Event::Alias(_) => return Err(Error::UnsupportedYamlConstruct),
      Event::Scalar(text, style, anchor, tag) => {
        count_node(&mut nodes)?;
        if anchor != 0 || tag.is_some() {
          return Err(Error::UnsupportedYamlConstruct);
        }
        if text.as_ref() == "<<" {
          return Err(Error::MergeKeyUnsupported);
        }
        let owned = text.into_owned();
        let value = if style == ScalarStyle::Plain {
          resolve_plain_scalar(&owned)?
        } else {
          TypedValue::Text(owned)
        };
        push_value(&mut stack, &mut root, value)?;
      }
      Event::SequenceStart(anchor, tag) => {
        count_node(&mut nodes)?;
        check_collection(anchor, tag.as_deref())?;
        depth += 1;
        if depth > MAX_YAML_DEPTH {
          return Err(Error::YamlDepthLimit);
        }
        stack.push(Frame::Seq(Vec::new()));
      }
      Event::MappingStart(anchor, tag) => {
        count_node(&mut nodes)?;
        check_collection(anchor, tag.as_deref())?;
        depth += 1;
        if depth > MAX_YAML_DEPTH {
          return Err(Error::YamlDepthLimit);
        }
        stack.push(Frame::Map {
          entries: Vec::new(),
          pending: None,
        });
      }
      Event::SequenceEnd => {
        depth = depth.saturating_sub(1);
        match stack.pop() {
          Some(Frame::Seq(items)) => push_value(&mut stack, &mut root, TypedValue::Seq(items))?,
          _ => return Err(Error::YamlTruncated),
        }
      }
      Event::MappingEnd => {
        depth = depth.saturating_sub(1);
        match stack.pop() {
          Some(Frame::Map { entries, pending }) => {
            if pending.is_some() {
              return Err(Error::YamlTruncated);
            }
            push_value(&mut stack, &mut root, TypedValue::Map(entries))?;
          }
          _ => return Err(Error::YamlTruncated),
        }
      }
    }
  }

  if !stack.is_empty() {
    return Err(Error::YamlTruncated);
  }
  match root {
    Some(value @ TypedValue::Map(_)) => Ok(value),
    _ => Err(Error::RootNotMapping),
  }
}

#[cfg(test)]
mod tests {
  use {
    super::parse_frontmatter,
    super::super::common::Error,
  };

  fn rejected(source: &str) -> Error {
    parse_frontmatter(source).expect_err("frontmatter must be rejected")
  }

  #[test]
  fn duplicate_keys_are_rejected_at_every_depth() {
    for source in ["key: first\nkey: second\n", "nested:\n  key: first\n  key: second\n"] {
      assert!(matches!(rejected(source), Error::DuplicateKey { .. }), "{source}");
    }
  }

  #[test]
  fn alias_merge_tag_marker_non_string_key_and_float_are_rejected() {
    for source in [
      "base: &base {label: note}\ncopy: *base\n",
      "unused: &anchor text\n",
      "base: {label: note}\ncopy: {<<: base}\n",
      "value: !!str 12\n",
      "%YAML 1.2\n---\nvalue: text\n",
      "---\nvalue: text\n...\n",
      "value: text\n...\n",
      "value: text\n... \n",
      "1: integer key\n",
      "value: 1.5\n",
    ] {
      let error = rejected(source);
      assert!(
        matches!(
          error,
          Error::UnsupportedYamlConstruct
            | Error::MergeKeyUnsupported
            | Error::NonStringKey
            | Error::UnsupportedScalar { .. }
        ),
        "{source}: {error:?}"
      );
    }
  }

  #[test]
  fn comments_are_rejected() {
    for source in [
      "# leading note\nkey: value\n",
      "key: value # inline note\n",
      "title: it's fine # hidden comment\n",
      "key: \"literal # text\"\n",
    ] {
      assert!(matches!(rejected(source), Error::CommentsUnsupported), "{source}");
    }
  }

  #[test]
  fn byte_node_and_depth_limits_are_enforced() {
    let oversized = format!("value: {}", "x".repeat(super::super::common::MAX_FRONTMATTER_BYTES + 1));
    assert!(matches!(rejected(&oversized), Error::FrontmatterByteLimit));

    let many = format!("items: [{}]\n", vec!["x"; 10_001].join(","));
    assert!(matches!(rejected(&many), Error::YamlNodeLimit));

    let depth = super::super::common::MAX_YAML_DEPTH;
    let nested = format!("value: {}{}x{}\n", "[".repeat(depth + 1), "", "]".repeat(depth + 1));
    assert!(matches!(rejected(&nested), Error::YamlDepthLimit));
  }

  #[test]
  fn typed_values_and_date_policy() {
    use super::super::value::TypedValue;

    let value = parse_frontmatter("enabled: true\ncount: 1\ncreated: 2026-12-04\nnested: {label: note}\n").unwrap();
    assert_eq!(value.get("enabled"), Some(&TypedValue::Bool(true)));
    assert_eq!(value.get("count"), Some(&TypedValue::Int("1".into())));
    assert_eq!(value.get("created"), Some(&TypedValue::Date("2026-12-04".into())));
    // A quoted date stays a string, unlike the plain date above.
    let quoted = parse_frontmatter("created: \"2026-12-04\"\n").unwrap();
    assert_eq!(quoted.get("created"), Some(&TypedValue::Text("2026-12-04".into())));
  }

  #[test]
  fn root_must_be_a_mapping() {
    assert!(matches!(rejected("- item\n"), Error::RootNotMapping));
    assert!(matches!(rejected(""), Error::RootNotMapping));
  }
}
