//! Pure public manifest encoding and validation. Runtime integration remains separate.
use crate::__internal::prelude::*;

const MAX_MANIFEST_BYTES: usize = 32 * 1024 * 1024;
const MAX_MANIFEST_ENTRIES: usize = 100_000;
const MAX_PATH_BYTES: usize = 32 * 1024;
const MAX_DEPTH: usize = 128;
// The valid manifest is only four containers deep. This cap also bounds the
// parser's recursion before it allocates a JSON tree.
const MAX_JSON_DEPTH: usize = 128;

// Deserialize recursively instead of allowing serde_json's map to overwrite a duplicate.
struct UniqueValue(Value);

impl<'de> Deserialize<'de> for UniqueValue {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> StdResult<Self, D::Error> {
    struct UniqueVisitor;
    impl<'de> Visitor<'de> for UniqueVisitor {
      type Value = UniqueValue;
      fn expecting(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        formatter.write_str("a JSON value with unique object keys")
      }
      fn visit_bool<E: DeError>(self, value: bool) -> StdResult<Self::Value, E> {
        Ok(UniqueValue(Value::Bool(value)))
      }
      fn visit_i64<E: DeError>(self, value: i64) -> StdResult<Self::Value, E> {
        Ok(UniqueValue(Value::from(value)))
      }
      fn visit_u64<E: DeError>(self, value: u64) -> StdResult<Self::Value, E> {
        Ok(UniqueValue(Value::from(value)))
      }
      fn visit_f64<E: DeError>(self, value: f64) -> StdResult<Self::Value, E> {
        JsonNumber::from_f64(value)
          .map(|n| UniqueValue(Value::Number(n)))
          .ok_or_else(|| E::custom("non-finite number"))
      }
      fn visit_str<E: DeError>(self, value: &str) -> StdResult<Self::Value, E> {
        Ok(UniqueValue(Value::String(value.to_owned())))
      }
      fn visit_string<E: DeError>(self, value: String) -> StdResult<Self::Value, E> {
        Ok(UniqueValue(Value::String(value)))
      }
      fn visit_none<E: DeError>(self) -> StdResult<Self::Value, E> {
        Ok(UniqueValue(Value::Null))
      }
      fn visit_unit<E: DeError>(self) -> StdResult<Self::Value, E> {
        Ok(UniqueValue(Value::Null))
      }
      fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> StdResult<Self::Value, A::Error> {
        let mut values = Vec::new();
        while let Some(UniqueValue(value)) = seq.next_element()? {
          values.push(value);
        }
        Ok(UniqueValue(Value::Array(values)))
      }
      fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> StdResult<Self::Value, A::Error> {
        let mut values = JsonMap::new();
        while let Some((key, UniqueValue(value))) = map.next_entry::<String, UniqueValue>()? {
          if values.insert(key, value).is_some() {
            return Err(A::Error::custom("duplicate JSON key"));
          }
        }
        Ok(UniqueValue(Value::Object(values)))
      }
    }
    deserializer.deserialize_any(UniqueVisitor)
  }
}

fn write_string(value: &str, output: &mut String) {
  output.push('"');
  for c in value.chars() {
    match c {
      '"' => output.push_str("\\\""),
      '\\' => output.push_str("\\\\"),
      '\u{8}' => output.push_str("\\b"),
      '\u{c}' => output.push_str("\\f"),
      '\n' => output.push_str("\\n"),
      '\r' => output.push_str("\\r"),
      '\t' => output.push_str("\\t"),
      '\u{20}'..='\u{7e}' => output.push(c),
      _ => {
        let mut units = [0u16; 2];
        for unit in c.encode_utf16(&mut units) {
          write!(output, "\\u{unit:04x}").expect("writing to a string cannot fail");
        }
      }
    }
  }
  output.push('"');
}

