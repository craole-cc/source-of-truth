//! Entries, drafts, revisions, and search hits (§3.2).
//!
//! Field names mirror the web-shared types the pages already use so the
//! migration in P2 is mechanical; [`Entry`] additionally carries the
//! revision, visibility, and `source` the API contract requires.

use {
  crate::visibility::Visibility,
  serde::{
    Deserialize,
    Serialize,
  },
};

/// Vault-relative path of an entry: the API's `{id}` route segment
/// (URL-encoded). Frontmatter ids stay the validator's dedup key; the
/// wire identifier is the path until an id→path index exists.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Deserialize, Serialize)]
#[serde(transparent)]
pub struct EntryId(String);

impl EntryId {
  /// Wraps a vault-relative path.
  #[must_use]
  pub fn new(path: impl Into<String>) -> Self {
    Self(path.into())
  }

  /// The vault-relative path.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }

  /// Consumes the identifier into its path.
  #[must_use]
  pub fn into_string(self) -> String {
    self.0
  }
}

impl From<&str> for EntryId {
  fn from(path: &str) -> Self {
    Self::new(path)
  }
}

impl From<String> for EntryId {
  fn from(path: String) -> Self {
    Self::new(path)
  }
}

impl std::fmt::Display for EntryId {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter.write_str(&self.0)
  }
}

/// Opaque content revision (hash) used for optimistic concurrency:
/// `If-Match` on save, `If-None-Match` on polling.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Revision(String);

impl Revision {
  /// Wraps an opaque revision string.
  #[must_use]
  pub fn new(value: impl Into<String>) -> Self {
    Self(value.into())
  }

  /// The opaque revision value.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }

  /// Consumes the revision into its string value.
  #[must_use]
  pub fn into_string(self) -> String {
    self.0
  }
}

impl From<&str> for Revision {
  fn from(value: &str) -> Self {
    Self::new(value)
  }
}

impl From<String> for Revision {
  fn from(value: String) -> Self {
    Self::new(value)
  }
}

impl std::fmt::Display for Revision {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter.write_str(&self.0)
  }
}

/// A stored entry as readers see it.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Entry {
  /// Vault-relative path of the entry.
  pub id: EntryId,
  /// Display title.
  pub title: String,
  /// Full Markdown content (frontmatter included).
  pub content: String,
  /// Revision to send back as `If-Match` on the next save.
  pub revision: Revision,
  /// Visibility the entry is stored under.
  pub visibility: Visibility,
  /// Source of the entry (`None` = the canonical vault today, single
  /// source per D3; carried from day one so multi-source never breaks
  /// the API).
  pub source: Option<String>,
}

/// A save request: create when the target does not exist, update
/// otherwise (§3.4 `POST /entries` / `PUT /entries/{id}`).
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Draft {
  /// Target path of the save.
  pub id: EntryId,
  /// Display title.
  pub title: String,
  /// Markdown body without frontmatter — the editor's content.
  pub body: String,
  /// `If-Match` precondition; `None` on create.
  pub revision: Option<Revision>,
  /// The content the editor loaded (§3.6): with `revision` present and
  /// diverged, the store three-way merges `base` against the current
  /// content before writing.
  pub base: Option<String>,
  /// Visibility to store under (create) and to gate the save on (update).
  pub visibility: Visibility,
  /// Source of the entry; `None` = the canonical vault.
  pub source: Option<String>,
}

/// One search hit, already carrying what authorization needs to filter
/// it (§3.3: snippets leak content, so every hit passes `can_read`).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Hit {
  /// Display title.
  pub title: String,
  /// Vault-relative path of the hit.
  pub id: EntryId,
  /// Matching excerpt.
  pub snippet: String,
  /// Relevance score when the index provides one.
  pub score: Option<f64>,
  /// Visibility of the hit's entry — the filter key for [`crate::Guarded`].
  pub visibility: Visibility,
  /// Source of the entry; `None` = the canonical vault.
  pub source: Option<String>,
}

/// A search request (§3.4 `GET /search?q=&limit=&source=`).
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Query {
  /// Query text.
  pub q: String,
  /// Maximum number of hits to return.
  pub limit: usize,
  /// Source to search; `None` = the canonical vault.
  pub source: Option<String>,
}

impl Query {
  /// Builds a query with no source restriction.
  #[must_use]
  pub fn new(q: impl Into<String>, limit: usize) -> Self {
    Self {
      q: q.into(),
      limit,
      source: None,
    }
  }
}
