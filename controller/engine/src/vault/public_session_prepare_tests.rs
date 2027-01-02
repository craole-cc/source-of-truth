//! In-process and fixture ports of `tests/test_public_session_prepare.py`.
//!
//! Subprocess cases mirror the committed lease-test pattern: the same test
//! function doubles as a child fixture when `PREPARE_CASE` names it, and
//! the parent mode spawns `current_exe --exact <name>` to isolate subreaper,
//! group-kill, and single-threaded handoff semantics.

use {
  super::*,
  std::{
    cell::RefCell,
    os::unix::process::ExitStatusExt as _,
    rc::Rc,
  },
};

const CASE_ENV: &str = "PREPARE_CASE";
const CASE_ROOT_ENV: &str = "PREPARE_CASE_ROOT";

fn fixture_mode(marker: &str) -> Option<PathBuf> {
  let active = configuration::env_os(CASE_ENV)?;
  if active.to_string_lossy() != marker {
    return None;
  }
  Some(PathBuf::from(
    configuration::env_os(CASE_ROOT_ENV).expect("fixture root"),
  ))
}

fn case_name(marker: &str) -> String {
  // Libtest names omit the crate prefix that `module_path!` includes.
  let module = module_path!();
  let module = module.split_once("::").map_or(module, |(_, rest)| rest);
  format!("{module}::{marker}")
}

fn spawn_case(marker: &str, root: &Path) -> std::process::Child {
  let name = case_name(marker);
  Command::new(std::env::current_exe().expect("test executable"))
    .args(["--exact", name.as_str(), "--nocapture"])
    .env(configuration::env_key(CASE_ENV), marker)
    .env(configuration::env_key(CASE_ROOT_ENV), root)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .expect("spawn case fixture")
}

fn wait_output(mut child: std::process::Child) -> std::process::Output {
  let deadline = Instant::now() + Duration::from_secs(8);
  loop {
    match child.try_wait() {
      Ok(Some(_)) => break,
      Ok(None) if Instant::now() >= deadline => {
        let _ = child.kill();
        let output = child.wait_with_output().expect("collect timed-out output");
        panic!(
          "case fixture exceeded its deadline; stdout={:?} stderr={:?}",
          String::from_utf8_lossy(&output.stdout),
          String::from_utf8_lossy(&output.stderr)
        );
      }
      Ok(None) => std::thread::sleep(Duration::from_millis(10)),
      Err(error) => panic!("case fixture wait failed: {error}"),
    }
  }
  child.wait_with_output().expect("collect case output")
}

fn shell() -> PathBuf {
  let path = std::env::var_os("PATH").expect("PATH");
  for directory in std::env::split_paths(&path) {
    let candidate = directory.join("sh");
    if candidate.is_file() {
      return candidate;
    }
  }
  panic!("sh not found in PATH");
}

fn pid_alive(pid: i32) -> bool {
  Path::new(&format!("/proc/{pid}")).exists()
}

fn hex64(fill: char) -> String {
  std::iter::repeat_n(fill, 64).collect()
}

fn temporary(label: &str) -> PathBuf {
  let root = temp_dir().join(format!("prepare-{label}-{}-{:?}", id(), Instant::now()));
  create_dir_all(&root).expect("create fixture");
  root
}

