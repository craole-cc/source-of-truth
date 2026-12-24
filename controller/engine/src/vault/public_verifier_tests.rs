//! In-process ports of `tests/verify-public-archive.sh` (public archive
//! verifier contract). Fixtures pin the shell scenario: odd filenames, skill
//! bundles, manifest round trips, served entries and batches, prepared-shape
//! tolerances, and fail-closed manifest-output placement.

use {
  super::public_verifier::{
    parse_args,
    run_with,
    set_directory_mount_id,
    verifier_main_with,
  },
  std::{
    fs,
    io::Cursor,
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    process::Command,
  },
};

struct Fixture {
  root: PathBuf,
  repo: PathBuf,
  vault: String,
  commit: String,
  source: PathBuf,
  mirror: PathBuf,
}

fn markdown(permalink: &str, body: &str) -> String {
  format!("---\npermalink: {permalink}\nid: {permalink}\ntype: note\nvisibility: public\n---\n\n{body}\n")
}

/// A scratch root whose ancestry to `/` crosses no mount boundary, so the
/// fail-closed manifest-output walk can succeed. The ambient temp dir is
/// preferred when it qualifies (tmpfs `/tmp` does not); `/var/tmp` and the
/// workspace `target/` scratch follow, matching `collect-test-results.sh`'s
/// repo-local retry.
pub(crate) fn test_temp_root() -> PathBuf {
  let mut candidates = vec![
    std::env::temp_dir(),
    PathBuf::from("/var/tmp"),
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-run"),
  ];
  candidates.dedup();
  for candidate in candidates {
    if fs::create_dir_all(&candidate).is_err() {
      continue;
    }
    if super::public_verifier::mount_uniform_ancestry(candidate.as_os_str().as_bytes()) {
      return candidate;
    }
  }
  std::env::temp_dir()
}

