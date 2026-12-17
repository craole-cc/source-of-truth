---
id: procedure-vault-migration
type: procedure
title: Migrate an Existing Vault
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Migrate an Existing Vault

The rules layout places entries under a visibility and an area. Existing external vaults are not migrated by SOT.
Their owner must review and move their contents before validating them with the new schema.

This is the generic manual procedure for owners who choose to migrate a vault themselves. It is not the CCKI
migration plan. CCKI was adopted through the CLI and has a `sot-backup/` directory. A separate app instance validated
the current vault on 2026-12-13. Do not repeat adoption or use the steps below on CCKI.

1. Back up the vault, including untracked files, and check `git status` in its Git repository. Record its current
   commit. Resolve or separately preserve existing changes before starting; a Git commit does not include untracked
   files.

2. Within each of `public/`, `internal/`, and `private/`, create `memory/`, `rules/`, and `skills/`. Keep each entry
   in its existing visibility: moving a private or internal entry into `public/` exposes it to public interfaces.

3. Move the six existing type directories (`facts`, `preferences`, `decisions`, `projects`, `people`, and `procedures`)
   and any other memory entries into that visibility's `memory/` directory. For example, move
   `internal/facts/example.md` to `internal/memory/facts/example.md`. Review conflicts rather than overwriting files;
   use `git mv` for tracked files and preserve untracked entries explicitly. Check each destination before moving;
   do not force a move over an existing file. Decide how to preserve both entries when names collide, and review their
   IDs and references after choosing distinct names. Plain `mv` can overwrite a destination, including for untracked
   files.

4. Keep public templates under `public/_templates/`; they are not memory entries and should not be moved into
   `memory/`. Review any other templates, attachments, links, or integrations that refer to the old paths. Update
   references where needed, preserving their visibility and checking that no private content enters `public/`.
   The validator treats Markdown outside `public/_templates/` as entries, except under the vault root's `.meta/`;
   other Markdown templates must satisfy the entry schema or be kept outside the vault. Public symlinks are rejected.

5. From the SOT checkout inside `nix develop`, validate the external vault using its absolute path:

   ```sh
   cargo run -p xtask --bin validate-vault -- --vault-root /absolute/path/to/vault
   ```

   Resolve reported errors, review `git diff` and `git status` in the vault repository, and commit the intended
   changes there. The validator checks frontmatter and visibility flags — directories are organization, not
placement rules — and it is not a complete secrets scanner.

6. Refresh the SOT index after the vault commit and check a known moved entry through the broker. Restart the app, then
   check the public view and search through NoteDiscovery. In an isolated trial, NoteDiscovery's existing search index
   did not find a note moved externally until restart; refreshing the SOT index alone did not establish that the public
   search index was rebuilt. A moved note's path can change its Basic Memory identifier; update consumers that use
   explicit paths. Relative links can also change meaning when their source moves: check each link from its new
   location and update it when necessary. The validator does not establish that links resolve.

The SOT `build/vault-commit.sh` helper validates and commits changed public notes in the selected vault
(`SOT_VAULT_ROOT`, the selected config, or the checkout's `notes/` by default) using that vault's own Git
repository; it never pushes. Push only when you intend to publish its contents to that remote.
