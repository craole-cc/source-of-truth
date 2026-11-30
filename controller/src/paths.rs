use crate::__internal::prelude::*;

pub struct Paths {
  pub root: PathBuf,
  pub run_dir: PathBuf,
  pub registry: PathBuf,
}
pub fn resolve() -> MietteResult<Paths> {
  let root = workspace_root()?;
  let run_dir = runtime_dir(&root);
  Ok(Paths {
    registry: run_dir.join(APP_REGISTRY_FILE),
    root,
    run_dir,
  })
}
