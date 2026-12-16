// Prepare parser input for diagnostic display without exposing its contents.

use crate::__internal::prelude::*;
export_module!(diagnostic);

// Preserve byte offsets and line breaks, including for multibyte UTF-8.
pub fn redact_toml_source(
  path: &Path,
  text: &str,
  source: &mut TomlError,
) -> (NamedSource<String>, Option<SourceSpan>) {
  let span = source.span().map(|range| (range.start, range.len()).into());
  let redacted: String = text
    .bytes()
    .map(|byte| {
      if byte == b'\n' {
        '\n'
      } else if byte == b'\r' {
        '\r'
      } else {
        '*'
      }
    })
    .collect();
  source.set_input(Some(&redacted));
  (NamedSource::new(path.display().to_string(), redacted), span)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn masks_parser_input_without_changing_span() {
    let input = "token = 'ghp_example_secret'\ninvalid = [\n";
    let mut source = toml::from_str::<toml::Value>(input).unwrap_err();
    let original_span = source.span();
    let (text, span) = redact_toml_source(Path::new("config.toml"), input, &mut source);
    assert_eq!(source.span(), original_span);
    assert_eq!(
      span.map(|span| (span.offset(), span.len())),
      original_span.map(|range| (range.start, range.len()))
    );
    assert!(!format!("{source:?} {source} {text:?}").contains("ghp_example_secret"));
  }

  #[test]
  fn duplicate_key_does_not_expose_key_in_parser_error() {
    let input = "ghp_example_secret = 1\nghp_example_secret = 2\n";
    let mut source = toml::from_str::<toml::Value>(input).unwrap_err();
    let (text, _) = redact_toml_source(Path::new("config.toml"), input, &mut source);
    assert!(!format!("{source:?} {source} {text:?}").contains("ghp_example_secret"));
  }
}
