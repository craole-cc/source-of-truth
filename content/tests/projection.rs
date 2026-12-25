//! Selection tests over disposable Git repositories: the flag decides
//! markdown publication, assets follow their directory's entry set, and
//! contract violations fail the whole projection closed.

use {
  content::projection::{
    self,
    public_paths,
  },
  std::{
    fs,
    path::{
      Path,
      PathBuf,
    },
    process::Command,
    sync::atomic::{
      AtomicU64,
      Ordering,
    },
  },
};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
  root: PathBuf,
}

impl Fixture {
  fn new(files: &[(&str, &str)]) -> Self {
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("content-projection-{}-{sequence}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create fixture root");
    git(&root, &["init", "--quiet"]);
    for (path, contents) in files {
      let full = root.join(path);
      fs::create_dir_all(full.parent().expect("parent")).expect("create parent");
      fs::write(&full, contents).expect("write fixture");
      if path
        .rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("sh"))
      {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&full, fs::Permissions::from_mode(0o755)).expect("chmod fixture");
      }
    }
    git(&root, &["add", "-A"]);
    git(
      &root,
      &[
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=fixture@example.invalid",
        "commit",
        "--quiet",
        "-m",
        "fixture",
      ],
    );
    Self { root }
  }

  fn revision(&self) -> String {
    String::from_utf8(
      Command::new("git")
        .arg("-C")
        .arg(&self.root)
        .args(["rev-parse", "HEAD"])
        .output()
        .expect("rev-parse")
        .stdout,
    )
    .expect("utf8")
    .trim()
    .to_owned()
  }

  fn select(&self, prefix: &str) -> Result<Vec<String>, projection::Error> {
    public_paths(Path::new("git"), &self.root, &self.revision(), prefix)
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.root);
  }
}

fn git(repository: &Path, arguments: &[&str]) {
  let status = Command::new("git")
    .arg("-C")
    .arg(repository)
    .args(arguments)
    .status()
    .expect("run git");
  assert!(status.success(), "git {arguments:?} failed");
}

const PUBLIC: &str = "---\nid: fact-public\ntype: fact\nvisibility: public\n---\nPublic body.\n";
const PRIVATE: &str = "---\nid: fact-private\ntype: fact\nvisibility: private\n---\nPrivate body.\n";
const ABSENT: &str = "---\nid: fact-absent\ntype: fact\n---\nAbsent body.\n";

const BUNDLE_SKILL: &str = "---\nname: synthetic-bundle\ndescription: A synthetic bundle.\nmetadata:\n  sot: '{\"id\":\"skill-synthetic-bundle\",\"type\":\"skill\",\"title\":\"Synthetic bundle\",\"created\":\"2026-12-03\",\"modified\":\"2026-12-03\",\"author\":\"manual\",\"source_tool\":\"manual\",\"visibility\":\"public\",\"lifecycle\":\"active\",\"tags\":[],\"version\":1,\"status\":\"active\",\"tools\":[],\"agents\":[\"pi\"],\"secrets\":[]}'\n---\nBundle body.\n";

/// A schema-conformant bundle publishes from its documented placement and
/// keeps its non-markdown resources through the all-public directory rule.
#[test]
fn selects_bundle_records_at_their_documented_placement() {
  let fixture = Fixture::new(&[
    ("vault/public/skills/synthetic-bundle/SKILL.md", BUNDLE_SKILL),
    ("vault/public/skills/synthetic-bundle/reference.txt", "sidecar bytes"),
    ("vault/private/secret.md", PRIVATE),
  ]);
  let selected = fixture.select("vault").expect("bundle selection succeeds");
  assert_eq!(
    selected,
    vec![
      "vault/public/skills/synthetic-bundle/SKILL.md".to_owned(),
      "vault/public/skills/synthetic-bundle/reference.txt".to_owned(),
    ]
  );
}

/// A bundle record that declares public visibility outside its documented
/// placement fails the whole selection closed instead of publishing.
#[test]
fn misplaced_bundle_records_fail_the_selection_closed() {
  let fixture = Fixture::new(&[
    ("vault/private/skills/synthetic-bundle/SKILL.md", BUNDLE_SKILL),
  ]);
  let error = fixture.select("vault").expect_err("misplaced bundle rejected");
  assert!(
    matches!(error, projection::Error::BundlePlacement { .. }),
    "unexpected error: {error:?}"
  );
}

#[test]
fn selects_flagged_markdown_regardless_of_path() {
  let fixture = Fixture::new(&[
    ("vault/public/by-path.md", PUBLIC),
    ("vault/internal/by-flag.md", PUBLIC),
    ("vault/public/not-public.md", PRIVATE),
    ("vault/private/absent.md", ABSENT),
  ]);
  let selected = fixture.select("vault").expect("selection");
  assert_eq!(selected, vec!["vault/internal/by-flag.md", "vault/public/by-path.md"]);
}

#[test]
fn quoted_and_uppercase_markdown_count() {
  let fixture = Fixture::new(&[
    (
      "vault/public/quoted.md",
      "---\nid: fact-a\ntype: fact\nvisibility: \"public\"\n---\n",
    ),
    (
      "vault/notes/upper.MARKDOWN",
      "---\nid: fact-b\ntype: fact\nvisibility: public\n---\n",
    ),
  ]);
  let selected = fixture.select("vault").expect("selection");
  assert_eq!(selected, vec!["vault/notes/upper.MARKDOWN", "vault/public/quoted.md"]);
}