impl Fixture {
  fn new() -> Self {
    let root = test_temp_root().join(format!(
      "sot-verifier-test-{}-{:?}",
      std::process::id(),
      std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&root);
    let repo = root.join("external repository");
    let vault = "vault name with space".to_string();
    let public = repo.join(&vault).join("public");
    fs::create_dir_all(&public).expect("public dir");
    fs::create_dir_all(repo.join(&vault).join("internal")).expect("internal dir");
    fs::create_dir_all(repo.join(&vault).join("private")).expect("private dir");
    fs::write(public.join(".gitattributes"), "").expect("gitattributes");
    fs::write(
      public.join("space name.md"),
      markdown("synthetic/space-name", "space fixture"),
    )
    .expect("space file");
    fs::write(
      public.join("line\nbreak.md"),
      markdown("synthetic/line-break", "newline fixture"),
    )
    .expect("newline file");
    fs::write(
      public.join("-leading.md"),
      markdown("synthetic/leading", "leading dash fixture"),
    )
    .expect("leading file");
    fs::write(
      public.join("colon:name.md"),
      markdown("synthetic/colon", "colon fixture"),
    )
    .expect("colon file");
    fs::write(
      public.join("café.md"),
      markdown("synthetic/unicode", "unicode fixture"),
    )
    .expect("unicode file");
    fs::write(
      public.join("alternate.MARKDOWN"),
      markdown("synthetic/alternate", "markdown fixture"),
    )
    .expect("alternate file");
    fs::write(
      public.join("supported.md"),
      "---\ntitle: Supported\nid: supported-a\ntype: note\nvisibility: public\n---\n\nSupported body\n",
    )
    .expect("supported file");
    fs::write(public.join("asset.bin"), "binary fixture\n").expect("asset file");
    fs::create_dir_all(public.join("skills/example/references")).expect("skill dirs");
    fs::create_dir_all(public.join("skills/standalone")).expect("skill dirs");
    fs::create_dir_all(public.join("rules")).expect("rules dir");
    fs::write(public.join("skills/example/a.txt"), "first resource\n").expect("skill a");
    fs::write(public.join("skills/example/b.txt"), "second resource\n").expect("skill b");
    fs::write(
      public.join("skills/example/references/guide.txt"),
      "nested resource\n",
    )
    .expect("skill guide");
    fs::write(
      public.join("skills/example/SKILL.md"),
      markdown("synthetic/bundle", "bundle fixture"),
    )
    .expect("skill file");
    fs::write(
      public.join("skills/standalone.md"),
      markdown("synthetic/s", "standalone fixture"),
    )
    .expect("standalone file");
    fs::write(
      public.join("skills/standalone/SKILL.md"),
      markdown("synthetic/b", "bundle fixture"),
    )
    .expect("standalone skill file");
    fs::write(
      public.join("skills/standalone/sidecar.txt"),
      "standalone bundle sidecar\n",
    )
    .expect("sidecar");
    fs::write(
      public.join("rules/example.md"),
      markdown("synthetic/rule", "rule fixture"),
    )
    .expect("rule file");
    fs::write(
      public.join("executable.md"),
      markdown("synthetic/executable", "executable fixture"),
    )
    .expect("executable file");
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt as _;
      let mut permissions = fs::metadata(public.join("executable.md")).expect("metadata").permissions();
      permissions.set_mode(0o755);
      fs::set_permissions(public.join("executable.md"), permissions).expect("chmod");
    }
    fs::write(
      repo.join(&vault).join("internal/internal.md"),
      "---\ntitle: Internal\n---\n\ninternal marker\n",
    )
    .expect("internal file");
    fs::write(
      repo.join(&vault).join("private/private.md"),
      "---\ntitle: Private\n---\n\nprivate marker\n",
    )
    .expect("private file");
    let git = |args: &[&str]| -> String {
      let output = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git should run");
      assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
      );
      String::from_utf8_lossy(&output.stdout).into_owned()
    };
    git(&["init", "--quiet"]);
    git(&["add", "."]);
    git(&[
      "-c",
      "user.name=Archive Test",
      "-c",
      "user.email=archive@example.invalid",
      "commit",
      "-qm",
      "Synthetic archive fixture",
    ]);
    let commit = git(&["rev-parse", "HEAD"]).trim().to_string();
    let run_root = root.join("run");
    let source = run_root.join("source/library");
    let mirror = run_root.join("mirror/library");
    copy_tree(&public, &source.join("public"));
    copy_tree(&public, &mirror.join("public"));
    Self {
      root,
      repo,
      vault,
      commit,
      source,
      mirror,
    }
  }

  fn argv(&self, extra: &[&str]) -> Vec<String> {
    let mut argv = vec![
      self.repo.to_string_lossy().into_owned(),
      self.commit.clone(),
      self.vault.clone(),
      self.source.to_string_lossy().into_owned(),
      self.mirror.to_string_lossy().into_owned(),
    ];
    argv.extend(extra.iter().map(|item| (*item).to_string()));
    argv
  }

  fn run(&self, extra: &[&str]) -> Result<String, String> {
    self.run_with_stdin(extra, b"")
  }

  fn run_with_stdin(&self, extra: &[&str], stdin: &[u8]) -> Result<String, String> {
    let argv = self.argv(extra);
    let args = parse_args(&argv).map_err(|error| error.0)?;
    let mut output = Vec::new();
    let mut cursor = Cursor::new(stdin.to_vec());
    run_with(&args, &mut cursor, &mut output).map_err(|error| error.0)?;
    Ok(String::from_utf8_lossy(&output).into_owned())
  }

  fn pathlist(&self) -> PathBuf {
    // NUL-delimited repository/staged pairs from the content selection.
    let mut raw = Vec::new();
    for (repository, staged) in self.selections() {
      raw.extend_from_slice(repository.as_bytes());
      raw.push(0);
      raw.extend_from_slice(staged.as_bytes());
      raw.push(0);
    }
    let path = self.root.join("public-paths.bin");
    fs::write(&path, raw).expect("pathlist");
    path
  }

  fn selections(&self) -> Vec<(String, String)> {
    let names = [
      ".gitattributes",
      "-leading.md",
      "alternate.MARKDOWN",
      "asset.bin",
      "café.md",
      "colon:name.md",
      "executable.md",
      "line\nbreak.md",
      "rules/example.md",
      "skills/example/SKILL.md",
      "skills/example/a.txt",
      "skills/example/b.txt",
      "skills/example/references/guide.txt",
      "skills/standalone.md",
      "skills/standalone/SKILL.md",
      "skills/standalone/sidecar.txt",
      "space name.md",
      "supported.md",
    ];
    names
      .iter()
      .map(|name| {
        (
          format!("{}/public/{}", self.vault, name),
          (*name).to_string(),
        )
      })
      .collect()
  }
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
  fs::create_dir_all(to).expect("copy parent");
  for entry in fs::read_dir(from).expect("copy dir") {
    let entry = entry.expect("copy entry");
    let target = to.join(entry.file_name());
    if entry.file_type().expect("copy type").is_dir() {
      copy_tree(&entry.path(), &target);
    } else {
      fs::copy(entry.path(), &target).expect("copy file");
    }
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.root);
  }
}

