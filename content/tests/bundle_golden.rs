//! Differential goldens: `content::bundles` CLI output must match
//! `build/validate-skill-bundles.py` byte for byte, including exit codes.
//!
//! One documented CLI divergence: the usage line names the bin
//! (`validate-skill-bundles`) where the Python named the script
//! (`validate-skill-bundles.py`); the comparison normalizes it away.

use std::{
  ffi::OsString,
  fs,
  os::unix::ffi::OsStringExt,
  path::PathBuf,
  process::Command,
  sync::atomic::{
    AtomicU64,
    Ordering,
  },
};

const HELPER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../build/validate-skill-bundles.py");

struct Fixture {
  root: PathBuf,
}

impl Fixture {
  fn new(name: &str) -> Self {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
      "bundle-golden-{name}-{}-{}",
      std::process::id(),
      SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("public/skills")).expect("vault root");
    Self { root }
  }

  fn write(&self, relative: &str, body: &str) {
    let path = self.root.join(relative);
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(path, body).expect("write");
  }

  fn bundle(&self, visibility: &str, name: &str, sot_extra: &str) {
    let skill = format!(
      "---\nname: {name}\ndescription: Golden fixture bundle\nmetadata:\n  sot: '{{\"id\":\"skill-{name}\",\"type\":\"skill\",\"title\":\"Golden\",\"created\":\"2026-01-01\",\"modified\":\"2026-01-02\",\"author\":\"manual\",\"source_tool\":\"manual\",\"visibility\":\"{visibility}\",\"lifecycle\":\"active\",\"status\":\"active\",\"tags\":[],\"tools\":[],\"agents\":[],\"secrets\":[],\"version\":1{sot_extra}}}'\n---\nbody\n"
    );
    self.write(&format!("{visibility}/skills/{name}/SKILL.md"), &skill);
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.root);
  }
}

/// Run the Python helper and the Rust CLI on the same vault and compare
/// stdout, stderr and exit status byte for byte.
fn assert_parity(fixture: &Fixture, args: &[String]) {
  let python = Command::new("python3")
    .arg("-I")
    .arg("-B")
    .arg(HELPER)
    .args(args)
    .output()
    .expect("python helper runs");
  let mut out = Vec::new();
  let mut err = Vec::new();
  let code = content::bundles::run_code(args.iter().map(OsString::from), &mut out, &mut err);
  let python_stdout = String::from_utf8_lossy(&python.stdout)
    .replace("validate-skill-bundles.py", "validate-skill-bundles");
  let python_stderr = String::from_utf8_lossy(&python.stderr)
    .replace("validate-skill-bundles.py", "validate-skill-bundles");
  assert_eq!(python_stdout, String::from_utf8_lossy(&out), "stdout diverges for {args:?}");
  assert_eq!(python_stderr, String::from_utf8_lossy(&err), "stderr diverges for {args:?}");
  assert_eq!(python.status.code().expect("python exits"), i32::from(code), "exit diverges for {args:?}");
}

fn strings(values: &[&str]) -> Vec<String> {
  values.iter().map(|value| (*value).to_owned()).collect()
}

#[test]
fn valid_bundle_public_records_and_legacy_modes() {
  let fixture = Fixture::new("valid-public");
  fixture.bundle("public", "demo-bundle", "");
  assert_parity(&fixture, &strings(&["--public-records", fixture.root.to_str().unwrap()]));
  let legacy_out = fixture.root.join("records-a");
  let legacy_out_str = legacy_out.to_str().unwrap().to_owned();
  assert_parity(&fixture, &strings(&[fixture.root.to_str().unwrap(), &legacy_out_str]));
}

#[test]
fn owner_records_carry_companion_fields() {
  let fixture = Fixture::new("owner-records");
  fixture.bundle("internal", "with-companion", ",\"companion\":\"skill-other\"");
  fixture.bundle("private", "private-bundle", "");
  assert_parity(&fixture, &strings(&["--owner-records", "internal", fixture.root.to_str().unwrap()]));
  assert_parity(&fixture, &strings(&["--owner-records", "private", fixture.root.to_str().unwrap()]));
  let legacy_out = fixture.root.join("records-b");
  let legacy_out_str = legacy_out.to_str().unwrap().to_owned();
  assert_parity(&fixture, &strings(&[fixture.root.to_str().unwrap(), &legacy_out_str]));
}

#[test]
fn invalid_bundle_name_and_collision() {
  let fixture = Fixture::new("names");
  fixture.bundle("public", "Bad_Name", "");
  fixture.write("public/skills/collide.md", "standalone\n");
  fixture.bundle("public", "collide", "");
  assert_parity(&fixture, &strings(&["--public-records", fixture.root.to_str().unwrap()]));
}

#[test]
fn symlink_and_non_regular_entries() {
  let fixture = Fixture::new("entries");
  fixture.bundle("public", "good-bundle", "");
  std::os::unix::fs::symlink("good-bundle", fixture.root.join("public/skills/linked")).expect("symlink");
  let fifo = fixture.root.join("public/skills/pipe");
  let made = Command::new("mkfifo").arg(&fifo).status().expect("mkfifo runs");
  assert!(made.success(), "fifo created");
  assert_parity(&fixture, &strings(&["--public-records", fixture.root.to_str().unwrap()]));
}

