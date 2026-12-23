#!/usr/bin/env bash
# Collect engine test results with environment diagnostics, commit them, and
# push so they can be analysed from any machine. One command, no copy-paste:
#
#   ./build/collect-test-results.sh [--gate]
#
# With --gate the full regression gate (build/test.sh --all: every tests/*.sh
# suite plus cargo test --workspace --locked) is also run and its per-suite
# results are captured in the same report.
#
# The report lands in test-results/<stamp>.md (and test-results/latest.md),
# committed and pushed on its own so an unclean working tree never blocks it.

set -u
export PATH="$HOME/.cargo/bin:$PATH"

run_gate=false
run_export=true
for option in "$@"; do
  case ${option} in
  --gate) run_gate=true ;;
  --export) run_export=true ;;
  --no-export) run_export=false ;;
  -h | --help)
    printf '%s\n' 'Usage: ./build/collect-test-results.sh [--gate] [--export | --no-export]' \
      'Collect engine test results with environment diagnostics, commit them, and' \
      'push so they can be analysed from any machine. --gate also runs the full' \
      'regression gate (build/test.sh --all) and records its per-suite results.' \
      'Export and push are the default; --no-export only writes the report file.'
    exit 0
    ;;
  *)
    printf 'collect-test-results: unknown option %s\n' "${option}" >&2
    exit 2
    ;;
  esac
done

results_dir="test-results"
stamp="$(date -u +%Y%m%dT%H%M%SZ)"
report="$results_dir/$stamp.md"
raw="$results_dir/.raw-$stamp.log"
mkdir -p "$results_dir"

# ── Environment ──────────────────────────────────────────────────────────────
probe_dir="${TMPDIR:-/tmp}"
exec_probe="$probe_dir/.sot-exec-probe-$$"
printf '#!/bin/sh\necho exec-probe-ok\n' > "$exec_probe"
chmod +x "$exec_probe"
if exec_out="$("$exec_probe" 2>&1)"; then
  exec_result="OK ($exec_out)"
else
  exec_result="FAILED ($exec_out)"
fi
rm -f "$exec_probe"
touch "$probe_dir/.sot-clock-a-$$" "$probe_dir/.sot-clock-b-$$"
clock_a="$(stat -c '%y' "$probe_dir/.sot-clock-a-$$" 2>/dev/null)"
clock_b="$(stat -c '%y' "$probe_dir/.sot-clock-b-$$" 2>/dev/null)"
rm -f "$probe_dir/.sot-clock-a-$$" "$probe_dir/.sot-clock-b-$$"

{
  echo "# Engine test results — $stamp"
  echo
  echo "## Environment"
  echo '```'
  echo "hostname:  $(hostname)"
  echo "uname:     $(uname -a)"
  echo "rustc:     $(rustc --version 2>&1)"
  echo "cargo:     $(cargo --version 2>&1)"
  echo "git head:  $(git rev-parse --short HEAD 2>&1)"
  echo "git status:"
  git status --short | head -30
  echo "git index health (owner:group mode path):"
  stat -c '%U:%G %a %n' .git .git/index .git/HEAD 2>&1 | sed 's/^/  /'
  stat -c '%U:%G %a %n' .git/index.lock 2>/dev/null | sed 's/^/  /'
  echo "TMPDIR:    [${TMPDIR:-}]"
  echo "temp dir:  $probe_dir"
  df -T "$probe_dir" 2>&1 | tail -2
  echo "mount opts: $(findmnt -no OPTIONS "$probe_dir" 2>/dev/null || echo 'findmnt unavailable')"
  echo "exec probe in temp dir: $exec_result"
  echo "clock stamps of two immediate touches:"
  echo "  $clock_a"
  echo "  $clock_b"
  for tool in bwrap unshare git python3 nix; do
    printf '%-9s %s\n' "$tool:" "$(command -v "$tool" 2>/dev/null || echo MISSING)"
  done
  echo '```'
} > "$report"

