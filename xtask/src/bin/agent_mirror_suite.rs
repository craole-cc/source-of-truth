//! Port of `tests/agent-mirror.sh`: verifies the standalone agent
//! mirror's full-vault and public-only snapshots against a
//! synthetic vault, with fake `git`/`bwrap`/`basic-memory`/
//! `public-verifier` shims — manifest pinning, config/vault
//! selection precedence, symlink/gitlink/export-attribute
//! rejection, archive-race tampering, and manifest mutation
//! rechecks. The mirror under test is still shell; this harness
//! is Rust.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  base64::{
    Engine as _,
    engine::general_purpose::STANDARD as BASE64,
  },
  common::{
    Captured,
    Result,
    create_dir_all,
    find_files,
    finish,
    first_prefixed_value,
    line_count,
    read_lines,
    repo_root,
    run,
    run_checked,
    temp_root,
    truncate_file,
    write_text,
  },
  std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{
      Path,
      PathBuf,
    },
    process::ExitCode,
  },
};

const FAKE_GIT: &str = r#"#!/bin/sh
set -eu
archive=false
archive_path=
staged_race=false
for argument do
  [ "${argument}" != archive ] || archive=true
  [ "${argument}" != mktree ] || staged_race=true
  case "${argument}" in
  --output=*) archive_path=${argument#--output=} ;;
  esac
done
"${FAKE_REAL_GIT}" "$@"
if [ -n "${FAKE_GIT_RACE-}" ] && { [ "${archive}" = true ] || [ "${staged_race}" = true ]; }; then
  if [ "${staged_race}" = true ]; then
    # The public-only flow never archives: race the verifier's tree
    # synthesis so the tamper lands between staging and verification.
    [ -n "${FAKE_TAMPER_PARENT-}" ] || exit 2
    staged_canary=
    for candidate in "${FAKE_TAMPER_PARENT}"/app-memory.*/source/library/public/"public canary.md"; do
      [ -f "${candidate}" ] || continue
      staged_canary=${candidate}
      break
    done
    [ -n "${staged_canary}" ] || exit 2
    case "${FAKE_GIT_RACE}" in
    omitted-file)
      rm -f -- "${staged_canary}"
      ;;
    rewritten-blob)
      printf '\nsynthetic race rewrite\n' >>"${staged_canary}"
      ;;
    *)
      printf 'Unknown synthetic Git archive race: %s\n' "${FAKE_GIT_RACE}" >&2
      exit 2
      ;;
    esac
  else
  [ -n "${archive_path}" ] || exit 2
  case "${FAKE_GIT_RACE}" in
  omitted-file)
    tar --delete -f "${archive_path}" 'public/public canary.md'
    ;;
  rewritten-blob)
    race_root=$(mktemp -d "$(dirname "${archive_path}")/race.XXXXXXXX")
    tar -xf "${archive_path}" -C "${race_root}"
    grep -q -F '$Format:%H$' "${race_root}/public/public canary.md" || {
      printf '%s\n' 'synthetic rewrite token is missing' >&2
      exit 1
    }
    sed -i 's|\$Format:%H\$|REWRITTEN_HASH|g' "${race_root}/public/public canary.md"
    tar -cf "${race_root}/replacement.tar" -C "${race_root}" public
    mv "${race_root}/replacement.tar" "${archive_path}"
    rm -rf "${race_root}"
    ;;
  *)
    printf 'Unknown synthetic Git archive race: %s\n' "${FAKE_GIT_RACE}" >&2
    exit 2
    ;;
  esac
  fi
fi
"#;

const FAKE_VERIFIER: &str = r#"#!/bin/sh
set -eu
if [ "${FAKE_FAIL_PUBLIC_MANIFEST-}" = true ]; then
  for argument do
    if [ "${argument}" = --manifest-out ]; then
      printf '%s\n' 'manifest output ancestry crosses a mount boundary' >&2
      exit 64
    fi
  done
fi
exec "${FAKE_REAL_VERIFIER}" "$@"
"#;

const FAKE_BWRAP: &str = r#"#!/bin/sh
set -eu
while [ "$#" -gt 0 ]; do
  case $1 in
  --ro-bind | --bind | --ro-bind-fd | --bind-fd)
    printf '%s %s %s\n' "$1" "$2" "$3" >>"${FAKE_BWRAP_LOG}"
    shift 3
    ;;
  --tmpfs)
    printf '%s %s\n' "$1" "$2" >>"${FAKE_BWRAP_LOG}"
    shift 2
    ;;
  --setenv)
    name=$2
    value=$3
    case ${name} in
    HOME) HOME=${value}; export HOME ;;
    BASIC_MEMORY_CONFIG_DIR) BASIC_MEMORY_CONFIG_DIR=${value}; export BASIC_MEMORY_CONFIG_DIR ;;
    XDG_CACHE_HOME) XDG_CACHE_HOME=${value}; export XDG_CACHE_HOME ;;
    FASTEMBED_CACHE_PATH) FASTEMBED_CACHE_PATH=${value}; export FASTEMBED_CACHE_PATH ;;
    TMPDIR) TMPDIR=${value}; export TMPDIR ;;
    *) ;;
    esac
    shift 3
    ;;
  --proc | --dev | --chdir)
    shift 2
    ;;
  --clearenv | --unshare-pid | --die-with-parent | --new-session | --unshare-net)
    printf '%s\n' "$1" >>"${FAKE_BWRAP_LOG}"
    shift
    ;;
  *)
    command=$1
    shift
    if [ "${command}" = "${FAKE_BASIC_MEMORY}" ] && [ "${1-}" = mcp ]; then
      printf '%s\n' 'serving MCP process started' >>"${FAKE_SERVE_LOG}"
    fi
    exec "${command}" "$@"
    ;;
  esac
done
printf '%s\n' 'Synthetic bubblewrap expected a command' >&2
exit 1
"#;

