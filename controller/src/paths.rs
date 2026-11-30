use {
  miette::{
    IntoDiagnostic,
    Result,
  },
  std::{
    env,
    path::PathBuf,
  },
};
pub struct Paths {
  pub root: PathBuf,
  pub run_dir: PathBuf,
  pub registry: PathBuf,
}
pub fn resolve() -> Result<Paths> {
  let root = env::var_os("PRJ_ROOT")
    .map_or_else(
      || {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
          .parent()
          .expect("workspace root")
          .to_path_buf()
      },
      PathBuf::from,
    )
    .canonicalize()
    .into_diagnostic()?;
  let cache = env::var_os("PRJ_CACHE").map_or_else(|| root.join(".cache"), PathBuf::from);
  let run_dir = cache.join("run");
  Ok(Paths {
    registry: run_dir.join("app.env"),
    root,
    run_dir,
  })
}
