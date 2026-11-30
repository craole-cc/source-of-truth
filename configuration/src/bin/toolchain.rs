//! Read the workspace toolchain and emit shell defaults.
use sot_configuration::__internal::prelude::*;

fn run() -> Result<()> {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .ok_or(Error::MissingWorkspaceMetadata("workspace root"))?;
  let manifest_text = read_to_string(root.join("Cargo.toml")).map_err(Error::ReadWorkspaceManifest)?;
  let manifest: toml::Value = toml::from_str(&manifest_text).map_err(Error::ParseWorkspaceManifest)?;
  let toolchain = &manifest["workspace"]["metadata"]["toolchain"];
  let channel = toolchain["channel"]
    .as_str()
    .ok_or(Error::MissingWorkspaceMetadata("Rust channel"))?;
  match args().nth(1).as_deref() {
    Some("describe") => println!(
      "{}",
      toml::to_string(toolchain).map_err(|error| Error::Toolchain(error.to_string()))?
    ),
    Some("env") => {
      let vault = root.join(DEFAULT_VAULT_ROOT);
      let vault = vault
        .to_str()
        .ok_or(Error::MissingWorkspaceMetadata("Unicode vault path"))?;
      let quoted = vault.replace('\'', "'\\''");
      println!("if [ \"${{SOT_VAULT_ROOT+set}}\" != set ]; then export SOT_VAULT_ROOT='{quoted}'; fi");
    }
    Some("check") => {
      let output = Command::new(var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .args(["--print", "sysroot"])
        .output()
        .map_err(Error::RunRustc)?;
      if !output.status.success() {
        return Err(Error::Toolchain("cannot determine Rust sysroot".into()));
      }
      let sysroot = String::from_utf8(output.stdout).map_err(Error::InvalidSysroot)?;
      let sysroot = Path::new(sysroot.trim());
      let manifest_path = sysroot.join("lib/rustlib/multirust-channel-manifest.toml");
      let matches = if manifest_path.exists() {
        let installed_text = read_to_string(manifest_path).map_err(Error::ReadInstalledManifest)?;
        let installed: toml::Value = toml::from_str(&installed_text).map_err(Error::ParseInstalledManifest)?;
        installed["date"].as_str() == channel.strip_prefix("nightly-")
      } else {
        sysroot.starts_with("/nix/store") && sysroot.to_string_lossy().ends_with(channel)
      };
      if !matches {
        return Err(Error::Toolchain(format!("Rust toolchain does not match {channel}")));
      }
      for (component, path) in [
        ("rust-src", "lib/rustlib/src/rust/library"),
        ("rust-analyzer", "bin/rust-analyzer"),
        ("clippy", "bin/cargo-clippy"),
        ("rustfmt", "bin/rustfmt"),
      ] {
        if toolchain["components"]
          .as_array()
          .ok_or(Error::MissingWorkspaceMetadata("toolchain components"))?
          .iter()
          .any(|v| v.as_str() == Some(component))
          && !sysroot.join(path).exists()
        {
          return Err(Error::Toolchain(format!("missing {component}")));
        }
      }
      println!("Rust toolchain matches {channel}");
    }
    _ => return Err(Error::Toolchain("usage: toolchain {describe|env|check}".into())),
  }
  Ok(())
}

fn run_report() -> Report<()> {
  run().map_err(miette::Report::new)
}

fn main() {
  if let Err(report) = run_report() {
    error!(report = ?report, "workspace toolchain failed");
    exit(1);
  }
}