#[test]
fn unsafe_name_aborts_listing() {
  let fixture = Fixture::new("unsafe");
  fixture.bundle("public", "good-bundle", "");
  let bad = std::ffi::OsString::from_vec(b"bad\nname".to_vec());
  fs::create_dir(fixture.root.join("public/skills").join(bad)).expect("unsafe dir");
  assert_parity(&fixture, &strings(&["--public-records", fixture.root.to_str().unwrap()]));
}

#[test]
fn secret_scan_and_deep_and_long_paths() {
  let fixture = Fixture::new("bounds");
  fixture.bundle("public", "leaky", "");
  fixture.write("public/skills/leaky/notes.md", "token ghp_0123456789abcdefghij012345\n");
  fixture.bundle("public", "deep", "");
  let mut deep = fixture.root.join("public/skills/deep");
  for index in 1..=17 {
    deep = deep.join(format!("d{index}"));
  }
  fixture.write(&deep.join("leaf.md").strip_prefix(&fixture.root).unwrap().to_string_lossy(), "leaf\n");
  fixture.bundle("public", "long-names", "");
  let wide = "x".repeat(240);
  fixture.write(
    &format!("public/skills/long-names/{wide}/{wide}/{wide}/{wide}/{wide}.md"),
    "wide\n",
  );
  assert_parity(&fixture, &strings(&["--public-records", fixture.root.to_str().unwrap()]));
}

#[test]
fn skill_md_requirements() {
  let fixture = Fixture::new("skill-requirements");
  fixture.bundle("public", "no-skill-file", "");
  fixture.write("public/skills/no-skill-file/other.md", "body\n");
  fixture.bundle("public", "nested", "");
  fixture.write("public/skills/nested/references/SKILL.md", "nested\n");
  fixture.bundle("public", "wrong-name", "");
  let renamed = fixture
    .root
    .join("public/skills/wrong-name/SKILL.md");
  let body = fs::read_to_string(&renamed).unwrap().replace("name: wrong-name", "name: other");
  fs::write(&renamed, body).unwrap();
  assert_parity(&fixture, &strings(&["--public-records", fixture.root.to_str().unwrap()]));
}

#[test]
fn sot_schema_rejections() {
  let fixture = Fixture::new("sot-schema");
  fixture.bundle("public", "bad-status", ",\"status\":\"retired\"");
  let skill = fixture.root.join("public/skills/bad-status/SKILL.md");
  let body = fs::read_to_string(&skill).unwrap().replace("\"status\":\"retired\"", "\"status\":\"active\"");
  fs::write(&skill, body).unwrap();
  // Unknown frontmatter field on a second bundle.
  fixture.bundle("public", "bad-field", "");
  fixture.write(
    "public/skills/bad-field/SKILL.md",
    "---\nname: bad-field\ndescription: x\nsurprise: y\nmetadata:\n  sot: '{}'\n---\nbody\n",
  );
  assert_parity(&fixture, &strings(&["--public-records", fixture.root.to_str().unwrap()]));
}

#[test]
fn gitkeep_and_standalone_files_are_skipped() {
  let fixture = Fixture::new("skip-entries");
  fixture.bundle("public", "demo-bundle", "");
  fixture.write("public/skills/.gitkeep", "");
  fixture.write("public/skills/companion.md", "standalone\n");
  assert_parity(&fixture, &strings(&["--public-records", fixture.root.to_str().unwrap()]));
}

#[test]
fn too_many_files_fails() {
  let fixture = Fixture::new("file-limit");
  fixture.bundle("public", "many-files", "");
  for index in 0..=512 {
    fixture.write(&format!("public/skills/many-files/f{index:03}.md"), "x\n");
  }
  assert_parity(&fixture, &strings(&["--public-records", fixture.root.to_str().unwrap()]));
}

#[test]
fn usage_owner_vocabulary_and_resolution_failures() {
  let fixture = Fixture::new("cli-errors");
  assert_parity(&fixture, &strings(&[]));
  assert_parity(&fixture, &strings(&["--owner-records", "public", fixture.root.to_str().unwrap()]));
  let missing = fixture.root.join("missing");
  assert_parity(&fixture, &strings(&["--public-records", missing.to_str().unwrap()]));
  // The Python leaves the legacy-mode resolve outside its try: a missing vault
  // exits 1 with a traceback whose final line is the exception repr. Compare
  // stdout, exit and that final line (the traceback body is runtime detail).
  let args = strings(&[missing.to_str().unwrap(), "unused-out"]);
  let python = Command::new("python3")
    .arg("-I")
    .arg("-B")
    .arg(HELPER)
    .args(&args)
    .output()
    .expect("python helper runs");
  let mut out = Vec::new();
  let mut err = Vec::new();
  let code = content::bundles::run_code(args.iter().map(OsString::from), &mut out, &mut err);
  assert!(python.stdout.is_empty() && out.is_empty(), "no stdout on resolve failure");
  assert_eq!(python.status.code().expect("python exits"), 1);
  assert_eq!(code, 1);
  let python_last_line = String::from_utf8_lossy(&python.stderr);
  let python_last_line = python_last_line.lines().last().expect("traceback ends");
  assert_eq!(String::from_utf8_lossy(&err).trim_end(), python_last_line);
}
