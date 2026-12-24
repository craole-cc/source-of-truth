//! Ignored host integration for verified archive, fresh preparation, session startup, and teardown.
//!
//! The fixture uses only synthetic public/private markers and a pinned local runtime. Passing it does
//! not authenticate the runtime or establish host-secret or same-user isolation.

use {
  super::{
    broker::{
      PublicMcpBroker,
      PublicMcpBrokerConfig,
    },
    public_generation::{
      PublicArchiveSpec,
      PublicVerifierRuntime,
      VerifiedPublicArchive,
      run_bounded_public_process,
    },
    public_session_client::PublicMcpSession,
    public_session_config::{
      BoundPublicSessionConfig,
      PublicServingRuntime,
      PublicServingRuntimePaths,
    },
    public_session_owner::ReapStatus,
    public_session_prepare,
  },
  crate::__internal::prelude::*,
};

#[tokio::test]
#[ignore = "host integration: pinned Basic Memory/model and unprivileged user namespaces required"]
#[allow(clippy::too_many_lines)]
async fn fresh_public_preparation_binds_verified_archive_and_serves_only_public_fixture() {
  if let Err(error) = public_session_prepare::locate_preparation_bin() {
    panic!("{error}");
  }
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
  let base = fixture_base("preparation");
  let Some(fixture) = build_fixture(&base, &root, false).await else {
    return;
  };
  let path = |name: &str| -> PathBuf {
    PathBuf::from(
      fixture
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("missing fixture field {name}")),
    )
  };
  let runtime_python = path("runtime_python");
  let git = path("git");
  let verifier_home = base.join("verifier-home");
  create_dir(&verifier_home).expect("create private verifier home");
  let archive = VerifiedPublicArchive::verify(
    PublicArchiveSpec::explicit(
      path("repository"),
      fixture["commit"].as_str().expect("commit").to_owned(),
      "library".to_owned(),
      path("source"),
      path("mirror"),
      path("manifest"),
    )
    .expect("explicit public archive"),
    PublicVerifierRuntime::explicit(
      path("verifier_python"),
      path("resource_root"),
      git,
      verifier_home,
      Duration::from_secs(30),
    )
    .expect("explicit archive verifier runtime"),
  )
  .await
  .expect("verify synthetic public archive");
  let serving_runtime = PublicServingRuntime::explicit(PublicServingRuntimePaths {
    resource_root: path("resource_root"),
    runtime_python,
    unshare: path("unshare"),
    bubblewrap: path("bubblewrap"),
    basic_memory: path("basic_memory"),
    model_cache: path("model_cache"),
    mount_executable: path("mount"),
    umount_executable: path("umount"),
    closure_manifest: path("closure"),
    public_mirror: path("mirror"),
    state_root: path("state"),
    config_path: path("config"),
  })
  .expect("explicit serving runtime");
  let prepared = public_session_prepare::prepare(&archive, &serving_runtime, Instant::now() + Duration::from_secs(600))
    .await
    .expect("prepare a fresh private Basic Memory index");
  let catalog: Value = serde_json::from_slice(&read(path("state").join("skill-catalog.json")).expect("read catalog"))
    .expect("catalog is JSON");
  assert_eq!(catalog[0]["id"], "skill-synthetic");
  assert_eq!(catalog[0]["source_record"]["visibility"], "public");
  assert!(
    !catalog
      .to_string()
      .contains(fixture["private_marker"].as_str().expect("private marker"))
  );

  let manifest_path = path("manifest");
  let manifest_bytes = read(&manifest_path).expect("read fixture-owned manifest");
  let mut changed = manifest_bytes.clone();
  changed.push(b' ');
  write(&manifest_path, changed).expect("tamper test-owned manifest");
  assert!(
    archive.revalidate().await.is_err(),
    "manifest tampering must invalidate the verified archive"
  );
  write(&manifest_path, manifest_bytes).expect("restore fixture-owned manifest");
  archive
    .revalidate()
    .await
    .expect("restored manifest matches pinned commit");

  let config = BoundPublicSessionConfig::bind(&archive, serving_runtime, prepared)
    .await
    .expect("bind config to verified archive and prepared state");
  let (listing, captured, prefixes) = super::skills::public_protocol_result(
    &path("source"),
    &config.skill_catalog(),
    &config.bundle_catalog(),
    fixture["commit"].as_str().expect("fixture commit"),
    "skills/list",
    None,
  )
  .expect("construct public skill listing from the prepared catalogs");
  archive
    .verify_public_entries_with_prefixes(&captured, &prefixes)
    .await
    .expect("verify all public skill resources and their inventories against Git");
  assert!(
    listing.to_string().contains("synthetic/SKILL.md"),
    "public listing: {listing}"
  );
  let installed = config.write_config().await.expect("write fixed serving config");
  let mut session =
    match PublicMcpSession::start(installed.supervisor_inputs(), Instant::now() + Duration::from_secs(30)) {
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
        panic!("public MCP startup failed: {message}; cleanup={cleanup:?}");
      }
    };
  let public_marker = fixture["public_marker"].as_str().expect("public marker");
  let private_marker = fixture["private_marker"].as_str().expect("private marker");
  let search = session.call_tool(
    "bm_search",
    &json!({"query": public_marker, "project": "sot-public", "mode": "text", "page_size": 10, "output_format": "json"}),
    Instant::now() + Duration::from_secs(60),
  );
  let private_read = session.call_tool(
    "bm_read",
    &json!({"identifier":"skills/private-companion.md", "project":"sot-public"}),
    Instant::now() + Duration::from_secs(30),
  );
  let cleanup = session.stop_before(Instant::now() + Duration::from_secs(15));
  if cleanup
    .as_ref()
    .is_ok_and(|outcome| outcome.reap_status != ReapStatus::Unconfirmed)
  {
    remove_dir_all(&base).expect("remove fixture only after confirmed teardown");
  }
  let cleanup = cleanup.expect("confirm supervisor teardown");
  assert_eq!(cleanup.reap_status, ReapStatus::Reaped, "{cleanup:?}");
  let search = search.expect("search the dedicated public project");
  assert!(search.to_string().contains(public_marker));
  assert!(!search.to_string().contains(private_marker));
  assert!(
    private_read.is_err(),
    "private companion must not be exposed by the public session"
  );

  exercise_broker_fixture(&root).await;
}

