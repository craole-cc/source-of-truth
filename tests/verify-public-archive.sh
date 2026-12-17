#!/bin/sh
#DOC Verify public archive trees against pinned Git blobs
set -eu
# Warm the public projection helper used when --public-paths is omitted.
cargo build --quiet -p content --bin public-files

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
  printf '%s\n' '---' "permalink: $3" "id: $3" 'type: note' 'visibility: public' '---' '' "$2" >"$1"
}

verify() {
  commit=$1
  source_root=$2
  mirror_root=$3
  shift 3
  python3 "${script}" "${repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" "$@"
}

verify_fixture() {
  fixture_repo=$1
  commit=$2
  source_root=$3
  mirror_root=$4
  shift 4
  python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" "$@"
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
  printf '%s\n' '---' 'title: Supported' 'id: supported-a' 'type: note' 'visibility: public' '---' '' 'Supported body' >"${fixture_vault}/public/supported.md"
  write_fixture "${fixture_vault}/public/asset.bin" 'binary fixture'
  mkdir -p "${fixture_vault}/public/skills/example/references" "${fixture_vault}/public/skills/standalone" "${fixture_vault}/public/rules"
  write_fixture "${fixture_vault}/public/skills/example/a.txt" 'first resource'
  write_fixture "${fixture_vault}/public/skills/example/b.txt" 'second resource'
  write_fixture "${fixture_vault}/public/skills/example/references/guide.txt" 'nested resource'
  write_markdown "${fixture_vault}/public/skills/example/SKILL.md" 'bundle fixture' 'synthetic/bundle'
  write_markdown "${fixture_vault}/public/skills/standalone.md" 'standalone fixture' 'synthetic/s'
  write_markdown "${fixture_vault}/public/skills/standalone/SKILL.md" 'bundle fixture' 'synthetic/b'
  write_fixture "${fixture_vault}/public/skills/standalone/sidecar.txt" 'standalone bundle sidecar'
  write_markdown "${fixture_vault}/public/rules/example.md" 'rule fixture' 'synthetic/rule'
  write_markdown "${fixture_vault}/public/executable.md" 'executable fixture' 'synthetic/executable'
  chmod 0755 "${fixture_vault}/public/executable.md"
  printf '%s\n' '---' 'title: Internal' '---' '' 'internal marker' >"${fixture_vault}/internal/internal.md"
  printf '%s\n' '---' 'title: Private' '---' '' 'private marker' >"${fixture_vault}/private/private.md"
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
  verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}"

  # The manifest is a canonical claim that must match trusted Git inputs; it is not itself an authority.
  manifest_path="${run_root}/public.manifest.json"
  status_before="${root}/status-before-${format}"
  status_after="${root}/status-after-${format}"
  git -C "${fixture_repo}" status --porcelain --untracked-files=all >"${status_before}"
  verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" --manifest-out "${manifest_path}"
  verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" --verify-manifest "${manifest_path}"
  entry_size=$(wc -c <"${source_root}/public/supported.md")
  sed 's/Supported body/Supported Body/' "${source_root}/public/supported.md" >"${run_root}/wrong-body.md"
  verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --verify-entry supported.md --verify-entry-size "${entry_size}" \
    <"${source_root}/public/supported.md"
  python3 - "${source_root}/public" "${run_root}" <<'PY'
import base64, json, pathlib, sys
root, output = map(pathlib.Path, sys.argv[1:])
records = [{"path": name, "data": base64.b64encode((root / name).read_bytes()).decode("ascii")}
           for name in ("supported.md", "asset.bin")]
(output / "batch.json").write_text(json.dumps(records), encoding="utf-8")
inventory = [{"path": name, "data": base64.b64encode((root / name).read_bytes()).decode("ascii")}
             for name in ("skills/example/a.txt", "skills/example/b.txt", "skills/example/references/guide.txt", "skills/example/SKILL.md", "rules/example.md", "skills/standalone.md", "skills/standalone/SKILL.md", "skills/standalone/sidecar.txt")]
