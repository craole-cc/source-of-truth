---
id: decision-public-broker-design
type: decision
title: Standalone Public Broker Design Proposal
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Standalone Public Broker Design Proposal

## Status And Scope

This document records the original design for a standalone broker over a public-only Source of Truth snapshot. A
dedicated broker constructor now verifies a Git-backed public archive and owns a separate prepared session; synthetic
host tests and isolated clients exercise it. An opt-in Linux CLI can own this endpoint using explicitly supplied inputs;
the normal application does not start it automatically. It does not establish a per-agent or same-user identity
boundary. The sections below retain the design and investigation history; where they describe implementation status, use
the newer [Phase 5 work tracker](phase5-work.md) as the current record. See the
[operator guide](public-broker-operator.md) and [skill access requirements](skills.md).

The proposal covers source integrity, public scope enforcement, and the Basic Memory process boundary. It does not
modify the selected vault, authenticate remote agents, resolve secrets, or authorize writes. Agents may prepare
proposals; a human reviews and merges canonical vault changes.

## Trust Boundary

The first implementation target is a data-source boundary: a dedicated broker session indexes only entries from a
pinned Git `public/` tree. It must never reuse the owner's full-vault MCP session, current-launcher pointer, index, or
database. A separate public endpoint on the existing full-vault session is not a public-only broker.

This local design does not authenticate agents. A process running as the same operating-system user is not isolated
from that user's files or authority. File modes and a broker-side visibility check do not protect against deliberate
same-user changes, process inspection, or a compromised executable. Do not describe this as per-agent private-content
isolation or host-secret isolation. Per-agent identity and authorization remain future work under the roadmap.

Public tree filtering is narrower and testable: only committed regular files beneath the selected vault's `public/`
tree may be input to the public index. It does not establish that every public entry is free of sensitive information;
content review and secret scanning remain separate controls.

## Snapshot And Source Integrity

Mirror preparation pins one Git commit and derives the selected vault's `public/` tree from that commit. It records the
commit and public tree object ID, then enumerates a deterministic manifest of relative paths, Git modes, and blob
object IDs. Reject symlinks, gitlinks, submodules, and non-regular entries. Ignore untracked and working-tree files.
Materialize the pinned tree without changing the selected checkout.

Do not assume `git archive` is a byte-exact projection of a commit tree. Git archive attributes can omit paths with
`export-ignore` or substitute content with `export-subst`. Either materialize files from the enumerated tree and blob
objects directly, or compare the archive's complete path set and bytes with the Git-object manifest and reject any
attribute-driven omission or substitution. Include tracked `.gitattributes` cases in the fixture.

Treat files in the external run directory, including `snapshot.commit`, as mutable metadata. A commit-shaped string or
matching source and mirror path layout does not prove that the files came from that commit. The broker must validate
the source paths and bytes against the pinned Git tree and manifest. For exact-source reads, prefer reading the blob
from the pinned commit with Git plumbing; otherwise verify the returned bytes against the expected blob before
serving them. Verify the requested path is in the manifest and remains under `public/` on every request. Fail closed
on added, missing, changed, symlinked, or non-regular source entries.

Git object IDs identify the repository's content; this proposal makes no claim that the commit is signed, approved,
or authentic. Integrity checks establish correspondence to the selected commit, not human approval or provenance.
If the broker cannot access the object database or another trusted manifest source, describe its check as a local
consistency check and do not claim that it authenticates content to the commit.

The archive verifier can generate a canonical manifest with `--manifest-out` and recheck an untrusted manifest with
`--verify-manifest`, using the explicitly supplied repository, commit and vault path. Its checksum detects accidental
changes; complete comparison with Git supplies the content correspondence. Manifest output requires a non-bare
worktree, Linux proc mount metadata and an output parent outside the repository, Git metadata, source and mirror.
It rejects symlinked components and any mount boundary in the output ancestry. Callers must keep that ancestry stable
during the operation; the point-in-time checks cannot prevent a later same-user rename or remount. The broker does not
yet consume this manifest. Before using it for request scope, bind it to the verified generation and dedicated session.
The existing mirror helper offers `--public-only --public-manifest` as an opt-in preparation check. It generates the
manifest before Basic Memory preparation and rechecks it before serving. Failed runs retain their private run directory
for diagnosis; a replacement manifest is not deleted when its identity differs from the generated file.

