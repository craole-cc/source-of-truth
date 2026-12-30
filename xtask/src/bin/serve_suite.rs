//! Port of `tests/serve.sh`: exercises the unified app's service
//! lifecycle in isolation — headless private startup, browser
//! bootstrap/reuse, notes-service ownership and port increment,
//! restart/stop cleanup, stale registries, interrupted slow
//! startup, and browser-driven vault setup. Drives the real `cli`
//! and `serve-static` binaries with fake notes/browser/mirror
//! shims; the poll/spawn/signal harness is Rust.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Captured,
    Result,
    assert_contains,
    create_dir_all,
    find_files,
    finish,
    kv_first,
    line_count,
    log_text,
    read_lines,
    repo_root,
    run,
    run_checked,
    run_checked_in_dir,
    run_in_dir,
    spawn_logged,
    temp_root,
    write_text,
  },
  std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{
      Path,
      PathBuf,
    },
    process::{
      Child,
      ExitCode,
    },
    thread,
    time::Duration,
  },
};

const NOTES_PYTHON: &str = r#"#!/bin/sh
printf '%s\n' "${NOTES_DIR}" >>"${APP_TEST_NOTES_MARKER}"
if [ -n "${APP_TEST_FAIL_NOTES:-}" ]; then
  printf '%s\n' attempt >>"${APP_TEST_FAIL_NOTES}"
  attempts=$(wc -l <"${APP_TEST_FAIL_NOTES}")
  [ "${attempts}" -ge 3 ] || exit 1
fi
while [ "$#" -gt 0 ]; do
  if [ "$1" = --port ]; then shift; port=$1; break; fi
  shift
done
if [ "${APP_TEST_DELAY:-}" = 1 ]; then
  exec "${SERVE_STATIC}" --root . --port "${port}" --delay 30
fi
exec "${SERVE_STATIC}" --root . --port "${port}"
"#;

const XDG_OPEN: &str = r#"#!/bin/sh
set -eu
target=$1
if [ -f "${target}" ]; then
  launch_url=$(sed -n "s|.*url=\(http[s]*://[^'\"]*\).*|\1|p" "${target}" | head -n 1)
  [ -n "${launch_url}" ] || {
    printf '%s\n' 'browser launch page did not contain a URL' >&2
    exit 1
  }
else
  launch_url=${target}
fi
printf '%s\n' "${launch_url}" >>"${APP_TEST_BROWSER_LOG}"
curl -fsS -c "${APP_TEST_COOKIE_JAR}" "${launch_url}" >/dev/null
base_url=${launch_url%%/_open/*}
curl -fsS -b "${APP_TEST_COOKIE_JAR}" "${base_url}/" >/dev/null
"#;

const MIRROR_HELPER: &str = r#"#!/bin/sh
if [ "${1-}" != '--vault-root' ] || [ "${2-}" != "${APP_VAULT_ROOT}" ]; then
  printf '%s\n' 'app did not pass the resolved vault root explicitly to the mirror helper' >&2
  exit 2
fi
if [ "${APP_TEST_EXPECT_EXPLICIT_ROOT:-0}" = 1 ]; then
  if [ -z "${APP_CONFIG:-}" ] || [ -f "${APP_CONFIG}" ]; then
    printf '%s\n' 'test did not pass an unrelated missing config to the mirror helper' >&2
    exit 2
  fi
fi
printf '%s\n' "${APP_VAULT_ROOT}" >>"${APP_TEST_MIRROR_MARKER}"
exit 1
"#;

const TOOLCHAIN_STUB: &str =
  "#!/bin/sh\nPRJ_ROOT=\"${APP_TEST_SOURCE_ROOT}\" exec \"${APP_TEST_SOURCE_ROOT}/build/toolchain.sh\" \"$@\"\n";

const LEGACY: &str = "#!/bin/sh\nPRJ_SCRIPTS=\"$PRJ_ROOT/build\"\nexport PRJ_SCRIPTS\n. \"$PRJ_SCRIPTS/serve.sh\"\nserve_run web \"$PORT\" \"http://127.0.0.1:$PORT/\" -- \"${SERVE_STATIC}\" --root . --port \"$PORT\"\n";

/// Verbatim copy of the retired shell `build/serve.sh`, embedded so the
/// legacy-instance case keeps exercising cross-protocol registry
/// compatibility after the shell original was replaced by the `serve` bin.
const LEGACY_SERVE_SH: &str = r#"#!/bin/sh
# Shared foreground server lifecycle helpers.
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT:?}/build}}"
export PRJ_SCRIPTS

# The long-lived group leader remains identifiable if the launcher is killed.
if [ "${1:-}" = --serve-group ]; then
  shift
  "$@" &
  wait "$!"
  exit $?
fi

port_busy() {
  if command -v ss >/dev/null 2>&1; then
    if _port_listeners=$(ss -ltnH "sport = :$1" 2>/dev/null); then
      [ -n "${_port_listeners}" ]
      return $?
    fi
  fi
  if command -v nc >/dev/null 2>&1; then
    nc -z 127.0.0.1 "$1" >/dev/null 2>&1
  elif [ -n "${PRJ_ROOT:-}" ] && command -v cargo >/dev/null 2>&1; then
    cargo run --quiet --manifest-path "${PRJ_ROOT}/Cargo.toml" -p xtask --bin port-check -- "$1" 2>/dev/null
  else
    if [ "${_port_warning:-0}" != 1 ]; then
      printf '%s\n' 'warning: ss, nc, and the cargo port-check fallback are unavailable; assuming ports are free' >&2
      _port_warning=1
    fi
    return 1
  fi
}

port_holder() {
  _holder=''
  if command -v ss >/dev/null 2>&1; then
    _holder=$(ss -ltnpH "sport = :$1" 2>/dev/null | awk 'match($0, /users:\(\(.*/) {print substr($0, RSTART); exit}')
  fi
  printf '%s\n' "${_holder:-unknown process}"
}

serve_registry() {
  printf '%s/run/%s.env\n' "${PRJ_CACHE:-${PRJ_ROOT:?}/.cache}" "$1"
}

# Read command lines without interpreting registry contents as shell code.
serve_command() {
  if [ -r "/proc/$1/cmdline" ]; then
    tr '\000' ' ' <"/proc/$1/cmdline" | awk '{sub(/ +$/, ""); print}'
  else
    ps -o args= -p "$1" 2>/dev/null | awk '{sub(/^ +/, ""); sub(/ +$/, ""); print}'
  fi
}

# The start time distinguishes recycled PIDs, even when the command is identical.
serve_identity() {
  if [ -r "/proc/$1/stat" ]; then
    awk '{sub(/^.*\) /, ""); print $20}' "/proc/$1/stat"
  else
    ps -o lstart= -p "$1" 2>/dev/null | awk '{sub(/^ +/, ""); print}'
  fi
}

