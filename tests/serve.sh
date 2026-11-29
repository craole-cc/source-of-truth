#!/bin/sh
#DOC Exercise launcher lifecycle and port selection in an isolated checkout.
set -eu
source_root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
test_base=$(mktemp -d)
test_root="$test_base/project with spaces"
mkdir -p "$test_root/.build" "$test_root/library/public" "$test_base/bin"
cp "$source_root/.build/serve.sh" "$source_root/.build/web.sh" "$source_root/.build/notediscovery.sh" "$test_root/.build/"
cp "$source_root/Cargo.toml" "$test_root/"
export PRJ_ROOT="$test_root" PRJ_CACHE="$test_base/cache with spaces" TEST_BASE="$test_base"
cleanup() {
  if [ -f "$PRJ_CACHE/run/web.env" ]; then "$test_root/.build/web.sh" --stop >/dev/null 2>&1 || :; fi
  if [ -f "$PRJ_CACHE/run/notediscovery.env" ]; then "$test_root/.build/notediscovery.sh" --stop >/dev/null 2>&1 || :; fi
  for childfile in "$test_base"/*.child; do [ ! -f "$childfile" ] || kill "$(cat "$childfile")" 2>/dev/null || :; done
  [ -z "${occupier:-}" ] || kill "$occupier" 2>/dev/null || :
  rm -rf "$test_base"
}
trap cleanup EXIT HUP INT TERM
cat >"$test_base/bin/cargo" <<'SH'
#!/bin/sh
printf '%s\n' "$$" >"$TEST_BASE/$PORT.child"
exec python3 -m http.server "$PORT" --bind 127.0.0.1
SH
chmod +x "$test_base/bin/cargo"
PATH="$test_base/bin:$PATH"
export PATH
wait_for() {
  _wait_port=$1
  _wait_count=0
  while ! python3 -c 'import socket,sys; s=socket.socket(); s.settimeout(.2); sys.exit(s.connect_ex(("127.0.0.1",int(sys.argv[1]))) != 0)' "$_wait_port"; do
    _wait_count=$((_wait_count + 1))
    [ "$_wait_count" -lt 100 ] || {
      printf 'timed out waiting for %s\n' "$_wait_port" >&2
      return 1
    }
    sleep 0.1
  done
}
# Ensure the fixed default is actually available for this integration test.
python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",4261)); s.close()' || {
  printf '%s\n' 'port 4261 is already in use' >&2
  exit 1
}
"$test_root/.build/web.sh" >"$test_base/first.log" 2>&1 &
first=$!
wait_for 4261
"$test_root/.build/web.sh" >"$test_base/second.log"
rg -F 'already running: http://127.0.0.1:4261/ (pid ' "$test_base/second.log"
"$test_root/.build/web.sh" --restart >"$test_base/restart.log" 2>&1 &
restarted=$!
wait "$first" 2>/dev/null || :
wait_for 4261
rg -F 'stopped web (pid ' "$test_base/restart.log"
"$test_root/.build/web.sh" --stop
wait "$restarted" 2>/dev/null || :
[ ! -e "$PRJ_CACHE/run/web.env" ]
printf '%s\n' 'restart and stop: passed'
python3 -m http.server 4261 --bind 127.0.0.1 >"$test_base/occupier.log" 2>&1 &
occupier=$!
wait_for 4261
PORT=4261 "$test_root/.build/web.sh" >"$test_base/explicit.log" 2>&1 && {
  printf '%s\n' 'busy explicit PORT unexpectedly succeeded' >&2
  exit 1
}
rg 'port 4261 busy \(.+\); unset PORT or choose another port' "$test_base/explicit.log"
"$test_root/.build/web.sh" >"$test_base/moved.log" 2>&1 &
moved=$!
wait_for 4262
rg 'port 4261 busy \(.+\), using 4262' "$test_base/moved.log"
rg -F 'PORT=4262' "$PRJ_CACHE/run/web.env"
kill -KILL "$moved"
wait "$moved" 2>/dev/null || :
[ -f "$PRJ_CACHE/run/web.env" ]
"$test_root/.build/web.sh" >"$test_base/stale.log" 2>&1 &
fresh=$!
wait_for 4263
rg -F 'PORT=4263' "$PRJ_CACHE/run/web.env"
rg -F 'port 4262 busy' "$test_base/stale.log"
printf '%s\n' 'stale registry replaced after SIGKILL: passed'
"$test_root/.build/web.sh" --stop
wait "$fresh" 2>/dev/null || :
kill "$(cat "$test_base/4262.child")" 2>/dev/null || :
kill "$occupier" 2>/dev/null || :
wait "$occupier" 2>/dev/null || :
occupier=''
# A session started outside the shell allows SIGINT to reach the launcher as Ctrl-C does.
python3 - "$test_root/.build/web.sh" "$PRJ_CACHE/run/web.env" <<'PY'
import os, signal, socket, subprocess, sys, time
proc = subprocess.Popen([sys.argv[1]], start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(100):
        with socket.socket() as sock:
            if sock.connect_ex(('127.0.0.1', 4261)) == 0:
                break
        if proc.poll() is not None:
            raise RuntimeError('launcher exited before listening')
        time.sleep(.1)
    else:
        raise RuntimeError('launcher did not start')
    os.killpg(proc.pid, signal.SIGINT)
    proc.wait(timeout=8)
    if os.path.exists(sys.argv[2]):
        raise RuntimeError('registry survived SIGINT')
    print('Ctrl-C (SIGINT) removes registry: passed')
finally:
    if proc.poll() is None:
        os.killpg(proc.pid, signal.SIGTERM)
        proc.wait(timeout=8)
PY
printf '%s\n' 'paths with spaces: passed'
mkdir -p "$test_base/notes source/backend" "$test_base/notes source/frontend" "$test_base/notes source/themes" "$test_base/notes source/locales"
cat >"$test_base/bin/notes-python" <<'SH'
#!/bin/sh
while [ "$#" -gt 0 ]; do
  if [ "$1" = --port ]; then shift; port=$1; break; fi
  shift
done
exec python3 -m http.server "$port" --bind 127.0.0.1
SH
chmod +x "$test_base/bin/notes-python"
NOTEDISCOVERY_SRC="$test_base/notes source"
NOTEDISCOVERY_PYTHON="$test_base/bin/notes-python"
SOT_STATE_DIR="$test_base/notes state"
export NOTEDISCOVERY_SRC NOTEDISCOVERY_PYTHON SOT_STATE_DIR
python3 -m http.server 8000 --bind 127.0.0.1 >"$test_base/notes-occupier.log" 2>&1 &
occupier=$!
wait_for 8000
"$test_root/.build/notediscovery.sh" >"$test_base/notes.log" 2>&1 &
notes=$!
wait_for 8001
rg -F 'port 8000 busy' "$test_base/notes.log"
rg -F '  port: 8001' "$SOT_STATE_DIR/config.yaml"
rg -F '  allowed_origins: ["http://127.0.0.1:8001"]' "$SOT_STATE_DIR/config.yaml"
rg -F "  notes_dir: \"$test_root/library/public\"" "$SOT_STATE_DIR/config.yaml"
"$test_root/.build/notediscovery.sh" | rg -F 'already running: http://127.0.0.1:8001/ (pid '
"$test_root/.build/notediscovery.sh" --stop
wait "$notes" 2>/dev/null || :
kill "$occupier" 2>/dev/null || :
wait "$occupier" 2>/dev/null || :
occupier=''
if HOST=0.0.0.0 SOT_STATE_DIR="$test_base/auth state" "$test_root/.build/notediscovery.sh" >"$test_base/auth.log" 2>&1; then
  printf '%s\n' 'non-loopback without authentication unexpectedly succeeded' >&2
  exit 1
fi
rg -F 'before enabling authentication' "$test_base/auth.log"
printf '%s\n' 'NoteDiscovery selected port and authentication: passed'
