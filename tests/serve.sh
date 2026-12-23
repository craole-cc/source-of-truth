#!/bin/sh
#DOC Exercise the unified app's service lifecycle in isolation.
set -eu
source_root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
cd "${source_root}"
test_base=$(mktemp -d)
test_root="${test_base}/project with spaces"
mkdir -p "${test_root}/notes/public" "${test_root}/custom-vault/public" "${test_root}/build" "${test_base}/source/backend" "${test_base}/source/frontend" "${test_base}/source/themes" "${test_base}/source/locales" "${test_base}/bin"
cp "${source_root}/build/serve.sh" "${source_root}/build/notediscovery.sh" "${test_root}/build/"
cat >"${test_root}/build/toolchain.sh" <<'SH'
#!/bin/sh
PRJ_ROOT="${APP_TEST_SOURCE_ROOT}" exec "${APP_TEST_SOURCE_ROOT}/build/toolchain.sh" "$@"
SH
chmod +x "${test_root}/build/toolchain.sh"
export APP_TEST_SOURCE_ROOT="${source_root}"
git -C "${test_root}" init -q
git -C "${test_root}" -c user.name=t -c user.email=t@t commit -q --allow-empty -m init
mkdir -p "${test_base}/runtime"
cargo build --locked -p cli >/dev/null
app="${CARGO_TARGET_DIR:-${source_root}/target}/debug/cli"
cat >"${test_base}/bin/notes-python" <<'SH'
#!/bin/sh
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
  exec python3 -c 'import http.server,sys,time; time.sleep(30); http.server.HTTPServer(("127.0.0.1", int(sys.argv[1])), http.server.SimpleHTTPRequestHandler).serve_forever()' "$port"
fi
exec python3 -m http.server "$port" --bind 127.0.0.1
SH
chmod +x "${test_base}/bin/notes-python"
cat >"${test_base}/bin/xdg-open" <<'SH'
#!/bin/sh
set -eu
target=$1
if [ -f "${target}" ]; then
  launch_url=$(python3 - "${target}" <<'PY'
import re
import sys
with open(sys.argv[1], encoding="utf-8") as page:
    match = re.search(r"url=(https?://[^'\"]+)", page.read())
if match is None:
    raise SystemExit("browser launch page did not contain a URL")
print(match.group(1))
PY
)
else
  launch_url=${target}
