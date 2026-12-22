#!/usr/bin/env bash
# Collect engine test results with environment diagnostics, commit them, and
# push so they can be analysed from any machine. One command, no copy-paste:
#
#   ./build/collect-test-results.sh
#
# The report lands in test-results/<stamp>.md (and test-results/latest.md),
# committed and pushed on its own so an unclean working tree never blocks it.

set -u
export PATH="$HOME/.cargo/bin:$PATH"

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

# ── Build (the broker tests resolve mcp-relay from the target dir) ───────────
{
  echo
  echo "## Build (cargo build -p engine --bins)"
  echo '```'
} >> "$report"
cargo build -p engine --bins >> "$report" 2>&1
echo '```' >> "$report"

# ── Tests ────────────────────────────────────────────────────────────────────
echo "running cargo test -p engine --lib ..."
cargo test -p engine --lib > "$raw" 2>&1
test_rc=$?

{
  echo
  echo "## Summary (rc=$test_rc)"
  echo '```'
  grep -E "^test result:|^failures:$" -A50 "$raw" | sed -n '1,60p'
  echo '```'
  echo
  echo "## Panicked assertions"
  echo '```'
  grep -B2 -A6 "panicked at" "$raw" | head -160
  echo '```'
  echo
  echo "## Full output"
  echo '```'
  cat "$raw"
  echo '```'
} >> "$report"
rm -f "$raw"
cp "$report" "$results_dir/latest.md"

# ── Commit and push only the report ──────────────────────────────────────────
git add "$report" "$results_dir/latest.md"
git commit -m "test results: $stamp (engine lib)"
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
echo "report: $report"