# ── Syscall probe: replicate the exact opens the failing tests make ──────────
{
  echo
  echo "## Syscall probe (python3 os.open = open(2))"
  echo '```'
} >> "$report"
python3 - >> "$report" 2>&1 <<'PYPROBE'
import errno, os, stat, subprocess, sys

print("python:", sys.version.split()[0])
for name in ("O_PATH", "O_NOFOLLOW", "O_DIRECTORY", "O_CLOEXEC", "O_NONBLOCK"):
    print(f"  {name} = {oct(getattr(os, name))} ({hex(getattr(os, name))})")

base = os.environ.get("TMPDIR") or "/tmp"
root = os.path.join(base, "sot-probe")
os.makedirs(root, exist_ok=True)
d = os.path.join(root, "state_root")
os.makedirs(d, exist_ok=True)
print(f"\nprobe dir: {d}")

combos = [
    ("O_RDONLY", os.O_RDONLY),
    ("O_RDONLY|O_DIRECTORY|O_CLOEXEC", os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC),
    ("O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC", os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC),
    ("O_RDONLY|O_PATH|O_NOFOLLOW", os.O_RDONLY | os.O_PATH | os.O_NOFOLLOW),
    ("O_RDONLY|O_PATH|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC", os.O_RDONLY | os.O_PATH | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC),
]
for name, flags in combos:
    try:
        fd = os.open(d, flags)
        print(f"  dir  {name}: OK (fd={fd})")
        os.close(fd)
    except OSError as e:
        print(f"  dir  {name}: errno {e.errno} ({errno.errorcode.get(e.errno)}) {e.strerror}")

link = os.path.join(root, "alias")
if not os.path.lexists(link):
    os.symlink(d, link)
