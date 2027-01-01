//! `Guarded<S>` — the decorator web and CLI actually hold (§3.3).
//!
//! Rules encoded here, and nowhere else:
//! - search post-filters every hit by `can_read` (snippets leak content);
//! - read of an unreadable entry → 404 anonymous, 403 authenticated;
//! - save gates `Write` on the entry's current visibility (updates) or on the claimed `draft.visibility` (creates);
//! - visibility change gates write on both sides (§3.3);
//! - delete gates `Write` on the entry's current visibility (§3.7);
//! - refresh gates `Admin`;
//! - per-entry/per-visibility grants (§6) widen read/write for the invite subject on their targets only; they never
//!   satisfy a visibility change or admin, and creates stay scope-gated;
//! - authenticated entry operations append to the audit trail when one is configured (§6 Phase 2): allowed and denied
//!   alike, anonymous operations never recorded.

use {
  crate::{
    __internal::prelude::*,
    authz::{
      Action,
      gate,
      gate_visibility_change,
    },
    entry::{
      Draft,
      Entry,
      EntryId,
      Hit,
      Query,
      Revision,
    },
    principal::Principal,
    store::{
      Status,
      Store,
      VaultFuture,
    },
    visibility::Visibility,
  },
  std::sync::Arc,
};

/// Authz decorator over any [`Store`].
pub struct Guarded<S: Store + ?Sized> {
  inner: Arc<S>,
  /// Per-entry/per-visibility grants (§6), consulted when scopes
  /// alone deny. Absent on the plain [`Guarded::new`] path.
  #[cfg(feature = "client")]
  grants: Option<crate::grants::GrantStore>,
  /// Audit trail (§6 Phase 2): authenticated entry operations
  /// append here. Absent on the plain [`Guarded::new`] path.
  #[cfg(feature = "client")]
  audit: Option<crate::audit::AuditLog>,
}

impl<S: Store + ?Sized> Clone for Guarded<S> {
  fn clone(&self) -> Self {
    Self {
      inner: Arc::clone(&self.inner),
      #[cfg(feature = "client")]
      grants: self.grants.clone(),
      #[cfg(feature = "client")]
      audit: self.audit.clone(),
    }
  }
}

impl<S: Store + ?Sized> Guarded<S> {
  /// Wraps a raw store.
  #[must_use]
  pub const fn new(inner: Arc<S>) -> Self {
    Self {
      inner,
      #[cfg(feature = "client")]
      grants: None,
      #[cfg(feature = "client")]
      audit: None,
    }
  }

  /// Wraps a raw store with a grant store (§6): invite subjects gain
  /// exactly the entry/band access their grants name.
  #[cfg(feature = "client")]
  #[must_use]
  pub const fn with_grants(inner: Arc<S>, grants: crate::grants::GrantStore) -> Self {
    Self {
      inner,
      grants: Some(grants),
      audit: None,
    }
  }

  /// Adds a grant store (§6) to this wrapper.
  #[cfg(feature = "client")]
  #[must_use]
  pub fn with_grant_store(mut self, grants: crate::grants::GrantStore) -> Self {
    self.grants = Some(grants);
    self
  }

  /// Adds an audit log (§6 Phase 2): authenticated entry operations
  /// append to it (see `crate::audit`).
  #[cfg(feature = "client")]
  #[must_use]
  pub fn with_audit(mut self, audit: crate::audit::AuditLog) -> Self {
    self.audit = Some(audit);
    self
  }

  /// The wrapped store (for setup paths that bypass authz, §3.5).
  #[must_use]
  pub const fn inner(&self) -> &Arc<S> {
    &self.inner
  }

  /// The scope gate, widened by grants (§6): scopes decide first;
  /// on denial a grant for the principal's invite subject on this
  /// entry/band can still allow. Denied grants fall through to the
  /// scope gate's error (404 anonymous, 403 authenticated).
  fn gate_entry(
    &self,
    principal: &Principal,
    action: Action,
    entry_id: &str,
    visibility: Visibility,
  ) -> Result<(), ApiError> {
    match gate(principal, action, visibility) {
      Ok(()) => Ok(()),
      Err(error) => {
        if self.grant_allows(principal, action, entry_id, visibility) {
          Ok(())
        } else {
          Err(error)
        }
      }
    }
  }

