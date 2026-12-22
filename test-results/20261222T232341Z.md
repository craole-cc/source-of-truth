# Engine test results — 20261222T232341Z

## Environment
```
hostname:  TheOracle
uname:     Linux TheOracle 7.0.0-1017-oracle #21-Ubuntu SMP PREEMPT Fri Nov 13 03:06:21 UTC 2026 aarch64 GNU/Linux
rustc:     rustc 1.102.0-nightly (739adecd4 2026-11-24)
cargo:     cargo 1.102.0-nightly (ae8f06eb4 2026-11-21)
git head:  1424194
git status:
?? test-results/20261222T232341Z.md
git index health (owner:group mode path):
  craole-cc:craole-cc 775 .git
  craole-cc:craole-cc 664 .git/index
  craole-cc:craole-cc 664 .git/HEAD
TMPDIR:    [/tmp/nix-shell.AX15Q0]
temp dir:  /tmp/nix-shell.AX15Q0
Filesystem     Type  1K-blocks   Used Available Use% Mounted on
tmpfs          tmpfs   6105336 400268   5705068   7% /tmp
mount opts: findmnt unavailable
exec probe in temp dir: OK (exec-probe-ok)
clock stamps of two immediate touches:
  2026-12-22 23:23:41.759041814 +0000
  2026-12-22 23:23:41.759041814 +0000
bwrap:    /nix/store/2fy5vmnvn28vwi8y8ppypgwn350y1ixa-bubblewrap-0.13.1/bin/bwrap
unshare:  /nix/store/m23bhbr38k1fhh3q2lwd27p7qa3kxvd1-util-linux-2.42.4-bin/bin/unshare
git:      /nix/store/vbkvb88ygr02zxmgzpgjn4bg66kn214b-git-2.56.1/bin/git
python3:  /nix/store/7zh204rrcafgx19i6gnvff9vy1vpw53g-python3-3.14.10-env/bin/python3
nix:      /nix/var/nix/profiles/default/bin/nix
```

## Syscall probe (python3 os.open = open(2))
```
python: 3.14.10
  O_PATH = 0o10000000 (0x200000)
  O_NOFOLLOW = 0o100000 (0x8000)
  O_DIRECTORY = 0o40000 (0x4000)
  O_CLOEXEC = 0o2000000 (0x80000)
  O_NONBLOCK = 0o4000 (0x800)

probe dir: /tmp/nix-shell.AX15Q0/sot-probe/state_root
  dir  O_RDONLY: OK (fd=3)
  dir  O_RDONLY|O_DIRECTORY|O_CLOEXEC: OK (fd=3)
  dir  O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC: OK (fd=3)
  dir  O_RDONLY|O_PATH|O_NOFOLLOW: OK (fd=3)
  dir  O_RDONLY|O_PATH|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC: OK (fd=3)
  symlink O_NOFOLLOW: errno 40 (ELOOP) — expected ELOOP(40)
  exec empty 0700 stub: errno 8 (ENOEXEC) Exec format error

mount ancestry walk from /tmp/nix-shell.AX15Q0/sot-probe/state_root:
  dev=47 ino=231581 mnt_id=150
  dev=47 ino=231580 mnt_id=150
  dev=47 ino=210970 mnt_id=150
  dev=47 ino=1 mnt_id=150
  -> BOUNDARY: parent mnt_id=34 differs (this is what the verifier rejects)
  dev=2049 ino=2 mnt_id=34
  -> reached root
```