#[test]
fn accepts_pinned_fixture_and_round_trips_manifest() {
  let fixture = Fixture::new();
  let pathlist = fixture.pathlist();
  let pathlist = pathlist.to_string_lossy().into_owned();
  let output = fixture
    .run(&["--public-paths", &pathlist])
    .expect("plain verification");
  assert!(
    output.contains("verified 18 public files in source and mirror"),
    "unexpected success message: {output}"
  );
  // Manifest round trip, then served entry and batch verification.
  let manifest = fixture.root.join("public.manifest.json");
  let manifest = manifest.to_string_lossy().into_owned();
  fixture
    .run(&[
      "--public-paths",
      &pathlist,
      "--manifest-out",
      &manifest,
    ])
    .expect("manifest-out");
  fixture
    .run(&[
      "--public-paths",
      &pathlist,
      "--verify-manifest",
      &manifest,
    ])
    .expect("verify-manifest");
  let supported = fs::read(fixture.source.join("public/supported.md")).expect("supported body");
  let size = supported.len().to_string();
  let mut argv = fixture.argv(&[
    "--public-paths",
    &pathlist,
    "--verify-manifest",
    &manifest,
    "--verify-entry",
    "supported.md",
    "--verify-entry-size",
    &size,
  ]);
  argv.retain(|argument| argument != "--public-paths" && argument != &pathlist);
  let args = parse_args(&argv).expect("entry args");
  let mut output = Vec::new();
  run_with(&args, &mut Cursor::new(supported), &mut output).expect("verify-entry");
}

#[test]
/// The verifier's manifest codec must stay byte-compatible with the
/// stager's `public_manifest` module and with the retired Python verifier:
/// the manifest sha256 covers the canonical payload INCLUDING its trailing
/// newline. The preparation e2e caught this diverging once (2026-12-23) —
/// the verifier hashed the payload without the newline, accepted only its
/// own manifests, and rejected every real archive.
#[test]
fn manifest_codec_matches_the_stager_and_the_python_digest_scope() {
  let payload = serde_json::json!({
    "schema": "sot-public-tree-manifest-v1",
    "object_format": "sha1",
    "commit": "abc",
    "vault_path": ".",
    "public_tree_id": "def",
    "entries": [
      {"path_base64": "cHVibGljL2E=", "mode": "100644", "kind": "blob", "object_id": "abc"}
    ]
  });
  let stager_bytes =
    super::public_manifest::manifest_document(&payload, 4096).expect("stager manifest");
  super::public_verifier::parse_manifest(&stager_bytes, 4096, 16)
    .expect("the verifier must accept a stager-written manifest");
  // Pin the digest scope to the Python form: compact, sorted, plus a newline.
  let compact = serde_json::to_string(&payload).expect("compact payload");
  let expected = {
    use sha2::{Digest as _, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(compact.as_bytes());
    hasher.update(b"\n");
    hasher.finalize()
  };
  let expected_hex: String = expected.iter().map(|byte| format!("{byte:02x}")).collect();
  let python_style = format!("{{\"payload\":{compact},\"sha256\":\"{expected_hex}\"}}\n");
  super::public_verifier::parse_manifest(python_style.as_bytes(), 4096, 16)
    .expect("the verifier must accept a Python-written manifest");
}

fn rejects_tampered_and_untrusted_manifests() {
  let fixture = Fixture::new();
  let pathlist = fixture.pathlist();
  let pathlist = pathlist.to_string_lossy().into_owned();
  let manifest = fixture.root.join("public.manifest.json");
  let manifest = manifest.to_string_lossy().into_owned();
  fixture
    .run(&["--public-paths", &pathlist, "--manifest-out", &manifest])
    .expect("manifest-out");
  let original = fs::read_to_string(&manifest).expect("manifest bytes");
  let tamper = |name: &str, mutate: fn(&mut String)| {
    let mut changed = original.clone();
    mutate(&mut changed);
    let path = fixture.root.join(format!("manifest-{name}.json"));
    fs::write(&path, changed).expect("tampered manifest");
    path.to_string_lossy().into_owned()
  };
  let cases: Vec<(&str, fn(&mut String))> = vec![
    ("commit", |text| {
      let zero = "0".repeat(40);
      // the fixture commit is a lowercase sha1 hex; swap its first occurrence
      let start = text.find("\"commit\":\"").expect("commit field") + 10;
      text.replace_range(start..start + 40, &zero);
    }),
    ("vault", |text| {
      let start = text.find("\"vault_path\":\"").expect("vault field") + 14;
      let end = text[start..].find('"').expect("vault end") + start;
      text.replace_range(start..end, "different-vault");
    }),
    ("path", |text| {
      let encoded = super::public_verifier::base64_encode(b"not-the-same-file");
      *text = text.replacen(
        "\"path_base64\":\"",
        &format!("\"path_base64\":\"{encoded}\",\"junk\":\""),
        1,
      );
    }),
  ];
  for (name, mutate) in cases {
    let path = tamper(name, mutate);
    let error = fixture
      .run(&[
        "--public-paths",
        &pathlist,
        "--verify-manifest",
        &path,
      ])
      .expect_err("tampered manifest must fail");
    assert!(
      error.contains("manifest does not match the trusted Git commit")
        || error.contains("manifest is not in canonical JSON form")
        || error.contains("manifest digest does not match"),
      "unexpected error for {name}: {error}"
    );
  }
  // Duplicate JSON key rejects before any claim is trusted.
  let duplicate = fixture.root.join("manifest-duplicate.json");
  fs::write(
    &duplicate,
    "{\"payload\":{},\"payload\":{},\"sha256\":\"0000000000000000000000000000000000000000000000000000000000000000\"}\n",
  )
  .expect("duplicate manifest");
  let error = fixture
    .run(&[
      "--public-paths",
      &pathlist,
      "--verify-manifest",
      &duplicate.to_string_lossy(),
    ])
    .expect_err("duplicate keys must fail");
  assert!(
    error.contains("manifest contains a duplicate JSON key"),
    "unexpected error: {error}"
  );
}

#[test]
fn rejects_tree_and_mode_drift() {
  let fixture = Fixture::new();
  let pathlist = fixture.pathlist();
  let pathlist = pathlist.to_string_lossy().into_owned();
  // An extra file in the mirror is uncommitted drift.
  fs::write(fixture.mirror.join("public/extra.md"), "uncommitted extra\n").expect("extra");
  let error = fixture
    .run(&["--public-paths", &pathlist])
    .expect_err("extra file must fail");
  assert!(
    error.contains("contains missing or extra files"),
    "unexpected error: {error}"
  );
  fs::remove_file(fixture.mirror.join("public/extra.md")).expect("remove extra");
  // A missing file is the same failure class.
  fs::remove_file(fixture.mirror.join("public/colon:name.md")).expect("remove colon");
  let error = fixture
    .run(&["--public-paths", &pathlist])
    .expect_err("missing file must fail");
  assert!(
    error.contains("contains missing or extra files")
      || error.contains("No such file or directory"),
    "unexpected error: {error}"
  );
  copy_tree(
    &fixture.source.join("public"),
    &fixture.mirror.join("public"),
  );
  // Mode drift against the pinned executable bit.
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt as _;
    let mut permissions = fs::metadata(fixture.source.join("public/executable.md"))
      .expect("metadata")
      .permissions();
    permissions.set_mode(0o644);
    fs::set_permissions(fixture.source.join("public/executable.md"), permissions).expect("chmod");
    let error = fixture
      .run(&["--public-paths", &pathlist])
      .expect_err("mode drift must fail");
    assert!(
      error.contains("executable mode differs"),
      "unexpected error: {error}"
    );
  }
}