/// The in-process catalog build scans only the public source vault and
/// writes the three state catalogs with their digests.
#[test]
fn in_process_catalogs_scan_only_the_public_source_vault() {
  let root = temporary("catalog");
  let vault = root.join("source");
  let state = root.join("state");
  let resource_root = root.join("resources");
  create_dir_all(vault.join("public/skills")).expect("public skills");
  create_dir_all(vault.join("public/rules")).expect("public rules");
  create_dir_all(&state).expect("state dir");
  create_dir_all(resource_root.join("build")).expect("resources build");
  std::fs::write(resource_root.join("build/rule-projects.json"), b"{}\n").expect("project map");
  std::fs::write(
    vault.join("public/skills/synthetic.md"),
    b"---\nid: skill-synthetic\ntype: skill\ntitle: Synthetic Skill\ncreated: \"2026-12-03\"\nmodified: \"2026-12-03\"\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: active\nstatus: active\ndescription: Synthetic fixture skill.\ntools: []\nagents: [pi]\nsecrets: []\nversion: 1\ntags: []\n---\n\nSynthetic skill body.\n",
  )
  .expect("skill note");
  std::fs::write(
    vault.join("public/rules/synthetic.md"),
    b"---\nid: rule-synthetic\ntype: rule\ntitle: Synthetic Rule\ncreated: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: active\ntags: []\nversion: 1\nscope: {projects: [sample-project], languages: [rust]}\nsummary: Synthetic scoped rule.\n---\n\nSynthetic rule body.\n",
  )
  .expect("rule note");
  let vault = std::fs::canonicalize(&vault).expect("canonical vault");
  let vault_components: Vec<String> = vault
    .components()
    .filter_map(|component| match component {
      std::path::Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
      _ => None,
    })
    .collect();
  let mut paths = BTreeMap::new();
  paths.insert(
    "resource_root".to_owned(),
    std::fs::canonicalize(&resource_root).expect("canonical resources"),
  );
  let mut sources = BTreeMap::new();
  sources.insert(
    "public source".to_owned(),
    helper::Source {
      label: "public source".to_owned(),
      fd: -1,
      keepalive: None,
      identity: (0, 0, 0),
      mount_id: 0,
      device: String::new(),
      path: vault_components,
      mount: None,
      kind: "directory".to_owned(),
    },
  );
  let digests = prepare_skill_catalog(&paths, &sources, &state).expect("in-process catalogs");
  assert_eq!(digests.0.len(), 64);
  assert_eq!(digests.1.len(), 64);
  assert_eq!(digests.2.len(), 64);
  let skill_catalog: serde_json::Value =
    serde_json::from_slice(&std::fs::read(state.join("skill-catalog.json")).expect("skill catalog"))
      .expect("skill catalog is JSON");
  assert_eq!(skill_catalog[0]["id"], "skill-synthetic");
  assert_eq!(
    std::fs::read(state.join("bundle-catalog.txt")).expect("bundle catalog"),
    b""
  );
  let rule_catalog: serde_json::Value =
    serde_json::from_slice(&std::fs::read(state.join("rule-catalog.json")).expect("rule catalog"))
      .expect("rule catalog is JSON");
  assert_eq!(rule_catalog[0]["id"], "rule-synthetic");
  remove_dir_all(root).expect("remove fixture");
}

/// `SoT` `test_preparation_supervisor_resource_rejects_symlinks`.
#[test]
fn preparation_supervisor_resource_rejects_symlinks() {
  let root = temporary("symlink");
  std::fs::write(root.join("target.bin"), b"").expect("target");
  std::os::unix::fs::symlink(root.join("target.txt"), root.join("fixed-script.txt")).expect("symlink");
  assert!(fixed_script(&root, "fixed-script.txt").is_err());
  remove_dir_all(root).expect("remove fixture");
}

#[test]
fn preparation_bin_staleness_uses_a_tolerance_window() {
  use std::time::{
    Duration,
    SystemTime,
  };
  let now = SystemTime::now();
  assert!(!preparation_bin_is_stale(now, now), "identical mtimes are current");
  assert!(
    !preparation_bin_is_stale(now, now + Duration::from_secs(30)),
    "a fresh workspace run links bins and tests within the tolerance"
  );
  assert!(
    !preparation_bin_is_stale(now, now + Duration::from_mins(20)),
    "a same-session full compile can land many minutes after the bins"
  );
  assert!(
    preparation_bin_is_stale(now, now + Duration::from_secs(1900)),
    "a bin built long before the current test executable is stale"
  );
  assert!(
    !preparation_bin_is_stale(now + Duration::from_secs(30), now),
    "a newer bin is current"
  );
}

