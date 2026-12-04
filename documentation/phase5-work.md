# Phase 5 Work Tracking

This file tracks the current implementation sequence and evidence. The
[roadmap](../ROADMAP.md#phase-5-rules-and-skills-core) remains the source of acceptance criteria. Update this record as
work is completed; do not mark acceptance from a partial check.

| Step | Status | Evidence Or Next Action |
| --- | --- | --- |
| Layout and migration | Partial | The migration fixture, tracked-file collision and relative-link examples, and isolated refresh trial are recorded in [baseline](baseline.md). General conflict and reference handling and owner vault migration remain open. |
| Public/private content safety | Partial | Bounded resolved-companion checks catch exact full bodies and excerpts of at least 160 bytes; false positives and arbitrary private text or secrets require review. |
| Rule delivery and enforcement | Partial | Scoped selection and the ninth Rust trial are recorded in the baseline. Cross-agent delivery and remaining mechanical checks are open. |
| Skill bundle validation and broker delivery | Implemented, acceptance open | Bundle validation and snapshot-pinned broker wire tests are in the repository. Real client sidecar delivery remains unverified. |
| Public-only standalone mirror | Tested, identity open | Synthetic and real Basic Memory trials are recorded in the baseline. Extracted public files are checked against pinned Git blobs, and the prepared mirror's paths and types are checked against the pristine source before serving index preparation; [one real synthetic fixture](baseline.md#prepared-public-mirror-shape-check) passed this new check. Prepared mirror content normalization remains unchecked; define and test a narrow contract using the [observed samples](baseline.md#basic-memory-normalization-samples). Broker dispatch supports an internally validated fixed snapshot; MCP child setup accepts a constructed command. Standalone public broker and agent isolation remain open. Scope and command-builder drafts were withheld after review: mount order can hide state, parent binds can undo masks, external vaults need separate masks, and lexical paths do not establish safe mounts. [Runtime namespace probes](baseline.md#basic-memory-runtime-namespace-probe) indexed a synthetic note without a host-root bind. A repeatable [descriptor probe](baseline.md#descriptor-backed-mount-probe) pinned a renamed synthetic directory and demonstrated a bind alias on this host. The [design proposal](public-broker-design.md#mount-alias-investigation) identifies assumptions and tests for a restricted topology model; descriptor identity, alias handling, runtime closure, and the serving boundary remain open. Same-user access is not an identity boundary. |
| Skill materialization | Implemented, acceptance open | Synthetic broker materialization, bounded MCP request and cleanup tests, CLI build, `.check`, and shell suites pass. Strict `map_err_ignore` Clippy is blocked by two existing procedural-macro diagnostics. Native client activation remains unverified. |
| Owner skill proposals | In progress | Seven private drafts and their review matrix remain outside the vault. Their recorded historical source and body hashes were checked; similarly named entries in the separate corpus have different hashes and remain distinct provenance records. Rights, sidecars, adaptation, and owner review remain open in the private packet. |
| Lifecycle, identity and secrets | Partial | Proposed requirements are in [skills](skills.md). Runtime enforcement and real-skill behavior are not established. |
| Cross-agent acceptance | Open | Pi discovered a materialized synthetic skill and read its sidecar; Hermes and Codex model attempts timed out. See the baseline. Verify the same skill across clients and establish a real public-only boundary before claiming private companion isolation. |

Phase 4's fresh-machine test and Known-Good State remain open and are not part of this work. Do not access TheOracle
for that test until the owner directs it.