try:
    fd = os.open(link, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    print(f"  symlink O_NOFOLLOW: UNEXPECTEDLY OK (fd={fd})")
    os.close(fd)
except OSError as e:
    print(f"  symlink O_NOFOLLOW: errno {e.errno} ({errno.errorcode.get(e.errno)}) — expected ELOOP(40)")

stub = os.path.join(root, "empty-stub")
with open(stub, "wb"):
    pass
os.chmod(stub, 0o700)
try:
    subprocess.run([stub], check=True)
    print("  exec empty 0700 stub: UNEXPECTEDLY OK")
except OSError as e:
    print(f"  exec empty 0700 stub: errno {e.errno} ({errno.errorcode.get(e.errno)}) {e.strerror}")
except subprocess.CalledProcessError as e:
    print(f"  exec empty 0700 stub: ran but exited {e.returncode}")

# Mount-id ancestry walk (mirrors verify-public-archive.py's ensure_output_parent_outside)
def mount_id(fd):
    with open(f"/proc/self/fdinfo/{fd}") as fh:
        for line in fh:
            if line.startswith("mnt_id:"):
                return int(line.split(":", 1)[1].strip())
    return None

print(f"\nmount ancestry walk from {d}:")
current = os.open(d, os.O_RDONLY | os.O_DIRECTORY)
try:
    while True:
        st = os.fstat(current)
        mid = mount_id(current)
        print(f"  dev={st.st_dev} ino={st.st_ino} mnt_id={mid}")
        parent = os.open(b"..", os.O_RDONLY | os.O_DIRECTORY, dir_fd=current)
        pst = os.fstat(parent)
        pmid = mount_id(parent)
        if pmid != mid:
            print(f"  -> BOUNDARY: parent mnt_id={pmid} differs (this is what the verifier rejects)")
        if (pst.st_dev, pst.st_ino) == (st.st_dev, st.st_ino):
            print("  -> reached root")
            os.close(parent)
            break
        os.close(current)
        current = parent
finally:
    os.close(current)
PYPROBE
echo '```' >> "$report"

# ── Build (the broker tests resolve mcp-relay from the target dir) ───────────
{
  echo
  echo "## Build (cargo build -p engine --bins)"
  echo '```'
} >> "$report"
cargo build -p engine --bins >> "$report" 2>&1
echo '```' >> "$report"

# ── Tests, run A: as invoked ─────────────────────────────────────────────────
echo "run A: cargo test -p engine --lib (TMPDIR=${TMPDIR:-/tmp}) ..."
cargo test -p engine --lib > "$raw" 2>&1
rc_a=$?

{
  echo
  echo "## Run A summary (rc=$rc_a, TMPDIR=${TMPDIR:-/tmp})"
  echo '```'
  grep -E "^test result:|^failures:$" -A50 "$raw" | sed -n '1,60p'
  echo '```'
  echo
  echo "## Run A panicked assertions"
  echo '```'
  grep -B2 -A6 "panicked at" "$raw" | head -160
  echo '```'
} >> "$report"

# ── Tests, run B: only if run A failed — same suite, TMPDIR inside the repo ──
rc_b="skipped (run A passed)"
if [ "$rc_a" -ne 0 ]; then
  run_b_dir="$PWD/target/tmp-run"
  mkdir -p "$run_b_dir"
  raw_b="$results_dir/.raw-b-$stamp.log"
  echo "run B: same suite with TMPDIR=$run_b_dir ..."
  TMPDIR="$run_b_dir" cargo test -p engine --lib > "$raw_b" 2>&1
  rc_b=$?
  {
    echo
    echo "## Run B summary (rc=$rc_b, TMPDIR=$run_b_dir)"
    echo '```'
    grep -E "^test result:|^failures:$" -A50 "$raw_b" | sed -n '1,60p'
    echo '```'
    echo
    echo "## Run B panicked assertions"
    echo '```'
    grep -B2 -A6 "panicked at" "$raw_b" | head -120
    echo '```'
  } >> "$report"
  rm -f "$raw_b"
fi

# -- Full regression gate (optional): build/test.sh --all -------------------
rc_gate="skipped (use --gate)"
if [ "$run_gate" = true ]; then
  echo "run C: ./build/test.sh --all ..."
  raw_gate="$results_dir/.raw-gate-$stamp.log"
  if PRJ_ROOT="${PRJ_ROOT:-$PWD}" ./build/test.sh --all --no-export > "$raw_gate" 2>&1; then
    rc_gate=0
  else
    rc_gate=$?
  fi
  {
    echo
    echo "## Run C: full regression gate (build/test.sh --all) -- rc=$rc_gate"
    echo '```'
    grep -E ": passed$|: FAILED$|^test result:" "$raw_gate" | sed -n '1,150p'
    echo '```'
    if [ "$rc_gate" -ne 0 ]; then
      echo
      echo "## Run C failures (suite output)"
      echo '```'
      sed -n '/FAILED/,$p' "$raw_gate" | sed -n '1,200p'
      echo '```'
    fi
  } >> "$report"
  rm -f "$raw_gate"
fi

{
  echo
  echo "## Run A full output"
  echo '```'
  cat "$raw"
  echo '```'
} >> "$report"
rm -f "$raw"
cp "$report" "$results_dir/latest.md"

# ── Commit and push only the report ──────────────────────────────────────────
if [ "$run_export" = true ]; then
  git add "$report" "$results_dir/latest.md"
  if [ "$run_gate" = true ]; then
    git commit -m "test results: $stamp (engine lib; run B: $rc_b; gate: rc=$rc_gate)"
  else
    git commit -m "test results: $stamp (engine lib; run B: $rc_b)"
  fi
  if git push; then
    echo "pushed $report"
  else
    echo "push rejected; rebasing on the remote and retrying"
    if git pull --rebase --autostash && git push; then
      echo "pushed $report after rebase"
    else
      echo "could not push; run: git pull --rebase --autostash && git push"
      exit 1
    fi
  fi
else
  echo "report written (not exported): $report"
fi
echo "report: $report"
