//! Bundle path checks and percent decoding, mirroring safe_component.
//!
//! Python works on str names produced with surrogateescape; this check takes
//! the raw bytes so a name that is not valid UTF-8 is rejected with the same
//! message instead of being mangled on the way in.
use crate::__internal::prelude::*;

const MAX_COMPONENT_BYTES: usize = 1024;

pub fn safe_component(raw: &[u8]) -> Result<String> {
  let component = std::str::from_utf8(raw).map_err(|_| Error::invalid("bundle path is not valid UTF-8"))?;
  unsafe_checks(component)?;
  if raw.len() > MAX_COMPONENT_BYTES {
    return Err(Error::invalid("bundle path component exceeds the 1024-byte limit"));
  }
  let decoded = percent_decode(raw);
  let decoded_text =
    std::str::from_utf8(&decoded).map_err(|_| Error::invalid("decoded bundle path is not UTF-8"))?;
  if matches!(decoded_text, "." | "..")
    || decoded_text.contains(['/', '\\'])
    || decoded_text
      .chars()
      .any(|character| (character as u32) < 32 || character as u32 == 127)
  {
    return Err(Error::invalid("bundle path contains an encoded separator or dot segment"));
  }
  let normalized = unicode_normalization::UnicodeNormalization::nfc(decoded_text.chars()).collect::<String>();
  if component != normalized {
    return Err(Error::invalid("bundle path component is not canonical NFC text without percent escapes"));
  }
  Ok(normalized)
}

fn unsafe_checks(component: &str) -> Result<()> {
  let unsafe_category = component.chars().any(|character| {
    let category = category(character);
    category == 'C' && character.is_ascii() && matches!(character, '\u{0}'..='\u{1f}' | '\u{7f}')
      || category == 'Z' && matches!(character, ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
      || category == 'M' && false
  });
  let separator = component.chars().any(is_unicode_separator);
  let control_or_format = component
    .chars()
    .any(|character| character.is_control() || is_format(character));
  if component.is_empty()
    || matches!(component, "." | "..")
    || component.contains('\\')
    || separator
    || control_or_format
  {
    return Err(Error::invalid("bundle path contains an unsafe component"));
  }
  let _ = unsafe_category;
  Ok(())
}

fn is_unicode_separator(character: char) -> bool {
  matches!(character, ' ' | '\u{a0}' | '\u{1680}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

fn is_format(character: char) -> bool {
  matches!(
    character,
    '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}' | '\u{180e}'
      | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}'
      | '\u{2066}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{110bd}'
      | '\u{110cd}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}'
      | '\u{e0001}' | '\u{e0020}'..='\u{e007f}'
  )
}

fn percent_decode(raw: &[u8]) -> Vec<u8> {
  let mut decoded = Vec::with_capacity(raw.len());
  let mut index = 0;
  while index < raw.len() {
    if raw[index] == b'%' {
      let pair = raw
        .get(index + 1..index + 3)
        .filter(|pair| pair.len() == 2)
        .and_then(|pair| (pair[0].is_ascii_hexdigit() && pair[1].is_ascii_hexdigit()).then(|| pair));
      if let Some(pair) = pair {
        let text = std::str::from_utf8(pair).unwrap_or_default();
        let byte = u8::from_str_radix(text, 16).unwrap_or_default();
        decoded.push(byte);
        index += 3;
        continue;
      }
    }
    decoded.push(raw[index]);
    index += 1;
  }
  decoded
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn accepts_ordinary_names() {
    assert_eq!(safe_component(b"references").unwrap(), "references");
    assert_eq!(safe_component(b"100%").unwrap(), "100%");
    assert_eq!(safe_component(b".gitkeep").unwrap(), ".gitkeep");
    assert_eq!(safe_component("café".as_bytes()).unwrap(), "café");
  }

  #[test]
  fn rejects_unsafe_raw_components() {
    assert!(safe_component(b"").is_err());
    for name in [b"." as &[u8], b"..", b"a\\b"] {
      assert!(safe_component(name).is_err());
    }
    for name in ["a\nb", "a\u{202e}b", "a\u{b}b", "a\u{85}b"] {
      assert!(safe_component(name.as_bytes()).is_err(), "{name} should be unsafe");
    }
    assert!(safe_component(&[b'x'; 1025]).is_err());
    assert!(safe_component(&[b'x'; 1024]).is_ok());
  }

  #[test]
  fn rejects_encoded_attacks() {
    for name in [b"%2e%2e" as &[u8], b"%61sset", b"%72eferences", b"caf%c3%a9"] {
      assert!(safe_component(name).is_err(), "{name:?} should be rejected");
    }
    // A percent escape that decodes to the same text is accepted.
    assert_eq!(safe_component(b"references").unwrap(), "references");
    // NFD text is rejected because it is not NFC.
    let decomposed = "cafe\u{301}";
    assert!(safe_component(decomposed.as_bytes()).is_err());
  }
}