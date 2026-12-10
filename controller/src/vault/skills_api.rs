use {
  super::skills,
  crate::__internal::prelude::*,
};

/// Materialize one active public skill from the broker into a new bundle directory.
///
/// # Errors
/// Returns an error when the broker response is invalid, a resource does not match its
/// manifest digest, or the destination cannot be published safely.
pub async fn materialize_skill_bundle(launcher: &Path, name: &str, destination: &Path) -> Result<PathBuf> {
  let launcher = launcher.to_path_buf();
  let name = name.to_owned();
  let destination = destination.to_path_buf();
  spawn_blocking(move || skills::materialize_public_skill_bundle(&launcher, &name, &destination))
    .await
    .map_err(|error| Error::SkillMaterialization(format!("materialization worker failed: {error}")))?
    .map_err(Error::SkillMaterialization)
}

/// Selects which owner-only skill catalog a materialization request may read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerSkillVisibility {
  /// Select active skills marked internal in the owner vault.
  Internal,
  /// Select active skills marked private in the owner vault.
  Private,
}

/// Materialize one explicitly selected active owner skill into a new bundle directory.
///
/// This reads through the owner vault broker and does not change client configuration or activate the bundle.
///
/// # Errors
/// Returns an error when the owner broker response is invalid, a resource does not match its manifest digest,
/// or the destination cannot be published safely.
pub async fn materialize_owner_skill_bundle(
  launcher: &Path,
  visibility: OwnerSkillVisibility,
  name: &str,
  destination: &Path,
) -> Result<PathBuf> {
  let launcher = launcher.to_path_buf();
  let name = name.to_owned();
  let destination = destination.to_path_buf();
  spawn_blocking(move || {
    let visibility = match visibility {
      OwnerSkillVisibility::Internal => "internal",
      OwnerSkillVisibility::Private => "private",
    };
    skills::materialize_owner_skill_bundle(&launcher, visibility, &name, &destination)
  })
  .await
  .map_err(|error| Error::SkillMaterialization(format!("materialization worker failed: {error}")))?
  .map_err(Error::SkillMaterialization)
}
