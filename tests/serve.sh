#!/bin/sh
#DOC Exercise launcher lifecycle and port selection in an isolated checkout.
set -eu
source_root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
test_base=$(mktemp -d)
test_root="$test_base/project with spaces"
mkdir -p "$test_root/.build" "$test_root/library/public" "$test_base/bin"
cp "$source_root/.build/serve.sh" "$source_root/.build/web.sh" "$source_root/.build/notediscovery.sh" "$test_root/.build/"
cp "$source_root/Cargo.toml" "$test_root/"
# Keep the regression ports separate from a developer's running services.
python3 - "$test_root" <<'PYCODE'
from pathlib import Path
import sys
root = Path(sys.argv[1])
manifest = root / "Cargo.toml"
manifest.write_text(manifest.read_text().replace("port = 4261", "port = 42461"))
launcher = root / ".build/notediscovery.sh"
launcher.write_text(launcher.read_text().replace("${PORT:-8000}", "${PORT:-48000}"))
PYCODE
export PRJ_ROOT="$test_root" PRJ_SCRIPTS="$test_root/.build" PRJ_CACHE="$test_base/cache with spaces" TEST_BASE="$test_base"
# Existing lifecycle checks do not need to start NoteDiscovery.
export SOT_NOTES_URL=''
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
python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",42461)); s.close()' || {
  printf '%s\n' 'port 42461 is already in use' >&2
  exit 1
}
"$test_root/.build/web.sh" >"$test_base/first.log" 2>&1 &
first=$!
wait_for 42461
"$test_root/.build/web.sh" >"$test_base/second.log" 2>&1 &
second=$!
wait "$first" 2>/dev/null || :
wait_for 42461
rg -F 'stopped web (pid ' "$test_base/second.log"
first=$second
cp "$PRJ_CACHE/run/web.env" "$test_base/original-registry"
sleep 120 &
unrelated=$!
awk -v pid="$unrelated" '/^PID=/ {$0="PID=" pid} {print}' "$test_base/original-registry" >"$PRJ_CACHE/run/web.env"
"$test_root/.build/web.sh" --stop | rg -F 'registry is stale; no process signalled'
kill -0 "$unrelated"
kill "$unrelated"
wait "$unrelated" 2>/dev/null || :
cp "$test_base/original-registry" "$PRJ_CACHE/run/web.env"
printf '%s\n' 'recycled PID left untouched: passed'
"$test_root/.build/web.sh" --restart >"$test_base/restart.log" 2>&1 &
restarted=$!
wait "$first" 2>/dev/null || :
wait_for 42461
rg -F 'stopped web (pid ' "$test_base/restart.log"
"$test_root/.build/web.sh" --stop
wait "$restarted" 2>/dev/null || :
[ ! -e "$PRJ_CACHE/run/web.env" ]
printf '%s\n' 'restart and stop: passed'
python3 -m http.server 42461 --bind 127.0.0.1 >"$test_base/occupier.log" 2>&1 &
occupier=$!
wait_for 42461
PORT=42461 "$test_root/.build/web.sh" >"$test_base/explicit.log" 2>&1 && {
  printf '%s\n' 'busy explicit PORT unexpectedly succeeded' >&2
  exit 1
}
rg 'port 42461 busy \(.+\); unset PORT or choose another port' "$test_base/explicit.log"
"$test_root/.build/web.sh" >"$test_base/moved.log" 2>&1 &
moved=$!
wait_for 42462
rg 'port 42461 busy \(.+\), using 42462' "$test_base/moved.log"
rg -F 'PORT=42462' "$PRJ_CACHE/run/web.env"
kill -KILL "$moved"
wait "$moved" 2>/dev/null || :
[ -f "$PRJ_CACHE/run/web.env" ]
"$test_root/.build/web.sh" --stop
if python3 -c 'import socket,sys; s=socket.socket(); sys.exit(s.connect_ex(("127.0.0.1",42462)) != 0)'; then
  printf '%s\n' 'server still listening after launcher SIGKILL and --stop' >&2
  exit 1
fi
[ ! -f "$PRJ_CACHE/run/web.env" ]
printf '%s\n' 'SIGKILL then --stop leaves no listener: passed'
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
            if sock.connect_ex(('127.0.0.1', 42461)) == 0:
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
python3 -m http.server 48000 --bind 127.0.0.1 >"$test_base/notes-occupier.log" 2>&1 &
occupier=$!
wait_for 48000
"$test_root/.build/notediscovery.sh" >"$test_base/notes.log" 2>&1 &
notes=$!
wait_for 48001
rg -F 'port 48000 busy' "$test_base/notes.log"
rg -F '  port: 48001' "$SOT_STATE_DIR/config.yaml"
rg -F '  allowed_origins: ["http://127.0.0.1:48001"]' "$SOT_STATE_DIR/config.yaml"
rg -F "  notes_dir: \"$test_root/library/public\"" "$SOT_STATE_DIR/config.yaml"
"$test_root/.build/notediscovery.sh" | rg -F 'already running: http://127.0.0.1:48001/ (pid '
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

# The web launcher owns a NoteDiscovery process only when it starts one.
unset SOT_NOTES_URL
"$test_root/.build/web.sh" >"$test_base/combined.log" 2>&1 &
combined=$!
wait_for 48000
wait_for 42461
rg -F 'URL=http://127.0.0.1:48000/' "$PRJ_CACHE/run/notediscovery.env"
"$test_root/.build/web.sh" --stop
wait "$combined" 2>/dev/null || :
[ ! -e "$PRJ_CACHE/run/notediscovery.env" ]
printf '%s\n' 'web starts and stops its notes instance: passed'

"$test_root/.build/notediscovery.sh" >"$test_base/existing-notes.log" 2>&1 &
notes=$!
wait_for 48000
"$test_root/.build/web.sh" >"$test_base/existing-web.log" 2>&1 &
combined=$!
wait_for 42461
"$test_root/.build/web.sh" --stop
wait "$combined" 2>/dev/null || :
wait_for 48000
"$test_root/.build/notediscovery.sh" --stop
wait "$notes" 2>/dev/null || :
printf '%s\n' 'web preserves an existing notes instance: passed'

"$test_root/.build/web.sh" >"$test_base/killed-web.log" 2>&1 &
combined=$!
wait_for 48000
wait_for 42461
kill -KILL "$combined"
wait "$combined" 2>/dev/null || :
"$test_root/.build/web.sh" --stop
if [ -e "$PRJ_CACHE/run/notediscovery.env" ]; then
  printf '%s\n' 'notes registry survived web launcher SIGKILL and --stop' >&2
  exit 1
fi
printf '%s\n' 'web stop cleans up notes after launcher SIGKILL: passed'

if NOTEDISCOVERY_SRC="$test_base/missing" "$test_root/.build/web.sh" >"$test_base/failed-notes.log" 2>&1; then
  printf '%s\n' 'web unexpectedly started without NoteDiscovery' >&2
  exit 1
fi
rg -F 'web: NoteDiscovery failed to start' "$test_base/failed-notes.log"
printf '%s\n' 'notes startup failure is reported: passed'