#[expect(
  clippy::too_many_lines,
  reason = "Keep preparation, verification, and teardown in one fixture flow"
)]
async fn exercise_broker_fixture(root: &Path) {
  let broker_base = fixture_base("broker");
  let Some(fixture) = build_fixture(&broker_base, root, true).await else {
    return;
  };
  let refreshed_fixture = &fixture["refresh"];
  let first_public_source = fixture_public_source(&fixture);
  let second_public_source = fixture_public_source(refreshed_fixture);
  assert_ne!(
    fixture_string(&fixture, "commit"),
    fixture_string(refreshed_fixture, "commit")
  );
  assert_ne!(first_public_source, second_public_source);

  let verifier_home = broker_base.join("verifier-home");
  create_dir(&verifier_home).expect("create empty public broker verifier home");
  let broker_config = fixture_broker_config(&fixture, &verifier_home);
  let mut reconnect_config = fixture_broker_config(&fixture, &verifier_home);
  reconnect_config.serving.state_root = broker_base.join("reconnect-state");
  reconnect_config.serving.config_path = reconnect_config
    .serving
    .config_path
    .with_file_name("reconnect-runtime.json");
  DirBuilder::new()
    .mode(0o700)
    .create(&reconnect_config.serving.state_root)
    .expect("create fresh private reconnect state");
  let mut refresh_config = fixture_broker_config(refreshed_fixture, &verifier_home);
  let mut broker = match PublicMcpBroker::start(broker_config).await {
    Ok(broker) => broker,
    Err(mut error) => {
      let message = error.message().to_owned();
      let cleanup = error.stop_before(Instant::now() + Duration::from_secs(20)).await;
      if cleanup.is_ok() {
        remove_dir_all(&broker_base).expect("remove broker fixture after confirmed startup cleanup");
      }
      panic!("public broker start failed: {message}; cleanup={cleanup:?}");
    }
  };
  let client_path = broker.client_path().to_path_buf();
  let observed = async {
    let tampered = fixture_tampered_exchange(&client_path, &fixture_path(&fixture, "manifest")).await?;
    let tampered_resource = fixture_tampered_resource_exchange(&client_path, &fixture).await?;
    let initial = fixture_exchange(&client_path, &fixture).await?;

    if configuration::env_os("PHASE5_CLIENT_TRIALS").is_some() {
      let mut trial = TokioCommand::new("python3");
      trial
        .arg(root.join("tests/phase5-client-trials.py"))
        .arg(&client_path)
        .arg(fixture_string(&fixture, "commit"));
      let result = run_bounded_public_process(trial, Instant::now() + Duration::from_secs(750), b"")
        .await
        .map_err(|error| format!("run isolated client trials: {error}"))?;
      println!("{}", String::from_utf8_lossy(&result.stdout));
      if !result.status.success() {
        return Err(format!(
          "isolated client trial harness failed: {}",
          String::from_utf8_lossy(&result.stderr)
        ));
      }
    }

    reconnect_config.deadline = Instant::now() + Duration::from_secs(600);
    broker
      .reconnect(reconnect_config)
      .await
      .map_err(|error| format!("reconnect public generation A: {error}"))?;
    if broker.client_path() != client_path {
      return Err("reconnect changed the generated client path".to_owned());
    }
    let reconnected = fixture_exchange(&client_path, &fixture).await?;

    refresh_config.deadline = Instant::now() + Duration::from_secs(600);
    broker
      .refresh(refresh_config)
      .await
      .map_err(|error| format!("refresh to public generation B: {error}"))?;
    if broker.client_path() != client_path {
      return Err("refresh changed the generated client path".to_owned());
    }
    let refreshed = fixture_exchange(&client_path, refreshed_fixture).await?;
    Ok((tampered, tampered_resource, initial, reconnected, refreshed))
  }
  .await;
  if let Err(error) = broker.shutdown(Instant::now() + Duration::from_secs(20)).await {
    panic!(
      "public broker shutdown was not confirmed: {error}. Retained fixture at {}",
      broker_base.display()
    );
  }
  remove_dir_all(&broker_base).expect("remove broker fixture after confirmed shutdown");

  let (tampered, tampered_resource, initial, reconnected, refreshed) =
    observed.expect("complete the public broker exchanges and transitions");
  assert!(tampered.first().is_some_and(|response| response.get("error").is_some()));
  assert!(
    tampered_resource
      .first()
      .is_some_and(|response| response.get("error").is_some())
  );
  assert!(
    !tampered_resource
      .iter()
      .any(|response| response.to_string().contains("TAMPERED_SIDECAR"))
  );
  assert_fixture_exchange(&initial, &fixture, &first_public_source);
  assert_fixture_exchange(&reconnected, &fixture, &first_public_source);
  assert_fixture_exchange(&refreshed, refreshed_fixture, &second_public_source);
  for response in refreshed {
    let response = response.to_string();
    assert!(!response.contains(fixture_string(&fixture, "public_marker")));
    assert!(!response.contains(fixture_string(&fixture, "private_marker")));
  }
}

