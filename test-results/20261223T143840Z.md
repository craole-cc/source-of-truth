# Test results — 20261223T143840Z

## Command

`build/test.sh --all` on TheOracle (head 5839065)

## Summary (rc=1)

```
tests/agent-mirror.sh: passed
tests/check-error-exports.sh: passed
tests/check-rules-budget.sh: passed
tests/check-rust-entry-points.sh: passed
tests/check-rust-path-review.sh: passed
tests/check-rust-proc-macro.sh: passed
tests/check-rust-public-prelude.sh: passed
tests/dev-shell.sh: passed
tests/environment.sh: passed
tests/phase5-bundle-agent-trials.sh: passed
tests/prepare-public-generation.sh: passed
tests/public-mirror-content-contract.sh: passed
tests/serve.sh: FAILED
headless app starts private services and bootstraps its first browser: passed
browser opens without taking service ownership: passed
tests/vault-commit.sh: passed
tests/vault-local-state-sandbox.sh: passed
tests/vault-migration.sh: passed
tests/verify-public-archive.sh: passed
tests/watch.sh: passed
tests/web-service.sh: passed
test result: ok. 46 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 32 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.26s
test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 89 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.65s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
test result: ok. 43 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
test result: ok. 336 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 110.67s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.38s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.87s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s
test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.37s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.43s
test result: ok. 45 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.17s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Failure output

```
tests/serve.sh: FAILED
   Compiling web-topcoat v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/web/topcoat)
   Compiling engine v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/engine)
warning: unused doc comment
   --> controller/engine/src/vault/public_verifier.rs:657:1
    |