/// `SoT` `test_preparation_supervisor_attests_natural_failure_after_reaping`.
#[test]
fn preparation_supervisor_attests_natural_failure_after_reaping() {
  if let Some(root) = fixture_mode("preparation_supervisor_attests_natural_failure_after_reaping") {
    hooks::set_child_command((
      shell(),
      vec![root.join("fake-preparation.sh").to_string_lossy().into_owned()],
    ));
    let code = match supervise_preparation("/unused", false) {
      Ok(code) => code,
      Err(error) => {
        eprintln!("public session preparation failed closed: {error}");
        1
      }
    };
    std::process::exit(code);
  }
  let root = temporary("attests");
  std::fs::write(
    root.join("fake-preparation.sh"),
    b"#!/bin/sh\nprintf 'original failure\\n' >&2\nexit 7\n",
  )
  .expect("fake preparation");
  let output = wait_output(spawn_case(
    "preparation_supervisor_attests_natural_failure_after_reaping",
    &root,
  ));
  assert_eq!(output.status.code(), Some(74), "attested cleanup exit expected");
  let stderr = String::from_utf8_lossy(&output.stderr);
  assert!(
    stderr.contains("original failure"),
    "the failure detail must survive attestation: {stderr}"
  );
  assert!(
    stderr.contains("preparation failed (7); owned descendants were reaped"),
    "the attestation report must name the natural failure: {stderr}"
  );
  remove_dir_all(root).expect("remove fixture");
}

/// `SoT` `test_preparation_supervisor_reaps_its_process_group_before_success`.
#[test]
fn preparation_supervisor_reaps_its_process_group_before_success() {
  if let Some(root) = fixture_mode("preparation_supervisor_reaps_its_process_group_before_success") {
    hooks::set_child_command((
      shell(),
      vec![root.join("fake-preparation.sh").to_string_lossy().into_owned()],
    ));
    let code = match supervise_preparation("/unused", false) {
      Ok(code) => code,
      Err(error) => {
        eprintln!("public session preparation failed closed: {error}");
        1
      }
    };
    std::process::exit(code);
  }
  let root = temporary("reaps");
  let ready = root.join("child.pid");
  let ready_literal = format!("'{}'", ready.to_string_lossy().replace('\'', "'\\''"));
  std::fs::write(
    root.join("fake-preparation.sh"),
    format!("#!/bin/sh\nsleep 30 >/dev/null 2>&1 &\nprintf '%s' \"$!\" > {ready_literal}\nsleep 0.5\n"),
  )
  .expect("fake preparation");
  let mut owner = spawn_case("preparation_supervisor_reaps_its_process_group_before_success", &root);
  let mut descendant = 0_i32;
  for _ in 0..3000 {
    if ready.exists()
      && let Ok(value) = std::fs::read_to_string(&ready)
      && let Ok(pid) = value.trim().parse::<i32>()
    {
      descendant = pid;
      break;
    }
    assert!(
      owner.try_wait().expect("owner poll").is_none(),
      "supervisor exited before the child reported readiness"
    );
    std::thread::sleep(Duration::from_millis(10));
  }
  assert_ne!(descendant, 0, "child did not report readiness");
  let output = wait_output(owner);
  assert_eq!(output.status.code(), Some(0), "successful attestation expected");
  let deadline = Instant::now() + Duration::from_secs(2);
  while pid_alive(descendant) {
    assert!(
      Instant::now() < deadline,
      "owned descendant survived successful attestation"
    );
    std::thread::sleep(Duration::from_millis(10));
  }
  remove_dir_all(root).expect("remove fixture");
}