const FAKE_BASIC_MEMORY: &str = r#"#!/bin/sh
set -eu
if [ "${1-}" = project ] && [ "${2-}" = add ]; then
  library=$4
  printf '%s\n' "${BASIC_MEMORY_CONFIG_DIR}" >>"${FAKE_CONFIG_LOG}"
  printf '%s\n' "${library}" >>"${FAKE_MIRROR_LOG}"
  [ -f "${library}/public/public canary.md" ] || {
    printf '%s\n' 'Synthetic mirror is missing its committed public entry' >&2
    exit 1
  }
  [ ! -f "${library}/public/untracked-public.md" ] || {
    printf '%s\n' 'Synthetic mirror included an untracked public entry' >&2
    exit 1
  }
  if [ "${FAKE_EXPECT_PUBLIC_ONLY}" = true ]; then
    [ ! -e "${library}/internal" ] && [ ! -e "${library}/private" ] || {
      printf '%s\n' 'Public-only mirror included a non-public directory' >&2
      exit 1
    }
    [ "$(find "${library}" -type f | wc -l)" -eq 3 ] || {
      printf '%s\n' 'Public-only mirror included unexpected files' >&2
      exit 1
    }
    if rg -l 'APP_PRIVATE_CANARY|APP_INTERNAL_CANARY' "${library}" >/dev/null; then
      printf '%s\n' 'Public-only mirror included a private marker' >&2
      exit 1
    fi
  else
    [ -f "${library}/internal/internal-canary.md" ] && [ -f "${library}/private/private-canary.md" ] || {
      printf '%s\n' 'Default mirror did not include the committed full vault' >&2
      exit 1
    }
    [ "$(find "${library}" -type f | wc -l)" -eq 5 ] || {
      printf '%s\n' 'Default mirror included unexpected files' >&2
      exit 1
    }
  fi
  if [ "${FAKE_ADD_EXTRA:-false}" = true ] && [ "${BASIC_MEMORY_CONFIG_DIR##*/}" = prep-config ]; then
    printf '%s\n' 'unexpected file' >"${library}/public/extra.md"
  fi
  if [ "${FAKE_SIGNAL_PARENT-}" = true ] && [ "${BASIC_MEMORY_CONFIG_DIR##*/}" = prep-config ]; then
    kill -TERM "${PPID}"
    exit 0
  fi
  if [ -n "${FAKE_MANIFEST_MUTATION-}" ] && [ "${BASIC_MEMORY_CONFIG_DIR##*/}" = prep-config ]; then
    manifest="$(dirname -- "${BASIC_MEMORY_CONFIG_DIR}")/public-tree.manifest.json"
    case ${FAKE_MANIFEST_MUTATION} in
    delete)
      rm -f -- "${manifest}"
      ;;
    replace)
      rm -f -- "${manifest}"
      printf '%s\n' 'replacement sentinel' >"${manifest}"
      ;;
    tamper)
      "${MANIFEST_TAMPER_BIN}" "${manifest}"
      ;;
    *)
      printf 'Unknown synthetic manifest mutation: %s\n' "${FAKE_MANIFEST_MUTATION}" >&2
      exit 2
      ;;
    esac
  fi
fi
"#;

const PER_RUN_FAKE_VARS: [&str; 7] = [
  "FAKE_GIT_RACE",
  "FAKE_TAMPER_PARENT",
  "FAKE_FAIL_PUBLIC_MANIFEST",
  "FAKE_SIGNAL_PARENT",
  "FAKE_ADD_EXTRA",
  "FAKE_MANIFEST_MUTATION",
  "FAKE_EXPECT_PUBLIC_ONLY",
];

fn s(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn combined(captured: &Captured) -> String {
  format!("{}{}", captured.stdout, captured.stderr)
}

fn make_writable_recursive(root: &Path) {
  if let Ok(entries) = fs::read_dir(root) {
    for entry in entries.flatten() {
      let path = entry.path();
      if path.is_dir() {
        make_writable_recursive(&path);
      }
    }
  }
  let _ = fs::set_permissions(root, fs::Permissions::from_mode(0o755));
}

fn count_files(root: &Path) -> usize {
  let mut count = 0;
  let mut stack = vec![root.to_path_buf()];
  while let Some(dir) = stack.pop() {
    if let Ok(entries) = fs::read_dir(&dir) {
      for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
          stack.push(path);
        } else {
          count += 1;
        }
      }
    }
  }
  count
}

fn any_file_contains(root: &Path, needles: &[&str]) -> bool {
  let mut stack = vec![root.to_path_buf()];
  while let Some(dir) = stack.pop() {
    if let Ok(entries) = fs::read_dir(&dir) {
      for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
          stack.push(path);
        } else if let Ok(bytes) = fs::read(&path) {
          let text = String::from_utf8_lossy(&bytes);
          if needles.iter().any(|needle| text.contains(needle)) {
            return true;
          }
        }
      }
    }
  }
  false
}

fn slugify(name: &str) -> String {
  let mut slug = String::new();
  for ch in name.chars() {
    match ch {
      'A'..='Z' => slug.push(ch.to_ascii_lowercase()),
      ' ' => slug.push('-'),
      'a'..='z' | '0'..='9' | '-' => slug.push(ch),
      _ => {}
    }
  }
  slug
}

fn write_entry(path: &Path, marker: &str) -> Result<()> {
  if let Some(parent) = path.parent() {
    create_dir_all(parent)?;
  }
  let file_name = path
    .file_name()
    .map_or_default(|name| name.to_string_lossy().into_owned());
  let is_markdown = path.extension().is_some_and(|ext| ext == "md" || ext == "MARKDOWN");
  if is_markdown {
    let stem = match file_name.rsplit_once('.') {
      Some((stem, _ext)) => stem.to_owned(),
      None => file_name.clone(),
    };
    let slug = slugify(&stem);
    let text = if s(path).contains("/public/") {
      format!(
        "---\npermalink: synthetic/{slug}\nid: synthetic/{slug}\ntype: note\nvisibility: public\n---\n\n{marker}\n"
      )
    } else {
      format!("---\npermalink: synthetic/{slug}\n---\n\n{marker}\n")
    };
    write_text(path, &text)
  } else {
    write_text(path, &format!("{marker}\n"))
  }
}

fn on_path(program: &str) -> Option<PathBuf> {
  let path = std::env::var_os("PATH")?;
  std::env::split_paths(&path)
    .map(|dir| dir.join(program))
    .find(|candidate| {
      candidate.is_file() && fs::metadata(candidate).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
    })
}

fn git_in(dir: &Path, args: &[&str], label: &str) -> Result<Captured> {
  let mut command = vec!["git".to_owned()];
  command.extend(args.iter().map(|arg| (*arg).to_owned()));
  common::run_checked_in_dir(&command, dir, &[], &[], label)
}

struct Ctx {
  root: PathBuf,
  fixture: PathBuf,
  vault: PathBuf,
  vault_git_path: String,
  vault_git_pathspec: String,
  script: PathBuf,
  fake_basic_memory: PathBuf,
  base_envs: Vec<(String, String)>,
  bwrap_log: PathBuf,
  config_log: PathBuf,
  mirror_log: PathBuf,
  serve_log: PathBuf,
  output_file: PathBuf,
  initial_commit: String,
}

impl Ctx {
  fn refs(pairs: &[(String, String)]) -> Vec<(&str, &str)> {
    pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
  }