#[test]
fn assets_follow_their_directory_entry_set() {
  let fixture = Fixture::new(&[
    ("vault/public/bundle/SKILL.md", PUBLIC),
    ("vault/public/bundle/sidecar.txt", "resource\n"),
    ("vault/public/bundle/references/guide.txt", "guide\n"),
    ("vault/gallery/mixed.md", PRIVATE),
    ("vault/gallery/mixed.png", "png\n"),
    ("vault/internal/orphan.png", "png\n"),
    ("vault/public/.gitattributes", "* text=auto\n"),
  ]);
  let selected = fixture.select("vault").expect("selection");
  assert_eq!(
    selected,
    vec![
      "vault/public/.gitattributes",
      "vault/public/bundle/SKILL.md",
      "vault/public/bundle/references/guide.txt",
      "vault/public/bundle/sidecar.txt",
    ]
  );
}

#[test]
fn mixed_directories_publish_no_assets() {
  let fixture = Fixture::new(&[
    ("vault/public/note.md", PUBLIC),
    ("vault/public/other.md", PRIVATE),
    ("vault/public/photo.jpg", "jpg\n"),
  ]);
  let selected = fixture.select("vault").expect("selection");
  assert_eq!(selected, vec!["vault/public/note.md"]);
}

#[test]
fn contract_violations_fail_the_projection() {
  let unknown = Fixture::new(&[
    (
      "vault/public/a.md",
      "---\nid: fact-a\ntype: fact\nvisibility: banana\n---\n",
    ),
    ("vault/public/b.md", PUBLIC),
  ]);
  let error = unknown.select("vault").expect_err("unknown visibility");
  assert!(error.to_string().contains("must be private, internal, or public"));

  let bare = Fixture::new(&[("vault/public/a.md", "no frontmatter\n"), ("vault/public/b.md", PUBLIC)]);
  let error = bare.select("vault").expect_err("missing fence");
  assert!(error.to_string().contains("must begin with ---"));

  let identity = Fixture::new(&[("vault/public/a.md", "---\nvisibility: public\n---\n")]);
  let error = identity.select("vault").expect_err("missing identity");
  assert!(error.to_string().contains("id and type"));
}

#[test]
fn symlinks_and_bad_revisions_fail_closed() {
  let fixture = Fixture::new(&[("vault/public/a.md", PUBLIC)]);
  std::os::unix::fs::symlink("a.md", fixture.root.join("vault/public/link.md")).expect("symlink");
  git(&fixture.root, &["add", "-A"]);
  git(
    &fixture.root,
    &[
      "-c",
      "user.name=Fixture",
      "-c",
      "user.email=fixture@example.invalid",
      "commit",
      "--quiet",
      "-m",
      "link",
    ],
  );
  let error = fixture.select("vault").expect_err("symlink");
  assert!(
    error
      .to_string()
      .contains("tracked symlinks exist in the committed public/ tree")
  );

  assert!(matches!(
    public_paths(Path::new("git"), &fixture.root, "abc123", "vault"),
    Err(projection::Error::Revision)
  ));
}

#[test]
fn materialize_strips_vault_and_area_and_keeps_exec_bits() {
  use std::os::unix::fs::PermissionsExt;
  let fixture = Fixture::new(&[
    ("vault/public/x.md", PUBLIC),
    ("vault/internal/by-flag.md", PUBLIC),
    ("vault/public/deploy.sh", "echo hi\n"),
  ]);
  let output = std::env::temp_dir().join(format!("content-materialize-{}", std::process::id()));
  let _ = fs::remove_dir_all(&output);
  let staged = projection::materialize(
    Path::new("git"),
    &fixture.root,
    &fixture.revision(),
    "vault",
    "public",
    &output,
  )
  .expect("materialize");
  let pairs: Vec<(&str, &str)> = staged
    .iter()
    .map(|entry| (entry.repository_path.as_str(), entry.staged_path.as_str()))
    .collect();
  assert_eq!(
    pairs,
    vec![
      ("vault/internal/by-flag.md", "internal/by-flag.md"),
      ("vault/public/deploy.sh", "deploy.sh"),
      ("vault/public/x.md", "x.md"),
    ]
  );
  assert_eq!(
    fs::read_to_string(output.join("public/x.md")).expect("staged content"),
    PUBLIC
  );
  let mode = fs::metadata(output.join("public/deploy.sh"))
    .expect("deploy metadata")
    .permissions()
    .mode();
  assert_eq!(mode & 0o777, 0o755);
  let _ = fs::remove_dir_all(&output);
}

#[test]
fn empty_selection_is_ok_and_prefix_is_respected() {
  let fixture = Fixture::new(&[("vault/private/a.md", PRIVATE), ("other/public.md", PUBLIC)]);
  assert_eq!(fixture.select("vault").expect("selection"), Vec::<String>::new());
  assert_eq!(fixture.select("other").expect("selection"), vec!["other/public.md"]);
}
