#!/bin/sh
#DOC Exercise the unified app's service lifecycle in isolation.
set -eu
source_root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
cd "${source_root}"
test_base=$(mktemp -d)
test_root="${test_base}/project with spaces"
mkdir -p "${test_root}/library/public" "${test_root}/.build" "${test_base}/source/backend" "${test_base}/source/frontend" "${test_base}/source/themes" "${test_base}/source/locales" "${test_base}/bin"
cp "${source_root}/.build/serve.sh" "${source_root}/.build/notediscovery.sh" "${test_root}/.build/"
cargo build --locked -p sot-cli >/dev/null
app="${CARGO_TARGET_DIR:-${source_root}/target}/debug/sot-cli"
cat >"${test_base}/bin/notes-python" <<'SH'
#!/bin/sh
while [ "$#" -gt 0 ]; do
  if [ "$1" = --port ]; then shift; port=$1; break; fi
  shift
done
if [ "${SOT_TEST_DELAY:-}" = 1 ]; then
  exec python3 -c 'import http.server,sys,time; time.sleep(30); http.server.HTTPServer(("127.0.0.1", int(sys.argv[1])), http.server.SimpleHTTPRequestHandler).serve_forever()' "$port"
fi
exec python3 -m http.server "$port" --bind 127.0.0.1
SH
chmod +x "${test_base}/bin/notes-python"
web_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()')
export PRJ_ROOT="${test_root}" PRJ_CACHE="${test_base}/cache" SOT_STATE_DIR="${test_base}/state" NOTEDISCOVERY_SRC="${test_base}/source" NOTEDISCOVERY_PYTHON="${test_base}/bin/notes-python" PORT="${web_port}"
unset SOT_NOTES_URL
cleanup() {
  "${app}" --stop >/dev/null 2>&1 || :
  if [ -f "${PRJ_CACHE}/run/notediscovery.env" ]; then
    PRJ_SCRIPTS="${test_root}/.build" sh "${test_root}/.build/notediscovery.sh" --stop >/dev/null 2>&1 || :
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
  PRJ_SCRIPTS="${test_root}/.build" sh "${test_root}/.build/notediscovery.sh"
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
"${app}" >"${test_base}/app.log" 2>&1 &
first=$!
wait_url "http://127.0.0.1:${web_port}/"
curl -fsS "http://127.0.0.1:${web_port}/notes" | rg -F "src=\"${notes_url}\"" >/dev/null
"${app}" --stop
wait "${first}" 2>/dev/null || :
wait_url "${notes_url}"
printf '%s\n' 'existing notes instance remains running: passed'
SOT_NOTES_URL='https://example.org/notes' "${app}" >"${test_base}/app.log" 2>&1 &
first=$!
wait_url "http://127.0.0.1:${web_port}/"
curl -fsS "http://127.0.0.1:${web_port}/notes" | rg -F 'src="https://example.org/notes"' >/dev/null
[ -e "${PRJ_CACHE}/run/notediscovery.env" ]
"${app}" --stop
wait "${first}" 2>/dev/null || :
printf '%s\n' 'explicit notes URL wins: passed'
wait_url "${notes_url}"
PRJ_SCRIPTS="${test_root}/.build" sh "${test_root}/.build/notediscovery.sh" --stop
wait "${notes}" 2>/dev/null || :
SOT_NOTES_URL='' "${app}" >"${test_base}/app.log" 2>&1 &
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
cat >"${test_root}/.build/legacy.sh" <<'SH'
#!/bin/sh
PRJ_SCRIPTS="$PRJ_ROOT/.build"
export PRJ_SCRIPTS
. "$PRJ_SCRIPTS/serve.sh"
serve_run web "$PORT" "http://127.0.0.1:$PORT/" -- python3 -m http.server "$PORT" --bind 127.0.0.1
SH
sh "${test_root}/.build/legacy.sh" >"${test_base}/legacy.log" 2>&1 &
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
SOT_TEST_DELAY=1 "${app}" >"${test_base}/slow.log" 2>&1 &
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
