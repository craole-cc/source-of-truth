# Engine test results — 20261229T035613Z

## Environment
```
hostname:  TheOracle
uname:     Linux TheOracle 7.0.0-1017-oracle #21-Ubuntu SMP PREEMPT Fri Nov 13 03:06:21 UTC 2026 aarch64 GNU/Linux
rustc:     rustc 1.102.0-nightly (739adecd4 2026-11-24)
cargo:     cargo 1.102.0-nightly (ae8f06eb4 2026-11-21)
git head:  0bd19c8
git status:
?? test-results/20261229T035613Z.md
git index health (owner:group mode path):
  craole-cc:craole-cc 775 .git
  craole-cc:craole-cc 664 .git/index
  craole-cc:craole-cc 664 .git/HEAD
TMPDIR:    [/tmp/nix-shell.ahKqkr/nix-shell.nawTTf]
temp dir:  /tmp/nix-shell.ahKqkr/nix-shell.nawTTf
Filesystem     Type  1K-blocks    Used Available Use% Mounted on
tmpfs          tmpfs   6105336 1539996   4565340  26% /tmp
mount opts: findmnt unavailable
exec probe in temp dir: OK (exec-probe-ok)
clock stamps of two immediate touches:
  2026-12-29 03:56:13.911784606 +0000
  2026-12-29 03:56:13.911784606 +0000
bwrap:    /nix/store/2fy5vmnvn28vwi8y8ppypgwn350y1ixa-bubblewrap-0.13.1/bin/bwrap
unshare:  /nix/store/m23bhbr38k1fhh3q2lwd27p7qa3kxvd1-util-linux-2.42.4-bin/bin/unshare
git:      /nix/store/vbkvb88ygr02zxmgzpgjn4bg66kn214b-git-2.56.1/bin/git
nix:      /nix/var/nix/profiles/default/bin/nix
```

## Syscall probe (shell open(2))
```
open(2) on a directory via exec 3<dir succeeds
drwxr-xr-x 2 craole-cc craole-cc 40 Dec 29 03:56 /tmp/nix-shell.ahKqkr/nix-shell.nawTTf/sot-probe-1456396/state_root
```
```

## Build (cargo build -p engine --bins)
```
   Compiling ring v0.17.14
   Compiling macros v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/macros/declarative)
   Compiling configuration v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/configuration)
   Compiling web-shared v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/web/shared)
   Compiling rustls v0.23.46
   Compiling rustls-webpki v0.103.17
   Compiling ureq v3.5.2
   Compiling topcoat-tailwind v0.12.1
   Compiling topcoat v0.12.1
   Compiling web-topcoat v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/web/topcoat)
   Compiling tokio-rustls v0.26.6
   Compiling hyper-rustls v0.27.10
   Compiling content v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/content)
   Compiling reqwest v0.12.28
   Compiling selectors v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/selectors)
   Compiling syscalls v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/syscalls)
   Compiling engine v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/engine)
error[E0308]: mismatched types
    --> controller/engine/src/vault/public_session_helper.rs:1237:14
     |
1237 |       nlink: stat.st_nlink,
     |              ^^^^^^^^^^^^^ expected `u64`, found `u32`

For more information about this error, try `rustc --explain E0308`.
error: could not compile `engine` (lib) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
```

## Run A summary (rc=101, TMPDIR=/tmp/nix-shell.ahKqkr/nix-shell.nawTTf)
```
```

## Run A panicked assertions
```
```

## Run B summary (rc=101, TMPDIR=/home/craole-cc/Projects/craole-cc/source-of-truth/target/tmp-run)
```
```

## Run B panicked assertions
```
```

## Run C: full regression gate (xtask run-tests --all) -- rc=1
```
tests/agent-mirror.sh: FAILED
tests/check-brand.sh: passed
tests/check-error-exports.sh: passed
tests/check-rules-budget.sh: passed
tests/check-rust-entry-points.sh: passed
tests/check-rust-path-review.sh: passed
tests/check-rust-proc-macro.sh: passed
tests/check-rust-public-prelude.sh: passed
tests/dev-shell.sh: passed
tests/environment.sh: passed
tests/prepare-public-generation.sh: FAILED
tests/public-mirror-content-contract.sh: passed
tests/serve.sh: FAILED
tests/vault-commit.sh: passed
tests/vault-local-state-sandbox.sh: passed
tests/vault-migration.sh: passed
tests/watch.sh: passed
tests/web-service.sh: passed
```

## Run C failures (suite output)
```
tests/agent-mirror.sh: FAILED
error: public-verifier build failed with status 101:
command: ["cargo", "build", "--quiet", "--locked", "--manifest-path", "/home/craole-cc/Projects/craole-cc/source-of-truth/controller/engine/Cargo.toml", "--bin", "public-verifier"]
stdout:

stderr:
error[E0308]: mismatched types
    --> controller/engine/src/vault/public_session_helper.rs:1237:14
     |
1237 |       nlink: stat.st_nlink,
     |              ^^^^^^^^^^^^^ expected `u64`, found `u32`

For more information about this error, try `rustc --explain E0308`.
error: could not compile `engine` (lib) due to 1 previous error

tests/check-brand.sh: running
tests/check-brand.sh: passed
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
tests/prepare-public-generation.sh: running
tests/prepare-public-generation.sh: FAILED
error[E0308]: mismatched types
    --> controller/engine/src/vault/public_session_helper.rs:1237:14
     |
1237 |       nlink: stat.st_nlink,
     |              ^^^^^^^^^^^^^ expected `u64`, found `u32`

For more information about this error, try `rustc --explain E0308`.
error: could not compile `engine` (lib test) due to 1 previous error
tests/public-mirror-content-contract.sh: running
tests/public-mirror-content-contract.sh: passed
tests/serve.sh: running
tests/serve.sh: FAILED
error: cli build failed with status 101:
command: ["cargo", "build", "--locked", "-p", "cli"]
stdout:

stderr:
   Compiling configuration v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/configuration)
   Compiling web-shared v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/web/shared)
   Compiling web-topcoat v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/web/topcoat)
   Compiling content v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/content)
   Compiling reqwest v0.12.28
   Compiling selectors v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/selectors)
   Compiling engine v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/engine)
error[E0308]: mismatched types
    --> controller/engine/src/vault/public_session_helper.rs:1237:14
     |
1237 |       nlink: stat.st_nlink,
     |              ^^^^^^^^^^^^^ expected `u64`, found `u32`

For more information about this error, try `rustc --explain E0308`.
error: could not compile `engine` (lib) due to 1 previous error
warning: build failed, waiting for other jobs to finish...

tests/vault-commit.sh: running
tests/vault-commit.sh: passed
tests/vault-local-state-sandbox.sh: running
tests/vault-local-state-sandbox.sh: passed
tests/vault-migration.sh: running
tests/vault-migration.sh: passed
tests/watch.sh: running
tests/watch.sh: passed
tests/web-service.sh: running
tests/web-service.sh: passed
   Compiling macros v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/macros/declarative)
   Compiling tokio-rustls v0.26.6
   Compiling configuration v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/configuration)
   Compiling hyper-rustls v0.27.10
   Compiling content v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/content)
   Compiling selectors v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/selectors)
   Compiling reqwest v0.12.28
   Compiling web-shared v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/web/shared)
   Compiling topcoat-tailwind v0.12.1
   Compiling topcoat v0.12.1
   Compiling web-topcoat v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/interfaces/web/topcoat)
   Compiling engine v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/engine)
error[E0308]: mismatched types
    --> controller/engine/src/vault/public_session_helper.rs:1237:14
     |
1237 |       nlink: stat.st_nlink,
     |              ^^^^^^^^^^^^^ expected `u64`, found `u32`

For more information about this error, try `rustc --explain E0308`.
error: could not compile `engine` (lib) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
```

## Run A full output
```
   Compiling engine v0.1.0 (/home/craole-cc/Projects/craole-cc/source-of-truth/controller/engine)
error[E0308]: mismatched types
    --> controller/engine/src/vault/public_session_helper.rs:1237:14
     |
1237 |       nlink: stat.st_nlink,
     |              ^^^^^^^^^^^^^ expected `u64`, found `u32`

For more information about this error, try `rustc --explain E0308`.
error: could not compile `engine` (lib test) due to 1 previous error
```
