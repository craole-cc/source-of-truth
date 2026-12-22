# Engine test results — 20261222T041214Z

## Environment
```
hostname:  TheOracle
uname:     Linux TheOracle 7.0.0-1017-oracle #21-Ubuntu SMP PREEMPT Fri Nov 13 03:06:21 UTC 2026 aarch64 GNU/Linux
rustc:     rustc 1.102.0-nightly (739adecd4 2026-11-24)
cargo:     cargo 1.102.0-nightly (ae8f06eb4 2026-11-21)
git head:  469e675
git status:
?? test-results/20261222T041214Z.md
TMPDIR:    [/tmp/nix-shell.v9S0SM/nix-shell.xtDpwa]
temp dir:  /tmp/nix-shell.v9S0SM/nix-shell.xtDpwa
Filesystem     Type  1K-blocks   Used Available Use% Mounted on
tmpfs          tmpfs   6105336 374176   5731160   7% /tmp
mount opts: findmnt unavailable
exec probe in temp dir: OK (exec-probe-ok)
clock stamps of two immediate touches:
  2026-12-22 04:12:14.747535221 +0000
  2026-12-22 04:12:14.747535221 +0000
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

probe dir: /tmp/nix-shell.v9S0SM/nix-shell.xtDpwa/sot-probe/state_root
  dir  O_RDONLY: OK (fd=3)
  dir  O_RDONLY|O_DIRECTORY|O_CLOEXEC: OK (fd=3)
  dir  O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC: OK (fd=3)
  dir  O_RDONLY|O_PATH|O_NOFOLLOW: OK (fd=3)
  dir  O_RDONLY|O_PATH|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC: OK (fd=3)
  symlink O_NOFOLLOW: errno 40 (ELOOP) — expected ELOOP(40)
  exec empty 0700 stub: errno 8 (ENOEXEC) Exec format error

mount ancestry walk from /tmp/nix-shell.v9S0SM/nix-shell.xtDpwa/sot-probe/state_root:
  dev=47 ino=182413 mnt_id=150
  dev=47 ino=182412 mnt_id=150
  dev=47 ino=167480 mnt_id=150
  dev=47 ino=167476 mnt_id=150
  dev=47 ino=1 mnt_id=150
  -> BOUNDARY: parent mnt_id=34 differs (this is what the verifier rejects)
  dev=2049 ino=2 mnt_id=34
  -> reached root
```

## Build (cargo build -p engine --bins)
```
warning: unused variable: `fd`
    --> controller/engine/src/vault/public_session_helper.rs:1171:16
     |
1171 | fn record_open(fd: RawFd) {
     |                ^^ help: if this is intentional, prefix it with an underscore: `_fd`
     |
     = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `engine` (lib) generated 1 warning (run `cargo fix --lib -p engine` to apply 1 suggestion)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.24s
```

