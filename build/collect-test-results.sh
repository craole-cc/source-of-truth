#!/usr/bin/env bash
# Collect engine test results with environment diagnostics, commit them, and
# push so they can be analysed from any machine. One command, no copy-paste:
#
#   ./build/collect-test-results.sh [--gate]
#
# With --gate the full regression gate (xtask run-tests --all: every registered
# suite plus cargo test --workspace --locked) is run once instead of the
# engine-only runs below (run C already includes the engine lib tests), and
# its per-suite results are captured in the same report.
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
      'push so they can be analysed from any machine. --gate runs the full' \
      'regression gate (xtask run-tests --all) once, replacing the engine-only' \
      'runs, and records its per-suite results.' \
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
  for tool in bwrap unshare git nix; do
    printf '%-9s %s\n' "$tool:" "$(command -v "$tool" 2>/dev/null || echo MISSING)"
  done
  echo '```'
} > "$report"

# ── Syscall probe: replicate the exact opens the failing tests make ──────────
{
  echo
  echo "## Syscall probe (shell open(2))"
  echo '```'
  probe_dir="${TMPDIR:-/tmp}/sot-probe-$$"
  mkdir -p "${probe_dir}/state_root" 2>/dev/null || true
  if ( exec 3<"${probe_dir}/state_root" ) 2>/dev/null; then
    echo "open(2) on a directory via exec 3<dir succeeds"
  else
    echo "open(2) on a directory via exec 3<dir FAILED"
  fi
  ls -ld "${probe_dir}/state_root" 2>&1 || true
  rmdir "${probe_dir}/state_root" "${probe_dir}" 2>/dev/null || true
  echo '```'
} >> "$report"

echo '```' >> "$report"

# ── Build (the broker tests resolve mcp-relay from the target dir) ───────────
{
  echo
  echo "## Build (cargo build -p engine --bins)"
  echo '```'
} >> "$report"
cargo build -p engine --bins >> "$report" 2>&1
echo '```' >> "$report"

# ── Tests, run A/B (engine-only mode). Under --gate these are skipped:
#    run C (xtask run-tests --all) already includes the engine lib tests,
#    so running them here too only duplicated minutes — and a flaky run A
#    dragged run B along. The A/B TMPDIR pair remains for the default
#    engine-only collection above. ───────────────────────────────────────
rc_b="skipped (run A passed)"
if [ "$run_gate" = true ]; then
  rc_a="skipped (--gate)"
  rc_b="skipped (--gate)"
  echo "runs A/B skipped (--gate: engine tests run once, in run C)"
  : > "$raw"
else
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

  # ── Tests, run B: only if run A failed — same suite, TMPDIR in repo ──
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
fi

# -- Full regression gate (optional): xtask run-tests --all -----------------
rc_gate="skipped (use --gate)"
if [ "$run_gate" = true ]; then
  echo "run C: xtask run-tests --all ..."
  raw_gate="$results_dir/.raw-gate-$stamp.log"
  if cargo run -q --locked --manifest-path "${PRJ_ROOT:-$PWD}/Cargo.toml" -p xtask --bin run-tests -- --all --no-export > "$raw_gate" 2>&1; then
    rc_gate=0
  else
    rc_gate=$?
  fi
  {
    echo
    echo "## Run C: full regression gate (xtask run-tests --all) -- rc=$rc_gate"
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

if [ -s "$raw" ]; then
  {
    echo
    echo "## Run A full output"
    echo '```'
    cat "$raw"
    echo '```'
  } >> "$report"
fi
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