#[test]
fn prepared_shape_tolerates_permalink_and_final_lf_only() {
  let fixture = Fixture::new();
  let pathlist = fixture.pathlist();
  let pathlist = pathlist.to_string_lossy().into_owned();
  // A supported note may gain only its path-derived permalink and lose one LF.
  fs::write(
    fixture.mirror.join("public/supported.md"),
    "---\ntitle: Supported\nid: supported-a\ntype: note\nvisibility: public\npermalink: sot-fixtures/public/supported\n---\n\nSupported body",
  )
  .expect("permalink rewrite");
  fixture
    .run(&["--public-paths", &pathlist, "--prepared-shape"])
    .expect("prepared shape with permalink");
  // Renames are drift.
  fs::rename(
    fixture.mirror.join("public/space name.md"),
    fixture.mirror.join("public/renamed.md"),
  )
  .expect("rename");
  let error = fixture
    .run(&["--public-paths", &pathlist, "--prepared-shape"])
    .expect_err("rename must fail");
  assert!(
    error.contains("prepared mirror paths and entry types differ"),
    "unexpected error: {error}"
  );
  fs::rename(
    fixture.mirror.join("public/renamed.md"),
    fixture.mirror.join("public/space name.md"),
  )
  .expect("restore");
  // Non-Markdown assets must stay byte-identical.
  fs::write(fixture.mirror.join("public/asset.bin"), "Xinary fixture\n").expect("tamper asset");
  let error = fixture
    .run(&["--public-paths", &pathlist, "--prepared-shape"])
    .expect_err("asset drift must fail");
  assert!(
    error.contains("prepared non-Markdown file bytes differ"),
    "unexpected error: {error}"
  );
}