## Run A summary (rc=101, TMPDIR=/tmp/nix-shell.v9S0SM/nix-shell.xtDpwa)
```
failures:

---- vault::broker::tests::delayed_public_cleanup_cannot_retire_the_reconnected_session stdout ----

thread 'vault::broker::tests::delayed_public_cleanup_cannot_retire_the_reconnected_session' (4149169) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary

note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- vault::broker::tests::production_public_only_access_revalidates_and_never_falls_back_or_reconnects stdout ----

thread 'vault::broker::tests::production_public_only_access_revalidates_and_never_falls_back_or_reconnects' (4149273) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier stdout ----

thread 'vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier' (4149299) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_broker_shutdown_reaps_child_after_server_task_panics stdout ----

thread 'vault::broker::tests::public_broker_shutdown_reaps_child_after_server_task_panics' (4149312) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_broker_shutdown_reports_an_accept_error_after_reaping stdout ----

thread 'vault::broker::tests::public_broker_shutdown_reports_an_accept_error_after_reaping' (4149339) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_mcp_stream_sanitizes_basic_memory_public_paths stdout ----

thread 'vault::broker::tests::public_mcp_stream_sanitizes_basic_memory_public_paths' (4149357) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_replacement_preserves_the_generation_when_reaping_is_unconfirmed stdout ----

thread 'vault::broker::tests::public_replacement_preserves_the_generation_when_reaping_is_unconfirmed' (4149385) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_rule_exact_read_is_pinned_and_manifest_verified stdout ----

thread 'vault::broker::tests::public_rule_exact_read_is_pinned_and_manifest_verified' (4149407) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


--
failures:
    vault::broker::tests::delayed_public_cleanup_cannot_retire_the_reconnected_session
    vault::broker::tests::production_public_only_access_revalidates_and_never_falls_back_or_reconnects
    vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier
    vault::broker::tests::public_broker_shutdown_reaps_child_after_server_task_panics
    vault::broker::tests::public_broker_shutdown_reports_an_accept_error_after_reaping
    vault::broker::tests::public_mcp_stream_sanitizes_basic_memory_public_paths
    vault::broker::tests::public_replacement_preserves_the_generation_when_reaping_is_unconfirmed
```

## Run A panicked assertions
```
---- vault::broker::tests::delayed_public_cleanup_cannot_retire_the_reconnected_session stdout ----

thread 'vault::broker::tests::delayed_public_cleanup_cannot_retire_the_reconnected_session' (4149169) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary

note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- vault::broker::tests::production_public_only_access_revalidates_and_never_falls_back_or_reconnects stdout ----

thread 'vault::broker::tests::production_public_only_access_revalidates_and_never_falls_back_or_reconnects' (4149273) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier stdout ----

thread 'vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier' (4149299) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_broker_shutdown_reaps_child_after_server_task_panics stdout ----

thread 'vault::broker::tests::public_broker_shutdown_reaps_child_after_server_task_panics' (4149312) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_broker_shutdown_reports_an_accept_error_after_reaping stdout ----

thread 'vault::broker::tests::public_broker_shutdown_reports_an_accept_error_after_reaping' (4149339) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_mcp_stream_sanitizes_basic_memory_public_paths stdout ----

thread 'vault::broker::tests::public_mcp_stream_sanitizes_basic_memory_public_paths' (4149357) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_replacement_preserves_the_generation_when_reaping_is_unconfirmed stdout ----

thread 'vault::broker::tests::public_replacement_preserves_the_generation_when_reaping_is_unconfirmed' (4149385) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_rule_exact_read_is_pinned_and_manifest_verified stdout ----

thread 'vault::broker::tests::public_rule_exact_read_is_pinned_and_manifest_verified' (4149407) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_search_rebuilds_results_from_verified_source_paths_only stdout ----

thread 'vault::broker::tests::public_search_rebuilds_results_from_verified_source_paths_only' (4149439) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::verified_public_generation_binds_git_manifest_and_a_dedicated_session stdout ----

thread 'vault::broker::tests::verified_public_generation_binds_git_manifest_and_a_dedicated_session' (4149583) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::verified_public_generation_checks_batched_captured_bytes stdout ----

thread 'vault::broker::tests::verified_public_generation_checks_batched_captured_bytes' (4149602) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::verified_public_generation_rejects_missing_and_tampered_manifests_without_fallback stdout ----

thread 'vault::broker::tests::verified_public_generation_rejects_missing_and_tampered_manifests_without_fallback' (4149619) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::verified_public_generation_timeout_kills_verifier_descendants_holding_pipes stdout ----

thread 'vault::broker::tests::verified_public_generation_timeout_kills_verifier_descendants_holding_pipes' (4149646) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::verified_public_scope_persists_across_stream_reconnect_and_refresh stdout ----

thread 'vault::broker::tests::verified_public_scope_persists_across_stream_reconnect_and_refresh' (4149663) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks stdout ----

thread 'vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks' (4149813) panicked at controller/engine/src/vault/public_session_helper_tests.rs:219:44:
symlink rejected: [101, 120, 116, 114, 97]

---- vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content' (4149825) panicked at controller/engine/src/vault/public_session_helper_tests.rs:379:90:
digest a: Io(Os { code: 22, kind: InvalidInput, message: "Invalid argument" })

---- vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure' (4149826) panicked at controller/engine/src/vault/public_session_helper_tests.rs:414:6:
source fd: Os { code: 22, kind: InvalidInput, message: "Invalid argument" }

---- vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure' (4149827) panicked at controller/engine/src/vault/public_session_helper_tests.rs:397:3:
assertion failed: error_text(&error).contains("injected mount ID failure")

---- vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation' (4149828) panicked at controller/engine/src/vault/public_session_helper_tests.rs:467:3:
assertion failed: error_text(&error).contains("directory changed while hashing")

---- vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks' (4149829) panicked at controller/engine/src/vault/public_session_helper_tests.rs:441:3:
assertion failed: error_text(&error).contains("non-regular or linked")

---- vault::public_session_helper::tests::launch_cleans_validated_sources_if_exec_fails stdout ----

thread 'vault::public_session_helper::tests::launch_cleans_validated_sources_if_exec_fails' (4149830) panicked at controller/engine/src/vault/public_session_helper_tests.rs:793:3:
unexpected: Invalid argument (os error 22)


failures:
    vault::broker::tests::delayed_public_cleanup_cannot_retire_the_reconnected_session
    vault::broker::tests::production_public_only_access_revalidates_and_never_falls_back_or_reconnects
```

