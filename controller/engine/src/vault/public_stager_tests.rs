//! In-process ports of `tests/test_prepare_public_generation.py`.

use {
  super::public_stager::{
    extract_archive,
    prepare,
    PrepareOptions,
    PreparationError,
  },
  std::{
    fs,
    os::unix::fs::PermissionsExt as _,
    path::PathBuf,
    process::Command,
  },
};

const EXAMPLE: &str = "---\nid: example-a\ntype: fact\nvisibility: public\n---\nPublic synthetic content.\n";
const SECRET: &str = "---\nid: secret-a\ntype: fact\nvisibility: private\n---\nSynthetic private canary.\n";

struct Fixture {
  root: PathBuf,
  repo: PathBuf,
  parent: PathBuf,
}

impl Fixture {
  fn new() -> Self {
    let root = super::public_verifier_tests::test_temp_root().join(format!(
      "sot-public-stage-test-{}-{:?}",
      std::process::id(),
      std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&root);
    let repo = root.join("repo");
    let parent = root.join("generations");
    fs::create_dir_all(repo.join("library/public/rules")).expect("fixture dirs");
    fs::create_dir_all(repo.join("library/private")).expect("fixture dirs");
    fs::write(repo.join("library/public/rules/example.md"), EXAMPLE).expect("fixture file");
    fs::write(repo.join("library/private/secret.md"), SECRET).expect("fixture file");
    let fixture = Self { root, repo, parent };
    fs::create_dir_all(&fixture.parent).expect("parent dir");
    fixture.git(&["init", "--quiet"]);
    fixture
  }

  fn git(&self, args: &[&str]) -> String {
    let output = Command::new("git")
      .arg("-C")
      .arg(&self.repo)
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
  }

  fn commit(&self) -> String {
    self.git(&["add", "library"]);
    self.git(&[
      "-c",
      "user.name=Fixture",
      "-c",
      "user.email=fixture@example.invalid",
      "commit",
      "--quiet",
      "-m",
      "fixture",
    ]);
    self.git(&["rev-parse", "HEAD"]).trim().to_string()
  }

  fn options(&self, commit: &str) -> PrepareOptions {
    PrepareOptions {
      repository: self.repo.clone(),
      commit: commit.to_string(),
      vault: "library".to_string(),
      parent: self.parent.clone(),
      git: PathBuf::from("/usr/bin/git"),
      // The Rust stager verifies in-process; the flag is accepted and
      // ignored, so any existing absolute path satisfies the CLI check.
      verifier: PathBuf::from("/usr/bin/git"),
    }
  }

  fn stage(&self, commit: &str) -> Result<super::public_stager::Generation, PreparationError> {
    prepare(&self.options(commit))
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.root);
  }
}

#[test]
fn verified_generation_excludes_private_and_worktree_changes() {
  let fixture = Fixture::new();
  let commit = fixture.commit();
  fs::write(
    fixture.repo.join("library/public/rules/example.md"),
    "uncommitted change\n",
  )
  .expect("worktree change");
  let generation = fixture.stage(&commit).expect("staging should verify");
  let source_body = fs::read_to_string(generation.source.join("public/rules/example.md"))
    .expect("staged source entry");
  assert_eq!(source_body, EXAMPLE);
  let mirror_body = fs::read_to_string(generation.mirror.join("public/rules/example.md"))
    .expect("staged mirror entry");
  assert_eq!(mirror_body, EXAMPLE);
  assert!(!generation.source.join("private").exists());
  assert!(!generation.mirror.join("private").exists());
  assert!(generation.manifest.is_file());
  let marker = fs::metadata(generation.generation.join("serve-mcp.sh")).expect("marker");
  assert_eq!(marker.permissions().mode() & 0o111, 0);
}

#[test]
fn inherited_git_environment_does_not_redirect_archive() {
  // The projection helper strips every inherited GIT_* redirect before it
  // reaches the repository, so a hostile GIT_DIR cannot repoint the archive.
  let mut command = Command::new("git");
  command.env("GIT_DIR", "/definitely/missing");
  command.env("GIT_WORK_TREE", "/definitely/missing");
  super::public_verifier::git_environment(&mut command);
  let environment: std::collections::HashMap<String, String> = command
    .get_envs()
    .filter_map(|(key, value)| {
      Some((key.to_string_lossy().into_owned(), value?.to_string_lossy().into_owned()))
    })
    .collect();
  assert!(!environment.contains_key("GIT_DIR"));
  assert!(!environment.contains_key("GIT_WORK_TREE"));
  assert!(!environment.contains_key("GIT_INDEX_FILE"));
  assert_eq!(environment.get("GIT_ALLOW_PROTOCOL").map(String::as_str), Some(""));
}