#[test]
fn prepared_shape_enforces_markdown_and_asset_limits() {
  let fixture = Fixture::new();
  let pathlist = fixture.pathlist();
  let pathlist = pathlist.to_string_lossy().into_owned();
  let (file_limit, total_bytes, path_bytes) = source_budgets(&fixture.source.join("public"));
  fs::write(
    fixture.mirror.join("public/alternate.MARKDOWN"),
    "x".repeat(file_limit as usize + 1),
  )
  .expect("oversized markdown");
  let error = fixture
    .run(&[
      "--public-paths",
      &pathlist,
      "--prepared-shape",
      "--max-file-bytes",
      &file_limit.to_string(),
    ])
    .expect_err("oversized markdown must fail");
  assert!(
    error.contains("prepared Markdown exceeds the per-file byte limit"),
    "unexpected error: {error}"
  );
  copy_tree(
    &fixture.source.join("public"),
    &fixture.mirror.join("public"),
  );
  let error = fixture
    .run(&[
      "--public-paths",
      &pathlist,
      "--prepared-shape",
      "--max-total-bytes",
      &total_bytes.to_string(),
    ])
    .expect_err("tiny total budget must fail");
  assert!(error.contains("total byte limit"), "unexpected error: {error}");
  let error = fixture
    .run(&[
      "--public-paths",
      &pathlist,
      "--prepared-shape",
      "--max-shape-path-bytes",
      &path_bytes.to_string(),
    ])
    .expect_err("tiny path budget must fail");
  assert!(
    error.contains("aggregate path byte limit"),
    "unexpected error: {error}"
  );
}

fn source_budgets(root: &std::path::Path) -> (u64, u64, u64) {
  let mut file_limit: u64 = 0;
  let mut total_bytes: u64 = 0;
  let mut path_bytes: u64 = 0;
  let mut stack = vec![(root.to_path_buf(), std::path::PathBuf::new())];
  while let Some((directory, prefix)) = stack.pop() {
    for entry in fs::read_dir(&directory).expect("budget dir") {
      let entry = entry.expect("budget entry");
      let name = entry.file_name();
      let relative = prefix.join(&name);
      path_bytes += relative.to_string_lossy().len() as u64;
      if entry.file_type().expect("budget type").is_dir() {
        stack.push((entry.path(), relative));
      } else {
        let size = entry.metadata().expect("budget metadata").len();
        file_limit = file_limit.max(size);
        total_bytes += size;
      }
    }
  }
  (file_limit, total_bytes, path_bytes)
}

#[test]
fn batch_and_inventory_prefixes_are_fail_closed() {
  let fixture = Fixture::new();
  let pathlist = fixture.pathlist();
  let pathlist = pathlist.to_string_lossy().into_owned();
  let manifest = fixture.root.join("public.manifest.json");
  let manifest = manifest.to_string_lossy().into_owned();
  fixture
    .run(&["--public-paths", &pathlist, "--manifest-out", &manifest])
    .expect("manifest-out");
  let record = |name: &str| -> String {
    let data = fs::read(fixture.source.join("public").join(name)).expect("entry body");
    format!(
      "{{\"path\":\"{}\",\"data\":\"{}\"}}",
      name,
      super::public_verifier::base64_encode(&data)
    )
  };
  // A complete inventory for the claimed prefixes passes.
  let inventory_names = [
    "skills/example/a.txt",
    "skills/example/b.txt",
    "skills/example/references/guide.txt",
    "skills/example/SKILL.md",
    "rules/example.md",
    "skills/standalone.md",
    "skills/standalone/SKILL.md",
    "skills/standalone/sidecar.txt",
  ];
  let inventory = format!(
    "[{}]",
    inventory_names
      .iter()
      .map(|name| record(name))
      .collect::<Vec<_>>()
      .join(",")
  );
  let batch_run = |batch: &str, prefixes: &[&str]| -> Result<String, String> {
    let mut extra = vec![
      "--public-paths".to_string(),
      pathlist.clone(),
      "--verify-manifest".to_string(),
      manifest.clone(),
      "--verify-batch-size".to_string(),
      batch.len().to_string(),
    ];
    for prefix in prefixes {
      extra.push("--verify-complete-prefix".to_string());
      extra.push((*prefix).to_string());
    }
    let argv = fixture.argv(&[]);
    let mut argv: Vec<String> = argv
      .into_iter()
      .chain(extra)
      .collect();
    argv.retain(|argument| argument != "--public-paths" && argument != &pathlist);
    let args = parse_args(&argv).map_err(|error| error.0)?;
    let mut output = Vec::new();
    run_with(
      &args,
      &mut Cursor::new(batch.as_bytes().to_vec()),
      &mut output,
    )
    .map_err(|error| error.0)?;
    Ok(String::from_utf8_lossy(&output).into_owned())
  };
  batch_run(
    &inventory,
    &[
      "skills/",
      "skills/example/",
      "skills/standalone/",
      "@standalone-skills",
      "rules/",
    ],
  )
  .expect("complete inventory");
  // Dropping the standalone sidecar breaks the @standalone-skills claim.
  let incomplete = format!(
    "[{}]",
    inventory_names[..inventory_names.len() - 1]
      .iter()
      .map(|name| record(name))
      .collect::<Vec<_>>()
      .join(",")
  );
  let error = batch_run(
    &incomplete,
    &["skills/standalone/", "@standalone-skills"],
  )
  .expect_err("incomplete inventory must fail");
  assert!(
    error.contains("served public inventory differs from the pinned Git tree"),
    "unexpected error: {error}"
  );
  // Duplicate paths and private paths fail closed.
  let duplicate = format!("[{},{}]", record("skills/example/a.txt"), record("skills/example/a.txt"));
  let error = batch_run(&duplicate, &[]).expect_err("duplicate path must fail");
  assert!(
    error.contains("served public batch contains a duplicate or oversized path"),
    "unexpected error: {error}"
  );
  let private = "[{\"path\":\"../private/private.md\",\"data\":\"\"}]";
  let error = batch_run(private, &[]).expect_err("private path must fail");
  assert!(
    error.contains("Git tree contains an unsafe path component"),
    "unexpected error: {error}"
  );
  let duplicate_key = "[{\"path\":\"supported.md\",\"path\":\"asset.bin\",\"data\":\"\"}]";
  let error = batch_run(duplicate_key, &[]).expect_err("duplicate key must fail");
  assert!(
    error.contains("manifest contains a duplicate JSON key")
      || error.contains("served public batch is invalid JSON"),
    "unexpected error: {error}"
  );
  // Out-of-scope prefixes are rejected before any batch is read.
  let error = batch_run(&inventory, &["private/"]).expect_err("scope must fail");
  assert!(
    error.contains("served public inventory prefix is out of scope"),
    "unexpected error: {error}"
  );
}

