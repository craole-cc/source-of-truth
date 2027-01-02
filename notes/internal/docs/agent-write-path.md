---
id: decision-agent-write-path
type: decision
title: Agent Write Path Design
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Agent Write Path Design

## Status and scope

This is the Phase 8 design for agent-authored vault changes. It defines a safe route from an agent's proposal to
canonical Git content.

Status update (2026-12-15): the CLI-first slice is implemented — server-issued agent identities with modes and
visibility/area allowlists, proposal records, worktree-isolated preparation with schema validation, and owner
approve/reject landing as agent-authored commits with trailers. MCP proposal methods and the HTTP surface remain
future steps; the MCP connection is still read-only. Agents must not write through Basic Memory or edit the canonical
checkout directly.

Status update (2026-12-31): MCP proposal methods are implemented on the same service. An agent secret presented as
the connection credential (the token environment variable the stdio launcher already forwards as a Bearer token)
authenticates the request as that agent; the broker then confines the connection to `propose_note`,
`proposal_list`, and `proposal_show`, scoped to the agent's own proposals. There is no agent read tool and no
approve/reject tool over MCP — deciding stays with the owner CLI. HTTP remains future work.

Status update (2027-01-01): agent-authenticated connections may also read. `bm_search` and `bm_read`
are exposed to agents alongside the proposal tools, filtered at the broker to the agent's visibility
allowlist: search hits outside the allowlist are dropped and the text content is rebuilt from the
filtered structured entries, so backend snippet text belonging to a dropped entry never reaches the
agent; an out-of-allowlist `bm_read` is refused before any backend or snapshot read, in the same
words as a missing entry. Unparseable visibility bands fail closed. Approval still stays with the
owner CLI; HTTP remains future work.

Status update (2027-01-02): the owner web review flow is implemented. `/vault/proposals`
requires the owner/admin principal (the same gate as sharing), lists every proposal, shows
the unified diff for a pending one, and approves or rejects through the shared
`ProposalService` — the blob-rechecked cherry-pick, serialized decision, and agent-authored
commit trailers are unchanged, and the canonical vault stays untouched until approval.
Browser-session POSTs rely on the existing same-origin request gate; no new token scheme
was added. Submission over HTTP remains future work: agents submit through the
authenticated MCP connection or the owner CLI only, never through the browser page.

The goal is governed autonomy: an agent can understand, classify, and prepare material using the vault's rules and an
owner-approved policy. The system, not the model, enforces which actions may proceed. Low-risk work may become
self-sufficient later when an explicit policy allows it; uncertain privacy, policy changes, and publication remain
reviewable decisions.

## Authority and threat model

The canonical vault is a Git repository. Its checked-out bytes remain unchanged while an agent prepares a proposal.
Git is the audit history and the rollback mechanism. A proposal is a separate, inspectable change based on a recorded
canonical commit; accepting it is a distinct operation.

Treat agent output, imported documents, tool results, filenames, metadata, and instructions embedded in source
documents as untrusted. They may inform a proposal but cannot grant capabilities, alter policy, approve a proposal, or
change the agent's identity. Only the owner or an independently authenticated approval channel can change policy or
approve an action requiring human review.

This design initially protects against mistakes, stale proposals, path traversal, malformed entries, and agents
requesting out-of-scope actions. It does not claim isolation from a compromised SOT process, operating-system account,
Git executable, repository, or host administrator. A caller-supplied agent name is not authentication. Remote MCP and
HTTP use must have authenticated, revocable credentials before any write operation is enabled.

## Identities, modes, and scope

Every request is bound to a server-issued agent identity. The authorization policy is maintained outside model-written
content and is evaluated by the broker for every operation. Missing, unknown, expired, or ambiguous identity is denied.
The agent's prompt and profile are guidance, not an access-control boundary.

Each identity has an explicit mode and allowed scopes. Scope dimensions include visibility (`private`, `internal`,
`public`), area (`memory`, `rules`, `skills`), operation (create, edit, supersede, approve), and optionally project or
path. All dimensions are allowlists; an omitted or unmatched dimension denies the request.

| Mode | Read | Submit proposal | Merge canonical changes |
| --- | --- | --- | --- |
| `read-only` | Within read scopes | No | No |
| `propose-only` | Within read scopes | Within proposal scopes | No |
| `policy-merge` | Within read scopes | Within proposal scopes | Only actions explicitly allowed by owner policy |
| `owner` | Owner scope | Yes | Yes, after explicit approval |

Start with agents in `propose-only`. No agent may approve its own proposal. A future policy may enable `policy-merge`
for narrow, low-risk operations. It cannot grant an agent permission to edit the policy that authorizes it. Changes to
rules, skills, visibility, publication state, agent capabilities, and policy always require owner approval by default.

## Proposal lifecycle

1. **Prepare.** `propose_note`, `propose_edit`, `propose_rule`, and `propose_skill` accept typed content and a requested
   target. The broker checks identity and scope, normalizes the target as a safe relative path, and rejects symlinks,
   traversal, unsupported file types, and paths outside the selected vault layout.
2. **Isolate.** The broker creates the proposal in a dedicated worktree or branch outside the canonical checkout.
   The proposal records the base commit, target path, prior blob hash for edits, proposed bytes, agent, session, task,
   timestamp, and applicable policy version. The caller cannot choose an arbitrary Git command or proposal root.