657 | /// Full replacement environment for the verifier's `git` children. The
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ rustdoc does not generate documentation for macro calls
...
663 | thread_local! {
    |
    = help: use `//` for a plain comment
    = note: `#[warn(unused_doc_comments)]` (part of `#[warn(unused)]`) on by default

warning: unused imports: `FileTypeExt as _` and `HashMap`
  --> controller/engine/src/vault/public_verifier.rs:20:7
   |
20 |       HashMap,
   |       ^^^^^^^
...
28 |         FileTypeExt as _,
   |         ^^^^^^^^^^^^^^^^
   |
   = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: unused import: `public_session_prepare::preparation_main`
  --> controller/engine/src/vault/mod.rs:99:3
   |
99 |   public_session_prepare::preparation_main,
   |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

warning: unused import: `io::Read`
  --> controller/engine/src/vault/public_stager.rs:13:5
   |
13 |     io::Read,
   |     ^^^^^^^^

warning: unused import: `MetadataExt`
  --> controller/engine/src/vault/public_verifier.rs:29:9
   |
29 |         MetadataExt as _,
   |         ^^^^^^^^^^^

warning: unused variable: `fd`
    --> controller/engine/src/vault/public_session_helper.rs:1176:16
     |
1176 | fn record_open(fd: RawFd) {
     |                ^^ help: if this is intentional, prefix it with an underscore: `_fd`
     |
     = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: variable does not need to be mutable
    --> controller/engine/src/vault/public_verifier.rs:1682:11
     |
1682 |   let mut cursor = try_clone_fd(&file_fd)?;
     |       ----^^^^^^
     |       |
     |       help: remove this `mut`
     |
     = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

warning: value assigned to `manifest_active` is never read
    --> controller/engine/src/vault/public_verifier.rs:2143:5
     |
2143 |     manifest_active = false;
     |     ^^^^^^^^^^^^^^^^^^^^^^^
     |
     = help: maybe it is overwritten before being read?
     = note: `#[warn(unused_assignments)]` (part of `#[warn(unused)]`) on by default

warning: constant `MAX_ARCHIVE_FILE_BYTES` is never used
  --> controller/engine/src/vault/public_stager.rs:22:18
   |
22 | pub(crate) const MAX_ARCHIVE_FILE_BYTES: u64 = 256 * 1024...
   |                  ^^^^^^^^^^^^^^^^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: constant `MAX_ARCHIVE_TOTAL_BYTES` is never used
  --> controller/engine/src/vault/public_stager.rs:23:18
   |
23 | pub(crate) const MAX_ARCHIVE_TOTAL_BYTES: u64 = 2 * 1024 ...
   |                  ^^^^^^^^^^^^^^^^^^^^^^^

warning: constant `MAX_ARCHIVE_ENTRIES` is never used
  --> controller/engine/src/vault/public_stager.rs:24:18
   |
24 | pub(crate) const MAX_ARCHIVE_ENTRIES: usize = 100_000;
   |                  ^^^^^^^^^^^^^^^^^^^

warning: struct `PreparationError` is never constructed
  --> controller/engine/src/vault/public_stager.rs:27:19
   |
27 | pub(crate) struct PreparationError(pub String);
   |                   ^^^^^^^^^^^^^^^^

warning: type alias `Result` is never used
  --> controller/engine/src/vault/public_stager.rs:35:17
   |
35 | pub(crate) type Result<T> = std::result::Result<T, Prepar...
   |                 ^^^^^^

warning: function `perr` is never used
  --> controller/engine/src/vault/public_stager.rs:37:4
   |
37 | fn perr<T>(message: impl Into<String>) -> Result<T> {
   |    ^^^^

warning: struct `TarEntry` is never constructed
  --> controller/engine/src/vault/public_stager.rs:43:19
   |
43 | pub(crate) struct TarEntry {
   |                   ^^^^^^^^

warning: function `read_tar_entries` is never used
  --> controller/engine/src/vault/public_stager.rs:50:15
   |
50 | pub(crate) fn read_tar_entries(archive: &[u8]) -> Result<...
   |               ^^^^^^^^^^^^^^^^

warning: function `tar_string` is never used
   --> controller/engine/src/vault/public_stager.rs:135:4
    |
135 | fn tar_string(bytes: &[u8]) -> Vec<u8> {
    |    ^^^^^^^^^^

warning: function `tar_octal` is never used
   --> controller/engine/src/vault/public_stager.rs:143:4
    |
143 | fn tar_octal(bytes: &[u8]) -> Result<u64> {
    |    ^^^^^^^^^

warning: function `extract_archive` is never used
   --> controller/engine/src/vault/public_stager.rs:154:15
    |
154 | pub(crate) fn extract_archive(
    |               ^^^^^^^^^^^^^^^

warning: function `is_relative_to` is never used
   --> controller/engine/src/vault/public_stager.rs:215:4
    |
215 | fn is_relative_to(path: &Path, base: &Path) -> bool {
    |    ^^^^^^^^^^^^^^

warning: function `copy_tree` is never used
   --> controller/engine/src/vault/public_stager.rs:219:4
    |
219 | fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    |    ^^^^^^^^^

warning: struct `PrepareOptions` is never constructed
   --> controller/engine/src/vault/public_stager.rs:237:19
    |
237 | pub(crate) struct PrepareOptions {
    |                   ^^^^^^^^^^^^^^

warning: struct `Generation` is never constructed
   --> controller/engine/src/vault/public_stager.rs:247:19
    |
247 | pub(crate) struct Generation {
    |                   ^^^^^^^^^^

warning: function `prepare` is never used
   --> controller/engine/src/vault/public_stager.rs:255:15
    |
255 | pub(crate) fn prepare(options: &PrepareOptions) -> Resul...
    |               ^^^^^^^

warning: function `stager_main` is never used
   --> controller/engine/src/vault/public_stager.rs:388:8
    |
388 | pub fn stager_main(argv: &[String]) -> i32 {
    |        ^^^^^^^^^^^

warning: function `remaining` is never used
   --> controller/engine/src/vault/public_verifier.rs:100:15
    |
100 | pub(crate) fn remaining(deadline: &Deadline) -> Result<f...
    |               ^^^^^^^^^

warning: method `is_float_like` is never used
   --> controller/engine/src/vault/public_verifier.rs:265:17
    |
243 | impl Json {
    | --------- method in this implementation
...
265 |   pub(crate) fn is_float_like(&self) -> bool {
    |                 ^^^^^^^^^^^^^

warning: struct `FileHashes` is never constructed
   --> controller/engine/src/vault/public_verifier.rs:944:19
    |
944 | pub(crate) struct FileHashes {
    |                   ^^^^^^^^^^

warning: struct `TreeRecord` is never constructed
    --> controller/engine/src/vault/public_verifier.rs:1013:19
     |
1013 | pub(crate) struct TreeRecord {
     |                   ^^^^^^^^^^
```

## Full output

```
tests/agent-mirror.sh: running
tests/agent-mirror.sh: passed
tests/check-error-exports.sh: running
tests/check-error-exports.sh: passed
tests/check-rules-budget.sh: running
tests/check-rules-budget.sh: passed
tests/check-rust-entry-points.sh: running
tests/check-rust-entry-points.sh: passed
tests/check-rust-path-review.sh: running
tests/check-rust-path-review.sh: passed
tests/check-rust-proc-macro.sh: running
tests/check-rust-proc-macro.sh: passed
tests/check-rust-public-prelude.sh: running
tests/check-rust-public-prelude.sh: passed
tests/dev-shell.sh: running
tests/dev-shell.sh: passed
tests/environment.sh: running
tests/environment.sh: passed
tests/phase5-bundle-agent-trials.sh: running
tests/phase5-bundle-agent-trials.sh: passed
tests/prepare-public-generation.sh: running
tests/prepare-public-generation.sh: passed
tests/public-mirror-content-contract.sh: running
tests/public-mirror-content-contract.sh: passed
tests/serve.sh: running
tests/serve.sh: FAILED
   Compiling web-topcoat v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/web/topcoat)
   Compiling engine v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/engine)
warning: unused doc comment
   --> controller/engine/src/vault/public_verifier.rs:657:1
    |
657 | /// Full replacement environment for the verifier's `git` children. The
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ rustdoc does not generate documentation for macro calls
...
663 | thread_local! {
    |
    = help: use `//` for a plain comment
    = note: `#[warn(unused_doc_comments)]` (part of `#[warn(unused)]`) on by default

warning: unused imports: `FileTypeExt as _` and `HashMap`
  --> controller/engine/src/vault/public_verifier.rs:20:7
   |
20 |       HashMap,
   |       ^^^^^^^
...
28 |         FileTypeExt as _,
   |         ^^^^^^^^^^^^^^^^
   |
   = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: unused import: `public_session_prepare::preparation_main`
  --> controller/engine/src/vault/mod.rs:99:3
   |
99 |   public_session_prepare::preparation_main,
   |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

warning: unused import: `io::Read`
  --> controller/engine/src/vault/public_stager.rs:13:5
   |
13 |     io::Read,
   |     ^^^^^^^^

warning: unused import: `MetadataExt`
  --> controller/engine/src/vault/public_verifier.rs:29:9
   |
29 |         MetadataExt as _,
   |         ^^^^^^^^^^^

warning: unused variable: `fd`
    --> controller/engine/src/vault/public_session_helper.rs:1176:16
     |
1176 | fn record_open(fd: RawFd) {
     |                ^^ help: if this is intentional, prefix it with an underscore: `_fd`
     |
     = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: variable does not need to be mutable
    --> controller/engine/src/vault/public_verifier.rs:1682:11
     |
1682 |   let mut cursor = try_clone_fd(&file_fd)?;
     |       ----^^^^^^
     |       |
     |       help: remove this `mut`
     |
     = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

warning: value assigned to `manifest_active` is never read
    --> controller/engine/src/vault/public_verifier.rs:2143:5
     |
2143 |     manifest_active = false;
     |     ^^^^^^^^^^^^^^^^^^^^^^^
     |
     = help: maybe it is overwritten before being read?
     = note: `#[warn(unused_assignments)]` (part of `#[warn(unused)]`) on by default

warning: constant `MAX_ARCHIVE_FILE_BYTES` is never used
  --> controller/engine/src/vault/public_stager.rs:22:18
   |
22 | pub(crate) const MAX_ARCHIVE_FILE_BYTES: u64 = 256 * 1024...
   |                  ^^^^^^^^^^^^^^^^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: constant `MAX_ARCHIVE_TOTAL_BYTES` is never used
  --> controller/engine/src/vault/public_stager.rs:23:18
   |
23 | pub(crate) const MAX_ARCHIVE_TOTAL_BYTES: u64 = 2 * 1024 ...
   |                  ^^^^^^^^^^^^^^^^^^^^^^^

warning: constant `MAX_ARCHIVE_ENTRIES` is never used
  --> controller/engine/src/vault/public_stager.rs:24:18
   |
24 | pub(crate) const MAX_ARCHIVE_ENTRIES: usize = 100_000;
   |                  ^^^^^^^^^^^^^^^^^^^

warning: struct `PreparationError` is never constructed
  --> controller/engine/src/vault/public_stager.rs:27:19
   |
27 | pub(crate) struct PreparationError(pub String);
   |                   ^^^^^^^^^^^^^^^^

warning: type alias `Result` is never used
  --> controller/engine/src/vault/public_stager.rs:35:17
   |
35 | pub(crate) type Result<T> = std::result::Result<T, Prepar...
   |                 ^^^^^^

warning: function `perr` is never used
  --> controller/engine/src/vault/public_stager.rs:37:4
   |
37 | fn perr<T>(message: impl Into<String>) -> Result<T> {
   |    ^^^^

warning: struct `TarEntry` is never constructed
  --> controller/engine/src/vault/public_stager.rs:43:19
   |
43 | pub(crate) struct TarEntry {
   |                   ^^^^^^^^

warning: function `read_tar_entries` is never used
  --> controller/engine/src/vault/public_stager.rs:50:15
   |
50 | pub(crate) fn read_tar_entries(archive: &[u8]) -> Result<...
   |               ^^^^^^^^^^^^^^^^

warning: function `tar_string` is never used
   --> controller/engine/src/vault/public_stager.rs:135:4
    |
135 | fn tar_string(bytes: &[u8]) -> Vec<u8> {
    |    ^^^^^^^^^^

warning: function `tar_octal` is never used
   --> controller/engine/src/vault/public_stager.rs:143:4
    |
143 | fn tar_octal(bytes: &[u8]) -> Result<u64> {
    |    ^^^^^^^^^

warning: function `extract_archive` is never used
   --> controller/engine/src/vault/public_stager.rs:154:15
    |
154 | pub(crate) fn extract_archive(
    |               ^^^^^^^^^^^^^^^

warning: function `is_relative_to` is never used
   --> controller/engine/src/vault/public_stager.rs:215:4
    |
215 | fn is_relative_to(path: &Path, base: &Path) -> bool {
    |    ^^^^^^^^^^^^^^

warning: function `copy_tree` is never used
   --> controller/engine/src/vault/public_stager.rs:219:4
    |
219 | fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    |    ^^^^^^^^^

warning: struct `PrepareOptions` is never constructed
   --> controller/engine/src/vault/public_stager.rs:237:19
    |
237 | pub(crate) struct PrepareOptions {
    |                   ^^^^^^^^^^^^^^

warning: struct `Generation` is never constructed
   --> controller/engine/src/vault/public_stager.rs:247:19
    |
247 | pub(crate) struct Generation {
    |                   ^^^^^^^^^^

warning: function `prepare` is never used
   --> controller/engine/src/vault/public_stager.rs:255:15
    |
255 | pub(crate) fn prepare(options: &PrepareOptions) -> Resul...
    |               ^^^^^^^

warning: function `stager_main` is never used
   --> controller/engine/src/vault/public_stager.rs:388:8
    |
388 | pub fn stager_main(argv: &[String]) -> i32 {
    |        ^^^^^^^^^^^

warning: function `remaining` is never used
   --> controller/engine/src/vault/public_verifier.rs:100:15
    |
100 | pub(crate) fn remaining(deadline: &Deadline) -> Result<f...
    |               ^^^^^^^^^

warning: method `is_float_like` is never used
   --> controller/engine/src/vault/public_verifier.rs:265:17
    |
243 | impl Json {
    | --------- method in this implementation
...
265 |   pub(crate) fn is_float_like(&self) -> bool {
    |                 ^^^^^^^^^^^^^

warning: struct `FileHashes` is never constructed
   --> controller/engine/src/vault/public_verifier.rs:944:19
    |
944 | pub(crate) struct FileHashes {
    |                   ^^^^^^^^^^

warning: struct `TreeRecord` is never constructed
    --> controller/engine/src/vault/public_verifier.rs:1013:19
     |
1013 | pub(crate) struct TreeRecord {
     |                   ^^^^^^^^^^

warning: function `parse_hex_oid` is never used
    --> controller/engine/src/vault/public_verifier.rs:1213:15
     |
1213 | pub(crate) fn parse_hex_oid(text: &str) -> Option<usize> {
     |               ^^^^^^^^^^^^^

warning: function `mount_uniform_ancestry` is never used
    --> controller/engine/src/vault/public_verifier.rs:1832:15
     |
1832 | pub(crate) fn mount_uniform_ancestry(path: &[u8]) -> bo...
     |               ^^^^^^^^^^^^^^^^^^^^^^

warning: function `set_directory_mount_id` is never used
    --> controller/engine/src/vault/public_verifier.rs:1847:15
     |
1847 | pub(crate) fn set_directory_mount_id(
     |               ^^^^^^^^^^^^^^^^^^^^^^

warning: function `open_shape_file` is never used
    --> controller/engine/src/vault/public_verifier.rs:2185:4
     |
2185 | fn open_shape_file(root: &[u8], path: &[u8]) -> Result<...
     |    ^^^^^^^^^^^^^^^

warning: function `run` is never used
    --> controller/engine/src/vault/public_verifier.rs:2834:15
     |
2834 | pub(crate) fn run(args: &Args, stdin: &mut dyn Read) ->...
     |               ^^^

warning: function `verifier_main_with` is never used
    --> controller/engine/src/vault/public_verifier.rs:3106:15
     |
3106 | pub(crate) fn verifier_main_with(argv: &[String], stdin...
     |               ^^^^^^^^^^^^^^^^^^

warning: function `verifier_main` is never used
    --> controller/engine/src/vault/public_verifier.rs:3124:8
     |
3124 | pub fn verifier_main(argv: &[String]) -> i32 {
     |        ^^^^^^^^^^^^^

warning: function `read_bounded` is never used
    --> controller/engine/src/vault/public_verifier.rs:3130:15
     |
3130 | pub(crate) fn read_bounded(
     |               ^^^^^^^^^^^^

   Compiling cli v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/cli)
warning: `engine` (lib) generated 37 warnings (run `cargo fix --lib -p engine` to apply 4 suggestions)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.89s
headless app starts private services and bootstraps its first browser: passed
browser opens without taking service ownership: passed
 INFO Stopped Source of Truth
awk: fatal: cannot open file `/var/tmp/tmp.ew3GqzT20i/cache/run/notediscovery.env' for reading: No such file or directory
tests/vault-commit.sh: running
tests/vault-commit.sh: passed
tests/vault-local-state-sandbox.sh: running
tests/vault-local-state-sandbox.sh: passed
tests/vault-migration.sh: running
tests/vault-migration.sh: passed
tests/verify-public-archive.sh: running
tests/verify-public-archive.sh: passed
tests/watch.sh: running
tests/watch.sh: passed
tests/web-service.sh: running
tests/web-service.sh: passed
   Compiling web-topcoat v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/web/topcoat)
warning: unused variable: `fixture`
  --> content/tests/bundle_golden.rs:61:18
   |
61 | fn assert_parity(fixture: &Fixture, args: &[String]) {
   |                  ^^^^^^^ help: if this is intentional, prefix it with an underscore: `_fixture`
   |
   = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `content` (test "bundle_golden") generated 1 warning (run `cargo fix --test "bundle_golden" -p content` to apply 1 suggestion)
   Compiling engine v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/engine)
warning: unused doc comment
   --> controller/engine/src/vault/public_verifier.rs:657:1
    |
657 | /// Full replacement environment for the verifier's `git` children. The
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ rustdoc does not generate documentation for macro calls
...
663 | thread_local! {
    |
    = help: use `//` for a plain comment
    = note: `#[warn(unused_doc_comments)]` (part of `#[warn(unused)]`) on by default

warning: unused imports: `FileTypeExt as _` and `HashMap`
  --> controller/engine/src/vault/public_verifier.rs:20:7
   |
20 |       HashMap,
   |       ^^^^^^^
...
28 |         FileTypeExt as _,
   |         ^^^^^^^^^^^^^^^^
   |
   = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: unused import: `public_session_prepare::preparation_main`
  --> controller/engine/src/vault/mod.rs:99:3
   |
99 |   public_session_prepare::preparation_main,
   |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

warning: unused import: `io::Read`
  --> controller/engine/src/vault/public_stager.rs:13:5
   |
13 |     io::Read,
   |     ^^^^^^^^

warning: unused import: `MetadataExt`
  --> controller/engine/src/vault/public_verifier.rs:29:9
   |
29 |         MetadataExt as _,
   |         ^^^^^^^^^^^

warning: variable does not need to be mutable
    --> controller/engine/src/vault/public_verifier.rs:1682:11
     |
1682 |   let mut cursor = try_clone_fd(&file_fd)?;
     |       ----^^^^^^
     |       |
     |       help: remove this `mut`
     |
     = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

warning: value assigned to `manifest_active` is never read
    --> controller/engine/src/vault/public_verifier.rs:2143:5
     |
2143 |     manifest_active = false;
     |     ^^^^^^^^^^^^^^^^^^^^^^^
     |
     = help: maybe it is overwritten before being read?
     = note: `#[warn(unused_assignments)]` (part of `#[warn(unused)]`) on by default

warning: unused variable: `fd`
    --> controller/engine/src/vault/public_session_helper.rs:1176:16
     |
1176 | fn record_open(fd: RawFd) {
     |                ^^ help: if this is intentional, prefix it with an underscore: `_fd`
     |
     = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: constant `MAX_ARCHIVE_FILE_BYTES` is never used
  --> controller/engine/src/vault/public_stager.rs:22:18
   |
22 | pub(crate) const MAX_ARCHIVE_FILE_BYTES: u64 = 256 * 1024...
   |                  ^^^^^^^^^^^^^^^^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: constant `MAX_ARCHIVE_TOTAL_BYTES` is never used
  --> controller/engine/src/vault/public_stager.rs:23:18
   |
23 | pub(crate) const MAX_ARCHIVE_TOTAL_BYTES: u64 = 2 * 1024 ...
   |                  ^^^^^^^^^^^^^^^^^^^^^^^

warning: constant `MAX_ARCHIVE_ENTRIES` is never used
  --> controller/engine/src/vault/public_stager.rs:24:18
   |
24 | pub(crate) const MAX_ARCHIVE_ENTRIES: usize = 100_000;
   |                  ^^^^^^^^^^^^^^^^^^^

warning: struct `PreparationError` is never constructed
  --> controller/engine/src/vault/public_stager.rs:27:19
   |
27 | pub(crate) struct PreparationError(pub String);
   |                   ^^^^^^^^^^^^^^^^

warning: type alias `Result` is never used
  --> controller/engine/src/vault/public_stager.rs:35:17
   |
35 | pub(crate) type Result<T> = std::result::Result<T, Prepar...
   |                 ^^^^^^

warning: function `perr` is never used
  --> controller/engine/src/vault/public_stager.rs:37:4
   |
37 | fn perr<T>(message: impl Into<String>) -> Result<T> {
   |    ^^^^

warning: struct `TarEntry` is never constructed
  --> controller/engine/src/vault/public_stager.rs:43:19
   |
43 | pub(crate) struct TarEntry {
   |                   ^^^^^^^^

warning: function `read_tar_entries` is never used
  --> controller/engine/src/vault/public_stager.rs:50:15
   |
50 | pub(crate) fn read_tar_entries(archive: &[u8]) -> Result<...
   |               ^^^^^^^^^^^^^^^^

warning: function `tar_string` is never used
   --> controller/engine/src/vault/public_stager.rs:135:4
    |
135 | fn tar_string(bytes: &[u8]) -> Vec<u8> {
    |    ^^^^^^^^^^

warning: function `tar_octal` is never used
   --> controller/engine/src/vault/public_stager.rs:143:4
    |
143 | fn tar_octal(bytes: &[u8]) -> Result<u64> {
    |    ^^^^^^^^^

warning: function `extract_archive` is never used
   --> controller/engine/src/vault/public_stager.rs:154:15
    |
154 | pub(crate) fn extract_archive(
    |               ^^^^^^^^^^^^^^^

warning: function `is_relative_to` is never used
   --> controller/engine/src/vault/public_stager.rs:215:4
    |
215 | fn is_relative_to(path: &Path, base: &Path) -> bool {
    |    ^^^^^^^^^^^^^^

warning: function `copy_tree` is never used
   --> controller/engine/src/vault/public_stager.rs:219:4
    |
219 | fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    |    ^^^^^^^^^

warning: struct `PrepareOptions` is never constructed
   --> controller/engine/src/vault/public_stager.rs:237:19
    |
237 | pub(crate) struct PrepareOptions {
    |                   ^^^^^^^^^^^^^^

warning: struct `Generation` is never constructed
   --> controller/engine/src/vault/public_stager.rs:247:19
    |
247 | pub(crate) struct Generation {
    |                   ^^^^^^^^^^

warning: function `prepare` is never used
   --> controller/engine/src/vault/public_stager.rs:255:15
    |
255 | pub(crate) fn prepare(options: &PrepareOptions) -> Resul...
    |               ^^^^^^^

warning: function `stager_main` is never used
   --> controller/engine/src/vault/public_stager.rs:388:8
    |
388 | pub fn stager_main(argv: &[String]) -> i32 {
    |        ^^^^^^^^^^^

warning: function `remaining` is never used
   --> controller/engine/src/vault/public_verifier.rs:100:15
    |
100 | pub(crate) fn remaining(deadline: &Deadline) -> Result<f...
    |               ^^^^^^^^^

warning: method `is_float_like` is never used
   --> controller/engine/src/vault/public_verifier.rs:265:17
    |
243 | impl Json {
    | --------- method in this implementation
...
265 |   pub(crate) fn is_float_like(&self) -> bool {
    |                 ^^^^^^^^^^^^^

warning: struct `FileHashes` is never constructed
   --> controller/engine/src/vault/public_verifier.rs:944:19
    |
944 | pub(crate) struct FileHashes {
    |                   ^^^^^^^^^^

warning: struct `TreeRecord` is never constructed
    --> controller/engine/src/vault/public_verifier.rs:1013:19
     |
1013 | pub(crate) struct TreeRecord {
     |                   ^^^^^^^^^^

warning: function `parse_hex_oid` is never used
    --> controller/engine/src/vault/public_verifier.rs:1213:15
     |
1213 | pub(crate) fn parse_hex_oid(text: &str) -> Option<usize> {
     |               ^^^^^^^^^^^^^

warning: function `mount_uniform_ancestry` is never used
    --> controller/engine/src/vault/public_verifier.rs:1832:15
     |
1832 | pub(crate) fn mount_uniform_ancestry(path: &[u8]) -> bo...
     |               ^^^^^^^^^^^^^^^^^^^^^^

warning: function `set_directory_mount_id` is never used
    --> controller/engine/src/vault/public_verifier.rs:1847:15
     |
1847 | pub(crate) fn set_directory_mount_id(
     |               ^^^^^^^^^^^^^^^^^^^^^^

warning: function `open_shape_file` is never used
    --> controller/engine/src/vault/public_verifier.rs:2185:4
     |
2185 | fn open_shape_file(root: &[u8], path: &[u8]) -> Result<...
     |    ^^^^^^^^^^^^^^^

warning: function `run` is never used
    --> controller/engine/src/vault/public_verifier.rs:2834:15
     |
2834 | pub(crate) fn run(args: &Args, stdin: &mut dyn Read) ->...
     |               ^^^

warning: function `verifier_main_with` is never used
    --> controller/engine/src/vault/public_verifier.rs:3106:15
     |
3106 | pub(crate) fn verifier_main_with(argv: &[String], stdin...
     |               ^^^^^^^^^^^^^^^^^^

warning: function `verifier_main` is never used
    --> controller/engine/src/vault/public_verifier.rs:3124:8
     |
3124 | pub fn verifier_main(argv: &[String]) -> i32 {
     |        ^^^^^^^^^^^^^

warning: function `read_bounded` is never used
    --> controller/engine/src/vault/public_verifier.rs:3130:15
     |
3130 | pub(crate) fn read_bounded(
     |               ^^^^^^^^^^^^

warning: `engine` (lib) generated 37 warnings (run `cargo fix --lib -p engine` to apply 4 suggestions)
   Compiling cli v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/cli)
warning: variable does not need to be mutable
   --> controller/engine/tests/public_session_supervisor.rs:439:11
    |
439 |   let mut session = spawn(
    |       ----^^^^^^^
    |       |
    |       help: remove this `mut`
    |
    = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

warning: method `snapshot` is never used
   --> controller/engine/tests/public_session_supervisor.rs:148:6
    |
147 | impl Pump {
    | --------- method in this implementation
148 |   fn snapshot(&self) -> Vec<u8> {
    |      ^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `engine` (test "public_session_supervisor") generated 2 warnings (run `cargo fix --test "public_session_supervisor" -p engine` to apply 1 suggestion)
warning: variable does not need to be mutable
   --> controller/engine/src/bin/sot-supervisor-fixtures.rs:223:11
    |
223 |   let mut child = syscalls::spawn_preexec(
    |       ----^^^^^
    |       |
    |       help: remove this `mut`
    |
    = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

warning: `engine` (bin "sot-supervisor-fixtures") generated 1 warning (run `cargo fix --bin "sot-supervisor-fixtures" -p engine` to apply 1 suggestion)
warning: `engine` (bin "sot-supervisor-fixtures" test) generated 1 warning (1 duplicate)
warning: field `commit` is never read
   --> controller/engine/src/vault/public_stager.rs:252:14
    |
247 | pub(crate) struct Generation {
    |                   ---------- field in this struct
...
252 |   pub(crate) commit: String,
    |              ^^^^^^
    |
note: `commit` is used in the expansion of the derive macro `Debug`, but this is intentionally ignored during dead code analysis
   --> controller/engine/src/vault/public_stager.rs:246:10
    |
246 | #[derive(Debug)]
    |          ^^^^^
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `engine` (lib test) generated 17 warnings (16 duplicates)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 39.36s
     Running unittests src/lib.rs (target/debug/build/api/a47c554676c2d029/out/api-a47c554676c2d029)

running 46 tests
test authz::tests::anonymous_reads_public_only_and_is_never_told_entries_exist ... ok
test authz::tests::editors_write_internal_only ... ok
test authz::tests::owners_do_everything ... ok
test authz::tests::viewers_read_but_never_write ... ok
test authz::tests::visibility_change_needs_write_on_both_sides ... ok
test error::tests::codes_serialize_snake_case ... ok
test error::tests::codes_carry_their_wire_spelling_and_status ... ok
test guarded::tests::delete_gates_write_on_the_current_visibility ... ok
test guarded::tests::read_of_an_unreadable_entry_is_404_anonymous_and_403_authenticated ... ok
test guarded::tests::refresh_is_admin_only_and_status_is_open ... ok
test guarded::tests::save_gates_on_the_entries_current_visibility_not_the_drafts_claim ... ok
test guarded::tests::save_of_a_missing_entry_gates_on_the_claimed_visibility ... ok
test guarded::tests::search_post_filters_hits_by_read_scope ... ok
test guarded::tests::visibility_change_gates_both_sides_before_delegating ... ok
test http::tests::a_token_scoped_search_sees_only_what_its_grants_allow ... ok
test http::tests::a_bearer_token_replaces_the_default_principal ... ok
test http::tests::an_absent_header_keeps_the_host_default_principal ... ok
test http::tests::create_returns_201 ... ok
test http::tests::credential_failures_answer_401_unauthorized ... ok
test http::tests::read_entry_serves_200_then_304_for_the_same_revision ... ok
test http::tests::read_missing_entry_is_a_404_envelope ... ok
test http::tests::refresh_is_admin_gated ... ok
test http::tests::search_returns_gate_filtered_hits ... ok
test http::tests::status_reports_the_index_phase ... ok
test http::tests::update_requires_if_match_and_conflicts_on_a_stale_revision ... ok
test http::tests::whoami_echoes_the_owner_scopes ... ok
test http::tests::visibility_patch_and_delete_flow ... ok
test principal::tests::scopes_display_orders_visibilities_open_first ... ok
test principal::tests::scopes_parse_from_the_grammar ... ok
test principal::tests::scopes_parse_rejects_an_unknown_visibility_with_the_term_in_the_message ... ok
test principal::tests::scopes_reject_terms_outside_the_grammar ... ok
test principal::tests::scopes_round_trip_through_display ... ok
test tokens::tests::a_missing_store_reads_as_empty ... ok
test tokens::tests::list_reports_records_without_hashes ... ok
test tokens::tests::a_corrupt_store_stops_minting_but_verification_fails_closed ... ok
test tokens::tests::mint_returns_an_opaque_that_verifies_to_the_token_principal ... ok
test tokens::tests::the_secret_is_never_stored_in_plaintext ... ok
test tokens::tests::revoke_removes_only_the_named_token ... ok
test tokens::tests::timestamps_reconstruct_the_utc_calendar ... ok
test tokens::tests::writes_are_atomic_and_private ... ok
test visibility::tests::default_and_serialization_follow_the_frontmatter_contract ... ok
test visibility::tests::only_public_entries_are_publishable ... ok
test tokens::tests::verification_fails_closed_on_malformed_unknown_and_revoked_tokens ... ok
test visibility::tests::parses_the_three_levels ... ok
test visibility::tests::runtime_parsing_fails_closed_to_private ... ok
test visibility::tests::unknown_values_are_validation_errors ... ok

test result: ok. 46 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

     Running unittests src/lib.rs (target/debug/build/cli/8850ecea63f8b887/out/cli-8850ecea63f8b887)

running 32 tests
test commands::arguments::tests::error_paths_share_the_same_type ... ok
test commands::arguments::tests::help_is_reported_as_a_display_error ... ok
test commands::arguments::tests::accepts_config_before_or_after_command ... ok
test commands::arguments::tests::mcp_install_parses_client_flags_and_print_mode ... ok
test commands::arguments::tests::mcp_subcommands_validate_their_arguments ... ok
test commands::arguments::tests::materialization_requires_both_paths_and_rejects_extra_arguments ... ok
test commands::arguments::tests::no_arguments_runs_the_application ... ok
test commands::arguments::tests::owner_materialization_requires_valid_visibility_and_paths ... ok
test commands::arguments::tests::parses_openbot_access_actions ... ok
test commands::arguments::tests::parses_public_skill_materialization_arguments ... ok
test commands::arguments::tests::parses_owner_skill_materialization_arguments ... ok
test commands::arguments::tests::parses_public_skill_materialization_with_refresh ... ok
test commands::arguments::tests::parses_tailscale_with_headless ... ok
test commands::arguments::tests::parses_seed_options_and_rejects_conflicts ... ok
test commands::arguments::tests::parses_token_subcommands ... ok
test commands::arguments::tests::rejects_conflicting_repeated_and_unknown_options ... ok
test commands::arguments::tests::public_broker_requires_one_config_path ... ok
test commands::arguments::tests::rejects_missing_or_repeated_config ... ok
test commands::arguments::tests::token_subcommands_accept_config ... ok
test error::tests::configuration_retry_failure_keeps_related_error_and_code ... ok
test error::tests::incomplete_configuration_save_keeps_its_cause_and_code ... ok
test commands::arguments::tests::token_subcommands_validate_their_arguments ... ok
test error::tests::internal_prelude_preserves_error_types ... ok
test public_broker::tests::malformed_and_unexpected_configuration_is_rejected ... ok
test public_broker::tests::configuration_rejects_symlinks_nonfiles_and_oversized_input ... ok
test setup::tests::adoption_preview_message_handles_an_empty_repository ... ok
test setup::tests::adoption_preview_message_states_root_counts_and_backup ... ok
test setup::tests::partial_save_failure_reports_repository_and_safe_recovery ... ok
test setup::tests::setup_config_names_are_safe ... ok
test setup::tests::setup_never_prompts_for_headless_startup ... ok
test setup::tests::setup_refuses_noninteractive_streams ... ok
test setup::tests::setup_rejects_a_missing_or_unknown_choice ... ok

test result: ok. 32 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running unittests src/main.rs (target/debug/build/cli/414606293f9b0adf/out/cli-414606293f9b0adf)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/error_api.rs (target/debug/build/cli/3381b5c6bba2791f/out/error_api-3381b5c6bba2791f)

running 3 tests
test vault_error_constructor_preserves_public_matching_and_diagnostics ... ok
test grouped_error_is_available_through_preludes_and_module_paths ... ok
test vault_errors_convert_to_the_cli_error ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/materialize_owner/main.rs (target/debug/build/cli/322380ae16a4311b/out/materialize_owner-322380ae16a4311b)

running 1 test
test cli_materializes_synthetic_internal_and_private_bundles ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.26s

     Running unittests src/lib.rs (target/debug/build/configuration/cd3d1b796783b4ba/out/configuration-cd3d1b796783b4ba)

running 23 tests
test diagnostic_source::tests::masks_parser_input_without_changing_span ... ok
test diagnostic_source::tests::duplicate_key_does_not_expose_key_in_parser_error ... ok
test tests::public_notes_directory_uses_the_selected_vault_root ... ok
test vault::tests::config_default_is_chosen ... ok
test vault::tests::config_path_precedence ... ok
test vault::tests::config_without_default_uses_default ... ok
test tests::preserves_configuration_exports_and_generated_metadata ... ok
test vault::tests::empty_environment_is_ignored ... ok
test vault::tests::environment_wins_over_config ... ok
test vault::tests::expands_home ... ok
test vault::tests::locates_vault_subdirectory ... ok
test vault::tests::missing_explicit_config_is_an_error ... ok
test vault::tests::no_config_uses_default ... ok
test vault::tests::preserves_errors_from_git_startup_and_repository_output ... ok
test vault::tests::preserves_path_prefix_mismatch_source ... ok
test vault::tests::locates_repository_root ... ok
test vault::tests::rejects_home_expansion_without_home ... ok
test vault::tests::rejects_invalid_toml ... ok
test vault::tests::rejects_missing_directory ... ok
test vault::tests::rejects_relative_path ... ok
test vault::tests::rejects_undefined_default ... ok
test vault::tests::tokens_path_sits_beside_the_selected_config ... ok
test vault::tests::rejects_directory_outside_git ... ok

test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running unittests ../build/toolchain.rs (target/debug/build/configuration/3941512a349e2832/out/toolchain-3941512a349e2832)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/export_scopes.rs (target/debug/build/configuration/13736bc24025f26e/out/export_scopes-13736bc24025f26e)

running 2 tests
test errors_and_generated_constants_follow_the_module_hierarchy ... ok
test resolved_values_follow_the_module_hierarchy ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/lib.rs (target/debug/build/content/ada3213e813556a5/out/content-ada3213e813556a5)

running 89 tests
test bundles::frontmatter::tests::accepts_crlf_and_rejects_unclosed_or_non_utf8_header ... ok
test bundles::frontmatter::tests::bare_cr_lines_and_metadata_placement ... ok
test bundles::frontmatter::tests::parses_required_metadata_and_checks_duplicates ... ok
test bundles::frontmatter::tests::description_and_compatibility_limits_count_utf8_bytes ... ok
test bundles::frontmatter::tests::scalar_forms_and_failures ... ok
test bundles::json::tests::accepts_a_valid_document ... ok
test bundles::json::tests::duplicate_keys_are_rejected_at_every_depth ... ok
test bundles::json::tests::json_grammar_matches_python ... ok
test bundles::json::tests::companion_and_optional_field_checks ... ok
test bundles::json::tests::schema_and_type_checks ... ok
test bundles::json::tests::published_records_are_checked_completely ... ok
test bundles::path::tests::accepts_ordinary_names ... ok
test bundles::path::tests::rejects_encoded_attacks ... ok
test bundles::json::tests::value_shape_checks ... ok
test bundles::path::tests::rejects_unsafe_raw_components ... ok
test bundles::patterns::tests::full_match_anchors_both_ends ... ok
test bundles::scan::tests::record_lines_keep_both_path_forms ... ok
test bundles::scan::tests::sort_key_matches_surrogateescape_order ... ok
test bundles::scan::tests::open_child_rejects_fifo_without_blocking ... ok
test bundles::url::tests::valid_url_table ... ok
test bundles::url::tests::valid_rfc3339_table ... ok
test companions::checker::tests::bundle_sidecars_are_bounded_and_do_not_follow_symlinks ... ok
test companions::checker::tests::closing_delimiter_may_end_one_byte_past_header_limit ... ok
test companions::checker::tests::checks_full_excerpt_short_and_redaction ... ok
test companions::checker::tests::full_match_returns_before_checking_later_sidecar_bytes ... ok
test companions::checker::tests::sidecar_depth_and_byte_limits_fail_closed ... ok
test companions::checker::tests::unreadable_or_unresolved_companions_do_not_disclose_content ... ok
test diff3::tests::identical_inputs_merge_unchanged ... ok
test diff3::tests::identical_overlapping_edits_dedupe ... ok
test diff3::tests::insertion_at_a_boundary_merges_before_the_replacement ... ok
test diff3::tests::newlines_round_trip ... ok
test diff3::tests::non_overlapping_edits_auto_merge ... ok
test diff3::tests::one_side_only_takes_that_side ... ok
test diff3::tests::overlapping_edits_conflict ... ok
test diff3::tests::pathological_inputs_fail_closed ... ok
test diff3::tests::simultaneous_insertions_at_the_same_point_conflict_unless_identical ... ok
test frontmatter::tests::collection_valued_visibility_fails ... ok
test frontmatter::tests::missing_and_unterminated_fences_fail ... ok
test frontmatter::tests::non_mapping_and_constructs_fail ... ok
test frontmatter::tests::parses_visibility_identity_and_defaults ... ok
test frontmatter::tests::quoted_visibility_parses ... ok
test frontmatter::tests::unknown_visibility_is_an_error ... ok
test frontmatter::tests::untracked_collection_values_are_fine ... ok
test markdown_contract::contract::tests::accepts_only_generated_permalink_and_layout_reformat ... ok
test markdown_contract::contract::tests::body_normalization_preserves_whitespace_except_crlf_and_one_final_lf ... ok
test markdown_contract::contract::tests::existing_permalink_is_not_replaced ... ok
test markdown_contract::contract::tests::generated_permalink_is_bound_to_the_project ... ok
test markdown_contract::contract::tests::no_frontmatter_must_remain_byte_identical ... ok
test markdown_contract::contract::tests::normalized_path_collision_is_rejected_by_grammar ... ok
test markdown_contract::contract::tests::permalink_grammar_and_collisions ... ok
test markdown_contract::contract::tests::rejects_typed_value_and_comment_changes ... ok
test markdown_contract::contract::tests::separator_is_separate_from_body ... ok
test markdown_contract::contract::tests::template_placeholders_classified_and_changed_templates_fail ... ok
test markdown_contract::document::tests::encoding_and_frontmatter_shape_are_strict ... ok
test markdown_contract::document::tests::separator_is_split_from_the_body ... ok
test markdown_contract::frontmatter::tests::alias_merge_tag_marker_non_string_key_and_float_are_rejected ... ok
test companions::checker::tests::entry_cli_and_file_count_limit ... ok
test markdown_contract::frontmatter::tests::comments_are_rejected ... ok
test markdown_contract::frontmatter::tests::duplicate_keys_are_rejected_at_every_depth ... ok
test markdown_contract::frontmatter::tests::root_must_be_a_mapping ... ok
test markdown_contract::frontmatter::tests::typed_values_and_date_policy ... ok
test markdown_contract::value::tests::hexadecimal_letters_compare_as_integers ... ok
test markdown_contract::frontmatter::tests::byte_node_and_depth_limits_are_enforced ... ok
test markdown_contract::value::tests::invalid_timestamps_are_rejected ... ok
test markdown_contract::value::tests::resolver_edge_forms_match_the_pinned_parser ... ok
test markdown_contract::value::tests::resolves_typed_scalars ... ok
test working::tests::create_entry_refuses_an_existing_target ... ok
test working::tests::create_entry_rejects_a_visibility_the_gate_did_not_authorize ... ok
test working::tests::create_entry_requires_the_contract_fields ... ok
test working::tests::create_entry_writes_a_contract_valid_note ... ok
test working::tests::delete_removes_the_entry_and_reports_missing_entries ... ok
test working::tests::diff3_round_trip_through_save_matches_the_merge_module ... ok
test working::tests::directory_resolution_errors_preserve_the_filesystem_source ... ok
test working::tests::diverged_save_with_base_auto_merges_non_overlapping_edits ... ok
test working::tests::diverged_save_with_overlapping_edits_conflicts_without_dropping_text ... ok
test markdown_contract::value::tests::integer_conversion_is_bounded_and_invalid_scalars_remain_text ... ok
test working::tests::fallback_uses_the_configured_sample_vault_root ... ok
test working::tests::edit_returns_the_body_and_revision_to_save_against ... ok
test working::tests::overlay_paths_are_limited_to_subdirectory_vault ... ok
test working::tests::overlay_paths_list_top_level_vault ... ok
test working::tests::overlay_paths_treat_pathspec_magic_in_vault_name_as_literal ... ok
test working::tests::reads_entry_from_subdirectory_vault ... ok
test working::tests::rejects_directory_outside_git_repository ... ok
test working::tests::resolves_vault_in_subdirectory ... ok
test working::tests::resolves_vault_at_repository_top ... ok
test working::tests::save_keeps_typed_filesystem_failure_and_conflict_separate ... ok
test working::tests::set_visibility_needs_an_entry_and_a_fence ... ok
test working::tests::set_visibility_rewrites_the_flag_under_compare_and_swap ... ok
test working::tests::stale_save_without_base_is_a_strict_conflict_carrying_both_sides ... ok

test result: ok. 89 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s

     Running unittests src/bin/public-files.rs (target/debug/build/content/ed362e037bad092e/out/public_files-ed362e037bad092e)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/bundle_golden.rs (target/debug/build/content/2010ab210d222563/out/bundle_golden-2010ab210d222563)

running 11 tests
test invalid_bundle_name_and_collision ... ok
test gitkeep_and_standalone_files_are_skipped ... ok
test secret_scan_and_deep_and_long_paths ... ok
test skill_md_requirements ... ok
test owner_records_carry_companion_fields ... ok
test sot_schema_rejections ... ok
test symlink_and_non_regular_entries ... ok
test unsafe_name_aborts_listing ... ok
test too_many_files_fails ... ok
test valid_bundle_public_records_and_legacy_modes ... ok
test usage_owner_vocabulary_and_resolution_failures ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.65s

     Running tests/projection.rs (target/debug/build/content/1febecc31cd42b8d/out/projection-1febecc31cd42b8d)

running 8 tests
test assets_follow_their_directory_entry_set ... ok
test empty_selection_is_ok_and_prefix_is_respected ... ok
test contract_violations_fail_the_projection ... ok
test mixed_directories_publish_no_assets ... ok
test materialize_strips_vault_and_area_and_keeps_exec_bits ... ok
test quoted_and_uppercase_markdown_count ... ok
test selects_flagged_markdown_regardless_of_path ... ok
test symlinks_and_bad_revisions_fail_closed ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s

     Running tests/validate_vault.rs (target/debug/build/content/72ac7c7ee005c245/out/validate_vault-72ac7c7ee005c245)

running 43 tests
test backup_folder_exclusion ... ok
test bundle_control_path_rejected ... ok
test bundle_encoded_traversal_rejected ... ok
test absent_visibility_defaults_to_private ... ok
test bundle_frontmatter_rejections ... ok
test bundle_name_collision_with_standalone_skill ... ok
test bundle_nested_skill_rejected ... ok
test bundle_noncanonical_encoded_paths_rejected ... ok
test bundle_path_depth_limit ... ok
test bundle_sidecar_secret_scan ... ok
test bundle_size_limit ... ok
test bundle_special_file_rejected ... ok
test bundle_symlink_rejected ... ok
test bundle_unicode_control_path_rejected ... ok
test bundle_file_count_limit ... ok
test companion_body_across_scan_chunk ... ok
test companion_body_line_ending_normalization ... ok
test dangling_private_skills_symlink_fails ... ok
test entry_at_notes_root_passes ... ok
test companion_excerpt_across_scan_chunk ... ok
test entry_directly_under_visibility_directory_passes ... ok
test internal_entry_in_public_directory_passes ... ok
test hidden_markdown_is_validated ... ok
test legacy_and_sidecar_skill_bundle_validation ... ok
test invalid_optional_bundle_metadata_rejected ... ok
test nonempty_skills_gitkeep_rejected ... ok
test oversized_companion_body_fails_closed ... ok
test private_companion_body_in_bundle_sidecar_rejected ... ok
test private_companion_excerpt_in_bundle_sidecar_requires_review ... ok
test private_entry_in_internal_directory_passes ... ok
test public_entry_in_internal_directory_passes ... ok
test public_symlinks_are_rejected ... ok
test matching_directory_and_legacy_ids_pass ... ok
test secret_pattern_in_body_fails_without_echo ... ok
test short_companion_excerpt_below_threshold_passes ... ok
test skill_companion_disclosure_and_metadata ... ok
test skill_outside_skills_directory_passes ... ok
test rule_scope_dialect ... ok
test supported_optional_bundle_fields_pass ... ok
test template_exemption ... ok
test unknown_visibility_fails_closed ... ok
test unresolved_companion_in_public_only_vault_passes ... ok
test skill_string_list_scalar_types ... ok

test result: ok. 43 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s

     Running unittests src/lib.rs (target/debug/build/engine/9b3032a4459e2ccb/out/engine-9b3032a4459e2ccb)

running 339 tests
test app::tests::application_lock_errors_classify_contention_and_preserve_other_sources ... ok
test desktop::tests::openbot_command_refuses_non_loopback_addresses ... ok
test desktop::tests::openbot_command_sends_confirmed_action_to_private_app ... ok
test vault::broker::owner_bundle_selection_response_uses_the_manifest_limit ... ok
test vault::broker::tests::broker_starts_without_optional_selector_resources ... ok
test vault::broker::tests::abandoned_public_startup_reaps_after_handshake ... ok
test vault::broker::tests::dispatch_routes_exact_source_and_keeps_default_read_passthrough ... ok
test vault::broker::tests::delayed_public_cleanup_cannot_retire_the_reconnected_session ... ok
test vault::broker::tests::exact_source_fails_closed_for_snapshots_without_pristine_source ... ok
test vault::broker::tests::exact_source_rejects_a_changed_snapshot_commit ... ok
test vault::broker::tests::exact_source_rejects_memory_and_non_public_skill_paths ... ok
test vault::broker::tests::exact_source_rejects_paths_outside_the_archived_vault ... ok
test vault::broker::tests::exact_source_rejects_symlinked_entries ... ok
test vault::broker::tests::exact_source_returns_archived_bytes_with_snapshot_version ... ok
test vault::broker::tests::existing_stdio_client_reconnects_after_broker_restart ... ok
test vault::broker::tests::explicit_snapshot_context_selects_public_skills_without_a_pointer ... ok
test vault::broker::tests::explicit_snapshot_reconnect_revalidates_its_generation ... ok
test vault::broker::tests::generated_stdio_client_bounds_lines_and_decodes_non_utf8_socket_paths ... ok
test vault::broker::tests::generated_stdio_client_presents_the_env_token_on_every_request ... ok
test vault::broker::tests::nested_rust_rules_are_scoped_and_read_from_the_selected_snapshot ... ok
test vault::broker::tests::openbot_listener_checks_grant_for_each_connection_and_after_restart ... ok
test vault::broker::tests::oversized_skill_selection_blocks_listing_but_exact_reads_stay_bounded ... ok
test vault::broker::tests::oversized_unicode_rule_selection_returns_an_error_without_partial_results ... ok
test vault::broker::tests::owner_scope_keeps_the_full_tool_list_on_stdio_stream ... ok
test vault::broker::tests::exact_skill_selection_and_read_work_with_more_than_fifty_active_skills ... ok
test vault::broker::tests::owner_skill_bundle_route_is_visibility_and_snapshot_bound ... ok
test vault::broker::tests::owner_skill_selection_requires_active_visibility_and_snapshot_pin ... ok
test vault::broker::tests::owner_skill_selection_with_version_selects_matching_version ... ok
test vault::broker::tests::owner_skill_selection_with_version_without_id_rejected ... ok
test vault::broker::tests::owner_socket_requests_are_token_gated_like_the_http_api ... ok
test vault::broker::tests::owner_skill_materialization_requires_explicit_visibility_and_keeps_public_default_unchanged ... ok
test vault::broker::tests::public_and_owner_socket_names_are_distinct ... ok
test vault::broker::tests::public_broker_accept_loop_has_a_fixed_concurrency_limit ... ok
test vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier ... ok
test vault::broker::tests::public_broker_path_separation_resolves_symlink_aliases_and_ancestors ... ok
test vault::broker::tests::public_broker_shutdown_reaps_child_after_server_task_panics ... ok
test vault::broker::tests::public_broker_shutdown_reports_an_accept_error_after_reaping ... ok
test vault::broker::tests::public_exact_source_response_rejects_unbound_payloads_and_metadata ... ok
test vault::broker::tests::public_mcp_stream_sanitizes_basic_memory_public_paths ... ok
test vault::broker::tests::production_public_only_access_revalidates_and_never_falls_back_or_reconnects ... ok
test vault::broker::tests::public_replacement_waits_only_until_the_in_flight_request_deadline ... ok
test vault::broker::tests::public_replacement_preserves_the_generation_when_reaping_is_unconfirmed ... ok
test vault::broker::tests::public_search_rebuilds_results_from_verified_source_paths_only ... ok
test vault::broker::tests::public_session_slot_rejects_stale_epochs_and_retains_unconfirmed_cleanup ... ok
test vault::broker::tests::public_skill_exact_read_rejects_inactive_and_mismatched_skills ... ok
test vault::broker::tests::public_skill_exact_read_requires_the_matching_snapshot ... ok
test vault::broker::tests::public_skill_materialization_publishes_verified_bundle_without_overwrite ... ok
test vault::broker::tests::public_skill_selection_rejects_nonempty_and_nonobject_arguments ... ok
test vault::broker::tests::public_skill_selection_returns_public_summaries_only ... ok
test vault::broker::tests::public_skill_selection_with_area_and_id_filter ... ok
test vault::broker::tests::public_skill_selection_with_area_rules_selects_rules ... ok
test vault::broker::tests::public_skill_selection_with_area_skills_matches_default ... ok
test vault::broker::tests::public_skill_selection_with_invalid_area_rejected ... ok
test vault::broker::tests::public_skill_selection_with_invalid_version_rejected ... ok
test vault::broker::tests::public_skill_selection_with_version_does_not_match_other_version ... ok
test vault::broker::tests::public_skill_selection_with_version_selects_matching_version ... ok
test vault::broker::tests::public_skill_selection_with_version_without_id_rejected ... ok
test vault::broker::tests::read_tools_are_pinned_to_the_prepared_project ... ok
test vault::broker::tests::reconnect_does_not_retarget_a_request_after_the_pointer_switches ... ok
test vault::broker::tests::reconnect_fails_stale_when_the_pinned_snapshot_marker_changes ... ok
test vault::broker::tests::request_does_not_use_a_session_from_another_snapshot_generation ... ok
test vault::broker::tests::request_rejects_a_session_without_a_verified_generation_identity ... ok
test vault::broker::tests::rule_selection_returns_summary_then_snapshot_pinned_source ... ok
test vault::broker::tests::skill_protocol_lists_complete_legacy_and_bundle_manifests ... ok
test vault::broker::tests::skill_protocol_reads_bundle_resources_and_rejects_stale_uris ... ok
test vault::broker::tests::public_rule_exact_read_is_pinned_and_manifest_verified ... ok
test vault::broker::tests::skill_selection_accepts_secret_identifiers_in_secrets_list ... ok
test vault::broker::tests::skill_selection_rejects_secret_like_value_in_description ... ok
test vault::broker::tests::skill_selection_rejects_secret_like_value_in_title ... ok
test vault::broker::tests::skill_selection_validates_id_and_path_boundaries ... ok
test vault::broker::tests::skill_protocol_round_trips_through_generated_stdio_client_and_broker ... ok
test vault::broker::tests::synthetic_public_skills_policy_persists_and_fails_closed_across_stdio_requests ... ok
test vault::broker::tests::verified_public_generation_checks_batched_captured_bytes ... ok
test vault::broker::tests::verified_public_generation_binds_git_manifest_and_a_dedicated_session ... ok
test vault::broker::tests::verified_public_generation_rejects_missing_and_tampered_manifests_without_fallback ... ok
test vault::broker::tests::verified_public_generation_timeout_kills_verifier_descendants_holding_pipes ... ok
test vault::connect::tests::codex_conflict_is_not_overwritten ... ok
test vault::connect::tests::codex_toml_merge_preserves_comments_and_other_servers ... ok
test vault::connect::tests::config_change_during_update_is_detected_before_replace ... ok
test vault::connect::tests::connection_check_accepts_owner_skill_and_bundle_tools ... ok
test vault::connect::tests::connection_check_rejects_an_unapproved_tool ... ok
test vault::connect::tests::connection_checks_accept_the_app_broker ... ok
test vault::connect::tests::copilot_merge_preserves_other_servers_and_rejects_conflicts ... ok
test vault::connect::tests::copilot_status_requires_stdio_transport ... ok
test vault::connect::tests::hermes_config_status_detects_home_manager_ownership_without_following_symlinks ... ok
test vault::connect::tests::json_client_conflict_and_malformed_file_are_left_untouched ... ok
test vault::connect::tests::json_client_install_preserves_unrelated_configuration_and_remove_is_scoped ... ok
test vault::connect::tests::json_client_merge_refuses_symlink_targets ... ok
test vault::connect::tests::managed_hermes_install_leaves_the_config_untouched ... ok
test vault::connect::tests::stable_launcher_refuses_an_unresolvable_project_root ... ok
test vault::connect::tests::status_finds_an_existing_copilot_connection_under_a_custom_name ... ok
test vault::connect::tests::toml_match_requires_the_exact_launcher_and_empty_arguments ... ok
test vault::connect::tests::vscode_entry_requires_the_explicit_stdio_type ... ok
test vault::connect::tests::vscode_install_writes_the_workspace_portable_config ... ok
test vault::connect::tests::vscode_status_reads_the_workspace_file_and_matches_a_custom_name ... ok
test vault::mcp::tests::mcp_request_write_deadline_handles_a_stalled_stdin_reader ... ok
test vault::mcp::tests::public_supervisor_stops_when_its_rust_spawning_thread_exits ... ok
test vault::openbot_grant::tests::grant_is_persistent_and_revocable ... ok
test vault::openbot_grant::tests::malformed_or_public_grants_are_not_authorized ... ok
test vault::openbot_grant::tests::symlink_grant_is_neither_read_nor_removed ... ok
test vault::openbot_management::tests::authentication_file_must_be_private_and_not_a_symlink ... ok
test vault::openbot_management::tests::identifies_only_the_expected_server ... ok
test vault::openbot_management::tests::installs_verifies_and_removes_server ... ok
test vault::openbot_management::tests::rejects_host_without_mcp_management_capability ... ok
test vault::openbot_management::tests::rejects_relative_launchers_and_conflicting_entries ... ok
test vault::openbot_management::tests::verifies_existing_server_and_reports_failed_probe ... ok
test vault::public_generation::tests::bounded_runner_does_not_spawn_after_deadline ... ok
test vault::public_generation::tests::bounded_runner_fails_immediately_on_output_overflow ... ok
test vault::public_generation::tests::bounded_runner_kills_exited_leader_group_when_descendant_holds_pipes ... ok
test vault::public_generation::tests::bounded_runner_preserves_spawn_error_source ... ok
test vault::public_generation::tests::bounded_runner_waits_for_leader_after_both_pipes_close ... ok
test vault::public_generation::tests::cancellation_kills_the_owned_process_group_and_pipe_reads ... ok
test vault::public_manifest::tests::bounded_json_nesting ... ok
test vault::public_manifest::tests::canonical_encoding_and_trusted_comparison ... ok
test vault::public_manifest::tests::rejects_duplicate_keys_and_limits ... ok
test vault::public_manifest::tests::rejects_lossy_numbers_before_json_parsing ... ok
test vault::public_manifest::tests::rejects_noncanonical_and_unsorted_entries ... ok
test vault::public_manifest::tests::rejects_shapes_hashes_and_paths ... ok
test vault::public_manifest::tests::rejects_unpaired_surrogates ... ok
test vault::public_manifest::tests::valid_strings_and_integer_boundaries ... ok
test vault::broker::tests::verified_public_scope_persists_across_stream_reconnect_and_refresh ... ok
test vault::public_session_client::tests::failed_handshake_retains_cleanup_handle ... ok
test vault::public_session_client::tests::handshake_and_read_only_tool_allowlist ... ok
test vault::public_session_config::tests::config_parent_rejects_symlink_aliases ... ok
test vault::public_session_config::tests::config_path_overlap_detects_ancestor_and_descendant_aliases ... ok
test vault::public_session_config::tests::fixed_helper_path_rejects_symlinks ... ok
test vault::public_session_config::tests::generation_rejects_noncanonical_manifest_digests ... ok
test vault::public_session_config::tests::generation_uses_the_helper_manifest_domain ... ok
test vault::public_session_config::tests::prepared_catalog_rejects_tampering_and_symlinks ... ok
test vault::public_session_config::tests::private_config_is_exclusive_and_owner_only ... ok
test vault::public_session_helper::tests::bounded_command_captures_success_and_rejects_output_overflow ... ok
test vault::public_session_client::tests::failed_startup_reports_error_and_confirms_reaped_workload ... ok
test vault::public_session_helper::tests::closure_manifest_checks_exact_bytes_before_parsing ... ok
test vault::public_session_helper::tests::closure_manifest_rejects_mutation_during_read ... ok
test vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks ... ok
test vault::public_session_helper::tests::closure_scanner_allows_symlink_staying_inside_listed_root ... ok
test vault::public_session_helper::tests::closure_scanner_rejects_unlisted_symlink_hop_that_reenters ... ok
test vault::public_session_helper::tests::config_rejects_duplicate_fields_and_oversize_input ... ok
test vault::public_session_helper::tests::config_rejects_nonstandard_json_constants ... ok
test vault::public_session_helper::tests::config_requires_exact_fields_and_integer_namespace_fd ... ok
test vault::public_session_helper::tests::current_mount_owner_matches_current_user_namespace ... ok
test vault::public_session_helper::tests::fixed_argv_carries_namespace_fds_and_operator_ids ... ok
test vault::public_session_helper::tests::fixed_plan_has_fixed_mcp_command_and_fd_bindings ... ok
test vault::public_session_helper::tests::fixture_runner_can_inherit_the_outer_process_group ... ok
test vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content ... ok
test vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure ... ok
test vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure ... ok
test vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation ... ok
test vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks ... ok
test vault::public_session_helper::tests::launch_cleans_validated_sources_if_exec_fails ... ok
test vault::public_session_helper::tests::launch_closes_outer_descriptor_when_private_setup_fails ... ok
test vault::public_session_helper::tests::namespace_guard_rejects_regular_files_as_namespace_fds ... ok
test vault::public_session_helper::tests::namespace_guard_rejects_the_current_namespace_pair ... ok
test vault::public_session_helper::tests::namespace_preflight_skips_only_explicit_unshare_failure ... ok
test vault::public_session_helper::tests::original_ext4_root_mount_is_supported_without_nested_mounts ... ok
test vault::public_session_helper::tests::original_source_topology_rejects_nested_mounts_before_binding ... ok
test vault::public_session_helper::tests::scratch_cleanup_never_recurses_after_unmount_failure ... ok
test vault::public_session_helper::tests::state_receipt_requires_the_prepared_closure_digest ... ok
test vault::public_session_helper::tests::bounded_command_kills_and_reaps_a_timed_out_group ... ok
test vault::public_session_helper::tests::tmpfs_scratch_plan_uses_only_private_namespace_mount ... ok
test vault::public_session_helper::tests::synthetic_companion_matches_declared_skill_and_layout ... ok
test vault::public_session_owner::tests::a_reaped_supervisor_exit_zero_does_not_attest_cleanup ... ok
test vault::public_session_owner::tests::cleanup_closes_stderr_with_unknown_flags ... ok
test vault::public_session_owner::tests::cleanup_failure_is_distinct_from_runtime_diagnostic ... ok
test vault::public_session_owner::tests::continuous_stderr_drain_returns_to_caller ... ok
test vault::public_session_owner::tests::expired_deadline_does_not_spawn ... ok
test vault::public_session_owner::tests::invalid_configuration_preserves_completed_owner ... ok
test vault::public_session_owner::tests::late_adoption_is_not_confirmed ... ok
test vault::public_session_owner::tests::real_supervisor_relays_fixture_mcp_and_stops ... ok
test vault::public_session_owner::tests::teardown_timeout_keeps_owner_available_for_retry ... ok
test vault::public_session_prepare::preparation_tests::bounded_runner_preserves_bind_fds_and_closes_execution_fd ... ok
test vault::public_session_prepare::preparation_tests::bounded_runner_stops_on_output_overflow ... ok
test vault::public_session_prepare::preparation_tests::cancellation_stops_preparation_child_and_grandchild ... ok
test vault::public_session_prepare::preparation_tests::catalog_uses_sealed_resources_and_only_public_source ... ok
test vault::public_session_prepare::preparation_tests::config_accepts_digest_and_rejects_duplicate_or_bad_shape ... ok
test vault::public_session_prepare::preparation_tests::manifest_reader_rejects_symlink_replacement ... ok
test vault::public_session_prepare::preparation_tests::preparation_rejects_unsupported_topology_before_writing_state ... ok
test vault::public_session_prepare::preparation_tests::preparation_supervisor_attests_natural_failure_after_reaping ... ok
test vault::public_session_owner::tests::cancellation_stops_supervisor_flooding_stderr ... ok
test vault::public_session_prepare::preparation_tests::preparation_supervisor_reaps_its_process_group_before_success ... ok
test vault::public_session_prepare::preparation_tests::preparation_supervisor_resource_rejects_symlinks ... ok
test vault::public_session_prepare::preparation_tests::receipt_is_exclusive_private_and_matches_serving_schema ... ok
test vault::public_session_prepare::preparation_tests::verification_uses_the_explicit_archive_runtime ... ok
test vault::public_session_prepare::tests::attested_failed_preparation_releases_mirror_without_hiding_failure ... ok
test vault::public_session_prepare::tests::cancelled_caller_keeps_mirror_locked_until_owner_finishes ... ok

running 1 test
test vault::public_session_prepare::tests::killed_owner_leaves_mirror_quarantined ... ok
test vault::public_session_prepare::tests::rejects_extra_fields_and_invalid_digests ... ok
test vault::public_session_prepare::tests::unconfirmed_preparation_quarantines_mirror_inode ... ok
test vault::public_session_prepare::tests::unsupported_quarantine_attribute_fails_closed ... ok
test vault::public_session_prepare_e2e::fresh_public_preparation_binds_verified_archive_and_serves_only_public_fixture ... ignored, host integration: pinned Basic Memory/model and unprivileged user namespaces required
test vault::public_session_supervisor::tests::fixed_argv_parser_rejects_reordered_or_extra_arguments ... ok
test vault::public_session_supervisor::tests::namespace_fd_is_closed_when_post_open_fstat_fails ... ok
test vault::public_session_supervisor::tests::stdio_fd_is_closed_when_original_flags_cannot_be_checked ... ok
test vault::public_session_supervisor::tests::stdio_fd_is_closed_when_post_open_fstat_fails ... ok
test vault::public_session_transport::client_e2e::public_mcp_session_uses_pinned_basic_memory_fixture ... ignored, host integration: pinned Basic Memory/model and unprivileged user namespaces required
test vault::public_session_transport::client_e2e::supervised_public_mcp_client_reads_public_canaries_without_private_fallback ... ok
test vault::public_session_prepare::preparation_tests::preparation_supervisor_rejects_a_live_detached_descendant ... ok
test vault::public_session_transport::tests::blocked_request_write_obeys_deadline ... ok
test vault::public_session_transport::tests::exact_request_limit_and_one_byte_over ... ok
test vault::public_session_transport::tests::aggregate_notification_bytes_cancel_the_transport ... ok
test vault::public_session_transport::tests::exchanges_matching_response_and_stops ... ok
test vault::public_session_transport::tests::exact_response_limit_is_accepted ... ok
test vault::public_session_transport::tests::invalid_outbound_notification_envelopes_are_rejected ... ok
test vault::public_session_transport::tests::invalid_response_cancels_transport ... ok
test vault::public_session_transport::tests::invalid_outbound_request_envelopes_are_rejected ... ok
test vault::public_session_transport::tests::notification_then_response_in_one_write ... ok
test vault::public_session_transport::tests::oversized_response_is_rejected ... ok
test vault::public_session_transport::tests::partial_response_then_eof_is_rejected ... ok
test vault::public_session_transport::tests::oversized_request_fails_before_write ... ok
test vault::public_session_transport::tests::server_request_is_rejected ... ok
test vault::public_session_transport::tests::startup_error_retains_owner_for_cleanup_wait ... ok
test vault::public_session_transport::tests::response_timeout_cancels_transport ... ok
test vault::public_session_transport::tests::too_many_notifications_cancel_the_transport ... ok
test vault::public_stager_tests::archive_traversal_is_rejected_before_extraction ... ok
test vault::public_stager_tests::export_ignore_cannot_omit_public_entries ... ok
test vault::public_stager_tests::inherited_git_environment_does_not_redirect_archive ... ok
test vault::public_stager_tests::public_symlink_is_rejected ... ok
test vault::public_stager_tests::rejects_abbreviated_commit ... ok
test vault::public_stager_tests::stager_main_reports_failures_on_stderr_shape ... ok
test vault::public_session_transport::tests::valid_error_envelope_is_returned ... ok
verified prepared mirror shape, 0 non-Markdown files, and 1 Markdown contents against 1 pinned public files
test vault::public_stager_tests::verified_generation_excludes_private_and_worktree_changes ... ok
test vault::public_verifier_tests::accepts_pinned_fixture_and_round_trips_manifest ... ok
test vault::public_verifier_tests::prepared_shape_enforces_markdown_and_asset_limits ... ok
test vault::public_verifier_tests::prepared_shape_tolerates_permalink_and_final_lf_only ... ok
test vault::public_verifier_tests::batch_and_inventory_prefixes_are_fail_closed ... ok
test vault::public_verifier_tests::rejects_manifest_output_across_a_mount_boundary ... ok
test vault::public_verifier_tests::rejects_symlinked_public_subtree_and_overlong_commits ... ok
test vault::public_verifier_tests::rejects_manifest_output_in_protected_roots ... ok
test vault::public_verifier_tests::rejects_tampered_and_untrusted_manifests ... ok
test vault::public_verifier_tests::rejects_tree_and_mode_drift ... ok
test vault::public_verifier_tests::validates_argument_shapes_and_limits ... ok
test vault::public_verifier_tests::selection_pathlist_failures_are_tight ... ok
test vault::public_verifier_tests::verifier_main_maps_failures_to_exit_one ... ok
test vault::relay::tests::a_refused_socket_fails_once_the_deadline_passes ... ok
test vault::relay::tests::launcher_files_carry_raw_socket_paths ... ok
test vault::relay::tests::malformed_and_notification_frames_are_skipped ... ok
test vault::relay::tests::oversized_frames_stop_the_relay_with_the_size_diagnostic ... ok
test vault::relay::tests::partial_replies_are_forwarded_as_read ... ok
test vault::relay::tests::relay_round_trips_frames_with_the_bearer_token ... ok
test vault::relay::tests::the_bearer_token_replaces_any_client_authorization ... ok
test vault::rules::tests::bounded_worker_times_out_and_rejects_concurrent_work ... ok
test vault::rules::tests::catalog_rejects_partial_results_but_preserves_duplicate_ids ... ok
test vault::rules::tests::catalog_scope_matches_python_selector_patterns ... ok
test vault::rules::tests::project_identity_must_be_an_explicit_slug ... ok
test vault::rules::tests::rule_source_and_selector_json_errors_retain_typed_causes ... ok
test vault::rules::tests::selector_fails_instead_of_returning_a_partial_rule_list ... ok
test vault::rules::tests::selector_fails_when_a_summary_is_missing ... ok
test vault::rules::tests::selector_reads_vault_and_map_with_non_utf8_paths ... ok
test vault::rules::tests::snapshot_pin_is_visible_in_text_for_owner_and_public_selection ... ok
test vault::rules::tests::source_path_must_be_project_relative ... ok
test vault::seed::tests::cleanup_failure_preserves_the_original_failure_and_progress ... ok
test vault::seed::tests::inaccessible_vault_preserves_the_filesystem_cause ... ok
test vault::seed::tests::refuses_a_symlinked_starter_directory ... ok
test vault::seed::tests::refuses_duplicate_ids_before_adding_files ... ok
test vault::seed::tests::seeds_idempotently_without_overwriting_existing_entries ... ok
test vault::seed::tests::starter_manifest_has_unique_paths_and_valid_frontmatter ... ok
test vault::service::tests::explicit_refresh_during_preparation_runs_again_after_the_current_attempt ... ok
test vault::service::tests::failed_pointer_rename_preserves_the_current_session_and_state ... ok
test vault::public_verifier_tests::vault_root_layout_is_enforced ... ok
test vault::service::tests::failed_vault_selection_never_reads_or_changes_the_sample ... ok
test vault::service::tests::live_owner_broker_selects_and_reads_synthetic_internal_and_private_skills ... ignored, requires an isolated vault state dir; run with tests/owner-broker-live-probe.py
test vault::service::tests::local_search_does_not_bind_an_existing_session_without_identity ... ok
test vault::service::tests::failed_pointer_staging_preserves_the_current_generation_binding ... ok
test vault::service::tests::state_boundary_keeps_working_vault_separate ... ok
test vault::service::tests::verification_tokens_are_minted_only_when_a_store_exists_and_are_recycled ... ok
test vault::setup::config::tests::accepts_the_same_path_written_with_home_abbreviation ... ok
test vault::setup::config::tests::merges_config_and_preserves_existing_comments_and_values ... ok
test vault::setup::config::tests::refuses_to_repoint_an_existing_config_name ... ok
test vault::setup::config::tests::saves_config_without_a_vaults_table ... ok
test vault::setup::config::tests::seed_default_round_trips_and_rejects_invalid_values ... ok
test vault::setup::git::tests::adoption_confirmation_digest_tracks_the_previewed_root_entries ... ok
test vault::setup::git::tests::adoption_includes_hidden_runtime_and_lock_entries ... ok
test vault::service::tests::snapshot_install_publishes_pointer_and_session_together ... ok
test vault::setup::git::tests::adoption_keeps_the_backup_private_and_preserves_nested_entries ... ok
test vault::setup::git::tests::adoption_moves_existing_material_into_a_backup_folder ... ok
test vault::setup::git::tests::adoption_preserves_modes_and_symlinks_in_the_verified_backup ... ok
test vault::setup::git::tests::adoption_preview_counts_supported_entries_and_changes_nothing ... ok
test vault::setup::git::tests::adoption_refuses_a_config_file_inside_the_repository ... ok
test vault::setup::git::tests::adoption_refuses_a_folder_that_is_not_a_repository ... ok
test vault::setup::git::tests::adoption_refuses_a_repository_that_already_has_the_complete_vault_layout ... ok
test vault::setup::git::tests::adoption_refuses_a_fifo_without_changing_anything ... ok
test vault::setup::git::tests::adoption_refuses_a_subdirectory_of_a_repository ... ok
test vault::setup::git::tests::adoption_refuses_hardlinked_files_without_changing_anything ... ok
test vault::setup::git::tests::adoption_refuses_root_file_drift_between_confirm_and_move ... ok
test vault::setup::git::tests::adoption_refuses_staged_changes_without_moving_anything ... ok
test vault::setup::git::tests::adoption_rename_preserves_restricted_file_metadata_and_contents ... ok
test vault::setup::git::tests::adoption_requires_confirmation_before_changing_the_repository ... ok
test vault::setup::git::tests::adoption_resolves_config_paths_through_symlinked_parents ... ok
test vault::setup::git::tests::adoption_snapshot_detects_edits_and_symlink_replacement ... ok
test vault::setup::git::tests::adoption_uses_the_next_backup_name_when_one_exists ... ok
test vault::setup::git::tests::commits_only_generated_markers_in_existing_repository ... ok
test vault::setup::git::tests::config_overlap_resolves_symlinked_parents ... ok
test vault::setup::git::tests::clones_a_local_repository_and_keeps_origin ... ok
test vault::setup::git::tests::confirmed_adoption_reports_the_backup_folder ... ok
test vault::setup::git::tests::refuses_nonempty_non_repository_target ... ok
test vault::setup::git::tests::refuses_to_commit_existing_staged_content ... ok
test vault::setup::git::tests::creates_scaffold_commit_without_staging_user_files ... ok
test vault::setup::provider::tests::creates_private_github_org_repository ... ok
test vault::setup::git::tests::tree_fingerprint_detects_a_directory_replaced_by_a_symlink ... ok
test vault::setup::provider::tests::creates_private_gitlab_project_in_nested_namespace ... ok
test vault::setup::tests::accepts_only_supported_clone_transports ... ok
test vault::setup::tests::encodes_nested_gitlab_namespace ... ok
test vault::setup::tests::rejects_remote_urls_with_embedded_credentials ... ok
test vault::setup::tests::selected_path_override_must_match_preview_and_setup_path ... ok
test vault::setup::tests::validates_config_names ... ok
test vault::setup::provider::tests::rejects_personal_github_owner_mismatch_before_creation ... ok
test vault::setup_service::tests::adoption_after_backup_path_is_taken_is_refused ... ok
test vault::setup_service::tests::adoption_after_repository_changes_since_preview_is_refused ... ok
test vault::setup_service::tests::adoption_refuses_an_explicit_config_inside_the_repository ... ok
test vault::setup_service::tests::adoption_after_same_length_rewrite_with_restored_mtime_is_refused ... ok
test vault::setup_service::tests::adoption_with_a_matching_preview_succeeds ... ok
test vault::skills::tests::bundle_catalog_rejects_paths_and_ids_outside_public_bundles ... ok
test vault::skills::tests::bundle_frontmatter_rejects_unclosed_and_duplicate_fields ... ok
test vault::setup_service::tests::adoption_without_a_preview_is_refused_without_changes ... ok
test vault::skills::tests::complete_catalog_supports_exact_selection_over_list_limit ... ok
test vault::skills::tests::inactive_bundle_root_is_captured_for_verification ... ok
test vault::skills::tests::materialization_cleanup_uses_the_open_parent_after_path_replacement ... ok
test vault::skills::tests::materialization_reports_cleanup_failure_without_replacing_primary_error_or_leaving_staged_data ... ok
test vault::skills::tests::materializer_accepts_only_bounded_normalized_skill_uris ... ok
test vault::skills::tests::materializer_accepts_only_public_active_metadata ... ok
test vault::skills::tests::bundle_resource_scan_bounds_empty_directories ... ok
test vault::skills::tests::materializer_rejects_oversized_manifest_responses ... ok
test vault::skills::tests::materializer_requires_root_frontmatter_to_match_the_manifest ... ok
test vault::skills::tests::owner_bundle_catalog_enforces_aggregate_manifest_limits ... ok
test vault::skills::tests::owner_materializer_accepts_internal_visibility_through_the_broker_protocol ... ok
test vault::skills::tests::owner_materializer_rejects_snapshot_and_resource_mismatches_before_publication ... ok
test vault::skills::tests::owner_materializer_requires_matching_active_visibility_metadata ... ok
test vault::skills::tests::owner_materializer_uris_bind_visibility_and_decode_safe_paths ... ok
test vault::skills::tests::public_protocol_combines_standalone_and_bundle_sources ... ok
test vault::skills::tests::snapshot_pin_is_visible_in_text_for_owner_and_public_selection ... ok
test vault::skills::tests::snapshot_root_symlink_replacement_is_rejected ... ok
test vault::skills_api::tests::refresh_keeps_destination_when_commit_matches ... ok
test vault::skills_api::tests::refresh_removes_destination_when_commit_changes ... ok
test vault::skills_api::tests::refresh_without_existing_registration_removes_destination ... ok
test vault::snapshot::tests::existing_legacy_state_is_reused ... ok
test vault::snapshot::tests::invalid_paths_keep_their_messages_and_report_codes ... ok
test vault::snapshot::tests::state_defaults_and_overrides ... ok
test vault::validation::tests::validates_an_isolated_vault_and_reports_invalid_entries ... ok
test vault::skills::tests::materializer_overall_deadline_stops_sequential_mcp_requests_and_kills_launcher ... ok

test result: ok. 336 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 110.67s

     Running unittests src/bin/mcp-relay.rs (target/debug/build/engine/b63566157f0e5d2b/out/mcp_relay-b63566157f0e5d2b)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/public-session-supervisor.rs (target/debug/build/engine/6ccd5313766fc286/out/public_session_supervisor-6ccd5313766fc286)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/sot-supervisor-fixtures.rs (target/debug/build/engine/1974d42f2cdfefdc/out/sot_supervisor_fixtures-1974d42f2cdfefdc)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/lifecycle_exports.rs (target/debug/build/engine/8479558ff47561b7/out/lifecycle_exports-8479558ff47561b7)

running 2 tests
test diagnostic_boundary_preserves_the_engine_error_type ... ok
test lifecycle_operations_use_the_engine_result_at_each_export_path ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/public_session_supervisor.rs (target/debug/build/engine/a88efa15bf3c7bbe/out/public_session_supervisor-a88efa15bf3c7bbe)

running 17 tests
test a_helper_exit_code_cannot_attest_supervisor_cleanup ... ok
test attests_a_normal_eof_exit ... ok
test broker_parent_death_stops_supervisor_and_owned_group ... ok
test exited_leader_does_not_leave_descendant_holding_stdio ... ok
test failed_helper_can_attest_reaped_descendants ... ok
test fixed_argv_namespace_descriptors_and_mcp_lines ... ok
test ignored_sigchld_is_reset_before_child_spawn ... ok
test attestation_waits_for_an_adopted_child_with_closed_stdio ... ok
test nonreading_stderr_client_cannot_block_supervisor_exit ... ok
test oversized_mcp_frame_fails_closed ... ok
test setup_errors_do_not_block_on_nonreading_broker_stderr ... ok
test signal_after_input_eof_still_stops_helper_promptly ... ok
test signal_escalates_when_helper_ignores_sigterm ... ok
test spawning_thread_exit_stops_supervisor_while_parent_lives ... ok
test stderr_is_drained_and_capture_is_capped ... ok
test supervisor_signal_stops_its_owned_group ... ok
test response_after_input_eof_can_exceed_five_seconds ... ok

test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.38s

     Running tests/relay_launcher.rs (target/debug/build/engine/caed4d9acd6ce338/out/relay_launcher-caed4d9acd6ce338)

running 1 test
test the_installed_launcher_relays_requests_end_to_end ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/lib.rs (target/debug/build/macros/fd9e1f105af8b2d8/out/macros-fd9e1f105af8b2d8)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/native_hierarchy/main.rs (target/debug/build/macros/b528b47990f125e0/out/native_hierarchy-b528b47990f125e0)

running 2 tests
test independent_internal_and_public_aliases_keep_the_same_type ... ok
test native_module_hierarchy ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/prelude.rs (target/debug/build/macros/7ba02ac216f280dd/out/prelude-7ba02ac216f280dd)

running 2 tests
test exposes_the_procedural_attribute ... ok
test names_follow_the_module_hierarchy ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/lib.rs (target/debug/build/macros-proc/79641f45f8c84011/out/macros_proc-79641f45f8c84011)

running 4 tests
test module_definition::definition::tests::invalid_generated_alias_keeps_context_and_parser_diagnostic ... ok
test tree::generate::tests::invalid_generated_module_alias_keeps_context_and_parser_diagnostic ... ok
test tree::generate::tests::rejects_internal_collisions_even_when_public_names_differ ... ok
test tree::scan::tests::scanner_accepts_known_error_derives_and_rejects_unknown_derives ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/attributes.rs (target/debug/build/macros-proc/288baffeeebce4ee/out/attributes-288baffeeebce4ee)

running 2 tests
test aliases_cover_item_kinds_and_affixes ... ok
test suffix_and_unaffixed_exports_are_available ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/lib.rs (target/debug/build/selectors/686895d07b73bf47/out/selectors-686895d07b73bf47)

running 5 tests
test tests::generated_module_and_crate_paths_resolve ... ok
test tests::filesystem_io_cause_is_available_through_error_source ... ok
test tests::project_map_parse_cause_is_available_through_error_source ... ok
test tests::rule_catalog_preserves_source_bytes ... ok
test tests::skill_catalog_preserves_source_bytes ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running unittests src/lib.rs (target/debug/build/syscalls/e85786dcc2d3d391/out/syscalls-e85786dcc2d3d391)

running 4 tests
test tests::current_namespaces_report_their_types ... ok
test tests::current_mount_owner_is_the_current_user_namespace ... ok
test tests::inheritable_flags_round_trip ... ok
test tests::regular_files_are_not_namespaces ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/lib.rs (target/debug/build/web-shared/2a1b4cda8858f7c3/out/web_shared-2a1b4cda8858f7c3)

running 5 tests
test content::tests::nix_string_escapes_interpolation ... ok
test content::tests::snippets_fall_back_to_the_placeholder_when_the_app_is_not_running ... ok
test tests::names_resolve ... ok
test content::tests::snippets_place_the_launcher_in_every_surface ... ok
test tests::vault_api_types_follow_the_export_hierarchy ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/lib.rs (target/debug/build/web-topcoat/0bbf2ff7b702d93b/out/web_topcoat-0bbf2ff7b702d93b)

running 24 tests
test local::tests::api_paths_are_exact ... ok
test local::tests::browser_launch_is_single_use_and_expires ... ok
test local::tests::fixed_container_credentials_require_loopback ... ok
test local::tests::issuing_a_browser_bootstrap_requires_and_rotates_the_owner_token ... ok
test local::tests::bearer_carrying_api_requests_pass_the_page_gate ... ok
test local::tests::poisoned_bootstrap_lock_drops_secret_bearing_guard_from_error ... ok
test local::tests::session_cookie_requires_the_exact_name_and_value ... ok
test pages::layout::tests::browser_title_prefixes_each_page_title ... ok
test pages::vault::tests::adoption_preview_and_confirm_work_when_configured ... ok
test pages::vault::tests::adoption_confirm_without_preview_is_refused_when_configured ... ok
test pages::vault::tests::adoption_preview_is_only_for_existing_repositories ... ok
test pages::vault::tests::adoption_preview_shows_resolved_inventory_without_invoking_setup ... ok
test pages::vault::tests::configured_vault_page_links_to_adoption ... ok
test pages::vault::tests::invalid_setup_form_reports_missing_provider_fields_without_invocation ... ok
test pages::vault::tests::local_router_mounts_the_api_v1_surface ... ok
test pages::vault::tests::missing_setup_status_shows_setup_form ... ok
test pages::vault::tests::openbot_grant_requires_explicit_confirmation ... ok
test pages::vault::tests::starter_action_reports_the_result ... ok
test pages::vault::tests::unconfirmed_adoption_is_refused_without_invocation ... ok
test pages::vault::tests::unrelated_setup_error_is_shown_without_setup_form ... ok
test pages::vault::tests::valid_setup_forms_are_mapped_and_submitted ... ok
test pages::vault::tests::validation_action_reports_and_escapes_failure ... ok
test pages::vault::tests::validation_action_reports_the_result ... ok
test pages::vault::tests::local_router_serves_developer_pages ... ok

test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running unittests src/main.rs (target/debug/build/web-topcoat/13be480c47719870/out/web_topcoat-13be480c47719870)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/error_exports.rs (target/debug/build/web-topcoat/b9c9deb476b9e910/out/error_exports-b9c9deb476b9e910)

running 1 test
test error_exports_remain_available ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/server_exports.rs (target/debug/build/web-topcoat/a804da548634a101/out/server_exports-a804da548634a101)

running 4 tests
test footer_links_follow_available_routes ... ok
test public_homepage_links_to_public_resources_without_private_search ... ok
test server_exports_are_available_at_the_crate_root ... ok
test public_site_serves_developer_pages_and_pdf ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

     Running tests/view_exports.rs (target/debug/build/web-topcoat/60f3ed5ee8e59a26/out/view_exports-60f3ed5ee8e59a26)

running 2 tests
test view_hierarchy_exports_topcoat_definitions ... ok
test view_hierarchy_preserves_shared_content_and_module_aliases ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/check_brand.rs (target/debug/build/xtask/f6158a3a426d8fb6/out/check_brand-f6158a3a426d8fb6)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/check_error_exports.rs (target/debug/build/xtask/5c9fc088f4a5a620/out/check_error_exports-5c9fc088f4a5a620)

running 8 tests
test checker::tests::expected_exports_and_private_helper ... ok
test checker::tests::extra_public_and_missing_name ... ok
test checker::tests::glob_is_immediate_error ... ok
test checker::tests::malformed_module_inner_and_missing_proc_macro_inner ... ok
test checker::tests::missing_duplicate_or_nonmodule ... ok
test checker::tests::missing_or_wrong_input ... ok
test checker::tests::private_and_proc_macro ... ok
test checker::tests::cli_status_and_stderr ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running unittests src/bin/check_rules_budget.rs (target/debug/build/xtask/b4558710810ee03a/out/check_rules_budget-b4558710810ee03a)

running 2 tests
test checker::tests::frontmatter_values ... ok
test checker::tests::tokenizer_uses_pinned_nix_cache ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.87s

     Running unittests src/bin/check_rust_api.rs (target/debug/build/xtask/8741d721a56c3552/out/check_rust_api-8741d721a56c3552)

running 3 tests
test driver::tests::failures_continue_without_reusing_stale_json ... ok
test driver::tests::metadata_failure_stops_before_commands ... ok
test driver::tests::select_and_commands ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/check_rust_entry_points.rs (target/debug/build/xtask/de6de711fd238e08/out/check_rust_entry_points-de6de711fd238e08)

running 4 tests
test checker::tests::export_tree_helper_and_impostors ... ok
test checker::tests::missing_keys_and_optional_fields ... ok
test checker::tests::wiring_exceptions_and_error_module ... ok
test checker::tests::cli_reports_all_statuses ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running unittests src/bin/check_rust_public_prelude.rs (target/debug/build/xtask/94b622147d4cac0a/out/check_rust_public_prelude-94b622147d4cac0a)

running 7 tests
test checker::tests::exports_and_aliases ... ok
test checker::tests::cli_contract ... ok
test checker::tests::grouped_import_and_order ... ok
test checker::tests::nested_glob_and_missing_modules ... ok
test checker::tests::leaf_imports_and_exceptions ... ok
test checker::tests::proc_macro_and_invalid_shapes ... ok
test checker::tests::restricted_visibility_and_additional_root_export ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running unittests src/bin/check_skill_companion_bodies.rs (target/debug/build/xtask/e3df318d2d8d397f/out/check_skill_companion_bodies-e3df318d2d8d397f)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/github.rs (target/debug/build/xtask/29164bde707869d2/out/github-29164bde707869d2)

running 11 tests
test tests::api_message_prefers_field_errors ... ok
test tests::absent_pat_is_none ... ok
test tests::finds_fine_grained_pat ... ok
test tests::finds_classic_pat ... ok
test tests::merge_payload_is_squash ... ok
test tests::issue_payload_carries_fields ... ok
test tests::parses_https_origin ... ok
test tests::parses_ssh_origin ... ok
test tests::parses_ssh_scheme_origin ... ok
test tests::rejects_non_github_origin ... ok
test tests::splits_field_assignments ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running unittests src/bin/port_check.rs (target/debug/build/xtask/7e7b0b2955faaf68/out/port_check-7e7b0b2955faaf68)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/public_mirror_content_contract.rs (target/debug/build/xtask/2758dfde545cefc8/out/public_mirror_content_contract-2758dfde545cefc8)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/select_rules.rs (target/debug/build/xtask/828fc96c3c0e1d5a/out/select_rules-828fc96c3c0e1d5a)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/select_skills.rs (target/debug/build/xtask/cfe66de541cc3a2f/out/select_skills-cfe66de541cc3a2f)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/validate_skill_bundles.rs (target/debug/build/xtask/fbf91a0eafa821c3/out/validate_skill_bundles-fbf91a0eafa821c3)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/validate_vault.rs (target/debug/build/xtask/d1e9fb6141053db0/out/validate_vault-d1e9fb6141053db0)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/bin/watch_test_fixture.rs (target/debug/build/xtask/f0f97119d5a2a342/out/watch_test_fixture-f0f97119d5a2a342)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/companion_matcher.rs (target/debug/build/xtask/2a30f38f96baadeb/out/companion_matcher-2a30f38f96baadeb)

running 4 tests
test exact_match_across_chunks_and_line_endings ... ok
test private_newline_normalization ... ok
test trailing_carriage_return_flushes ... ok
test excerpt_boundary_and_full_priority ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/public_mirror_content_contract.rs (target/debug/build/xtask/f52046e9ad1bce12/out/public_mirror_content_contract-f52046e9ad1bce12)

running 2 tests
test audit_reports_unsupported_paths_and_parse_errors ... ok
test sample_vault_entries_are_fully_classified ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests/select_rules.rs (target/debug/build/xtask/6153edf87d16132c/out/select_rules-6153edf87d16132c)

running 10 tests
test block_scopes_and_globs_match ... ok
test catalog_captures_source_and_scope_without_decoding_body ... ok
test matches_explicit_dimensions_and_project_map ... ok
test rejects_duplicate_frontmatter_and_invalid_block_scope_forms ... ok
test rejects_invalid_metadata_even_when_unmatched ... ok
test catalog_enforces_source_limit ... ok
test rejects_symlinked_entries_and_directories ... ok
test rejects_secret_summary_and_bad_paths ... ok
test validates_project_map_and_frontmatter_bounds ... ok
test rejects_tree_over_scan_limit_without_partial_results ... ok

test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s

     Running tests/select_rules_parity.rs (target/debug/build/xtask/36e9af71f841ec24/out/select_rules_parity-36e9af71f841ec24)

running 24 tests
test block_lists_are_supported ... ok
test blank_lines_preserve_block_scope_and_list_items ... ok
test commas_in_block_list_items_are_literal ... ok
test current_macro_rule_is_not_selected_for_other_projects ... ok
test duplicate_top_level_scope_fails_closed ... ok
test invalid_project_slug_fails_closed ... ok
test current_macro_rule_scope_is_self_contained ... ok
test legacy_path_rule_uses_explicit_project_map ... ok
test macro_rule_is_selected_for_mapped_project ... ok
test malformed_block_scope_fails_closed ... ok
test missing_context_does_not_match_scoped_dimensions ... ok
test path_rule_without_project_restriction_is_generic ... ok
test project_map_conflict_fails_closed ... ok
test project_map_narrows_a_multi_project_scope ... ok
test project_scoped_path_rule_requires_exact_project ... ok
test public_catalog_captures_scope_and_all_note_bytes ... ok
test public_guides_follow_their_published_scopes ... ok
test quoted_and_multi_item_inline_lists_are_supported ... ok
test secret_like_summary_is_not_delivered ... ok
test selector_ignores_malformed_memory_entries ... ok
test selector_rejects_symlinked_rule_files ... ok
test selector_rejects_symlinked_rules_directory ... ok
test single_star_does_not_cross_a_path_separator ... ok
test public_catalog_bounds_aggregate_source_bytes ... ok

test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.37s

     Running tests/select_skills.rs (target/debug/build/xtask/9113ffd5cb0f8c7b/out/select_skills-9113ffd5cb0f8c7b)

running 8 tests
test catalog_includes_source_bytes ... ok
test active_skill_yaml_lists_fail_closed_on_non_strings_and_malformed_quotes ... ok
test filters_by_id_and_version ... ok
test rejects_secret_like_title ... ok
test selects_active_skill ... ok
test selects_rules_area_and_rejects_wrong_prefix ... ok
test unfiltered_listing_preserves_duplicate_ids_but_exact_selection_rejects_them ... ok
test exact_selection_scans_all_entries_and_catalog_is_not_limited_to_fifty ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.43s

     Running tests/select_skills_parity.rs (target/debug/build/xtask/006624292271a1bf/out/select_skills_parity-006624292271a1bf)

running 45 tests
test adjacent_double_quoted_list_strings_are_rejected_by_both_parsers ... ok
test active_summary_tracks_version_revisions ... ok
test area_memory_selects_active_entries ... ok
test area_id_filter ... ok
test area_path_filter ... ok
test area_rules_rejects_inactive_rules ... ok
test area_rules_selects_active_rules ... ok
test area_visibility_mismatch_fails ... ok
test area_skills_defaults_to_skills ... ok
test catalog_captures_inactive_source_without_selecting_it ... ok
test catalog_bounds_aggregate_active_and_inactive_source_bytes ... ok
test catalog_size_limit_returns_no_partial_output ... ok
test empty_quoted_skill_list_items_are_rejected_in_flow_and_block_forms ... ok
test exact_id_rejects_invalid_identifiers_and_inactive_skills ... ok
test catalog_is_complete_over_listing_limit_and_validates_all_entries ... ok
test indented_continuation_after_inline_skill_list_is_rejected_by_both_parsers ... ok
test invalid_id_for_rules_area_rejected ... ok
test invalid_version_rejected ... ok
test large_skill_body_does_not_exceed_the_frontmatter_limit ... ok
test malformed_active_metadata_fails_closed ... ok
test malformed_quoted_summaries_are_rejected_by_both_parsers ... ok
test more_than_fifty_entries_returns_no_partial_list ... ok
test non_string_summary_metadata_is_rejected_by_selector_and_validator ... ok
test nonexistent_area_returns_empty ... ok
test optional_metadata_uses_the_shared_bundle_schema_validator ... ok
test owner_visibility_selects_only_active_skills_at_requested_level ... ok
test plain_summary_may_end_with_a_quote_character ... ok
test required_skill_lists_and_string_types_are_checked ... ok
test returns_only_sorted_active_public_summaries ... ok
test same_id_different_versions_without_version_filter_errors ... ok
test secret_like_public_summary_fails_closed ... ok
test symlinked_skill_path_fails_closed ... ok
test tags_publications_and_optional_sot_fields_are_preserved ... ok
test unfiltered_listing_retains_duplicate_ids ... ok
test unknown_frontmatter_fails_closed_for_portable_record_delivery ... ok
test unknown_lifecycle_or_status_fails_closed ... ok
test unrepresentable_published_metadata_fails_closed_for_record_delivery ... ok
test version_does_not_match_different_version ... ok
test version_selects_matching_skill ... ok
test version_selects_only_matching_version ... ok
test version_without_id_rejected ... ok
test visibility_must_match_the_public_skill_path ... ok
test yaml_hex_escapes_in_quoted_lists_match_validator ... ok
test yaml_numeric_list_values_are_rejected_like_the_validator ... ok
test exact_id_scans_all_entries_and_rejects_duplicate_matches ... ok

test result: ok. 45 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.17s

     Running tests/validate_vault_cli.rs (target/debug/build/xtask/1dcff58c7c952342/out/validate_vault_cli-1dcff58c7c952342)

running 4 tests
test bad_arguments_exit_two ... ok
test default_selection_uses_project_notes ... ok
test explicit_vault_root_flag ... ok
test vault_selection_precedence ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

   Doc-tests api

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests cli

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests configuration

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests content

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests engine

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests macros

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests macros_proc

running 6 tests
test macros/procedural/src/module_definition/README.md - (line 29) - compile fail ... ok
test macros/procedural/src/module_definition/README.md - (line 16) - compile fail ... ok
test macros/procedural/src/module_definition/README.md - (line 42) - compile fail ... ok
test macros/procedural/src/module_definition/README.md - (line 54) - compile fail ... ok
test macros/procedural/src/module_definition/README.md - (line 6) - compile fail ... ok
test macros/procedural/src/module_definition/README.md - (line 63) - compile fail ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s

   Doc-tests selectors

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests syscalls

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests web_shared

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests web_topcoat

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

```
