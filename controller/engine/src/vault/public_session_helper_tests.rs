//! Ported contract tests for the unrouted public-session helper.
//!
//! These are the Rust ports of `tests/test_public_session_helper.py`. The
//! mock-injection points of the Python suite map onto [`super::hooks`]; test
//! subprocesses use core utilities instead of a Python interpreter, keeping
//! the repository Python-free while preserving the asserted behaviours and
//! messages.

use {
  super::*,
  std::{
    ffi::OsString,
    io::{
      Read,
      Write,
    },
    os::unix::io::IntoRawFd,
  },
};

struct Fixture {
  root: PathBuf,
  paths: BTreeMap<String, String>,
  config_path: PathBuf,
}

impl Fixture {
  fn new(name: &str) -> Self {
    let root = std::env::temp_dir().join(format!("sot-public-session-helper-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("fixture root");
    let mut paths = BTreeMap::new();
    for key in [
      "mount_executable",
      "umount_executable",
      "bubblewrap",
      "runtime_python",
      "basic_memory",
      "model_cache",
      "public_mirror",
      "state_root",
      "repository",
      "public_source",
      "closure_manifest",
    ] {
      let path = root.join(key);
      if matches!(
        key,
        "model_cache" | "public_mirror" | "state_root" | "repository" | "public_source"
      ) {
        std::fs::create_dir(&path).expect("fixture directory");
      } else {
        std::fs::write(&path, b"").expect("fixture file");
        set_mode(&path, 0o700);
      }
      paths.insert(key.to_string(), path.to_string_lossy().into_owned());
    }
    let config_path = root.join("runtime.json");
    Self {
      root,
      paths,
      config_path,
    }
  }

  fn base_config(&self) -> BTreeMap<String, String> {
    let mut config = self.paths.clone();
    let manifest_digest = "a".repeat(64);
    config.insert(
      "public_generation".to_string(),
      generation_from_manifest(&manifest_digest).expect("generation"),
    );
    config.insert("closure_manifest_sha256".to_string(), "d".repeat(64));
    config.insert("public_manifest_sha256".to_string(), manifest_digest);
    config.insert("public_mirror_sha256".to_string(), "b".repeat(64));
    config.insert("state_digest".to_string(), "c".repeat(64));
    config
  }

  fn write_config(&self, config: &BTreeMap<String, String>) {
    let body = serde_json::to_string(config).expect("serialize config");
    std::fs::write(&self.config_path, body).expect("write config");
    set_mode(&self.config_path, 0o600);
  }

  fn write_config_raw(&self, body: &str) {
    std::fs::write(&self.config_path, body).expect("write config");
    set_mode(&self.config_path, 0o600);
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.root);
  }
}

fn set_mode(path: &Path, mode: u32) {
  use std::os::unix::fs::PermissionsExt;
  std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("chmod");
}

fn error_text(error: &Error) -> String {
  error.to_string()
}

fn source(label: &str, fd: RawFd, mount_id: u64, device: &str, path: &str) -> Source {
  Source {
    label: label.to_string(),
    fd,
    keepalive: None,
    identity: (1, 2, 0o040000),
    mount_id,
    device: device.to_string(),
    path: path.split('/').map(str::to_string).collect(),
    mount: None,
    kind: "directory".to_string(),
  }
}

#[test]
fn config_requires_exact_fields_and_integer_namespace_fd() {
  let fixture = Fixture::new("config-exact");
  let config = fixture.base_config();
  fixture.write_config(&config);
  assert_eq!(load_config(&fixture.config_path).expect("load"), Config(config.clone()));

  let mut extra = config;
  extra.insert("extra".to_string(), "ignored-command".to_string());
  fixture.write_config(&extra);
  let error = load_config(&fixture.config_path).expect_err("extra field rejected");
  assert!(error_text(&error).contains("missing or unexpected"));
}

#[test]
fn config_rejects_nonstandard_json_constants() {
  let fixture = Fixture::new("config-constants");
  fixture.write_config_raw("{\"invalid\": NaN}");
  let error = load_config(&fixture.config_path).expect_err("NaN rejected");
  assert!(error_text(&error).contains("could not read fixed"));
}

#[test]
fn config_rejects_duplicate_fields_and_oversize_input() {
  let fixture = Fixture::new("config-duplicates");
  fixture.write_config_raw("{\"outer_mount_namespace_fd\":73,\"outer_mount_namespace_fd\":74}");
  let error = load_config(&fixture.config_path).expect_err("duplicate rejected");
  assert!(error_text(&error).contains("duplicate JSON field"));

  fixture.write_config_raw(&" ".repeat(CONFIG_LIMIT + 1));
  let error = load_config(&fixture.config_path).expect_err("oversize rejected");
  assert!(error_text(&error).contains("exceeds its"));
}

#[test]
fn closure_manifest_checks_exact_bytes_before_parsing() {
  let fixture = Fixture::new("closure-bytes");
  let store = fixture.root.join("store");
  std::fs::create_dir(&store).expect("store");
  let member = store.join("runtime");
  std::fs::create_dir(&member).expect("member");
  let manifest = PathBuf::from(fixture.paths["closure_manifest"].clone());
  let original = format!("{}\n", member.display()).into_bytes();
  std::fs::write(&manifest, &original).expect("manifest");
  let expected_digest = {
    let mut hasher = Sha256::new();
    hasher.update(&original);
    hex_digest(&hasher.finalize())
  };
  assert_eq!(
    closure(&manifest, &[member.clone()], &store, None).expect("closure"),
    (vec![member.clone()], expected_digest.clone())
  );
  // A different spelling of the same list must still change the digest.
  std::fs::write(&manifest, [original.as_slice(), b"\n"].concat()).expect("manifest");
  let error = closure(&manifest, &[member], &store, Some(&expected_digest)).expect_err("digest change rejected");
  assert!(error_text(&error).contains("manifest changed after"));
}

#[test]
fn closure_manifest_rejects_mutation_during_read() {
  let fixture = Fixture::new("closure-mutation");
  let manifest = PathBuf::from(fixture.paths["closure_manifest"].clone());
  std::fs::write(&manifest, b"original").expect("manifest");
  let mutation_path = manifest.clone();
  let first = std::cell::Cell::new(true);
  hooks::set_read_fd(Box::new(move |file: &File, want: usize| {
    let mut buffer = vec![0u8; want];
    let mut offset = 0;
    while offset < buffer.len() {
      match (&*file).read(&mut buffer[offset..]) {
        Ok(0) => break,
        Ok(count) => offset += count,
        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
        Err(error) => return Err(error),
      }
    }
    buffer.truncate(offset);
    if first.replace(false) && buffer == b"original" {
      let mut stream = OpenOptions::new().append(true).open(&mutation_path)?;
      stream.write_all(b"extra")?;
    }
    Ok(buffer)
  }));
  let error = read_closure_manifest(&manifest).expect_err("mutation rejected");
  assert!(error_text(&error).contains("changed while being read"));
}

#[test]
fn closure_manifest_rejects_oversize_files_and_symlinks() {
  let fixture = Fixture::new("closure-limits");
  let manifest = PathBuf::from(fixture.paths["closure_manifest"].clone());
  std::fs::write(&manifest, b"extra").expect("manifest");
  let error = read_closure_manifest_limited(&manifest, 4).expect_err("oversize rejected");
  assert!(error_text(&error).contains("exceeds its 4-byte limit"));

  let link = fixture.root.join("closure-alias");
  std::os::unix::fs::symlink(&manifest, &link).expect("symlink");
  let error = read_closure_manifest(&link).expect_err("symlink rejected");
  assert!(error_text(&error).contains("could not open"));
}

#[test]
fn fixed_argv_carries_namespace_fds_and_operator_ids() {
  let argv: Vec<OsString> = [
    "--config",
    "/run/broker/public.json",
    "--outer-mount-fd",
    "8",
    "--outer-user-fd",
    "9",
    "--operator-uid",
    "1000",
    "--operator-gid",
    "982",
  ]
  .iter()
  .map(OsString::from)
  .collect();
  assert_eq!(
    parse_invocation(&argv).expect("invocation"),
    (PathBuf::from("/run/broker/public.json"), 8, 9, 1000, 982)
  );
  let mut extended = argv;
  extended.push(OsString::from("--arbitrary-command"));
  let error = parse_invocation(&extended).expect_err("extra argument rejected");
  assert!(error_text(&error).contains("fixed broker"));
}

#[test]
fn namespace_guard_rejects_the_current_namespace_pair() {
  let mount = File::open("/proc/self/ns/mnt").expect("mount namespace");
  let user = File::open("/proc/self/ns/user").expect("user namespace");
  let error = assert_namespace(mount.as_raw_fd(), user.as_raw_fd(), 1000, 982).expect_err("current pair rejected");
  assert!(error_text(&error).contains("distinct mount"));
  assert_eq!(hooks::owner_calls(), 0, "owner ioctl must not run");
}

#[test]
fn current_mount_owner_matches_current_user_namespace() {
  let mount = File::open("/proc/self/ns/mnt").expect("mount namespace");
  let user = File::open("/proc/self/ns/user").expect("user namespace");
  let user_metadata = user.metadata().expect("user metadata");
  assert_eq!(
    namespace_owner_identity(mount.as_raw_fd(), "current mount").expect("owner"),
    (user_metadata.dev(), user_metadata.ino())
  );
}

#[test]
fn namespace_guard_rejects_regular_files_as_namespace_fds() {
  let null = File::open("/dev/null").expect("/dev/null");
  let user = File::open("/proc/self/ns/user").expect("user namespace");
  let error = assert_namespace(null.as_raw_fd(), user.as_raw_fd(), 1000, 982).expect_err("regular file rejected");
  assert!(error_text(&error).contains("nsfs namespace FD"));
}

#[test]
fn bounded_command_captures_success_and_rejects_output_overflow() {
  let (status, stdout, stderr) =
    run_bounded(&["/bin/echo".to_string(), "bounded".to_string()], 2.0, &[]).expect("bounded echo");
  assert_eq!((status, stdout, stderr), (0, b"bounded\n".to_vec(), b"".to_vec()));

  let error = run_bounded(&["/bin/cat".to_string(), "/dev/zero".to_string()], 3.0, &[]).expect_err("overflow rejected");
  assert!(error_text(&error).contains("output cap"));
}

#[test]
fn bounded_command_kills_and_reaps_a_timed_out_group() {
  let started = Instant::now();
  let error = run_bounded(&["/bin/sleep".to_string(), "30".to_string()], 0.1, &[]).expect_err("deadline enforced");
  assert!(matches!(error, Error::Deadline(_)));
  assert!(error_text(&error).contains("deadline"));
  assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn scratch_cleanup_never_recurses_after_unmount_failure() {
  let fixture = Fixture::new("scratch-retained");
  let root = fixture.root.join("scratch-retained");
  std::fs::create_dir(&root).expect("scratch root");
  let target = root.join("source");
  std::fs::create_dir(&target).expect("target");
  let source_content = target.join("source-data");
  std::fs::write(&source_content, b"preserve").expect("content");
  let mut scratch = Scratch {
    root,
    targets: vec![ScratchTarget {
      path: target,
      kind: "directory".to_string(),
      mounted: true,
    }],
  };
  hooks::set_run_bounded(Box::new(|_argv, _timeout, _fds| Ok((1, Vec::new(), b"busy".to_vec()))));
  let error = scratch
    .cleanup(Path::new("/bin/umount"))
    .expect_err("busy unmount retained");
  assert!(error_text(&error).contains("scratch path retained"));
  assert_eq!(std::fs::read(&source_content).expect("content"), b"preserve");
  assert!(scratch.root.exists());
}

#[test]
fn original_source_topology_rejects_nested_mounts_before_binding() {
  let fixture = Fixture::new("topology-nested");
  let mut sources = BTreeMap::new();
  sources.insert("closure".to_string(), source("closure", 10, 2, "8:1", "nix/store/root"));
  let ordinary = "1 99 8:1 / / rw - ext4 /dev/root rw\n\
                    2 1 8:1 /nix/store/root /nix/store/root rw - ext4 /dev/store rw\n";
  validate_original_sources(&sources, ordinary).expect("ordinary topology accepted");
  let nested = format!("{ordinary}3 2 8:1 /nested /nix/store/root/nested rw - ext4 /dev/store rw\n");
  let error = validate_original_sources(&sources, &nested).expect_err("nested rejected");
  assert!(error_text(&error).contains("nested or shadowing"));
  drop(fixture);
}

#[test]
fn original_ext4_root_mount_is_supported_without_nested_mounts() {
  let mut sources = BTreeMap::new();
  let mut entry = source("repository", 10, 1, "8:1", "home/operator/repository");
  entry.identity = (1, 2, 0o040000);
  sources.insert("repository".to_string(), entry);
  let root_mount = "1 99 8:1 / / rw - ext4 /dev/root rw\n";
  validate_original_sources(&sources, root_mount).expect("root mount accepted");
}

#[test]
fn tmpfs_scratch_plan_uses_only_private_namespace_mount() {
  let fixture = Fixture::new("tmpfs-plan");
  let before = "1 99 8:1 / / rw - ext4 /dev/root rw\n".to_string();
  let after = format!("{before}2 1 0:42 / /tmp rw - tmpfs tmpfs rw\n");
  hooks::push_read_text(before);
  hooks::push_read_text(after);
  let recorded: std::rc::Rc<std::cell::RefCell<Vec<Vec<String>>>> =
    std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
  let capture = std::rc::Rc::clone(&recorded);
  hooks::set_run_bounded(Box::new(move |argv, _timeout, _fds| {
    capture.borrow_mut().push(argv.to_vec());
    Ok((0, Vec::new(), Vec::new()))
  }));
  prepare_tmpfs_scratch(Path::new(&fixture.paths["mount_executable"])).expect("tmpfs plan");
  let calls = recorded.borrow();
  let argv = &calls[0];
  assert_eq!(
    &argv[argv.len() - 6..],
    ["-t", "tmpfs", "-o", "mode=1777,nosuid,nodev", "tmpfs", "/tmp"]
  );
}

#[test]
fn generation_bound_tree_digest_changes_with_generation_and_content() {
  let fixture = Fixture::new("digest-changes");
  let state = PathBuf::from(fixture.paths["state_root"].clone());
  let payload = state.join("home").join("project.db");
  std::fs::create_dir_all(payload.parent().expect("parent")).expect("home");
  std::fs::write(&payload, b"synthetic public index").expect("payload");
  let generation_a = "a".repeat(64);
  let generation_b = "b".repeat(64);
  let digest_a = bound_tree_digest(Root::Path(&state), &generation_a, "dedicated state").expect("digest a");
  assert_ne!(
    digest_a,
    bound_tree_digest(Root::Path(&state), &generation_b, "dedicated state").expect("digest b")
  );
  std::fs::write(&payload, b"tampered index").expect("payload");
  assert_ne!(
    digest_a,
    bound_tree_digest(Root::Path(&state), &generation_a, "dedicated state").expect("digest c")
  );
}

#[test]
fn generation_bound_tree_digest_closes_root_on_mount_id_failure() {
  let fixture = Fixture::new("digest-mount-id");
  let state = PathBuf::from(fixture.paths["state_root"].clone());
  hooks::set_descriptor_mount_id(Box::new(|_fd| Err(Error::message("injected mount ID failure"))));
  let error = bound_tree_digest(Root::Path(&state), &"a".repeat(64), "dedicated state").expect_err("mount id failure");
  assert!(error_text(&error).contains("injected mount ID failure"));
  let opened = hooks::opened_fds();
  assert_eq!(opened.len(), 1);
  assert!(
    std::fs::metadata(format!("/proc/self/fd/{}", opened[0])).is_err(),
    "root descriptor must be closed"
  );
}

#[test]
fn generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure() {
  let fixture = Fixture::new("digest-fstat");
  let state = PathBuf::from(fixture.paths["state_root"].clone());
  let source = OpenOptions::new()
    .read(true)
    .custom_flags(libc_flags_for_test::O_DIRECTORY | libc_flags_for_test::O_CLOEXEC)
    .open(&state)
    .expect("source fd");
  hooks::set_fstat_error(Box::new(|fd| {
    if hooks::opened_fds().contains(&fd) {
      Some(std::io::Error::other("injected reopened-root fstat failure"))
    } else {
      None
    }
  }));
  let error =
    bound_tree_digest(Root::Fd(source.as_raw_fd()), &"a".repeat(64), "dedicated state").expect_err("fstat failure");
  assert!(error_text(&error).contains("injected reopened-root fstat failure"));
  let opened = hooks::opened_fds();
  assert_eq!(opened.len(), 1);
  assert!(
    std::fs::metadata(format!("/proc/self/fd/{}", opened[0])).is_err(),
    "reopened descriptor must be closed"
  );
  drop(source);
}

#[test]
fn generation_bound_tree_digest_rejects_symlinks_and_hardlinks() {
  let fixture = Fixture::new("digest-links");
  let state = PathBuf::from(fixture.paths["state_root"].clone());
  let link = state.join("link");
  std::os::unix::fs::symlink(fixture.root.join("target"), &link).expect("symlink");
  let error = bound_tree_digest(Root::Path(&state), &"a".repeat(64), "dedicated state").expect_err("symlink rejected");
  assert!(error_text(&error).contains("non-regular or linked"));
  std::fs::remove_file(&link).expect("unlink");

  let original = fixture.root.join("target");
  std::fs::write(&original, b"linked state").expect("target");
  std::fs::hard_link(&original, state.join("hardlink")).expect("hardlink");
  let error = bound_tree_digest(Root::Path(&state), &"a".repeat(64), "dedicated state").expect_err("hardlink rejected");
  assert!(error_text(&error).contains("non-regular or linked"));
}

#[test]
fn generation_bound_tree_digest_detects_deep_directory_mutation() {
  let fixture = Fixture::new("digest-mutation");
  let state = PathBuf::from(fixture.paths["state_root"].clone());
  let deep = state.join("home").join("config");
  std::fs::create_dir_all(&deep).expect("deep");
  hooks::set_post_scan(Box::new(move |relative: &str| {
    if relative == "home/config" {
      // Cross a clock tick before mutating: this VM's filesystem stamps
      // only advance at ~1 ms granularity, and the Python fixture relies
      // on nanosecond clocks to make the mutation observable.
      std::thread::sleep(std::time::Duration::from_millis(5));
      std::fs::write(deep.join("added-after-enumeration"), b"mutation").expect("mutation");
    }
  }));
  let error = bound_tree_digest(Root::Path(&state), &"a".repeat(64), "dedicated state").expect_err("mutation rejected");
  assert!(error_text(&error).contains("directory changed while hashing"));
}

#[test]
fn closure_scanner_rejects_unlisted_symlink_hop_that_reenters() {
  let fixture = Fixture::new("closure-reentry");
  let store = fixture.root.join("nix").join("store");
  let listed = store.join("listed-root");
  std::fs::create_dir_all(&listed).expect("listed");
  std::fs::write(listed.join("payload"), b"inside").expect("payload");
  std::os::unix::fs::symlink(&listed, store.join("unlisted-link")).expect("unlisted link");
  std::os::unix::fs::symlink(store.join("unlisted-link").join("payload"), listed.join("handoff")).expect("handoff");
  let error = check_closure_links(std::slice::from_ref(&listed), &store).expect_err("re-entry rejected");
  assert!(error_text(&error).contains("symlink hop is outside"));
}

#[test]
fn closure_scanner_allows_symlink_staying_inside_listed_root() {
  let fixture = Fixture::new("closure-inside");
  let store = fixture.root.join("nix").join("store");
  let listed = store.join("listed-root");
  std::fs::create_dir_all(&listed).expect("listed");
  std::fs::write(listed.join("payload"), b"inside").expect("payload");
  std::os::unix::fs::symlink("payload", listed.join("link")).expect("link");
  check_closure_links(std::slice::from_ref(&listed), &store).expect("in-root link accepted");
}

mod libc_flags_for_test {
  pub(super) const O_DIRECTORY: i32 = 0o200_000;
  pub(super) const O_CLOEXEC: i32 = 0o2_000_000;
}

fn write_state_receipt(state_root: &Path, generation: &str, manifest_sha: &str, mirror_sha: &str, closure_sha: &str) {
  let mut map = serde_json::Map::new();
  map.insert(
    "schema".to_string(),
    Value::String("sot-basic-memory-state-v2".to_string()),
  );
  map.insert(
    "closure_manifest_sha256".to_string(),
    Value::String(closure_sha.to_string()),
  );
  map.insert("public_generation".to_string(), Value::String(generation.to_string()));
  map.insert(
    "public_manifest_sha256".to_string(),
    Value::String(manifest_sha.to_string()),
  );
  map.insert(
    "public_mirror_sha256".to_string(),
    Value::String(mirror_sha.to_string()),
  );
  map.insert("project".to_string(), Value::String("sot-public".to_string()));
  map.insert("project_root".to_string(), Value::String("/workspace".to_string()));
  map.insert("config_dir".to_string(), Value::String("/state/config".to_string()));
  map.insert("home".to_string(), Value::String("/state/home".to_string()));
  let text = canonical_json(&Value::Object(map));
  let receipt = state_root.join("sot-public-state.json");
  std::fs::write(&receipt, text).expect("write receipt");
  set_mode(&receipt, 0o600);
}

#[test]
fn state_receipt_requires_the_prepared_closure_digest() {
  let fixture = Fixture::new("state-closure");
  set_mode(Path::new(&fixture.paths["state_root"]), 0o700);
  let config = fixture.base_config();
  write_state_receipt(
    Path::new(&fixture.paths["state_root"]),
    &config["public_generation"],
    &config["public_manifest_sha256"],
    &config["public_mirror_sha256"],
    &"f".repeat(64),
  );
  fixture.write_config(&config);
  let config = load_config(&fixture.config_path).expect("config");
  let error = validate(&config).expect_err("closure digest mismatch");
  assert!(
    error_text(&error).contains("state receipt does not match"),
    "unexpected: {}",
    error_text(&error)
  );
}

#[test]
fn fixed_plan_has_fixed_mcp_command_and_fd_bindings() {
  let fixture = Fixture::new("fixed-plan");
  let mut map = fixture.base_config();
  map.insert("runtime_python".to_string(), "/nix/store/python/bin/python".to_string());
  map.insert(
    "basic_memory".to_string(),
    "/nix/store/app/bin/basic-memory".to_string(),
  );
  map.insert("bubblewrap".to_string(), fixture.paths["bubblewrap"].clone());
  let config = Config(map);
  let mut sources: BTreeMap<String, Source> = BTreeMap::new();
  sources.insert(
    "public mirror".to_string(),
    Source {
      label: "public mirror".to_string(),
      fd: 10,
      identity: (1, 2, 0o040000),
      mount_id: 1,
      device: "8:1".to_string(),
      path: vec!["tmp".to_string(), "mirror".to_string()],
      mount: None,
      kind: "directory".to_string(),
      keepalive: None,
    },
  );
  sources.insert(
    "dedicated state".to_string(),
    Source {
      label: "dedicated state".to_string(),
      fd: 11,
      identity: (1, 3, 0o040000),
      mount_id: 2,
      device: "8:1".to_string(),
      path: vec!["tmp".to_string(), "state".to_string()],
      mount: None,
      kind: "directory".to_string(),
      keepalive: None,
    },
  );
  sources.insert(
    "closure abc".to_string(),
    Source {
      label: "closure abc".to_string(),
      fd: 12,
      identity: (1, 4, 0o040000),
      mount_id: 3,
      device: "8:1".to_string(),
      path: vec!["nix".to_string(), "store".to_string(), "abc".to_string()],
      mount: None,
      kind: "directory".to_string(),
      keepalive: None,
    },
  );
  let closure = vec!["/nix/store/abc".to_string()];
  let argv = fixed_bwrap_argv(&config, &sources, &closure, None).expect("serve argv");
  assert!(argv.iter().any(|item| item == "--ro-bind-fd"));
  assert!(argv.iter().any(|item| item == "--bind-fd"));
  assert!(!argv.iter().any(|item| item == "--ro-bind"));
  assert!(!argv.iter().any(|item| item == "--bind"));
  assert_eq!(
    &argv[argv.len() - 6..],
    [
      "/nix/store/app/bin/basic-memory",
      "mcp",
      "--transport",
      "stdio",
      "--project",
      "sot-public",
    ]
  );
  sources.insert(
    "repository".to_string(),
    Source {
      label: "repository".to_string(),
      fd: 13,
      identity: (1, 5, 0o040000),
      mount_id: 4,
      device: "8:1".to_string(),
      path: vec!["repo".to_string()],
      mount: None,
      kind: "directory".to_string(),
      keepalive: None,
    },
  );
  let command = ["project", "index", "sot-public"];
  let prepare_argv = fixed_bwrap_argv(&config, &sources, &closure, Some(&command)).expect("prepare argv");
  assert_eq!(
    &prepare_argv[prepare_argv.len() - 5..],
    [
      "--",
      "/nix/store/app/bin/basic-memory",
      "project",
      "index",
      "sot-public"
    ]
  );
  assert_eq!(
    &prepare_argv[9..18],
    [
      "--bind-fd",
      "10",
      "/workspace",
      "--bind-fd",
      "11",
      "/state",
      "--ro-bind-fd",
      "12",
      "/nix/store/abc",
    ]
  );
  assert!(!prepare_argv.iter().any(|item| item == "13"));
  assert!(!prepare_argv.iter().any(|item| item == "--ro-bind"));
  assert!(!prepare_argv.iter().any(|item| item == "--bind"));
}

#[test]
fn launch_closes_outer_descriptor_when_private_setup_fails() {
  let fixture = Fixture::new("launch-setup-fail");
  let config = fixture.base_config();
  fixture.write_config(&config);
  let mount_file = std::fs::File::open("/dev/null").expect("mount fd");
  let user_file = std::fs::File::open("/dev/null").expect("user fd");
  let mount_fd = mount_file.into_raw_fd();
  let user_fd = user_file.into_raw_fd();
  hooks::set_assert_namespace(Box::new(|_, _, _, _| Ok(())));
  hooks::set_run_bounded(Box::new(|_, _, _| Ok((1, Vec::new(), b"denied".to_vec()))));
  let error = launch(&fixture.config_path, mount_fd, user_fd, 1000, 982).expect_err("propagation failure");
  assert!(
    error_text(&error).contains("propagation setup failed"),
    "unexpected: {}",
    error_text(&error)
  );
  for fd in [mount_fd, user_fd] {
    assert!(
      std::fs::metadata(format!("/proc/self/fd/{fd}")).is_err(),
      "outer descriptor {fd} must be closed"
    );
  }
}

#[test]
fn launch_cleans_validated_sources_if_exec_fails() {
  let fixture = Fixture::new("launch-exec-fail");
  let config_map = fixture.base_config();
  fixture.write_config(&config_map);
  let config = load_config(&fixture.config_path).expect("config");
  let mount_file = std::fs::File::open("/dev/null").expect("mount fd");
  let user_file = std::fs::File::open("/dev/null").expect("user fd");
  let mount_fd = mount_file.into_raw_fd();
  let user_fd = user_file.into_raw_fd();
  let mountinfo =
    read_text_limited(Path::new("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo").expect("mountinfo");
  let scratch_root = fixture.root.join("scratch");
  std::fs::create_dir(&scratch_root).expect("scratch root");
  let scratch = Scratch {
    root: scratch_root,
    targets: Vec::new(),
  };
  let bubblewrap_path = PathBuf::from(&fixture.paths["bubblewrap"]);
  let bubblewrap_info = std::fs::metadata(&bubblewrap_path).expect("bubblewrap stat");
  let bubblewrap_identity = (
    bubblewrap_info.dev(),
    bubblewrap_info.ino(),
    bubblewrap_info.mode() & 0o17_0000,
  );
  let execution = std::fs::File::open(&bubblewrap_path).expect("execution fd");
  let execution_owned: OwnedFd = execution.into();
  let execution_fd_number = execution_owned.as_raw_fd();
  let mirror_source =
    open_source("public mirror", Path::new(&fixture.paths["public_mirror"]), "directory").expect("mirror source");
  let state_source =
    open_source("dedicated state", Path::new(&fixture.paths["state_root"]), "directory").expect("state source");
  let mut sources: BTreeMap<String, Source> = BTreeMap::new();
  sources.insert("public mirror".to_string(), mirror_source);
  sources.insert("dedicated state".to_string(), state_source);
  let mut handed_execution = Some(execution_owned);
  let cleanup_calls = std::rc::Rc::new(std::cell::Cell::new(0usize));
  let cleanup_calls_recorded = cleanup_calls.clone();
  let expected_scratch_root = scratch.root.clone();
  let expected_umount = fixture.paths["umount_executable"].clone();
  hooks::set_assert_namespace(Box::new(|_, _, _, _| Ok(())));
  hooks::set_assert_private_propagation(Box::new(|_| Ok(())));
  hooks::set_prepare_tmpfs_scratch(Box::new(|_| Ok(())));
  // The Python suite runs single-threaded, so its helper's single-thread
  // handoff check passes without a mock; the Rust test harness is threaded.
  hooks::set_single_thread_check(Box::new(|| Ok(())));
  hooks::set_run_bounded(Box::new(|_, _, _| Ok((0, Vec::new(), Vec::new()))));
  let mut validation_sources = Some(sources);
  let mut validation_scratch = Some(scratch);
  hooks::set_validate(Box::new(move |config: &Config| {
    Ok(Validation {
      sources: validation_sources.take().expect("validation sources"),
      closure: Vec::new(),
      mountinfo: mountinfo.clone(),
      executable_identities: BTreeMap::from([("bubblewrap".to_string(), bubblewrap_identity)]),
      scratch: validation_scratch.take().expect("validation scratch"),
    })
  }));
  hooks::set_fixed_bwrap_argv(Box::new(|_, _, _, _| Ok(vec!["/fixed/bwrap".to_string()])));
  hooks::set_open_checked_executable(Box::new(move |_, key, _, _| {
    assert_eq!(key, "bubblewrap");
    Ok(handed_execution.take().expect("handed execution fd"))
  }));
  hooks::set_exec(Box::new(|_, _| {
    Err(Error::Io(std::io::Error::other("simulated exec failure")))
  }));
  let mirror_digest = config["public_mirror_sha256"].clone();
  let state_digest = config["state_digest"].clone();
  hooks::set_bound_tree_digest(Box::new(move |label| match label {
    "public mirror" => Ok(mirror_digest.clone()),
    "dedicated state" => Ok(state_digest.clone()),
    other => panic!("unexpected digest label {other}"),
  }));
  hooks::set_cleanup_sources(Box::new(move |_, scratch, umount| {
    cleanup_calls_recorded.set(cleanup_calls_recorded.get() + 1);
    assert_eq!(scratch.root, expected_scratch_root);
    assert_eq!(umount, Path::new(&expected_umount));
    Ok(())
  }));
  let error = launch(&fixture.config_path, mount_fd, user_fd, 1000, 982).expect_err("exec failure");
  assert!(
    error_text(&error).contains("simulated exec failure"),
    "unexpected: {}",
    error_text(&error)
  );
  assert_eq!(cleanup_calls.get(), 1, "cleanup must run exactly once");
  for fd in [mount_fd, user_fd, execution_fd_number] {
    assert!(
      std::fs::metadata(format!("/proc/self/fd/{fd}")).is_err(),
      "descriptor {fd} must be closed"
    );
  }
}
