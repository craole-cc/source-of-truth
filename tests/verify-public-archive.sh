#!/bin/sh
#DOC Verify public archive trees against pinned Git blobs
set -eu

root=$(mktemp -d)
cleanup() {
  chmod -R u+w "${root}" 2>/dev/null || true
  rm -rf "${root}"
}
trap cleanup EXIT HUP INT TERM

script="$(dirname "$0")/../build/verify-public-archive.py"
repo="${root}/external repository"
vault_path=':(glob) dir/library tree'
vault_pathspec=":(literal)${vault_path}"
vault="${repo}/${vault_path}"
mkdir -p "${vault}/public" "${vault}/internal" "${vault}/private"

write_fixture() {
  printf '%s\n' "$2" >"$1"
}

write_markdown() {
  printf '%s\n' '---' "permalink: $3" '---' '' "$2" >"$1"
}

verify() {
  commit=$1
  source_root=$2
  mirror_root=$3
  shift 3
  python3 "${script}" "${repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" "$@"
}

expect_failure() {
  if "$@" >"${root}/failure.out" 2>&1; then
    printf '%s\n' 'Expected public archive verifier failure' >&2
    exit 1
  fi
}

run_sha_fixture() {
  format=$1
  fixture_repo="${root}/repo-${format}"
  fixture_vault="${fixture_repo}/${vault_path}"
  mkdir -p "${fixture_vault}/public" "${fixture_vault}/internal" "${fixture_vault}/private"
  if ! git -C "${fixture_repo}" init -q --object-format="${format}" 2>"${root}/init-${format}.err"; then
    if [ "${format}" = sha256 ]; then
      printf '%s\n' 'sha256 Git objects unavailable; skipped sha256 fixture'
      return
    fi
    cat "${root}/init-${format}.err" >&2
    exit 1
  fi

  : >"${fixture_vault}/public/.gitattributes"
  write_markdown "${fixture_vault}/public/space name.md" 'space fixture' 'synthetic/space-name'
  write_markdown "${fixture_vault}/public/line
break.md" 'newline fixture' 'synthetic/line-break'
  write_markdown "${fixture_vault}/public/-leading.md" 'leading dash fixture' 'synthetic/leading'
  write_markdown "${fixture_vault}/public/colon:name.md" 'colon fixture' 'synthetic/colon'
  write_markdown "${fixture_vault}/public/café.md" 'unicode fixture' 'synthetic/unicode'
  write_markdown "${fixture_vault}/public/alternate.MARKDOWN" 'markdown fixture' 'synthetic/alternate'
  printf '%s\n' '---' 'title: Supported' '---' '' 'Supported body' >"${fixture_vault}/public/supported.md"
  write_fixture "${fixture_vault}/public/asset.bin" 'binary fixture'
  write_markdown "${fixture_vault}/public/executable.md" 'executable fixture' 'synthetic/executable'
  chmod 0755 "${fixture_vault}/public/executable.md"
  write_fixture "${fixture_vault}/internal/internal.md" 'internal marker'
  write_fixture "${fixture_vault}/private/private.md" 'private marker'
  git -C "${fixture_repo}" add .
  git -C "${fixture_repo}" -c user.name='Archive Test' -c user.email=archive@example.invalid commit -qm 'Synthetic archive fixture'
  commit=$(git -C "${fixture_repo}" rev-parse HEAD)

  run_root="${root}/run-${format}"
  source_root="${run_root}/source/library"
  mirror_root="${run_root}/mirror/library"
  mkdir -p "${source_root}" "${mirror_root}"
  git -C "${fixture_repo}" archive --format=tar --prefix=public/ --output="${root}/archive-${format}.tar" \
    "${commit}:${vault_path}/public"
  tar -xf "${root}/archive-${format}.tar" -C "${source_root}"
  tar -xf "${root}/archive-${format}.tar" -C "${mirror_root}"
  python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}"

  # A supported note may gain only its path-derived permalink and lose one final LF.
  printf '%s\n' '---' 'title: Supported' 'permalink: sot-fixtures/public/supported' '---' '' 'Supported body' \
    >"${mirror_root}/public/supported.md"
  python3 - "${mirror_root}/public/supported.md" <<'PY'
from pathlib import Path
import sys
path = Path(sys.argv[1])
path.write_bytes(path.read_bytes().rstrip(b'\n'))
PY
  python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" --prepared-shape
  # Prepared Markdown bytes may differ, but cannot exceed the configured read limits.
  python3 - "${mirror_root}/public/alternate.MARKDOWN" <<'PY'
from pathlib import Path
import sys
Path(sys.argv[1]).write_bytes(b'x' * 65)
PY
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" \
    --prepared-shape --max-file-bytes 64
  rg -F 'prepared Markdown exceeds the per-file byte limit' "${root}/failure.out" >/dev/null
  cp "${source_root}/public/alternate.MARKDOWN" "${mirror_root}/public/alternate.MARKDOWN"
  python3 - "${script}" "${root}" <<'PY'