fn fixture_public_source(fixture: &Value) -> String {
  read_to_string(fixture_path(fixture, "source").join("public/synthetic-public-note.md"))
    .expect("read fixture public source before teardown")
}

fn fixture_broker_config(fixture: &Value, verifier_home: &Path) -> PublicMcpBrokerConfig {
  let broker_path = |name: &str| fixture_path(fixture, name);
  PublicMcpBrokerConfig {
    broker_state_dir: broker_path("broker_state"),
    archive: PublicArchiveSpec::explicit(
      broker_path("repository"),
      fixture_string(fixture, "commit").to_owned(),
      "library".to_owned(),
      broker_path("source"),
      broker_path("mirror"),
      broker_path("manifest"),
    )
    .expect("explicit public broker archive"),
    verifier: PublicVerifierRuntime::explicit(
      broker_path("verifier_python"),
      broker_path("resource_root"),
      broker_path("git"),
      verifier_home.to_path_buf(),
      Duration::from_secs(30),
    )
    .expect("explicit public broker verifier"),
    serving: PublicServingRuntimePaths {
      resource_root: broker_path("resource_root"),
      runtime_python: broker_path("runtime_python"),
      unshare: broker_path("unshare"),
      bubblewrap: broker_path("bubblewrap"),
      basic_memory: broker_path("basic_memory"),
      model_cache: broker_path("model_cache"),
      mount_executable: broker_path("mount"),
      umount_executable: broker_path("umount"),
      closure_manifest: broker_path("closure"),
      public_mirror: broker_path("mirror"),
      state_root: broker_path("state"),
      config_path: broker_path("config"),
    },
    deadline: Instant::now() + Duration::from_secs(600),
  }
}