(output / "inventory.json").write_text(json.dumps(inventory), encoding="utf-8")
(output / "incomplete.json").write_text(json.dumps(inventory[:-2]), encoding="utf-8")
(output / "missing-standalone-sidecar.json").write_text(json.dumps(inventory[:-1]), encoding="utf-8")
(output / "empty.json").write_text('[]', encoding="utf-8")
(output / "duplicate.json").write_text(json.dumps(records + [records[0]]), encoding="utf-8")
private = [{"path": "../private/private.md", "data": ""}]
(output / "private.json").write_text(json.dumps(private), encoding="utf-8")
(output / "duplicate-key.json").write_text('[{"path":"supported.md","path":"asset.bin","data":""}]', encoding="utf-8")
records[1]["data"] = base64.b64encode(b"tampered").decode("ascii")
(output / "bad-batch.json").write_text(json.dumps(records), encoding="utf-8")
PY
  batch_size=$(wc -c <"${run_root}/batch.json")
  verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --verify-batch-size "${batch_size}" <"${run_root}/batch.json"
  batch_size=$(wc -c <"${run_root}/inventory.json")
  verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --verify-batch-size "${batch_size}" \
    --verify-complete-prefix skills/ --verify-complete-prefix skills/example/ --verify-complete-prefix skills/standalone/ --verify-complete-prefix @standalone-skills --verify-complete-prefix rules/ <"${run_root}/inventory.json"
  batch_size=$(wc -c <"${run_root}/missing-standalone-sidecar.json")
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --verify-batch-size "${batch_size}" \
    --verify-complete-prefix skills/standalone/ --verify-complete-prefix @standalone-skills <"${run_root}/missing-standalone-sidecar.json"
  for incomplete in incomplete empty; do
    batch_size=$(wc -c <"${run_root}/${incomplete}.json")
    expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
      --verify-manifest "${manifest_path}" --verify-batch-size "${batch_size}" \
      --verify-complete-prefix skills/ --verify-complete-prefix skills/example/ --verify-complete-prefix skills/standalone/ --verify-complete-prefix @standalone-skills --verify-complete-prefix rules/ <"${run_root}/${incomplete}.json"
  done
  for bad_batch in duplicate duplicate-key private bad-batch; do
    batch_size=$(wc -c <"${run_root}/${bad_batch}.json")
    expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
      --verify-manifest "${manifest_path}" --verify-batch-size "${batch_size}" <"${run_root}/${bad_batch}.json"
  done
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --verify-entry missing.md --verify-entry-size "${entry_size}" \
    <"${source_root}/public/supported.md"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --verify-entry supported.md --verify-entry-size "${entry_size}" \
    <"${run_root}/wrong-body.md"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --verify-entry supported.md --verify-entry-size "$((entry_size - 1))" \
    <"${source_root}/public/supported.md"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --verify-entry supported.md --verify-entry-size "$((entry_size + 1))" \
    <"${source_root}/public/supported.md"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --verify-entry supported.md --verify-entry-size "${entry_size}" \
    --max-file-bytes "$((entry_size - 1))" <"${source_root}/public/supported.md"
  cp "${manifest_path}" "${run_root}/manifest-original.json"
  wrong_repo="${root}/wrong-repository-${format}"
  mkdir -p "${wrong_repo}"
  git -C "${wrong_repo}" init -q --object-format="${format}"
  GIT_DIR="${wrong_repo}/.git" \
    GIT_WORK_TREE="${wrong_repo}" \
    GIT_OBJECT_DIRECTORY="${wrong_repo}/.git/objects" \
    GIT_ALTERNATE_OBJECT_DIRECTORIES="${wrong_repo}/.git/objects" \
    GIT_CONFIG_COUNT=1 \
    GIT_CONFIG_KEY_0=core.repositoryformatversion \
    GIT_CONFIG_VALUE_0=999 \
    verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}"

  repo_subdirectory="${fixture_repo}/${vault_path}"
  expect_failure verify_fixture "${repo_subdirectory}" "${commit}" "${source_root}" "${mirror_root}" \
    --manifest-out "${fixture_repo}/manifest-from-subdirectory.json"
  fixture_repo="${root}/repo-${format}"
  [ ! -e "${fixture_repo}/manifest-from-subdirectory.json" ]
  trailing_repo="${root}/repository-ending-space-${format} "
  git clone --local -q "${fixture_repo}" "${trailing_repo}"
  expect_failure verify_fixture "${trailing_repo}/${vault_path}" "${commit}" "${source_root}" "${mirror_root}" \
    --manifest-out "${trailing_repo}/manifest-trailing-space-root.json"
  fixture_repo="${root}/repo-${format}"
  [ ! -e "${trailing_repo}/manifest-trailing-space-root.json" ]
  bare_repo="${root}/bare-repository-${format}"
  git clone --bare -q "${fixture_repo}" "${bare_repo}"
  expect_failure verify_fixture "${bare_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --manifest-out "${bare_repo}/manifest.json"
  fixture_repo="${root}/repo-${format}"
  [ ! -e "${bare_repo}/manifest.json" ]

  python3 - "${run_root}/manifest-original.json" "${run_root}" <<'PY'