#[test]
fn validates_argument_shapes_and_limits() {
  let error = parse_args(&["a".into(), "b".into(), "c".into()])
    .expect_err("positional count");
  assert!(error.0.contains("expected repository"), "{error}");
  let mut argv: Vec<String> = ["repo", "0123456789012345678901234567890123456789", "v", "/s", "/m", "--manifest-out", "/x", "--verify-manifest", "/y"]
    .iter()
    .map(|item| (*item).to_string())
    .collect();
  let error = parse_args(&argv).expect_err("mutually exclusive");
  assert!(
    error.0.contains("--manifest-out and --verify-manifest are mutually exclusive"),
    "{error}"
  );
  argv = ["repo", "0123456789012345678901234567890123456789", "v", "/s", "/m", "--verify-entry", "x.md"]
    .iter()
    .map(|item| (*item).to_string())
    .collect();
  // --verify-entry requires --verify-manifest (checked at run time).
  let args = parse_args(&argv).expect("entry without manifest parses");
  let error = super::public_verifier::run_with(&args, &mut Cursor::new(Vec::new()), &mut Vec::new())
    .expect_err("entry without manifest");
  assert!(
    error.0.contains("--verify-entry requires --verify-manifest"),
    "{error}"
  );
  argv = ["repo", "0123456789012345678901234567890123456789", "v", "/s", "/m", "--max-entries", "0"]
    .iter()
    .map(|item| (*item).to_string())
    .collect();
  let error = parse_args(&argv).expect_err("positive limits");
  assert!(error.0.contains("verification limits must be positive"), "{error}");
  argv = ["repo", "0123456789012345678901234567890123456789", "v", "/s", "/m", "--manifest-out", "/x", "--max-manifest-bytes", "33554433"]
    .iter()
    .map(|item| (*item).to_string())
    .collect();
  let error = parse_args(&argv).expect_err("hard caps");
  assert!(
    error.0.contains("manifest limits exceed the supported hard cap"),
    "{error}"
  );
  argv = ["repo", "0123456789012345678901234567890123456789", "v", "/s", "/m", "--max-entries", "200000"]
    .iter()
    .map(|item| (*item).to_string())
    .collect();
  parse_args(&argv).expect("hard caps only bind manifest modes");
  argv = ["repo", "0123456789012345678901234567890123456789", "v", "relative", "/m"]
    .iter()
    .map(|item| (*item).to_string())
    .collect();
  let error = parse_args(&argv).expect_err("absolute roots");
  assert!(
    error.0.contains("source and mirror roots must be absolute paths"),
    "{error}"
  );
}