async fn fixture_tampered_exchange(client: &Path, manifest: &Path) -> StdResult<Vec<Value>, String> {
  let original = read(manifest).map_err(|error| format!("read broker fixture manifest: {error}"))?;
  let mut changed = original.clone();
  changed.push(b' ');
  write(manifest, changed).map_err(|error| format!("tamper synthetic broker manifest: {error}"))?;
  let responses = invoke_stdio_client_async(
    client.to_path_buf(),
    vec![json!({
      "jsonrpc":"2.0",
      "id":1,
      "method":"tools/call",
      "params":{"name":"bm_search","arguments":{"query":"must fail while manifest is changed"}}
    })],
  )
  .await;
  write(manifest, original).map_err(|error| format!("restore broker fixture manifest: {error}"))?;
  responses
}

async fn fixture_tampered_resource_exchange(client: &Path, fixture: &Value) -> StdResult<Vec<Value>, String> {
  let sidecar = fixture_path(fixture, "source").join("public/skills/synthetic-bundle/references/guide.md");
  let original = read(&sidecar).map_err(|error| format!("read synthetic sidecar: {error}"))?;
  write(&sidecar, b"TAMPERED_SIDECAR").map_err(|error| format!("tamper synthetic sidecar: {error}"))?;
  let response = invoke_stdio_client_async(
    client.to_path_buf(),
    vec![json!({
      "jsonrpc":"2.0","id":1,"method":"resources/read",
    "params":{"uri":format!("skill://{}/synthetic-bundle/references/guide.md", fixture_string(fixture, "commit"))}
    })],
  )
  .await;
  write(sidecar, original).map_err(|error| format!("restore synthetic sidecar: {error}"))?;
  response
}

async fn fixture_exchange(client_path: &Path, fixture: &Value) -> StdResult<Vec<Value>, String> {
  let public_marker = fixture_string(fixture, "public_marker");
  let private_marker = fixture_string(fixture, "private_marker");
  invoke_stdio_client_async(
    client_path.to_path_buf(),
    vec![
      json!({
        "jsonrpc":"2.0",
        "id":1,
        "method":"initialize",
        "params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}
      }),
      json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
      json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"bm_search","arguments":{"query":public_marker}}}),
      json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"bm_search","arguments":{"query":private_marker}}}),
      json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/synthetic-public-note.md"}}}),
      json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"private/skills/private-companion.md"}}}),
      json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"rules_select","arguments":{"project":configuration::APP_SLUG,"language":"rust"}}}),
      json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"skills_select","arguments":{"id":"skill-synthetic"}}}),
      json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/synthetic.md","exact_source":true,"expected_snapshot_commit":fixture_string(fixture,"commit")}}}),
      json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/synthetic.md","exact_source":true,"expected_snapshot_commit":"stale"}}}),
      json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"skills_select","arguments":{"visibility":"private"}}}),
      json!({"jsonrpc":"2.0","id":12,"method":"skills/list","params":{}}),
      json!({"jsonrpc":"2.0","id":13,"method":"resources/read","params":{"uri":format!("skill://{}/synthetic/SKILL.md", fixture_string(fixture,"commit"))}}),
      json!({"jsonrpc":"2.0","id":14,"method":"resources/read","params":{"uri":"skill://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/synthetic/SKILL.md"}}),
      json!({"jsonrpc":"2.0","id":15,"method":"resources/read","params":{"uri":format!("skill://{}/synthetic-bundle/references/guide.md", fixture_string(fixture,"commit"))}}),
      json!({"jsonrpc":"2.0","id":16,"method":"skills/get","params":{"uri":format!("skill://{}/synthetic-bundle/SKILL.md", fixture_string(fixture,"commit"))}}),
      json!({"jsonrpc":"2.0","id":17,"method":"resources/list","params":{}}),
      json!({"jsonrpc":"2.0","id":18,"method":"resources/read","params":{"uri":format!("skill://{}/synthetic-bundle/SKILL.md", fixture_string(fixture,"commit")),"visibility":"private"}}),
      json!({"jsonrpc":"2.0","id":19,"method":"resources/read","params":{"uri":format!("skill://{}/synthetic-bundle/%2e%2e/private.md", fixture_string(fixture,"commit"))}}),
      json!({"jsonrpc":"2.0","id":20,"method":"tools/call","params":{"name":"bm_search","arguments":{"query":"Synthetic sidecar content"}}}),
      json!({"jsonrpc":"2.0","id":21,"method":"tools/call","params":{"name":"rules_select","arguments":{"project":"another-project","language":"rust"}}}),
      json!({"jsonrpc":"2.0","id":22,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/rules/synthetic.md","exact_source":true,"expected_snapshot_commit":fixture_string(fixture,"commit")}}}),
    ],
  )
  .await
}