import base64
import hashlib
import json
from pathlib import Path
import sys

original = json.loads(Path(sys.argv[1]).read_bytes())
output = Path(sys.argv[2])

def write_tampered(name, change):
    payload = json.loads(json.dumps(original["payload"]))
    change(payload)
    canonical = lambda value: (json.dumps(value, ensure_ascii=True, sort_keys=True, separators=(",", ":")) + "\n").encode("ascii")
    document = {"payload": payload, "sha256": hashlib.sha256(canonical(payload)).hexdigest()}
    (output / f"manifest-{name}.json").write_bytes(canonical(document))

write_tampered("commit", lambda payload: payload.__setitem__("commit", "0" * len(payload["commit"])))
write_tampered("tree", lambda payload: payload.__setitem__("public_tree_id", "0" * len(payload["public_tree_id"])))
write_tampered("vault", lambda payload: payload.__setitem__("vault_path", "different-vault"))
write_tampered("format", lambda payload: payload.__setitem__("object_format", "sha256" if payload["object_format"] == "sha1" else "sha1"))

def change_entry(name, field, value):
    write_tampered(name, lambda payload: payload["entries"][0].__setitem__(field, value))

change_entry("path", "path_base64", base64.b64encode(b"public/not-the-same-file").decode("ascii"))
change_entry("mode", "mode", "100755" if original["payload"]["entries"][0]["mode"] == "100644" else "100644")
change_entry("kind", "kind", "tree" if original["payload"]["entries"][0]["kind"] == "blob" else "blob")
change_entry("object", "object_id", "0" * len(original["payload"]["entries"][0]["object_id"]))
write_tampered("missing", lambda payload: payload["entries"].pop())
def append_extra(payload):
    entry = payload["entries"][-1].copy()
    entry["path_base64"] = base64.b64encode(b"public/zz-uncommitted-extra").decode("ascii")
    payload["entries"].append(entry)
    payload["entries"].sort(key=lambda item: base64.b64decode(item["path_base64"]))
write_tampered("extra", append_extra)
def append_entries(payload, count):
    for index in range(count):
        entry = payload["entries"][-1].copy()
        entry["path_base64"] = base64.b64encode(f"public/zz-limit-extra-{index}".encode()).decode("ascii")
        payload["entries"].append(entry)
    payload["entries"].sort(key=lambda item: base64.b64decode(item["path_base64"]))
write_tampered("entry-limit", lambda payload: append_entries(payload, 2))
write_tampered("entry-preflight", lambda payload: append_entries(payload, 5000))

entries_count = len(original["payload"]["entries"])
(output / "manifest-entry-count").write_text(str(entries_count), encoding="ascii")

