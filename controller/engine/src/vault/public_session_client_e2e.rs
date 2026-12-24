//! Synthetic end-to-end coverage for the supervised public MCP client.
//!
//! The fixture exercises the Rust owner, real supervisor, transport, and public MCP client against a fake unshare
//! executable and a synthetic MCP server. It does not establish a production launcher or an isolation boundary.

use crate::{
  __internal::prelude::*,
  vault::{
    public_session_client::PublicMcpSession,
    public_session_owner::{
      ReapStatus,
      SupervisorInputs,
    },
  },
};

const PUBLIC_BODY: &str = "PUBLIC_CANARY_7F31: synthetic public note";
const PRIVATE_BODY: &str = "PRIVATE_CANARY_A9D2: must stay outside the public session";

pub fn fixture() -> (SupervisorInputs, PathBuf, PathBuf) {
  let base = temp_dir().join(format!(
    "sot public client e2e {} {}",
    id(),
    SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_nanos()
  ));
  create_dir_all(&base).expect("create fixture root");
  let public_root = base.join("generation with spaces/library");
  let public_dir = public_root.join("public/memory");
  let private_dir = public_root.join("private/memory");
  create_dir_all(&public_dir).expect("create public fixture tree");
  create_dir_all(&private_dir).expect("create private fixture tree");
  write(public_dir.join("canary.md"), PUBLIC_BODY).expect("write public canary");
  let skill_dir = public_root.join("public/skills");
  create_dir_all(&skill_dir).expect("create public skill fixture tree");
  write(
    skill_dir.join("check-email.md"),
    "---\nid: skill-check-email\ntype: skill\ntitle: Check Email\ncreated: 2025-01-01\nmodified: 2025-01-01\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: active\nstatus: active\ndescription: Read mail safely.\ntools: []\nagents: []\nsecrets: []\nversion: 1\n---\n\nRead the verified public workflow.\n",
  )
  .expect("write public skill canary");
  write(private_dir.join("canary.md"), PRIVATE_BODY).expect("write private canary");

  let config = base.join("public config.json");
  let calls = base.join("mcp-calls.jsonl");
  let config_bytes = serde_json::to_vec(&json!({
    "public_root": public_root,
    "calls": calls,
  }))
  .expect("encode fixture configuration");
  write(&config, config_bytes).expect("write fixture configuration");
  let fixtures = crate::vault::process_entry::locate_sibling_bin("sot-supervisor-fixtures")
    .expect("locate fixtures bin");
  let install = |name: &str| {
    let target = base.join(name);
    std::fs::hard_link(&fixtures, &target)
      .or_else(|_| std::fs::copy(&fixtures, &target).map(|_| ()))
      .expect("install fixture role");
    target
  };
  let helper = install("helper-mcp-canary");
  let unshare = install("fake-unshare");
  let supervisor =
    crate::vault::process_entry::locate_sibling_bin("public-session-supervisor")
      .expect("locate supervisor bin");

  let inputs = SupervisorInputs {
    supervisor,
    supervisor_prefix: Vec::new(),
    unshare,
    helper,
    config,
  };
  (inputs, base, calls)
}