## Basic Memory Mirror And Session

Keep two trees extracted from the same pinned public archive:

- `source/library/` is the pristine source for exact reads and is never passed to Basic Memory.
- `mirror/library/` is the disposable Basic Memory project. Preparation may apply only documented normalization.

Before and after preparation, compare the mirror with the manifest. Require the same relative paths and file types.
Document and test any permitted body normalization, such as Basic Memory's permalink addition; reject other changes if
they are outside that contract. The mirror is an index input, not the authority for exact-source bytes. A public-only
index can still contain misleading or modified public text if the mirror is tampered with, so report that limitation.

Use a fresh Basic Memory project, database, configuration, home, and cache for the public run. Do not point it at a
personal store or a full-vault project. Clear the inherited environment and pass only required variables. Disable
network access for the serving process. Model acquisition, if required during preparation, is a separate bounded
phase; it must not receive provider credentials or the pristine source tree as a writable path.

## Fixed Process Launch

Do not infer security properties by searching a shell launcher for expected text. A comment can contain that text
while the executed command mounts other paths. Avoid shell launcher files as the broker's authorization mechanism.

Build the serving process with a fixed argument vector in the broker: an explicitly selected Bubblewrap executable,
fixed mount and namespace arguments, an allowlisted environment, and the fixed Basic Memory stdio command for the
dedicated public project. Pass paths as individual arguments; do not interpolate them into shell source. The only
content bind is the prepared public mirror, mounted read-only. Use isolated writable state paths for Basic Memory.
The broker owns the `McpSession` created from this process and never attaches the owner's full-vault session.

This process construction is defense in depth, not a host security sandbox by itself. In particular, a read-only bind
of `/` still lets a process read host files. Do not claim that host secrets are hidden unless a minimal filesystem
view has been implemented and tested. The public broker also remains within the same-user trust boundary described
above.

### Mount Alias Investigation

One candidate for a restricted Linux launcher is to open each source directory without following symlinks, retain its
descriptor, and inspect its mount ID and `/proc/self/mountinfo` inside the same private mount namespace. The launcher
could compare filesystem-relative paths on supported filesystems, reject equal or ancestor-related runtime, vault,
checkout, mirror, and state roots, and pass the retained descriptors to Bubblewrap. It must also account for mounts
nested beneath each root and reject missing, ambiguous, malformed, or unsupported topology. Destination mounts must
not overlap in ways that hide an earlier mount. These are proposed checks, not implemented guarantees.

This approach depends on a stable private mount namespace and trusted filesystem types whose mount records accurately
represent ancestry. It also assumes trusted runtime contents and no same-user actor changing the directories or
process. Overlay, FUSE, network, and other filesystem views may expose the same content through different devices or
mount roots; different mount IDs do not prove separation. Mountinfo is a point-in-time view and opening descriptors,
reading topology, and later directory changes are not one atomic operation. Reject configurations whose filesystem
or mount behavior cannot be established; do not treat mountinfo alone as host-secret or agent isolation.

