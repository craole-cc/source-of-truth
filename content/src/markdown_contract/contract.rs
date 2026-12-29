//! Permalink grammar, prepared-document comparison, and sample auditing.
//!
//! This mirrors the Python contract's acceptance boundary: a changed
//! document may only gain the exact generated permalink, body changes are
//! limited to CRLF-to-LF normalization and one trailing LF, and every
//! source permalink in a snapshot must be classifiable and unique.

use {
  super::{
    common::{
      DEFAULT_PROJECT,
      Error,
      Result,
    },
    document::parse_markdown,
    value::{
      TypedValue,
      typed_equal,
    },
  },
  crate::__internal::prelude::*,
};

/// Outcome of auditing every Markdown entry under a sample vault.
pub struct SampleAudit {
  /// Number of Markdown entries enumerated.
  pub count: usize,
  /// Paths the generated-permalink grammar cannot classify.
  pub unsupported: Vec<String>,
  /// `path: error` lines for entries that fail plain parsing.
  pub parse_errors: Vec<String>,
  /// Paths whose source permalink cannot be classified at all.
  pub unclassified: Vec<String>,
}

fn valid_component(component: &str) -> bool {
  !component.is_empty()
    && component
      .split('-')
      .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
}

/// Return the generated permalink for the admitted ASCII path subset.
///
/// The `.md` suffix check stays case-sensitive, as in the Python grammar.
///
/// # Errors
///
/// Returns `Error::InvalidPermalinkPath` when the path lies outside
/// `public/`, lacks the `.md` suffix, or has an invalid component, and
/// `Error::UnsupportedProject` for an unrecognized project.
#[allow(clippy::case_sensitive_file_extension_comparisons)]
pub fn expected_permalink(relative_path: &str, project: &str) -> Result<String> {
  if !relative_path.starts_with("public/") || !relative_path.ends_with(".md") {
    return Err(Error::InvalidPermalinkPath {
      path: relative_path.to_owned(),
    });
  }
  let stem = &relative_path[..relative_path.len() - 3];
  let mut components: Vec<&str> = stem.split('/').collect();
  if components.len() == 4 && components[..2] == ["public", "skills"] && components[3] == "SKILL" {
    components[3] = "skill";
  }
  if components.len() > 1 && components[1] == "_templates" {
    components[1] = "templates";
  }
  if components.iter().any(|c| !valid_component(c)) {
    return Err(Error::InvalidPermalinkPath {
      path: relative_path.to_owned(),
    });
  }
  if project != "sot-fixtures" && project != "sot-public" {
    return Err(Error::UnsupportedProject {
      project: project.to_owned(),
    });
  }
  Ok(format!("{project}/{}", components.join("/")))
}

fn same_body(source: &[u8], prepared: &[u8]) -> bool {
  let normalized = replace_crlf(source);
  prepared == normalized.as_slice() || (normalized.ends_with(b"\n") && prepared == &normalized[..normalized.len() - 1])
}

fn replace_crlf(bytes: &[u8]) -> Vec<u8> {
  let mut out = Vec::with_capacity(bytes.len());
  let mut index = 0;
  while index < bytes.len() {
    if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
      out.push(b'\n');
      index += 2;
    } else {
      out.push(bytes[index]);
      index += 1;
    }
  }
  out
}