fn write_canonical(value: &Value, output: &mut String) {
  match value {
    Value::Null => output.push_str("null"),
    Value::Bool(v) => output.push_str(if *v { "true" } else { "false" }),
    Value::Number(v) => output.push_str(&v.to_string()),
    Value::String(v) => write_string(v, output),
    Value::Array(values) => {
      output.push('[');
      for (i, value) in values.iter().enumerate() {
        if i > 0 {
          output.push(',');
        }
        write_canonical(value, output);
      }
      output.push(']');
    }
    Value::Object(values) => {
      output.push('{');
      let mut keys: Vec<_> = values.keys().collect();
      keys.sort();
      for (i, key) in keys.into_iter().enumerate() {
        if i > 0 {
          output.push(',');
        }
        write_string(key, output);
        output.push(':');
        write_canonical(&values[key], output);
      }
      output.push('}');
    }
  }
}

fn canonical_json(value: &Value) -> Vec<u8> {
  let mut output = String::new();
  write_canonical(value, &mut output);
  output.push('\n');
  output.into_bytes()
}
fn digest(value: &Value) -> String {
  let mut output = String::new();
  for byte in Sha256::digest(canonical_json(value)) {
    write!(output, "{byte:02x}").expect("writing to a string cannot fail");
  }
  output
}

#[allow(dead_code)]
pub(super) fn manifest_document(payload: &Value, max_bytes: usize) -> Result<Vec<u8>> {
  let hash = digest(payload);
  let bytes = canonical_json(&json!({"payload": payload, "sha256": hash}));
  if bytes.len() > max_bytes {
    return Err(Error::ManifestLimit { kind: "bytes" });
  }
  Ok(bytes)
}

fn shape(value: &Value, fields: &[&str]) -> bool {
  value
    .as_object()
    .is_some_and(|map| map.len() == fields.len() && fields.iter().all(|field| map.contains_key(*field)))
}
const fn invalid(reason: &'static str) -> Error {
  Error::ManifestInvalid { reason }
}

fn unicode_escape(data: &[u8], index: usize) -> Option<u16> {
  if data.get(index..index + 2)? != b"\\u" {
    return None;
  }
  let mut value = 0u16;
  for byte in data.get(index + 2..index + 6)? {
    value = value * 16 + u16::try_from((*byte as char).to_digit(16)?).ok()?;
  }
  Some(value)
}

// Run after the existing structural preflight so its limits retain priority.
// JSON syntax errors that are not covered here remain serde_json's responsibility.
fn check_json_values(data: &[u8]) -> Result<()> {
  let mut index = 0;
  let mut depth = 0usize;
  let mut in_string = false;
  while index < data.len() {
    let byte = data[index];
    if in_string {
      if byte == b'"' {
        in_string = false;
      } else if byte == b'\\' {
        if let Some(code) = unicode_escape(data, index) {
          if (0xd800..=0xdbff).contains(&code) {
            if !unicode_escape(data, index + 6).is_some_and(|next| (0xdc00..=0xdfff).contains(&next)) {
              return Err(invalid("unpaired surrogate"));
            }
            index += 12;
            continue;
          }
          if (0xdc00..=0xdfff).contains(&code) {
            return Err(invalid("unpaired surrogate"));
          }
          index += 6;
          continue;
        }
        // Skip an escaped quote or backslash; malformed escapes are parsed later.
        index += 1;
      }
    } else if byte == b'"' {
      in_string = true;
    } else if byte == b'[' || byte == b'{' {
      depth += 1;
      if depth > MAX_JSON_DEPTH {
        return Err(Error::ManifestLimit { kind: "JSON depth" });
      }
    } else if byte == b']' || byte == b'}' {
      depth = depth.saturating_sub(1);
    } else if byte.is_ascii_digit() || (byte == b'-' && data.get(index + 1).is_some_and(u8::is_ascii_digit)) {
      let start = index;
      if byte == b'-' {
        index += 1;
      }
      while data.get(index).is_some_and(u8::is_ascii_digit) {
        index += 1;
      }
      if data.get(index).is_some_and(|next| matches!(next, b'.' | b'e' | b'E')) {
        return Err(invalid("floating-point number"));
      }
      let number = from_utf8(&data[start..index]).expect("number contains only ASCII");
      let in_range = if number.starts_with('-') {
        number != "-0" && number.parse::<i64>().is_ok()
      } else {
        number.parse::<u64>().is_ok()
      };
      if !in_range {
        return Err(invalid("integer range"));
      }
      continue;
    }
    index += 1;
  }
  Ok(())
}