#[test]
fn supervised_public_mcp_client_reads_public_canaries_without_private_fallback() {
  let (inputs, base, calls) = fixture();
  let mut session = PublicMcpSession::start(inputs, Instant::now() + Duration::from_secs(10))
    .expect("start supervisor and complete MCP handshake");
  let search = session
    .call_tool(
      "bm_search",
      &json!({"query":"PUBLIC_CANARY_7F31"}),
      Instant::now() + Duration::from_secs(5),
    )
    .expect("search synthetic public content");
  assert_eq!(
    search
      .pointer("/structuredContent/results/0/file_path")
      .and_then(Value::as_str),
    Some("public/skills/check-email.md")
  );
  assert!(search.to_string().contains("PUBLIC_CANARY_7F31"));
  assert!(
    search.to_string().contains("PRIVATE_CANARY_FROM_SEARCH_SNIPPET"),
    "the MCP client preserves raw tool data; the broker owns manifest validation and sanitization"
  );

  let read = session
    .call_tool(
      "bm_read",
      &json!({"identifier":"public/memory/canary.md"}),
      Instant::now() + Duration::from_secs(5),
    )
    .expect("read synthetic public content");
  assert_eq!(read["content"][0]["text"], PUBLIC_BODY);
  assert!(
    session
      .call_tool(
        "bm_read",
        &json!({"identifier":"private/memory/canary.md"}),
        Instant::now() + Duration::from_secs(5),
      )
      .is_err(),
    "the synthetic public helper must reject private paths"
  );
  assert!(
    session
      .call_tool(
        "bm_read",
        &json!({"identifier":"../private/memory/canary.md"}),
        Instant::now() + Duration::from_secs(5),
      )
      .is_err(),
    "the synthetic public helper must reject traversal outside its mounted root"
  );
  assert!(
    session
      .call_tool("bm_write", &json!({}), Instant::now() + Duration::from_secs(1))
      .is_err(),
    "the public MCP client does not forward unapproved tools"
  );

  let recorded = read_to_string(&calls).expect("read synthetic MCP call log");
  assert!(recorded.contains("bm_search"));
  assert!(recorded.contains("bm_read"));
  assert!(!recorded.contains("bm_write"), "rejected tools never reach the child");
  let cleanup = session
    .stop_before(Instant::now() + Duration::from_secs(10))
    .expect("observe supervisor cleanup");
  assert_eq!(cleanup.reap_status, ReapStatus::Reaped);
  remove_dir_all(base).expect("remove fixture owned by this test");
}