/// Compare a source document with its prepared form under the contract.
///
/// # Errors
///
/// Returns the first contract violation found: a changed template,
/// unparseable frontmatter in either document, or a changed separator,
/// body, or existing field set.
pub fn compare_markdown(source_raw: &[u8], prepared_raw: &[u8], relative_path: &str, project: &str) -> Result<()> {
  if source_raw == prepared_raw {
    return Ok(());
  }
  if relative_path.starts_with("public/_templates/") {
    return Err(Error::ChangedTemplate {
      path: relative_path.to_owned(),
    });
  }
  let source = parse_markdown(source_raw, false)?;
  let prepared = parse_markdown(prepared_raw, false)?;
  let (Some(old), Some(new)) = (&source.frontmatter, &prepared.frontmatter) else {
    return Err(Error::ChangedWithoutFrontmatter {
      path: relative_path.to_owned(),
    });
  };
  if replace_crlf(&source.separator) != prepared.separator {
    return Err(Error::SeparatorChanged {
      path: relative_path.to_owned(),
    });
  }
  if !same_body(&source.body, &prepared.body) {
    return Err(Error::BodyChanged {
      path: relative_path.to_owned(),
    });
  }
  if old.contains("permalink") {
    if !typed_equal(old, new) {
      return Err(Error::ExistingFieldsChanged {
        path: relative_path.to_owned(),
      });
    }
    return Ok(());
  }
  let expected = expected_permalink(relative_path, project)?;
  let TypedValue::Map(mut fields) = old.clone() else {
    return Err(Error::RootNotMapping);
  };
  fields.push(("permalink".to_owned(), TypedValue::Text(expected.clone())));
  if !typed_equal(&TypedValue::Map(fields), new) {
    return Err(Error::PreparedFrontmatterMismatch {
      path: relative_path.to_owned(),
      expected_permalink: expected,
    });
  }
  Ok(())
}

fn has_placeholder_permalink(raw: &[u8]) -> bool {
  let text = String::from_utf8_lossy(raw);
  text.lines().any(|line| {
    let trimmed = line.trim_start();
    trimmed
      .strip_prefix("permalink")
      .is_some_and(|rest| rest.trim_start().starts_with(':') && rest.contains("{{"))
  })
}

/// Classify a source document's explicit or path-generated permalink.
///
/// # Errors
///
/// Returns `Error::PermalinkNotClassifiable` when the explicit permalink
/// is empty or a placeholder, or the errors from parsing the document and
/// generating a permalink.
pub fn source_permalink(relative_path: &str, source_raw: &[u8], project: &str) -> Result<String> {
  let is_template = relative_path.starts_with("public/_templates/");
  let document = parse_markdown(source_raw, is_template)?;
  if let Some(permalink) = document.frontmatter.and_then(|fm| fm.get("permalink").cloned()) {
    return match permalink {
      TypedValue::Text(text) if !text.is_empty() && !has_placeholder_permalink(source_raw) => Ok(text),
      _ => Err(Error::PermalinkNotClassifiable {
        path: relative_path.to_owned(),
      }),
    };
  }
  expected_permalink(relative_path, project)
}

/// Register a document's source permalink, rejecting collisions.
///
/// # Errors
///
/// Returns `Error::PermalinkCollision` when the permalink is already
/// registered to a different path, or the errors from classifying it.
pub fn register_permalink(
  owners: &mut BTreeMap<String, String>,
  relative_path: &str,
  source_raw: &[u8],
  project: &str,
) -> Result<()> {
  let permalink = source_permalink(relative_path, source_raw, project)?;
  if let Some(previous) = owners.get(&permalink)
    && previous != relative_path
  {
    return Err(Error::PermalinkCollision {
      permalink,
      first: previous.clone(),
      second: relative_path.to_owned(),
    });
  }
  owners.insert(permalink, relative_path.to_owned());
  Ok(())
}

// Directory entry types are used without following links, so a symlinked
// directory cannot loop the audit; linked entries are skipped entirely.
#[allow(clippy::case_sensitive_file_extension_comparisons)]
fn collect_markdown(dir: &Path, found: &mut Vec<PathBuf>) -> Result<()> {
  let mut entries: Vec<PathBuf> = Vec::new();
  let read = std::fs::read_dir(dir).map_err(|source| Error::Filesystem {
    operation: "read sample vault directory",
    path: dir.to_path_buf(),
    source,
  })?;
  for entry in read {
    let entry = entry.map_err(|source| Error::Filesystem {
      operation: "read sample vault entry",
      path: dir.to_path_buf(),
      source,
    })?;
    let file_type = entry.file_type().map_err(|source| Error::Filesystem {
      operation: "read sample vault entry type",
      path: entry.path(),
      source,
    })?;
    if file_type.is_dir() {
      collect_markdown(&entry.path(), found)?;
    } else if file_type.is_file() && entry.path().extension().is_some_and(|ext| ext == "md") {
      entries.push(entry.path());
    }
  }
  found.extend(entries);
  Ok(())
}