#[allow(dead_code)]
#[allow(clippy::too_many_lines)] // limit checks stay beside the field they bound
pub(super) fn parse_manifest(data: &[u8], max_bytes: usize, max_entries: usize) -> Result<Value> {
  if data.len() > max_bytes.min(MAX_MANIFEST_BYTES) {
    return Err(Error::ManifestLimit { kind: "bytes" });
  }
  let limit = max_entries.min(MAX_MANIFEST_ENTRIES);
  let mut tokens = 0usize;
  let mut in_string = false;
  let mut escaped = false;
  for byte in data {
    if in_string {
      if escaped {
        escaped = false;
      } else if *byte == b'\\' {
        escaped = true;
      } else if *byte == b'"' {
        in_string = false;
      }
    } else if *byte == b'"' {
      in_string = true;
    } else if b"{}[],:".contains(byte) {
      tokens += 1;
      if tokens > limit * 16 + 64 {
        return Err(Error::ManifestLimit { kind: "structure" });
      }
    }
  }
  if data.windows(13).filter(|window| *window == b"\"path_base64\"").count() > limit {
    return Err(Error::ManifestLimit { kind: "entries" });
  }
  check_json_values(data)?;
  let UniqueValue(document) = serde_json::from_slice(data).map_err(|source| Error::ManifestJson { source })?;
  if !shape(&document, &["payload", "sha256"]) {
    return Err(invalid("envelope shape"));
  }
  let payload = &document["payload"];
  let hash = document["sha256"]
    .as_str()
    .filter(|s| s.chars().count() == 64)
    .ok_or_else(|| invalid("envelope fields"))?;
  if !shape(
    payload,
    &[
      "schema",
      "object_format",
      "commit",
      "vault_path",
      "public_tree_id",
      "entries",
    ],
  ) {
    return Err(invalid("payload shape"));
  }
  if ["schema", "object_format", "commit", "vault_path", "public_tree_id"]
    .iter()
    .any(|key| !payload[*key].is_string())
  {
    return Err(invalid("payload fields"));
  }
  let entries = payload["entries"]
    .as_array()
    .filter(|entries| entries.len() <= limit)
    .ok_or_else(|| invalid("entries"))?;
  if !hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
    return Err(invalid("digest shape"));
  }
  if digest(payload) != hash {
    return Err(invalid("digest mismatch"));
  }
  if canonical_json(&document) != data {
    return Err(invalid("canonical form"));
  }
  let mut previous: Option<Vec<u8>> = None;
  for entry in entries {
    if !shape(entry, &["path_base64", "mode", "kind", "object_id"]) {
      return Err(invalid("entry shape"));
    }
    if ["path_base64", "mode", "kind", "object_id"]
      .iter()
      .any(|key| !entry[*key].is_string())
    {
      return Err(invalid("entry fields"));
    }
    let encoded = entry["path_base64"].as_str().expect("validated string");
    let path = BASE64_STANDARD
      .decode(encoded)
      .map_err(|source| Error::ManifestBase64 { source })?;
    if BASE64_STANDARD.encode(&path) != encoded {
      return Err(invalid("noncanonical path encoding"));
    }
    if path.is_empty() || path.starts_with(b"/") || path.contains(&0) || path.len() > MAX_PATH_BYTES {
      return Err(invalid("path"));
    }
    let components: Vec<_> = path.split(|b| *b == b'/').collect();
    if components.len() > MAX_DEPTH
      || components
        .iter()
        .any(|part| part.is_empty() || *part == b"." || *part == b"..")
    {
      return Err(invalid("path components"));
    }
    if previous.as_ref().is_some_and(|old| *old >= path) {
      return Err(invalid("entry order"));
    }
    previous = Some(path);
  }
  Ok(document)
}

