use {
  std::{
    env::var_os,
    fmt::Write as _,
    fs::{
      read_to_string,
      write,
    },
    path::PathBuf,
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