/// Audit every public Markdown entry under a vault root: parse each file
/// and classify each path, reporting both failure sets.
///
/// # Errors
///
/// Returns `Error::Filesystem` when the public tree cannot be read;
/// per-file parse and classification failures are reported in the audit
/// instead of aborting it.
pub fn audit_sample_vault(root: &Path) -> Result<SampleAudit> {
  let public_root = if root.join("public").is_dir() {
    root.join("public")
  } else {
    root.to_path_buf()
  };
  let mut files = Vec::new();
  collect_markdown(&public_root, &mut files)?;
  let mut paths: Vec<String> = files
    .iter()
    .map(|path| {
      let relative = path.strip_prefix(&public_root).unwrap_or(path);
      format!("public/{}", relative.to_string_lossy().replace('\\', "/"))
    })
    .collect();
  paths.sort();

  let mut unsupported = Vec::new();
  let mut parse_errors = Vec::new();
  let mut unclassified = Vec::new();
  for relative_path in &paths {
    let raw = std::fs::read(public_root.join(relative_path.strip_prefix("public/").unwrap_or(relative_path))).map_err(
      |source| Error::Filesystem {
        operation: "read sample vault entry",
        path: public_root.join(relative_path.strip_prefix("public/").unwrap_or(relative_path)),
        source,
      },
    )?;
    if let Err(error) = parse_markdown(&raw, false) {
      parse_errors.push(format!("{relative_path}: {error}"));
    }
    if expected_permalink(relative_path, DEFAULT_PROJECT).is_err() {
      unsupported.push(relative_path.clone());
    }
    if source_permalink(relative_path, &raw, DEFAULT_PROJECT).is_err() {
      unclassified.push(relative_path.clone());
    }
  }
  Ok(SampleAudit {
    count: paths.len(),
    unsupported,
    parse_errors,
    unclassified,
  })
}

#[cfg(test)]
mod tests {
  use {
    super::{
      super::common::Error,
      compare_markdown,
      expected_permalink,
      register_permalink,
      source_permalink,
    },
    std::collections::BTreeMap,
  };

  const SOURCE: &[u8] = b"---\ntitle: Example\nactive: true\nnested: {label: note}\n---\n\n  body\n";
  const EXPECTED: &str = "sot-fixtures/public/example";

  fn prepared(permalink: &str) -> Vec<u8> {
    format!("---\ntitle: Example\nactive: true\nnested:\n  label: note\npermalink: {permalink}\n---\n\n  body")
      .into_bytes()
  }

  fn replace_bytes(haystack: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let at = haystack
      .windows(from.len())
      .position(|w| w == from)
      .expect("pattern present");
    let mut out = haystack.to_vec();
    out.splice(at..at + from.len(), to.iter().copied());
    out
  }

  #[test]
  fn accepts_only_generated_permalink_and_layout_reformat() {
    compare_markdown(SOURCE, &prepared(EXPECTED), "public/example.md", "sot-fixtures").unwrap();
  }

  #[test]
  fn generated_permalink_is_bound_to_the_project() {
    let public = prepared("sot-public/public/example");
    compare_markdown(SOURCE, &public, "public/example.md", "sot-public").unwrap();
    assert!(compare_markdown(SOURCE, &public, "public/example.md", "sot-fixtures").is_err());

    let mut owners = BTreeMap::new();
    register_permalink(&mut owners, "public/example.md", SOURCE, "sot-public").unwrap();
    let explicit = b"---\npermalink: sot-public/public/example\n---\n\nBody\n";
    assert!(matches!(
      register_permalink(&mut owners, "public/other.md", explicit, "sot-public"),
      Err(Error::PermalinkCollision { .. })
    ));
  }

