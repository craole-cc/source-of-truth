//! Typed failures for the public mirror content contract.

use std::{
  io,
  path::PathBuf,
};

/// Result of a contract operation.
pub type Result<T> = std::result::Result<T, Error>;

/// Report returned by the contract process.
pub type Report<T> = miette::Result<T>;

/// Errors encountered while checking mirrored Markdown.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// Command-line arguments do not form a valid audit request.
  #[error("invalid contract arguments")]
  #[diagnostic(code(xtask::invalid_arguments), help("Check the audit arguments and retry."))]
  InvalidArguments(#[source] clap::Error),
  /// The document is not UTF-8.
  #[error("Markdown is not UTF-8")]
  #[diagnostic(code(xtask::public_mirror_invalid_utf8), help("Save the entry as UTF-8."))]
  InvalidUtf8(#[source] std::str::Utf8Error),
  /// The document starts with a UTF-8 byte-order mark.
  #[error("Markdown UTF-8 BOM is unsupported")]
  #[diagnostic(code(xtask::public_mirror_bom), help("Remove the byte-order mark."))]
  UnsupportedBom,
  /// The opening frontmatter fence has no closing fence.
  #[error("frontmatter closing fence is missing")]
  #[diagnostic(
    code(xtask::public_mirror_missing_fence),
    help("Close the frontmatter fence or remove it.")
  )]
  MissingClosingFence,
  /// The frontmatter exceeds the byte limit.
  #[error("frontmatter exceeds the byte limit")]
  #[diagnostic(
    code(xtask::public_mirror_byte_limit),
    help("Reduce the frontmatter below the byte limit.")
  )]
  FrontmatterByteLimit,
  /// The frontmatter exceeds the YAML node limit.
  #[error("frontmatter exceeds the YAML node limit")]
  #[diagnostic(
    code(xtask::public_mirror_node_limit),
    help("Reduce the number of frontmatter values.")
  )]
  YamlNodeLimit,
  /// The frontmatter exceeds the YAML nesting limit.
  #[error("frontmatter exceeds the YAML nesting limit")]
  #[diagnostic(code(xtask::public_mirror_depth_limit), help("Flatten the frontmatter nesting."))]
  YamlDepthLimit,
  /// An integer has too many digits to normalize within the work limit.
  #[error("frontmatter integer exceeds the digit limit")]
  #[diagnostic(
    code(xtask::public_mirror_integer_limit),
    help("Reduce the integer's number of digits.")
  )]
  IntegerDigitLimit,
  /// The frontmatter contains a comment marker.
  #[error("frontmatter containing comment markers is unsupported")]
  #[diagnostic(code(xtask::public_mirror_comment), help("Remove comments from the frontmatter."))]
  CommentsUnsupported,
  /// The frontmatter uses anchors, aliases, tags, directives, or document markers.
  #[error("frontmatter anchors, aliases, tags, directives, and document markers are unsupported")]
  #[diagnostic(
    code(xtask::public_mirror_unsupported_yaml),
    help("Inline the value without YAML anchors, aliases, tags, or markers.")
  )]
  UnsupportedYamlConstruct,
  /// The frontmatter uses a merge key.
  #[error("frontmatter merge keys are unsupported")]
  #[diagnostic(code(xtask::public_mirror_merge_key), help("Write the merged fields explicitly."))]
  MergeKeyUnsupported,
  /// A mapping repeats a key.
  #[error("frontmatter duplicate key: {key}")]
  #[diagnostic(
    code(xtask::public_mirror_duplicate_key),
    help("Keep one value per frontmatter key.")
  )]
  DuplicateKey {
    /// The repeated key.
    key: String,
  },
  /// A mapping key is not a string.
  #[error("frontmatter mapping keys must be strings")]
  #[diagnostic(code(xtask::public_mirror_non_string_key), help("Quote non-string keys as strings."))]
  NonStringKey,
  /// The frontmatter root is not a mapping.
  #[error("frontmatter root must be a mapping")]
  #[diagnostic(code(xtask::public_mirror_root), help("Make the frontmatter a mapping of fields."))]
  RootNotMapping,
  /// A scalar resolves to a type outside the admitted set.
  #[error("unsupported frontmatter scalar type: {scalar_type}")]
  #[diagnostic(
    code(xtask::public_mirror_scalar_type),
    help("Use a string, integer, boolean, date, or null value.")
  )]
  UnsupportedScalar {
    /// The resolved YAML scalar type.
    scalar_type: &'static str,
  },
  /// The YAML parser rejected the frontmatter.
  #[error("frontmatter YAML parse failed: {source}")]
  #[diagnostic(code(xtask::public_mirror_yaml_parse), help("Correct the frontmatter YAML syntax."))]
  YamlParse {
    /// The parser failure.
    #[source]
    source: saphyr_parser::ScanError,
  },
  /// The frontmatter ended inside an open collection.
  #[error("frontmatter YAML ended inside a collection")]
  #[diagnostic(
    code(xtask::public_mirror_yaml_truncated),
    help("Close every frontmatter collection.")
  )]
  YamlTruncated,
  /// A template permalink contains a placeholder.
  #[error("template permalinks containing placeholders are unsupported")]
  #[diagnostic(
    code(xtask::public_mirror_template_permalink),
    help("Keep template permalinks placeholder-free.")
  )]
  TemplatePermalinkPlaceholder,
  /// A template uses a placeholder outside the admitted set.
  #[error("template contains an unsupported placeholder")]
  #[diagnostic(
    code(xtask::public_mirror_template_placeholder),
    help("Use only date, timestamp, or title template placeholders.")
  )]
  TemplatePlaceholderUnsupported,
  /// A changed template document was offered for comparison.
  #[error("changed template Markdown is unsupported: {path}")]
  #[diagnostic(
    code(xtask::public_mirror_changed_template),
    help("Keep template Markdown byte-identical.")
  )]
  ChangedTemplate {
    /// The template path.
    path: String,
  },
  /// Changed Markdown without frontmatter was offered for comparison.
  #[error("changed Markdown without frontmatter is unsupported: {path}")]
  #[diagnostic(
    code(xtask::public_mirror_no_frontmatter),
    help("Keep frontmatter-free notes byte-identical.")
  )]
  ChangedWithoutFrontmatter {
    /// The document path.
    path: String,
  },
  /// The separator after the frontmatter changed.
  #[error("frontmatter/body separator changed: {path}")]
  #[diagnostic(
    code(xtask::public_mirror_separator),
    help("Keep the blank line after the closing fence unchanged.")
  )]
  SeparatorChanged {
    /// The document path.
    path: String,
  },
  /// The body changed outside the supported rules.
  #[error("Markdown body changed outside the supported line-ending/final-LF rules: {path}")]
  #[diagnostic(
    code(xtask::public_mirror_body),
    help("Keep the body unchanged apart from line endings and one final LF.")
  )]
  BodyChanged {
    /// The document path.
    path: String,
  },
  /// Existing frontmatter fields or the permalink changed.
  #[error("existing frontmatter fields or permalink changed: {path}")]
  #[diagnostic(
    code(xtask::public_mirror_existing_fields),
    help("Keep existing frontmatter fields unchanged.")
  )]
  ExistingFieldsChanged {
    /// The document path.
    path: String,
  },
  /// The prepared frontmatter does not preserve typed values plus the generated permalink.
  #[error("prepared frontmatter did not preserve typed values and add only {expected_permalink}: {path}")]
  #[diagnostic(
    code(xtask::public_mirror_prepared),
    help("Add only the exact generated permalink to the frontmatter.")
  )]
  PreparedFrontmatterMismatch {
    /// The document path.
    path: String,
    /// The expected generated permalink.
    expected_permalink: String,
  },
  /// A path falls outside the permalink grammar.
  #[error("Markdown path is outside permalink grammar: {path}")]
  #[diagnostic(
    code(xtask::public_mirror_path_grammar),
    help("Use lowercase ASCII hyphenated path components.")
  )]
  InvalidPermalinkPath {
    /// The offending path.
    path: String,
  },
  /// The requested Basic Memory project is unsupported.
  #[error("unsupported Basic Memory project for generated permalinks")]
  #[diagnostic(
    code(xtask::public_mirror_project),
    help("Use a supported generated-permalink project.")
  )]
  UnsupportedProject {
    /// The requested project.
    project: String,
  },
  /// An explicit permalink is not a classifiable string.
  #[error("permalink is not a classifiable non-empty string: {path}")]
  #[diagnostic(
    code(xtask::public_mirror_permalink),
    help("Use a non-empty literal permalink string.")
  )]
  PermalinkNotClassifiable {
    /// The document path.
    path: String,
  },
  /// Two documents claim the same permalink.
  #[error("permalink collision {permalink}: {first} and {second}")]
  #[diagnostic(
    code(xtask::public_mirror_collision),
    help("Give each document a distinct permalink.")
  )]
  PermalinkCollision {
    /// The colliding permalink.
    permalink: String,
    /// The first owning path.
    first: String,
    /// The second owning path.
    second: String,
  },
  /// JSON output could not be produced.
  #[error("could not encode audit output")]
  #[diagnostic(
    code(xtask::public_mirror_encode_json),
    help("Report the encoding failure and retry.")
  )]
  EncodeJson(#[source] serde_json::Error),
  /// Reading an audited file failed.
  #[error("{operation}: {}", .path.display())]
  #[diagnostic(
    code(xtask::public_mirror_filesystem),
    help("Check the path and filesystem permissions.")
  )]
  Filesystem {
    /// The attempted operation.
    operation: &'static str,
    /// The affected path.
    path: PathBuf,
    /// The filesystem failure.
    #[source]
    source: io::Error,
  },
}
