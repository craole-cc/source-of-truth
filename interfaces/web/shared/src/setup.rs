use crate::__internal::prelude::*;
export_module!(api::setup);

/// Where a new vault's files and Git history should come from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Source {
  Local,
  /// Adopt the existing Git repository at the selected path as the vault.
  ExistingRepository {
    /// Whether the caller confirmed that existing files may move into a backup folder.
    confirmed: bool,
  },
  Clone {
    url: String,
  },
  GitHub {
    owner: String,
    repository: String,
  },
  GitLab {
    namespace: String,
    repository: String,
  },
}

/// User-entered details for selecting or creating a vault.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Request {
  pub name: String,
  pub path: PathBuf,
  pub source: Source,
}

/// Result of preparing a vault and saving it as the selected configuration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Outcome {
  pub path: PathBuf,
  pub remote_url: Option<String>,
  /// The folder holding files moved out of an adopted repository, when adoption moved any.
  pub backup_path: Option<PathBuf>,
  /// Counts of starter entries added and skipped, when seeding was selected.
  pub seed_summary: Option<(usize, usize)>,
}

/// Read-only inventory of what adopting an existing repository would back up.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdoptionPreview {
  /// The resolved absolute repository path that would be adopted.
  pub path: PathBuf,
  /// The backup folder adoption would create, when it has anything to copy.
  pub backup_path: Option<PathBuf>,
  /// Top-level entry names that would be copied, in sorted order.
  pub top_level_entries: Vec<String>,
  /// Regular files under those entries.
  pub files: u64,
  /// Directories under those entries, including the top-level ones.
  pub directories: u64,
  /// Symlinks under those entries.
  pub symlinks: u64,
  /// Total size of the regular files, in bytes.
  pub bytes: u64,
}

/// Whether the local app has a configured vault, independently of index health.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Status {
  NotConfigured,
  Configured { path: PathBuf, remote_url: Option<String> },
  Failed { detail: String },
}