duplicate = b'{"payload":{},"payload":{},"sha256":"' + b"0" * 64 + b'"}\n'
(output / "manifest-duplicate.json").write_bytes(duplicate)
PY
  for tampered in commit tree vault format path mode kind object missing extra duplicate; do
    expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
      --verify-manifest "${run_root}/manifest-${tampered}.json"
  done
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --max-manifest-bytes 1
  manifest_byte_count=$(wc -c <"${manifest_path}")
  read_limit=$((manifest_byte_count - 1))
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --max-manifest-bytes "${read_limit}"
  entry_count=$(cat "${run_root}/manifest-entry-count")
  tight_entry_limit=$((entry_count + 1))
  verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" --prepared-shape \
    --manifest-out "${run_root}/manifest-tight-limit.json" --max-entries "${tight_entry_limit}"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}" --max-entries "$((entry_count - 1))"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" --prepared-shape \
    --verify-manifest "${run_root}/manifest-entry-limit.json" --max-entries "${tight_entry_limit}"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" --prepared-shape \
    --verify-manifest "${run_root}/manifest-entry-preflight.json" --max-entries "${tight_entry_limit}"
  python3 - "${run_root}/manifest-oversized.json" "${run_root}/manifest-array-preflight.json" <<'PY_MANIFEST_BOUNDS'
from pathlib import Path
import sys
Path(sys.argv[1]).write_bytes(b" " * 1025)
Path(sys.argv[2]).write_bytes(b"{\"payload\":[" + b"0," * 5000 + b"0],\"sha256\":\"\"}\n")
PY_MANIFEST_BOUNDS
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${run_root}/manifest-oversized.json" --max-manifest-bytes 1024
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" --prepared-shape \
    --verify-manifest "${run_root}/manifest-array-preflight.json" --max-entries "${tight_entry_limit}"
  mkdir "${run_root}/manifest-input-directory"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${run_root}/manifest-input-directory"
  ln "${manifest_path}" "${run_root}/manifest-hardlink.json"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${run_root}/manifest-hardlink.json"
  rm "${run_root}/manifest-hardlink.json"
  mkfifo "${run_root}/manifest-fifo"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${run_root}/manifest-fifo"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --manifest-out "${run_root}/manifest-too-small.json" --max-manifest-bytes 1
  [ ! -e "${run_root}/manifest-too-small.json" ]
  for protected_output in \
    "${fixture_repo}/manifest-inside.json" \
    "${fixture_repo}/.git/manifest-inside.json" \
    "${source_root}/manifest-inside.json" \
    "${mirror_root}/manifest-inside.json"; do
    expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
      --manifest-out "${protected_output}"
    [ ! -e "${protected_output}" ]
  done
  python3 - "${script}" "${run_root}" "${fixture_repo}" "${source_root}" "${mirror_root}" <<'PY_MOUNT_BOUNDARY'
import importlib.util
import os
from pathlib import Path
import sys

script, run_root, repository, source_root, mirror_root = sys.argv[1:]
spec = importlib.util.spec_from_file_location("public_archive_verifier", script)
module = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = module
spec.loader.exec_module(module)
boundary = Path(run_root) / "simulated-mount-boundary"
boundary.mkdir()
out = boundary / "manifest.json"
real_mount_id = module.directory_mount_id

def synthetic_mount_id(fd):
    actual = os.readlink(f"/proc/self/fd/{fd}")
    return "output-mount" if actual == str(boundary) else "other-mount"

module.directory_mount_id = synthetic_mount_id
try:
    try:
        module.write_manifest(str(out), b"{}\n", [repository, source_root, mirror_root])
    except module.VerificationError as error:
        if "mount boundary" not in str(error):
            raise
    else:
        raise SystemExit("synthetic mount boundary was not rejected")
finally:
    module.directory_mount_id = real_mount_id
if out.exists():
    raise SystemExit("manifest was created despite synthetic mount boundary")
