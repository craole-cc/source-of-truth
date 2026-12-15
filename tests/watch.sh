#!/bin/sh
#DOC Verify source changes restart the local app through the watcher.
# shellcheck disable=SC1107

set -eu
source_root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
test_base=$(mktemp -d)
trap 'rm -rf "${test_base}"' EXIT HUP INT TERM
test_root="${test_base}/project"

mkdir -p \
	"${test_root}/build scripts" \
	"${test_root}/interfaces" \
	"${test_root}/configuration" \
	"${test_root}/controller/engine" \
	"${test_root}/macros" \
	"${test_root}/assets/styles" \
	"${test_base}/bin" \
	"${test_root}/build"

cp \
	"${source_root}/build/serve.sh" \
	"${source_root}/build/web.sh" \
	"${source_root}/build/notediscovery.sh" \
	"${source_root}/build/watch.sh" "${test_root}/build scripts/"

cp "${source_root}/build/toolchain.sh" "${test_root}/build/toolchain.sh"

cp \
	"${source_root}/Cargo.toml" \
	"${source_root}/Cargo.lock" \
	"${test_root}/"

CARGO_TARGET_DIR="${test_base}/target" cargo build --quiet --locked --manifest-path "${source_root}/Cargo.toml" -p sot-xtask --bin watch-test-fixture

WATCH_FIXTURE="${test_base}/target/debug/watch-test-fixture"
export WATCH_FIXTURE

printf '%s\n' 'initial' >"${test_root}/controller/engine/test.rs"
printf '%s\n' 'body { color: black; }' >"${test_root}/assets/styles/test.css"
cat >"${test_base}/bin/cargo" <<'SH'
#!/bin/sh
mkdir -p "$PRJ_CACHE/run"
case " $* " in
  *" --bin toolchain "*) printf '%s\n' "${PRJ_ROOT}/content"; exit 0 ;;
  *" --stop "*)
    [ ! -f "$PRJ_CACHE/run/web.env" ] ||
			kill "$(
				awk -F= '$1 == "PID" {print $2}' "$PRJ_CACHE/run/web.env"
			)" 2>/dev/null || :
    exit 0 ;;
  *" --open "*) ;;
  *) printf '%s\n' 'watch: expected private app launch' >&2; exit 1 ;;
esac
"${WATCH_FIXTURE}" serve "$PORT" &
child=$!
trap 'kill "$child" 2>/dev/null || :;
wait "$child" 2>/dev/null || :;
rm -f "$PRJ_CACHE/run/web.env";
exit 0' TERM INT EXIT
printf 'PID=%s\n' "$$" >"$PRJ_CACHE/run/web.env"
wait "$child"
SH

chmod +x "${test_base}/bin/cargo"

PRJ_ROOT="${test_root}"
PRJ_SCRIPTS="${test_root}/build scripts"
PRJ_CACHE="${test_base}/cache"
PORT=42471
SOT_NOTES_URL=''
PATH="${test_base}/bin:${PATH}"
export PATH PRJ_ROOT PRJ_SCRIPTS PRJ_CACHE PORT SOT_NOTES_URL

cleanup() {
	[ -z "${watcher:-}" ] || kill "${watcher}" 2>/dev/null || :
	"${PRJ_SCRIPTS}/web.sh" --stop >/dev/null 2>&1 || :
	rm -rf "${test_base}"
}
trap cleanup EXIT HUP INT TERM
"${PRJ_SCRIPTS}/watch.sh" >"${test_base}/watch.log" 2>&1 &
watcher=$!
count=0
while
	[ ! -f "${PRJ_CACHE}/run/web.env" ] ||
		! "${WATCH_FIXTURE}" check "${PORT}" >/dev/null 2>&1
do
	count=$((count + 1))
	if
		[ "${count}" -gt 100 ] ||
			! kill -0 "${watcher}" 2>/dev/null
	then
		cat "${test_base}/watch.log" >&2
		exit 1
	fi
	sleep 0.1
done

restart_after_change() {
	first_pid=$(awk -F= '$1 == "PID" {print $2}' "${PRJ_CACHE}/run/web.env")
	printf '%s\n' "$2" >>"${test_root}/$1"
	count=0
	while :; do
		next_pid=$(
			awk -F= '$1 == "PID" {print $2}' "${PRJ_CACHE}/run/web.env" 2>/dev/null || :
		)
		if
			[ -n "${next_pid}" ] &&
				[ "${next_pid}" != "${first_pid}" ] &&
				"${WATCH_FIXTURE}" check "${PORT}" >/dev/null 2>&1
		then
			break
		fi

		count=$((count + 1))
		if
			[ "${count}" -gt 150 ] ||
				! kill -0 "${watcher}" 2>/dev/null
		then
			cat "${test_base}/watch.log" >&2
			exit 1
		fi
		sleep 0.1
	done
}
restart_after_change controller/engine/test.rs 'changed'
restart_after_change assets/styles/test.css 'body { color: green; }'
kill -TERM "${watcher}"
wait "${watcher}" 2>/dev/null || :
watcher=''
[ ! -f "${PRJ_CACHE}/run/web.env" ] || {
	printf '%s\n' 'watch: web registry remained after shutdown' >&2
	exit 1
}
printf '%s\n' \
	'controller and stylesheet changes restarted the local app; stopping the watcher stopped it: passed'
