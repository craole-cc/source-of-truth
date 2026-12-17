//! CLI contract of `cargo run -p xtask --bin validate-vault`: argument
//! handling, configuration precedence (the shell suite's case 8), and exit
//! codes. Behavior of the walk itself lives in `content/tests`.

use std::{
  fs,
  path::PathBuf,
  process::{
    Command,
    Output,
  },
  sync::atomic::{
    AtomicU64,
    Ordering,
  },
};

const BIN: &str = env!("CARGO_BIN_EXE_validate-vault");

struct Fixture {
  root: PathBuf,
}

static FIXTURE_SEQ: AtomicU64 = AtomicU64::new(0);

impl Fixture {
  fn new(name: &str) -> Self {
    let seq = FIXTURE_SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("validate-vault-cli-{}-{name}-{seq}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("config")).expect("config home exists");
    Self { root }
  }

  /// The command with a hermetic config home and no ambient vault overrides.
  fn command(&self) -> Command {
    let mut command = Command::new(BIN);
    command
      .env("APP_CONFIG_HOME", self.root.join("config"))
      .env_remove("APP_VAULT_ROOT")
      .env_remove("APP_CONFIG")
      .env("PRJ_ROOT", &self.root);
    command
  }

  fn notes(&self) -> PathBuf {
    self.root.join("notes")
  }

  fn write(&self, relative: &str, body: &str) {
    let path = self.root.join(relative);
    if let Some(parent) = path.parent() {
      fs::create_dir_all(parent).expect("fixture directory exists");
    }
    fs::write(path, body).expect("fixture file is written");
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.root);
  }
}

fn stdout(output: &Output) -> String {
  String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
  String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Case 8: the selected vault comes from the environment first, then the
/// configuration file, then the explicit flag — and a missing required
/// configuration fails even when `APP_VAULT_ROOT` points somewhere valid.
#[test]
fn vault_selection_precedence() {
  let fixture = Fixture::new("case8");
  fs::create_dir_all(fixture.notes().join("public")).expect("notes public exists");
  fixture.write("external.vault/public/memory/invalid.md", "invalid external entry\n");

  // APP_VAULT_ROOT selects the external vault.
  let output = fixture
    .command()
    .env("APP_VAULT_ROOT", fixture.root.join("external.vault"))
    .output()
    .expect("validator runs");
  assert!(!output.status.success(), "external vault fails");
  assert!(
    stdout(&output).contains("external.vault/public/memory/invalid.md"),
    "env-selected vault is validated: {}",
    stdout(&output)
  );
  fixture.write(
    "external.vault/public/memory/invalid.md",
    "---\nid: fact-test-entry\ntype: fact\ntitle: Test Entry\n\
     created: 2026-11-28\nmodified: 2026-11-28\nauthor: manual\nsource_tool: manual\n\
     visibility: public\nlifecycle: active\ntags: [test]\n---\n",
  );
  let output = fixture
    .command()
    .env("APP_VAULT_ROOT", fixture.root.join("external.vault"))
    .output()
    .expect("validator runs");
  assert!(
    output.status.success(),
    "valid external vault passes: {}",
    stdout(&output)
  );

  // APP_CONFIG selects the configured vault.
  fixture.write("external.vault/public/memory/invalid.md", "invalid external entry\n");
  let config = fixture.root.join("config.toml");
  fs::write(
    &config,
    format!(
      "default = 'external'\n[vaults.external]\npath = '{}'\n",
      fixture.root.join("external.vault").display()
    ),
  )
  .expect("config is written");
  let output = fixture
    .command()
    .env("APP_CONFIG", &config)
    .output()
    .expect("validator runs");
  assert!(!output.status.success(), "configured vault fails");
  assert!(
    stdout(&output).contains("external.vault/public/memory/invalid.md"),
    "env-configured vault is validated: {}",
    stdout(&output)
  );

  // The explicit --config flag wins over the environment.
  let output = fixture
    .command()
    .args(["--config", &config.display().to_string()])
    .output()
    .expect("validator runs");
  assert!(!output.status.success(), "explicit config fails");
  assert!(
    stdout(&output).contains("external.vault/public/memory/invalid.md"),
    "flag-configured vault is validated: {}",
    stdout(&output)
  );

  // A missing explicit config fails closed.
  let missing = fixture.root.join("missing.toml");
  let output = fixture
    .command()
    .args(["--config", &missing.display().to_string()])
    .output()
    .expect("validator runs");
  assert!(!output.status.success(), "missing explicit config fails");
  assert!(
    stderr(&output).contains("could not read the vault config"),
    "missing config message: {}",
    stderr(&output)
  );

  // A missing config fails even with APP_VAULT_ROOT set: the config is read
  // first, fail-closed.
  let output = fixture
    .command()
    .env("APP_VAULT_ROOT", fixture.root.join("external.vault"))
    .env("APP_CONFIG", &missing)
    .output()
    .expect("validator runs");
  assert!(!output.status.success(), "missing config fails despite APP_VAULT_ROOT");
  assert!(
    stderr(&output).contains("could not read the vault config"),
    "env-missing config message: {}",
    stderr(&output)
  );
}

#[test]
fn default_selection_uses_project_notes() {
  let fixture = Fixture::new("default-notes");
  fixture.write(
    "notes/public/memory/entry.md",
    "---\nid: fact-test-entry\ntype: fact\ntitle: Test Entry\n\
     created: 2026-11-28\nmodified: 2026-11-28\nauthor: manual\nsource_tool: manual\n\
     visibility: public\nlifecycle: active\ntags: [test]\n---\n",
  );
  let output = fixture.command().output().expect("validator runs");
  assert!(output.status.success(), "{}", stdout(&output));
  assert_eq!(
    stdout(&output),
    "vault: 1 entries valid\n",
    "success line matches the shell validator"
  );
}

#[test]
fn explicit_vault_root_flag() {
  let fixture = Fixture::new("explicit-root");
  fixture.write(
    "elsewhere/memory/entry.md",
    "---\nid: fact-test-entry\ntype: fact\ntitle: Test Entry\n\
     created: 2026-11-28\nmodified: 2026-11-28\nauthor: manual\nsource_tool: manual\n\
     visibility: public\nlifecycle: active\ntags: [test]\n---\n",
  );
  fixture.write("elsewhere/memory/bad.md", "invalid entry\n");
  let vault = fixture.root.join("elsewhere");
  let output = fixture
    .command()
    .args(["--vault-root", &vault.display().to_string()])
    .output()
    .expect("validator runs");
  assert!(!output.status.success(), "invalid explicit root fails");
  let text = stdout(&output);
  assert!(
    text.contains("elsewhere/memory/bad.md: frontmatter: file must begin with ---"),
    "explicit root is validated: {text}"
  );
  assert!(text.contains("1 violation(s)"), "count line: {text}");
}

#[test]
fn bad_arguments_exit_two() {
  let fixture = Fixture::new("bad-args");
  for args in [
    vec!["--config"],
    vec!["--vault-root"],
    vec!["--bogus", "value"],
    vec!["extra"],
  ] {
    let output = fixture.command().args(&args).output().expect("validator runs");
    assert_eq!(
      output.status.code(),
      Some(2),
      "usage error for {args:?}: {}",
      stderr(&output)
    );
    assert!(
      stderr(&output).contains("usage: validate-vault"),
      "usage line for {args:?}: {}",
      stderr(&output)
    );
  }
}
