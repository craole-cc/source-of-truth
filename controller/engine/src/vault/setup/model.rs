use crate::__internal::prelude::*;

/// Where a vault repository should come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultSetupSource {
  /// Create a local Git repository without publishing any existing files.
  Local,
  /// Adopt the existing Git repository at the selected path as the vault.
  ///
  /// Requires explicit caller confirmation because existing files move into a backup folder.
  ExistingRepository {
    /// Whether the caller confirmed that existing files may move into the backup folder.
    confirmed: bool,
    /// Digest of the root entries shown in the preview that the caller confirmed.
    expected_digest: Option<[u8; 32]>,
  },
  /// Clone an existing Git repository.
  Clone { url: String },
  /// Create a private GitHub repository and attach it as `origin`.
  GitHub { owner: String, repository: String },
  /// Create a private GitLab project and attach it as `origin`.
  GitLab { namespace: String, repository: String },
}

/// Values supplied by a caller when setting up a vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultSetupRequest {
  /// The name used for the vault's configuration entry.
  pub name: String,
  /// The local checkout directory.
  pub path: PathBuf,
  /// The local or remote setup operation.
  pub source: VaultSetupSource,
}

/// The result of creating or cloning a vault repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultSetupOutcome {
  /// The absolute local vault path.
  pub path: PathBuf,
  /// The configured remote URL, when the repository has one.
  pub remote_url: Option<String>,
  /// The folder holding files moved out of an adopted repository, when adoption moved any.
  pub backup_path: Option<PathBuf>,
}

/// Whether the configured vault path is absent or already usable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultSetupState {
  /// The selected path is missing and can be used by setup.
  Missing { path: PathBuf },
  /// The selected path exists inside a Git repository.
  Ready { path: PathBuf },
}

/// Read-only inventory of what adopting an existing repository would back up.
///
/// Adoption supports only regular files, directories, and symlinks. Hardlinked files, nested
/// Git repositories, and special files fail closed during both preview and adoption.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultAdoptionPreview {
  /// The absolute repository path that would be adopted.
  pub path: PathBuf,
  /// The backup folder adoption would create, when it has anything to move.
  pub backup_path: Option<PathBuf>,
  /// Top-level entry names that would be moved, in sorted order.
  pub top_level_entries: Vec<String>,
  /// Regular files at the repository root; selected directories move as intact trees.
  pub files: u64,
  /// Directories at the repository root.
  pub directories: u64,
  /// Symlinks at the repository root; links inside selected directories are preserved as-is.
  pub symlinks: u64,
  /// Size of regular files at the repository root, in bytes.
  pub bytes: u64,
}