/// Runs the pinned helper, Basic Memory, model and Bubblewrap against a disposable Git fixture.
///
/// Run explicitly with:
/// `nix develop -c cargo test -p engine public_mcp_session_uses_pinned_basic_memory_fixture --lib -- --ignored
/// --nocapture`
#[test]
#[ignore = "host integration: pinned Basic Memory/model and unprivileged user namespaces required"]
#[allow(clippy::too_many_lines)] // Keep preparation, canary checks, and confirmed teardown in one host-fixture flow.
fn public_mcp_session_uses_pinned_basic_memory_fixture() {
  let base = Path::new("/var/tmp").join(format!(
    "sot rust public fixture {} {}",
    id(),
    SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_nanos()
  ));
  create_dir_all(&base).expect("create fixture root");
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
  let builder = root.join("tests/prepare-public-session-client-fixture.py");
  let python = split_paths(&configuration::external_os("PATH").expect("PATH"))
    .map(|directory| directory.join("python3"))
    .find_map(|path| path.canonicalize().ok().filter(|path| path.is_file()))
    .expect("find Nix development Python");
  let output_path = base.join("fixture-inputs.json");
  let output = Command::new("timeout")
    // The bounded preparation steps have a combined ceiling under 18 minutes; leave headroom so this guard does not
    // normally interrupt a subprocess group while the Python fixture is responsible for its cleanup.
    .args(["--kill-after=10s", "1200s"])
    .arg(python)
    .args(["-B", "-W", "error"])
    .arg(builder)
    .arg("--base")
    .arg(&base)
    .arg("--output")
    .arg(&output_path)
    .output()
    .expect("run bounded public fixture preparation");
  if output.status.code() == Some(77) {
    eprintln!(
      "SKIP: {}{}",
      String::from_utf8_lossy(&output.stdout),
      String::from_utf8_lossy(&output.stderr)
    );
    remove_dir_all(base).expect("remove fixture after unsupported namespace preflight");
    return;
  }
  if !output.status.success() {
    let detail = format!(
      "fixture preparation failed ({}): {}\n{}",
      output.status,
      String::from_utf8_lossy(&output.stdout),
      String::from_utf8_lossy(&output.stderr)
    );
    if matches!(output.status.code(), Some(124 | 137)) {
      eprintln!(
        "preserving timed-out fixture for safe process cleanup: {}",
        base.display()
      );
    } else {
      remove_dir_all(&base).expect("remove fixture after preparation failure");
    }
    panic!("{detail}");
  }
  let fixture: Value =
    serde_json::from_slice(&read(&output_path).expect("read fixture inputs")).expect("parse fixture inputs");
  let path = |name: &str| -> PathBuf {
    PathBuf::from(
      fixture
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("fixture input {name} is missing")),
    )
  };
  let mut session = match PublicMcpSession::start(
    SupervisorInputs {
      supervisor: crate::vault::process_entry::locate_sibling_bin("public-session-supervisor")
        .expect("locate supervisor bin"),
      supervisor_prefix: Vec::new(),
      unshare: path("unshare"),
      helper: crate::vault::process_entry::locate_sibling_bin("public-session-helper")
        .expect("locate helper bin"),
      config: path("config"),
    },
    Instant::now() + Duration::from_secs(300),
  ) {
    Ok(session) => session,
    Err(mut error) => {
      let message = error.message().to_owned();
      let cleanup = error.stop_before(Instant::now() + Duration::from_secs(15));
      if cleanup
        .as_ref()
        .is_ok_and(|outcome| outcome.reap_status != ReapStatus::Unconfirmed)
      {
        remove_dir_all(&base).expect("remove fixture after failed startup cleanup");
      }
      panic!("pinned public MCP session failed to start: {message}; cleanup={cleanup:?}");
    }
  };

  let public_marker = fixture
    .get("public_marker")
    .and_then(Value::as_str)
    .expect("public canary marker");
  let private_marker = fixture
    .get("private_marker")
    .and_then(Value::as_str)
    .expect("private canary marker");
  let deadline = Instant::now() + Duration::from_secs(300);
  let public_search = session.call_tool(
    "bm_search",
    &json!({
      "query": public_marker,
      "mode": "text",
      "project": "sot-public",
      "page_size": 10,
      "output_format": "json"
    }),
    deadline,
  );
  let private_search = session.call_tool(
    "bm_search",
    &json!({
      "query": private_marker,
      "mode": "text",
      "project": "sot-public",
      "page_size": 10,
      "output_format": "json"
    }),
    deadline,
  );
  let public_read = session.call_tool(
    "bm_read",
    &json!({"identifier":"synthetic-public-note.md","project":"sot-public"}),
    deadline,
  );
  let private_read = session.call_tool(
    "bm_read",
    &json!({"identifier":"private-companion.md","project":"sot-public"}),
    deadline,
  );
  let cleanup = session.stop_before(Instant::now() + Duration::from_secs(15));
  if cleanup
    .as_ref()
    .is_ok_and(|outcome| outcome.reap_status != ReapStatus::Unconfirmed)
  {
    remove_dir_all(&base).expect("remove fixture after confirmed teardown");
  }
  let cleanup = cleanup.expect("observe public session teardown");
  assert_eq!(cleanup.reap_status, ReapStatus::Reaped, "{cleanup:?}");

  let public_search = public_search.expect("public canary search");
  let public_search_text = public_search.to_string();
  assert!(public_search_text.contains(public_marker), "{public_search_text}");
  assert!(!public_search_text.contains(private_marker), "{public_search_text}");
  assert!(
    !public_search_text.contains("private-companion.md"),
    "{public_search_text}"
  );
  let private_search = private_search.expect("private canary search returns an empty public result");
  assert!(!private_search.to_string().contains(private_marker));
  assert!(!private_search.to_string().contains("private-companion.md"));
  let public_read = public_read.expect("read public canary");
  assert!(public_read.to_string().contains(public_marker));
  assert!(!public_read.to_string().contains(private_marker));
  assert!(
    private_read
      .as_ref()
      .is_err_and(|error| !error.contains(private_marker)),
    "private companion read unexpectedly succeeded: {private_read:?}"
  );
}