## Build (cargo build -p engine --bins)
```
   Compiling web-topcoat v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/web/topcoat)
   Compiling engine v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/engine)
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
    --> controller/engine/src/vault/public_verifier.rs:1657:11
     |
1657 |   let mut cursor = try_clone_fd(&file_fd)?;
     |       ----^^^^^^
     |       |
     |       help: remove this `mut`
     |
     = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

warning: value assigned to `manifest_active` is never read
    --> controller/engine/src/vault/public_verifier.rs:2118:5
     |
2118 |     manifest_active = false;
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

warning: constant `CHUNK_BYTES` is never used
  --> controller/engine/src/vault/public_verifier.rs:45:18
   |
45 | pub(crate) const CHUNK_BYTES: usize = 64 * 1024;
   |                  ^^^^^^^^^^^

warning: constant `DEFAULT_MAX_ENTRIES` is never used
  --> controller/engine/src/vault/public_verifier.rs:46:18
   |
46 | pub(crate) const DEFAULT_MAX_ENTRIES: u64 = 100_000;
   |                  ^^^^^^^^^^^^^^^^^^^

warning: constant `DEFAULT_MAX_FILE_BYTES` is never used
  --> controller/engine/src/vault/public_verifier.rs:47:18
   |
47 | pub(crate) const DEFAULT_MAX_FILE_BYTES: u64 = 256 * 1024...
   |                  ^^^^^^^^^^^^^^^^^^^^^^

warning: constant `DEFAULT_MAX_TOTAL_BYTES` is never used
  --> controller/engine/src/vault/public_verifier.rs:48:18
   |
48 | pub(crate) const DEFAULT_MAX_TOTAL_BYTES: u64 = 2 * 1024 ...
   |                  ^^^^^^^^^^^^^^^^^^^^^^^

warning: constant `DEFAULT_MAX_SHAPE_PATH_BYTES` is never used
  --> controller/engine/src/vault/public_verifier.rs:49:18
   |
49 | pub(crate) const DEFAULT_MAX_SHAPE_PATH_BYTES: u64 = 64 *...
   |                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^

warning: constant `DEFAULT_TIMEOUT_SECONDS` is never used
  --> controller/engine/src/vault/public_verifier.rs:50:18
   |
50 | pub(crate) const DEFAULT_TIMEOUT_SECONDS: f64 = 120.0;
   |                  ^^^^^^^^^^^^^^^^^^^^^^^

warning: constant `DEFAULT_MAX_MARKDOWN_CONTRACT_BYTES` is never used
  --> controller/engine/src/vault/public_verifier.rs:51:18
   |
51 | pub(crate) const DEFAULT_MAX_MARKDOWN_CONTRACT_BYTES: u64...
   |                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

warning: constant `DEFAULT_MAX_MANIFEST_BYTES` is never used
  --> controller/engine/src/vault/public_verifier.rs:52:18
   |
52 | pub(crate) const DEFAULT_MAX_MANIFEST_BYTES: u64 = 16 * 1...
   |                  ^^^^^^^^^^^^^^^^^^^^^^^^^^

warning: constant `MAX_MANIFEST_BYTES` is never used
  --> controller/engine/src/vault/public_verifier.rs:53:18
   |
53 | pub(crate) const MAX_MANIFEST_BYTES: u64 = 32 * 1024 * 1024;
   |                  ^^^^^^^^^^^^^^^^^^

warning: constant `MAX_MANIFEST_ENTRIES` is never used
  --> controller/engine/src/vault/public_verifier.rs:54:18
   |
54 | pub(crate) const MAX_MANIFEST_ENTRIES: u64 = 100_000;
   |                  ^^^^^^^^^^^^^^^^^^^^

warning: constant `MAX_PATH_BYTES` is never used
  --> controller/engine/src/vault/public_verifier.rs:55:18
   |
55 | pub(crate) const MAX_PATH_BYTES: usize = 32 * 1024;
   |                  ^^^^^^^^^^^^^^

warning: constant `MAX_DEPTH` is never used
  --> controller/engine/src/vault/public_verifier.rs:56:18
   |
56 | pub(crate) const MAX_DEPTH: usize = 128;
   |                  ^^^^^^^^^

warning: constant `MANIFEST_SCHEMA` is never used
  --> controller/engine/src/vault/public_verifier.rs:57:18
   |
57 | pub(crate) const MANIFEST_SCHEMA: &str = "sot-public-tree...
   |                  ^^^^^^^^^^^^^^^

warning: struct `VerifyError` is never constructed
  --> controller/engine/src/vault/public_verifier.rs:62:19
   |
62 | pub(crate) struct VerifyError(pub String);
   |                   ^^^^^^^^^^^

warning: type alias `Result` is never used
  --> controller/engine/src/vault/public_verifier.rs:64:17
   |
64 | pub(crate) type Result<T> = std::result::Result<T, Verify...
   |                 ^^^^^^

warning: function `fail` is never used
  --> controller/engine/src/vault/public_verifier.rs:66:15
   |
66 | pub(crate) fn fail<T>(message: impl Into<String>) -> Resu...
   |               ^^^^

warning: struct `Deadline` is never constructed
  --> controller/engine/src/vault/public_verifier.rs:78:19
   |
78 | pub(crate) struct Deadline {
   |                   ^^^^^^^^

warning: associated items `new` and `remaining` are never used
  --> controller/engine/src/vault/public_verifier.rs:84:17
   |
83 | impl Deadline {
   | ------------- associated items in this implementation
84 |   pub(crate) fn new(seconds: f64) -> Self {
   |                 ^^^
...
91 |   pub(crate) fn remaining(&self) -> Result<f64> {
   |                 ^^^^^^^^^

warning: function `remaining` is never used
   --> controller/engine/src/vault/public_verifier.rs:100:15
    |
100 | pub(crate) fn remaining(deadline: &Deadline) -> Result<f...
    |               ^^^^^^^^^

warning: struct `Sha1` is never constructed
   --> controller/engine/src/vault/public_verifier.rs:106:19
    |
106 | pub(crate) struct Sha1 {
    |                   ^^^^

warning: associated items `new`, `update`, `finish`, and `compress` are never used
   --> controller/engine/src/vault/public_verifier.rs:114:17
    |
113 | impl Sha1 {
    | --------- associated items in this implementation
114 |   pub(crate) fn new() -> Self {
    |                 ^^^
...
123 |   pub(crate) fn update(&mut self, mut data: &[u8]) {
    |                 ^^^^^^
...
150 |   pub(crate) fn finish(mut self) -> [u8; 20] {
    |                 ^^^^^^
...
168 |   fn compress(&mut self, block: &[u8; 64]) {
    |      ^^^^^^^^

warning: function `hex_encode` is never used
   --> controller/engine/src/vault/public_verifier.rs:210:15
    |
210 | pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    |               ^^^^^^^^^^

warning: function `hash_blob` is never used
   --> controller/engine/src/vault/public_verifier.rs:220:15
    |
220 | pub(crate) fn hash_blob(data: &[u8]) -> (String, String) {
    |               ^^^^^^^^^

warning: enum `Json` is never used
   --> controller/engine/src/vault/public_verifier.rs:234:17
    |
234 | pub(crate) enum Json {
    |                 ^^^^

warning: methods `as_str`, `as_array`, `as_object`, and `is_float_like` are never used
   --> controller/engine/src/vault/public_verifier.rs:244:17
    |
243 | impl Json {
    | --------- methods in this implementation
244 |   pub(crate) fn as_str(&self) -> Option<&str> {
    |                 ^^^^^^
...
251 |   pub(crate) fn as_array(&self) -> Option<&Vec<Json>> {
    |                 ^^^^^^^^
...
258 |   pub(crate) fn as_object(&self) -> Option<&BTreeMap<Str...
    |                 ^^^^^^^^^
...
265 |   pub(crate) fn is_float_like(&self) -> bool {
    |                 ^^^^^^^^^^^^^

warning: function `ensure_ascii_string` is never used
   --> controller/engine/src/vault/public_verifier.rs:270:15
    |
270 | pub(crate) fn ensure_ascii_string(value: &str) -> String {
    |               ^^^^^^^^^^^^^^^^^^^

warning: function `canonical_json` is never used
   --> controller/engine/src/vault/public_verifier.rs:302:15
    |
302 | pub(crate) fn canonical_json(value: &Json) -> String {
    |               ^^^^^^^^^^^^^^

warning: function `canonical_json_document` is never used
   --> controller/engine/src/vault/public_verifier.rs:337:15
    |
337 | pub(crate) fn canonical_json_document(value: &Json) -> S...
    |               ^^^^^^^^^^^^^^^^^^^^^^^

warning: function `parse_json_strict` is never used
   --> controller/engine/src/vault/public_verifier.rs:343:15
    |
343 | pub(crate) fn parse_json_strict(data: &[u8]) -> Result<J...
    |               ^^^^^^^^^^^^^^^^^

warning: struct `JsonParser` is never constructed
   --> controller/engine/src/vault/public_verifier.rs:365:8
    |
365 | struct JsonParser<'a> {
    |        ^^^^^^^^^^

warning: multiple methods are never used
   --> controller/engine/src/vault/public_verifier.rs:371:6
    |
370 | impl JsonParser<'_> {
    | ------------------- methods in this implementation
371 |   fn peek(&self) -> Option<u8> {
    |      ^^^^
...
375 |   fn skip_whitespace(&mut self) {
    |      ^^^^^^^^^^^^^^^
...
381 |   fn expect(&mut self, byte: u8) -> Result<()> {
    |      ^^^^^^
...
390 |   fn parse_value(&mut self) -> Result<Json> {
    |      ^^^^^^^^^^^
...
412 |   fn parse_literal(&mut self, literal: &str) -> Result<(...
    |      ^^^^^^^^^^^^^
...
421 |   fn parse_number(&mut self) -> Result<Json> {
    |      ^^^^^^^^^^^^
...
466 |   fn parse_string(&mut self) -> Result<String> {
    |      ^^^^^^^^^^^^
...
576 |   fn parse_hex4(&mut self) -> Result<u32> {
    |      ^^^^^^^^^^
...
588 |   fn parse_array(&mut self) -> Result<Json> {
    |      ^^^^^^^^^^^
...
611 |   fn parse_object(&mut self) -> Result<Json> {
    |      ^^^^^^^^^^^^

warning: function `utf8_length` is never used
   --> controller/engine/src/vault/public_verifier.rs:643:4
    |
643 | fn utf8_length(first: u8) -> usize {
    |    ^^^^^^^^^^^

warning: function `git_environment` is never used
   --> controller/engine/src/vault/public_verifier.rs:657:15
    |
657 | pub(crate) fn git_environment(command: &mut Command) {
    |               ^^^^^^^^^^^^^^^

warning: function `wait_with_deadline` is never used
   --> controller/engine/src/vault/public_verifier.rs:671:4
    |
671 | fn wait_with_deadline(child: &mut Child, deadline: &Dead...
    |    ^^^^^^^^^^^^^^^^^^

warning: function `git_output` is never used
   --> controller/engine/src/vault/public_verifier.rs:696:15
    |
696 | pub(crate) fn git_output(
    |               ^^^^^^^^^^

warning: function `git_path_output` is never used
   --> controller/engine/src/vault/public_verifier.rs:725:15
    |
725 | pub(crate) fn git_path_output(output: Vec<u8>, label: &s...
    |               ^^^^^^^^^^^^^^^

warning: function `relative_components` is never used
   --> controller/engine/src/vault/public_verifier.rs:737:15
    |
737 | pub(crate) fn relative_components(path: &[u8]) -> Result...
    |               ^^^^^^^^^^^^^^^^^^^

warning: function `validate_vault_path` is never used
   --> controller/engine/src/vault/public_verifier.rs:757:15
    |
757 | pub(crate) fn validate_vault_path(path: &str) -> Result<...
    |               ^^^^^^^^^^^^^^^^^^^

warning: function `directory_flags` is never used
   --> controller/engine/src/vault/public_verifier.rs:776:4
    |
776 | fn directory_flags() -> rustix::fs::OFlags {
    |    ^^^^^^^^^^^^^^^

warning: function `open_directory` is never used
   --> controller/engine/src/vault/public_verifier.rs:783:15
    |
783 | pub(crate) fn open_directory(path: &[u8]) -> Result<rust...
    |               ^^^^^^^^^^^^^^

warning: function `open_relative` is never used
   --> controller/engine/src/vault/public_verifier.rs:800:15
    |
800 | pub(crate) fn open_relative(
    |               ^^^^^^^^^^^^^

warning: function `open_relative_directory` is never used
   --> controller/engine/src/vault/public_verifier.rs:820:15
    |
820 | pub(crate) fn open_relative_directory(
    |               ^^^^^^^^^^^^^^^^^^^^^^^

warning: function `try_clone_fd` is never used
   --> controller/engine/src/vault/public_verifier.rs:831:4
    |
831 | fn try_clone_fd(fd: &rustix::fd::OwnedFd) -> Result<rust...
    |    ^^^^^^^^^^^^

warning: function `open_relative_no_message` is never used
   --> controller/engine/src/vault/public_verifier.rs:838:4
    |
838 | fn open_relative_no_message(
    |    ^^^^^^^^^^^^^^^^^^^^^^^^

warning: function `fstat` is never used
   --> controller/engine/src/vault/public_verifier.rs:850:4
    |
850 | fn fstat(fd: &rustix::fd::OwnedFd) -> Result<rustix::fs:...
    |    ^^^^^

warning: struct `StableStat` is never constructed
   --> controller/engine/src/vault/public_verifier.rs:857:19
    |
857 | pub(crate) struct StableStat {
    |                   ^^^^^^^^^^

warning: function `stable_stat` is never used
   --> controller/engine/src/vault/public_verifier.rs:868:4
    |
868 | fn stable_stat(metadata: &rustix::fs::Stat) -> StableStat {
    |    ^^^^^^^^^^^

warning: function `mode_is_dir` is never used
   --> controller/engine/src/vault/public_verifier.rs:881:4
    |
881 | fn mode_is_dir(mode: u32) -> bool {
    |    ^^^^^^^^^^^

warning: function `mode_is_file` is never used
   --> controller/engine/src/vault/public_verifier.rs:885:4
    |
885 | fn mode_is_file(mode: u32) -> bool {
    |    ^^^^^^^^^^^^

warning: struct `Limits` is never constructed
   --> controller/engine/src/vault/public_verifier.rs:891:19
    |
891 | pub(crate) struct Limits {
    |                   ^^^^^^

warning: associated function `new` is never used
   --> controller/engine/src/vault/public_verifier.rs:901:17
    |
900 | impl Limits {
    | ----------- associated function in this implementation
901 |   pub(crate) fn new(
    |                 ^^^

warning: struct `FileHashes` is never constructed
   --> controller/engine/src/vault/public_verifier.rs:919:19
    |
919 | pub(crate) struct FileHashes {
    |                   ^^^^^^^^^^

warning: function `hash_stream` is never used
   --> controller/engine/src/vault/public_verifier.rs:928:15
    |
928 | pub(crate) fn hash_stream(
    |               ^^^^^^^^^^^

warning: struct `TreeRecord` is never constructed
   --> controller/engine/src/vault/public_verifier.rs:988:19
    |
988 | pub(crate) struct TreeRecord {
    |                   ^^^^^^^^^^

warning: type alias `RecordMap` is never used
   --> controller/engine/src/vault/public_verifier.rs:995:17
    |
995 | pub(crate) type RecordMap = BTreeMap<Vec<u8>, (Vec<u8>, ...
    |                 ^^^^^^^^^

warning: function `git_records` is never used
   --> controller/engine/src/vault/public_verifier.rs:997:15
    |
997 | pub(crate) fn git_records(
    |               ^^^^^^^^^^^

warning: function `selected_tree_id` is never used
    --> controller/engine/src/vault/public_verifier.rs:1067:15
     |
1067 | pub(crate) fn selected_tree_id(
     |               ^^^^^^^^^^^^^^^^

warning: function `parse_hex_oid` is never used
    --> controller/engine/src/vault/public_verifier.rs:1188:15
     |
1188 | pub(crate) fn parse_hex_oid(text: &str) -> Option<usize> {
     |               ^^^^^^^^^^^^^

warning: function `count_tree_entries` is never used
    --> controller/engine/src/vault/public_verifier.rs:1200:15
     |
1200 | pub(crate) fn count_tree_entries(
     |               ^^^^^^^^^^^^^^^^^^

warning: function `read_directory` is never used
    --> controller/engine/src/vault/public_verifier.rs:1244:4
     |
1244 | fn read_directory(directory_fd: &rustix::fd::OwnedFd) -...
     |    ^^^^^^^^^^^^^^

warning: function `stat_at` is never used
    --> controller/engine/src/vault/public_verifier.rs:1262:4
     |
1262 | fn stat_at(directory_fd: &rustix::fd::OwnedFd, name: &[...
     |    ^^^^^^^

warning: type alias `Shape` is never used
    --> controller/engine/src/vault/public_verifier.rs:1269:17
     |
1269 | pub(crate) type Shape = BTreeSet<(Vec<u8>, Vec<u8>)>;
     |                 ^^^^^

warning: function `tree_shape` is never used
    --> controller/engine/src/vault/public_verifier.rs:1271:15
     |
1271 | pub(crate) fn tree_shape(
     |               ^^^^^^^^^^

warning: type alias `ManifestEntry` is never used
    --> controller/engine/src/vault/public_verifier.rs:1330:17
     |
1330 | pub(crate) type ManifestEntry = (Vec<u8>, Vec<u8>, Vec<...
     |                 ^^^^^^^^^^^^^

warning: function `manifest_payload` is never used
    --> controller/engine/src/vault/public_verifier.rs:1332:15
     |
1332 | pub(crate) fn manifest_payload(
     |               ^^^^^^^^^^^^^^^^

warning: function `manifest_document` is never used
    --> controller/engine/src/vault/public_verifier.rs:1390:15
     |
1390 | pub(crate) fn manifest_document(payload: &Json, max_byt...
     |               ^^^^^^^^^^^^^^^^^

warning: function `parse_manifest` is never used
    --> controller/engine/src/vault/public_verifier.rs:1409:15
     |
1409 | pub(crate) fn parse_manifest(data: &[u8], max_bytes: u6...
     |               ^^^^^^^^^^^^^^

warning: function `base64_encode` is never used
    --> controller/engine/src/vault/public_verifier.rs:1532:15
     |
1532 | pub(crate) fn base64_encode(data: &[u8]) -> String {
     |               ^^^^^^^^^^^^^

warning: function `base64_decode` is never used
    --> controller/engine/src/vault/public_verifier.rs:1557:15
     |
1557 | pub(crate) fn base64_decode(text: &str) -> std::result:...
     |               ^^^^^^^^^^^^^

warning: function `read_manifest` is never used
    --> controller/engine/src/vault/public_verifier.rs:1616:15
     |
1616 | pub(crate) fn read_manifest(path: &str, max_bytes: u64,...
     |               ^^^^^^^^^^^^^

warning: function `write_manifest` is never used
    --> controller/engine/src/vault/public_verifier.rs:1683:15
     |
1683 | pub(crate) fn write_manifest(path: &str, data: &[u8], p...
     |               ^^^^^^^^^^^^^^

warning: struct `ProtectedRoots` is never constructed
    --> controller/engine/src/vault/public_verifier.rs:1766:19
     |
1766 | pub(crate) struct ProtectedRoots {
     |                   ^^^^^^^^^^^^^^

warning: function `directory_mount_id` is never used
    --> controller/engine/src/vault/public_verifier.rs:1773:15
     |
1773 | pub(crate) fn directory_mount_id(fd: &rustix::fd::Owned...
     |               ^^^^^^^^^^^^^^^^^^

warning: function `mount_uniform_ancestry` is never used
    --> controller/engine/src/vault/public_verifier.rs:1807:15
     |
1807 | pub(crate) fn mount_uniform_ancestry(path: &[u8]) -> bo...
     |               ^^^^^^^^^^^^^^^^^^^^^^

warning: function `set_directory_mount_id` is never used
    --> controller/engine/src/vault/public_verifier.rs:1822:15
     |
1822 | pub(crate) fn set_directory_mount_id(
     |               ^^^^^^^^^^^^^^^^^^^^^^

warning: function `ensure_output_parent_outside` is never used
    --> controller/engine/src/vault/public_verifier.rs:1828:4
     |
1828 | fn ensure_output_parent_outside(
     |    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^

warning: function `verify_manifest` is never used
    --> controller/engine/src/vault/public_verifier.rs:1865:15
     |
1865 | pub(crate) fn verify_manifest(
     |               ^^^^^^^^^^^^^^^

warning: type alias `Selection` is never used
    --> controller/engine/src/vault/public_verifier.rs:1885:17
     |
1885 | pub(crate) type Selection = (Vec<u8>, Vec<u8>);
     |                 ^^^^^^^^^

warning: function `load_selections` is never used
    --> controller/engine/src/vault/public_verifier.rs:1887:15
     |
1887 | pub(crate) fn load_selections(
     |               ^^^^^^^^^^^^^^^

warning: struct `RootReport` is never constructed
    --> controller/engine/src/vault/public_verifier.rs:1942:19
     |
1942 | pub(crate) struct RootReport {
     |                   ^^^^^^^^^^

warning: function `verify_root` is never used
    --> controller/engine/src/vault/public_verifier.rs:1948:15
     |
1948 | pub(crate) fn verify_root(
     |               ^^^^^^^^^^^

warning: function `verify_file` is never used
    --> controller/engine/src/vault/public_verifier.rs:2127:4
     |
2127 | fn verify_file(
     |    ^^^^^^^^^^^

warning: function `is_markdown` is never used
    --> controller/engine/src/vault/public_verifier.rs:2152:4
     |
2152 | fn is_markdown(path: &[u8]) -> bool {
     |    ^^^^^^^^^^^

warning: function `open_shape_file` is never used
    --> controller/engine/src/vault/public_verifier.rs:2160:4
     |
2160 | fn open_shape_file(root: &[u8], path: &[u8]) -> Result<...
     |    ^^^^^^^^^^^^^^^

warning: function `verify_prepared_assets` is never used
    --> controller/engine/src/vault/public_verifier.rs:2170:15
     |
2170 | pub(crate) fn verify_prepared_assets(
     |               ^^^^^^^^^^^^^^^^^^^^^^

warning: function `read_chunk` is never used
    --> controller/engine/src/vault/public_verifier.rs:2225:4
     |
2225 | fn read_chunk(fd: &mut rustix::fd::OwnedFd, label: &str...
     |    ^^^^^^^^^^

warning: function `open_relative_file` is never used
    --> controller/engine/src/vault/public_verifier.rs:2235:4
     |
2235 | fn open_relative_file(root_fd: &rustix::fd::OwnedFd, pa...
     |    ^^^^^^^^^^^^^^^^^^

warning: function `read_prepared_markdown` is never used
    --> controller/engine/src/vault/public_verifier.rs:2263:15
     |
2263 | pub(crate) fn read_prepared_markdown(
     |               ^^^^^^^^^^^^^^^^^^^^^^

warning: function `read_stable_file` is never used
    --> controller/engine/src/vault/public_verifier.rs:2333:4
     |
2333 | fn read_stable_file(
     |    ^^^^^^^^^^^^^^^^

warning: function `verify_served_entry` is never used
    --> controller/engine/src/vault/public_verifier.rs:2374:15
     |
2374 | pub(crate) fn verify_served_entry(
     |               ^^^^^^^^^^^^^^^^^^^

warning: function `hash_blob_with` is never used
    --> controller/engine/src/vault/public_verifier.rs:2431:15
     |
2431 | pub(crate) fn hash_blob_with(object_format: &str, data:...
     |               ^^^^^^^^^^^^^^

warning: function `parse_served_batch` is never used
    --> controller/engine/src/vault/public_verifier.rs:2446:15
     |
2446 | pub(crate) fn parse_served_batch(raw: &[u8]) -> Result<...
     |               ^^^^^^^^^^^^^^^^^^

warning: function `verify_served_batch` is never used
    --> controller/engine/src/vault/public_verifier.rs:2517:15
     |
2517 | pub(crate) fn verify_served_batch(
     |               ^^^^^^^^^^^^^^^^^^^

warning: struct `Args` is never constructed
    --> controller/engine/src/vault/public_verifier.rs:2640:19
     |
2640 | pub(crate) struct Args {
     |                   ^^^^

warning: function `parse_args` is never used
    --> controller/engine/src/vault/public_verifier.rs:2664:15
     |
2664 | pub(crate) fn parse_args(argv: &[String]) -> Result<Arg...
     |               ^^^^^^^^^^

warning: function `run` is never used
    --> controller/engine/src/vault/public_verifier.rs:2809:15
     |
2809 | pub(crate) fn run(args: &Args, stdin: &mut dyn Read) ->...
     |               ^^^

warning: function `run_with` is never used
    --> controller/engine/src/vault/public_verifier.rs:2813:15
     |
2813 | pub(crate) fn run_with(
     |               ^^^^^^^^

warning: function `read_all` is never used
    --> controller/engine/src/vault/public_verifier.rs:3064:4
     |
3064 | fn read_all(stdin: &mut dyn Read, buffer: &mut [u8]) ->...
     |    ^^^^^^^^

warning: function `verifier_main_with` is never used
    --> controller/engine/src/vault/public_verifier.rs:3081:15
     |
3081 | pub(crate) fn verifier_main_with(argv: &[String], stdin...
     |               ^^^^^^^^^^^^^^^^^^

warning: function `verifier_main` is never used
    --> controller/engine/src/vault/public_verifier.rs:3099:8
     |
3099 | pub fn verifier_main(argv: &[String]) -> i32 {
     |        ^^^^^^^^^^^^^

warning: function `read_bounded` is never used
    --> controller/engine/src/vault/public_verifier.rs:3105:15
     |
3105 | pub(crate) fn read_bounded(
     |               ^^^^^^^^^^^^

warning: `engine` (lib) generated 125 warnings (run `cargo fix --lib -p engine` to apply 4 suggestions)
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
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 6.71s
```