#[test]
fn rejects_manifest_output_across_a_mount_boundary() {
  let fixture = Fixture::new();
  let pathlist = fixture.pathlist();
  let pathlist = pathlist.to_string_lossy().into_owned();
  let output = fixture.root.join("manifest.json");
  // The synthetic mapping places `root` on its own mount, mirroring the
  // shell suite's synthetic-mount case: the output may sit outside every
  // protected root and still fail closed at the boundary.
  thread_local! {
    static BOUNDARY: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
  }
  fn synthetic_mount_id(
    directory: &std::os::fd::OwnedFd,
  ) -> super::public_verifier::Result<u64> {
    let Ok(link) = std::fs::read_link(format!(
      "/proc/self/fd/{}",
      std::os::fd::AsRawFd::as_raw_fd(directory)
    )) else {
      return Ok(u64::MAX);
    };
    let boundary = BOUNDARY.with(|cell| {
      cell
        .borrow()
        .as_ref()
        .map(|path| link == *path)
        .unwrap_or(false)
    });
    Ok(if boundary { 1 } else { 2 })
  }
  BOUNDARY.with(|cell| *cell.borrow_mut() = Some(fixture.root.clone()));
  let previous = set_directory_mount_id(Some(synthetic_mount_id));
  let error = fixture
    .run(&[
      "--public-paths",
      &pathlist,
      "--manifest-out",
      &output.to_string_lossy(),
    ])
    .expect_err("boundary output must fail");
  set_directory_mount_id(previous);
  BOUNDARY.with(|cell| *cell.borrow_mut() = None);
  assert!(
    error.contains("manifest output ancestry crosses a mount boundary"),
    "{error}"
  );
  assert!(!output.exists());
}

#[test]
fn rejects_manifest_output_in_protected_roots() {
  let fixture = Fixture::new();
  let pathlist = fixture.pathlist();
  let pathlist = pathlist.to_string_lossy().into_owned();
  for target in [
    fixture.repo.join("manifest-inside.json"),
    fixture.repo.join(".git/manifest-inside.json"),
    fixture.source.join("manifest-inside.json"),
    fixture.mirror.join("manifest-inside.json"),
  ] {
    let target = target.to_string_lossy().into_owned();
    let error = fixture
      .run(&[
        "--public-paths",
        &pathlist,
        "--manifest-out",
        &target,
      ])
      .expect_err("protected output must fail");
    assert!(
      error.contains("manifest output must be outside the repository, source, and mirror roots")
        || error.contains("manifest output ancestry crosses a mount boundary"),
      "unexpected error: {error}"
    );
  }
  // An existing sentinel is never clobbered.
  let sentinel = fixture.root.join("manifest-existing.json");
  fs::write(&sentinel, "manifest sentinel\n").expect("sentinel");
  let error = fixture
    .run(&[
      "--public-paths",
      &pathlist,
      "--manifest-out",
      &sentinel.to_string_lossy(),
    ])
    .expect_err("existing output must fail");
  assert!(error.contains("manifest output already exists"), "{error}");
  assert_eq!(
    fs::read_to_string(&sentinel).expect("sentinel body"),
    "manifest sentinel\n"
  );
}

#[test]
fn rejects_symlinked_public_subtree_and_overlong_commits() {
  let fixture = Fixture::new();
  let pathlist = fixture.pathlist();
  let pathlist = pathlist.to_string_lossy().into_owned();
  // A symlinked public/ subtree is rejected through descriptor-relative opens.
  fs::rename(
    fixture.source.join("public"),
    fixture.source.join("public.saved"),
  )
  .expect("stash public");
  std::os::unix::fs::symlink(fixture.mirror.join("public"), fixture.source.join("public"))
    .expect("symlink public");
  let error = fixture
    .run(&["--public-paths", &pathlist])
    .expect_err("symlinked public must fail");
  assert!(!error.is_empty(), "expected a failure");
  fs::remove_file(fixture.source.join("public")).expect("unlink");
  fs::rename(
    fixture.source.join("public.saved"),
    fixture.source.join("public"),
  )
  .expect("restore public");
  // Commit ids must match the repository's object format exactly.
  let mut argv = fixture.argv(&["--public-paths", &pathlist]);
  argv[1] = fixture.commit[..12].to_string();
  let args = parse_args(&argv).expect("short commit parses");
  let error =
    super::public_verifier::run_with(&args, &mut Cursor::new(Vec::new()), &mut Vec::new())
      .expect_err("short commit");
  assert!(
    error.0.contains("commit must be a lowercase object ID"),
    "{error}"
  );
}