serve_read() {
  _serve_file=$(serve_registry "$1")
  [ -f "${_serve_file}" ] || return 1
  SERVE_PID=$(awk -F= '$1 == "PID" {print substr($0, 5); exit}' "${_serve_file}")
  SERVE_PORT=$(awk -F= '$1 == "PORT" {print substr($0, 6); exit}' "${_serve_file}")
  SERVE_URL=$(awk -F= '$1 == "URL" {print substr($0, 5); exit}' "${_serve_file}")
  SERVE_COMMAND=$(awk -F= '$1 == "COMMAND" {print substr($0, 9); exit}' "${_serve_file}")
  SERVE_IDENTITY=$(awk -F= '$1 == "IDENTITY" {print substr($0, 10); exit}' "${_serve_file}")
  SERVE_GROUP=$(awk -F= '$1 == "PGID" {print substr($0, 6); exit}' "${_serve_file}")
  SERVE_GROUP_COMMAND=$(awk -F= '$1 == "GROUP_COMMAND" {print substr($0, 15); exit}' "${_serve_file}")
  SERVE_GROUP_IDENTITY=$(awk -F= '$1 == "GROUP_IDENTITY" {print substr($0, 16); exit}' "${_serve_file}")
  case ${SERVE_PID} in '' | *[!0-9]*) return 1 ;; *) ;; esac
  case ${SERVE_PORT} in '' | *[!0-9]*) return 1 ;; *) ;; esac
  case ${SERVE_GROUP} in '' | *[!0-9]*) return 1 ;; *) ;; esac
  [ "${SERVE_PID}" -gt 1 ] 2>/dev/null && [ "${SERVE_GROUP}" -gt 1 ] 2>/dev/null &&
    [ "${SERVE_PORT}" -gt 0 ] 2>/dev/null && [ "${SERVE_PORT}" -le 65535 ] 2>/dev/null &&
    [ -n "${SERVE_URL}" ] && [ -n "${SERVE_COMMAND}" ] && [ -n "${SERVE_IDENTITY}" ] &&
    [ -n "${SERVE_GROUP_COMMAND}" ] && [ -n "${SERVE_GROUP_IDENTITY}" ]
}

serve_alive() {
  kill -0 "$1" 2>/dev/null || return 1
  if [ -r "/proc/$1/stat" ]; then
    _serve_state=$(awk '{sub(/^.*\) /, ""); print $1}' "/proc/$1/stat")
  else
    _serve_state=$(ps -o stat= -p "$1" 2>/dev/null | awk '{print $1}')
  fi
  case ${_serve_state} in '' | Z*) return 1 ;; *) ;; esac
  return 0
}

serve_matches() {
  serve_alive "$1" || return 1
  _serve_current_command=$(serve_command "$1") || return 1
  [ "${_serve_current_command}" = "$2" ] || return 1
  _serve_current_identity=$(serve_identity "$1") || return 1
  [ "${_serve_current_identity}" = "$3" ]
}

serve_group_matches() {
  serve_matches "${SERVE_GROUP}" "${SERVE_GROUP_COMMAND}" "${SERVE_GROUP_IDENTITY}" || return 1
  _serve_current_group=$(ps -o pgid= -p "${SERVE_GROUP}" 2>/dev/null | tr -d ' ') || return 1
  [ "${_serve_current_group}" = "${SERVE_GROUP}" ]
}

serve_running() {
  _serve_file=$(serve_registry "$1")
  [ -f "${_serve_file}" ] || return 1
  if serve_read "$1" && serve_group_matches && port_busy "${SERVE_PORT}"; then
    if serve_matches "${SERVE_PID}" "${SERVE_COMMAND}" "${SERVE_IDENTITY}"; then
      return 0
    fi
    # A dead launcher can leave its server alive; preserve the registry for stop.
    if ! serve_alive "${SERVE_PID}"; then
      SERVE_PID=${SERVE_GROUP}
      return 0
    fi
  fi
  rm -f "${_serve_file}"
  return 1
}

serve_pick_port() {
  _pick_original=$1
  _pick_explicit=$2
  case ${_pick_original} in '' | *[!0-9]*)
    printf '%s\n' 'PORT must be an integer from 1 through 65535' >&2
    return 1
    ;;
  *) ;;
  esac
  _pick_port=$(printf '%d' "${_pick_original}" 2>/dev/null) || {
    printf '%s\n' 'PORT must be an integer from 1 through 65535' >&2
    return 1
  }
  [ "${_pick_port}" -ge 1 ] && [ "${_pick_port}" -le 65535 ] || {
    printf '%s\n' 'PORT must be an integer from 1 through 65535' >&2
    return 1
  }
  _pick_start=${_pick_port}
  if [ -n "${_pick_explicit}" ]; then
    if port_busy "${_pick_port}"; then
      _pick_holder=$(port_holder "${_pick_port}") || return 1
      printf 'port %s busy (%s); unset PORT or choose another port\n' "${_pick_port}" "${_pick_holder}" >&2
      return 1
    fi
  else
    _pick_limit=$((_pick_start + 20))
    [ "${_pick_limit}" -le 65535 ] || _pick_limit=65535
    while port_busy "${_pick_port}"; do
      if [ "${_pick_port}" -ge "${_pick_limit}" ]; then
        printf 'no free port between %s and %s\n' "${_pick_start}" "${_pick_limit}" >&2
        return 1
      fi
      _pick_holder=$(port_holder "${_pick_port}")
      _pick_next=$((_pick_port + 1))
      printf 'port %s busy (%s), using %s\n' "${_pick_port}" "${_pick_holder}" "${_pick_next}" >&2
      _pick_port=${_pick_next}
    done
  fi
  printf '%s\n' "${_pick_port}"
}

serve_cleanup() {
  if serve_read "${_run_name}" && [ "${SERVE_PID}" = "$$" ]; then
    rm -f "${_run_file}"
  fi
  if command -v serve_cleanup_hook >/dev/null 2>&1; then
    serve_cleanup_hook
  fi
}

serve_signal() {
  trap '' INT TERM
  if [ -n "${_run_child:-}" ]; then
    kill -TERM "-${_run_child}" 2>/dev/null || :
    wait "${_run_child}" 2>/dev/null || :
  fi
  exit "$1"
}

serve_run() {
  _run_name=$1
  _run_port=$2
  _run_url=$3
  shift 3
  [ "${1:-}" = -- ] || return 1
  shift
  if ! command -v setsid >/dev/null 2>&1; then
    printf '%s\n' 'serve: setsid is required to manage server processes' >&2
    return 1
  fi
  _run_file=$(serve_registry "${_run_name}")
  mkdir -p "${_run_file%/*}" || return 1
  umask 077
  _run_command=$(serve_command "$$")
  _run_identity=$(serve_identity "$$")
  [ -n "${_run_command}" ] && [ -n "${_run_identity}" ] || {
    printf '%s\n' 'serve: cannot identify launcher process' >&2
    return 1
  }
  setsid sh "${PRJ_SCRIPTS}/serve.sh" --serve-group "$@" &
  _run_child=$!
  _run_tries=0
  while :; do
    _run_group=$(ps -o pgid= -p "${_run_child}" 2>/dev/null | tr -d ' ')
    _run_group_command=$(serve_command "${_run_child}")
    _run_group_identity=$(serve_identity "${_run_child}")
    case ${_run_group_command} in
    *"${PRJ_SCRIPTS}/serve.sh --serve-group "*) _run_group_ready=1 ;;
    *) _run_group_ready=0 ;;
    esac
    if [ "${_run_group}" = "${_run_child}" ] && [ "${_run_group_ready}" = 1 ] && [ -n "${_run_group_identity}" ]; then break; fi
    if ! kill -0 "${_run_child}" 2>/dev/null || [ "${_run_tries}" -ge 50 ]; then
      printf '%s\n' 'serve: cannot establish server process group' >&2
      kill "${_run_child}" 2>/dev/null || :
      wait "${_run_child}" 2>/dev/null || :
      return 1
    fi
    _run_tries=$((_run_tries + 1))
    sleep 0.1
  done
  _run_tmp="${_run_file}.$$.tmp"
  _run_started=$(date -u '+%Y-%m-%dT%H:%M:%SZ') || return 1
  if { printf 'PID=%s\nPORT=%s\nURL=%s\nSTARTED=%s\nCOMMAND=%s\nIDENTITY=%s\nPGID=%s\nGROUP_COMMAND=%s\nGROUP_IDENTITY=%s\n' \
    "$$" "${_run_port}" "${_run_url}" "${_run_started}" \
    "${_run_command}" "${_run_identity}" "${_run_child}" "${_run_group_command}" "${_run_group_identity}" >"${_run_tmp}" &&
    mv "${_run_tmp}" "${_run_file}"; }; then
    :
  else
    rm -f "${_run_tmp}"
    kill -TERM "-${_run_child}" 2>/dev/null || :
    wait "${_run_child}" 2>/dev/null || :
    return 1
  fi
  trap 'serve_cleanup' EXIT
  trap 'serve_signal 130' INT
  trap 'serve_signal 143' TERM
  printf '\nServing at %s\n\n' "${_run_url}"
  _run_status=0
  wait "${_run_child}" || _run_status=$?
  return "${_run_status}"
}

