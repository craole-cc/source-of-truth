---
id: procedure-cache-state-migration
type: procedure
title: Project cache and state migration strategy
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Project cache and state migration strategy

Status: proposed. The paths and behavior described as targets below are not implemented yet.

## Goal and layout

Keep project-local runtime files under one ignored directory, with short, descriptive paths:

```text
.cache/
  bin/             project commands
  run/             locks and process registries
  vault/           private broker, launcher, mirrors, and indexes
  notediscovery/   private NoteDiscovery configuration and plugins
```

The canonical vault remains in its selected Git repository. `.cache/vault` is broker state, not the canonical vault.
Some files in `.cache/notediscovery` can contain credentials or a session secret. Consequently, deleting the whole
cache can reset authentication and disconnect clients; document this prominently wherever cache cleanup is suggested.
Keep `.cache` ignored and excluded from packaging and public mounts. Never commit or print its secrets.

## Default paths and overrides

- Default vault state to `<checkout>/.cache/vault` and NoteDiscovery state to `<checkout>/.cache/notediscovery`.
  Resolve both relative to the actual checkout root, independently of the process working directory and `HOME`.
- Preserve `SOT_VAULT_STATE_DIR` and `SOT_STATE_DIR` as explicit overrides, including their existing relative-path
  semantics. Preserve `PRJ_CACHE` for its existing runtime purpose; do not silently reinterpret it as either state
  override. Existing Docker state overrides must continue to work.
- Today, vault selection also honors an absolute `XDG_STATE_HOME` and reuses a legacy home state directory. Treat the
  switch away from those implicit locations as a compatibility migration, not as permission to discard their contents.
  An explicit override always wins, and no migration runs for it. Document how to retain an existing location with an
  override. Identify previous locations using the old selection rules, including the checkout identity.
- The standalone NoteDiscovery runner and the Rust-managed server must resolve the same default and honor the same
  override. Review the separate service log location in `build/web.sh` and the sandbox fixture using `.local` so the
  intended checkout layout is consistent. Do not relocate unrelated user-level `.local/bin` tools.

## Migration and compatibility

1. Detect existing old and new state before creating or modifying either. If only the old state exists, migrate using
   an owner-only temporary destination and publish only after validating the copy. Preserve credentials, plugins,
   ownership markers, and permissions without printing file contents. Do not follow symlinks or copy special files.
   Handle cross-filesystem moves without relying on rename across devices. Keep the source until the new state has
   been verified, and make an interrupted migration safe to retry.
2. If both locations contain state, do not overwrite, merge, delete, or guess which is authoritative. Report the
   conflict with paths and recovery instructions; allow the owner to select an existing location with an override.
   Distinguish an empty newly created directory from initialized state. Coordinate migration with running instances
   using the relevant locks; fail safely if exclusive access cannot be established.
3. A vault generation and its launcher can contain absolute paths. Do not assume a copied mirror is usable: rebuild
   or reprepare it at the destination and verify its snapshot and broker before switching over. Preserve any
   non-rebuildable state and access grants only after validating their ownership and intended scope.
4. Existing client configurations name the old `mcp-client`, and its socket is derived from its state directory.
   Provide a compatibility launcher at the verified old path that forwards to the new broker, or explicitly migrate
   each managed client with the existing conflict and concurrent-edit protections. The compatibility path must remain
   available across restarts until clients have been migrated; never overwrite an unrecognized launcher or client
   entry. Verify initialization, tool discovery, and a read through both old and new paths. Document manual recovery
   for clients that cannot be migrated automatically and for an override pointing to the old directory.
5. For NoteDiscovery, preserve the existing environment file and plugins, including authentication settings and
   session secret. Regenerate derived configuration with destination paths after migration. Never log values. If a
   safe copy or validation fails, leave the old state intact and fail with an actionable error rather than starting
   with reset authentication.

Do not delete old state automatically. Explain when it is safe to remove it after verifying clients and authentication;
the compatibility launcher may still require the old directory. If reliable automatic migration cannot meet these
conditions, leave existing installs on their old paths and provide an explicit, documented migration instead of
silently switching them.

## Boundaries and implementation

Allow NoteDiscovery state and plugins inside the checkout only under the intended ignored cache location, while still
rejecting paths inside the canonical vault or Git metadata and protecting against symlink escapes. Continue to allow
safe external overrides. Validate resolved paths before creating or changing permissions on directories; check again
after creation where necessary. Review both the Rust server and standalone runner so they enforce the same boundary.
Preserve private directory and file permissions and avoid weakening public-mount or broker sandbox isolation.

Implement in small, reviewable steps: shared path selection and boundary validation; migration and compatibility;
then documentation and removal of obsolete project-local defaults. Update `documentation/agent-access.md`,
`documentation/notediscovery.md`, relevant presentation material, and any cleanup guidance to describe the actual
implemented behavior. Historical handoffs should remain historical rather than being rewritten as current guidance.

## Verification and acceptance

Use isolated synthetic checkouts, vaults, home directories, credentials, and client configurations. Never use the
owner's live state as a test fixture. Cover:

- Fresh checkout defaults, explicit overrides, absolute and relative XDG settings, missing `HOME`, and multiple
  checkouts; existing Docker overrides and both NoteDiscovery launch routes.
- Old-only, new-only, both-present and interrupted migration; lock contention, permission errors, symlinks, special
  files, cross-filesystem copy, and retries. Confirm failure leaves the original state and credentials usable.
- Preserved authentication and plugins, regenerated paths, private permissions, repository and vault boundary checks,
  and no secret values in diagnostics. Verify an authenticated restart using synthetic credentials.
- Existing managed client configurations and an already configured old launcher across restart and migration, including
  conflicts and concurrent edits. Exercise real MCP initialization, tool discovery, and a read through the broker.
- Vault sandbox isolation, snapshot refresh, service startup, process registry and lock behavior, and cleanup behavior.

Run applicable builds, behavior tests, formatting and Clippy in the declared environment. Respect the repository's
prohibition on running project Python scripts: where a required live probe has no Rust replacement, port it or report
the missing check rather than running it. Record exact commands and results, and describe any remaining manual client
migration or compatibility limitation before calling the work complete.