fn assert_fixture_exchange(responses: &[Value], fixture: &Value, public_source: &str) {
  let commit = fixture_string(fixture, "commit");
  let public_marker = fixture_string(fixture, "public_marker");
  let private_marker = fixture_string(fixture, "private_marker");
  let by_id = |id| {
    responses
      .iter()
      .find(|response| response.get("id") == Some(&json!(id)))
      .unwrap()
  };
  let tool_names: Vec<_> = by_id(2)
    .pointer("/result/tools")
    .and_then(Value::as_array)
    .expect("public tools list")
    .iter()
    .filter_map(|tool| tool.get("name").and_then(Value::as_str))
    .collect();
  assert_eq!(
    tool_names,
    ["bm_read", "bm_search", "rules_select", "skills_select"]
  );
  assert!(by_id(3).get("result").is_some(), "verified public search succeeds");
  assert!(by_id(3).to_string().contains(public_marker));
  assert!(!by_id(3).to_string().contains(private_marker));
  assert!(assert_fixture_public_search(by_id(3), public_source, commit) > 0);
  assert!(!by_id(4).to_string().contains(private_marker));
  if by_id(4).get("result").is_some() {
    assert_fixture_public_search(by_id(4), public_source, commit);
  } else {
    assert!(
      by_id(4).get("error").is_some(),
      "unrecognized private query result fails closed"
    );
  }
  assert!(by_id(5).get("result").is_some(), "verified public read succeeds");
  assert!(by_id(5).to_string().contains(public_marker));
  assert!(!by_id(5).to_string().contains(private_marker));
  assert_fixture_source_read(by_id(5), public_source, commit);
  assert!(
    by_id(6).get("error").is_some(),
    "private path is denied without fallback"
  );
  assert_eq!(
    by_id(7)["result"]["structuredContent"]["rules"][0]["id"],
    "rule-synthetic"
  );
  assert_eq!(by_id(7)["result"]["structuredContent"]["snapshot_commit"], commit);
  assert_eq!(
    by_id(8)["result"]["structuredContent"]["skills"][0]["id"],
    "skill-synthetic"
  );
  assert_eq!(by_id(8)["result"]["structuredContent"]["snapshot_commit"], commit);
  assert!(!by_id(8).to_string().contains(private_marker));
  assert!(by_id(9).to_string().contains("Synthetic skill body."));
  assert!(!by_id(9).to_string().contains(private_marker));
  assert!(by_id(10).get("error").is_some(), "stale skill reads must fail");
  assert!(by_id(11).get("error").is_some(), "visibility overrides must fail");
  assert!(
    by_id(12).to_string().contains("synthetic/SKILL.md"),
    "public skills/list response: {}",
    by_id(12)
  );
  assert!(by_id(13).to_string().contains("Synthetic skill body."));
  assert!(!by_id(13).to_string().contains(private_marker));
  assert!(
    by_id(14).to_string().contains("stale snapshot"),
    "stale resource URI must fail"
  );
  assert!(by_id(15).to_string().contains("Synthetic sidecar content."));
  assert!(!by_id(15).to_string().contains(private_marker));
  assert!(by_id(16).to_string().contains("synthetic-bundle/SKILL.md"));
  assert!(by_id(17).to_string().contains("synthetic-bundle/references/guide.md"));
  assert!(by_id(18).get("error").is_some());
  assert!(by_id(19).get("error").is_some());
  assert!(by_id(20).get("result").is_some(), "sidecar search must complete");
  assert!(!by_id(20).to_string().contains("Synthetic sidecar content"));
  assert!(
    by_id(21)["result"]["structuredContent"]["rules"]
      .as_array()
      .is_some_and(Vec::is_empty)
  );
  assert!(by_id(22).to_string().contains("Synthetic rule body."));
}

fn fixture_base(label: &str) -> PathBuf {
  Path::new("/var/tmp").join(format!(
    "sot public {label} e2e {} {}",
    id(),
    SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_nanos()
  ))
}