/// `SoT` `test_preparation_supervisor_rejects_a_live_detached_descendant`.
#[test]
fn preparation_supervisor_rejects_a_live_detached_descendant() {
  if let Some(root) = fixture_mode("preparation_supervisor_rejects_a_live_detached_descendant") {
    hooks::set_child_command((
      shell(),
      vec![root.join("fake-preparation.sh").to_string_lossy().into_owned()],
    ));
    let code = match supervise_preparation("/unused", false) {
      Ok(code) => code,
      Err(error) => {
        eprintln!("public session preparation failed closed: {error}");
        1
      }
    };
    std::process::exit(code);
  }
  let root = temporary("detached");
  let ready = root.join("child.pid");
  let ready_literal = format!("'{}'", ready.to_string_lossy().replace('\'', "'\\''"));
  std::fs::write(
    root.join("fake-preparation.sh"),
    format!(
      "#!/bin/sh\nexport FIXTURE_READY={ready_literal}\nsetsid sh -c 'printf %s \"$$\" > \"$FIXTURE_READY\"; exec sleep 30' >/dev/null 2>&1 &\n"
    ),
  )
  .expect("fake preparation");
  let mut owner = spawn_case("preparation_supervisor_rejects_a_live_detached_descendant", &root);
  let mut detached = 0_i32;
  for _ in 0..3000 {
    if ready.exists()
      && let Ok(value) = std::fs::read_to_string(&ready)
      && let Ok(pid) = value.trim().parse::<i32>()
    {
      detached = pid;
      break;
    }
    if owner.try_wait().expect("owner poll").is_some() {
      // The supervisor may legitimately exit as soon as it observes
      // the live descendant, which can win the race against the
      // descendant's readiness write being scheduled. Give that
      // write a grace window rather than failing on the exit; the
      // exit-code and stderr assertions below still judge the run.
      for _ in 0..300 {
        if let Ok(value) = std::fs::read_to_string(&ready)
          && let Ok(pid) = value.trim().parse::<i32>()
        {
          detached = pid;
          break;
        }
        std::thread::sleep(Duration::from_millis(10));
      }
      break;
    }
    std::thread::sleep(Duration::from_millis(10));
  }
  assert_ne!(detached, 0, "detached child did not report readiness");
  let output = wait_output(owner);
  assert_ne!(
    output.status.code(),
    Some(0),
    "live descendants cannot produce cleanup attestation"
  );
  assert_ne!(
    output.status.code(),
    Some(74),
    "live descendants cannot release the mirror lease"
  );
  let stderr = String::from_utf8_lossy(&output.stderr);
  assert!(
    stderr.contains("descendants did not exit"),
    "the reap failure must be reported: {stderr}"
  );
  if detached != 0 {
    let _ = syscalls::signal_process(detached, 9);
  }
  remove_dir_all(root).expect("remove fixture");
}

/// `SoT` `test_config_accepts_digest_and_rejects_duplicate_or_bad_shape`.
#[test]
fn config_accepts_digest_and_rejects_duplicate_or_bad_shape() {
  let mut expected = BTreeMap::new();
  for key in PREP_CONFIG_FIELDS {
    match *key {
      "schema" => {
        expected.insert((*key).to_owned(), "sot-public-session-preparation-v1".to_owned());
      }
      "commit" => {
        expected.insert((*key).to_owned(), "a".repeat(40));
      }
      "vault_path" => {
        expected.insert((*key).to_owned(), "library".to_owned());
      }
      "manifest_sha256" => {
        expected.insert((*key).to_owned(), hex64('b'));
      }
      "verifier_timeout_seconds" => {
        expected.insert((*key).to_owned(), "30".to_owned());
      }
      other => {
        expected.insert(other.to_owned(), format!("/fixture/{other}"));
      }
    }
  }
  let encoded = serde_json::to_vec(&Value::Object(
    expected
      .iter()
      .map(|(k, v)| (k.clone(), Value::String(v.clone())))
      .collect(),
  ))
  .expect("encode config");
  assert_eq!(read_config(&encoded).expect("valid config"), expected);
  let mut duplicate = encoded;
  duplicate.pop();
  duplicate.extend_from_slice(b",\"schema\":\"duplicate\"}");
  assert!(read_config(&duplicate).is_err(), "duplicate fields must fail closed");
}

