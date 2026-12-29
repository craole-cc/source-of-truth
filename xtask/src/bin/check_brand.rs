//! Fail the build when legacy brand tokens reappear outside allowlisted surfaces (§1.6).
//!
//! The brand must stay configurable: nothing in the scanned surfaces may hardcode
//! the legacy identity tokens. Legacy compatibility references (migration markers,
//! backup directory names) and the P0b sunset scripts are reported as warnings;
//! every other hit fails the run. `content/`, `documentation/`, and `notes/` are
//! not scanned until P1 (content prose and historical documents keep the brand).
use std::{
  env,
  fs,
  path::{
    Path,
    PathBuf,
  },
  process::ExitCode,
};

const FORBIDDEN: &[&str] = &[
  "SOT",
  "sot-",
  "sot_",
  "Source of Truth",
  "source-of-truth",
  "source_of_truth",
];

/// Lines carrying these substrings are legacy compatibility references —
/// persisted-data contracts (schema ids, on-disk generation directory
/// names, generation-bound digest domains written into state receipts)
/// and pre-rebrand state the product still recognizes — and only warn.
/// Contract tokens are spelled through this list only: they must not
/// spread, and removals land with the matching data migrations.
const LEGACY: &[&str] = &[
  "sot-backup",
  "sot-basic-memory-state-v2",
  "sot-{}-v1",
  "source-of-truth-memory.",
  "sot-docker-content-migration",
  "sot-vault-search-",
  "Managed by Source of Truth",
  "Source of Truth private Vault Search",
  "Source of Truth (",
  "source-of-truth-docker-content-migration",
  ".local/state/source-of-truth",
  "sot-fixtures",
  "sot-public",
  "public/rules/source-of-truth",
  "internal/rules/source-of-truth",
];

/// Surfaces scanned for forbidden tokens. Everything else (content prose,
/// historical documents, the root Cargo.toml brand configuration, the
/// launcher's display name) is intentionally out of scope until P0b/P1.
const SCAN: &[&str] = &[
  "interfaces",
  "controller",
  "macros",
  "configuration",
  "xtask",
  "build",
  "docker",
  "flake.nix",
  ".envrc",
  "compose.yaml",
];

/// Files skipped by surface policy (printed once in the run header).
const SKIP_NOTE: &[(&str, &str)] = &[
  ("Cargo.toml", "workspace brand configuration (metadata values, P0b)"),
  ("app.desktop", "launcher display brand (allowlisted surface)"),
];

const SKIP_DIRS: &[&str] = &["target", ".git", "node_modules", ".direnv", "unselected-files"];
const TEXT_EXTS: &[&str] = &[
  "rs", "toml", "sh", "py", "nix", "json", "yaml", "yml", "md", "txt", "html", "css", "js", "envrc",
];

/// Scripts and JSON fixtures under `build/` and `tests/` are the D8 sunset
/// set (P0b): their remaining tokens are the last cross-language contracts,
/// so hits there warn instead of failing.
fn is_sunset(relative: &Path) -> bool {
  let text = path_text(relative);
  let under_sunset_root = text.starts_with("build/") || text.starts_with("tests/");
  let ext = relative
    .extension()
    .and_then(|extension| extension.to_str())
    .unwrap_or_default();
  under_sunset_root && matches!(ext, "sh" | "py" | "json")
}

fn path_text(path: &Path) -> String {
  path.to_string_lossy().replace('\\', "/")
}

fn main() -> ExitCode {
  // Optional first argument overrides the scan root (the check-brand suite
  // points it at fixture trees); the workspace root is the default.
  let root = env::args_os().nth(1).map_or_else(
    || {
      PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives in a workspace")
        .to_path_buf()
    },
    PathBuf::from,
  );

  println!("check-brand: scanning surfaces for legacy brand tokens");
  for surface in SCAN {
    println!("  scan   {surface}");
  }
  for (path, reason) in SKIP_NOTE {
    println!("  skip   {path} ({reason})");
  }
  println!("  defer  content/, documentation/, notes/ (P1 prose and historical documents)");

  let mut errors: Vec<String> = Vec::new();
  let mut warnings: Vec<String> = Vec::new();
  let mut files_scanned = 0usize;

  for surface in SCAN {
    let absolute = root.join(surface);
    if absolute.is_file() {
      scan_file(&absolute, &root, &mut errors, &mut warnings);
      files_scanned += 1;
    } else if absolute.is_dir() {
      for entry in walk(&absolute) {
        scan_file(&entry, &root, &mut errors, &mut warnings);
        files_scanned += 1;
      }
    } else {
      errors.push(format!("scan surface missing: {surface}"));
    }
  }

  for warning in &warnings {
    println!("warning: {warning}");
  }
  for error in &errors {
    println!("error: {error}");
  }
  println!(
    "check-brand: {files_scanned} files scanned, {} warnings, {} errors",
    warnings.len(),
    errors.len()
  );
  if errors.is_empty() {
    ExitCode::SUCCESS
  } else {
    ExitCode::FAILURE
  }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
  let mut found = Vec::new();
  let Ok(entries) = fs::read_dir(dir) else {
    return found;
  };
  for entry in entries.flatten() {
    let path = entry.path();
    let name = entry.file_name().to_string_lossy().to_string();
    if path.is_dir() {
      if !SKIP_DIRS.contains(&name.as_str()) {
        found.extend(walk(&path));
      }
    } else if path.is_file() {
      found.push(path);
    }
  }
  found
}

fn scan_file(path: &Path, root: &Path, errors: &mut Vec<String>, warnings: &mut Vec<String>) {
  let ext = path
    .extension()
    .and_then(|extension| extension.to_str())
    .unwrap_or_default();
  let is_envrc = path.file_name().is_some_and(|name| name == ".envrc");
  if !TEXT_EXTS.contains(&ext) && !is_envrc {
    return;
  }
  let Ok(contents) = fs::read_to_string(path) else {
    return;
  };
  let relative = path.strip_prefix(root).map_or_else(|_| path_text(path), path_text);
  if path.file_name().is_some_and(|name| name == "check_brand.rs") {
    return; // the checker's own token tables are the policy, not a violation
  }
  let sunset = is_sunset(Path::new(&relative));

  for (index, line) in contents.lines().enumerate() {
    let Some(token) = FORBIDDEN.iter().find(|token| line.contains(**token)) else {
      continue;
    };
    if line.contains("check-brand allowlist:") {
      continue;
    }
    let location = format!("{relative}:{} ({token})", index + 1);
    if LEGACY.iter().any(|legacy| line.contains(legacy)) {
      warnings.push(format!("legacy reference {location}"));
    } else if sunset {
      warnings.push(format!("sunset surface {location}"));
    } else {
      errors.push(location);
    }
  }
}