  fn layered(&self, extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut pairs = self.base_envs.clone();
    pairs.extend(extra.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())));
    pairs
  }

  /// Run agent-mirror.sh once (the shell's `run_mirror` core):
  /// asserts the visibility banner, snapshot paths under the
  /// output parent, prep/serve config split, and mirror shape.
  /// Returns (`mirror_library`, `source_library`, combined output).
  #[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
  fn run_mirror_case(
    &self,
    mode: &str,
    output_parent: &Path,
    extra_envs: &[(&str, &str)],
    unset: &[&str],
    expect_success: bool,
  ) -> Result<(String, String, String)> {
    create_dir_all(output_parent)?;
    truncate_file(&self.bwrap_log)?;
    truncate_file(&self.config_log)?;
    truncate_file(&self.mirror_log)?;
    let public_only = mode == "public" || mode == "public-manifest";
    let mut argv: Vec<String> = vec!["sh".to_owned(), s(&self.script)];
    if public_only {
      argv.push("--public-only".to_owned());
    }
    if mode == "public-manifest" {
      argv.push("--public-manifest".to_owned());
    }
    argv.push(s(output_parent));
    argv.push(s(&self.fake_basic_memory));
    let pairs = self.layered(extra_envs);
    let refs = Self::refs(&pairs);
    let captured = run(&argv, &refs, unset)?;
    let output = combined(&captured);
    let _ = write_text(&self.output_file, &output);
    if expect_success && captured.status != 0 {
      return Err(
        format!(
          "agent-mirror {} run failed with status {}:\n{output}",
          mode, captured.status
        )
        .into(),
      );
    }
    let banner = if public_only {
      "Visibility: public only"
    } else {
      "Visibility: full selected vault"
    };
    if !output.contains(banner) {
      return Err(format!("expected {banner:?} in output:\n{output}").into());
    }
    let mirror_library = first_prefixed_value(&output, "Snapshot: ").unwrap_or_default();
    let source_library = first_prefixed_value(&output, "Pristine source snapshot: ").unwrap_or_default();
    if mirror_library.is_empty() || source_library.is_empty() {
      return Err(format!("output is missing snapshot paths:\n{output}").into());
    }
    let parent_prefix = format!("{}/", s(output_parent));
    if !format!("{mirror_library}/").starts_with(&parent_prefix)
      || !format!("{source_library}/").starts_with(&parent_prefix)
    {
      return Err(
        format!(
          "snapshot paths escaped the output parent: mirror={mirror_library} source={source_library} parent={}",
          s(output_parent)
        )
        .into(),
      );
    }
    if line_count(&self.config_log)? != 2 {
      return Err("expected exactly 2 basic-memory config registrations".into());
    }
    let config_lines = read_lines(&self.config_log)?;
    let prep_config = config_lines.first().cloned().unwrap_or_default();
    let serve_config = config_lines.get(1).cloned().unwrap_or_default();
    if prep_config == serve_config || !prep_config.ends_with("/prep-config") || !serve_config.ends_with("/serve-config")
    {
      return Err(format!("unexpected prep/serve configs: {prep_config:?} vs {serve_config:?}").into());
    }
    let bwrap_text = fs::read_to_string(&self.bwrap_log).unwrap_or_default();
    if !bwrap_text.contains("--unshare-net") {
      return Err("bwrap log is missing --unshare-net".into());
    }
    if line_count(&self.mirror_log)? != 2 {
      return Err("expected exactly 2 mirror registrations".into());
    }
    let mirror_path = Path::new(&mirror_library);
    let source_path = Path::new(&source_library);
    if public_only {
      if !mirror_path.join("public/public canary.md").is_file()
        || !source_path.join("public/public canary.md").is_file()
      {
        return Err("public canary missing from a snapshot".into());
      }
      if mirror_path.join("private").exists() || source_path.join("private").exists() {
        return Err("public-only snapshot contains a private directory".into());
      }
      if count_files(mirror_path) != 3 || count_files(source_path) != 3 {
        return Err(
          format!(
            "public-only snapshots must contain exactly 3 files (mirror {}, source {})",
            count_files(mirror_path),
            count_files(source_path)
          )
          .into(),
        );
      }
      if mode == "public-manifest" {
        self.check_manifest(&source_library, &output)?;
      }
      if any_file_contains(output_parent, &["APP_PRIVATE_CANARY", "APP_INTERNAL_CANARY"]) {
        return Err("Public-only run directory contains a private marker".into());
      }
    } else {
      if !mirror_path.join("internal/internal-canary.md").is_file()
        || !mirror_path.join("private/private-canary.md").is_file()
      {
        return Err("Default mirror did not include the committed full vault".into());
      }
      if count_files(mirror_path) != 5 {
        return Err(
          format!(
            "Default mirror must contain exactly 5 files, found {}",
            count_files(mirror_path)
          )
          .into(),
        );
      }
    }
    Ok((mirror_library, source_library, output))
  }

  fn check_manifest(&self, source_library: &str, output: &str) -> Result<()> {
    let stripped = source_library.strip_suffix("/source/library").unwrap_or(source_library);
    let manifest_path = Path::new(stripped).join("public-tree.manifest.json");
    if !manifest_path.is_file() {
      return Err(format!("public manifest missing at {}", manifest_path.display()).into());
    }
    if !output.contains("Public manifest preparation evidence (not durable identity or authorization):") {
      return Err("output is missing the public-manifest evidence line".into());
    }
    let manifest_text = fs::read_to_string(&manifest_path)?;
    let commit_marker = "\"commit\":\"";
    let commit = manifest_text.rfind(commit_marker).map_or_default(|index| {
      let rest = &manifest_text[index + commit_marker.len()..];
      rest.chars().take_while(char::is_ascii_hexdigit).collect::<String>()
    });
    if commit != self.initial_commit {
      return Err("public manifest did not retain the pinned commit".into());
    }
    let vault_path_field = format!("\"vault_path\":\"{}\"", self.vault_git_path);
    if !manifest_text.contains(&vault_path_field) {
      return Err("public manifest did not retain the explicit vault path".into());
    }
    let mut found_canary = false;
    let mut search_from = 0;
    let encoding_marker = "\"path_base64\":\"";
    while let Some(offset) = manifest_text[search_from..].find(encoding_marker) {
      let start = search_from + offset + encoding_marker.len();
      let Some(end_offset) = manifest_text[start..].find('"') else {
        break;
      };
      let encoded = &manifest_text[start..start + end_offset];
      let decoded = BASE64
        .decode(encoded)
        .map_or_default(|bytes| String::from_utf8_lossy(&bytes).into_owned());
      if decoded == "public canary.md" {
        found_canary = true;
      }
      if decoded.starts_with("internal/") || decoded.starts_with("private/") {
        return Err("public manifest described a non-public entry".into());
      }
      search_from = start + end_offset + 1;
    }
    if !found_canary {
      return Err("public manifest did not describe only the pinned public tree".into());
    }
    Ok(())
  }
}

