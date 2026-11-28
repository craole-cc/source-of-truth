//! Read the workspace toolchain and emit shell defaults.
use std::{
  env,
  error::Error,
  fs,
  path::Path,
  process::Command,
};

fn run() -> Result<(), Box<dyn Error>> {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .ok_or("missing workspace root")?;
  let manifest: toml::Value = toml::from_str(&fs::read_to_string(root.join("Cargo.toml"))?)?;
  let toolchain = &manifest["workspace"]["metadata"]["toolchain"];
  let channel = toolchain["channel"].as_str().ok_or("missing Rust channel")?;
  match env::args().nth(1).as_deref() {
    Some("describe") => println!("{}", toml::to_string(toolchain)?),
    Some("env") => {
      let vault = root.join(configuration::DEFAULT_VAULT_ROOT);
      let vault = vault.to_str().ok_or("vault path is not Unicode")?;
      let quoted = vault.replace('\'', "'\\''");
      println!("if [ \"${{SOT_VAULT_ROOT+set}}\" != set ]; then export SOT_VAULT_ROOT='{quoted}'; fi");
    }
    Some("check") => {
      let output = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .args(["--print", "sysroot"])
        .output()?;
      if !output.status.success() {
        return Err("cannot determine Rust sysroot".into());
      }
      let sysroot = String::from_utf8(output.stdout)?;
      let sysroot = Path::new(sysroot.trim());
      let manifest_path = sysroot.join("lib/rustlib/multirust-channel-manifest.toml");
      let matches = if manifest_path.exists() {
        let installed: toml::Value = toml::from_str(&fs::read_to_string(manifest_path)?)?;
        installed["date"].as_str() == channel.strip_prefix("nightly-")
      } else {
        sysroot.starts_with("/nix/store") && sysroot.to_string_lossy().ends_with(channel)
      };
      if !matches {
        return Err(format!("Rust toolchain does not match {channel}").into());
      }
      for (component, path) in [
        ("rust-src", "lib/rustlib/src/rust/library"),
        ("rust-analyzer", "bin/rust-analyzer"),
        ("clippy", "bin/cargo-clippy"),
        ("rustfmt", "bin/rustfmt"),
      ] {
        if toolchain["components"]
          .as_array()
          .ok_or("missing components")?
          .iter()
          .any(|v| v.as_str() == Some(component))
          && !sysroot.join(path).exists()
        {
          return Err(format!("missing {component}").into());
        }
      }
      println!("Rust toolchain matches {channel}");
    }
    _ => return Err("usage: toolchain {describe|env|check}".into()),
  }
  Ok(())
}

fn main() {
  if let Err(error) = run() {
    eprintln!("workspace toolchain: {error}");
    std::process::exit(1);
  }
}