async fn build_fixture(base: &Path, root: &Path, include_refresh: bool) -> Option<Value> {
  create_dir_all(base).expect("create test-owned fixture root");
  let python = split_paths(&configuration::external_os("PATH").expect("PATH"))
    .map(|directory| directory.join("python3"))
    .find_map(|path| path.canonicalize().ok().filter(|path| path.is_file()))
    .expect("find Python");
  let output_path = base.join("inputs.json");
  let mut command = TokioCommand::new(python);
  command
    .args(["-B", "-W", "error"])
    .arg(root.join("tests/prepare-public-session-preparation-fixture.py"))
    .arg("--base")
    .arg(base)
    .arg("--output")
    .arg(&output_path);
  if include_refresh {
    command.arg("--include-refresh");
  }
  let output = run_bounded_public_process(command, Instant::now() + Duration::from_secs(180), &[])
    .await
    .unwrap_or_else(|error| {
      panic!(
        "fixture builder did not complete: {error}. Retained fixture at {}",
        base.display()
      )
    });
  if output.status.code() == Some(77) {
    eprintln!(
      "SKIP: {}{}",
      String::from_utf8_lossy(&output.stdout),
      String::from_utf8_lossy(&output.stderr)
    );
    remove_dir_all(base).expect("remove fixture after unsupported namespace preflight");
    return None;
  }
  if !output.status.success() {
    let detail = format!(
      "fixture builder failed ({}): {}{}",
      output.status,
      String::from_utf8_lossy(&output.stdout),
      String::from_utf8_lossy(&output.stderr)
    );
    panic!("{detail}. Retained fixture at {}", base.display());
  }
  Some(serde_json::from_slice(&read(&output_path).expect("read fixture inputs")).expect("parse fixture inputs"))
}

fn fixture_path(fixture: &Value, name: &str) -> PathBuf {
  PathBuf::from(fixture_string(fixture, name))
}

fn fixture_string<'a>(fixture: &'a Value, name: &str) -> &'a str {
  fixture
    .get(name)
    .and_then(Value::as_str)
    .unwrap_or_else(|| panic!("missing fixture field {name}"))
}

fn assert_fixture_public_search(response: &Value, source: &str, commit: &str) -> usize {
  let entries = response
    .pointer("/result/structuredContent/results")
    .and_then(Value::as_array)
    .expect("structured public search entries");
  for entry in entries {
    assert_eq!(
      entry.get("file_path").and_then(Value::as_str),
      Some("public/synthetic-public-note.md")
    );
    assert_eq!(entry.get("source_text").and_then(Value::as_str), Some(source));
    assert_eq!(entry.get("snapshot_commit").and_then(Value::as_str), Some(commit));
  }
  entries.len()
}

fn assert_fixture_source_read(response: &Value, source: &str, commit: &str) {
  let content = response
    .pointer("/result/content")
    .and_then(Value::as_array)
    .and_then(|content| content.first())
    .and_then(|block| block.get("text"))
    .and_then(Value::as_str)
    .expect("source read text body");
  assert_eq!(content, source);
  assert_eq!(
    response
      .pointer("/result/structuredContent/snapshot_commit")
      .and_then(Value::as_str),
    Some(commit)
  );
}

fn invoke_stdio_client(client: &Path, requests: &[Value]) -> StdResult<Vec<Value>, String> {
  let mut child = Command::new("timeout")
    .args(["--kill-after=5s", "90s"])
    .arg(client)
    .env(configuration::env_key("MCP_CONNECT_TIMEOUT"), "10")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(|error| format!("start generated stdio client: {error}"))?;
  let mut input = Vec::new();
  for request in requests {
    serde_json::to_writer(&mut input, request).map_err(|error| format!("encode stdio request: {error}"))?;
    input.push(b'\n');
  }
  child
    .stdin
    .take()
    .ok_or_else(|| "generated stdio client has no stdin".to_owned())?
    .write_all(&input)
    .map_err(|error| format!("write stdio requests: {error}"))?;
  let output = child
    .wait_with_output()
    .map_err(|error| format!("wait for generated stdio client: {error}"))?;
  if !output.status.success() {
    return Err(format!(
      "generated stdio client failed ({}): {}",
      output.status,
      String::from_utf8_lossy(&output.stderr)
    ));
  }
  output
    .stdout
    .split(|byte| *byte == b'\n')
    .filter(|line| !line.is_empty())
    .map(|line| serde_json::from_slice(line).map_err(|error| format!("invalid stdio response: {error}")))
    .collect()
}

async fn invoke_stdio_client_async(client: PathBuf, requests: Vec<Value>) -> StdResult<Vec<Value>, String> {
  tokio::task::spawn_blocking(move || invoke_stdio_client(&client, &requests))
    .await
    .map_err(|error| format!("stdio client worker failed: {error}"))?
}