/// `SoT` `test_receipt_is_exclusive_private_and_matches_serving_schema`.
#[test]
fn receipt_is_exclusive_private_and_matches_serving_schema() {
  use std::os::unix::fs::MetadataExt;
  let root = temporary("receipt");
  write_state_receipt(&root, &hex64('a'), &hex64('b'), &hex64('c'), &hex64('d')).expect("write receipt");
  let receipt = root.join("sot-public-state.json");
  let mode = std::fs::symlink_metadata(&receipt).expect("receipt metadata").mode() & 0o777;
  assert_eq!(mode, 0o600, "the receipt must be private");
  let parsed: Value = serde_json::from_slice(&std::fs::read(&receipt).expect("read receipt")).expect("receipt JSON");
  let mut expected = std::collections::BTreeMap::new();
  for (key, value) in [
    ("schema", Value::String("sot-basic-memory-state-v2".to_owned())),
    ("closure_manifest_sha256", Value::String(hex64('d'))),
    ("public_generation", Value::String(hex64('a'))),
    ("public_manifest_sha256", Value::String(hex64('b'))),
    ("public_mirror_sha256", Value::String(hex64('c'))),
    ("project", Value::String("sot-public".to_owned())),
    ("project_root", Value::String("/workspace".to_owned())),
    ("config_dir", Value::String("/state/config".to_owned())),
    ("home", Value::String("/state/home".to_owned())),
  ] {
    expected.insert(key.to_owned(), value);
  }
  assert_eq!(parsed, Value::Object(expected.into_iter().collect()));
  assert!(
    write_state_receipt(&root, &hex64('e'), &hex64('f'), &hex64('0'), &hex64('1')).is_err(),
    "the receipt must be exclusive"
  );
  remove_dir_all(root).expect("remove fixture");
}

/// `SoT` `test_preparation_rejects_unsupported_topology_before_writing_state`.
#[test]
fn preparation_rejects_unsupported_topology_before_writing_state() {
  let root = temporary("topology");
  let mut paths = BTreeMap::new();
  for key in PREP_CONFIG_FIELDS {
    paths.insert((*key).to_owned(), root.join(key));
  }
  create_dir_all(&paths["state_root"]).expect("state root");
  hooks::set_prepare_tmpfs_scratch(Box::new(|_| Ok(())));
  let captured = Rc::new(RefCell::new(BTreeMap::<String, (PathBuf, String)>::new()));
  let captured_hook = captured.clone();
  hooks::set_capture_topology(Box::new(move |topology, _mount, _umount| {
    *captured_hook.borrow_mut() = topology.clone();
    Err(PrepError::message("nested mount"))
  }));
  let error = index_verified_sources(&BTreeMap::new(), &paths, &[], &hex64('a'), &hex64('b'))
    .expect_err("unsupported topology must fail");
  assert!(
    error.to_string().contains("nested mount"),
    "the capture failure must surface: {error}"
  );
  assert_eq!(
    std::fs::read_dir(&paths["state_root"]).expect("state listing").count(),
    0,
    "state must stay unwritten when topology capture fails"
  );
  let captured = captured.borrow();
  assert_eq!(
    captured["verifier resources"],
    (paths["resource_root"].clone(), "directory".to_owned()),
    "the verifier resources must be captured by their fixed key"
  );
  assert_eq!(
    captured["repository"],
    (paths["repository"].clone(), "directory".to_owned()),
    "the repository must be captured by its fixed key"
  );
  remove_dir_all(root).expect("remove fixture");
}

/// `SoT` `test_verification_uses_the_explicit_archive_runtime`. The verifier
/// now runs in-process; the historical spawn contract survives as the argv
/// and `git` environment it must observe (the pinned-interpreter assertion is
/// obsolete — there is no interpreter anymore).
#[test]
fn verification_uses_the_explicit_archive_runtime() {
  let mut config = BTreeMap::new();
  for key in PREP_CONFIG_FIELDS {
    config.insert((*key).to_owned(), format!("/fixture/{key}"));
  }
  config.insert("verifier_timeout_seconds".to_owned(), "3.5".to_owned());
  config.insert("git_executable".to_owned(), "/fixture/git-bin/git".to_owned());
  let argv = verifier_argv(&config);
  assert_eq!(
    argv[0], config["repository"],
    "the repository drives the verifier's Git calls"
  );
  assert_eq!(argv[1], config["commit"], "the commit is explicit");
  assert_eq!(argv[2], config["vault_path"], "the vault path is explicit");
  assert_eq!(argv[3], config["public_source"], "the public source is explicit");
  assert_eq!(argv[4], config["public_mirror"], "the public mirror is explicit");
  assert_eq!(argv[5], "--prepared-shape", "prepared shape must be explicit");
  assert_eq!(
    argv[argv.len() - 2],
    "--timeout-seconds",
    "the timeout flag must be explicit"
  );
  assert_eq!(argv[argv.len() - 1], "3.5", "the verifier timeout must be explicit");
  let environment = verifier_environment(&config);
  assert_eq!(
    environment["PATH"], "/fixture/git-bin",
    "PATH is the pinned Git's parent"
  );
  assert_eq!(
    environment["HOME"], config["verifier_home"],
    "HOME is the verifier home"
  );
  assert_eq!(environment["PYTHONNOUSERSITE"], "1", "user site packages stay disabled");
  assert_eq!(environment["GIT_ALLOW_PROTOCOL"], "", "Git transport stays locked down");
}

