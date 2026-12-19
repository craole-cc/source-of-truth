---
id: rule-sot-scripting
type: rule
title: Source of Truth scripting
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [rust, rules, scripting]
scope: {projects: [source-of-truth]}
summary: No project Python; automation is Rust-driven.
always: false
version: 1
---

This is a Rust project. Do not write, add, run, or depend on Python in the project's own code, including one-off
helper scripts, data munging, and throwaway checks.

New automation is Rust-driven: use the `xtask` crate (`cargo run -p xtask --bin <command>`), `build.rs`, a `[[bin]]` or example
target, or tests. The `xtask` crate and any other tooling crate follow the same Rust rules as the rest of the
workspace.

Existing POSIX `build/*.sh` runners stay as thin launchers; do not add logic to them.

Third-party Python the project deploys as-is (NoteDiscovery and `NOTEDISCOVERY_PYTHON`) is not ours to port.

If an existing file, document, or CI step references a project Python script, treat that as a defect to port to Rust,
not a tool to run. If a Rust replacement for a required check does not exist yet, report that the check could not run
and propose or implement the port; do not fall back to Python.