## Run B summary (rc=101, TMPDIR=/home/craole-cc/Projects/craole-cc/source-of-truth/target/tmp-run)
```
failures:

---- vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier stdout ----

thread 'vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier' (4150833) panicked at controller/engine/src/vault/broker.rs:3936:5:
assertion failed: error.message().contains("deadline elapsed during archive verification")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks stdout ----

thread 'vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks' (4152338) panicked at controller/engine/src/vault/public_session_helper_tests.rs:219:44:
symlink rejected: [101, 120, 116, 114, 97]

---- vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content' (4152352) panicked at controller/engine/src/vault/public_session_helper_tests.rs:379:90:
digest a: Io(Os { code: 22, kind: InvalidInput, message: "Invalid argument" })

---- vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure' (4152353) panicked at controller/engine/src/vault/public_session_helper_tests.rs:414:6:
source fd: Os { code: 22, kind: InvalidInput, message: "Invalid argument" }

---- vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure' (4152354) panicked at controller/engine/src/vault/public_session_helper_tests.rs:397:3:
assertion failed: error_text(&error).contains("injected mount ID failure")

---- vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation' (4152355) panicked at controller/engine/src/vault/public_session_helper_tests.rs:467:3:
assertion failed: error_text(&error).contains("directory changed while hashing")

---- vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks' (4152356) panicked at controller/engine/src/vault/public_session_helper_tests.rs:441:3:
assertion failed: error_text(&error).contains("non-regular or linked")

---- vault::public_session_helper::tests::launch_cleans_validated_sources_if_exec_fails stdout ----

thread 'vault::public_session_helper::tests::launch_cleans_validated_sources_if_exec_fails' (4152357) panicked at controller/engine/src/vault/public_session_helper_tests.rs:793:3:
unexpected: Invalid argument (os error 22)

---- vault::relay::tests::malformed_and_notification_frames_are_skipped stdout ----

thread 'vault::relay::tests::malformed_and_notification_frames_are_skipped' (4152784) panicked at controller/engine/src/vault/relay.rs:319:48:
bind fixture socket: Error { kind: InvalidInput, message: "path must be shorter than SUN_LEN" }

---- vault::relay::tests::partial_replies_are_forwarded_as_read stdout ----

thread 'vault::relay::tests::partial_replies_are_forwarded_as_read' (4152786) panicked at controller/engine/src/vault/relay.rs:372:48:
--
failures:
    vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier
    vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks
    vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content
    vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure
    vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure
    vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation
    vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks
```