#[allow(dead_code)]
pub(super) fn verify_payload(document: &Value, expected: &Value) -> Result<()> {
  if &document["payload"] != expected {
    return Err(invalid("trusted payload mismatch"));
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  fn payload() -> Value {
    json!({"schema":"sot-public-tree-manifest-v1", "object_format":"sha1", "commit":"abc", "vault_path":".", "public_tree_id":"def", "entries":[{"path_base64":"cHVibGljL2E=", "mode":"100644", "kind":"blob", "object_id":"abc"}]})
  }
  #[allow(clippy::needless_pass_by_value)] // tests build payloads inline
  fn parse_payload(value: Value) -> Result<Value> {
    parse_manifest(
      &manifest_document(&value, MAX_MANIFEST_BYTES).unwrap(),
      MAX_MANIFEST_BYTES,
      100,
    )
  }
  #[test]
  fn canonical_encoding_and_trusted_comparison() {
    assert_eq!(
      canonical_json(&json!({"z":"é😀\n", "a":true})),
      b"{\"a\":true,\"z\":\"\\u00e9\\ud83d\\ude00\\n\"}\n"
    );
    let expected = payload();
    let document = parse_payload(expected.clone()).unwrap();
    assert!(verify_payload(&document, &expected).is_ok());
    let mut changed = expected;
    changed["commit"] = json!("different");
    assert!(matches!(
      verify_payload(&document, &changed),
      Err(Error::ManifestInvalid {
        reason: "trusted payload mismatch"
      })
    ));
  }
  #[test]
  fn rejects_duplicate_keys_and_limits() {
    assert!(matches!(
      parse_manifest(br#"{"payload":{"a":1,"a":2},"sha256":"x"}"#, 1000, 5),
      Err(Error::ManifestJson { .. })
    ));
    assert!(matches!(
      parse_manifest(b"{}", 1, 5),
      Err(Error::ManifestLimit { kind: "bytes" })
    ));
    let bytes = manifest_document(&payload(), MAX_MANIFEST_BYTES).unwrap();
    assert!(matches!(
      parse_manifest(&bytes, MAX_MANIFEST_BYTES, 0),
      Err(Error::ManifestLimit { kind: "entries" })
    ));
    assert!(matches!(
      parse_manifest(&[b'['; 65], 1000, 0),
      Err(Error::ManifestLimit { kind: "structure" })
    ));
  }
  #[test]
  fn rejects_shapes_hashes_and_paths() {
    let mut p = payload();
    p["extra"] = json!(1);
    assert!(matches!(
      parse_payload(p),
      Err(Error::ManifestInvalid {
        reason: "payload shape"
      })
    ));
    let mut p = payload();
    p["schema"] = json!(1);
    assert!(matches!(
      parse_payload(p),
      Err(Error::ManifestInvalid {
        reason: "payload fields"
      })
    ));
    let mut p = payload();
    p["entries"][0]["mode"] = json!(1);
    assert!(matches!(
      parse_payload(p),
      Err(Error::ManifestInvalid { reason: "entry fields" })
    ));
    let mut p = payload();
    p["entries"][0]["path_base64"] = json!("Li4vZQ==");
    assert!(matches!(
      parse_payload(p),
      Err(Error::ManifestInvalid {
        reason: "path components"
      })
    ));
    let mut document = parse_payload(payload()).unwrap();
    document["sha256"] = json!("g".repeat(64));
    assert!(matches!(
      parse_manifest(&canonical_json(&document), MAX_MANIFEST_BYTES, 100),
      Err(Error::ManifestInvalid { reason: "digest shape" })
    ));
    document["sha256"] = json!("0".repeat(64));
    assert!(matches!(
      parse_manifest(&canonical_json(&document), MAX_MANIFEST_BYTES, 100),
      Err(Error::ManifestInvalid {
        reason: "digest mismatch"
      })
    ));
  }

  #[test]
  fn rejects_noncanonical_and_unsorted_entries() {
    let bytes = manifest_document(&payload(), MAX_MANIFEST_BYTES).unwrap();
    let mut spaced = bytes;
    spaced.insert(1, b' ');
    assert!(matches!(
      parse_manifest(&spaced, MAX_MANIFEST_BYTES, 100),
      Err(Error::ManifestInvalid {
        reason: "canonical form"
      })
    ));
    let mut p = payload();
    p["entries"][0]["path_base64"] = json!("%%%%");
    assert!(matches!(parse_payload(p), Err(Error::ManifestBase64 { .. })));
    let mut p = payload();
    let entry = p["entries"][0].clone();
    p["entries"].as_array_mut().unwrap().push(entry);
    assert!(matches!(
      parse_payload(p),
      Err(Error::ManifestInvalid { reason: "entry order" })
    ));
    assert!(matches!(
      manifest_document(&payload(), 1),
      Err(Error::ManifestLimit { kind: "bytes" })
    ));
  }

  #[test]
  fn valid_strings_and_integer_boundaries() {
    let mut p = payload();
    p["schema"] = json!("é😀 digits 123 and [ { ] } \\\" quote and \\\\ slash");
    let bytes = manifest_document(&p, MAX_MANIFEST_BYTES).unwrap();
    assert!(bytes.windows(12).any(|part| part == br"\ud83d\ude00"));
    assert!(parse_manifest(&bytes, MAX_MANIFEST_BYTES, 100).is_ok());
    for number in ["0", "18446744073709551615", "-9223372036854775808"] {
      assert!(check_json_values(number.as_bytes()).is_ok());
    }
    assert!(check_json_values(br#""escaped \\\" [ 1.0 \\\\ end""#).is_ok());
  }

  #[test]
  fn rejects_lossy_numbers_before_json_parsing() {
    for number in ["1.0", "1e2", "1E+2", "-0.0", "1e20", "1e-100"] {
      assert!(matches!(
        parse_manifest(number.as_bytes(), 1000, 100),
        Err(Error::ManifestInvalid {
          reason: "floating-point number"
        })
      ));
    }
    for number in ["18446744073709551616", "-9223372036854775809", "-0"] {
      assert!(matches!(
        parse_manifest(number.as_bytes(), 1000, 100),
        Err(Error::ManifestInvalid {
          reason: "integer range"
        })
      ));
    }
    for constant in ["Infinity", "NaN", "-Infinity"] {
      assert!(matches!(
        parse_manifest(constant.as_bytes(), 1000, 100),
        Err(Error::ManifestJson { .. })
      ));
    }
  }

  #[test]
  fn rejects_unpaired_surrogates() {
    for input in [
      br#""\ud800""#.as_slice(),
      br#""\udc00""#,
      br#""\udc00\ud800""#,
      br#""\ud800\u0041""#,
      br#""\ud800"#,
      br#""\ud800\n""#,
    ] {
      assert!(matches!(
        parse_manifest(input, 1000, 100),
        Err(Error::ManifestInvalid {
          reason: "unpaired surrogate"
        })
      ));
    }
    assert!(check_json_values(br#""\ud83d\ude00""#).is_ok());
    assert!(check_json_values(br#""\\ud800""#).is_ok());
  }

  #[test]
  fn bounded_json_nesting() {
    let at_limit = format!("{}0{}", "[".repeat(MAX_JSON_DEPTH), "]".repeat(MAX_JSON_DEPTH));
    assert!(!matches!(
      parse_manifest(at_limit.as_bytes(), 10000, 100),
      Err(Error::ManifestLimit { kind: "JSON depth" })
    ));
    let too_deep = format!("{}0{}", "[".repeat(MAX_JSON_DEPTH + 1), "]".repeat(MAX_JSON_DEPTH + 1));
    assert!(matches!(
      parse_manifest(too_deep.as_bytes(), 10000, 100),
      Err(Error::ManifestLimit { kind: "JSON depth" })
    ));
  }
}