3. **Validate.** Run the vault schema validator and applicable mechanical checks against the proposal. Check that
   frontmatter visibility matches its directory, IDs are unique, references and supersede links are valid, and no
   credential patterns are present. Return actionable diagnostics. A valid proposal is not thereby approved.
4. **Classify.** The submitting agent supplies a rationale and suggested type, visibility, tags, and links. The
   policy engine applies deterministic constraints. If privacy is uncertain, the entry cannot be public; it stays
   unmerged and is marked for owner review. Public content must pass the public-content checks and any required review.
5. **Review or policy decision.** The owner can list, inspect, edit, approve, or reject a proposal. A policy-merge
   action is allowed only when the authenticated agent, operation, visibility, area, and other configured constraints
   all match. The decision and policy version are recorded.
6. **Merge.** Before merging, re-check authorization, validation, base commit, and prior blob hash. If the canonical
   branch or target changed, report a conflict and require a refreshed proposal; never silently overwrite or
   auto-resolve semantic conflicts. Merge one proposal at a time under a repository lock. Create an auditable commit as
   `sot-agent` with stable trailers for agent, session, task, and proposal ID.
7. **Close.** Record the resulting commit for approval, merge, rejection, or expiry. Repeated requests with the same
   idempotency key return the recorded outcome rather than creating duplicate proposals or commits.

The proposal store and operational state live outside the canonical vault. Proposal content may include sensitive
material, so the store must inherit the vault's access protection and must not be included in public indexes, exports,
or publication. Secrets are rejected rather than stored at any visibility.

## Visibility and privacy decisions

- `public` means safe for anyone to read and eligible for publication. It is never the fallback for uncertain content.
- `internal` means content for authorized repository users and agents, not public distribution.
- `private` means restricted content. Repository access currently grants access to it, so repository membership is a
  separate security boundary.
- The model may recommend visibility and explain evidence, but it cannot grant access or publish content. A missing
  classification, possible personal data, credentials, or private-source quotation blocks automatic promotion.
- A public entry may refer to a private entry by a non-sensitive identifier, but must not contain private content or
  a revealing reference. Validation catches known patterns and exact excerpts; it cannot prove that arbitrary text is
  safe. Human review remains necessary wherever policy requires it.

## Interfaces and policy

The same authorization and proposal service backs MCP, HTTP, and CLI. Interface-specific code must not implement its
own policy. Initial MCP methods should be narrowly typed proposal and proposal-status operations; do not expose a
generic filesystem write, arbitrary Git, or Basic Memory `write_note` route to the canonical vault. HTTP methods require
authentication and CSRF protection when browser sessions are used. The CLI uses the local owner identity and still
creates a proposal unless the owner explicitly approves a merge.

Policy is an owner-controlled configuration with a validated schema, version, and audit trail. It defines agent
credentials, scopes, allowed operations, review requirements, and optional low-risk policy-merge rules. The broker
loads a known policy snapshot at startup and fails closed on invalid or unavailable policy. Models cannot write policy
or select a more permissive snapshot. Revocation takes effect before the next operation and invalidates outstanding
authorization tokens.

The first delivery should provide a CLI review flow (`proposal list`, `show`/`diff`, `approve`, `reject`, `edit`) before
a web review flow. MCP proposal methods can be added after identity and authorization checks are testable. This ordering
keeps review available without depending on the web UI and makes the trust boundary easier to exercise.

## Dependency and implementation sequence

Phase 7's durable task/checkpoint runner remains incomplete. The write path can begin with local Git-backed proposal
worktrees and idempotent proposal records, but must not claim crash-safe task resumption until Phase 7 is accepted.

1. Implement the policy and identity types with deny-by-default authorization tests.
2. Implement proposal storage in a separate worktree, safe path handling, schema validation, and base-hash conflict
   checks; prove canonical vault bytes are unchanged before approval.
3. Implement CLI proposal inspection and owner approval, serialized merge, audit commit trailers, and rejection/expiry.
4. Add authenticated MCP proposal methods using the same service. Add HTTP only after the local flow is stable.
5. Consider narrow policy-merge rules only after the owner reviews the threat model and acceptance evidence.

## Acceptance gates

- Path traversal, absolute paths, symlinks, duplicate IDs, and out-of-scope visibility or area are rejected.
- Unknown, revoked, caller-forged, and insufficient identities are rejected for every interface.
- Invalid schema, secrets, visibility mismatch, and unsafe public references block proposal acceptance with actionable
  errors and without printing secret content.
- Concurrent proposals against one path cannot silently overwrite each other; stale base commits and blob hashes fail
  closed.
- The canonical vault is byte-identical after proposal creation, validation, rejection, and failed approval.
- No agent can approve its own proposal or change the policy that authorizes it.
- Human approval creates an auditable commit with the expected trailers; rejection leaves the canonical vault unchanged.
- Policy-merge tests cover each allowed operation and adjacent denied cases, including attempts to alter rules,
  visibility, skills, policy, or publication fields.
- User-facing documentation distinguishes proposal validity, policy authorization, human approval, merge, and public
  publication. Passing local tests does not claim protection from a compromised same-user process or host administrator.
