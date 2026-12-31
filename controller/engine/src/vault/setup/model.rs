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
  /// Place a new local Git vault inside a Google Drive synced folder.
  ///
  /// The vault stays a normal local Git repository. Drive for desktop (or an
  /// equivalent sync client) carries the folder itself; the app never talks
  /// to Google's servers and adds no Git remote for this source.
  GoogleDrive,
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

/// Phase of the most recent attempt to commit vault changes and, when a Git
/// remote is configured, push them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VaultSyncPhase {
  /// The vault's visibility trees are committed and pushed (or there was
  /// nothing new to commit and the remote is up to date).
  Synced,
  /// Changes were committed locally, but no Git remote carries them further.
  /// A vault inside a Google Drive synced folder still syncs through Drive.
  LocalOnly,
  /// Edits are still landing (a changed file was touched moments ago); the
  /// next pass will pick them up.
  Pending,
  /// The remote rejected the push as non-fast-forward, or the worktree has
  /// unresolved merge conflicts. Sync stops here instead of merging.
  Conflict,
  /// Sync could not finish (for example the remote was unreachable or
  /// credentials were refused). The next pass retries with backoff.
  Failed,
}

/// Result of one `sync_vault` pass over a configured vault.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultSyncOutcome {
  /// Where the vault ended this pass.
  pub phase: VaultSyncPhase,
  /// Whether this pass created a commit.
  pub committed: bool,
  /// Whether this pass pushed to the configured remote.
  pub pushed: bool,
  /// The `origin` URL, or the synced folder path for a Google Drive vault.
  pub destination: Option<String>,
  /// Human-readable summary safe to show in the local app.
  pub detail: String,
}