  #[test]
  fn rejects_typed_value_and_comment_changes() {
    let changed = replace_bytes(&prepared(EXPECTED), b"active: true", b"active: 1");
    assert!(matches!(
      compare_markdown(SOURCE, &changed, "public/example.md", "sot-fixtures"),
      Err(Error::PreparedFrontmatterMismatch { .. })
    ));
    let commented_prepared = replace_bytes(&prepared(EXPECTED), b"title: Example", b"title: Example # unverified");
    assert!(matches!(
      compare_markdown(SOURCE, &commented_prepared, "public/example.md", "sot-fixtures"),
      Err(Error::CommentsUnsupported)
    ));
    let commented_source: &[u8] =
      b"---\ntitle: Example # source note\nactive: true\nnested: {label: note}\n---\n\n  body\n";
    assert!(matches!(
      compare_markdown(
        commented_source,
        &prepared(EXPECTED),
        "public/example.md",
        "sot-fixtures"
      ),
      Err(Error::CommentsUnsupported)
    ));
  }

  #[test]
  fn body_normalization_preserves_whitespace_except_crlf_and_one_final_lf() {
    let crlf_source = SOURCE.iter().fold(Vec::new(), |mut acc, b| {
      if *b == b'\n' {
        acc.push(b'\r');
      }
      acc.push(*b);
      acc
    });
    compare_markdown(&crlf_source, &prepared(EXPECTED), "public/example.md", "sot-fixtures").unwrap();
    for body_change in [&b"  body\r\n"[..], b" body", b"  body ", b"\n  body", b"  body\n\n"] {
      let changed: Vec<u8> = prepared(EXPECTED)
        .windows(6)
        .position(|w| w == b"  body")
        .map(|pos| {
          let mut out = prepared(EXPECTED);
          out.splice(pos..pos + 6, body_change.iter().copied());
          out
        })
        .unwrap();
      assert!(matches!(
        compare_markdown(SOURCE, &changed, "public/example.md", "sot-fixtures"),
        Err(Error::BodyChanged { .. })
      ));
    }
  }

  #[test]
  fn separator_is_separate_from_body() {
    let changed = replace_bytes(&prepared(EXPECTED), b"---\n\n  body", b"---\n  body");
    assert!(matches!(
      compare_markdown(SOURCE, &changed, "public/example.md", "sot-fixtures"),
      Err(Error::SeparatorChanged { .. })
    ));
  }

  #[test]
  fn existing_permalink_is_not_replaced() {
    let source = replace_bytes(
      SOURCE,
      b"nested: {label: note}\n",
      b"permalink: custom/name\nnested: {label: note}\n",
    );
    compare_markdown(&source, &source.clone(), "public/example.md", "sot-fixtures").unwrap();
    let changed = replace_bytes(&source, b"custom/name", b"sot-fixtures/public/example");
    assert!(matches!(
      compare_markdown(&source, &changed, "public/example.md", "sot-fixtures"),
      Err(Error::ExistingFieldsChanged { .. })
    ));
  }

  #[test]
  fn no_frontmatter_must_remain_byte_identical() {
    compare_markdown(b"Plain note\n", b"Plain note\n", "public/plain.md", "sot-fixtures").unwrap();
    assert!(matches!(
      compare_markdown(
        b"Plain note\n",
        b"Plain note\npermalink\n",
        "public/plain.md",
        "sot-fixtures"
      ),
      Err(Error::ChangedWithoutFrontmatter { .. })
    ));
  }

