#!/bin/sh
# Check the real sandbox with a synthetic vault and project-local state.
set -eu
repo=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd -P)
fixture=$(mktemp -d)
mkdir -p "${repo}/.local"
state=$(mktemp -d "${repo}/.local/sandbox-test.XXXXXXXX")
cleanup() {
  chmod -R u+w "${state}" 2>/dev/null || :
  rm -rf "${state}" "${fixture}"
}
trap cleanup EXIT HUP INT TERM
mkdir -p "${fixture}/vault"
printf 'committed synthetic entry\n' >"${fixture}/vault/entry.md"
git -C "${fixture}/vault" init -q
git -C "${fixture}/vault" add entry.md
git -C "${fixture}/vault" -c user.name=test -c user.email=test@example.invalid commit -qm fixture
cat >"${fixture}/basic-memory" <<EOF
#!/bin/sh
set -eu
test ! -e '${fixture}/vault/entry.md'
test ! -e '${repo}/Cargo.toml'
if [ "\${1-}" = project ] && [ "\${2-}" = add ]; then
  test -f "\$4/entry.md"
  case "\${BASIC_MEMORY_CONFIG_DIR}" in
    */serve-config)
      if (printf changed >>"\$4/entry.md") 2>/dev/null; then exit 1; fi
      ;;
  esac
fi
if [ "\${1-}" = mcp ]; then printf 'sandbox-ok\\n'; fi
EOF
chmod +x "${fixture}/basic-memory"
sh "${repo}/build/agent-mirror.sh" --vault-root "${fixture}/vault" "${state}" "${fixture}/basic-memory" >"${fixture}/output"
launcher=$(find "${state}" -name serve-mcp.sh -type f -print)
[ -n "${launcher}" ]
result=$(sh "${launcher}")
[ "${result}" = sandbox-ok ]
seed=$(dirname -- "${launcher}")/model-cache
printf 'reused cache\n' >"${seed}/cache-marker"
sh "${repo}/build/agent-mirror.sh" --vault-root "${fixture}/vault" "${state}" "${fixture}/basic-memory" "${seed}" >"${fixture}/second-output"
find "${state}" -name cache-marker -type f >"${fixture}/cache-markers"
marker_count=$(wc -l <"${fixture}/cache-markers")
test "${marker_count}" -eq 2
printf '%s\n' 'Project-local sandbox isolation passed.'