/// `SoT` `test_bounded_runner_preserves_bind_fds_and_closes_execution_fd`.
#[test]
fn bounded_runner_preserves_bind_fds_and_closes_execution_fd() {
  if let Some(root) = fixture_mode("bounded_runner_preserves_bind_fds_and_closes_execution_fd") {
    let shell = shell();
    std::fs::write(root.join("source.bin"), b"source bytes").expect("source bytes");
    let source = File::options()
      .read(true)
      .open(root.join("source.bin"))
      .expect("source fd");
    let source_fd = source.as_raw_fd();
    let executable = File::options().read(true).open(&shell).expect("executable fd");
    let executable_fd = executable.as_raw_fd();
    let child_path = root.join("child.sh");
    // Read via /proc/self/fd/N: dash rejects multi-digit <&N redirects, and
    // the inherited descriptor number depends on the test process's open fds.
    std::fs::write(
      &child_path,
      format!(
        "cat /proc/self/fd/{source_fd}\nprintf '\\n'\nif [ -e /proc/self/fd/{executable_fd} ]; then\n  echo true\nelse\n  echo false\nfi\n"
      ),
    )
    .expect("child script");
    let argv = vec![
      shell.to_string_lossy().into_owned(),
      child_path.to_string_lossy().into_owned(),
    ];
    let mut child_env = BTreeMap::new();
    child_env.insert("PATH".to_owned(), std::env::var("PATH").unwrap_or_default());
    match run_bounded(
      &argv,
      &child_env,
      5.0,
      &[RawFdSafe(source_fd)],
      Some(RawFdSafe(executable_fd)),
      None,
      OUTPUT_LIMIT,
    ) {
      Ok((0, stdout, stderr)) if stdout == b"source bytes\nfalse\n" && stderr.is_empty() => {
        std::process::exit(0);
      }
      other => {
        eprintln!("unexpected bounded runner result: {other:?}");
        std::process::exit(1);
      }
    }
  }
  let root = temporary("bindfds");
  let output = wait_output(spawn_case(
    "bounded_runner_preserves_bind_fds_and_closes_execution_fd",
    &root,
  ));
  assert_eq!(
    output.status.code(),
    Some(0),
    "bind descriptors must survive while the execution descriptor closes: {}",
    String::from_utf8_lossy(&output.stderr)
  );
  remove_dir_all(root).expect("remove fixture");
}

/// `SoT` `test_manifest_reader_rejects_symlink_replacement`.
#[test]
fn manifest_reader_rejects_symlink_replacement() {
  let root = temporary("manifest");
  std::fs::write(root.join("real"), b"manifest").expect("real manifest");
  std::os::unix::fs::symlink(root.join("real"), root.join("manifest")).expect("symlink");
  assert!(read_manifest(&root.join("manifest")).is_err());
  remove_dir_all(root).expect("remove fixture");
}