  #[test]
  fn permalink_grammar_and_collisions() {
    for path in [
      "public/a b.md",
      "public/A.md",
      "public/a.markdown",
      "_templates/person.md",
    ] {
      assert!(matches!(
        expected_permalink(path, "sot-fixtures"),
        Err(Error::InvalidPermalinkPath { .. })
      ));
    }
    assert_eq!(
      expected_permalink("public/_templates/person.md", "sot-fixtures").unwrap(),
      "sot-fixtures/public/templates/person"
    );

    let mut owners = BTreeMap::new();
    register_permalink(&mut owners, "public/a.md", b"---\ntitle: A\n---\n\nA", "sot-fixtures").unwrap();
    assert!(matches!(
      register_permalink(
        &mut owners,
        "public/custom.md",
        b"---\ntitle: Custom\npermalink: sot-fixtures/public/a\n---\n\nCustom",
        "sot-fixtures"
      ),
      Err(Error::PermalinkCollision { .. })
    ));

    let mut owners = BTreeMap::new();
    let template = b"---\ntitle: Person\npermalink: sot-fixtures/public/plain\n---\n\nTemplate";
    register_permalink(&mut owners, "public/_templates/person.md", template, "sot-fixtures").unwrap();
    assert!(matches!(
      register_permalink(
        &mut owners,
        "public/plain.md",
        b"---\ntitle: Plain\n---\n\nPlain",
        "sot-fixtures"
      ),
      Err(Error::PermalinkCollision { .. })
    ));
  }

  #[test]
  fn template_placeholders_classified_and_changed_templates_fail() {
    let source: &[u8] = b"---\nid: person-{{timestamp}}\ntype: person\ntitle: \"{{title}}\"\ncreated: {{date}}\nmodified: {{date}}\ntags: []\n---\n\n# {{title}}";
    assert_eq!(
      source_permalink("public/_templates/person.md", source, "sot-fixtures").unwrap(),
      "sot-fixtures/public/templates/person"
    );
    compare_markdown(source, source, "public/_templates/person.md", "sot-fixtures").unwrap();
    let changed = replace_bytes(
      source,
      b"tags: []",
      b"permalink: sot-fixtures/public/templates/person\ntags: []",
    );
    assert!(matches!(
      compare_markdown(source, &changed, "public/_templates/person.md", "sot-fixtures"),
      Err(Error::ChangedTemplate { .. })
    ));

    let mut owners = BTreeMap::new();
    register_permalink(&mut owners, "public/_templates/person.md", source, "sot-fixtures").unwrap();
    assert!(matches!(
      register_permalink(
        &mut owners,
        "public/another.md",
        b"---\ntitle: Another\npermalink: sot-fixtures/public/templates/person\n---\n\nBody",
        "sot-fixtures"
      ),
      Err(Error::PermalinkCollision { .. })
    ));

    for raw in [
      "---\ntitle: Person\npermalink: {{date}}\ncreated: {{date}}\n---\n\nTemplate",
      "---\ntitle: Person\npermalink: prefix-{{title}}\ncreated: {{date}}\n---\n\nTemplate",
      "---\n{permalink: \"prefix-{{title}}\", title: \"{{title}}\"}\n---\n\nTemplate",
      "---\n{\"perma\\u006cink\": \"prefix-{{title}}\", \"title\": \"{{title}}\"}\n---\n\nTemplate",
      "---\npermalink: \"{{timestamp}}\"\ntitle: \"{{title}}\"\n---\n\nTemplate",
    ] {
      assert!(
        source_permalink("public/_templates/person.md", raw.as_bytes(), "sot-fixtures").is_err(),
        "{raw}"
      );
    }
  }

  #[test]
  fn normalized_path_collision_is_rejected_by_grammar() {
    for path in ["public/a b.md", "public/a--b.md"] {
      assert!(expected_permalink(path, "sot-fixtures").is_err());
    }
    assert_eq!(
      expected_permalink("public/skills/sample-bundle/SKILL.md", "sot-public").unwrap(),
      "sot-public/public/skills/sample-bundle/skill"
    );
    assert!(expected_permalink("public/other/SKILL.md", "sot-public").is_err());
  }
}