serve_stop() {
  _stop_file=$(serve_registry "$1")
  if ! serve_read "$1"; then
    rm -f "${_stop_file}"
    printf '%s is not running\n' "$1"
    return 0
  fi
  _stop_pid=${SERVE_PID}
  _stop_group=${SERVE_GROUP}
  if serve_alive "${_stop_pid}" && ! serve_matches "${_stop_pid}" "${SERVE_COMMAND}" "${SERVE_IDENTITY}"; then
    rm -f "${_stop_file}"
    printf '%s registry is stale; no process signalled\n' "$1"
    return 0
  fi
  if ! serve_group_matches; then
    rm -f "${_stop_file}"
    printf '%s registry is stale; no process signalled\n' "$1"
    return 0
  fi
  # Both the group leader and, when present, the launcher were verified.
  kill -TERM "-${_stop_group}" 2>/dev/null || :
  if serve_matches "${_stop_pid}" "${SERVE_COMMAND}" "${SERVE_IDENTITY}"; then
    kill -TERM "${_stop_pid}" 2>/dev/null || :
  fi
  _stop_tries=0
  while serve_group_matches && [ "${_stop_tries}" -lt 5 ]; do
    sleep 1
    _stop_tries=$((_stop_tries + 1))
  done
  if serve_group_matches; then
    kill -KILL "-${_stop_group}" 2>/dev/null || :
  fi
  rm -f "${_stop_file}"
  printf 'stopped %s (pid %s)\n' "$1" "${_stop_pid}"
}
"#;

const BASE_UNSET: [&str; 2] = ["APP_VAULT_ROOT", "APP_NOTES_URL"];

fn s(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn make_executable(path: &Path) -> Result<()> {
  fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
  Ok(())
}

fn combined(captured: &Captured) -> String {
  format!("{}{}", captured.stdout, captured.stderr)
}

fn curl_checked(args: &[&str], label: &str) -> Result<Captured> {
  let mut command = vec!["curl".to_owned()];
  command.extend(args.iter().map(|arg| (*arg).to_owned()));
  run_checked(&command, &[], &[], label)
}

fn curl_code(args: &[&str]) -> Result<String> {
  let mut command = vec![
    "curl".to_owned(),
    "-s".to_owned(),
    "-o".to_owned(),
    "/dev/null".to_owned(),
    "-w".to_owned(),
    "%{http_code}".to_owned(),
  ];
  command.extend(args.iter().map(|arg| (*arg).to_owned()));
  let captured = run_checked(&command, &[], &[], "curl status")?;
  Ok(captured.stdout.trim().to_owned())
}

fn curl_ok_url(url: &str) -> bool {
  run(&["curl".to_owned(), "-fsS".to_owned(), url.to_owned()], &[], &[]).is_ok_and(|captured| captured.status == 0)
}

fn alive(child: &mut Child) -> bool {
  child.try_wait().is_ok_and(|status| status.is_none())
}

fn kill_signal(pid: &str, signal: &str) -> Result<Captured> {
  run(&["kill".to_owned(), format!("-{signal}"), pid.to_owned()], &[], &[])
}

fn wait_url(url: &str, app_log: &Path) -> Result<()> {
  for _ in 0..=150 {
    if curl_ok_url(url) {
      return Ok(());
    }
    thread::sleep(Duration::from_millis(100));
  }
  Err(format!("timed out waiting for {url}; app log:\n{}", log_text(app_log)).into())
}

fn wait_until<F: FnMut() -> Result<()>>(mut predicate: F, what: &str, log: &Path) -> Result<()> {
  // The shell loops are `until <cond>; do …; sleep 0.1; done` with a
  // bound: a not-ready predicate is the loop body, not a failure.
  for _ in 0..150 {
    if predicate().is_ok() {
      return Ok(());
    }
    thread::sleep(Duration::from_millis(100));
  }
  Err(format!("timed out waiting for {what}; log:\n{}", log_text(log)).into())
}

fn first_line(path: &Path) -> Result<String> {
  let lines = read_lines(path)?;
  Ok(lines.first().cloned().unwrap_or_default())
}

fn last_line(path: &Path) -> Result<String> {
  let lines = read_lines(path)?;
  Ok(lines.last().cloned().unwrap_or_default())
}

fn kv_in_file(path: &Path, key: &str) -> String {
  fs::read_to_string(path)
    .ok()
    .and_then(|text| kv_first(&text, key))
    .unwrap_or_default()
}

fn find_session_file(runtime_dir: &Path) -> Option<PathBuf> {
  find_files(runtime_dir, "session.env").ok().and_then(|mut files| {
    files.sort();
    files.into_iter().next()
  })
}

struct Ctx {
  source_root: PathBuf,
  base: PathBuf,
  test_root: PathBuf,
  app: PathBuf,
  app_log: PathBuf,
  cache: PathBuf,
  runtime_dir: PathBuf,
  vault_state_dir: PathBuf,
  browser_log: PathBuf,
  cookie_jar: PathBuf,
  mirror_marker: PathBuf,
  notes_marker: PathBuf,
  web_port: String,
  base_envs: Vec<(String, String)>,
  occupier: Option<Child>,
  unrelated: Option<Child>,
}

impl Ctx {
  fn envs(&self, extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut envs = self.base_envs.clone();
    envs.extend(extra.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())));
    envs
  }

  fn refs(pairs: &[(String, String)]) -> Vec<(&str, &str)> {
    pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
  }

  fn app_run(&self, args: &[&str], extra: &[(&str, &str)], unset: &[&str]) -> Result<Captured> {
    let pairs = self.envs(extra);
    let refs = Self::refs(&pairs);
    let mut command = vec![s(&self.app)];
    command.extend(args.iter().map(|arg| (*arg).to_owned()));
    run_in_dir(&command, &self.source_root, &refs, unset)
  }

  fn app_checked(&self, args: &[&str], extra: &[(&str, &str)], unset: &[&str], label: &str) -> Result<Captured> {
    let pairs = self.envs(extra);
    let refs = Self::refs(&pairs);
    let mut command = vec![s(&self.app)];
    command.extend(args.iter().map(|arg| (*arg).to_owned()));
    run_checked_in_dir(&command, &self.source_root, &refs, unset, label)
  }

  fn spawn_app(&self, args: &[&str], extra: &[(&str, &str)], unset: &[&str], log_name: &str) -> Result<Child> {
    let pairs = self.envs(extra);
    let refs = Self::refs(&pairs);
    let mut command = vec![s(&self.app)];
    command.extend(args.iter().map(|arg| (*arg).to_owned()));
    spawn_logged(
      &command,
      Some(&self.source_root),
      &refs,
      unset,
      &self.base.join(log_name),
    )
  }

  fn cleanup(&mut self) {
    let _ = self.app_run(&["--stop"], &[], &BASE_UNSET);
    let notediscovery_env = self.cache.join("run/notediscovery.env");
    if notediscovery_env.exists() {
      let scripts = self.test_root.join("build");
      let scripts_value = s(&scripts);
      let pairs = self.envs(&[("PRJ_SCRIPTS", scripts_value.as_str())]);
      let refs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
      let _ = run(
        &[
          "sh".to_owned(),
          s(&scripts.join("notediscovery.sh")),
          "--stop".to_owned(),
        ],
        &refs,
        &BASE_UNSET,
      );
    }
    if let Some(occupier) = self.occupier.as_mut() {
      let _ = kill_signal(&occupier.id().to_string(), "TERM");
      let _ = occupier.wait();
    }
    if let Some(unrelated) = self.unrelated.as_mut() {
      let _ = kill_signal(&unrelated.id().to_string(), "TERM");
      let _ = unrelated.wait();
    }
  }
}