## Run B panicked assertions
```
---- vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier stdout ----

thread 'vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier' (4150833) panicked at controller/engine/src/vault/broker.rs:3936:5:
assertion failed: error.message().contains("deadline elapsed during archive verification")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks stdout ----

thread 'vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks' (4152338) panicked at controller/engine/src/vault/public_session_helper_tests.rs:219:44:
symlink rejected: [101, 120, 116, 114, 97]

---- vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content' (4152352) panicked at controller/engine/src/vault/public_session_helper_tests.rs:379:90:
digest a: Io(Os { code: 22, kind: InvalidInput, message: "Invalid argument" })

---- vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure' (4152353) panicked at controller/engine/src/vault/public_session_helper_tests.rs:414:6:
source fd: Os { code: 22, kind: InvalidInput, message: "Invalid argument" }

---- vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure' (4152354) panicked at controller/engine/src/vault/public_session_helper_tests.rs:397:3:
assertion failed: error_text(&error).contains("injected mount ID failure")

---- vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation' (4152355) panicked at controller/engine/src/vault/public_session_helper_tests.rs:467:3:
assertion failed: error_text(&error).contains("directory changed while hashing")

---- vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks' (4152356) panicked at controller/engine/src/vault/public_session_helper_tests.rs:441:3:
assertion failed: error_text(&error).contains("non-regular or linked")

---- vault::public_session_helper::tests::launch_cleans_validated_sources_if_exec_fails stdout ----

thread 'vault::public_session_helper::tests::launch_cleans_validated_sources_if_exec_fails' (4152357) panicked at controller/engine/src/vault/public_session_helper_tests.rs:793:3:
unexpected: Invalid argument (os error 22)

---- vault::relay::tests::malformed_and_notification_frames_are_skipped stdout ----

thread 'vault::relay::tests::malformed_and_notification_frames_are_skipped' (4152784) panicked at controller/engine/src/vault/relay.rs:319:48:
bind fixture socket: Error { kind: InvalidInput, message: "path must be shorter than SUN_LEN" }

---- vault::relay::tests::partial_replies_are_forwarded_as_read stdout ----

thread 'vault::relay::tests::partial_replies_are_forwarded_as_read' (4152786) panicked at controller/engine/src/vault/relay.rs:372:48:
bind fixture socket: Error { kind: InvalidInput, message: "path must be shorter than SUN_LEN" }


failures:
    vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier
    vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks
```

