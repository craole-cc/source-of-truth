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
    let root = std::env::temp_dir().join(format!("sot-cli-owner-e2e-{}-{timestamp}", std::process::id()));
    fs::create_dir(&root).expect("create isolated synthetic fixture");
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).expect("secure synthetic fixture directory");
    let output_root = root.join("materialized");
    fs::create_dir(&output_root).expect("create isolated materialization parent");
    fs::set_permissions(&output_root, fs::Permissions::from_mode(0o700)).expect("secure output parent");

    let launcher = root.join("synthetic-owner-broker.py");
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
  r##"#!/usr/bin/env python3
import hashlib
import json
import sys

COMMIT = "cccccccccccccccccccccccccccccccccccccccc"
SKILLS = {
    "internal": ("staff-bundle", "Synthetic internal bundle body.\n", "Synthetic internal bundle sidecar.\n"),
    "private": ("account-bundle", "Synthetic private bundle body.\n", "Synthetic private bundle sidecar.\n"),
}
resources = {}

def selected_bundle(visibility):
    name, body, sidecar = SKILLS[visibility]
    metadata = json.dumps({
        "id": "skill-" + name,
        "visibility": visibility,
        "lifecycle": "active",
        "status": "active",
    }, separators=(",", ":"))
    frontmatter = {
        "name": name,
        "description": "Synthetic " + visibility + " bundle.",
        "metadata": {"sot": metadata},
    }
    manifest = []
    root = f"---\nname: {name}\ndescription: Synthetic {visibility} bundle.\nmetadata:\n  sot: '{metadata}'\n---\n\n{body}"
    for path, text in (("SKILL.md", root), ("references/guide.md", sidecar)):
        uri = f"owner-skill://{COMMIT}/{visibility}/{name}/{path}"
        content = text.encode("utf-8")
        resources[uri] = text
        manifest.append({
            "uri": uri,
            "size": len(content),
            "digest": "sha256:" + hashlib.sha256(content).hexdigest(),
        })
    return {
        "structuredContent": {
            "snapshot_commit": COMMIT,
            "skills": [{
                "id": "skill-" + name,
                "uri": manifest[0]["uri"],
                "frontmatter": frontmatter,
                "resources": manifest,
            }],
        },
    }

for line in sys.stdin:
    request = json.loads(line)
    if "id" not in request:
        continue
    method = request.get("method")
    if method == "initialize":
        result = {"protocolVersion": "2024-11-05", "capabilities": {}, "serverInfo": {"name": "synthetic-owner", "version": "1"}}
    elif method == "tools/list":
        result = {"tools": [{"name": "bm_search"}, {"name": "bm_read"}]}
    elif method == "tools/call":
        arguments = request["params"]["arguments"]
        result = selected_bundle(arguments["visibility"])
    elif method == "resources/read":
        uri = request["params"]["uri"]
        result = {"contents": [{"uri": uri, "text": resources[uri]}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
"##
}