fi
printf '%s\n' "${launch_url}" >>"${APP_TEST_BROWSER_LOG}"
curl -fsS -c "${APP_TEST_COOKIE_JAR}" "${launch_url}" >/dev/null
base_url=${launch_url%%/_open/*}
curl -fsS -b "${APP_TEST_COOKIE_JAR}" "${base_url}/" >/dev/null
SH
chmod +x "${test_base}/bin/xdg-open"
cat >"${test_base}/mirror-helper.sh" <<'SH'
#!/bin/sh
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
SH
chmod +x "${test_base}/mirror-helper.sh"
web_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()')
export PRJ_ROOT="${test_root}" PRJ_CACHE="${test_base}/cache" APP_STATE_DIR="${test_base}/state" APP_CONFIG_HOME="${test_base}/config-home" NOTEDISCOVERY_SRC="${test_base}/source" NOTEDISCOVERY_PYTHON="${test_base}/bin/notes-python" PORT="${web_port}"
unset APP_VAULT_ROOT
config_file="${test_base}/vault.toml"
printf "default = 'test'\n[vaults.test]\npath = '%s'\n" "${test_root}/custom-vault" >"${config_file}"
export XDG_RUNTIME_DIR="${test_base}/runtime" APP_VAULT_STATE_DIR="${test_base}/vault-state"
export APP_AGENT_MIRROR_SCRIPT="${test_base}/mirror-helper.sh" APP_TEST_MIRROR_MARKER="${test_base}/mirror-started"
export APP_TEST_BROWSER_LOG="${test_base}/browser.log" APP_TEST_COOKIE_JAR="${test_base}/browser-cookies"
export APP_TEST_NOTES_MARKER="${test_base}/notes-paths"
export PATH="${test_base}/bin:${PATH}"
unset APP_NOTES_URL
cleanup() {
  "${app}" --stop >/dev/null 2>&1 || :
  if [ -f "${PRJ_CACHE}/run/notediscovery.env" ]; then
    PRJ_SCRIPTS="${test_root}/build" sh "${test_root}/build/notediscovery.sh" --stop >/dev/null 2>&1 || :
  fi
  [ -z "${occupier:-}" ] || kill "${occupier}" 2>/dev/null || :
  [ -z "${unrelated:-}" ] || kill "${unrelated}" 2>/dev/null || :
  rm -rf "${test_base}"
}
trap cleanup EXIT HUP INT TERM
wait_url() {
  count=0
  until curl -fsS "$1" >/dev/null 2>&1; do
    count=$((count + 1))
    if [ "${count}" -gt 150 ]; then
      cat "${test_base}/app.log" >&2
      exit 1
    fi
    sleep 0.1
  done
}

# A desktop-login launch starts VaultService, its MCP broker, and index
# preparation without launching a browser or creating an opened marker.
APP_TEST_EXPECT_EXPLICIT_ROOT=1 APP_CONFIG="${test_base}/missing-inherited.toml" \
  "${app}" --config "${config_file}" --open --headless >"${test_base}/headless.log" 2>&1 &
headless=$!
count=0
until fd -t f '^session\.env$' "${XDG_RUNTIME_DIR}" >/dev/null 2>&1 &&
  [ -f "${APP_TEST_MIRROR_MARKER}" ] &&
  [ -f "${APP_VAULT_STATE_DIR}/mcp-client" ]; do
  count=$((count + 1))
  [ "${count}" -lt 150 ] || {
    cat "${test_base}/headless.log" >&2
    exit 1
  }
  sleep 0.1
done
selected_vault=$(head -n 1 "${APP_TEST_MIRROR_MARKER}")
[ "${selected_vault}" = "${test_root}/custom-vault" ]
selected_notes=$(head -n 1 "${APP_TEST_NOTES_MARKER}")
[ "${selected_notes}" = "${test_root}/custom-vault/public" ]
if "${app}" --open --config "${config_file}" >"${test_base}/existing-config.log" 2>&1; then
  printf '%s\n' 'explicit config unexpectedly reused a running app' >&2
  exit 1
fi
rg -q 'already running' "${test_base}/existing-config.log"
if "${app}" --config "${test_base}/missing.toml" --open >"${test_base}/missing-config.log" 2>&1; then
  printf '%s\n' 'missing explicit config unexpectedly succeeded' >&2
  exit 1
fi
rg -q 'could not read the vault config' "${test_base}/missing-config.log"
session_file=$(fd -t f '^session\.env$' "${XDG_RUNTIME_DIR}" | head -n 1)
private_address=$(awk -F= '$1 == "ADDRESS" {print $2; exit}' "${session_file}")
private_url="http://${private_address}/"
[ ! -e "${session_file%/*}/browser-opened" ] || {
  printf '%s\n' 'headless launch incorrectly marked the browser as opened' >&2
  exit 1
}
[ ! -e "${APP_TEST_BROWSER_LOG}" ] || {
  printf '%s\n' 'headless launch unexpectedly opened a browser' >&2
  exit 1
}
unauthenticated=$(curl -s -o /dev/null -w '%{http_code}' "${private_url}")
[ "${unauthenticated}" = 404 ] || {
  printf 'unauthenticated private app response was %s\n' "${unauthenticated}" >&2
  exit 1
}
private_token=$(awk -F= '$1 == "SESSION" {print $2; exit}' "${session_file}")
invalid_bootstrap=$(curl -s -o /dev/null -w '%{http_code}' -d '' -H "Authorization: Bearer invalid" "${private_url}_open/issue")
[ "${invalid_bootstrap}" = 404 ] || {
  printf 'invalid bootstrap authorization returned %s\n' "${invalid_bootstrap}" >&2
  exit 1
}
wrong_host=$(curl -s -o /dev/null -w '%{http_code}' -d '' -H 'Host: 127.0.0.1' -H "Authorization: Bearer ${private_token}" "${private_url}_open/issue")
[ "${wrong_host}" = 404 ] || {
  printf 'wrong-host bootstrap request returned %s\n' "${wrong_host}" >&2
  exit 1
}
valid_bootstrap=$(curl -fsS -d '' -H "Authorization: Bearer ${private_token}" "${private_url}_open/issue")
case ${valid_bootstrap} in
"${private_url}"_open/*) ;;
*)
  printf 'private app returned an invalid authorized bootstrap: %s\n' "${valid_bootstrap}" >&2
  exit 1
  ;;
esac

# The first normal open after headless startup asks the running app for a fresh
# one-use bootstrap. The fake browser redeems it and saves the session cookie.
if ! "${app}" --open >"${test_base}/first-open.log" 2>&1; then
  cat "${test_base}/first-open.log" >&2
  exit 1
fi
count=0
until [ -f "${APP_TEST_COOKIE_JAR}" ] && [ -f "${session_file%/*}/browser-opened" ]; do
  count=$((count + 1))
  [ "${count}" -lt 150 ] || {
    cat "${test_base}/first-open.log" >&2
    exit 1
  }
  sleep 0.1
done
first_open_url=$(head -n 1 "${APP_TEST_BROWSER_LOG}")
case ${first_open_url} in
"${private_url}"_open/*) ;;
*)
  printf 'first browser open did not use a bootstrap URL: %s\n' "${first_open_url}" >&2
  exit 1
  ;;
esac
private_home=$(curl -fsS -b "${APP_TEST_COOKIE_JAR}" "${private_url}")
printf '%s\n' "${private_home}" | rg -F 'Vault Search' >/dev/null
private_vault=$(curl -fsS -b "${APP_TEST_COOKIE_JAR}" "${private_url}vault")
printf '%s\n' "${private_vault}" | rg -F 'Vault search needs attention' >/dev/null
printf '%s\n' 'headless app starts private services and bootstraps its first browser: passed'

# Repeated default open does not create another tab. Explicit --browser works
# after cookie loss by requesting a new one-use token without restarting.
"${app}" --open >"${test_base}/reuse-open.log" 2>&1
kill -0 "${headless}"
opener_count=$(wc -l <"${APP_TEST_BROWSER_LOG}")
[ "${opener_count}" -eq 1 ] || {
  printf '%s\n' 'repeated default open created another browser tab' >&2
  exit 1
}
rm -f "${APP_TEST_COOKIE_JAR}"
"${app}" --open --browser >"${test_base}/extra-browser.log" 2>&1
kill -0 "${headless}"
opened_url=$(tail -n 1 "${APP_TEST_BROWSER_LOG}")
case ${opened_url} in
"${private_url}"_open/*) ;;
*)
  printf 'browser opened an invalid bootstrap URL: %s\n' "${opened_url}" >&2
  exit 1
  ;;
esac
if [ "${opened_url}" = "${first_open_url}" ]; then
  printf '%s\n' 'explicit browser open reused the consumed bootstrap token' >&2
  exit 1
fi
curl -fsS -b "${APP_TEST_COOKIE_JAR}" "${private_url}" | rg -F 'Vault Search' >/dev/null
session_address_after=$(awk -F= '$1 == "ADDRESS" {print $2; exit}' "${session_file}")
[ "${session_address_after}" = "${private_address}" ] || {
  printf '%s\n' 'opening the browser changed the authenticated session address' >&2
  exit 1
}
printf '%s\n' 'browser opens without taking service ownership: passed'
"${app}" --stop
wait "${headless}" 2>/dev/null || :

python3 -m http.server 8000 --bind 127.0.0.1 >"${test_base}/occupied.log" 2>&1 &
occupier=$!
# Either our listener or an existing listener occupies the default notes port.
count=0
until python3 -c 'import socket,sys; s=socket.socket(); sys.exit(s.connect_ex(("127.0.0.1",8000)) != 0)'; do
  count=$((count + 1))
  [ "${count}" -lt 100 ] || exit 1
  sleep 0.1
done
"${app}" >"${test_base}/app.log" 2>&1 &
first=$!
wait_url "http://127.0.0.1:${web_port}/"
notes_url=$(awk -F= '$1 == "URL" {print substr($0,5)}' "${PRJ_CACHE}/run/notediscovery.env")
[ "${notes_url}" != 'http://127.0.0.1:8000/' ]
curl -fsS "http://127.0.0.1:${web_port}/notes" | rg -F "src=\"${notes_url}\"" >/dev/null
printf 'incremented notes URL: %s\n' "${notes_url}"
second_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()')
# A second start cannot overwrite the active instance's registry.
if PORT="${second_port}" "${app}" >"${test_base}/second.log" 2>&1; then
  printf '%s\n' 'second application unexpectedly started' >&2
  exit 1
fi
"${app}" --restart >"${test_base}/restart.log" 2>&1 &
restarted=$!
wait "${first}" 2>/dev/null || :
wait_url "http://127.0.0.1:${web_port}/"
first=${restarted}
printf '%s\n' 'application restart: passed'
"${app}" --stop
wait "${first}" 2>/dev/null || :
[ ! -e "${PRJ_CACHE}/run/notediscovery.env" ]
printf '%s\n' 'application stops its notes instance: passed'
# Reuse a separately started notes service without taking ownership of it.
(
  unset PORT
  PRJ_SCRIPTS="${test_root}/build" sh "${test_root}/build/notediscovery.sh"
) >"${test_base}/notes.log" 2>&1 &
notes=$!
count=0
until [ -f "${PRJ_CACHE}/run/notediscovery.env" ]; do
  count=$((count + 1))
  [ "${count}" -lt 150 ] || {
    cat "${test_base}/notes.log" >&2
    exit 1
  }
  sleep 0.1
done
notes_url=$(awk -F= '$1 == "URL" {print substr($0,5)}' "${PRJ_CACHE}/run/notediscovery.env")
wait_url "${notes_url}"
if APP_CONFIG="${config_file}" PRJ_SCRIPTS="${test_root}/build" sh "${test_root}/build/notediscovery.sh" >"${test_base}/wrong-standalone.log" 2>&1; then
  printf '%s\n' 'standalone notes unexpectedly reused a different vault' >&2
  exit 1
fi
rg -F 'running notes service uses a different vault' "${test_base}/wrong-standalone.log" >/dev/null
if "${app}" --config "${config_file}" --open --headless >"${test_base}/wrong-notes.log" 2>&1; then
  printf '%s\n' 'application unexpectedly reused notes for another vault' >&2
  exit 1
fi
rg -F 'cannot be verified' "${test_base}/wrong-notes.log" >/dev/null || {
  cat "${test_base}/wrong-notes.log" >&2
  exit 1
}
wait_url "${notes_url}"
"${app}" >"${test_base}/app.log" 2>&1 &
first=$!
wait_url "http://127.0.0.1:${web_port}/"
curl -fsS "http://127.0.0.1:${web_port}/notes" | rg -F "src=\"${notes_url}\"" >/dev/null
"${app}" --stop
wait "${first}" 2>/dev/null || :
wait_url "${notes_url}"
printf '%s\n' 'existing notes instance remains running: passed'
APP_NOTES_URL='https://example.org/notes' "${app}" >"${test_base}/app.log" 2>&1 &
first=$!
wait_url "http://127.0.0.1:${web_port}/"
curl -fsS "http://127.0.0.1:${web_port}/notes" | rg -F 'src="https://example.org/notes"' >/dev/null
[ -e "${PRJ_CACHE}/run/notediscovery.env" ]
"${app}" --stop
wait "${first}" 2>/dev/null || :
printf '%s\n' 'explicit notes URL wins: passed'
wait_url "${notes_url}"
PRJ_SCRIPTS="${test_root}/build" sh "${test_root}/build/notediscovery.sh" --stop
wait "${notes}" 2>/dev/null || :
rm -f "${APP_TEST_NOTES_MARKER}"
external_scripts="${test_base}/scripts with spaces"
mkdir "${external_scripts}"
cp "${source_root}/build/serve.sh" "${source_root}/build/toolchain.sh" "${external_scripts}/"
(
  unset PORT
  cd "${test_base}"
  APP_CONFIG="${config_file}" PRJ_ROOT="${source_root}" PRJ_SCRIPTS='scripts with spaces' \
    sh "${test_root}/build/notediscovery.sh"
) >"${test_base}/notes-config.log" 2>&1 &
notes=$!
count=0
until [ -f "${APP_TEST_NOTES_MARKER}" ]; do
  count=$((count + 1))
  [ "${count}" -lt 150 ] || {
    cat "${test_base}/notes-config.log" >&2
    exit 1
  }
  sleep 0.1
done
selected_notes=$(head -n 1 "${APP_TEST_NOTES_MARKER}")
[ "${selected_notes}" = "${test_root}/custom-vault/public" ]
PRJ_ROOT="${source_root}" PRJ_SCRIPTS="${external_scripts}" sh "${test_root}/build/notediscovery.sh" --stop
wait "${notes}" 2>/dev/null || :
printf '%s\n' 'standalone notes selects the configured vault with external scripts: passed'
APP_NOTES_URL='' "${app}" >"${test_base}/app.log" 2>&1 &
first=$!
wait_url "http://127.0.0.1:${web_port}/"
notes_status=$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:${web_port}/notes") || exit 1
[ "${notes_status}" = 404 ]
"${app}" --stop
wait "${first}" 2>/dev/null || :
printf '%s\n' 'empty notes URL hides notes: passed'
"${app}" >"${test_base}/app.log" 2>&1 &
first=$!
wait_url "http://127.0.0.1:${web_port}/"
kill -KILL "${first}"
wait "${first}" 2>/dev/null || :
"${app}" --stop
[ ! -e "${PRJ_CACHE}/run/notediscovery.env" ]
printf '%s\n' 'stop cleans up notes after app is killed: passed'
cat >"${test_root}/build/legacy.sh" <<'SH'
#!/bin/sh
PRJ_SCRIPTS="$PRJ_ROOT/build"
export PRJ_SCRIPTS
. "$PRJ_SCRIPTS/serve.sh"
serve_run web "$PORT" "http://127.0.0.1:$PORT/" -- python3 -m http.server "$PORT" --bind 127.0.0.1
SH
sh "${test_root}/build/legacy.sh" >"${test_base}/legacy.log" 2>&1 &
legacy=$!
wait_url "http://127.0.0.1:${web_port}/"
"${app}" --stop
wait "${legacy}" 2>/dev/null || :
[ ! -e "${PRJ_CACHE}/run/web.env" ]
printf '%s\n' 'legacy web instance stopped safely: passed'
sleep 120 &
unrelated=$!
printf 'PID=%s\nIDENTITY=not-the-process-identity\n' "${unrelated}" >"${PRJ_CACHE}/run/app.env"
"${app}" --stop
kill -0 "${unrelated}"
kill "${unrelated}"
wait "${unrelated}" 2>/dev/null || :
unrelated=''
printf '%s\n' 'stale registry did not signal unrelated process: passed'
if AUTHENTICATION_ENABLED=true AUTHENTICATION_PASSWORD='' "${app}" >"${test_base}/auth.log" 2>&1; then
  printf '%s\n' 'authentication without a password unexpectedly succeeded' >&2
  exit 1
fi
rg -F 'set AUTHENTICATION_PASSWORD' "${test_base}/auth.log" >/dev/null
printf '%s\n' 'authentication requires a password: passed'
APP_TEST_DELAY=1 "${app}" >"${test_base}/slow.log" 2>&1 &
slow=$!
count=0
until [ -f "${PRJ_CACHE}/run/app.env" ] && rg -q '^NOTES_PID=' "${PRJ_CACHE}/run/app.env"; do
  count=$((count + 1))
  [ "${count}" -lt 150 ] || {
    cat "${test_base}/slow.log" >&2
    exit 1
  }
  sleep 0.1
done
notes_pid=$(awk -F= '$1 == "NOTES_PID" {print $2}' "${PRJ_CACHE}/run/app.env")
"${app}" --stop
wait "${slow}" 2>/dev/null || :
if kill -0 "${notes_pid}" 2>/dev/null; then
  printf '%s\n' 'notes process survived interrupted startup' >&2
  exit 1
fi
printf '%s\n' 'stop during notes startup: passed'

# A missing configured vault can be created from the authenticated browser without a restart.
setup_path="${test_base}/new-vault"
setup_config="${test_base}/setup.toml"
printf "default = 'new'\n[vaults.new]\npath = '%s'\n" "${setup_path}" >"${setup_config}"
rm -f "${APP_TEST_MIRROR_MARKER}" "${APP_TEST_COOKIE_JAR}" "${APP_TEST_NOTES_MARKER}"
rm -rf "${XDG_RUNTIME_DIR}"
mkdir -p "${XDG_RUNTIME_DIR}"
APP_TEST_FAIL_NOTES="${test_base}/notes-attempts" "${app}" --config "${setup_config}" --open --headless >"${test_base}/setup.log" 2>&1 &
setup_app=$!
count=0
while :; do
  session_file=$(fd -t f '^session\.env$' "${XDG_RUNTIME_DIR}" | head -n 1)
  [ -n "${session_file}" ] && break
  count=$((count + 1))
  [ "${count}" -lt 150 ] || {
    cat "${test_base}/setup.log" >&2
    exit 1
  }
  sleep 0.1
done
private_address=$(awk -F= '$1 == "ADDRESS" {print $2; exit}' "${session_file}")
private_token=$(awk -F= '$1 == "SESSION" {print $2; exit}' "${session_file}")
private_url="http://${private_address}"
bootstrap=$(curl -fsS -X POST -H "Authorization: Bearer ${private_token}" "${private_url}/_open/issue")
curl -fsS -c "${APP_TEST_COOKIE_JAR}" "${bootstrap}" >/dev/null
curl -fsS -b "${APP_TEST_COOKIE_JAR}" "${private_url}/vault" | rg -F 'Set up your vault' >/dev/null
[ ! -e "${APP_TEST_NOTES_MARKER}" ]
setup_response=$(curl -s -o "${test_base}/setup-response" -w '%{http_code}' -b "${APP_TEST_COOKIE_JAR}" \
  -H "Origin: ${private_url}" --data-urlencode 'name=new' --data-urlencode "path=${setup_path}" \
  --data-urlencode 'source=local' "${private_url}/vault/setup")
if [ "${setup_response}" != 200 ] || ! rg -F 'Starter entries:' "${test_base}/setup-response" >/dev/null; then
  cat "${test_base}/setup-response" >&2
  exit 1
fi
git -C "${setup_path}" rev-parse --verify HEAD >/dev/null
[ -d "${setup_path}/public" ] && [ -d "${setup_path}/internal" ] && [ -d "${setup_path}/private" ]
count=0
until [ -f "${APP_TEST_MIRROR_MARKER}" ]; do
  count=$((count + 1))
  [ "${count}" -lt 150 ] || {
    cat "${test_base}/setup.log" >&2
    exit 1
  }
  curl -fsS -b "${APP_TEST_COOKIE_JAR}" "${private_url}/vault" >/dev/null
  sleep 0.1
done
selected_vault=$(head -n 1 "${APP_TEST_MIRROR_MARKER}")
[ "${selected_vault}" = "${setup_path}" ]
count=0
until [ -f "${APP_TEST_NOTES_MARKER}" ] && curl -fsS -b "${APP_TEST_COOKIE_JAR}" "${private_url}/notes" >/dev/null; do
  count=$((count + 1))
  [ "${count}" -lt 150 ] || {
    cat "${test_base}/setup.log" >&2
    exit 1
  }
  sleep 0.1
done
selected_notes=$(head -n 1 "${APP_TEST_NOTES_MARKER}")
[ "${selected_notes}" = "${setup_path}/public" ]
attempts=$(wc -l <"${test_base}/notes-attempts")
[ "${attempts}" -eq 3 ]
"${app}" --stop
wait "${setup_app}" 2>/dev/null || :
printf '%s\n' 'browser setup creates and activates a local vault: passed'