fn run_all() -> Result<()> {
  let root = repo_root();
  let base = temp_root("serve-suite-")?;
  let outcome = run_scenario(&root, &base);
  let _ = fs::remove_dir_all(&base);
  outcome
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the retired shell original
fn run_scenario(source_root: &Path, base: &Path) -> Result<()> {
  let test_root = base.join("project with spaces");
  create_dir_all(&test_root.join("notes/public"))?;
  create_dir_all(&test_root.join("custom-vault/public"))?;
  create_dir_all(&test_root.join("build"))?;
  create_dir_all(&base.join("source/backend"))?;
  create_dir_all(&base.join("source/frontend"))?;
  create_dir_all(&base.join("source/themes"))?;
  create_dir_all(&base.join("source/locales"))?;
  create_dir_all(&base.join("bin"))?;
  fs::copy(
    source_root.join("build/notediscovery.sh"),
    test_root.join("build/notediscovery.sh"),
  )?;
  let toolchain_stub = test_root.join("build/toolchain.sh");
  write_text(&toolchain_stub, TOOLCHAIN_STUB)?;
  make_executable(&toolchain_stub)?;

  git_checked_in_dir_testroot(&test_root)?;
  create_dir_all(&base.join("runtime"))?;

  run_checked(
    &[
      "cargo".to_owned(),
      "build".to_owned(),
      "--locked".to_owned(),
      "-p".to_owned(),
      "cli".to_owned(),
    ],
    &[],
    &[],
    "cli build",
  )?;
  run_checked(
    &[
      "cargo".to_owned(),
      "build".to_owned(),
      "--locked".to_owned(),
      "-p".to_owned(),
      "xtask".to_owned(),
      "--bin".to_owned(),
      "serve-static".to_owned(),
    ],
    &[],
    &[],
    "serve-static build",
  )?;
  let target_dir = std::env::var("CARGO_TARGET_DIR")
    .ok()
    .filter(|value| !value.is_empty())
    .map_or_else(|| source_root.join("target"), PathBuf::from);
  run_checked(
    &[
      "cargo".to_owned(),
      "build".to_owned(),
      "--locked".to_owned(),
      "-p".to_owned(),
      "xtask".to_owned(),
      "--bin".to_owned(),
      "serve".to_owned(),
    ],
    &[],
    &[],
    "serve build",
  )?;
  let app = target_dir.join("debug/cli");
  let serve_static = target_dir.join("debug/serve-static");
  let serve_bin = target_dir.join("debug/serve");

  let bin = base.join("bin");
  for (name, content) in [("notes-python", NOTES_PYTHON), ("xdg-open", XDG_OPEN)] {
    let shim = bin.join(name);
    write_text(&shim, content)?;
    make_executable(&shim)?;
  }
  let mirror_helper = base.join("mirror-helper.sh");
  write_text(&mirror_helper, MIRROR_HELPER)?;
  make_executable(&mirror_helper)?;

  let web_port = {
    let captured = run_checked(
      &[s(&serve_static), "--pick-port".to_owned()],
      &[],
      &[],
      "serve-static --pick-port",
    )?;
    captured.stdout.trim().to_owned()
  };

  let cache = base.join("cache");
  let runtime_dir = base.join("runtime");
  let vault_state_dir = base.join("vault-state");
  let browser_log = base.join("browser.log");
  let cookie_jar = base.join("browser-cookies");
  let mirror_marker = base.join("mirror-started");
  let notes_marker = base.join("notes-paths");
  let original_path = std::env::var("PATH").unwrap_or_default();
  let base_envs: Vec<(String, String)> = vec![
    ("APP_TEST_SOURCE_ROOT".to_owned(), s(source_root)),
    ("SERVE_STATIC".to_owned(), s(&serve_static)),
    ("SERVE_BIN".to_owned(), s(&serve_bin)),
    ("PRJ_ROOT".to_owned(), s(&test_root)),
    ("PRJ_CACHE".to_owned(), s(&cache)),
    ("APP_STATE_DIR".to_owned(), s(&base.join("state"))),
    ("APP_CONFIG_HOME".to_owned(), s(&base.join("config-home"))),
    ("NOTEDISCOVERY_SRC".to_owned(), s(&base.join("source"))),
    ("NOTEDISCOVERY_PYTHON".to_owned(), s(&bin.join("notes-python"))),
    ("PORT".to_owned(), web_port.clone()),
    ("XDG_RUNTIME_DIR".to_owned(), s(&runtime_dir)),
    ("APP_VAULT_STATE_DIR".to_owned(), s(&vault_state_dir)),
    ("APP_AGENT_MIRROR_SCRIPT".to_owned(), s(&mirror_helper)),
    ("APP_TEST_MIRROR_MARKER".to_owned(), s(&mirror_marker)),
    ("APP_TEST_BROWSER_LOG".to_owned(), s(&browser_log)),
    ("APP_TEST_COOKIE_JAR".to_owned(), s(&cookie_jar)),
    ("APP_TEST_NOTES_MARKER".to_owned(), s(&notes_marker)),
    ("PATH".to_owned(), format!("{}:{original_path}", s(&bin))),
  ];

  let config_file = base.join("vault.toml");
  write_text(
    &config_file,
    &format!(
      "default = 'test'\n[vaults.test]\npath = '{}'\n",
      s(&test_root.join("custom-vault"))
    ),
  )?;

  let mut ctx = Ctx {
    source_root: source_root.to_path_buf(),
    base: base.to_path_buf(),
    test_root,
    app,
    app_log: base.join("app.log"),
    cache,
    runtime_dir,
    vault_state_dir,
    browser_log,
    cookie_jar,
    mirror_marker,
    notes_marker,
    web_port,
    base_envs,
    occupier: None,
    unrelated: None,
  };

  let outcome = serve_scenario(&mut ctx, &serve_static, &config_file);
  ctx.cleanup();
  outcome
}

fn git_checked_in_dir_testroot(test_root: &Path) -> Result<()> {
  run_checked_in_dir(
    &[
      "git".to_owned(),
      "-C".to_owned(),
      s(test_root),
      "init".to_owned(),
      "-q".to_owned(),
    ],
    test_root,
    &[],
    &[],
    "fixture git init",
  )?;
  run_checked_in_dir(
    &[
      "git".to_owned(),
      "-C".to_owned(),
      s(test_root),
      "-c".to_owned(),
      "user.name=t".to_owned(),
      "-c".to_owned(),
      "user.email=t@t".to_owned(),
      "commit".to_owned(),
      "-q".to_owned(),
      "--allow-empty".to_owned(),
      "-m".to_owned(),
      "init".to_owned(),
    ],
    test_root,
    &[],
    &[],
    "fixture git commit",
  )?;
  Ok(())
}

#[allow(clippy::too_many_lines)] // scenario driver; length tracks the scenario, not logic
fn serve_scenario(ctx: &mut Ctx, serve_static: &Path, config_file: &Path) -> Result<()> {
  let base = ctx.base.clone();
  let test_root = ctx.test_root.clone();
  let config_value = s(config_file);
  let web_url = format!("http://127.0.0.1:{}/", ctx.web_port);
  let notediscovery_env = ctx.cache.join("run/notediscovery.env");

  // --- Headless launch starts private services and bootstraps. ---
  let headless_log = base.join("headless.log");
  let missing_inherited = base.join("missing-inherited.toml");
  let missing_inherited_value = s(&missing_inherited);
  let mut headless = {
    let extra = [
      ("APP_TEST_EXPECT_EXPLICIT_ROOT", "1"),
      ("APP_CONFIG", missing_inherited_value.as_str()),
    ];
    ctx.spawn_app(
      &["--config", &config_value, "--open", "--headless"],
      &extra,
      &BASE_UNSET,
      "headless.log",
    )?
  };
  wait_until(
    || -> Result<()> {
      if find_session_file(&ctx.runtime_dir).is_some()
        && ctx.mirror_marker.exists()
        && ctx.vault_state_dir.join("mcp-client").exists()
      {
        return Ok(());
      }
      Err("not ready".into())
    },
    "headless startup",
    &headless_log,
  )
  .map_err(|_| format!("headless startup timed out; log:\n{}", log_text(&headless_log)))?;
  let selected_vault = first_line(&ctx.mirror_marker)?;
  if selected_vault != s(&test_root.join("custom-vault")) {
    return Err(format!("headless launch selected vault {selected_vault:?}").into());
  }
  let selected_notes = first_line(&ctx.notes_marker)?;
  if selected_notes != s(&test_root.join("custom-vault")) {
    return Err(format!("headless launch selected notes {selected_notes:?}").into());
  }
  let existing_config_log = base.join("existing-config.log");
  let reused = ctx.app_run(&["--open", "--config", &config_value], &[], &BASE_UNSET)?;
  if reused.status == 0 {
    return Err("explicit config unexpectedly reused a running app".into());
  }
  let _ = fs::write(&existing_config_log, combined(&reused));
  assert_contains(
    &log_text(&existing_config_log),
    "already running",
    "existing-config output",
  )?;
  let missing_config = base.join("missing.toml");
  let missing_run = ctx.app_run(&["--config", &s(&missing_config), "--open"], &[], &BASE_UNSET)?;
  if missing_run.status == 0 {
    return Err("missing explicit config unexpectedly succeeded".into());
  }
  assert_contains(
    &combined(&missing_run),
    "could not read the vault config",
    "missing-config output",
  )?;
  let session_file = find_session_file(&ctx.runtime_dir).ok_or("headless launch did not produce a session.env")?;
  let session_dir = session_file
    .parent()
    .ok_or("session.env has no parent directory")?
    .to_path_buf();
  let private_address = kv_in_file(&session_file, "ADDRESS");
  let private_url = format!("http://{private_address}/");
  if session_dir.join("browser-opened").exists() {
    return Err("headless launch incorrectly marked the browser as opened".into());
  }
  if ctx.browser_log.exists() {
    return Err("headless launch unexpectedly opened a browser".into());
  }
  let unauthenticated = curl_code(&[&private_url])?;
  if unauthenticated != "404" {
    return Err(format!("unauthenticated private app response was {unauthenticated}").into());
  }
  let private_token = kv_in_file(&session_file, "SESSION");
  let invalid_bootstrap = curl_code(&[
    "-d",
    "",
    "-H",
    "Authorization: Bearer invalid",
    &format!("{private_url}_open/issue"),
  ])?;
  if invalid_bootstrap != "404" {
    return Err(format!("invalid bootstrap authorization returned {invalid_bootstrap}").into());
  }
  let auth_header = format!("Authorization: Bearer {private_token}");
  let wrong_host = curl_code(&[
    "-d",
    "",
    "-H",
    "Host: 127.0.0.1",
    "-H",
    &auth_header,
    &format!("{private_url}_open/issue"),
  ])?;
  if wrong_host != "404" {
    return Err(format!("wrong-host bootstrap request returned {wrong_host}").into());
  }
  let valid_bootstrap = curl_checked(
    &["-d", "", "-H", &auth_header, &format!("{private_url}_open/issue")],
    "valid bootstrap",
  )?;
  let bootstrap_text = valid_bootstrap.stdout.trim().to_owned();
  if !bootstrap_text.starts_with(&format!("{private_url}_open/")) {
    return Err(format!("private app returned an invalid authorized bootstrap: {bootstrap_text}").into());
  }

  // --- First normal open redeems a fresh one-use bootstrap. ---
  let first_open_log = base.join("first-open.log");
  let first_open = ctx.app_run(&["--open"], &[], &BASE_UNSET);
  match first_open {
    Ok(captured) if captured.status == 0 => {}
    Ok(captured) => {
      return Err(
        format!(
          "first open failed with status {}:\n{}\n{}",
          captured.status, captured.stdout, captured.stderr
        )
        .into(),
      );
    }
    Err(error) => return Err(error),
  }
  wait_until(
    || -> Result<()> {
      if ctx.cookie_jar.exists() && session_dir.join("browser-opened").exists() {
        return Ok(());
      }
      Err("not ready".into())
    },
    "first browser open",
    &first_open_log,
  )
  .map_err(|_| format!("first browser open timed out; log:\n{}", log_text(&first_open_log)))?;
  let first_open_url = first_line(&ctx.browser_log)?;
  if !first_open_url.starts_with(&format!("{private_url}_open/")) {
    return Err(format!("first browser open did not use a bootstrap URL: {first_open_url}").into());
  }
  let private_home = curl_checked(&["-b", &s(&ctx.cookie_jar), &private_url], "private home")?;
  assert_contains(&private_home.stdout, "Vault Search", "private home")?;
  let private_vault = curl_checked(
    &["-b", &s(&ctx.cookie_jar), &format!("{private_url}vault")],
    "private vault",
  )?;
  assert_contains(&private_vault.stdout, "Vault search needs attention", "private vault")?;
  println!("headless app starts private services and bootstraps its first browser: passed");

  // --- Repeated open reuses; explicit --browser gets a fresh token. ---
  ctx.app_checked(&["--open"], &[], &BASE_UNSET, "repeated default open")?;
  if !alive(&mut headless) {
    return Err("headless app exited during repeated open".into());
  }
  let opener_count = line_count(&ctx.browser_log)?;
  if opener_count != 1 {
    return Err("repeated default open created another browser tab".into());
  }
  fs::remove_file(&ctx.cookie_jar)?;
  ctx.app_checked(&["--open", "--browser"], &[], &BASE_UNSET, "explicit browser open")?;
  if !alive(&mut headless) {
    return Err("headless app exited during explicit browser open".into());
  }
  let opened_url = last_line(&ctx.browser_log)?;
  if !opened_url.starts_with(&format!("{private_url}_open/")) {
    return Err(format!("browser opened an invalid bootstrap URL: {opened_url}").into());
  }
  if opened_url == first_open_url {
    return Err("explicit browser open reused the consumed bootstrap token".into());
  }
  let reopened_home = curl_checked(&["-b", &s(&ctx.cookie_jar), &private_url], "reopened home")?;
  assert_contains(&reopened_home.stdout, "Vault Search", "reopened home")?;
  let session_address_after = kv_in_file(&session_file, "ADDRESS");
  if session_address_after != private_address {
    return Err("opening the browser changed the authenticated session address".into());
  }
  println!("browser opens without taking service ownership: passed");
  ctx.app_checked(&["--stop"], &[], &BASE_UNSET, "app stop")?;
  let _ = headless.wait();

  // --- Occupied default notes port increments; restart cannot be doubled. ---
  let occupied_log = base.join("occupied.log");
  ctx.occupier = Some(spawn_logged(
    &[
      s(serve_static),
      "--root".to_owned(),
      ".".to_owned(),
      "--port".to_owned(),
      "8000".to_owned(),
    ],
    Some(&ctx.source_root),
    &[],
    &[],
    &occupied_log,
  )?);
  wait_until(
    || -> Result<()> {
      if curl_ok_url("http://127.0.0.1:8000/") {
        Ok(())
      } else {
        Err("not ready".into())
      }
    },
    "port occupier",
    &occupied_log,
  )?;
  let mut first = ctx.spawn_app(&[], &[], &BASE_UNSET, "app.log")?;
  wait_url(&web_url, &ctx.app_log)?;
  let notes_url = kv_in_file(&notediscovery_env, "URL");
  if notes_url == "http://127.0.0.1:8000/" {
    return Err("notes URL did not increment past the occupied port".into());
  }
  let notes_page = curl_checked(&[&format!("http://127.0.0.1:{}/notes", ctx.web_port)], "notes page")?;
  assert_contains(&notes_page.stdout, "topbar", "notes shell header")?;
  assert_contains(&notes_page.stdout, "/notes/app", "notes shell frame")?;
  assert_contains(&notes_page.stdout, "/login", "notes shell sign-in link")?;
  let notes_app = curl_checked(&[&format!("http://127.0.0.1:{}/notes/app", ctx.web_port)], "notes app")?;
  assert_contains(&notes_app.stdout, "missing", "proxied notes app")?;
  println!("incremented notes URL: {notes_url}");
  let second_port = {
    let captured = run_checked(
      &[s(serve_static), "--pick-port".to_owned()],
      &[],
      &[],
      "second pick-port",
    )?;
    captured.stdout.trim().to_owned()
  };
  let second = ctx.app_run(&[], &[("PORT", second_port.as_str())], &BASE_UNSET)?;
  if second.status == 0 {
    return Err("second application unexpectedly started".into());
  }
  let restarted = ctx.spawn_app(&["--restart"], &[], &BASE_UNSET, "restart.log")?;
  let _ = first.wait();
  wait_url(&web_url, &ctx.app_log)?;
  first = restarted;
  println!("application restart: passed");
  ctx.app_checked(&["--stop"], &[], &BASE_UNSET, "app stop after restart")?;
  let _ = first.wait();
  if notediscovery_env.exists() {
    return Err("notes instance registry remained after stop".into());
  }
  println!("application stops its notes instance: passed");

  // --- A separately started notes service is reused, not owned. ---
  let scripts_dir = test_root.join("build");
  let notes_log = base.join("notes.log");
  let scripts_value = s(&scripts_dir);
  let notes_pairs = ctx.envs(&[("PRJ_SCRIPTS", scripts_value.as_str())]);
  let notes_refs = Ctx::refs(&notes_pairs);
  let mut notes_child = spawn_logged(
    &["sh".to_owned(), s(&scripts_dir.join("notediscovery.sh"))],
    None,
    &notes_refs,
    &["PORT", "APP_VAULT_ROOT", "APP_NOTES_URL"],
    &notes_log,
  )?;
  wait_until(
    || -> Result<()> {
      if notediscovery_env.exists() {
        Ok(())
      } else {
        Err("not ready".into())
      }
    },
    "standalone notes startup",
    &notes_log,
  )?;
  let notes_url = kv_in_file(&notediscovery_env, "URL");
  wait_url(&notes_url, &ctx.app_log)?;
  let wrong_pairs = ctx.envs(&[
    ("APP_CONFIG", config_value.as_str()),
    ("PRJ_SCRIPTS", scripts_value.as_str()),
  ]);
  let wrong_refs = Ctx::refs(&wrong_pairs);
  let wrong_standalone = run(
    &["sh".to_owned(), s(&scripts_dir.join("notediscovery.sh"))],
    &wrong_refs,
    &BASE_UNSET,
  )?;
  if wrong_standalone.status == 0 {
    return Err("standalone notes unexpectedly reused a different vault".into());
  }
  assert_contains(
    &combined(&wrong_standalone),
    "running notes service uses a different vault",
    "wrong-standalone output",
  )?;
  let wrong_notes = ctx.app_run(&["--config", &config_value, "--open", "--headless"], &[], &BASE_UNSET)?;
  if wrong_notes.status == 0 {
    return Err("application unexpectedly reused notes for another vault".into());
  }
  assert_contains(&combined(&wrong_notes), "cannot be verified", "wrong-notes output")?;
  wait_url(&notes_url, &ctx.app_log)?;
  let mut first = ctx.spawn_app(&[], &[], &BASE_UNSET, "app.log")?;
  wait_url(&web_url, &ctx.app_log)?;
  let notes_page = curl_checked(
    &[&format!("http://127.0.0.1:{}/notes", ctx.web_port)],
    "notes page reuse",
  )?;
  assert_contains(&notes_page.stdout, "/notes/app", "notes shell frame after reuse")?;
  let notes_app = curl_checked(
    &[&format!("http://127.0.0.1:{}/notes/app", ctx.web_port)],
    "notes app reuse",
  )?;
  assert_contains(&notes_app.stdout, "missing", "proxied notes app after reuse")?;
  ctx.app_checked(&["--stop"], &[], &BASE_UNSET, "app stop after reuse")?;
  let _ = first.wait();
  wait_url(&notes_url, &ctx.app_log)?;
  println!("existing notes instance remains running: passed");

  // --- Explicit APP_NOTES_URL does not affect the proxied notes page. ---
  let mut first = ctx.spawn_app(
    &[],
    &[("APP_NOTES_URL", "https://example.org/notes")],
    &["APP_VAULT_ROOT"],
    "app.log",
  )?;
  wait_url(&web_url, &ctx.app_log)?;
  let notes_app = curl_checked(
    &[&format!("http://127.0.0.1:{}/notes/app", ctx.web_port)],
    "explicit notes app",
  )?;
  assert_contains(
    &notes_app.stdout,
    "Example Domain",
    "proxied notes app with explicit URL",
  )?;
  if !notediscovery_env.exists() {
    return Err("notes registry missing during explicit-URL run".into());
  }
  ctx.app_checked(
    &["--stop"],
    &[],
    &["APP_VAULT_ROOT", "APP_NOTES_URL"],
    "app stop explicit URL",
  )?;
  let _ = first.wait();
  println!("app serves proxied notes page with explicit URL: passed");
  wait_url(&notes_url, &ctx.app_log)?;

  // Stop the standalone notes service.
  let stop_pairs = ctx.envs(&[("PRJ_SCRIPTS", scripts_value.as_str())]);
  let stop_refs = Ctx::refs(&stop_pairs);
  run_checked(
    &[
      "sh".to_owned(),
      s(&scripts_dir.join("notediscovery.sh")),
      "--stop".to_owned(),
    ],
    &stop_refs,
    &BASE_UNSET,
    "standalone notes stop",
  )?;
  let _ = notes_child.wait();
  let _ = fs::remove_file(&ctx.notes_marker);

  // --- Standalone notes selects the configured vault (external scripts). ---
  let external_scripts = base.join("scripts with spaces");
  create_dir_all(&external_scripts)?;
  fs::copy(
    ctx.source_root.join("build/toolchain.sh"),
    external_scripts.join("toolchain.sh"),
  )?;
  let notes_config_log = base.join("notes-config.log");
  let source_root_value = s(&ctx.source_root);
  let external_pairs = ctx.envs(&[
    ("APP_CONFIG", config_value.as_str()),
    ("PRJ_ROOT", source_root_value.as_str()),
    ("PRJ_SCRIPTS", "scripts with spaces"),
  ]);
  let external_refs = Ctx::refs(&external_pairs);
  let mut notes_child = spawn_logged(
    &["sh".to_owned(), s(&scripts_dir.join("notediscovery.sh"))],
    Some(&base),
    &external_refs,
    &["PORT", "APP_VAULT_ROOT", "APP_NOTES_URL"],
    &notes_config_log,
  )?;
  wait_until(
    || -> Result<()> {
      if ctx.notes_marker.exists() {
        Ok(())
      } else {
        Err("not ready".into())
      }
    },
    "config-selected standalone notes",
    &notes_config_log,
  )?;
  let selected_notes = first_line(&ctx.notes_marker)?;
  if selected_notes != s(&test_root.join("custom-vault")) {
    return Err(format!("standalone notes selected {selected_notes:?}").into());
  }
  // The marker lands when the fake starts; the serve registry can lag
  // it under load, and --stop before the registry exists is a no-op
  // that leaves the child alive past wait().
  wait_until(
    || {
      if notediscovery_env.exists() {
        Ok(())
      } else {
        Err("not ready".into())
      }
    },
    "config-selected standalone registry",
    &notes_config_log,
  )?;
  let external_scripts_value = s(&external_scripts);
  let external_stop_pairs = ctx.envs(&[
    ("PRJ_ROOT", source_root_value.as_str()),
    ("PRJ_SCRIPTS", external_scripts_value.as_str()),
  ]);
  let external_stop_refs = Ctx::refs(&external_stop_pairs);
  run_checked(
    &[
      "sh".to_owned(),
      s(&scripts_dir.join("notediscovery.sh")),
      "--stop".to_owned(),
    ],
    &external_stop_refs,
    &BASE_UNSET,
    "external-scripts notes stop",
  )?;
  let _ = notes_child.wait();
  println!("standalone notes selects the configured vault with external scripts: passed");

  // --- Empty notes URL does not hide the proxied notes page. ---
  let mut first = ctx.spawn_app(&[], &[("APP_NOTES_URL", "")], &["APP_VAULT_ROOT"], "app.log")?;
  wait_url(&web_url, &ctx.app_log)?;
  let shell_code = curl_code(&[&format!("http://127.0.0.1:{}/notes", ctx.web_port)])?;
  if shell_code != "200" {
    return Err(format!("notes shell with empty URL returned {shell_code}").into());
  }
  let notes_code = curl_code(&[&format!("http://127.0.0.1:{}/notes/app", ctx.web_port)])?;
  if notes_code != "502" {
    return Err(format!("proxied notes app with empty URL returned {notes_code}").into());
  }
  ctx.app_checked(
    &["--stop"],
    &[],
    &["APP_VAULT_ROOT", "APP_NOTES_URL"],
    "app stop empty URL",
  )?;
  let _ = first.wait();
  println!("empty notes URL leaves the app serving (notes bad-gateway): passed");

  // --- Stop cleans up notes after the app is killed. ---
  let mut first = ctx.spawn_app(&[], &[], &BASE_UNSET, "app.log")?;
  wait_url(&web_url, &ctx.app_log)?;
  kill_signal(&first.id().to_string(), "KILL")?;
  let _ = first.wait();
  ctx.app_checked(&["--stop"], &[], &BASE_UNSET, "app stop after kill")?;
  if notediscovery_env.exists() {
    return Err("notes registry remained after kill cleanup".into());
  }
  println!("stop cleans up notes after app is killed: passed");

  // --- Legacy serve.sh instance stops safely. ---
  let legacy_path = test_root.join("build/legacy.sh");
  write_text(&legacy_path, LEGACY)?;
  write_text(&test_root.join("build/serve.sh"), LEGACY_SERVE_SH)?;
  let legacy_log = base.join("legacy.log");
  let mut legacy = spawn_logged(
    &["sh".to_owned(), s(&legacy_path)],
    None,
    &Ctx::refs(&ctx.base_envs),
    &BASE_UNSET,
    &legacy_log,
  )?;
  wait_url(&web_url, &ctx.app_log)?;
  ctx.app_checked(&["--stop"], &[], &BASE_UNSET, "app stop legacy")?;
  let _ = legacy.wait();
  if ctx.cache.join("run/web.env").exists() {
    return Err("legacy web registry remained after stop".into());
  }
  println!("legacy web instance stopped safely: passed");

  // --- Stale registry must not signal an unrelated process. ---
  let mut unrelated = spawn_logged(
    &["sleep".to_owned(), "120".to_owned()],
    None,
    &[],
    &[],
    &base.join("unrelated.log"),
  )?;
  let app_env = ctx.cache.join("run/app.env");
  if let Some(parent) = app_env.parent() {
    create_dir_all(parent)?;
  }
  write_text(
    &app_env,
    &format!("PID={}\nIDENTITY=not-the-process-identity\n", unrelated.id()),
  )?;
  ctx.app_checked(&["--stop"], &[], &BASE_UNSET, "app stop stale registry")?;
  if !alive(&mut unrelated) {
    return Err("stale registry signalled an unrelated process".into());
  }
  kill_signal(&unrelated.id().to_string(), "TERM")?;
  let _ = unrelated.wait();
  println!("stale registry did not signal unrelated process: passed");

  // --- Public login gates anonymous writes (credential = notes password). ---
  let mut first = ctx.spawn_app(
    &[],
    &[("AUTHENTICATION_PASSWORD", "suite-secret")],
    &BASE_UNSET,
    "app.log",
  )?;
  wait_url(&web_url, &ctx.app_log)?;
  let login_page = curl_checked(&[&format!("http://127.0.0.1:{}/login", ctx.web_port)], "login page")?;
  assert_contains(&login_page.stdout, "Sign in", "login page")?;
  let denied = curl_checked(
    &[
      "-X",
      "POST",
      "-d",
      "password=wrong",
      &format!("http://127.0.0.1:{}/login", ctx.web_port),
    ],
    "login wrong password",
  )?;
  assert_contains(&denied.stdout, "didn't match", "login rejection")?;
  let anon_write = curl_code(&[
    "-X",
    "POST",
    &format!("http://127.0.0.1:{}/api/notes/public/x.md", ctx.web_port),
  ])?;
  if anon_write != "303" {
    return Err(format!("anonymous write was not redirected to login (got {anon_write})").into());
  }
  let anon_private = curl_code(&[&format!("http://127.0.0.1:{}/api/notes/private/x.md", ctx.web_port)])?;
  if anon_private != "404" {
    return Err(format!("anonymous private note was not refused as missing (got {anon_private})").into());
  }
  let granted = run_checked(
    &[
      "curl".to_owned(),
      "-s".to_owned(),
      "-i".to_owned(),
      "-X".to_owned(),
      "POST".to_owned(),
      "-d".to_owned(),
      "password=suite-secret".to_owned(),
      format!("http://127.0.0.1:{}/login", ctx.web_port),
    ],
    &[],
    &[],
    "login correct password",
  )?;
  let granted_text = combined(&granted).to_lowercase();
  assert_contains(&granted_text, "set-cookie:", "login cookie")?;
  let Some(cookie_pair) = granted_text.lines().find_map(|line| {
    line
      .split_once("set-cookie:")
      .map(|(_before, after)| after.split(';').next().unwrap_or_default().trim().to_owned())
  }) else {
    return Err("login response carried no cookie pair".into());
  };
  let signed_in_page = curl_checked(
    &[
      "-H",
      &format!("Cookie: {cookie_pair}"),
      &format!("http://127.0.0.1:{}/notes", ctx.web_port),
    ],
    "signed-in notes page",
  )?;
  assert_contains(&signed_in_page.stdout, "/logout", "signed-in avatar sign-out link")?;
  ctx.app_checked(&["--stop"], &[], &BASE_UNSET, "app stop auth")?;
  let _ = first.wait();
  println!("public login gates anonymous writes: passed");

  // --- Stop during slow notes startup kills the notes process. ---
  let slow_log = base.join("slow.log");
  let mut slow = ctx.spawn_app(&[], &[("APP_TEST_DELAY", "1")], &BASE_UNSET, "slow.log")?;
  let app_env_path = ctx.cache.join("run/app.env");
  wait_until(
    || -> Result<()> {
      let text = fs::read_to_string(&app_env_path).unwrap_or_default();
      if text.lines().any(|line| line.starts_with("NOTES_PID=")) {
        Ok(())
      } else {
        Err("not ready".into())
      }
    },
    "slow notes startup registry",
    &slow_log,
  )?;
  let notes_pid = kv_in_file(&app_env_path, "NOTES_PID");
  ctx.app_checked(&["--stop"], &[], &BASE_UNSET, "app stop during slow startup")?;
  let _ = slow.wait();
  let probe = kill_signal(&notes_pid, "0")?;
  if probe.status == 0 {
    return Err("notes process survived interrupted startup".into());
  }
  println!("stop during notes startup: passed");

  browser_setup_case(ctx, &config_value)?;
  Ok(())
}

#[allow(clippy::too_many_lines)] // setup case script; length tracks the steps, not logic
fn browser_setup_case(ctx: &Ctx, _config_value: &str) -> Result<()> {
  let base = ctx.base.clone();
  let setup_path = base.join("new-vault");
  let setup_config = base.join("setup.toml");
  write_text(
    &setup_config,
    &format!("default = 'new'\n[vaults.new]\npath = '{}'\n", s(&setup_path)),
  )?;
  let _ = fs::remove_file(&ctx.mirror_marker);
  let _ = fs::remove_file(&ctx.cookie_jar);
  let _ = fs::remove_file(&ctx.notes_marker);
  let _ = fs::remove_dir_all(&ctx.runtime_dir);
  create_dir_all(&ctx.runtime_dir)?;

  let attempts_path = base.join("notes-attempts");
  let setup_log = base.join("setup.log");
  let setup_config_value = s(&setup_config);
  let attempts_value = s(&attempts_path);
  let mut setup_app = ctx.spawn_app(
    &["--config", &setup_config_value, "--open", "--headless"],
    &[("APP_TEST_FAIL_NOTES", attempts_value.as_str())],
    &BASE_UNSET,
    "setup.log",
  )?;

  let session_file = {
    let mut found: Option<PathBuf> = None;
    for _ in 0..150 {
      if let Some(candidate) = find_session_file(&ctx.runtime_dir) {
        found = Some(candidate);
        break;
      }
      thread::sleep(Duration::from_millis(100));
    }
    found.ok_or_else(|| format!("setup session never appeared; log:\n{}", log_text(&setup_log)))?
  };
  let private_address = kv_in_file(&session_file, "ADDRESS");
  let private_token = kv_in_file(&session_file, "SESSION");
  let private_url = format!("http://{private_address}");
  let auth_header = format!("Authorization: Bearer {private_token}");
  let bootstrap = {
    let captured = curl_checked(
      &["-X", "POST", "-H", &auth_header, &format!("{private_url}/_open/issue")],
      "setup bootstrap issue",
    )?;
    captured.stdout.trim().to_owned()
  };
  curl_checked(&["-c", &s(&ctx.cookie_jar), &bootstrap], "setup bootstrap redeem")?;
  let vault_page = curl_checked(
    &["-b", &s(&ctx.cookie_jar), &format!("{private_url}/vault")],
    "setup vault page",
  )?;
  assert_contains(&vault_page.stdout, "Set up your vault", "setup vault page")?;
  if ctx.notes_marker.exists() {
    return Err("notes marker appeared before vault setup".into());
  }
  let setup_response_file = base.join("setup-response");
  let origin_header = format!("Origin: {private_url}");
  let path_field = format!("path={}", s(&setup_path));
  let setup_code = {
    let captured = run_checked(
      &[
        "curl".to_owned(),
        "-s".to_owned(),
        "-o".to_owned(),
        s(&setup_response_file),
        "-w".to_owned(),
        "%{http_code}".to_owned(),
        "-b".to_owned(),
        s(&ctx.cookie_jar),
        "-H".to_owned(),
        origin_header,
        "--data-urlencode".to_owned(),
        "name=new".to_owned(),
        "--data-urlencode".to_owned(),
        path_field,
        "--data-urlencode".to_owned(),
        "source=local".to_owned(),
        format!("{private_url}/vault/setup"),
      ],
      &[],
      &[],
      "vault setup POST",
    )?;
    captured.stdout.trim().to_owned()
  };
  let setup_body = fs::read_to_string(&setup_response_file).unwrap_or_default();
  if setup_code != "200" || !setup_body.contains("Starter entries:") {
    return Err(format!("vault setup failed with code {setup_code}; response:\n{setup_body}").into());
  }
  run_checked(
    &[
      "git".to_owned(),
      "-C".to_owned(),
      s(&setup_path),
      "rev-parse".to_owned(),
      "--verify".to_owned(),
      "HEAD".to_owned(),
    ],
    &[],
    &[],
    "setup vault git HEAD",
  )?;
  for area in ["public", "internal", "private"] {
    if !setup_path.join(area).is_dir() {
      return Err(format!("setup vault is missing its {area} directory").into());
    }
  }
  // Loading /vault after setup is what drives mirror activation;
  // the shell loop curls it on every iteration while waiting.
  for _ in 0..150 {
    if ctx.mirror_marker.exists() {
      break;
    }
    let _ = run(
      &[
        "curl".to_owned(),
        "-fsS".to_owned(),
        "-b".to_owned(),
        s(&ctx.cookie_jar),
        format!("{private_url}/vault"),
      ],
      &[],
      &[],
    );
    thread::sleep(Duration::from_millis(100));
  }
  if !ctx.mirror_marker.exists() {
    return Err(format!("setup mirror never activated; log:\n{}", log_text(&setup_log)).into());
  }
  let selected_vault = first_line(&ctx.mirror_marker)?;
  if selected_vault != s(&setup_path) {
    return Err(format!("setup activated vault {selected_vault:?}").into());
  }
  wait_until(
    || -> Result<()> {
      if ctx.notes_marker.exists()
        && run(
          &[
            "curl".to_owned(),
            "-fsS".to_owned(),
            "-b".to_owned(),
            s(&ctx.cookie_jar),
            format!("{private_url}/notes"),
          ],
          &[],
          &[],
        )
        .is_ok_and(|captured| captured.status == 0)
      {
        Ok(())
      } else {
        Err("not ready".into())
      }
    },
    "setup notes activation",
    &setup_log,
  )?;
  let selected_notes = first_line(&ctx.notes_marker)?;
  if selected_notes != s(&setup_path) {
    return Err(format!("setup selected notes {selected_notes:?}").into());
  }
  let attempts = line_count(&attempts_path)?;
  if attempts != 3 {
    return Err(format!("expected 3 notes attempts, found {attempts}").into());
  }
  ctx.app_checked(&["--stop"], &[], &BASE_UNSET, "setup app stop")?;
  let _ = setup_app.wait();
  println!("browser setup creates and activates a local vault: passed");
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