PY_MOUNT_BOUNDARY
  ln -s "${source_root}" "${run_root}/source-alias"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --manifest-out "${run_root}/source-alias/alias-manifest.json"
  [ ! -e "${source_root}/alias-manifest.json" ]

  printf '%s\n' 'manifest sentinel' >"${run_root}/manifest-existing.json"
  cp "${run_root}/manifest-existing.json" "${run_root}/manifest-existing.expected"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --manifest-out "${run_root}/manifest-existing.json"
  cmp "${run_root}/manifest-existing.json" "${run_root}/manifest-existing.expected"
  printf '%s\n' 'manifest symlink target' >"${run_root}/manifest-symlink-target"
  cp "${run_root}/manifest-symlink-target" "${run_root}/manifest-symlink.expected"
  ln -s "${run_root}/manifest-symlink-target" "${run_root}/manifest-symlink.json"
  expect_failure verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --manifest-out "${run_root}/manifest-symlink.json"
  cmp "${run_root}/manifest-symlink-target" "${run_root}/manifest-symlink.expected"
  git -C "${fixture_repo}" status --porcelain --untracked-files=all >"${status_after}"
  cmp "${status_before}" "${status_after}"

  # A supported note may gain only its path-derived permalink and lose one final LF.
  printf '%s\n' '---' 'title: Supported' 'id: supported-a' 'type: note' 'visibility: public' 'permalink: sot-fixtures/public/supported' '---' '' 'Supported body' \
    >"${mirror_root}/public/supported.md"
  python3 - "${mirror_root}/public/supported.md" <<'PY'
from pathlib import Path
import sys
path = Path(sys.argv[1])
path.write_bytes(path.read_bytes().rstrip(b'\n'))
PY
  python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" --prepared-shape
  # Prepared Markdown bytes may differ, but cannot exceed the configured read limits.
  file_limit=$(python3 - "${source_root}" <<'PY'
import os
import sys
print(max(os.stat(os.path.join(directory, name)).st_size
          for directory, _, files in os.walk(sys.argv[1]) for name in files))
PY
  )
  dd if=/dev/zero bs=1 count=$((file_limit + 1)) 2>/dev/null | tr '\0' 'x' >"${mirror_root}/public/alternate.MARKDOWN"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" \
    --prepared-shape --max-file-bytes "${file_limit}"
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

relative = Path('public/skills/sample/references/guide.md')
for base in (source, mirror):
    (base / relative).parent.mkdir(parents=True)
    (base / relative).write_bytes(b'---\n- opaque resource, not note metadata\n---\n\nBody\n')
shape = {(os.fsencode(relative), b'file')}
limits = {'total_bytes': 0, 'max_total_bytes': 1000, 'max_file_bytes': 500}
assert module.read_prepared_markdown(source, mirror, shape, limits, time.monotonic() + 10, 500, 'sot-public') == 1
(mirror / relative).write_bytes(b'changed resource')
limits['total_bytes'] = 0
try:
    module.read_prepared_markdown(source, mirror, shape, limits, time.monotonic() + 10, 500, 'sot-public')
    raise AssertionError('changed bundle resource was accepted')
except module.VerificationError as error:
    assert 'bundle resource changed' in str(error), error
PY
  rm -r "${root}/markdown-read-test"
  printf '%s\n' 'Xinary fixture' >"${mirror_root}/public/asset.bin"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" --prepared-shape
  rg -F 'prepared non-Markdown file bytes differ' "${root}/failure.out" >/dev/null
  dd if=/dev/zero bs=1 count=$((file_limit + 1)) 2>/dev/null | tr '\0' 'x' >"${mirror_root}/public/asset.bin"
  expect_failure python3 "${script}" "${fixture_repo}" "${commit}" "${vault_path}" "${source_root}" "${mirror_root}" \
    --prepared-shape --max-file-bytes "${file_limit}"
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
  printf '%s\n' '---' 'id: space-name' 'type: note' 'visibility: public' '---' '' 'replacement-only content' >"${fixture_vault}/public/space name.md"
  git -C "${fixture_repo}" add "${vault_pathspec}/public/space name.md"
  git -C "${fixture_repo}" -c user.name='Archive Test' -c user.email=archive@example.invalid commit -qm 'Replacement tree'
  replacement_commit=$(git -C "${fixture_repo}" rev-parse HEAD)
  git -C "${fixture_repo}" replace "${commit}" "${replacement_commit}"
  GIT_NO_REPLACE_OBJECTS=0 verify_fixture "${fixture_repo}" "${commit}" "${source_root}" "${mirror_root}" \
    --verify-manifest "${manifest_path}"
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
  rg -e 'exceeded (the verification|its) time limit' "${root}/timeout.out" >/dev/null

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
printf '%s\n' '---' 'id: root-a' 'type: note' 'visibility: public' '---' '' 'repository-root vault fixture' >"${root_repo}/public/root.md"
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