#[test]
fn public_symlink_is_rejected() {
  let fixture = Fixture::new();
  std::os::unix::fs::symlink(
    "../../private/secret.md",
    fixture.repo.join("library/public/rules/link.md"),
  )
  .expect("symlink fixture");
  let error = fixture.stage(&fixture.commit()).expect_err("symlink must fail");
  assert!(
    error.0.contains("tracked symlinks exist in the committed public/ tree"),
    "unexpected error: {error}"
  );
}

#[test]
fn export_ignore_cannot_omit_public_entries() {
  let fixture = Fixture::new();
  fs::write(
    fixture.repo.join("library/public/.gitattributes"),
    "rules/example.md export-ignore\n",
  )
  .expect("gitattributes fixture");
  let error = fixture
    .stage(&fixture.commit())
    .expect_err("export-ignore must fail");
  assert!(
    error
      .0
      .contains("export-ignore or export-subst affects the committed public tree"),
    "unexpected error: {error}"
  );
}

fn tar_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
  let mut archive = Vec::new();
  for (name, body) in entries {
    let mut header = vec![0u8; 512];
    header[..name.len()].copy_from_slice(name.as_bytes());
    header[100..108].copy_from_slice(b"0000644\0");
    header[108..116].copy_from_slice(b"0000000\0");
    header[116..124].copy_from_slice(b"0000000\0");
    header[124..136].copy_from_slice(format!("{:011o}\0", body.len()).as_bytes());
    header[136..148].copy_from_slice(b"00000000000\0");
    header[156] = b'0';
    header[257..262].copy_from_slice(b"ustar");
    header[263..265].copy_from_slice(b"00");
    // checksum: sum of header bytes with the checksum field as spaces
    for byte in header[148..156].iter_mut() {
      *byte = b' ';
    }
    let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
    let sum_bytes = format!("{sum:06o}\0 ");
    header[148..156].copy_from_slice(sum_bytes.as_bytes());
    archive.extend_from_slice(&header);
    archive.extend_from_slice(body);
    let padding = (512 - body.len() % 512) % 512;
    archive.extend(std::iter::repeat(0u8).take(padding));
  }
  // two zero blocks terminate the archive
  archive.extend(std::iter::repeat(0u8).take(1024));
  archive
}

#[test]
fn archive_traversal_is_rejected_before_extraction() {
  let fixture = Fixture::new();
  let archive = tar_bytes(&[("public/../escape", b"x")]);
  let source = fixture.root.join("source");
  let mirror = fixture.root.join("mirror");
  fs::create_dir_all(&source).expect("source root");
  fs::create_dir_all(&mirror).expect("mirror root");
  let error = extract_archive(&archive, &source, &mirror).expect_err("traversal must fail");
  assert!(
    error.0.contains("public archive has an invalid or duplicate path"),
    "unexpected error: {error}"
  );
  assert!(!fixture.root.join("escape").exists());
}

#[test]
fn rejects_abbreviated_commit() {
  let fixture = Fixture::new();
  let commit = fixture.commit();
  let error = fixture
    .stage(&commit[..12])
    .expect_err("abbreviated commit must fail");
  assert!(
    error.0.contains("full lowercase Git object ID"),
    "unexpected error: {error}"
  );
}

#[test]
fn stager_main_reports_failures_on_stderr_shape() {
  // The CLI wrapper formats failures as `public generation preparation
  // failed: {e}`; the underlying PrepareOptions reject non-absolute paths.
  let options = PrepareOptions {
    repository: PathBuf::from("relative-repo"),
    commit: "0".repeat(40),
    vault: "library".to_string(),
    parent: PathBuf::from("relative-parent"),
    git: PathBuf::from("git"),
    verifier: PathBuf::from("verifier"),
  };
  let error = prepare(&options).expect_err("relative paths must fail");
  assert!(
    error.0.contains("must be an absolute path"),
    "unexpected error: {error}"
  );
}