import importlib.util
import os
from pathlib import Path
import sys
import time
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('archive_check', sys.argv[1])
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
directory = Path(sys.argv[2]) / 'markdown-read-test'
source = directory / 'source'
mirror = directory / 'mirror'
(source / 'public').mkdir(parents=True, exist_ok=True)
(mirror / 'public').mkdir(parents=True, exist_ok=True)
first = source / 'public' / 'a.md'
prepared = mirror / 'public' / 'a.md'
first.write_bytes(b'---\ntitle: A\n---\n\nBody')
prepared.write_bytes(first.read_bytes())
shape = {(b'public/a.md', b'file')}
limits = {'total_bytes': 0, 'max_total_bytes': 10, 'max_file_bytes': 100}
try:
    module.read_prepared_markdown(source, mirror, shape, limits, time.monotonic() + 10, 100)
    raise AssertionError('aggregate Markdown limit was not enforced')
except module.VerificationError as error:
    assert 'total byte limit' in str(error), error

real_read = os.read
changed = False
def mutate_then_read(fd, size):
    global changed
    if not changed:
        changed = True
        first.write_bytes(b'changed during read')
    return real_read(fd, size)

limits = {'total_bytes': 0, 'max_total_bytes': 100, 'max_file_bytes': 100}
with patch.object(module.os, 'read', side_effect=mutate_then_read):
    try:
        module.read_prepared_markdown(source, mirror, shape, limits, time.monotonic() + 10, 100)
        raise AssertionError('changed Markdown was not rejected')
    except module.VerificationError as error:
        assert 'changed' in str(error), error
PY
  rm -r "${root}/markdown-read-test"
  printf '%s\n' 'Xinary fixture' >"${mirror_root}/public/asset.bin"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" --prepared-shape
  rg -F 'prepared non-Markdown file bytes differ' "${root}/failure.out" >/dev/null
  python3 - "${mirror_root}/public/asset.bin" <<'PY'
from pathlib import Path
import sys
Path(sys.argv[1]).write_bytes(b'x' * 65)
PY
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" \
    --prepared-shape --max-file-bytes 64
  rg -F 'prepared asset exceeds the per-file byte limit' "${root}/failure.out" >/dev/null
  cp "${source_root}/public/asset.bin" "${mirror_root}/public/asset.bin"
  source_total_bytes=$(
    python3 - "${source_root}" <<'PY'
import os
import sys
print(sum(os.stat(os.path.join(directory, name)).st_size
          for directory, _, files in os.walk(sys.argv[1]) for name in files))
PY
  )
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" \
    --prepared-shape --max-total-bytes "${source_total_bytes}"
  rg -F 'total byte limit' "${root}/failure.out" >/dev/null
  source_path_bytes=$(
    python3 - "${source_root}" <<'PY'
import os
import sys

root = os.fsencode(sys.argv[1])
total = 0
for directory, folders, files in os.walk(root):
    for name in folders + files:
        total += len(os.path.relpath(os.path.join(directory, name), root))
print(total)
PY
  )
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" \
    --prepared-shape --max-shape-path-bytes "${source_path_bytes}"
  rg -F 'aggregate path byte limit' "${root}/failure.out" >/dev/null
  mv "${mirror_root}/public/space name.md" "${mirror_root}/public/renamed.md"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" --prepared-shape
  mv "${mirror_root}/public/renamed.md" "${mirror_root}/public/space name.md"
  mkdir "${mirror_root}/public/extra-directory"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" --prepared-shape
  rmdir "${mirror_root}/public/extra-directory"
  ln -s "space name.md" "${mirror_root}/public/extra-link"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" --prepared-shape
  rm "${mirror_root}/public/extra-link"
  ln "${mirror_root}/public/space name.md" "${root}/outside-prepared-hardlink"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" --prepared-shape
  rm "${root}/outside-prepared-hardlink"
  rm "${mirror_root}/public/space name.md"
  mkdir "${mirror_root}/public/space name.md"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" --prepared-shape
  rmdir "${mirror_root}/public/space name.md"
  tar -xf "${root}/archive-${format}.tar" -C "${mirror_root}"

  # A replacement ref must not change the pinned commit or blob resolution.
  write_fixture "${fixture_vault}/public/space name.md" 'replacement-only content'
  git -C "${fixture_repo}" add "${vault_pathspec}/public/space name.md"
  git -C "${fixture_repo}" -c user.name='Archive Test' -c user.email=archive@example.invalid commit -qm 'Replacement tree'
  replacement_commit=$(git -C "${fixture_repo}" rev-parse HEAD)
  git -C "${fixture_repo}" replace "${commit}" "${replacement_commit}"
  GIT_NO_REPLACE_OBJECTS=0 python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" \
    "${source_root}" "${mirror_root}"
  git -C "${fixture_repo}" replace -d "${commit}" >/dev/null

  # A hard link could make the later source chmod change another path's mode.
  ln "${mirror_root}/public/space name.md" "${root}/outside-hardlink"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}"
  rm "${root}/outside-hardlink"

  printf '%s\n' 'tampered source' >"${source_root}/public/space name.md"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}"
  tar -xf "${root}/archive-${format}.tar" -C "${source_root}"

  rm "${mirror_root}/public/colon:name.md"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}"
  tar -xf "${root}/archive-${format}.tar" -C "${mirror_root}"

  write_fixture "${mirror_root}/public/extra.md" 'uncommitted extra'
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}"
  rm "${mirror_root}/public/extra.md"

  chmod 0644 "${source_root}/public/executable.md"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}"
  chmod 0755 "${source_root}/public/executable.md"

  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" \
    --max-entries 2
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" \
    --max-file-bytes 2
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" \
    --max-total-bytes 2

  mkdir -p "${root}/fake-bin"
  real_git=$(command -v git)
  cat >"${root}/fake-bin/git" <<EOF_GIT
