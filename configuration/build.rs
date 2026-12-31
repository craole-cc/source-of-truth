use {
  std::{
    env::var_os,
    fmt::Write as _,
    fs::{
      read_to_string,
      write,
    },
    path::PathBuf,
    process::Command,
  },
  toml::{
    self,
    Value as Toml,
  },
};

/// A constant generated from workspace metadata.
struct Constant {
  name: &'static str,
  kind: &'static str,
  value: String,
}

fn text<'a>(metadata: &'a Toml, table: &str, key: &str) -> &'a str {
  metadata[table][key]
    .as_str()
    .unwrap_or_else(|| panic!("workspace.metadata.{table}.{key} must be a string"))
}

fn number(metadata: &Toml, table: &str, key: &str) -> i64 {
  metadata[table][key]
    .as_integer()
    .unwrap_or_else(|| panic!("workspace.metadata.{table}.{key} must be an integer"))
}

fn string(name: &'static str, value: &str) -> Constant {
  Constant {
    name,
    kind: "&str",
    value: format!("{value:?}"),
  }
}

/// The source revision this build was made from. `APP_BUILD_REVISION`
/// (set from the publish workflow's Docker build-arg) wins, then the
/// enclosing checkout's HEAD, else "unknown" (source without `.git`).
fn build_revision() -> String {
  println!("cargo:rerun-if-env-changed=APP_BUILD_REVISION");
  if let Some(value) = var_os("APP_BUILD_REVISION") {
    let value = value.to_string_lossy().trim().to_owned();
    if !value.is_empty() {
      return value;
    }
  }
  let head = Command::new("git").args(["rev-parse", "HEAD"]).output();
  match head {
    Ok(output) if output.status.success() => {
      watch_git_head();
      String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }
    _ => "unknown".to_owned(),
  }
}

/// Ask Cargo to rerun this script when the checkout's HEAD moves, so a
/// plain local rebuild does not keep serving the previous commit.
fn watch_git_head() {
  let git_dir = Command::new("git").args(["rev-parse", "--git-dir"]).output();
  let Ok(output) = git_dir else {
    return;
  };
  if !output.status.success() {
    return;
  }
  let git_dir = String::from_utf8_lossy(&output.stdout).trim().to_owned();
  let mut git_dir = PathBuf::from(&git_dir);
  if git_dir.is_relative() {
    let manifest_dir = var_os("CARGO_MANIFEST_DIR").unwrap_or_default();
    git_dir = PathBuf::from(manifest_dir).join(git_dir);
  }
  for watched in ["HEAD", "packed-refs"] {
    let path = git_dir.join(watched);
    if path.exists() {
      println!("cargo:rerun-if-changed={}", path.display());
    }
  }
}

fn integer(name: &'static str, kind: &'static str, value: i64) -> Constant {
  Constant {
    name,
    kind,
    value: value.to_string(),
  }
}