impl Ctx {
  fn run_mode(&self, mode: &str, output_parent: &Path) -> Result<(String, String, String)> {
    let public_only = mode == "public" || mode == "public-manifest";
    let expect = if public_only { "true" } else { "false" };
    let vault_value = s(&self.vault);
    let extra = [
      ("FAKE_EXPECT_PUBLIC_ONLY", expect),
      ("APP_VAULT_ROOT", vault_value.as_str()),
    ];
    let mut unset: Vec<&str> = PER_RUN_FAKE_VARS
      .iter()
      .copied()
      .filter(|name| *name != "FAKE_EXPECT_PUBLIC_ONLY")
      .collect();
    unset.push("APP_CONFIG");
    self.run_mirror_case(mode, output_parent, &extra, &unset, true)
  }

  fn script_run(&self, args: &[&str], extra: &[(&str, &str)], unset: &[&str]) -> Result<Captured> {
    let mut command = vec!["sh".to_owned(), s(&self.script)];
    command.extend(args.iter().map(|arg| (*arg).to_owned()));
    command.push(s(&self.fake_basic_memory));
    let pairs = self.layered(extra);
    let refs = Self::refs(&pairs);
    run(&command, &refs, unset)
  }
}

fn run_all() -> Result<()> {
  let root = repo_root();
  let root_base = temp_root("agent-mirror-suite-")?;
  let outcome = run_scenario(&root, &root_base);
  make_writable_recursive(&root_base);
  let _ = fs::remove_dir_all(&root_base);
  outcome
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
fn run_scenario(source_root: &Path, root_base: &Path) -> Result<()> {
  let root = root_base.join("test workspace");
  create_dir_all(&root)?;
  let fixture = root.join("external vault");
  let vault_git_path = ":(glob) dir/library tree".to_owned();
  let vault_git_path_plain = ":(glob) dir/library tree";
  let vault_git_pathspec = format!(":(literal){vault_git_path}");
  let vault = fixture.join(vault_git_path_plain);
  let fake_bin = root.join("bin");
  for dir in [
    vault.join("public"),
    vault.join("internal"),
    vault.join("private"),
    fake_bin.clone(),
  ] {
    create_dir_all(&dir)?;
  }

  let real_git = on_path("git").ok_or("git not found on PATH")?;
  write_shim(&fake_bin.join("git"), FAKE_GIT)?;
  write_shim(&fake_bin.join("public-verifier"), FAKE_VERIFIER)?;
  write_shim(&fake_bin.join("bwrap"), FAKE_BWRAP)?;
  write_shim(&fake_bin.join("basic-memory"), FAKE_BASIC_MEMORY)?;

  let engine_dir = source_root.join("controller/engine");
  run_checked(
    &[
      "cargo".to_owned(),
      "build".to_owned(),
      "--quiet".to_owned(),
      "--locked".to_owned(),
      "--manifest-path".to_owned(),
      s(&engine_dir.join("Cargo.toml")),
      "--bin".to_owned(),
      "public-verifier".to_owned(),
    ],
    &[],
    &[],
    "public-verifier build",
  )?;
  run_checked(
    &[
      "cargo".to_owned(),
      "build".to_owned(),
      "--quiet".to_owned(),
      "--locked".to_owned(),
      "--manifest-path".to_owned(),
      s(&source_root.join("xtask/Cargo.toml")),
      "--bin".to_owned(),
      "manifest-tamper".to_owned(),
    ],
    &[],
    &[],
    "manifest-tamper build",
  )?;
  let target_dir = resolve_target_dir(&engine_dir)?;
  let real_verifier = target_dir.join("debug/public-verifier");
  let manifest_tamper_bin = target_dir.join("debug/manifest-tamper");

  git_in(&fixture, &["init", "-q"], "fixture git init")?;
  write_entry(&vault.join("public/public canary.md"), "APP_PUBLIC_CANARY $Format:%H$")?;
  write_entry(&vault.join("internal/internal-canary.md"), "APP_INTERNAL_CANARY")?;
  write_entry(&vault.join("private/private-canary.md"), "APP_PRIVATE_CANARY")?;
  write_entry(&vault.join("public/linebreak.md"), "APP_NEWLINE_CANARY")?;
  write_text(&vault.join("public/.gitattributes"), "\n")?;
  git_in(&fixture, &["add", &vault_git_pathspec], "fixture git add")?;
  git_in(
    &fixture,
    &[
      "-c",
      "user.name=Mirror Test",
      "-c",
      "user.email=mirror@example.invalid",
      "commit",
      "-qm",
      "Add synthetic full vault",
    ],
    "fixture git commit",
  )?;
  let initial_commit = git_in(&fixture, &["rev-parse", "HEAD"], "fixture rev-parse")?
    .stdout
    .trim()
    .to_owned();
  write_entry(&vault.join("public/untracked-public.md"), "APP_UNTRACKED_PUBLIC")?;
  let status_before = git_in(
    &fixture,
    &["status", "--porcelain", "--untracked-files=all"],
    "fixture git status before",
  )?
  .stdout;

  let original_path = std::env::var("PATH").unwrap_or_default();
  let base_envs: Vec<(String, String)> = vec![
    ("PATH".to_owned(), format!("{}:{original_path}", s(&fake_bin))),
    ("PRJ_BWRAP".to_owned(), s(&fake_bin.join("bwrap"))),
    ("FAKE_BWRAP_LOG".to_owned(), s(&root.join("bwrap.log"))),
    ("FAKE_CONFIG_LOG".to_owned(), s(&root.join("config-paths"))),
    ("FAKE_MIRROR_LOG".to_owned(), s(&root.join("mirror-paths"))),
    ("FAKE_SERVE_LOG".to_owned(), s(&root.join("serve-processes"))),
    ("FAKE_BASIC_MEMORY".to_owned(), s(&fake_bin.join("basic-memory"))),
    ("FAKE_REAL_GIT".to_owned(), s(&real_git)),
    ("FAKE_REAL_VERIFIER".to_owned(), s(&real_verifier)),
    ("MANIFEST_TAMPER_BIN".to_owned(), s(&manifest_tamper_bin)),
    ("PUBLIC_VERIFIER".to_owned(), s(&fake_bin.join("public-verifier"))),
  ];

  let ctx = Ctx {
    root: root.clone(),
    fixture: fixture.clone(),
    vault: vault.clone(),
    vault_git_path,
    vault_git_pathspec,
    script: source_root.join("build/agent-mirror.sh"),
    fake_basic_memory: fake_bin.join("basic-memory"),
    base_envs,
    bwrap_log: root.join("bwrap.log"),
    config_log: root.join("config-paths"),
    mirror_log: root.join("mirror-paths"),
    serve_log: root.join("serve-processes"),
    output_file: root.join("output"),
    initial_commit,
  };

  mirror_modes(&ctx)?;
  config_selection_cases(&ctx)?;
  rejection_cases(&ctx, &vault)?;
  race_and_gitlink_cases(&ctx, &vault)?;

  let status_after = git_in(
    &fixture,
    &["status", "--porcelain", "--untracked-files=all"],
    "fixture git status after",
  )?
  .stdout;
  if status_after != status_before {
    return Err("fixture vault working tree changed during the suite".into());
  }
  println!("standalone agent mirror modes: passed");
  Ok(())
}

fn write_shim(path: &Path, content: &str) -> Result<()> {
  write_text(path, content)?;
  fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
  Ok(())
}

fn resolve_target_dir(engine_dir: &Path) -> Result<PathBuf> {
  if let Ok(value) = std::env::var("CARGO_TARGET_DIR")
    && !value.is_empty()
  {
    return Ok(PathBuf::from(value));
  }
  let captured = run_checked(
    &[
      "cargo".to_owned(),
      "metadata".to_owned(),
      "--locked".to_owned(),
      "--no-deps".to_owned(),
      "--format-version".to_owned(),
      "1".to_owned(),
      "--manifest-path".to_owned(),
      s(&engine_dir.join("Cargo.toml")),
    ],
    &[],
    &[],
    "cargo metadata",
  )?;
  let marker = "\"target_directory\":\"";
  let start = captured
    .stdout
    .find(marker)
    .map(|index| index + marker.len())
    .ok_or("cargo metadata did not report a target_directory")?;
  let rest = &captured.stdout[start..];
  let end = rest.find('"').ok_or("cargo metadata target_directory unterminated")?;
  Ok(PathBuf::from(&rest[..end]))
}

fn mirror_modes(ctx: &Ctx) -> Result<()> {
  ctx.run_mode("full", &ctx.root.join("output-full"))?;
  ctx.run_mode("public", &ctx.root.join("output-public"))?;
  ctx.run_mode("public-manifest", &ctx.root.join("output-public-manifest"))?;
  Ok(())
}

fn snapshot_canary_present(output: &str) -> bool {
  let Some(library) = first_prefixed_value(output, "Snapshot: ") else {
    return false;
  };
  Path::new(&library).join("public/public canary.md").is_file()
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
fn config_selection_cases(ctx: &Ctx) -> Result<()> {
  let root = &ctx.root;
  let vault_value = s(&ctx.vault);
  // APP_CONFIG selects the nested vault.
  write_text(
    &root.join("mirror-config.toml"),
    &format!("default = 'external'\n[vaults.external]\npath = '{vault_value}'\n"),
  )?;
  let config_value = s(&root.join("mirror-config.toml"));
  let out = root.join("output-config-vault");
  create_dir_all(&out)?;
  truncate_file(&ctx.config_log)?;
  truncate_file(&ctx.mirror_log)?;
  let captured = ctx.script_run(
    &["--public-only", &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("APP_CONFIG", config_value.as_str()),
    ],
    &["APP_VAULT_ROOT"],
  )?;
  let output = combined(&captured);
  if captured.status != 0 {
    return Err(format!("APP_CONFIG selection failed:\n{output}").into());
  }
  if !output.contains("Visibility: public only") || !snapshot_canary_present(&output) {
    return Err(format!("APP_CONFIG selection output wrong:\n{output}").into());
  }

  // Explicit --config selects the vault.
  let out = root.join("output-explicit-config-vault");
  create_dir_all(&out)?;
  let captured = ctx.script_run(
    &["--public-only", "--config", &config_value, &s(&out)],
    &[("FAKE_EXPECT_PUBLIC_ONLY", "true")],
    &["APP_VAULT_ROOT", "APP_CONFIG"],
  )?;
  let output = combined(&captured);
  if captured.status != 0 || !snapshot_canary_present(&output) {
    return Err(format!("explicit --config selection failed:\n{output}").into());
  }

  // --vault-root wins over an inherited missing APP_CONFIG.
  let out = root.join("output-explicit-vault-root");
  create_dir_all(&out)?;
  let missing_inherited = s(&root.join("missing-inherited.toml"));
  let vault_root_flag = "--vault-root".to_string();
  let captured = ctx.script_run(
    &["--public-only", &vault_root_flag, &vault_value, &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("APP_CONFIG", missing_inherited.as_str()),
    ],
    &["APP_VAULT_ROOT"],
  )?;
  let output = combined(&captured);
  if captured.status != 0 || !output.contains("Visibility: public only") {
    return Err(format!("--vault-root selection failed:\n{output}").into());
  }

  // APP_VAULT_ROOT wins over APP_CONFIG.
  write_text(
    &root.join("mirror-wrong-config.toml"),
    &format!(
      "default = 'missing'\n[vaults.missing]\npath = '{}'\n",
      s(&root.join("missing-vault"))
    ),
  )?;
  let wrong_config = s(&root.join("mirror-wrong-config.toml"));
  let out = root.join("output-env-over-config");
  create_dir_all(&out)?;
  let captured = ctx.script_run(
    &["--public-only", &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("APP_VAULT_ROOT", vault_value.as_str()),
      ("APP_CONFIG", wrong_config.as_str()),
    ],
    &[],
  )?;
  let output = combined(&captured);
  if captured.status != 0 || !output.contains("Visibility: public only") {
    return Err(format!("APP_VAULT_ROOT precedence failed:\n{output}").into());
  }

  // A missing APP_CONFIG fails even with APP_VAULT_ROOT set.
  let out = root.join("output-missing-config");
  create_dir_all(&out)?;
  let missing_config = s(&root.join("missing.toml"));
  let captured = ctx.script_run(
    &["--public-only", &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("APP_VAULT_ROOT", vault_value.as_str()),
      ("APP_CONFIG", missing_config.as_str()),
    ],
    &[],
  )?;
  let output = combined(&captured);
  if captured.status == 0 {
    return Err("Expected a missing config to fail even with APP_VAULT_ROOT".into());
  }
  if !output.contains("could not read the vault config") {
    return Err(format!("missing-config output wrong:\n{output}").into());
  }

  // Poisoned ambient Git environment must not redirect the snapshot.
  let wrong_repo = root.join("wrong-git-environment");
  create_dir_all(&wrong_repo)?;
  git_in(&wrong_repo, &["init", "-q"], "wrong repo init")?;
  let out = root.join("output-public-poisoned-git-env");
  create_dir_all(&out)?;
  let captured = ctx.script_run(
    &["--public-only", "--public-manifest", &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("APP_VAULT_ROOT", vault_value.as_str()),
      ("GIT_DIR", s(&wrong_repo.join(".git")).as_str()),
      ("GIT_WORK_TREE", s(&wrong_repo).as_str()),
      ("GIT_OBJECT_DIRECTORY", s(&wrong_repo.join(".git/objects")).as_str()),
      (
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        s(&wrong_repo.join(".git/objects")).as_str(),
      ),
      ("GIT_CONFIG_COUNT", "1"),
      ("GIT_CONFIG_KEY_0", "core.repositoryformatversion"),
      ("GIT_CONFIG_VALUE_0", "999"),
    ],
    &["APP_CONFIG"],
  )?;
  let output = combined(&captured);
  if captured.status != 0 {
    return Err(format!("poisoned git env run failed:\n{output}").into());
  }
  if !output.contains(&format!("Source commit: {}", ctx.initial_commit)) {
    return Err(format!("poisoned git env output wrong:\n{output}").into());
  }
  Ok(())
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
fn rejection_cases(ctx: &Ctx, vault: &Path) -> Result<()> {
  let root = &ctx.root;
  let vault_value = s(vault);
  let base_unset: Vec<&str> = PER_RUN_FAKE_VARS.to_vec();

  // --public-manifest requires --public-only, with no side effects.
  let out = root.join("output-manifest-requires-public");
  create_dir_all(&out)?;
  let captured = ctx.script_run(
    &["--public-manifest", &s(&out)],
    &[("APP_VAULT_ROOT", vault_value.as_str())],
    &base_unset,
  )?;
  let output = combined(&captured);
  if captured.status == 0 {
    return Err("Expected --public-manifest to require --public-only".into());
  }
  if !output.contains("--public-manifest requires --public-only") {
    return Err(format!("manifest-requires-public output wrong:\n{output}").into());
  }
  if fs::read_dir(&out)?.next().is_some() {
    return Err("rejected --public-manifest run produced output".into());
  }

  // Manifest mount-boundary failure fails closed before serving.
  let out = root.join("output-manifest-mount-failure");
  create_dir_all(&out)?;
  truncate_file(&ctx.config_log)?;
  truncate_file(&ctx.mirror_log)?;
  truncate_file(&ctx.serve_log)?;
  let captured = ctx.script_run(
    &["--public-only", "--public-manifest", &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("FAKE_FAIL_PUBLIC_MANIFEST", "true"),
      ("APP_VAULT_ROOT", vault_value.as_str()),
    ],
    &["APP_CONFIG"],
  )?;
  let output = combined(&captured);
  if captured.status == 0 {
    return Err("Expected an unsupported manifest mount boundary to fail closed".into());
  }
  if !output.contains("manifest output ancestry crosses a mount boundary")
    || !output.contains("no public serving process was started")
  {
    return Err(format!("manifest mount failure output wrong:\n{output}").into());
  }
  assert_logs_empty(ctx)?;
  if !find_files(&out, "public-tree.manifest.json")?.is_empty() {
    return Err("mount-failure run left a manifest".into());
  }

  // TERM during preparation fails before serving or manifest output.
  let out = root.join("output-manifest-signal");
  create_dir_all(&out)?;
  truncate_file(&ctx.config_log)?;
  truncate_file(&ctx.mirror_log)?;
  truncate_file(&ctx.serve_log)?;
  let captured = ctx.script_run(
    &["--public-only", "--public-manifest", &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("FAKE_SIGNAL_PARENT", "true"),
      ("APP_VAULT_ROOT", vault_value.as_str()),
    ],
    &["APP_CONFIG"],
  )?;
  if captured.status == 0 {
    return Err("Expected TERM during preparation to fail".into());
  }
  if line_count(&ctx.serve_log)? != 0 {
    return Err("signal run started a serving process".into());
  }
  if !find_files(&out, "public-tree.manifest.json")?.is_empty() {
    return Err("signal run left a manifest".into());
  }

  // An extra prepared file fails shape verification.
  let out = root.join("output-prepared-extra");
  create_dir_all(&out)?;
  truncate_file(&ctx.config_log)?;
  let captured = ctx.script_run(
    &["--public-only", "--public-manifest", &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("FAKE_ADD_EXTRA", "true"),
      ("APP_VAULT_ROOT", vault_value.as_str()),
    ],
    &["APP_CONFIG"],
  )?;
  let output = combined(&captured);
  if captured.status == 0 {
    return Err("Expected prepared mirror shape verification to fail".into());
  }
  if !output.contains("prepared mirror paths and entry types differ") {
    return Err(format!("prepared-extra output wrong:\n{output}").into());
  }
  if !find_files(&out, "public-tree.manifest.json")?.is_empty() {
    return Err("prepared-extra run left a manifest".into());
  }
  if line_count(&ctx.config_log)? != 1 {
    return Err("prepared-extra run registered unexpected configs".into());
  }

  // Manifest mutations fail the recheck before launcher output.
  for mutation in ["tamper", "delete", "replace"] {
    let out = root.join(format!("output-manifest-{mutation}-failure"));
    create_dir_all(&out)?;
    truncate_file(&ctx.config_log)?;
    truncate_file(&ctx.mirror_log)?;
    truncate_file(&ctx.serve_log)?;
    let captured = ctx.script_run(
      &["--public-only", "--public-manifest", &s(&out)],
      &[
        ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
        ("FAKE_MANIFEST_MUTATION", mutation),
        ("APP_VAULT_ROOT", vault_value.as_str()),
      ],
      &["APP_CONFIG"],
    )?;
    let output = combined(&captured);
    if captured.status == 0 {
      return Err(format!("Expected prepared public manifest {mutation} to fail verification").into());
    }
    if !output.contains("prepared public manifest recheck failed") {
      return Err(format!("{mutation} recheck output wrong:\n{output}").into());
    }
    if output.contains("MCP launcher:") {
      return Err(format!("A {mutation} manifest reached launcher output before verification").into());
    }
    // The shell asserts `[ ! -s MIRROR ] && [ ! -s SERVE ]`, but under
    // `set -e` a failing non-final && operand is exempt — and the
    // prep registration legitimately appends to the mirror log
    // before the recheck. Only the serve log (no serving process
    // started) is effectively enforced; mirror that here.
    if line_count(&ctx.serve_log)? != 0 {
      return Err(format!("{mutation} run started a serving process").into());
    }
    let manifests = find_files(&out, "public-tree.manifest.json")?;
    if mutation == "replace" {
      let Some(manifest) = manifests.first() else {
        return Err("replace mutation left no manifest".into());
      };
      let contents = fs::read_to_string(manifest)?;
      if contents.trim_end_matches('\n') != "replacement sentinel" {
        return Err("replace mutation manifest contents differ".into());
      }
    } else if !manifests.is_empty() {
      return Err(format!("{mutation} run left a manifest").into());
    }
  }

  replace_ref_case(ctx, vault)?;
  symlink_cases(ctx, vault)?;
  attribute_cases(ctx, vault)?;
  Ok(())
}

fn assert_logs_empty(ctx: &Ctx) -> Result<()> {
  for log in [&ctx.config_log, &ctx.mirror_log, &ctx.serve_log] {
    if log.exists() && line_count(log)? != 0 {
      return Err(format!("expected {} to be empty", log.display()).into());
    }
  }
  Ok(())
}

fn replace_ref_case(ctx: &Ctx, vault: &Path) -> Result<()> {
  let original_commit = git_in(&ctx.fixture, &["rev-parse", "HEAD"], "replace-ref HEAD")?
    .stdout
    .trim()
    .to_owned();
  write_entry(&vault.join("public/public canary.md"), "APP_REPLACEMENT_CANARY")?;
  git_in(
    &ctx.fixture,
    &["add", &format!("{}/public/public canary.md", ctx.vault_git_pathspec)],
    "replace-ref add",
  )?;
  git_in(
    &ctx.fixture,
    &[
      "-c",
      "user.name=Mirror Test",
      "-c",
      "user.email=mirror@example.invalid",
      "commit",
      "-qm",
      "Synthetic replacement target",
    ],
    "replace-ref commit",
  )?;
  let replacement_commit = git_in(&ctx.fixture, &["rev-parse", "HEAD"], "replacement HEAD")?
    .stdout
    .trim()
    .to_owned();
  git_in(
    &ctx.fixture,
    &["reset", "--hard", &original_commit],
    "replace-ref reset",
  )?;
  git_in(
    &ctx.fixture,
    &["replace", &original_commit, &replacement_commit],
    "git replace",
  )?;
  let (mirror_library, source_library, output) = ctx.run_mode("public", &ctx.root.join("output-public-replace-ref"))?;
  if !output.contains(&format!("Source commit: {original_commit}")) {
    return Err(format!("replace-ref output wrong:\n{output}").into());
  }
  let expected = "---\npermalink: synthetic/public-canary\nid: synthetic/public-canary\ntype: note\nvisibility: public\n---\n\nAPP_PUBLIC_CANARY $Format:%H$\n";
  for library in [&source_library, &mirror_library] {
    let canary = Path::new(library).join("public/public canary.md");
    let contents = fs::read(&canary)?;
    if contents != expected.as_bytes() {
      return Err(
        format!(
          "replace-ref canary contents differ in {library}:\n{}",
          String::from_utf8_lossy(&contents)
        )
        .into(),
      );
    }
  }
  git_in(&ctx.fixture, &["replace", "-d", &original_commit], "git replace -d")?;
  Ok(())
}

fn symlink_cases(ctx: &Ctx, vault: &Path) -> Result<()> {
  let vault_value = s(vault);
  // Default mode rejects symlinks anywhere in the vault.
  symlink("../public/public canary.md", &vault.join("private/private-link.md"))?;
  git_in(
    &ctx.fixture,
    &["add", &format!("{}/private/private-link.md", ctx.vault_git_pathspec)],
    "add private link",
  )?;
  git_in(
    &ctx.fixture,
    &[
      "-c",
      "user.name=Mirror Test",
      "-c",
      "user.email=mirror@example.invalid",
      "commit",
      "-qm",
      "Add private synthetic link",
    ],
    "commit private link",
  )?;
  let out = ctx.root.join("output-reject-full");
  create_dir_all(&out)?;
  let captured = ctx.script_run(
    &[&s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "false"),
      ("APP_VAULT_ROOT", vault_value.as_str()),
    ],
    &["APP_CONFIG"],
  )?;
  let output = combined(&captured);
  if captured.status == 0 {
    return Err("Expected default mode to reject the committed private symlink".into());
  }
  if !output.contains("tracked symlinks exist in the vault") {
    return Err(format!("private-link rejection output wrong:\n{output}").into());
  }

  // Public-only ignores non-public symlinks.
  ctx.run_mode("public", &ctx.root.join("output-public-with-private-link"))?;

  // Public-only rejects public symlinks.
  symlink("../private/private-canary.md", &vault.join("public/leak.md"))?;
  git_in(
    &ctx.fixture,
    &["add", &format!("{}/public/leak.md", ctx.vault_git_pathspec)],
    "add public link",
  )?;
  git_in(
    &ctx.fixture,
    &[
      "-c",
      "user.name=Mirror Test",
      "-c",
      "user.email=mirror@example.invalid",
      "commit",
      "-qm",
      "Add public synthetic link",
    ],
    "commit public link",
  )?;
  let out = ctx.root.join("output-reject-public-link");
  create_dir_all(&out)?;
  let captured = ctx.script_run(
    &["--public-only", &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("APP_VAULT_ROOT", vault_value.as_str()),
    ],
    &["APP_CONFIG"],
  )?;
  let output = combined(&captured);
  if captured.status == 0 {
    return Err("Expected public-only mode to reject a symlink in public/".into());
  }
  if !output.contains("tracked symlinks exist in the committed public/ tree") {
    return Err(format!("public-link rejection output wrong:\n{output}").into());
  }
  git_in(
    &ctx.fixture,
    &["rm", "-q", &format!("{}/public/leak.md", ctx.vault_git_pathspec)],
    "rm public link",
  )?;
  git_in(
    &ctx.fixture,
    &[
      "-c",
      "user.name=Mirror Test",
      "-c",
      "user.email=mirror@example.invalid",
      "commit",
      "-qm",
      "Remove public synthetic link",
    ],
    "commit link removal",
  )?;
  Ok(())
}

fn symlink(original: &str, link: &Path) -> Result<()> {
  #[cfg(unix)]
  std::os::unix::fs::symlink(original, link)?;
  Ok(())
}

fn commit_attributes(ctx: &Ctx, vault: &Path, content: &str, message: &str) -> Result<()> {
  write_text(&vault.join("public/.gitattributes"), content)?;
  git_in(
    &ctx.fixture,
    &["add", &format!("{}/public/.gitattributes", ctx.vault_git_pathspec)],
    "add attributes",
  )?;
  git_in(
    &ctx.fixture,
    &[
      "-c",
      "user.name=Mirror Test",
      "-c",
      "user.email=mirror@example.invalid",
      "commit",
      "-qm",
      message,
    ],
    "commit attributes",
  )?;
  Ok(())
}

fn expect_public_rejection(ctx: &Ctx, vault: &Path, output_name: &str) -> Result<String> {
  let out = ctx.root.join(output_name);
  create_dir_all(&out)?;
  let captured = ctx.script_run(
    &["--public-only", &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("APP_VAULT_ROOT", s(vault).as_str()),
    ],
    &["APP_CONFIG"],
  )?;
  Ok(match captured.status {
    0 => {
      return Err(format!("expected public-only rejection for {output_name}, run succeeded").into());
    }
    _ => combined(&captured),
  })
}

fn attribute_cases(ctx: &Ctx, vault: &Path) -> Result<()> {
  let needle = "export-ignore or export-subst affects the committed public tree";
  // Committed neutral attributes pin the archive; a working-tree
  // export-ignore must not change it.
  commit_attributes(
    ctx,
    vault,
    "# synthetic neutral attributes\n",
    "Add synthetic public attributes file",
  )?;
  write_text(
    &vault.join("public/.gitattributes"),
    "\"public canary.md\" export-ignore\n",
  )?;
  ctx.run_mode("public", &ctx.root.join("output-public-working-tree-attributes"))?;

  // Committed export-ignore is rejected.
  commit_attributes(
    ctx,
    vault,
    "\"public canary.md\" export-ignore\n",
    "Add committed export-ignore rule",
  )?;
  let output = expect_public_rejection(ctx, vault, "output-reject-public-export-ignore")?;
  if !output.contains(needle) {
    return Err(format!("export-ignore rejection output wrong:\n{output}").into());
  }

  // Committed export-subst is rejected.
  commit_attributes(
    ctx,
    vault,
    "\"public canary.md\" export-subst\n",
    "Add committed export-subst rule",
  )?;
  let output = expect_public_rejection(ctx, vault, "output-reject-public-export-subst")?;
  if !output.contains(needle) {
    return Err(format!("export-subst rejection output wrong:\n{output}").into());
  }

  // Repository-local info attributes are also effective.
  let info_attributes = ctx.fixture.join(".git/info/attributes");
  if let Some(parent) = info_attributes.parent() {
    create_dir_all(parent)?;
  }
  write_text(
    &info_attributes,
    &format!(
      "\"{}/public/public canary.md\" export-ignore\n",
      ctx.vault_git_path_plain()
    ),
  )?;
  commit_attributes(ctx, vault, "\n", "Clear committed public export attributes")?;
  let output = expect_public_rejection(ctx, vault, "output-reject-public-info-attributes")?;
  if !output.contains(needle) {
    return Err(format!("info-attributes rejection output wrong:\n{output}").into());
  }

  // A global core.attributesFile override is also effective.
  write_text(&info_attributes, "")?;
  let global_attributes = ctx.root.join("global attributes");
  write_text(
    &global_attributes,
    &format!(
      "\"{}/public/public canary.md\" export-subst\n",
      ctx.vault_git_path_plain()
    ),
  )?;
  let global_home = ctx.root.join("global-home");
  create_dir_all(&global_home)?;
  write_text(
    &global_home.join(".gitconfig"),
    &format!("[core]\n  attributesFile = {}\n", s(&global_attributes)),
  )?;
  let out = ctx.root.join("output-reject-public-global-attributes");
  create_dir_all(&out)?;
  let home = std::env::var("HOME").unwrap_or_default();
  let captured = ctx.script_run(
    &["--public-only", &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("HOME", s(&global_home).as_str()),
      ("RUSTUP_HOME", format!("{home}/.rustup").as_str()),
      ("CARGO_HOME", format!("{home}/.cargo").as_str()),
      ("APP_VAULT_ROOT", s(vault).as_str()),
    ],
    &["APP_CONFIG"],
  )?;
  let output = combined(&captured);
  if captured.status == 0 {
    return Err("Expected public-only mode to reject a global attributes override".into());
  }
  if !output.contains(needle) {
    return Err(format!("global-attributes rejection output wrong:\n{output}").into());
  }
  Ok(())
}

impl Ctx {
  fn vault_git_path_plain(&self) -> &str {
    // The vault directory literally bears the pathspec-magic-looking
    // name `:(glob) dir/library tree`; git paths to it are spelled
    // with the `:(literal)` prefix so the name is matched literally.
    &self.vault_git_path
  }
}

fn race_and_gitlink_cases(ctx: &Ctx, vault: &Path) -> Result<()> {
  let vault_value = s(vault);
  for race in ["omitted-file", "rewritten-blob"] {
    truncate_file(&ctx.mirror_log)?;
    truncate_file(&ctx.config_log)?;
    let out = ctx.root.join(format!("output-reject-public-race-{race}"));
    create_dir_all(&out)?;
    let captured = ctx.script_run(
      &["--public-only", "--public-manifest", &s(&out)],
      &[
        ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
        ("FAKE_GIT_RACE", race),
        ("FAKE_TAMPER_PARENT", s(&out).as_str()),
        ("APP_VAULT_ROOT", vault_value.as_str()),
      ],
      &["APP_CONFIG"],
    )?;
    let output = combined(&captured);
    let _ = write_text(&ctx.root.join(format!("reject-public-race-{race}")), &output);
    if captured.status == 0 {
      return Err(format!("Expected the post-extraction verifier to reject the {race} archive race").into());
    }
    if !output.contains("public archive verification failed") {
      return Err(format!("{race} race output wrong:\n{output}").into());
    }
    if output.contains("MCP launcher:") {
      return Err(format!("The {race} archive race reached launcher output before verification").into());
    }
    if line_count(&ctx.mirror_log)? != 0 || line_count(&ctx.config_log)? != 0 {
      return Err(format!("{race} race reached basic-memory registration").into());
    }
  }

  // A public-only archive must not omit gitlinks Git archives skip.
  let submodule = vault.join("public/submodule");
  create_dir_all(&submodule)?;
  git_in(&submodule, &["init", "-q"], "submodule init")?;
  write_entry(&submodule.join("fixture.md"), "APP_SUBMODULE_CANARY")?;
  git_in(&submodule, &["add", "fixture.md"], "submodule add")?;
  git_in(
    &submodule,
    &[
      "-c",
      "user.name=Mirror Test",
      "-c",
      "user.email=mirror@example.invalid",
      "commit",
      "-qm",
      "Add synthetic submodule content",
    ],
    "submodule commit",
  )?;
  let submodule_commit = git_in(&submodule, &["rev-parse", "HEAD"], "submodule HEAD")?
    .stdout
    .trim()
    .to_owned();
  git_in(
    &ctx.fixture,
    &[
      "update-index",
      "--add",
      "--cacheinfo",
      "160000",
      &submodule_commit,
      &format!("{}/public/submodule", ctx.vault_git_path_plain()),
    ],
    "gitlink cacheinfo",
  )?;
  git_in(
    &ctx.fixture,
    &[
      "-c",
      "user.name=Mirror Test",
      "-c",
      "user.email=mirror@example.invalid",
      "commit",
      "-qm",
      "Add synthetic public gitlink",
    ],
    "gitlink commit",
  )?;
  let out = ctx.root.join("output-reject-public-gitlink");
  create_dir_all(&out)?;
  let captured = ctx.script_run(
    &["--public-only", &s(&out)],
    &[
      ("FAKE_EXPECT_PUBLIC_ONLY", "true"),
      ("FAKE_GIT_RACE", ""),
      ("APP_VAULT_ROOT", vault_value.as_str()),
    ],
    &["APP_CONFIG", "FAKE_TAMPER_PARENT"],
  )?;
  let output = combined(&captured);
  if captured.status == 0 {
    return Err("Expected public-only mode to reject a committed gitlink".into());
  }
  if !output.contains("tracked gitlinks exist in the committed public/ tree") {
    return Err(format!("gitlink rejection output wrong:\n{output}").into());
  }
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
