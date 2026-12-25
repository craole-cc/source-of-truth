# Test results — 20261225T204316Z

## Command

`build/test.sh --all` on TheOracle (head ab38043)

## Summary (rc=1)

```
tests/agent-mirror.sh: FAILED
tests/check-error-exports.sh: FAILED
tests/check-rules-budget.sh: FAILED
tests/check-rust-entry-points.sh: FAILED
tests/check-rust-path-review.sh: FAILED
tests/check-rust-proc-macro.sh: FAILED
tests/check-rust-public-prelude.sh: FAILED
tests/dev-shell.sh: passed
tests/environment.sh: passed
tests/prepare-public-generation.sh: FAILED
tests/public-mirror-content-contract.sh: FAILED
tests/serve.sh: FAILED
tests/vault-commit.sh: FAILED
tests/vault-local-state-sandbox.sh: passed
tests/vault-migration.sh: FAILED
tests/watch.sh: FAILED
tests/web-service.sh: passed
```

## Failure output

```
tests/agent-mirror.sh: running
tests/agent-mirror.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/agent-mirror.sh: 88: cargo: not found
tests/check-error-exports.sh: running
tests/check-error-exports.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-error-exports.sh: 5: cargo: not found
tests/check-rules-budget.sh: running
tests/check-rules-budget.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-rules-budget.sh: 6: cargo: not found
tests/check-rust-entry-points.sh: running
tests/check-rust-entry-points.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-rust-entry-points.sh: 6: cargo: not found
tests/check-rust-path-review.sh: running
tests/check-rust-path-review.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-rust-path-review.sh: 33: cargo: not found
tests/check-rust-proc-macro.sh: running
tests/check-rust-proc-macro.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-rust-proc-macro.sh: 47: rustdoc: not found
tests/check-rust-public-prelude.sh: running
tests/check-rust-public-prelude.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-rust-public-prelude.sh: 5: cargo: not found
tests/dev-shell.sh: running
tests/dev-shell.sh: passed
tests/environment.sh: running
tests/environment.sh: passed
tests/prepare-public-generation.sh: running
tests/prepare-public-generation.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/prepare-public-generation.sh: 7: cargo: not found
tests/public-mirror-content-contract.sh: running
tests/public-mirror-content-contract.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/public-mirror-content-contract.sh: 5: exec: cargo: not found
tests/serve.sh: running
tests/serve.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/serve.sh: 19: cargo: not found
tests/vault-commit.sh: running
tests/vault-commit.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/vault-commit.sh: 13: cargo: not found
tests/vault-local-state-sandbox.sh: running
tests/vault-local-state-sandbox.sh: passed
tests/vault-migration.sh: running
tests/vault-migration.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/vault-migration.sh: 66: cargo: not found
Expected the legacy type-first layout to validate (placement is not judged)
tests/watch.sh: running
tests/watch.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/watch.sh: 34: cargo: not found
tests/web-service.sh: running
tests/web-service.sh: passed
./build/test.sh: 77: cargo: not found
```

## Full output

```
tests/agent-mirror.sh: running
tests/agent-mirror.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/agent-mirror.sh: 88: cargo: not found
tests/check-error-exports.sh: running
tests/check-error-exports.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-error-exports.sh: 5: cargo: not found
tests/check-rules-budget.sh: running
tests/check-rules-budget.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-rules-budget.sh: 6: cargo: not found
tests/check-rust-entry-points.sh: running
tests/check-rust-entry-points.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-rust-entry-points.sh: 6: cargo: not found
tests/check-rust-path-review.sh: running
tests/check-rust-path-review.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-rust-path-review.sh: 33: cargo: not found
tests/check-rust-proc-macro.sh: running
tests/check-rust-proc-macro.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-rust-proc-macro.sh: 47: rustdoc: not found
tests/check-rust-public-prelude.sh: running
tests/check-rust-public-prelude.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/check-rust-public-prelude.sh: 5: cargo: not found
tests/dev-shell.sh: running
tests/dev-shell.sh: passed
tests/environment.sh: running
tests/environment.sh: passed
tests/prepare-public-generation.sh: running
tests/prepare-public-generation.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/prepare-public-generation.sh: 7: cargo: not found
tests/public-mirror-content-contract.sh: running
tests/public-mirror-content-contract.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/public-mirror-content-contract.sh: 5: exec: cargo: not found
tests/serve.sh: running
tests/serve.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/serve.sh: 19: cargo: not found
tests/vault-commit.sh: running
tests/vault-commit.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/vault-commit.sh: 13: cargo: not found
tests/vault-local-state-sandbox.sh: running
tests/vault-local-state-sandbox.sh: passed
tests/vault-migration.sh: running
tests/vault-migration.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/vault-migration.sh: 66: cargo: not found
Expected the legacy type-first layout to validate (placement is not judged)
tests/watch.sh: running
tests/watch.sh: FAILED
/home/craole-cc/Projects/craole-cc/source-of-truth/tests/watch.sh: 34: cargo: not found
tests/web-service.sh: running
tests/web-service.sh: passed
./build/test.sh: 77: cargo: not found
```
