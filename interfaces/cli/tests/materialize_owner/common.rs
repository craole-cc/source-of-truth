use super::prelude::*;

pub struct SyntheticOwnerBroker {
  root: PathBuf,
  pub launcher: PathBuf,
  pub output_root: PathBuf,
}

impl SyntheticOwnerBroker {
  #[must_use]
  /// Creates private state and an executable protocol fixture owned by this test.
  ///
  /// # Panics
  /// Panics if the temporary files cannot be created or secured.
  pub fn new() -> Self {
    let timestamp = SystemTime::now()
      .duration_since(UNIX_EPOCH)
      .expect("system time follows Unix epoch")
      .as_nanos();
    let root = std::env::temp_dir().join(format!("cli-owner-e2e-{}-{timestamp}", std::process::id()));
    fs::create_dir(&root).expect("create isolated synthetic fixture");
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).expect("secure synthetic fixture directory");
    let output_root = root.join("materialized");
    fs::create_dir(&output_root).expect("create isolated materialization parent");
    fs::set_permissions(&output_root, fs::Permissions::from_mode(0o700)).expect("secure output parent");

    let launcher = root.join("synthetic-owner-broker.sh");
    fs::write(&launcher, synthetic_owner_broker_script()).expect("write synthetic owner broker");
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700)).expect("make synthetic broker executable");

    Self {
      root,
      launcher,
      output_root,
    }
  }
}

impl Default for SyntheticOwnerBroker {
  fn default() -> Self {
    Self::new()
  }
}

impl Drop for SyntheticOwnerBroker {
  fn drop(&mut self) {
    fs::remove_dir_all(&self.root).expect("remove only the owned synthetic fixture");
  }
}

const fn synthetic_owner_broker_script() -> &'static str {
  r#"#!/bin/sh
commit=cccccccccccccccccccccccccccccccccccccccc
text_internal_root='---\nname: staff-bundle\ndescription: Synthetic internal bundle.\nmetadata:\n  sot: '\''{\"id\":\"skill-staff-bundle\",\"visibility\":\"internal\",\"lifecycle\":\"active\",\"status\":\"active\"}'\''\n---\n\nSynthetic internal bundle body.\n'
text_internal_sidecar='Synthetic internal bundle sidecar.\n'
text_private_root='---\nname: account-bundle\ndescription: Synthetic private bundle.\nmetadata:\n  sot: '\''{\"id\":\"skill-account-bundle\",\"visibility\":\"private\",\"lifecycle\":\"active\",\"status\":\"active\"}'\''\n---\n\nSynthetic private bundle body.\n'
text_private_sidecar='Synthetic private bundle sidecar.\n'
while IFS= read -r line || [ -n "$line" ]; do
  id=$(printf '%s' "$line" | grep -m 1 -o '"id":[0-9]*' | cut -d: -f2)
  [ -n "$id" ] || continue
  method=$(printf '%s' "$line" | grep -m 1 -o '"method":"[^"]*"' | cut -d'"' -f4)
  case "$method" in
    initialize)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2024-11-05","capabilities":{},"serverInfo":{"name":"synthetic-owner","version":"1"}}}\n' "$id" ;;
    tools/list)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"bm_search"},{"name":"bm_read"}]}}\n' "$id" ;;
    tools/call)
      visibility=$(printf '%s' "$line" | grep -m 1 -o '"visibility":"[^"]*"' | cut -d'"' -f4)
      case "$visibility" in
        internal) name=staff-bundle; body='Synthetic internal bundle body.\n'; sidecar='Synthetic internal bundle sidecar.\n' ;;
        private) name=account-bundle; body='Synthetic private bundle body.\n'; sidecar='Synthetic private bundle sidecar.\n' ;;
        *) continue ;;
      esac
      metadata="{\"id\":\"skill-$name\",\"visibility\":\"$visibility\",\"lifecycle\":\"active\",\"status\":\"active\"}"
      root=$(printf -- "---\nname: %s\ndescription: Synthetic %s bundle.\nmetadata:\n  sot: '%s'\n---\n\n%b" "$name" "$visibility" "$metadata" "$body"; printf x)
      root=${root%x}
      root_digest=$(printf '%s' "$root" | sha256sum | cut -d' ' -f1)
      root_size=$(printf '%s' "$root" | wc -c | tr -d ' ')
      sidecar_digest=$(printf '%b' "$sidecar" | sha256sum | cut -d' ' -f1)
      sidecar_size=$(printf '%b' "$sidecar" | wc -c | tr -d ' ')
      escaped_metadata=$(printf '%s' "$metadata" | sed 's/\\/\\\\/g; s/"/\\"/g')
      printf '{"jsonrpc":"2.0","id":%s,"result":{"structuredContent":{"snapshot_commit":"%s","skills":[{"id":"skill-%s","uri":"owner-skill://%s/%s/%s/SKILL.md","frontmatter":{"name":"%s","description":"Synthetic %s bundle.","metadata":{"sot":"%s"}},"resources":[{"uri":"owner-skill://%s/%s/%s/SKILL.md","size":%s,"digest":"sha256:%s"},{"uri":"owner-skill://%s/%s/%s/references/guide.md","size":%s,"digest":"sha256:%s"}]}]}}}\n' "$id" "$commit" "$name" "$commit" "$visibility" "$name" "$name" "$visibility" "$escaped_metadata" "$commit" "$visibility" "$name" "$root_size" "$root_digest" "$commit" "$visibility" "$name" "$sidecar_size" "$sidecar_digest" ;;
    resources/read)
      uri=$(printf '%s' "$line" | grep -m 1 -o '"uri":"[^"]*"' | cut -d'"' -f4)
      case "$uri" in
        "owner-skill://$commit/internal/staff-bundle/SKILL.md") text=$text_internal_root ;;
        "owner-skill://$commit/internal/staff-bundle/references/guide.md") text=$text_internal_sidecar ;;
        "owner-skill://$commit/private/account-bundle/SKILL.md") text=$text_private_root ;;
        "owner-skill://$commit/private/account-bundle/references/guide.md") text=$text_private_sidecar ;;
        *) continue ;;
      esac
      printf '{"jsonrpc":"2.0","id":%s,"result":{"contents":[{"uri":"%s","text":"%s"}]}}\n' "$id" "$uri" "$text" ;;
  esac
done
"#
}