  /// Whether a stored grant lets this principal exercise `action`
  /// (read/write only) on the entry. Principals without an invite
  /// subject, stores without grants, and unreadable stores all
  /// answer `false` — fail closed.
  #[allow(clippy::missing_const_for_fn, clippy::unused_self)]
  fn grant_allows(&self, principal: &Principal, action: Action, entry_id: &str, visibility: Visibility) -> bool {
    #[cfg(feature = "client")]
    {
      let access = match action {
        Action::Read => crate::grants::Access::Read,
        Action::Write => crate::grants::Access::Write,
        Action::Admin => return false,
      };
      if let (Some(subject), Some(grants)) = (principal.invite_subject(), &self.grants) {
        return grants.allows(subject, access, entry_id, visibility);
      }
    }
    #[cfg(not(feature = "client"))]
    let _ = (principal, action, entry_id, visibility);
    false
  }

  /// Appends an audit event (§6 Phase 2) when a log is configured.
  /// Anonymous principals are never recorded — they have no identity
  /// to audit — and a failed append never fails the operation.
  #[allow(clippy::too_many_arguments, clippy::unused_self)]
  fn record(
    &self,
    principal: &Principal,
    kind: AuditKind,
    entry: Option<&str>,
    source: Option<&str>,
    visibility: Option<Visibility>,
    allowed: bool,
    detail: Option<String>,
  ) {
    #[cfg(feature = "client")]
    {
      use crate::{
        audit::{
          AuditAction,
          AuditEvent,
          AuditOutcome,
        },
        principal::Actor,
      };
      if !matches!(principal.actor, Actor::Anonymous)
        && let Some(log) = &self.audit
      {
        let action = match kind {
          AuditKind::Search => AuditAction::Search,
          AuditKind::Read => AuditAction::Read,
          AuditKind::Save => AuditAction::Save,
          AuditKind::Delete => AuditAction::Delete,
          AuditKind::SetVisibility => AuditAction::SetVisibility,
        };
        let outcome = if allowed {
          AuditOutcome::Allowed
        } else {
          AuditOutcome::Denied
        };
        let event = AuditEvent::for_principal(
          principal,
          action,
          entry.map(ToOwned::to_owned),
          source.map(ToOwned::to_owned),
          visibility,
          outcome,
          detail,
        );
        let _ = log.record(&event);
      }
    }
    #[cfg(not(feature = "client"))]
    let _ = (principal, kind, entry, source, visibility, allowed, detail);
  }
}

/// Entry operations the audit trail distinguishes (§6). Kept local
/// so the record hook compiles without the `client` feature.
#[derive(Clone, Copy)]
enum AuditKind {
  Search,
  Read,
  Save,
  Delete,
  SetVisibility,
}

