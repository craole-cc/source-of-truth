#[sot_macros::prelude(prefix = "toolchain")]
pub mod toolchain {
  use crate::__internal::prelude::*;

  /// Workspace Rust toolchain metadata.
  pub struct Toolchain {
    metadata: toml::Value,
    channel: String,
  }

  impl Toolchain {
    /// Reads the toolchain metadata from the workspace manifest.
    ///
    /// # Errors
    ///
    /// Returns an error if the manifest cannot be read or its channel is missing.
    pub fn load(root: &Path) -> Result<Self> {
      let manifest_path = root.join("Cargo.toml");
      let manifest_text = read_to_string(&manifest_path).map_err(Error::ReadWorkspaceManifest)?;
      let manifest: toml::Value = toml::from_str(&manifest_text).map_err(|mut source| {
        let (text, span) = redact_toml_source(&manifest_path, &manifest_text, &mut source);
        Error::ParseWorkspaceManifest {
          source: Box::new(source),
          text,
          span,
        }
      })?;
      let metadata = manifest["workspace"]["metadata"]["toolchain"].clone();
      let channel = metadata["channel"]
        .as_str()
        .ok_or(Error::MissingWorkspaceMetadata("Rust channel"))?
        .to_owned();
      Ok(Self { metadata, channel })
    }

    /// Returns the configured Rust channel.
    #[must_use]
    pub fn channel(&self) -> &str {
      &self.channel
    }

    /// Serializes the toolchain metadata as TOML.
    ///
    /// # Errors
    ///
    /// Returns an error if the metadata cannot be serialized.
    pub fn describe(&self) -> Result<String> {
      toml::to_string(&self.metadata).map_err(Error::SerializeToolchainMetadata)
    }

    /// Checks the active compiler and required toolchain components.
    ///
    /// # Errors
    ///
    /// Returns an error if the active toolchain does not match or cannot be inspected.
    pub fn check(&self) -> Result<()> {
      let output = Command::new(var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .args(["--print", "sysroot"])
        .output()
        .map_err(Error::RunRustc)?;
      if !output.status.success() {
        return Err(Error::MissingSysroot);
      }
      let sysroot = String::from_utf8(output.stdout).map_err(Error::InvalidSysroot)?;
      let sysroot = Path::new(sysroot.trim());
      let manifest_path = sysroot.join("lib/rustlib/multirust-channel-manifest.toml");
      let matches = if manifest_path.exists() {
        let installed_text = read_to_string(&manifest_path).map_err(Error::ReadInstalledManifest)?;
        let installed: toml::Value = toml::from_str(&installed_text).map_err(|mut source| {
          let (text, span) = redact_toml_source(&manifest_path, &installed_text, &mut source);
          Error::ParseInstalledManifest {
            source: Box::new(source),
            text,
            span,
          }
        })?;
        installed["date"].as_str() == self.channel.strip_prefix("nightly-")
      } else {
        sysroot.starts_with("/nix/store") && sysroot.to_string_lossy().ends_with(&self.channel)
      };
      if !matches {
        return Err(Error::ToolchainMismatch {
          channel: self.channel.clone(),
        });
      }
      for (component, path) in [
        ("rust-src", "lib/rustlib/src/rust/library"),
        ("rust-analyzer", "bin/rust-analyzer"),
        ("clippy", "bin/cargo-clippy"),
        ("rustfmt", "bin/rustfmt"),
      ] {
        if self.metadata["components"]
          .as_array()
          .ok_or(Error::MissingWorkspaceMetadata("toolchain components"))?
          .iter()
          .any(|v| v.as_str() == Some(component))
          && !sysroot.join(path).exists()
        {
          return Err(Error::MissingToolchainComponent { component });
        }
      }
      Ok(())
    }
  }
}