Before integration, the implementation owner should test a synthetic topology model against equal, ancestor,
descendant, bind-alias, nested-mount, escaped-path, malformed-record, and unsupported-filesystem cases. Real-kernel
fixtures should exercise descriptor inheritance and replacement, mount changes, and failure paths. A private
namespace probe demonstrated a synthetic bind alias on this host, but did not test a validator or prove these
assumptions; see [the baseline](baseline.md#descriptor-backed-mount-probe).

### Proposed Runtime Input And Descriptor Contract

The following is a design constraint for a future constructor, not an implemented validation or a supported launcher.
The operator supplies the selected Git repository and commit, the prepared public mirror, a fresh state directory, and
an explicitly provisioned runtime. The repository may be external to the checkout. None may be inferred from a client
request, a current-session pointer, or an inherited environment variable. The constructor must reject missing inputs,
unexpected file types, and paths whose identity or separation it cannot establish. A trusted operator is responsible for
the runtime's provenance and for selecting the public commit; object hashes alone establish neither trust nor approval.

The runtime must include the exact Bubblewrap executable, Basic Memory executable, interpreter, dynamic loader and
libraries, and any offline model and configuration needed by the fixed serving command. Its transitive executable,
symlink, library and data dependencies must resolve inside an explicitly enumerated read-only closure; a missing or
unaccounted dependency fails startup. A broad host directory or `/nix/store` is not automatically a safe closure:
its contents and aliases require review. Writable home, configuration, cache, database, temporary files and logs belong
to a fresh dedicated state root. Preparation and serving have separately defined permissions. Network and credentials
are absent from the serving environment. No currently tested portable closure has been established.

The constructor owns every opened source descriptor until launch succeeds or fails, records the identity and type of
the opened object, and verifies that the descriptors passed to the child are the intended objects immediately before
launch. It must manage close-on-exec and inheritance explicitly, pass only an enumerated set of descriptors, and close
them on every parent and child failure path. A descriptor number alone is not identity: it can be closed and reused.
The sandboxed serving process must not retain mount-source descriptors. Directory descriptors pin opened objects, not
their contents or mount topology; concurrent same-user mutations remain outside this local trust boundary.

The mount plan must be constructed in the namespace whose topology is checked, reject ambiguous aliases and nested
mounts outside the explicitly supported model, and reject overlapping destinations or ordering that hides an earlier
mount. Resolve and check all sources including the external repository, checkout, mirror, state and runtime. A
point-in-time check cannot prevent a concurrent actor from changing mounts or contents; the supported execution model
must state who controls those objects for the whole launch and session. Unsupported filesystems and topology fail
closed. Synthetic tests must cover source replacement, descriptor reuse, explicit inheritance and closure, aliases,
overlaps, nested mounts, malformed topology and canaries outside the intended view before a constructor can rely on this
contract.

## Public Scope On Every Request

Represent the scope as an explicit, immutable value such as `PublicOnly`, assigned only by the standalone public
broker constructor. Keep that scope in the request context and revalidate the associated snapshot on every request,
reconnect, and refresh. Do not infer visibility from a path, caller argument, project slug, launcher text, or a valid
commit marker.

Under `PublicOnly`:

- Search and ordinary reads use only the dedicated public Basic Memory session.
- Exact-source reads accept only manifest paths below `public/` and verify the pinned source bytes.
- Rule selection receives only the public tree; it cannot select internal or private rules.
- Skill selection, skill reads, and resource reads are limited to active public skills and their manifest-listed
  resources.
- Refresh creates another public-only generation and cannot widen the existing session. A stale pinned request fails
  and requires selection again.

Any validation failure, unexpected path, changed manifest, or missing public session fails closed. A public endpoint
must not accept a caller-selected visibility or silently fall back to the full-vault session.

## Ordered Test Gates

These are proposed acceptance gates. Passing fixtures establishes only the exercised local boundary; it does not
establish per-agent identity or host-secret isolation.

1. **Pinned export:** Use an external temporary Git fixture with public, internal, and private entries, an untracked
   public file, hidden files, symlinks, a gitlink, and `export-ignore`/`export-subst` attributes. Verify the manifest
   contains only committed regular public files with their Git object bytes, and the selected checkout remains
   unchanged.
2. **Object binding:** Change the external source copy, add or remove a path, alter the commit marker, or replace an
   entry with a symlink after preparation. Verify startup and exact reads reject changes or return bytes read directly
   from the pinned Git object. Include a same-user tamper case and state that this does not stop a user who can alter
   the broker process or repository itself.
3. **Mirror normalization:** Run the real Basic Memory preparation against the synthetic public fixture. Verify the
   path/type set remains equal to the manifest and only documented normalization occurs. Check the serving database,
   configuration, logs, cache, and run directory for synthetic internal/private canaries.
4. **Scope persistence:** Construct `PublicOnly`, then add internal/private trees, mutate the source, change the marker,
   and attempt ordinary reads, exact reads, rule selection, skill/resource reads, reconnect, and refresh. Every
   operation must remain public-only or fail closed.
5. **Process arguments:** Use a fake Bubblewrap executable to record argv and environment. Verify paths with spaces
   are separate arguments, no shell is invoked, no arbitrary launcher is read or executed, only the public mirror is
   mounted as project content, and the serving process has no inherited provider credentials or network access.
6. **Boundary wording:** Review the user-facing setup and acceptance report. It must distinguish public tree filtering
   from agent identity and same-user isolation, and must not claim that host secrets are hidden while the process can
   read the host filesystem.

The implementation owner should complete these gates before marking the standalone public broker accepted. Owner
approval is still required for any future per-agent identity design or change to the selected vault.