## Run A full output
```
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.15s
     Running unittests src/lib.rs (target/debug/build/engine/0dd3b9406d791e55/out/engine-0dd3b9406d791e55)

running 306 tests
test app::tests::application_lock_errors_classify_contention_and_preserve_other_sources ... ok
test desktop::tests::openbot_command_refuses_non_loopback_addresses ... ok
test desktop::tests::openbot_command_sends_confirmed_action_to_private_app ... ok
test vault::broker::owner_bundle_selection_response_uses_the_manifest_limit ... ok
test vault::broker::tests::broker_starts_without_optional_selector_resources ... ok
test vault::broker::tests::abandoned_public_startup_reaps_after_handshake ... ok
test vault::broker::tests::dispatch_routes_exact_source_and_keeps_default_read_passthrough ... ok
test vault::broker::tests::delayed_public_cleanup_cannot_retire_the_reconnected_session ... FAILED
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
test vault::broker::tests::owner_skill_bundle_route_is_visibility_and_snapshot_bound ... ok
test vault::broker::tests::owner_skill_materialization_requires_explicit_visibility_and_keeps_public_default_unchanged ... ok
test vault::broker::tests::owner_skill_selection_requires_active_visibility_and_snapshot_pin ... ok
test vault::broker::tests::owner_skill_selection_with_version_selects_matching_version ... ok
test vault::broker::tests::owner_skill_selection_with_version_without_id_rejected ... ok
test vault::broker::tests::owner_socket_requests_are_token_gated_like_the_http_api ... ok
test vault::broker::tests::production_public_only_access_revalidates_and_never_falls_back_or_reconnects ... FAILED
test vault::broker::tests::public_and_owner_socket_names_are_distinct ... ok
test vault::broker::tests::public_broker_accept_loop_has_a_fixed_concurrency_limit ... ok
test vault::broker::tests::exact_skill_selection_and_read_work_with_more_than_fifty_active_skills ... ok
test vault::broker::tests::public_broker_path_separation_resolves_symlink_aliases_and_ancestors ... ok
test vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier ... FAILED
test vault::broker::tests::public_broker_shutdown_reaps_child_after_server_task_panics ... FAILED
test vault::broker::tests::public_exact_source_response_rejects_unbound_payloads_and_metadata ... ok
test vault::broker::tests::public_broker_shutdown_reports_an_accept_error_after_reaping ... FAILED
test vault::broker::tests::public_mcp_stream_sanitizes_basic_memory_public_paths ... FAILED
test vault::broker::tests::public_replacement_waits_only_until_the_in_flight_request_deadline ... ok
test vault::broker::tests::public_replacement_preserves_the_generation_when_reaping_is_unconfirmed ... FAILED
test vault::broker::tests::public_rule_exact_read_is_pinned_and_manifest_verified ... FAILED
test vault::broker::tests::public_session_slot_rejects_stale_epochs_and_retains_unconfirmed_cleanup ... ok
test vault::broker::tests::public_skill_exact_read_rejects_inactive_and_mismatched_skills ... ok
test vault::broker::tests::public_search_rebuilds_results_from_verified_source_paths_only ... FAILED
test vault::broker::tests::public_skill_exact_read_requires_the_matching_snapshot ... ok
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
test vault::broker::tests::public_skill_materialization_publishes_verified_bundle_without_overwrite ... ok
test vault::broker::tests::skill_protocol_lists_complete_legacy_and_bundle_manifests ... ok
test vault::broker::tests::skill_protocol_reads_bundle_resources_and_rejects_stale_uris ... ok
test vault::broker::tests::skill_selection_accepts_secret_identifiers_in_secrets_list ... ok
test vault::broker::tests::skill_selection_rejects_secret_like_value_in_description ... ok
test vault::broker::tests::skill_selection_rejects_secret_like_value_in_title ... ok
test vault::broker::tests::skill_selection_validates_id_and_path_boundaries ... ok
test vault::broker::tests::skill_protocol_round_trips_through_generated_stdio_client_and_broker ... ok
test vault::broker::tests::synthetic_public_skills_policy_persists_and_fails_closed_across_stdio_requests ... ok
test vault::broker::tests::verified_public_generation_binds_git_manifest_and_a_dedicated_session ... FAILED
test vault::broker::tests::verified_public_generation_checks_batched_captured_bytes ... FAILED
test vault::broker::tests::verified_public_generation_rejects_missing_and_tampered_manifests_without_fallback ... FAILED
test vault::broker::tests::verified_public_generation_timeout_kills_verifier_descendants_holding_pipes ... FAILED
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
test vault::broker::tests::verified_public_scope_persists_across_stream_reconnect_and_refresh ... FAILED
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
test vault::mcp::tests::mcp_request_write_deadline_handles_a_stalled_stdin_reader ... ok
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
test vault::public_session_client::tests::failed_handshake_retains_cleanup_handle ... ok
test vault::public_session_client::tests::failed_startup_reports_error_and_confirms_reaped_workload ... ok
test vault::public_session_client::tests::handshake_and_read_only_tool_allowlist ... ok
test vault::public_session_config::tests::config_parent_rejects_symlink_aliases ... ok
test vault::public_session_config::tests::config_path_overlap_detects_ancestor_and_descendant_aliases ... ok
test vault::public_session_config::tests::fixed_helper_path_rejects_symlinks ... ok
test vault::public_session_config::tests::generation_rejects_noncanonical_manifest_digests ... ok
test vault::public_session_config::tests::generation_uses_the_helper_manifest_domain ... ok
test vault::public_session_config::tests::prepared_catalog_rejects_tampering_and_symlinks ... ok
test vault::public_session_config::tests::private_config_is_exclusive_and_owner_only ... ok
test vault::public_session_helper::tests::bounded_command_captures_success_and_rejects_output_overflow ... ok
test vault::public_session_helper::tests::bounded_command_kills_and_reaps_a_timed_out_group ... ok
test vault::public_session_helper::tests::closure_manifest_checks_exact_bytes_before_parsing ... ok
test vault::public_session_helper::tests::closure_manifest_rejects_mutation_during_read ... ok
test vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks ... FAILED
test vault::public_session_helper::tests::closure_scanner_allows_symlink_staying_inside_listed_root ... ok
test vault::public_session_helper::tests::closure_scanner_rejects_unlisted_symlink_hop_that_reenters ... ok
test vault::public_session_helper::tests::config_rejects_duplicate_fields_and_oversize_input ... ok
test vault::public_session_helper::tests::config_rejects_nonstandard_json_constants ... ok
test vault::public_session_helper::tests::config_requires_exact_fields_and_integer_namespace_fd ... ok
test vault::public_session_helper::tests::current_mount_owner_matches_current_user_namespace ... ok
test vault::public_session_helper::tests::fixed_argv_carries_namespace_fds_and_operator_ids ... ok
test vault::public_session_helper::tests::fixed_plan_has_fixed_mcp_command_and_fd_bindings ... ok
test vault::public_session_helper::tests::fixture_runner_can_inherit_the_outer_process_group ... ok
test vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content ... FAILED
test vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure ... FAILED
test vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure ... FAILED
test vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation ... FAILED
test vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks ... FAILED
test vault::public_session_helper::tests::launch_cleans_validated_sources_if_exec_fails ... FAILED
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
test vault::public_generation::tests::bounded_runner_kills_exited_leader_group_when_descendant_holds_pipes ... ok
test vault::public_session_owner::tests::cleanup_closes_stderr_with_unknown_flags ... ok
test vault::public_session_owner::tests::cleanup_failure_is_distinct_from_runtime_diagnostic ... ok
test vault::public_session_owner::tests::continuous_stderr_drain_returns_to_caller ... ok
test vault::public_session_owner::tests::expired_deadline_does_not_spawn ... ok
test vault::public_session_owner::tests::invalid_configuration_preserves_completed_owner ... ok
test vault::public_session_owner::tests::late_adoption_is_not_confirmed ... ok
test vault::public_session_owner::tests::cancellation_stops_supervisor_flooding_stderr ... ok
test vault::public_session_owner::tests::teardown_timeout_keeps_owner_available_for_retry ... ok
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
test vault::public_session_owner::tests::real_supervisor_relays_fixture_mcp_and_stops ... ok
test vault::public_session_transport::tests::blocked_request_write_obeys_deadline ... ok
test vault::public_session_transport::tests::exact_request_limit_and_one_byte_over ... ok
test vault::public_session_transport::tests::aggregate_notification_bytes_cancel_the_transport ... ok
test vault::public_session_transport::tests::exchanges_matching_response_and_stops ... ok
test vault::public_session_transport::tests::exact_response_limit_is_accepted ... ok
test vault::public_session_transport::tests::invalid_outbound_notification_envelopes_are_rejected ... ok
test vault::public_session_transport::tests::invalid_response_cancels_transport ... ok
test vault::public_session_transport::tests::invalid_outbound_request_envelopes_are_rejected ... ok
test vault::public_session_transport::tests::notification_then_response_in_one_write ... ok
test vault::public_session_transport::tests::oversized_request_fails_before_write ... ok
test vault::public_session_transport::tests::partial_response_then_eof_is_rejected ... ok
test vault::public_session_transport::tests::oversized_response_is_rejected ... ok
test vault::public_session_transport::tests::server_request_is_rejected ... ok
test vault::public_session_transport::tests::startup_error_retains_owner_for_cleanup_wait ... ok
test vault::public_session_transport::tests::response_timeout_cancels_transport ... ok
test vault::public_session_transport::tests::too_many_notifications_cancel_the_transport ... ok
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
test vault::service::tests::failed_pointer_staging_preserves_the_current_generation_binding ... ok
test vault::service::tests::failed_vault_selection_never_reads_or_changes_the_sample ... ok
test vault::service::tests::live_owner_broker_selects_and_reads_synthetic_internal_and_private_skills ... ignored, requires an isolated vault state dir; run with tests/owner-broker-live-probe.py
test vault::service::tests::local_search_does_not_bind_an_existing_session_without_identity ... ok
test vault::public_session_transport::tests::valid_error_envelope_is_returned ... ok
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
test vault::setup::git::tests::adoption_refuses_a_fifo_without_changing_anything ... ok
test vault::setup::git::tests::adoption_refuses_a_repository_that_already_has_the_complete_vault_layout ... ok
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

failures:

---- vault::broker::tests::delayed_public_cleanup_cannot_retire_the_reconnected_session stdout ----

thread 'vault::broker::tests::delayed_public_cleanup_cannot_retire_the_reconnected_session' (4149169) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary

note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- vault::broker::tests::production_public_only_access_revalidates_and_never_falls_back_or_reconnects stdout ----

thread 'vault::broker::tests::production_public_only_access_revalidates_and_never_falls_back_or_reconnects' (4149273) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier stdout ----

thread 'vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier' (4149299) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_broker_shutdown_reaps_child_after_server_task_panics stdout ----

thread 'vault::broker::tests::public_broker_shutdown_reaps_child_after_server_task_panics' (4149312) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_broker_shutdown_reports_an_accept_error_after_reaping stdout ----

thread 'vault::broker::tests::public_broker_shutdown_reports_an_accept_error_after_reaping' (4149339) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_mcp_stream_sanitizes_basic_memory_public_paths stdout ----

thread 'vault::broker::tests::public_mcp_stream_sanitizes_basic_memory_public_paths' (4149357) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_replacement_preserves_the_generation_when_reaping_is_unconfirmed stdout ----

thread 'vault::broker::tests::public_replacement_preserves_the_generation_when_reaping_is_unconfirmed' (4149385) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_rule_exact_read_is_pinned_and_manifest_verified stdout ----

thread 'vault::broker::tests::public_rule_exact_read_is_pinned_and_manifest_verified' (4149407) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::public_search_rebuilds_results_from_verified_source_paths_only stdout ----

thread 'vault::broker::tests::public_search_rebuilds_results_from_verified_source_paths_only' (4149439) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::verified_public_generation_binds_git_manifest_and_a_dedicated_session stdout ----

thread 'vault::broker::tests::verified_public_generation_binds_git_manifest_and_a_dedicated_session' (4149583) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::verified_public_generation_checks_batched_captured_bytes stdout ----

thread 'vault::broker::tests::verified_public_generation_checks_batched_captured_bytes' (4149602) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::verified_public_generation_rejects_missing_and_tampered_manifests_without_fallback stdout ----

thread 'vault::broker::tests::verified_public_generation_rejects_missing_and_tampered_manifests_without_fallback' (4149619) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::verified_public_generation_timeout_kills_verifier_descendants_holding_pipes stdout ----

thread 'vault::broker::tests::verified_public_generation_timeout_kills_verifier_descendants_holding_pipes' (4149646) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::broker::tests::verified_public_scope_persists_across_stream_reconnect_and_refresh stdout ----

thread 'vault::broker::tests::verified_public_scope_persists_across_stream_reconnect_and_refresh' (4149663) panicked at controller/engine/src/vault/broker.rs:4532:5:
fixture manifest generation failed: public archive verification failed: manifest output ancestry crosses a mount boundary


---- vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks stdout ----

thread 'vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks' (4149813) panicked at controller/engine/src/vault/public_session_helper_tests.rs:219:44:
symlink rejected: [101, 120, 116, 114, 97]

---- vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content' (4149825) panicked at controller/engine/src/vault/public_session_helper_tests.rs:379:90:
digest a: Io(Os { code: 22, kind: InvalidInput, message: "Invalid argument" })

---- vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure' (4149826) panicked at controller/engine/src/vault/public_session_helper_tests.rs:414:6:
source fd: Os { code: 22, kind: InvalidInput, message: "Invalid argument" }

---- vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure' (4149827) panicked at controller/engine/src/vault/public_session_helper_tests.rs:397:3:
assertion failed: error_text(&error).contains("injected mount ID failure")

---- vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation' (4149828) panicked at controller/engine/src/vault/public_session_helper_tests.rs:467:3:
assertion failed: error_text(&error).contains("directory changed while hashing")

---- vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks stdout ----

thread 'vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks' (4149829) panicked at controller/engine/src/vault/public_session_helper_tests.rs:441:3:
assertion failed: error_text(&error).contains("non-regular or linked")

---- vault::public_session_helper::tests::launch_cleans_validated_sources_if_exec_fails stdout ----

thread 'vault::public_session_helper::tests::launch_cleans_validated_sources_if_exec_fails' (4149830) panicked at controller/engine/src/vault/public_session_helper_tests.rs:793:3:
unexpected: Invalid argument (os error 22)


failures:
    vault::broker::tests::delayed_public_cleanup_cannot_retire_the_reconnected_session
    vault::broker::tests::production_public_only_access_revalidates_and_never_falls_back_or_reconnects
    vault::broker::tests::public_broker_deadline_bounds_a_slow_archive_verifier
    vault::broker::tests::public_broker_shutdown_reaps_child_after_server_task_panics
    vault::broker::tests::public_broker_shutdown_reports_an_accept_error_after_reaping
    vault::broker::tests::public_mcp_stream_sanitizes_basic_memory_public_paths
    vault::broker::tests::public_replacement_preserves_the_generation_when_reaping_is_unconfirmed
    vault::broker::tests::public_rule_exact_read_is_pinned_and_manifest_verified
    vault::broker::tests::public_search_rebuilds_results_from_verified_source_paths_only
    vault::broker::tests::verified_public_generation_binds_git_manifest_and_a_dedicated_session
    vault::broker::tests::verified_public_generation_checks_batched_captured_bytes
    vault::broker::tests::verified_public_generation_rejects_missing_and_tampered_manifests_without_fallback
    vault::broker::tests::verified_public_generation_timeout_kills_verifier_descendants_holding_pipes
    vault::broker::tests::verified_public_scope_persists_across_stream_reconnect_and_refresh
    vault::public_session_helper::tests::closure_manifest_rejects_oversize_files_and_symlinks
    vault::public_session_helper::tests::generation_bound_tree_digest_changes_with_generation_and_content
    vault::public_session_helper::tests::generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure
    vault::public_session_helper::tests::generation_bound_tree_digest_closes_root_on_mount_id_failure
    vault::public_session_helper::tests::generation_bound_tree_digest_detects_deep_directory_mutation
    vault::public_session_helper::tests::generation_bound_tree_digest_rejects_symlinks_and_hardlinks
    vault::public_session_helper::tests::launch_cleans_validated_sources_if_exec_fails

test result: FAILED. 282 passed; 21 failed; 3 ignored; 0 measured; 0 filtered out; finished in 98.71s

error: test failed, to rerun pass `-p engine --lib`
```