/// `SoT` `test_bounded_runner_stops_on_output_overflow`.
#[test]
fn bounded_runner_stops_on_output_overflow() {
  let shell = shell().to_string_lossy().into_owned();
  let mut env = BTreeMap::new();
  env.insert("PATH".to_owned(), std::env::var("PATH").unwrap_or_default());
  let stdout_flood = vec![
    shell.clone(),
    "-c".to_owned(),
    "head -c 140000 /dev/zero | tr '\\0' x".to_owned(),
  ];
  assert!(
    run_bounded(&stdout_flood, &env, 5.0, &[], None, None, OUTPUT_LIMIT).is_err(),
    "a single overflowing stream must fail closed"
  );
  let combined_flood = vec![
    shell,
    "-c".to_owned(),
    "head -c 70000 /dev/zero | tr '\\0' x; head -c 70000 /dev/zero | tr '\\0' y >&2".to_owned(),
  ];
  assert!(
    run_bounded(&combined_flood, &env, 5.0, &[], None, None, OUTPUT_LIMIT).is_err(),
    "combined streams over the limit must fail closed"
  );
}

/// `SoT` `test_cancellation_stops_preparation_child_and_grandchild`.
#[test]
fn cancellation_stops_preparation_child_and_grandchild() {
  if let Some(root) = fixture_mode("cancellation_stops_preparation_child_and_grandchild") {
    let ready = root.join("ready");
    let child_path = root.join("child.sh");
    std::fs::write(
      &child_path,
      "#!/bin/sh\nsleep 30 &\ndescendant=$!\nprintf '%s %s' \"$$\" \"$descendant\" > \"$1\"\nsleep 30\n",
    )
    .expect("child script");
    let argv = vec![
      shell().to_string_lossy().into_owned(),
      child_path.to_string_lossy().into_owned(),
      ready.to_string_lossy().into_owned(),
    ];
    let mut child_env = BTreeMap::new();
    child_env.insert("PATH".to_owned(), std::env::var("PATH").unwrap_or_default());
    let _ = run_bounded(&argv, &child_env, 5.0, &[], None, None, OUTPUT_LIMIT);
    std::process::exit(1);
  }
  let root = temporary("cancel");
  let ready = root.join("ready");
  let mut command = Command::new(std::env::current_exe().expect("test executable"));
  let fixture_name = case_name("cancellation_stops_preparation_child_and_grandchild");
  command
    .args(["--exact", fixture_name.as_str()])
    .env(
      configuration::env_key(CASE_ENV),
      "cancellation_stops_preparation_child_and_grandchild",
    )
    .env(configuration::env_key(CASE_ROOT_ENV), &root)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
  let mut owner = syscalls::spawn_preexec(
    &mut command,
    &syscalls::Preexec {
      setsid: true,
      pdeathsig: None,
      expected_parent: None,
      ignore_sigchld: false,
    },
  )
  .expect("spawn cancellable owner");
  let owner_pid = i32::try_from(owner.id()).unwrap_or(i32::MAX);
  let mut descendants = Vec::new();
  for _ in 0..3000 {
    if ready.exists()
      && let Ok(value) = std::fs::read_to_string(&ready)
    {
      descendants = value
        .split_whitespace()
        .filter_map(|part| part.parse::<i32>().ok())
        .collect::<Vec<_>>();
      if descendants.len() == 2 {
        break;
      }
    }
    assert!(
      owner.try_wait().expect("owner poll").is_none(),
      "preparation exited before its child reported readiness"
    );
    std::thread::sleep(Duration::from_millis(10));
  }
  assert_eq!(descendants.len(), 2, "preparation child did not report readiness");
  supervisor::signal_owned_group(owner_pid, 9, true, false).expect("cancellation kill");
  let deadline = Instant::now() + Duration::from_secs(2);
  let status = loop {
    if let Some(status) = owner.try_wait().expect("owner wait") {
      break status;
    }
    assert!(Instant::now() < deadline, "cancellation must stop the owner");
    std::thread::sleep(Duration::from_millis(10));
  };
  assert_eq!(status.signal(), Some(9), "cancellation must kill the owner");
  for pid in &descendants {
    let deadline = Instant::now() + Duration::from_secs(2);
    while pid_alive(*pid) {
      assert!(
        Instant::now() < deadline,
        "preparation descendant survived cancellation"
      );
      std::thread::sleep(Duration::from_millis(10));
    }
  }
  remove_dir_all(root).expect("remove fixture");
}
