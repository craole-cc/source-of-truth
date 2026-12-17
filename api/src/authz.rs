//! The one place access is decided (§3.3): every entry point calls
//! [`gate`] or [`gate_visibility_change`]; nothing else decides access.

use crate::{
  error::{
    ApiError,
    ErrorCode,
  },
  principal::Principal,
  visibility::Visibility,
};

/// What a caller wants to do to a target visibility.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
  /// Load or observe an entry or hit.
  Read,
  /// Create, update, change visibility, or delete.
  Write,
  /// Refresh the index, manage tokens/invites.
  Admin,
}

/// Decides one access (§3.3).
///
/// `target` is ignored for [`Action::Admin`] (pass any visibility).
/// Fail-closed: an anonymous caller is never told the entry exists
/// ([`ErrorCode::NotFound`], GitHub behavior); an authenticated caller
/// gets a clear [`ErrorCode::Forbidden`].
///
/// # Errors
///
/// [`ErrorCode::NotFound`] for anonymous callers, [`ErrorCode::Forbidden`]
/// for authenticated callers without the scope.
pub fn gate(principal: &Principal, action: Action, target: Visibility) -> Result<(), ApiError> {
  match action {
    Action::Read if principal.scopes.can_read(target) => Ok(()),
    Action::Write if principal.scopes.can_write(target) => Ok(()),
    Action::Admin if principal.scopes.admin => Ok(()),
    _ if principal.is_anonymous() => Err(ApiError::new(ErrorCode::NotFound, "not found")),
    _ => Err(ApiError::forbidden()),
  }
}

/// A visibility change needs write on both sides (§3.3): editors can
/// neither publish nor unpublish.
///
/// # Errors
///
/// As [`gate`] for either side.
pub fn gate_visibility_change(principal: &Principal, from: Visibility, to: Visibility) -> Result<(), ApiError> {
  gate(principal, Action::Write, from)?;
  gate(principal, Action::Write, to)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn anonymous() -> Principal {
    Principal::anonymous()
  }

  fn owner() -> Principal {
    Principal::owner()
  }

  fn viewer() -> Principal {
    Principal::session("session-viewer", crate::Role::Viewer)
  }

  fn editor() -> Principal {
    Principal::session("session-editor", crate::Role::Editor)
  }

  #[test]
  fn anonymous_reads_public_only_and_is_never_told_entries_exist() {
    assert!(gate(&anonymous(), Action::Read, Visibility::Public).is_ok());
    let internal = gate(&anonymous(), Action::Read, Visibility::Internal).expect_err("internal");
    assert_eq!(internal.code, ErrorCode::NotFound);
    let write = gate(&anonymous(), Action::Write, Visibility::Public).expect_err("write");
    assert_eq!(write.code, ErrorCode::NotFound);
    let admin = gate(&anonymous(), Action::Admin, Visibility::Private).expect_err("admin");
    assert_eq!(admin.code, ErrorCode::NotFound);
  }

  #[test]
  fn viewers_read_but_never_write() {
    assert!(gate(&viewer(), Action::Read, Visibility::Public).is_ok());
    assert!(gate(&viewer(), Action::Read, Visibility::Internal).is_ok());
    let private = gate(&viewer(), Action::Read, Visibility::Private).expect_err("private");
    assert_eq!(private.code, ErrorCode::Forbidden);
    let write = gate(&viewer(), Action::Write, Visibility::Internal).expect_err("write");
    assert_eq!(write.code, ErrorCode::Forbidden);
    let admin = gate(&viewer(), Action::Admin, Visibility::Private).expect_err("admin");
    assert_eq!(admin.code, ErrorCode::Forbidden);
  }

  #[test]
  fn editors_write_internal_only() {
    assert!(gate(&editor(), Action::Write, Visibility::Internal).is_ok());
    let public = gate(&editor(), Action::Write, Visibility::Public).expect_err("public");
    assert_eq!(public.code, ErrorCode::Forbidden);
    let private = gate(&editor(), Action::Write, Visibility::Private).expect_err("private");
    assert_eq!(private.code, ErrorCode::Forbidden);
    assert!(gate(&editor(), Action::Read, Visibility::Private).is_err());
  }

  #[test]
  fn owners_do_everything() {
    for visibility in [Visibility::Public, Visibility::Internal, Visibility::Private] {
      assert!(gate(&owner(), Action::Read, visibility).is_ok());
      assert!(gate(&owner(), Action::Write, visibility).is_ok());
    }
    assert!(gate(&owner(), Action::Admin, Visibility::Private).is_ok());
  }

  #[test]
  fn visibility_change_needs_write_on_both_sides() {
    // An editor's write set is `internal` only (§5.1), so every
    // visibility change fails on the target side: v1 visibility
    // management is owner-only.
    let demote = gate_visibility_change(&editor(), Visibility::Internal, Visibility::Private).expect_err("demote");
    assert_eq!(demote.code, ErrorCode::Forbidden);
    let publish = gate_visibility_change(&editor(), Visibility::Internal, Visibility::Public).expect_err("publish");
    assert_eq!(publish.code, ErrorCode::Forbidden);
    let unpublish = gate_visibility_change(&editor(), Visibility::Public, Visibility::Internal).expect_err("unpublish");
    assert_eq!(unpublish.code, ErrorCode::Forbidden);
    assert!(gate_visibility_change(&owner(), Visibility::Public, Visibility::Internal).is_ok());
    // Anonymous is told nothing.
    let change = gate_visibility_change(&anonymous(), Visibility::Public, Visibility::Internal).expect_err("change");
    assert_eq!(change.code, ErrorCode::NotFound);
  }
}