#!/usr/bin/env python3
import os
import sys
import time
if "ls-tree" in sys.argv:
    time.sleep(1)
os.execv("${real_git}", ["${real_git}", *sys.argv[1:]])
EOF_GIT
  chmod 0700 "${root}/fake-bin/git"
  if PATH="${root}/fake-bin:${PATH}" python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" \
    "${source_root}" "${mirror_root}" --timeout-seconds 0.1 >"${root}/timeout.out" 2>&1; then
    printf '%s\n' 'Expected public archive timeout failure' >&2
    exit 1
  fi
  rg -F 'exceeded the verification time limit' "${root}/timeout.out" >/dev/null

  # A symlinked public subtree is rejected through descriptor-relative opens.
  mv "${source_root}/public" "${source_root}/public.saved"
  ln -s "${mirror_root}/public" "${source_root}/public"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}"
  rm "${source_root}/public"
  mv "${source_root}/public.saved" "${source_root}/public"

  # Git symlinks and gitlinks are rejected before either extracted tree is trusted.
  ln -s 'space name.md' "${fixture_vault}/public/link.md"
  git -C "${fixture_repo}" add "${vault_pathspec}/public/link.md"
  git -C "${fixture_repo}" -c user.name='Archive Test' -c user.email=archive@example.invalid commit -qm 'Add public symlink'
  symlink_commit=$(git -C "${fixture_repo}" rev-parse HEAD)
  expect_failure python3 "${script}" "${fixture_repo}" "${symlink_commit}" "${vault_path}" "${source_root}" "${mirror_root}"
  git -C "${fixture_repo}" rm -q "${vault_pathspec}/public/link.md"
  git -C "${fixture_repo}" -c user.name='Archive Test' -c user.email=archive@example.invalid commit -qm 'Remove public symlink'

  oid_length=40
  [ "${format}" = sha256 ] && oid_length=64
  gitlink_oid=$(python3 -c 'import sys; print("a" * int(sys.argv[1]))' "${oid_length}")
  git -C "${fixture_repo}" update-index --add --cacheinfo "160000,${gitlink_oid},${vault_path}/public/gitlink"
  git -C "${fixture_repo}" -c user.name='Archive Test' -c user.email=archive@example.invalid commit -qm 'Add public gitlink'
  gitlink_commit=$(git -C "${fixture_repo}" rev-parse HEAD)
  expect_failure python3 "${script}" "${fixture_repo}" "${gitlink_commit}" "${vault_path}" "${source_root}" "${mirror_root}"

  printf '%s fixture: passed\n' "${format}"
}

run_sha_fixture sha1
run_sha_fixture sha256

root_repo="${root}/repo-root-vault"
mkdir -p "${root_repo}/public" "${root_repo}/internal" "${root_repo}/private"
git -C "${root_repo}" init -q
write_fixture "${root_repo}/public/root.md" 'repository-root vault fixture'
git -C "${root_repo}" add .
git -C "${root_repo}" -c user.name='Archive Test' -c user.email=archive@example.invalid commit -qm 'Root vault fixture'
root_commit=$(git -C "${root_repo}" rev-parse HEAD)
root_source="${root}/root-run/source/library"
root_mirror="${root}/root-run/mirror/library"
mkdir -p "${root_source}" "${root_mirror}"
git -C "${root_repo}" archive --format=tar --prefix=public/ --output="${root}/root-archive.tar" "${root_commit}:public"
tar -xf "${root}/root-archive.tar" -C "${root_source}"
tar -xf "${root}/root-archive.tar" -C "${root_mirror}"
python3 "${script}" "${root_repo}" "${root_commit}" . "${root_source}" "${root_mirror}"
printf '%s\n' 'repository-root vault path: passed'
