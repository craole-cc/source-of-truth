//! Port of `tests/dev-shell.sh`: verifies nested development-shell
//! initialization runs once per checkout. Builds a hook from the
//! flake's `devShells.<system>.core` exports + shellHook, sources it
//! in nested shells across two stub checkouts, and checks the
//! recorded starts — including under `flock` contention and with
//! `PRJ_DEV_SERVE=0`. The hook semantics under test are shell; the
//! harness driving them is Rust.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Result,
    create_dir_all,
    finish,
    repo_root,
    run_checked,
    run_checked_in_dir,
    temp_root,
    write_text,
  },
  std::{
    fs,
    path::Path,
    process::ExitCode,
  },
};

const EXPORTS_EXPR: &str = "x: builtins.concatStringsSep \"\\n\" (builtins.attrValues (builtins.mapAttrs (k: v: \"export ${k}=${builtins.toJSON v}\") { inherit (x) prj_dev_model_cache prj_dev_model_seed prj_dev_bwrap prj_dev_true; })) + \"\\n\"";

fn s(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn nix_eval_raw(args: &[String]) -> Result<String> {
  let mut command = vec!["nix".to_owned(), "eval".to_owned(), "--raw".to_owned()];
  command.extend(args.iter().cloned());
  let captured = run_checked(&command, &[], &[], "nix eval")?;
  Ok(captured.stdout)
}

fn compare_starts(expected: &Path, starts: &Path) -> Result<()> {
  let expected_text = fs::read_to_string(expected)?;
  let starts_text = fs::read_to_string(starts).unwrap_or_default();
  if expected_text != starts_text {
    return Err(format!("recorded starts differ:\nexpected:\n{expected_text}actual:\n{starts_text}").into());
  }
  Ok(())
}

fn run_all() -> Result<()> {
  let root = repo_root();
  let base = temp_root("dev-shell-suite-")?;
  let outcome = run_scenario(&root, &base);
  let _ = fs::remove_dir_all(&base);
  outcome
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the retired shell original
fn run_scenario(root: &Path, base: &Path) -> Result<()> {
  for checkout in ["first", "second"] {
    let build = base.join(checkout).join("build");
    create_dir_all(&build)?;
    write_text(&base.join(checkout).join("Cargo.toml"), "")?;
    write_text(
      &build.join("web.sh"),
      "#!/bin/sh\nprintf '%s\\n' \"$PWD\" >>\"$PRJ_TEST_STARTS\"\n",
    )?;
  }
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    for checkout in ["first", "second"] {
      let web = base.join(checkout).join("build/web.sh");
      fs::set_permissions(&web, fs::Permissions::from_mode(0o755))?;
    }
  }

  let system = {
    let captured = run_checked(
      &[
        "nix".to_owned(),
        "eval".to_owned(),
        "--impure".to_owned(),
        "--raw".to_owned(),
        "--expr".to_owned(),
        "builtins.currentSystem".to_owned(),
      ],
      &[],
      &[],
      "nix currentSystem",
    )?;
    captured.stdout.trim().to_owned()
  };
  let core = format!("{}#devShells.{system}.core", s(root));
  let exports = nix_eval_raw(&["--apply".to_owned(), EXPORTS_EXPR.to_owned(), core.clone()])?;
  let hook_body = nix_eval_raw(&[format!("{core}.shellHook")])?;
  let hook = base.join("hook");
  write_text(&hook, &format!("{exports}{hook_body}"))?;

  // The hook's dev-env application runs through cargo; stub it so
  // the hook only needs PRJ_SCRIPTS from the eval'd exports.
  let stubbin = base.join("stubbin");
  create_dir_all(&stubbin)?;
  write_text(
    &stubbin.join("cargo"),
    "#!/bin/sh\nprintf '%s\\n' 'export PRJ_SCRIPTS=\"$PWD/build\"'\n",
  )?;
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(stubbin.join("cargo"), fs::Permissions::from_mode(0o755))?;
  }
  let path_value = format!("{}:{}", s(&stubbin), std::env::var("PATH").unwrap_or_default());

  let starts = base.join("starts");
  let hook_value = s(&hook);
  let starts_value = s(&starts);
  let base_value = s(base);
  let envs: Vec<(&str, &str)> = vec![
    ("PRJ_TEST_STARTS", starts_value.as_str()),
    ("PRJ_TEST_HOOK", hook_value.as_str()),
    ("PRJ_TEST_BASE", base_value.as_str()),
    ("PATH", path_value.as_str()),
  ];
  let unset = ["PRJ_DEV_INITIALIZED", "PRJ_DEV_SERVE"];
  let first = base.join("first");
  let second = base.join("second");

  // The first shell and a nested shell share one decision; another
  // checkout gets its own. (Assertions live in the sourced hook script.)
  let first_script = concat!(
    ". \"$PRJ_TEST_HOOK\"\n",
    ": \"${PRJ_MODEL_CACHE_SEED:?}\"\n",
    "[ -d \"${PRJ_MODEL_CACHE_SEED}\" ]\n",
    "seed_link=$(find \"${PRJ_MODEL_CACHE_SEED}\" -type l -print -quit)\n",
    "[ -z \"${seed_link}\" ]\n",
    "bash -c '. \"$PRJ_TEST_HOOK\"; cd \"$PRJ_TEST_BASE/second\"; . \"$PRJ_TEST_HOOK\"'\n",
  );
  run_checked_in_dir(
    &["sh".to_owned(), "-c".to_owned(), first_script.to_owned()],
    &first,
    &envs,
    &unset,
    "nested shell initialization",
  )?;

  let expected = base.join("expected");
  write_text(&expected, &format!("{}\n{}\n", s(&first), s(&second)))?;
  compare_starts(&expected, &starts)?;

  // Under flock contention the start decision is still taken once.
  let run_dir = first.join(".cache/run");
  create_dir_all(&run_dir)?;
  let lock = run_dir.join("app.lock");
  write_text(&lock, "")?;
  let flock_script = format!("( flock -x 9; . \"$PRJ_TEST_HOOK\" ) 9>\"{}\"", s(&lock));
  run_checked_in_dir(
    &["sh".to_owned(), "-c".to_owned(), flock_script],
    &first,
    &envs,
    &unset,
    "flocked shell initialization",
  )?;
  compare_starts(&expected, &starts)?;

  // PRJ_DEV_SERVE=0 suppresses the start entirely.
  let mut serve_envs = envs.clone();
  serve_envs.push(("PRJ_DEV_SERVE", "0"));
  run_checked_in_dir(
    &["sh".to_owned(), "-c".to_owned(), ". \"$PRJ_TEST_HOOK\"".to_owned()],
    &first,
    &serve_envs,
    &["PRJ_DEV_INITIALIZED"],
    "PRJ_DEV_SERVE=0 shell initialization",
  )?;
  compare_starts(&expected, &starts)?;

  println!("nested development shell startup: passed");
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