fn main() {
  println!("cargo:rerun-if-changed=../Cargo.toml");
  let manifest = read_to_string("../Cargo.toml").expect("read workspace manifest");
  let manifest: Toml = toml::from_str(&manifest).expect("parse workspace manifest");
  let metadata = &manifest["workspace"]["metadata"];

  let host = text(metadata, "server", "host");
  let port = number(metadata, "server", "port");
  let slug = text(metadata, "application", "slug");
  let name = text(metadata, "application", "name");
  let short = text(metadata, "application", "short");
  let repository = text(metadata, "application", "repository");
  let revision = build_revision();
  let revision_is_oid = revision.len() >= 7 && revision.bytes().all(|byte| byte.is_ascii_hexdigit());
  let revision_short = if revision_is_oid {
    revision[..7].to_owned()
  } else {
    revision.clone()
  };
  let commit_url = if revision_is_oid {
    format!("{repository}/commit/{revision}")
  } else {
    repository.to_owned()
  };
  // Metadata strings may embed {slug}/{name} placeholders so a rebrand stays a
  // single Cargo.toml edit (R3); expansion happens once, here.
  #[allow(clippy::literal_string_with_formatting_args)]
  let expand = |value: &str| value.replace("{slug}", slug).replace("{name}", name);

  // Single source of truth: add a constant here and it is both defined and
  // re-exported through `__generated::prelude`.
  let constants = [
    string("APP_NAME", name),
    string("APP_SHORT", short),
    string("ENV_PREFIX", text(metadata, "application", "env_prefix")),
    string("DEFAULT_VAULT_ROOT", text(metadata, "vault", "root")),
    string("DEFAULT_VAULT_PUBLIC", text(metadata, "vault", "public")),
    string("DEFAULT_SERVER_HOST", host),
    integer("DEFAULT_SERVER_PORT", "u16", port),
    integer(
      "DEFAULT_SERVER_PORT_SPAN",
      "u16",
      number(metadata, "server", "port_span"),
    ),
    string("DEFAULT_SERVER_ADDRESS", &format!("{host}:{port}")),
    string("DEFAULT_SERVER_URL", &format!("http://{host}:{port}")),
    integer("DEFAULT_NOTES_PORT", "u16", number(metadata, "notes", "port")),
    integer("DEFAULT_NOTES_PORT_SPAN", "u16", number(metadata, "notes", "port_span")),
    integer(
      "NOTES_STARTUP_TIMEOUT_MS",
      "u64",
      number(metadata, "notes", "startup_timeout_ms"),
    ),
    integer(
      "NOTES_POLL_INTERVAL_MS",
      "u64",
      number(metadata, "notes", "poll_interval_ms"),
    ),
    string("DEFAULT_NOTES_STATE_DIR", &expand(text(metadata, "notes", "state_dir"))),
    string("DEFAULT_CACHE_DIR", text(metadata, "runtime", "cache_dir")),
    string("RUN_DIR", text(metadata, "runtime", "run_dir")),
    string("APP_REGISTRY_FILE", text(metadata, "runtime", "app_registry")),
    string("APP_LOCK_FILE", text(metadata, "runtime", "lock_file")),
    string("NOTES_REGISTRY_FILE", text(metadata, "runtime", "notes_registry")),
    string("APP_SLUG", slug),
    string("SESSION_COOKIE", &format!("{slug}-local")),
    string("PUBLIC_SESSION_COOKIE", &format!("{slug}-public")),
    string("COLLABORATOR_SESSION_COOKIE", &format!("{slug}-collaborator")),
    string("MCP_SERVER_JSON_ID", slug),
    string("MCP_SERVER_TOML_ID", &slug.replace('-', "_")),
    string("MEMORY_PREFIX", &format!("{slug}-memory.")),
    string("REPOSITORY_URL", repository),
    string("LICENSE_URL", &format!("{repository}/blob/main/LICENSE")),
    string("FOOTER_DISCUSSIONS_URL", &format!("{repository}/discussions")),
    string("FOOTER_ISSUES_URL", &format!("{repository}/issues")),
    string("CLONE_COMMAND", &format!("git clone {repository}.git")),
    string("CLONE_DIR", slug),
    string("MCP_CLIENT_ID", &format!("{slug}-public")),
    string("APP_NAME_LOWER", &name.to_lowercase()),
    string("HOME_LABEL", &format!("{name} home")),
    string("FOOTER_LEGAL", &format!("© 2026 {name}")),
    string("FOOTER_LEGAL_TAGLINE", &format!("© 2026 {name} · MIT · Rust-driven")),
    string("BUILD_REVISION", &revision),
    string("BUILD_REVISION_SHORT", &revision_short),
    string("REPOSITORY_COMMIT_URL", &commit_url),
    string("NOTES_BACK_LABEL", &format!("Back to {name}")),
    string("BACKUP_DIR_NAME", &format!("{slug}-backup")),
    // Pre-rebrand identifier still recognized on existing repositories; the
    // check-brand allowlist carries a legacy section for entries like this.
    string("LEGACY_BACKUP_DIR_NAME", "sot-backup"),
  ];

  let mut output = String::new();
  write_constants(&constants, &mut output);
  write(
    PathBuf::from(var_os("OUT_DIR").expect("OUT_DIR")).join("metadata.rs"),
    output,
  )
  .expect("write metadata");
}

fn write_constants(constants: &[Constant], output: &mut String) {
  for constant in constants {
    writeln!(
      output,
      "pub const {}: {} = {};",
      constant.name, constant.kind, constant.value
    )
    .expect("write generated constant");
  }

  let names = constants
    .iter()
    .map(|constant| constant.name)
    .collect::<Vec<_>>()
    .join(", ");
  writeln!(
    output,
    "\n/// Every constant generated from workspace metadata.\npub mod __generated {{\n  pub mod __internal {{ pub mod prelude {{ pub use crate::{{{names}}}; }} }}\n  pub use __internal::prelude::*;\n  pub mod prelude {{\n    pub use crate::{{{names}}};"
  )
  .expect("write generated module");
  for constant in constants {
    writeln!(
      output,
      "    pub use crate::{} as GENERATED_{};",
      constant.name, constant.name
    )
    .expect("write generated alias");
  }
  output.push_str("  }\n}\n\npub mod __generated_configuration_prelude {\n");
  for constant in constants {
    writeln!(
      output,
      "  pub use crate::__generated::prelude::GENERATED_{} as CONFIGURATION_GENERATED_{};",
      constant.name, constant.name
    )
    .expect("write configuration alias");
  }
  output.push_str("}\n");
}
