use crate::__internal::prelude::*;

/// Collect the constants generated from `[workspace.package]` and `[workspace.metadata]`.
///
/// # Panics
/// Panics when a required workspace field (`repository`, `license`, or any
/// `workspace.metadata.*` value read here) is missing or has the wrong type.
#[must_use]
pub fn generated_constants(manifest: &Toml) -> Vec<Constant> {
  let metadata = &manifest["workspace"]["metadata"];
  let package = &manifest["workspace"]["package"];
  let repository = package["repository"]
    .as_str()
    .unwrap_or_else(|| panic!("workspace.package.repository must be a string"));
  let license_id = package["license"]
    .as_str()
    .unwrap_or_else(|| panic!("workspace.package.license must be a string"));

  let app_name = text(metadata, "application", "name");
  let slug = text(metadata, "application", "slug");
  let contact_email = text(metadata, "application", "contact_email");
  let copyright_year = text(metadata, "application", "copyright_year");
  let site_url = text(metadata, "application", "site_url");
  let license_name = text(metadata, "application", "license_name");
  let license_file = text(metadata, "application", "license_file");
  let default_branch = text(metadata, "application", "default_branch");

  let license_url = format!("{repository}/blob/{default_branch}/{license_file}");
  let repository_git = format!("{repository}.git");
  let host = text(metadata, "server", "host");
  let port = number(metadata, "server", "port");

  vec![
    string("APP_NAME", app_name),
    string("APP_NAME_LOWER", &app_name.to_lowercase()),
    string("APP_HOME_LABEL", &format!("{app_name} home")),
    string("SITE_URL", site_url),
    string("ENV_PREFIX", text(metadata, "application", "env_prefix")),
    string("APP_CONFIG_DIR", text(metadata, "application", "config_dir")),
    string("REPOSITORY_URL", repository),
    string("REPOSITORY_GIT_URL", &repository_git),
    string("DISCUSSIONS_URL", &format!("{repository}/discussions")),
    string("ISSUES_URL", &format!("{repository}/issues")),
    string("CLONE_COMMAND", &format!("git clone {repository_git}")),
    string("CD_COMMAND", &format!("cd {slug}")),
    string("EMAIL_LINK", &format!("mailto:{contact_email}")),
    string("LICENSE_ID", license_id),
    string("LICENSE_NAME", license_name),
    string("LICENSE_URL", &license_url),
    string("LICENSE_META", &format!("{license_name} · Written in Rust")),
    string("COPYRIGHT_LINE", &format!("© {copyright_year} {app_name}")),
    string(
      "COPYRIGHT_MOBILE_LINE",
      &format!("© {copyright_year} {app_name} · {license_id} · Rust-driven"),
    ),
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
    string("DEFAULT_NOTES_STATE_DIR", text(metadata, "notes", "state_dir")),
    string("DEFAULT_CACHE_DIR", text(metadata, "runtime", "cache_dir")),
    string("RUN_DIR", text(metadata, "runtime", "run_dir")),
    string("APP_REGISTRY_FILE", text(metadata, "runtime", "app_registry")),
    string("APP_LOCK_FILE", text(metadata, "runtime", "lock_file")),
    string("NOTES_REGISTRY_FILE", text(metadata, "runtime", "notes_registry")),
  ]
}

/// Render the generated constants and their prelude hierarchy as Rust source.
#[must_use]
pub fn render(constants: &[Constant]) -> String {
  let mut output = String::new();
  for constant in constants {
    writeln!(
      &mut output,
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
    &mut output,
    "\n/// Every constant generated from workspace metadata.\npub mod __generated {{\n  pub mod __internal {{ pub mod prelude {{ pub use crate::{{{names}}}; }} }}\n  pub use __internal::prelude::*;\n  pub mod prelude {{\n    pub use crate::{{{names}}};"
  )
  .expect("write generated module");
  for constant in constants {
    writeln!(
      &mut output,
      "    pub use crate::{} as GENERATED_{};",
      constant.name, constant.name
    )
    .expect("write generated alias");
  }
  output.push_str("  }\n}\n\npub mod __generated_configuration_prelude {\n");
  for constant in constants {
    writeln!(
      &mut output,
      "  pub use crate::__generated::prelude::GENERATED_{} as CONFIGURATION_GENERATED_{};",
      constant.name, constant.name
    )
    .expect("write configuration alias");
  }
  output.push_str("}\n");
  output
}