#[test]
fn selection_pathlist_failures_are_tight() {
  let fixture = Fixture::new();
  let bad = fixture.root.join("bad-paths.bin");
  fs::write(&bad, b"only-one-field\0").expect("bad pathlist");
  let error = fixture
    .run(&[
      "--public-paths",
      &bad.to_string_lossy(),
    ])
    .expect_err("odd field count must fail");
  assert!(error.contains("selection pathlist is malformed"), "{error}");
  let mut raw = Vec::new();
  for (repository, staged) in fixture.selections() {
    raw.extend_from_slice(repository.as_bytes());
    raw.push(0);
    raw.extend_from_slice(staged.as_bytes());
    raw.push(0);
  }
  // Duplicate the first pair.
  let first = fixture.selections()[0].clone();
  raw.extend_from_slice(first.0.as_bytes());
  raw.push(0);
  raw.extend_from_slice(first.1.as_bytes());
  raw.push(0);
  let dup = fixture.root.join("dup-paths.bin");
  fs::write(&dup, raw).expect("dup pathlist");
  let error = fixture
    .run(&["--public-paths", &dup.to_string_lossy()])
    .expect_err("duplicate paths must fail");
  assert!(
    error.contains("selection pathlist contains duplicate"),
    "{error}"
  );
}

#[test]
fn vault_root_layout_is_enforced() {
  let fixture = Fixture::new();
  let pathlist = fixture.pathlist();
  let pathlist = pathlist.to_string_lossy().into_owned();
  let directory_input = fixture.root.join("manifest-input-directory");
  fs::create_dir_all(&directory_input).expect("input dir");
  let error = fixture
    .run(&[
      "--public-paths",
      &pathlist,
      "--verify-manifest",
      &directory_input.to_string_lossy(),
    ])
    .expect_err("directory manifest input must fail");
  assert!(
    error.contains("manifest must be a regular file without hard links"),
    "unexpected error: {error}"
  );
  // The default in-process selection also verifies end to end.
  fixture.run(&[]).expect("selection computed in process");
}

#[test]
fn verifier_main_maps_failures_to_exit_one() {
  let code = verifier_main_with(
    &["repo".to_string(), "0".repeat(40)],
    &mut Cursor::new(Vec::new()),
  );
  assert_eq!(code, 1);
}


/// The synthesized public tree must attach top-level directories to the
/// root: a port bug once gave "rules" and "skills" themselves as their own
/// parent (2026-12-23), yielding a wrong public_tree_id — and a rejected
/// manifest — for every real archive. The root id is pinned against real
/// Git's own tree for the fixture's public subtree.
#[test]
fn selected_tree_id_synthesizes_top_level_directories_into_the_root() {
  let fixture = Fixture::new();
  let deadline = super::public_verifier::Deadline::new(30.0);
  let prefix = format!("{}/public/", fixture.vault);
  let listing = Command::new("git")
    .arg("-C")
    .arg(&fixture.repo)
    .args([
      "ls-tree",
      "-r",
      "-z",
      "--full-tree",
      &fixture.commit,
      &format!("{}/public", fixture.vault),
    ])
    .output()
    .expect("ls-tree");
  assert!(listing.status.success(), "fixture public tree lists");
  let mut entries: Vec<(Vec<u8>, Vec<u8>, Vec<u8>)> = Vec::new();
  for record in listing.stdout.split(|byte| *byte == 0).filter(|part| !part.is_empty()) {
    let tab = record.iter().position(|byte| *byte == b'\t').expect("record tab");
    let meta = std::str::from_utf8(&record[..tab]).expect("record meta");
    let mut fields = meta.split_whitespace();
    let mode = fields.next().expect("mode").as_bytes().to_vec();
    let _kind = fields.next().expect("kind");
    let object_id = fields.next().expect("object id").as_bytes().to_vec();
    let staged = record[tab + 1..][prefix.len()..].to_vec();
    entries.push((staged, mode, object_id));
  }
  assert!(
    entries.iter().any(|(path, ..)| path.contains(&b'/')),
    "the fixture public tree must contain nested paths"
  );
  let tree_ids = super::public_verifier::selected_tree_id(
    fixture.repo.to_str().expect("repository path"),
    &entries,
    &deadline,
  )
  .expect("synthesize public tree");
  let root_id = tree_ids.get(&Vec::new()).expect("root tree id");
  let expected = Command::new("git")
    .arg("-C")
    .arg(&fixture.repo)
    .args(["rev-parse", &format!("{}:{}/public", fixture.commit, fixture.vault)])
    .output()
    .expect("rev-parse");
  assert!(expected.status.success(), "real public tree resolves");
  assert_eq!(
    String::from_utf8_lossy(root_id),
    String::from_utf8_lossy(&expected.stdout).trim(),
    "the synthesized root must equal Git's own public subtree"
  );
}


