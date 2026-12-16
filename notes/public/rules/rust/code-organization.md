---
id: rule-rust-code-organization
type: rule
title: Rust code organization
created: 2026-12-01
modified: 2026-12-14
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Separate code by responsibility, data, and operations.
always: false
version: 2
---

The `tasks/` reference crate lives outside this repo.

The `tasks/` crate is the owner's reference implementation for how M2M code
should be organized and written. Follow these conventions in new work.
Adapt existing code when working in that area; do not reformat or restructure
unrelated features merely to make them match.

Use feature folders and small files with concrete responsibilities.
The task crate separates `model/`, `error/`, and `store/`; its store separates
operation sequencing (`core.rs`), encoding and validation (`record.rs`), and
filesystem mechanics (`files.rs`). Keep `lib.rs` and module entry points
focused on wiring. Split a file when it contains distinct responsibilities,
rather than at an arbitrary line count. Name files for what they own.
Keep functions that implement one operation together, and avoid speculative
abstractions.

Name modules for their responsibilities instead of repeating the enclosing crate's name. For a command-line crate,
use a `commands` module when it owns command handling; separate argument parsing from command execution when each has
its own substantial responsibility. Keep the entry point focused on orchestration.

Put workspace defaults, shared environment overrides, and shared path resolution in `configuration`. Keep the operations
that use those values in their owning crate. For example, `configuration` resolves the runtime directory and defines
registry filenames. `controller` opens the lock, reads and writes the registries, and manages child processes.

Use a request type for caller-entered data. The store assigns system-owned
fields such as schema version, initial state, and creation time. Put field
validation with the model and apply it to both new and decoded records.

Store methods sequence the operation. File helpers own filesystem mechanics;
record helpers own serialization and decoding. Framework adapters translate
arguments or forms into requests and call the same crate operations.

Keep reusable crates independent of CLI, web, model providers, and agent
runtimes. Declare versions in workspace dependencies and inherit them in members.

`tools/` (`tools`) provides reusable research operations. Its optional
`runtime` feature enables the shared AI harness and its Rig dependencies.