## Run A summary (rc=0, TMPDIR=/tmp/nix-shell.AX15Q0)
```
test result: ok. 336 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 109.89s

```

## Run A panicked assertions
```
```

## Run A full output
```
   Compiling engine v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/engine)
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
    --> controller/engine/src/vault/public_verifier.rs:1657:11
     |
1657 |   let mut cursor = try_clone_fd(&file_fd)?;
     |       ----^^^^^^
     |       |
     |       help: remove this `mut`
     |
     = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

warning: value assigned to `manifest_active` is never read
    --> controller/engine/src/vault/public_verifier.rs:2118:5
     |
2118 |     manifest_active = false;
     |     ^^^^^^^^^^^^^^^^^^^^^^^
     |
     = help: maybe it is overwritten before being read?
     = note: `#[warn(unused_assignments)]` (part of `#[warn(unused)]`) on by default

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
   --> controller/engine/src/vault/public_verifier.rs:919:19
    |
919 | pub(crate) struct FileHashes {
    |                   ^^^^^^^^^^

warning: struct `TreeRecord` is never constructed
   --> controller/engine/src/vault/public_verifier.rs:988:19
    |
988 | pub(crate) struct TreeRecord {
    |                   ^^^^^^^^^^

warning: function `parse_hex_oid` is never used
    --> controller/engine/src/vault/public_verifier.rs:1188:15
     |
1188 | pub(crate) fn parse_hex_oid(text: &str) -> Option<usize> {
     |               ^^^^^^^^^^^^^

warning: function `open_shape_file` is never used
    --> controller/engine/src/vault/public_verifier.rs:2160:4
     |
2160 | fn open_shape_file(root: &[u8], path: &[u8]) -> Result<...
     |    ^^^^^^^^^^^^^^^

warning: function `verifier_main` is never used
    --> controller/engine/src/vault/public_verifier.rs:3099:8
     |
3099 | pub fn verifier_main(argv: &[String]) -> i32 {
     |        ^^^^^^^^^^^^^

warning: function `read_bounded` is never used
    --> controller/engine/src/vault/public_verifier.rs:3105:15
     |
3105 | pub(crate) fn read_bounded(
     |               ^^^^^^^^^^^^

warning: `engine` (lib test) generated 16 warnings (run `cargo fix --lib -p engine --tests` to apply 3 suggestions)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.88s
     Running unittests src/lib.rs (target/debug/build/engine/0dd3b9406d791e55/out/engine-0dd3b9406d791e55)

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
test vault::broker::tests::exact_skill_selection_and_read_work_with_more_than_fifty_active_skills ... ok
test vault::broker::tests::owner_scope_keeps_the_full_tool_list_on_stdio_stream ... ok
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
test vault::broker::tests::public_rule_exact_read_is_pinned_and_manifest_verified ... ok
test vault::broker::tests::skill_protocol_reads_bundle_resources_and_rejects_stale_uris ... ok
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
test vault::public_session_client::tests::failed_startup_reports_error_and_confirms_reaped_workload ... ok
test vault::public_session_config::tests::config_parent_rejects_symlink_aliases ... ok
test vault::public_session_config::tests::config_path_overlap_detects_ancestor_and_descendant_aliases ... ok
test vault::public_session_config::tests::fixed_helper_path_rejects_symlinks ... ok
test vault::public_session_config::tests::generation_rejects_noncanonical_manifest_digests ... ok
test vault::public_session_config::tests::generation_uses_the_helper_manifest_domain ... ok
test vault::public_session_config::tests::prepared_catalog_rejects_tampering_and_symlinks ... ok
test vault::public_session_config::tests::private_config_is_exclusive_and_owner_only ... ok
test vault::public_session_helper::tests::bounded_command_captures_success_and_rejects_output_overflow ... ok
test vault::public_session_client::tests::handshake_and_read_only_tool_allowlist ... ok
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
test vault::public_session_helper::tests::synthetic_companion_matches_declared_skill_and_layout ... ok
test vault::public_session_helper::tests::tmpfs_scratch_plan_uses_only_private_namespace_mount ... ok
test vault::public_session_owner::tests::a_reaped_supervisor_exit_zero_does_not_attest_cleanup ... ok
test vault::public_session_helper::tests::bounded_command_kills_and_reaps_a_timed_out_group ... ok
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
verified prepared mirror shape, 0 non-Markdown files, and 1 Markdown contents against 1 pinned public files
test vault::public_stager_tests::verified_generation_excludes_private_and_worktree_changes ... ok
test vault::public_session_transport::tests::valid_error_envelope_is_returned ... ok
test vault::public_verifier_tests::accepts_pinned_fixture_and_round_trips_manifest ... ok
test vault::public_verifier_tests::prepared_shape_enforces_markdown_and_asset_limits ... ok
test vault::public_verifier_tests::prepared_shape_tolerates_permalink_and_final_lf_only ... ok
test vault::public_verifier_tests::batch_and_inventory_prefixes_are_fail_closed ... ok
test vault::public_verifier_tests::rejects_manifest_output_across_a_mount_boundary ... ok
test vault::public_verifier_tests::rejects_symlinked_public_subtree_and_overlong_commits ... ok
test vault::public_verifier_tests::rejects_manifest_output_in_protected_roots ... ok
test vault::public_verifier_tests::rejects_tampered_and_untrusted_manifests ... ok
test vault::public_verifier_tests::selection_pathlist_failures_are_tight ... ok
test vault::public_verifier_tests::validates_argument_shapes_and_limits ... ok
test vault::public_verifier_tests::rejects_tree_and_mode_drift ... ok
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
test vault::service::tests::failed_pointer_staging_preserves_the_current_generation_binding ... ok
test vault::service::tests::local_search_does_not_bind_an_existing_session_without_identity ... ok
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
test vault::setup::git::tests::adoption_preserves_modes_and_symlinks_in_the_verified_backup ... ok
test vault::setup::git::tests::adoption_moves_existing_material_into_a_backup_folder ... ok
test vault::setup::git::tests::adoption_preview_counts_supported_entries_and_changes_nothing ... ok
test vault::setup::git::tests::adoption_refuses_a_config_file_inside_the_repository ... ok
test vault::setup::git::tests::adoption_refuses_a_folder_that_is_not_a_repository ... ok
test vault::setup::git::tests::adoption_refuses_a_repository_that_already_has_the_complete_vault_layout ... ok
test vault::setup::git::tests::adoption_refuses_a_fifo_without_changing_anything ... ok
test vault::setup::git::tests::adoption_refuses_a_subdirectory_of_a_repository ... ok
test vault::setup::git::tests::adoption_refuses_hardlinked_files_without_changing_anything ... ok
test vault::setup::git::tests::adoption_refuses_staged_changes_without_moving_anything ... ok
test vault::setup::git::tests::adoption_refuses_root_file_drift_between_confirm_and_move ... ok
test vault::setup::git::tests::adoption_requires_confirmation_before_changing_the_repository ... ok
test vault::setup::git::tests::adoption_rename_preserves_restricted_file_metadata_and_contents ... ok
test vault::setup::git::tests::adoption_resolves_config_paths_through_symlinked_parents ... ok
test vault::setup::git::tests::adoption_snapshot_detects_edits_and_symlink_replacement ... ok
test vault::setup::git::tests::adoption_uses_the_next_backup_name_when_one_exists ... ok
test vault::setup::git::tests::clones_a_local_repository_and_keeps_origin ... ok
test vault::setup::git::tests::config_overlap_resolves_symlinked_parents ... ok
test vault::setup::git::tests::commits_only_generated_markers_in_existing_repository ... ok
test vault::setup::git::tests::confirmed_adoption_reports_the_backup_folder ... ok
test vault::setup::git::tests::refuses_nonempty_non_repository_target ... ok
test vault::setup::git::tests::creates_scaffold_commit_without_staging_user_files ... ok
test vault::setup::git::tests::refuses_to_commit_existing_staged_content ... ok
test vault::setup::git::tests::tree_fingerprint_detects_a_directory_replaced_by_a_symlink ... ok
test vault::setup::provider::tests::creates_private_github_org_repository ... ok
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
test vault::setup_service::tests::adoption_with_a_matching_preview_succeeds ... ok
test vault::setup_service::tests::adoption_without_a_preview_is_refused_without_changes ... ok
test vault::skills::tests::bundle_catalog_rejects_paths_and_ids_outside_public_bundles ... ok
test vault::skills::tests::bundle_frontmatter_rejects_unclosed_and_duplicate_fields ... ok
test vault::setup_service::tests::adoption_after_same_length_rewrite_with_restored_mtime_is_refused ... ok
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

test result: ok. 336 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 109.89s

```