impl<S: Store + ?Sized> Store for Guarded<S> {
  fn search(&self, principal: &Principal, query: Query) -> VaultFuture<'_, Result<Vec<Hit>, ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      let query_text = query.q.clone();
      let query_source = query.source.clone();
      let hits = self.inner.search(&principal, query).await?;
      let hits = hits
        .into_iter()
        .filter(|hit| {
          principal.scopes.can_read(hit.visibility)
            || self.grant_allows(&principal, Action::Read, hit.id.as_str(), hit.visibility)
        })
        .collect();
      self.record(
        &principal,
        AuditKind::Search,
        None,
        query_source.as_deref(),
        None,
        true,
        Some(query_text),
      );
      Ok(hits)
    })
  }

  fn read(&self, principal: &Principal, id: EntryId) -> VaultFuture<'_, Result<Entry, ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      let entry = self.inner.read(&principal, id).await?;
      let entry_id = entry.id.as_str().to_owned();
      match self.gate_entry(&principal, Action::Read, &entry_id, entry.visibility) {
        Ok(()) => {
          self.record(
            &principal,
            AuditKind::Read,
            Some(&entry_id),
            entry.source.as_deref(),
            Some(entry.visibility),
            true,
            None,
          );
          Ok(entry)
        }
        Err(error) => {
          self.record(
            &principal,
            AuditKind::Read,
            Some(&entry_id),
            entry.source.as_deref(),
            Some(entry.visibility),
            false,
            None,
          );
          Err(error)
        }
      }
    })
  }

  fn save(&self, principal: &Principal, draft: Draft) -> VaultFuture<'_, Result<Entry, ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      // The stored entry decides the gate, not the draft's claim: an
      // update checks write on the entry's current visibility, a create
      // (no entry yet) checks the visibility being claimed (§3.3).
      let (entry_id, entry_source, visibility, gated) = match self.inner.read(&principal, draft.id.clone()).await {
        Ok(current) => {
          let entry_id = current.id.as_str().to_owned();
          let visibility = current.visibility;
          let gated = self.gate_entry(&principal, Action::Write, &entry_id, visibility);
          (entry_id, current.source, visibility, gated)
        }
        Err(error) if error.code == ErrorCode::NotFound => {
          let entry_id = draft.id.as_str().to_owned();
          let gated = gate(&principal, Action::Write, draft.visibility);
          (entry_id, draft.source.clone(), draft.visibility, gated)
        }
        Err(error) => return Err(error),
      };
      if let Err(error) = gated {
        self.record(
          &principal,
          AuditKind::Save,
          Some(&entry_id),
          entry_source.as_deref(),
          Some(visibility),
          false,
          None,
        );
        return Err(error);
      }
      let saved = self.inner.save(&principal, draft).await?;
      self.record(
        &principal,
        AuditKind::Save,
        Some(&entry_id),
        entry_source.as_deref(),
        Some(visibility),
        true,
        None,
      );
      Ok(saved)
    })
  }

  fn set_visibility(
    &self,
    principal: &Principal,
    id: EntryId,
    to: Visibility,
    revision: Revision,
  ) -> VaultFuture<'_, Result<Entry, ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      let current = self.inner.read(&principal, id.clone()).await?;
      let entry_id = current.id.as_str().to_owned();
      let from = current.visibility;
      let detail = Some(format!("{}->{}", from.as_str(), to.as_str()));
      if let Err(error) = gate_visibility_change(&principal, from, to) {
        self.record(
          &principal,
          AuditKind::SetVisibility,
          Some(&entry_id),
          current.source.as_deref(),
          Some(from),
          false,
          detail,
        );
        return Err(error);
      }
      let updated = self.inner.set_visibility(&principal, id, to, revision).await?;
      self.record(
        &principal,
        AuditKind::SetVisibility,
        Some(&entry_id),
        current.source.as_deref(),
        Some(from),
        true,
        detail,
      );
      Ok(updated)
    })
  }

  fn delete(&self, principal: &Principal, id: EntryId) -> VaultFuture<'_, Result<(), ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      let current = self.inner.read(&principal, id.clone()).await?;
      let entry_id = current.id.as_str().to_owned();
      let visibility = current.visibility;
      if let Err(error) = self.gate_entry(&principal, Action::Write, &entry_id, visibility) {
        self.record(
          &principal,
          AuditKind::Delete,
          Some(&entry_id),
          current.source.as_deref(),
          Some(visibility),
          false,
          None,
        );
        return Err(error);
      }
      self.inner.delete(&principal, id).await?;
      self.record(
        &principal,
        AuditKind::Delete,
        Some(&entry_id),
        current.source.as_deref(),
        Some(visibility),
        true,
        None,
      );
      Ok(())
    })
  }

  fn status(&self) -> VaultFuture<'_, Status> {
    self.inner.status()
  }

  fn refresh(&self, principal: &Principal) -> VaultFuture<'_, Result<(), ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      gate(&principal, Action::Admin, Visibility::Private)?;
      self.inner.refresh(&principal).await
    })
  }
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    crate::{
      codes::ErrorCode,
      principal::Role,
      store::Phase,
    },
    std::sync::Mutex,
  };

  /// In-memory store with one entry per visibility; records the
  /// principals it was called with.
  struct MockStore {
    entry: Mutex<Entry>,
    last_principal: Mutex<Option<Principal>>,
    deleted: Mutex<bool>,
    refreshed: Mutex<bool>,
    hits: Vec<Hit>,
    existing: bool,
  }

  impl MockStore {
    fn new(visibility: Visibility) -> Self {
      let entry = Entry {
        id: EntryId::new("public/memory/note.md"),
        title: "Note".into(),
        content: "---\nvisibility: public\n---\nBody\n".into(),
        revision: Revision::new("rev-1"),
        visibility,
        source: None,
      };
      Self {
        entry: Mutex::new(entry),
        last_principal: Mutex::new(None),
        deleted: Mutex::new(false),
        refreshed: Mutex::new(false),
        existing: true,
        hits: vec![
          Hit {
            title: "Public".into(),
            id: EntryId::new("public/a.md"),
            snippet: "open".into(),
            score: Some(1.0),
            visibility: Visibility::Public,
            source: None,
          },
          Hit {
            title: "Internal".into(),
            id: EntryId::new("internal/b.md"),
            snippet: "team".into(),
            score: Some(0.5),
            visibility: Visibility::Internal,
            source: None,
          },
          Hit {
            title: "Private".into(),
            id: EntryId::new("private/c.md"),
            snippet: "mine".into(),
            score: Some(0.5),
            visibility: Visibility::Private,
            source: None,
          },
        ],
      }
    }

    /// A store whose target entry does not exist (the create path).
    fn missing() -> Self {
      Self {
        existing: false,
        ..Self::new(Visibility::Private)
      }
    }
  }

  impl Store for MockStore {
    fn search(&self, principal: &Principal, _query: Query) -> VaultFuture<'_, Result<Vec<Hit>, ApiError>> {
      *self.last_principal.lock().expect("lock") = Some(principal.clone());
      let hits = self.hits.clone();
      Box::pin(async move { Ok(hits) })
    }

    fn read(&self, _principal: &Principal, _id: EntryId) -> VaultFuture<'_, Result<Entry, ApiError>> {
      if !self.existing {
        return Box::pin(std::future::ready(Err(ApiError::not_found())));
      }
      let entry = self.entry.lock().expect("lock").clone();
      Box::pin(async move { Ok(entry) })
    }

    fn save(&self, principal: &Principal, _draft: Draft) -> VaultFuture<'_, Result<Entry, ApiError>> {
      *self.last_principal.lock().expect("lock") = Some(principal.clone());
      let entry = self.entry.lock().expect("lock").clone();
      Box::pin(async move { Ok(entry) })
    }

    fn set_visibility(
      &self,
      principal: &Principal,
      _id: EntryId,
      to: Visibility,
      _revision: Revision,
    ) -> VaultFuture<'_, Result<Entry, ApiError>> {
      *self.last_principal.lock().expect("lock") = Some(principal.clone());
      let mut entry = self.entry.lock().expect("lock").clone();
      entry.visibility = to;
      Box::pin(async move { Ok(entry) })
    }

    fn delete(&self, principal: &Principal, _id: EntryId) -> VaultFuture<'_, Result<(), ApiError>> {
      *self.last_principal.lock().expect("lock") = Some(principal.clone());
      *self.deleted.lock().expect("lock") = true;
      Box::pin(async move { Ok(()) })
    }

    fn status(&self) -> VaultFuture<'_, Status> {
      Box::pin(async move {
        Status {
          phase: Phase::Ready,
          ready: true,
          last_error: None,
          source_commit: Some("abc123".into()),
        }
      })
    }

    fn refresh(&self, principal: &Principal) -> VaultFuture<'_, Result<(), ApiError>> {
      *self.last_principal.lock().expect("lock") = Some(principal.clone());
      *self.refreshed.lock().expect("lock") = true;
      Box::pin(async move { Ok(()) })
    }
  }

  fn draft(visibility: Visibility) -> Draft {
    Draft {
      id: EntryId::new("public/memory/note.md"),
      title: "Note".into(),
      body: "Body".into(),
      revision: Some(Revision::new("rev-1")),
      base: None,
      visibility,
      source: None,
    }
  }

  fn guarded(visibility: Visibility) -> Guarded<MockStore> {
    Guarded::new(Arc::new(MockStore::new(visibility)))
  }

  fn block_on<F: Future>(future: F) -> F::Output {
    // A trivial executor: every mock future resolves without waiting.
    let waker = std::task::Waker::noop();
    let mut context = std::task::Context::from_waker(waker);
    let mut future = std::pin::pin!(future);
    match future.as_mut().poll(&mut context) {
      std::task::Poll::Ready(output) => output,
      std::task::Poll::Pending => panic!("mock store future must be ready"),
    }
  }

  #[test]
  fn search_post_filters_hits_by_read_scope() {
    let store = guarded(Visibility::Public);
    let hits = block_on(store.search(&Principal::anonymous(), Query::new("q", 10))).expect("search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].title, "Public");

    let hits = block_on(store.search(&Principal::owner(), Query::new("q", 10))).expect("search");
    assert_eq!(hits.len(), 3);

    let viewer = Principal::session("s", Role::Viewer);
    let hits = block_on(store.search(&viewer, Query::new("q", 10))).expect("search");
    assert_eq!(hits.len(), 2);
  }

  #[test]
  fn read_of_an_unreadable_entry_is_404_anonymous_and_403_authenticated() {
    let store = guarded(Visibility::Private);
    let anonymous = block_on(store.read(&Principal::anonymous(), EntryId::new("private/a.md"))).expect_err("anonymous");
    assert_eq!(anonymous.code, ErrorCode::NotFound);

    let viewer = Principal::session("s", Role::Viewer);
    let forbidden = block_on(store.read(&viewer, EntryId::new("private/a.md"))).expect_err("viewer");
    assert_eq!(forbidden.code, ErrorCode::Forbidden);

    assert!(block_on(store.read(&Principal::owner(), EntryId::new("private/a.md"))).is_ok());
  }

  #[test]
  fn save_gates_on_the_entries_current_visibility_not_the_drafts_claim() {
    let store = guarded(Visibility::Public);
    let denied = block_on(store.save(&Principal::anonymous(), draft(Visibility::Public))).expect_err("anonymous");
    assert_eq!(denied.code, ErrorCode::NotFound);

    let editor = Principal::session("s", Role::Editor);
    // A public entry is owner-only to write: claiming `internal` in the
    // draft must not open it up to an editor.
    let denied = block_on(store.save(&editor, draft(Visibility::Internal))).expect_err("editor on a public entry");
    assert_eq!(denied.code, ErrorCode::Forbidden);

    // Against an internal entry the editor's claim and the store agree.
    let store = guarded(Visibility::Internal);
    block_on(store.save(&editor, draft(Visibility::Internal))).expect("editor on an internal entry");
    assert!(block_on(store.save(&Principal::owner(), draft(Visibility::Public))).is_ok());
  }

  #[test]
  fn save_of_a_missing_entry_gates_on_the_claimed_visibility() {
    let store = Guarded::new(Arc::new(MockStore::missing()));
    let editor = Principal::session("s", Role::Editor);

    // Create path: there is no stored visibility, so the claim decides.
    block_on(store.save(&editor, draft(Visibility::Internal))).expect("editor creating internal");
    let denied = block_on(store.save(&editor, draft(Visibility::Public))).expect_err("editor creating public");
    assert_eq!(denied.code, ErrorCode::Forbidden);
    let denied = block_on(store.save(&Principal::anonymous(), draft(Visibility::Public))).expect_err("anonymous");
    assert_eq!(denied.code, ErrorCode::NotFound);
  }

  #[test]
  fn visibility_change_gates_both_sides_before_delegating() {
    let store = guarded(Visibility::Internal);
    let editor = Principal::session("s", Role::Editor);
    let publish = block_on(store.set_visibility(
      &editor,
      EntryId::new("internal/b.md"),
      Visibility::Public,
      Revision::new("rev-1"),
    ))
    .expect_err("publish");
    assert_eq!(publish.code, ErrorCode::Forbidden);
    // The store must not have been reached: no write happened.
    assert!(!*store.inner().deleted.lock().expect("lock"));

    let demote = block_on(store.set_visibility(
      &editor,
      EntryId::new("internal/b.md"),
      Visibility::Private,
      Revision::new("rev-1"),
    ))
    .expect_err("demote");
    assert_eq!(demote.code, ErrorCode::Forbidden);

    let owner = block_on(store.set_visibility(
      &Principal::owner(),
      EntryId::new("internal/b.md"),
      Visibility::Public,
      Revision::new("rev-1"),
    ))
    .expect("owner");
    assert_eq!(owner.visibility, Visibility::Public);
  }

  #[test]
  fn delete_gates_write_on_the_current_visibility() {
    let store = guarded(Visibility::Public);
    let editor = Principal::session("s", Role::Editor);
    let denied = block_on(store.delete(&editor, EntryId::new("public/a.md"))).expect_err("editor");
    assert_eq!(denied.code, ErrorCode::Forbidden);
    assert!(!*store.inner().deleted.lock().expect("lock"));

    assert!(block_on(store.delete(&Principal::owner(), EntryId::new("public/a.md"))).is_ok());
    assert!(*store.inner().deleted.lock().expect("lock"));
  }

  #[cfg(feature = "client")]
  fn grant_store(tag: &str) -> crate::grants::GrantStore {
    let directory = std::env::temp_dir().join(format!("sot-guarded-grants-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary grant directory");
    crate::grants::GrantStore::at(directory.join("grants.json"))
  }

  #[cfg(feature = "client")]
  fn granted(visibility: Visibility, grants: crate::grants::GrantStore) -> Guarded<MockStore> {
    Guarded::with_grants(Arc::new(MockStore::new(visibility)), grants)
  }

  #[test]
  #[cfg(feature = "client")]
  fn entry_read_grant_opens_one_private_entry_to_its_subject_only() {
    use crate::grants::{
      Access,
      GrantTarget,
    };
    let grants = grant_store("entry-read");
    // The mock's entry id is fixed whatever its visibility band is.
    grants
      .grant(
        "invite-1",
        GrantTarget::Entry("public/memory/note.md".into()),
        Access::Read,
      )
      .expect("grant");
    grants
      .grant("invite-1", GrantTarget::Visibility(Visibility::Private), Access::Read)
      .expect("band grant");
    let store = granted(Visibility::Private, grants);
    let subject = Principal::session_for_invite("s1", "invite-1", Role::Viewer);
    let stranger = Principal::session_for_invite("s2", "invite-2", Role::Viewer);

    let hits = block_on(store.search(&subject, Query::new("q", 10))).expect("search");
    assert!(
      hits.iter().any(|hit| hit.title == "Private"),
      "band grant surfaces the private hit"
    );
    let hits = block_on(store.search(&stranger, Query::new("q", 10))).expect("search");
    assert!(
      !hits.iter().any(|hit| hit.title == "Private"),
      "no grant, no private hit"
    );

    assert!(block_on(store.read(&subject, EntryId::new("public/memory/note.md"))).is_ok());
    let denied = block_on(store.read(&stranger, EntryId::new("public/memory/note.md"))).expect_err("stranger");
    assert_eq!(denied.code, ErrorCode::Forbidden);

    // A read grant never writes.
    let denied = block_on(store.save(&subject, draft(Visibility::Private))).expect_err("read grant save");
    assert_eq!(denied.code, ErrorCode::Forbidden);
  }

  #[test]
  #[cfg(feature = "client")]
  fn band_write_grant_lets_an_editor_save_and_delete_but_not_republish() {
    use crate::grants::{
      Access,
      GrantTarget,
    };
    let grants = grant_store("band-write");
    grants
      .grant("invite-1", GrantTarget::Visibility(Visibility::Private), Access::Write)
      .expect("grant");
    let store = granted(Visibility::Private, grants);
    let editor = Principal::session_for_invite("s1", "invite-1", Role::Editor);

    block_on(store.save(&editor, draft(Visibility::Private))).expect("grant write save");
    assert!(block_on(store.delete(&editor, EntryId::new("public/memory/note.md"))).is_ok());

    // Visibility changes stay scope-only: grants never publish.
    let denied = block_on(store.set_visibility(
      &editor,
      EntryId::new("public/memory/note.md"),
      Visibility::Internal,
      Revision::new("rev-1"),
    ))
    .expect_err("grant republish");
    assert_eq!(denied.code, ErrorCode::Forbidden);
  }

  #[cfg(feature = "client")]
  fn audited(visibility: Visibility, tag: &str) -> (Guarded<MockStore>, crate::audit::AuditLog) {
    let directory = std::env::temp_dir().join(format!("sot-guarded-audit-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary audit directory");
    let log = crate::audit::AuditLog::at(directory.join("audit.jsonl"));
    (
      Guarded::new(Arc::new(MockStore::new(visibility))).with_audit(log.clone()),
      log,
    )
  }

  #[test]
  #[cfg(feature = "client")]
  fn authenticated_operations_are_audited_and_anonymous_ones_are_not() {
    use crate::audit::{
      AuditAction,
      AuditOutcome,
    };
    let (store, log) = audited(Visibility::Private, "ops");
    let editor = Principal::session_for_invite("s1", "invite-1", Role::Editor);
    let owner = Principal::owner();
    let note = || EntryId::new("public/memory/note.md");

    // Denied read and an allowed owner read both land in the trail.
    let denied = block_on(store.read(&editor, note())).expect_err("denied read");
    assert_eq!(denied.code, ErrorCode::Forbidden);
    block_on(store.read(&owner, note())).expect("owner read");
    // Anonymous operations leave no trace, allowed or not.
    let _ = block_on(store.read(&Principal::anonymous(), note()));
    block_on(store.search(&Principal::anonymous(), Query::new("q", 10))).expect("anon search");

    let events = log.events();
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[0].action, AuditAction::Read);
    assert_eq!(events[0].outcome, AuditOutcome::Denied);
    assert_eq!(events[0].subject.as_deref(), Some("invite-1"));
    assert_eq!(events[0].entry.as_deref(), Some("public/memory/note.md"));
    assert_eq!(events[0].visibility, Some(Visibility::Private));
    assert_eq!(events[1].actor, "owner");
    assert_eq!(events[1].outcome, AuditOutcome::Allowed);

    // Denied saves and allowed visibility changes record too; the
    // change carries its from->to detail.
    let _ = block_on(store.save(&editor, draft(Visibility::Private)));
    block_on(store.set_visibility(&owner, note(), Visibility::Internal, Revision::new("rev-1")))
      .expect("owner publish");
    let events = log.events();
    assert_eq!(events.len(), 4, "{events:?}");
    assert_eq!(events[2].action, AuditAction::Save);
    assert_eq!(events[2].outcome, AuditOutcome::Denied);
    assert_eq!(events[3].action, AuditAction::SetVisibility);
    assert_eq!(events[3].outcome, AuditOutcome::Allowed);
    assert_eq!(events[3].detail.as_deref(), Some("private->internal"));
  }

  #[test]
  fn refresh_is_admin_only_and_status_is_open() {
    let store = guarded(Visibility::Public);
    let editor = Principal::session("s", Role::Editor);
    let denied = block_on(store.refresh(&editor)).expect_err("editor");
    assert_eq!(denied.code, ErrorCode::Forbidden);
    assert!(!*store.inner().refreshed.lock().expect("lock"));

    assert!(block_on(store.refresh(&Principal::owner())).is_ok());

    let status = block_on(store.status());
    assert_eq!(status.phase, Phase::Ready);
    assert_eq!(status.source_commit.as_deref(), Some("abc123"));
  }
}
