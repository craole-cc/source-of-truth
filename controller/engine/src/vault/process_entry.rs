//! Self-exec entry resolution for the public-session process pipeline.
//!
//! In the shipped app each pipeline process re-enters the running binary
//! through a hidden CLI route (the same self-exec pattern as `--mcp-relay`).
//! In the engine test profile the harness cannot route those argv shapes, so
//! the standalone bin cargo builds beside the test executable is used instead
//! (mirroring `relay_interpreter`), with a staleness guard: `cargo test --lib`
//! relinks the test executable on every change but never rebuilds bin targets,
//! and an older bin would silently exercise outdated engine code.

#[allow(unused_imports)]
use crate::__internal::prelude::*;
use std::path::PathBuf;

/// The program and fixed argv prefix that re-enter this pipeline process.
pub(super) fn self_exec_entry(
  bin_name: &str,
  route: &str,
  hook: Option<(PathBuf, Vec<String>)>,
) -> std::result::Result<(PathBuf, Vec<String>), String> {
  if let Some(pair) = hook {
    return Ok(pair);
  }
  #[cfg(test)]
  {
    let _ = route;
    Ok((locate_sibling_bin(bin_name)?, Vec::new()))
  }
  #[cfg(not(test))]
  {
    let _ = bin_name;
    let executable = std::env::current_exe()
      .map_err(|error| format!("current executable is unavailable: {error}"))?;
    Ok((executable, vec![route.to_owned()]))
  }
}

/// Locates the standalone bin cargo builds beside the test harness and
/// refuses a stale one (see the module note).
#[cfg(test)]
pub(super) fn locate_sibling_bin(bin_name: &str) -> std::result::Result<PathBuf, String> {
  let executable = std::env::current_exe()
    .map_err(|error| format!("current executable is unavailable: {error}"))?;
  let found = executable
    .ancestors()
    .map(|directory| directory.join(bin_name))
    .find(|candidate| candidate.is_file())
    .ok_or_else(|| {
      format!(
        "the {bin_name} bin is missing near {}; run `cargo build --locked -p engine --bins` first",
        executable.display()
      )
    })?;
  let stale = match (
    std::fs::metadata(&found).and_then(|metadata| metadata.modified()),
    std::fs::metadata(&executable).and_then(|metadata| metadata.modified()),
  ) {
    (Ok(bin_time), Ok(test_time)) => super::public_session_prepare::preparation_bin_is_stale(bin_time, test_time),
    _ => false,
  };
  if stale {
    return Err(format!(
      "the {bin_name} bin at {} is older than the test executable and would exercise outdated engine code; run `cargo build --locked -p engine --bins` first",
      found.display()
    ));
  }
  Ok(found)
}
