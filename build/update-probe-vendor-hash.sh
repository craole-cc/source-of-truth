#!/usr/bin/env bash
# Refresh the pinned Cargo vendor hash in build/basic-memory-probes.nix.
#
# fetchCargoVendor is a fixed-output derivation, so its hash must be
# written in the expression. After a dependency change the build fails
# with a mismatch error naming the correct hash; this script performs
# that round-trip automatically: build, extract `got:`, rewrite the
# pin, rebuild to confirm. Run it from anywhere inside the checkout.
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
probes_nix="${repo_root}/build/basic-memory-probes.nix"
system=$(nix eval --raw --impure --expr builtins.currentSystem)
target=".#checks.${system}.basic-memory-offline-mcp-probe"

cd "${repo_root}"

build_probes() {
  nix build "${target}" --no-link
}

printf 'Building %s ...\n' "${target}"
if build_output=$(build_probes 2>&1); then
  printf '%s\n' 'Vendor hash already matches; nothing to pin.'
  exit 0
fi

got=$(printf '%s\n' "${build_output}" \
  | grep -o 'got:[[:space:]]*sha256-[A-Za-z0-9+/=]*' \
  | head -n 1 \
  | awk '{print $2}' || true)
if [[ -z "${got}" ]]; then
  printf '%s\n' "${build_output}" >&2
  printf 'Build failed without a vendor hash mismatch; %s left unchanged.\n' "${probes_nix}" >&2
  exit 1
fi

sed -i "s|hash = \"sha256-[^\"]*\";|hash = \"${got}\";|" "${probes_nix}"
if ! grep -q "hash = \"${got}\";" "${probes_nix}"; then
  printf 'Failed to pin %s in %s.\n' "${got}" "${probes_nix}" >&2
  exit 1
fi
printf 'Pinned %s in %s; rebuilding to confirm ...\n' "${got}" "${probes_nix}"
build_probes
printf '%s\n' 'Done: vendor hash refreshed and build confirmed.'
