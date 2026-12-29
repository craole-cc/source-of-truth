//! Rewrites a public-tree manifest with a zeroed commit and a re-hashed
//! canonical digest, replacing the agent-mirror test's inline Python tamper.
use {
  serde_json::Value,
  sha2::{
    Digest,
    Sha256,
  },
  std::{
    env,
    fmt::Write as _,
    fs,
    process::exit,
  },
};

fn ascii_json_string(text: &str) -> String {
  let mut out = String::from("\"");
  for ch in text.chars() {
    match ch {
      '"' => out.push_str("\\\""),
      '\\' => out.push_str("\\\\"),
      '\n' => out.push_str("\\n"),
      '\r' => out.push_str("\\r"),
      '\t' => out.push_str("\\t"),
      c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
        let mut units = [0u16; 2];
        for unit in c.encode_utf16(&mut units) {
          let _ = write!(out, "\\u{unit:04x}");
        }
      }
      c => out.push(c),
    }
  }
  out.push('"');
  out
}

fn write_canonical(value: &Value, out: &mut String) {
  match value {
    Value::Null => out.push_str("null"),
    Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
    Value::Number(number) => out.push_str(&number.to_string()),
    Value::String(text) => out.push_str(&ascii_json_string(text)),
    Value::Array(items) => {
      out.push('[');
      for (index, item) in items.iter().enumerate() {
        if index > 0 {
          out.push(',');
        }
        write_canonical(item, out);
      }
      out.push(']');
    }
    Value::Object(map) => {
      out.push('{');
      let mut keys: Vec<&String> = map.keys().collect();
      keys.sort();
      for (index, key) in keys.iter().enumerate() {
        if index > 0 {
          out.push(',');
        }
        out.push_str(&ascii_json_string(key));
        out.push(':');
        write_canonical(&map[*key], out);
      }
      out.push('}');
    }
  }
}

fn canonical(value: &Value) -> String {
  let mut out = String::new();
  write_canonical(value, &mut out);
  out.push('\n');
  out
}

fn main() {
  let Some(path) = env::args().nth(1) else {
    eprintln!("usage: manifest-tamper MANIFEST");
    exit(2);
  };
  let raw = fs::read(&path).expect("read manifest");
  let mut document: Value = serde_json::from_slice(&raw).expect("manifest is JSON");
  let payload = document.get_mut("payload").expect("manifest has a payload");
  let commit = payload
    .get("commit")
    .and_then(Value::as_str)
    .expect("payload has a commit")
    .to_owned();
  payload["commit"] = Value::String("0".repeat(commit.len()));
  let payload_text = canonical(payload);
  let digest = Sha256::digest(payload_text.as_bytes());
  let hex = digest
    .iter()
    .fold(String::with_capacity(digest.len() * 2), |mut out, byte| {
      let _ = write!(out, "{byte:02x}");
      out
    });
  document["sha256"] = Value::String(hex);
  fs::write(&path, canonical(&document)).expect("write tampered manifest");
}
