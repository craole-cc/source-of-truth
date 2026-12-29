//! Markdown splitting into frontmatter, separator, and body.
//!
//! The split mirrors the Python contract: the fence lines, the generated
//! byte limit, template placeholder classification, and the distinction
//! between the blank line after the closing fence (the separator) and the
//! body that follows it.

#[allow(unused_imports)]
#[rustfmt::skip]
use crate::__internal::prelude::*;
use super::{
  common::{
    Error,
    MAX_FRONTMATTER_BYTES,
    Result,
  },
  frontmatter::parse_frontmatter,
  value::TypedValue,
};

/// A Markdown document split at its frontmatter fences.
pub struct MarkdownDocument {
  /// The parsed frontmatter mapping, when the document has frontmatter.
  pub frontmatter: Option<TypedValue>,
  /// The closing fence line ending plus one following line ending.
  pub separator: Vec<u8>,
  /// The body after the separator.
  pub body: Vec<u8>,
}

fn line_ending(line: &[u8]) -> &[u8] {
  if line.ends_with(b"\r\n") {
    b"\r\n"
  } else if line.ends_with(b"\n") {
    b"\n"
  } else {
    b""
  }
}

fn classify_template(source: &str) -> Result<String> {
  if source.contains("{{") && source.to_lowercase().contains("permalink") {
    return Err(Error::TemplatePermalinkPlaceholder);
  }
  if source.contains("{{") && source.contains('\\') {
    return Err(Error::TemplatePlaceholderUnsupported);
  }
  let mut classified = source.to_owned();
  for name in ["date", "timestamp", "title"] {
    classified = classified.replace(&format!("{{{{{name}}}}}"), &format!("templateplaceholder{name}"));
  }
  if classified.contains("{{") || classified.contains("}}") {
    return Err(Error::TemplatePlaceholderUnsupported);
  }
  Ok(classified)
}

/// Parse a Markdown document, optionally classifying template placeholders
/// in the frontmatter of template sources.
pub fn parse_markdown(raw: &[u8], allow_template_placeholders: bool) -> Result<MarkdownDocument> {
  std::str::from_utf8(raw).map_err(Error::InvalidUtf8)?;
  if raw.starts_with(b"\xef\xbb\xbf") {
    return Err(Error::UnsupportedBom);
  }

  let Some(opening_end) = raw.iter().position(|b| *b == b'\n') else {
    return Ok(MarkdownDocument {
      frontmatter: None,
      separator: Vec::new(),
      body: raw.to_vec(),
    });
  };
  // The Python contract strips every trailing carriage return from the
  // opening line before comparing it with the fence.
  let mut opening = &raw[..opening_end];
  while opening.ends_with(b"\r") {
    opening = &opening[..opening.len() - 1];
  }
  if opening != b"---" {
    return Ok(MarkdownDocument {
      frontmatter: None,
      separator: Vec::new(),
      body: raw.to_vec(),
    });
  }

  let mut front_lines: Vec<&[u8]> = Vec::new();
  let mut front_size = 0usize;
  let mut offset = opening_end + 1;
  let mut closing: Option<&[u8]> = None;
  let mut tail_offset = raw.len();
  while offset <= raw.len() {
    let line_end = raw[offset..].iter().position(|b| *b == b'\n').map(|pos| offset + pos);
    let (line, next_offset) = line_end.map_or_else(|| (&raw[offset..], raw.len()), |end| (&raw[offset..=end], end + 1));
    let mut content: &[u8] = if line.ends_with(b"\n") {
      &line[..line.len() - 1]
    } else {
      line
    };
    if content.ends_with(b"\r") {
      content = &content[..content.len() - 1];
    }
    if content == b"---" {
      closing = Some(line);
      tail_offset = next_offset;
      break;
    }
    front_size += line.len();
    if front_size > MAX_FRONTMATTER_BYTES {
      return Err(Error::FrontmatterByteLimit);
    }
    front_lines.push(line);
    if line_end.is_none() {
      break;
    }
    offset = next_offset;
  }
  let Some(closing_line) = closing else {
    return Err(Error::MissingClosingFence);
  };

  let joined: Vec<u8> = front_lines.concat();
  let source = std::str::from_utf8(&joined)
    .map_err(Error::InvalidUtf8)?
    .replace("\r\n", "\n");
  let source = if allow_template_placeholders {
    classify_template(&source)?
  } else {
    source
  };
  let frontmatter = parse_frontmatter(&source)?;

  let close_ending = line_ending(closing_line);
  let tail = &raw[tail_offset..];
  let tail_ending: &[u8] = if tail.starts_with(b"\r\n") {
    b"\r\n"
  } else if tail.starts_with(b"\n") {
    b"\n"
  } else {
    b""
  };
  let (separator, body) = if !close_ending.is_empty() && !tail_ending.is_empty() {
    let mut separator = close_ending.to_vec();
    separator.extend_from_slice(tail_ending);
    (separator, tail[tail_ending.len()..].to_vec())
  } else {
    (close_ending.to_vec(), tail.to_vec())
  };
  Ok(MarkdownDocument {
    frontmatter: Some(frontmatter),
    separator,
    body,
  })
}

#[cfg(test)]
mod tests {
  use super::{
    super::common::Error,
    parse_markdown,
  };

  #[test]
  fn encoding_and_frontmatter_shape_are_strict() {
    for raw in [&b"\xff"[..], b"\xef\xbb\xbftext", b"---\nkey: value\n"] {
      assert!(parse_markdown(raw, false).is_err(), "{raw:?}");
    }
    assert!(matches!(
      parse_markdown(b"---\n- item\n---\n\nBody", false),
      Err(Error::RootNotMapping)
    ));
    assert!(matches!(parse_markdown(b"\xff", false), Err(Error::InvalidUtf8(_))));
  }

  #[test]
  fn separator_is_split_from_the_body() {
    let document = parse_markdown(b"---\ntitle: Example\n---\n\n  body\n", false).unwrap();
    assert_eq!(document.separator, b"\n\n");
    assert_eq!(document.body, b"  body\n");
  }
}
