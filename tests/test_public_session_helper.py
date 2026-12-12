#!/usr/bin/env python3
"""Pure contract and cleanup checks for the unrouted public-session helper."""

from __future__ import annotations

import hashlib
import importlib.util
import json
import os
import shutil
import stat
import sys
import tempfile
import time
import unittest
from pathlib import Path
from typing import Self
from unittest import mock

HELPER_PATH = Path(__file__).resolve().parents[1] / "build/public-session-helper.py"
SPEC = importlib.util.spec_from_file_location("public_session_helper", HELPER_PATH)
assert SPEC is not None and SPEC.loader is not None
helper = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = helper
SPEC.loader.exec_module(helper)

PROBE_PATH = Path(__file__).with_name("public-session-helper-guarded-probe.py")
PROBE_SPEC = importlib.util.spec_from_file_location(
    "public_session_guarded_probe", PROBE_PATH
)
assert PROBE_SPEC is not None and PROBE_SPEC.loader is not None
probe = importlib.util.module_from_spec(PROBE_SPEC)
sys.modules[PROBE_SPEC.name] = probe
PROBE_SPEC.loader.exec_module(probe)


class PublicSessionHelperTest(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name)
        self.paths: dict[str, str] = {}
        for name in (
            "mount_executable",
            "umount_executable",
            "bubblewrap",
            "runtime_python",
            "basic_memory",
            "model_cache",
            "public_mirror",
            "state_root",
            "repository",
            "public_source",
            "closure_manifest",
        ):
            path = self.root / name
            if name in {
                "model_cache",
                "public_mirror",
                "state_root",
                "repository",
                "public_source",
            }:
                path.mkdir()
            else:
                path.write_text("", encoding="utf-8")
                path.chmod(0o700)
            self.paths[name] = str(path)
        self.config_path = self.root / "runtime.json"

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def test_synthetic_companion_matches_declared_skill_and_layout(self) -> None:
        git = shutil.which("git")
        self.assertIsNotNone(git)
        repository = self.root / "repository"
        source = self.root / "source"
        mirror = self.root / "mirror"
        source.mkdir()
        mirror.mkdir()
        probe.create_public_snapshot(Path(git), repository, source, mirror, "public-canary", "private-canary", include_skill=True)
        public = (repository / "library/public/skills/synthetic.md").read_text()
        private = (repository / "library/private/skills/private-companion.md").read_text()
        self.assertIn("companion: skill-private-companion", public)
        self.assertIn("agents: [pi, claude]", public)
        self.assertIn("id: skill-private-companion", private)
        self.assertIn("private-canary", private)
        self.assertFalse((source / "private").exists())
        self.assertFalse((mirror / "private").exists())

    def test_namespace_preflight_skips_only_explicit_unshare_failure(self) -> None:
        self.assertTrue(
            probe._is_unshare_capability_rejection(
                1,
                b"",
                b"unshare: unshare failed: Operation not permitted\n",
            )
        )
        self.assertFalse(
            probe._is_unshare_capability_rejection(
                1,
                b"",
                b"Traceback (most recent call last):\n"
                b"PermissionError: [Errno 13] Permission denied\n",
            )
        )
        self.assertFalse(
            probe._is_unshare_capability_rejection(1, b"", b"Permission denied\n")
        )
        self.assertFalse(
            probe._is_unshare_capability_rejection(0, b"NAMESPACE_PREFLIGHT_OK\n", b"")
        )

    def test_fixture_runner_can_inherit_the_outer_process_group(self) -> None:
        command = [sys.executable, "-c", "import os; print(os.getpid(), os.getpgrp())"]
        status, stdout, stderr = probe.run_bounded(
            command, timeout=5, own_process_group=False
        )
        self.assertEqual(status, 0, stderr)
        pid, group = map(int, stdout.split())
        self.assertEqual(group, os.getpgrp())
        self.assertNotEqual(group, pid)

        status, stdout, stderr = probe.run_bounded(command, timeout=5)
        self.assertEqual(status, 0, stderr)
        pid, group = map(int, stdout.split())
        self.assertEqual(group, pid)

    def write_config(self, config: dict[str, object]) -> None:
        self.config_path.write_text(json.dumps(config), encoding="utf-8")
        self.config_path.chmod(0o600)

    def base_config(self) -> dict[str, object]:
        config: dict[str, object] = self.paths.copy()
        manifest_digest = "a" * 64
        config.update(
            {
                "public_generation": helper._generation_from_manifest(manifest_digest),
                "closure_manifest_sha256": "d" * 64,
                "public_manifest_sha256": manifest_digest,
                "public_mirror_sha256": "b" * 64,
                "state_digest": "c" * 64,
            }
        )
        return config

    def test_config_requires_exact_fields_and_integer_namespace_fd(self) -> None:
        config = self.base_config()
        self.write_config(config)
        self.assertEqual(helper._load_config(self.config_path), config)

        config["extra"] = "ignored-command"
        self.write_config(config)
        with self.assertRaisesRegex(helper.LaunchError, "missing or unexpected"):
            helper._load_config(self.config_path)

    def test_state_receipt_requires_the_prepared_closure_digest(self) -> None:
        config = self.base_config()
        state = Path(self.paths["state_root"])
        state.chmod(0o700)
        probe.write_state_receipt(
            state,
            config["public_generation"],
            config["public_manifest_sha256"],
            config["public_mirror_sha256"],
            "f" * 64,
        )
        with self.assertRaisesRegex(helper.LaunchError, "state receipt does not match"):
            helper._validate(config)

    def test_closure_manifest_checks_exact_bytes_before_parsing(self) -> None:
        store = self.root / "store"
        store.mkdir()
        member = store / "runtime"
        member.mkdir()
        manifest = Path(self.paths["closure_manifest"])
        original = f"{member}\n".encode()
        manifest.write_bytes(original)
        expected_digest = hashlib.sha256(original).hexdigest()
        with mock.patch.object(helper, "STORE", store):
            self.assertEqual(
                helper._closure(manifest, (member,)),
                ((member,), expected_digest),
            )
            # A different spelling of the same list must still change the digest.
            manifest.write_bytes(original + b"\n")
            with self.assertRaisesRegex(helper.LaunchError, "manifest changed after"):
                helper._closure(manifest, (member,), expected_sha256=expected_digest)

            with mock.patch.object(
                helper, "_read_closure_manifest", return_value=original
            ) as capture:
                self.assertEqual(
                    helper._closure(manifest, (member,), expected_sha256=expected_digest),
                    ((member,), expected_digest),
                )
                capture.assert_called_once_with(manifest)

    def test_closure_manifest_rejects_mutation_during_read(self) -> None:
        manifest = Path(self.paths["closure_manifest"])
        manifest.write_bytes(b"original")
        read = os.read

        def append_after_read(fd: int, size: int) -> bytes:
            chunk = read(fd, size)
            if chunk == b"original":
                with manifest.open("ab") as stream:
                    stream.write(b"extra")
            return chunk

        with (
            mock.patch.object(helper.os, "read", side_effect=append_after_read),
            self.assertRaisesRegex(helper.LaunchError, "changed while being read"),
        ):
            helper._read_closure_manifest(manifest)

    def test_closure_manifest_rejects_oversize_files_and_symlinks(self) -> None:
        manifest = Path(self.paths["closure_manifest"])
        manifest.write_bytes(b"extra")
        with (
            mock.patch.object(helper, "CLOSURE_MANIFEST_LIMIT", 4),
            self.assertRaisesRegex(helper.LaunchError, "exceeds its 4-byte limit"),
        ):
            helper._read_closure_manifest(manifest)
        link = self.root / "closure-alias"
        link.symlink_to(manifest)
        with self.assertRaisesRegex(helper.LaunchError, "could not open"):
            helper._read_closure_manifest(link)

    def test_fixed_argv_carries_namespace_fds_and_operator_ids(self) -> None:
        argv = [
            "--config",
            "/run/broker/public.json",
            "--outer-mount-fd",
            "8",
            "--outer-user-fd",
            "9",
            "--operator-uid",
            "1000",
            "--operator-gid",
            "982",
        ]
        self.assertEqual(
            helper._parse_invocation(argv),
            (Path("/run/broker/public.json"), 8, 9, 1000, 982),
        )
        with self.assertRaisesRegex(helper.LaunchError, "fixed broker"):
            helper._parse_invocation([*argv, "--arbitrary-command"])

    def test_namespace_guard_rejects_the_current_namespace_pair(self) -> None:
        mount_fd = os.open("/proc/self/ns/mnt", os.O_RDONLY | os.O_CLOEXEC)
        user_fd = os.open("/proc/self/ns/user", os.O_RDONLY | os.O_CLOEXEC)
        try:
            with (
                mock.patch.object(
                    helper,
                    "_namespace_owner_identity",
                    side_effect=AssertionError("owner ioctl must not run"),
                ) as owner_check,
                self.assertRaisesRegex(helper.LaunchError, "distinct mount"),
            ):
                helper._assert_namespace(mount_fd, user_fd, os.getuid(), os.getgid())
            owner_check.assert_not_called()
        finally:
            os.close(mount_fd)
            os.close(user_fd)

    def test_current_mount_owner_matches_current_user_namespace(self) -> None:
        mount_fd = os.open("/proc/self/ns/mnt", os.O_RDONLY | os.O_CLOEXEC)
        user_fd = os.open("/proc/self/ns/user", os.O_RDONLY | os.O_CLOEXEC)
        try:
            user_metadata = os.fstat(user_fd)
            self.assertEqual(
                helper._namespace_owner_identity(mount_fd, "current mount"),
                (user_metadata.st_dev, user_metadata.st_ino),
            )
        finally:
            os.close(mount_fd)
            os.close(user_fd)

    def test_namespace_guard_rejects_regular_files_as_namespace_fds(self) -> None:
        regular_fd = os.open("/dev/null", os.O_RDONLY | os.O_CLOEXEC)
        user_fd = os.open("/proc/self/ns/user", os.O_RDONLY | os.O_CLOEXEC)
        try:
            with self.assertRaisesRegex(helper.LaunchError, "nsfs namespace FD"):
                helper._assert_namespace(regular_fd, user_fd, os.getuid(), os.getgid())
        finally:
            os.close(regular_fd)
            os.close(user_fd)

    def test_config_rejects_nonstandard_json_constants(self) -> None:
        self.config_path.write_text('{"invalid": NaN}', encoding="utf-8")
        self.config_path.chmod(0o600)
        with self.assertRaisesRegex(helper.LaunchError, "could not read fixed"):
            helper._load_config(self.config_path)

    def test_config_rejects_duplicate_fields_and_oversize_input(self) -> None:
        self.config_path.write_text(
            '{"outer_mount_namespace_fd":73,"outer_mount_namespace_fd":74}',
            encoding="utf-8",
        )
        self.config_path.chmod(0o600)
        with self.assertRaisesRegex(helper.LaunchError, "duplicate JSON field"):
            helper._load_config(self.config_path)

        self.config_path.write_text(" " * (helper.CONFIG_LIMIT + 1), encoding="utf-8")
        self.config_path.chmod(0o600)
        with self.assertRaisesRegex(helper.LaunchError, "exceeds its"):
            helper._load_config(self.config_path)

    def test_generation_bound_tree_digest_changes_with_generation_and_content(
        self,
    ) -> None:
        state = Path(self.paths["state_root"])
        payload = state / "home" / "project.db"
        payload.parent.mkdir()
        payload.write_bytes(b"synthetic public index")
        generation_a = "a" * 64
        generation_b = "b" * 64
        digest_a = helper._bound_tree_digest(state, generation_a, "dedicated state")
        self.assertNotEqual(
            digest_a,
            helper._bound_tree_digest(state, generation_b, "dedicated state"),
        )
        payload.write_bytes(b"tampered index")
        self.assertNotEqual(
            digest_a,
            helper._bound_tree_digest(state, generation_a, "dedicated state"),
        )

    def test_generation_bound_tree_digest_closes_root_on_mount_id_failure(self) -> None:
        state = Path(self.paths["state_root"])
        opened_fds: list[int] = []
        original_open = os.open

        def tracking_open(path: object, *args: object, **kwargs: object) -> int:
            fd = original_open(path, *args, **kwargs)
            if os.fspath(path) == os.fspath(state):
                opened_fds.append(fd)
            return fd

        with (
            mock.patch.object(helper.os, "open", side_effect=tracking_open),
            mock.patch.object(
                helper,
                "_descriptor_mount_id",
                side_effect=helper.LaunchError("injected mount ID failure"),
            ),
            self.assertRaisesRegex(helper.LaunchError, "injected mount ID failure"),
        ):
            helper._bound_tree_digest(state, "a" * 64, "dedicated state")
        self.assertEqual(len(opened_fds), 1)
        with self.assertRaises(OSError):
            os.fstat(opened_fds[0])

    def test_generation_bound_tree_digest_closes_reopened_fd_on_fstat_failure(
        self,
    ) -> None:
        state = Path(self.paths["state_root"])
        source_fd = os.open(state, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
        self.addCleanup(os.close, source_fd)
        opened_fds: list[int] = []
        original_open = os.open
        original_fstat = os.fstat
        proc_path = f"/proc/self/fd/{source_fd}"

        def tracking_open(path: object, *args: object, **kwargs: object) -> int:
            fd = original_open(path, *args, **kwargs)
            if os.fspath(path) == proc_path:
                opened_fds.append(fd)
            return fd

        def failing_fstat(fd: int) -> os.stat_result:
            if fd in opened_fds:
                raise OSError("injected reopened-root fstat failure")
            return original_fstat(fd)

        with (
            mock.patch.object(helper.os, "open", side_effect=tracking_open),
            mock.patch.object(helper.os, "fstat", side_effect=failing_fstat),
            self.assertRaisesRegex(
                helper.LaunchError, "injected reopened-root fstat failure"
            ),
        ):
            helper._bound_tree_digest(source_fd, "a" * 64, "dedicated state")
        self.assertEqual(len(opened_fds), 1)
        with self.assertRaises(OSError):
            os.fstat(opened_fds[0])

    def test_generation_bound_tree_digest_rejects_symlinks_and_hardlinks(self) -> None:
        state = Path(self.paths["state_root"])
        link = state / "link"
        link.symlink_to(self.root / "target")
        with self.assertRaisesRegex(helper.LaunchError, "non-regular or linked"):
            helper._bound_tree_digest(state, "a" * 64, "dedicated state")
        link.unlink()
        original = self.root / "target"
        original.write_text("linked state")
        os.link(original, state / "hardlink")
        with self.assertRaisesRegex(helper.LaunchError, "non-regular or linked"):
            helper._bound_tree_digest(state, "a" * 64, "dedicated state")

    def test_generation_bound_tree_digest_detects_deep_directory_mutation(self) -> None:
        state = Path(self.paths["state_root"])
        deep = state / "home" / "config"
        deep.mkdir(parents=True)
        target = deep.stat()
        original_scandir = os.scandir

        class MutateAfterScan:
            def __init__(self, iterator: object, mutate: bool) -> None:
                self.iterator = iterator
                self.mutate = mutate

            def __enter__(self) -> Self:
                return self

            def __exit__(self, *_args: object) -> None:
                self.iterator.close()
                if self.mutate:
                    (deep / "added-after-enumeration").write_text("mutation")

            def __iter__(self) -> object:
                return iter(self.iterator)

        def mutating_scandir(path: int | str | bytes | os.PathLike[str]):
            iterator = original_scandir(path)
            mutate = False
            if isinstance(path, int):
                metadata = os.fstat(path)
                mutate = (metadata.st_dev, metadata.st_ino) == (
                    target.st_dev,
                    target.st_ino,
                )
            return MutateAfterScan(iterator, mutate)

        with (
            mock.patch.object(helper.os, "scandir", side_effect=mutating_scandir),
            self.assertRaisesRegex(
                helper.LaunchError, "directory changed while hashing"
            ),
        ):
            helper._bound_tree_digest(state, "a" * 64, "dedicated state")

    def test_bounded_command_captures_success_and_rejects_output_overflow(self) -> None:
        status, stdout, stderr = helper._run_bounded(
            [sys.executable, "-c", "print('bounded')"], timeout=2
        )
        self.assertEqual((status, stdout, stderr), (0, b"bounded\n", b""))

        with self.assertRaisesRegex(helper.LaunchError, "output cap"):
            helper._run_bounded(
                [
                    sys.executable,
                    "-c",
                    f"import sys; sys.stdout.write('x' * {helper.OUTPUT_LIMIT + 1})",
                ],
                timeout=3,
            )

    def test_bounded_command_kills_and_reaps_a_timed_out_group(self) -> None:
        started = time.monotonic()
        with self.assertRaisesRegex(TimeoutError, "deadline"):
            helper._run_bounded(
                [sys.executable, "-c", "import time; time.sleep(30)"], timeout=0.1
            )
        self.assertLess(time.monotonic() - started, 3)

    def test_scratch_cleanup_never_recurses_after_unmount_failure(self) -> None:
        root = self.root / "scratch-retained"
        root.mkdir()
        target = root / "source"
        target.mkdir()
        source_content = target / "source-data"
        source_content.write_text("preserve", encoding="utf-8")
        scratch = helper.Scratch(
            root, [helper.ScratchTarget(target, "directory", mounted=True)]
        )
        with (
            mock.patch.object(helper, "_run_bounded", return_value=(1, b"", b"busy")),
            self.assertRaisesRegex(helper.LaunchError, "scratch path retained"),
        ):
            scratch.cleanup(Path(self.paths["umount_executable"]))
        self.assertEqual(source_content.read_text(encoding="utf-8"), "preserve")
        self.assertTrue(root.exists())

    def test_original_source_topology_rejects_nested_mounts_before_binding(
        self,
    ) -> None:
        source = helper.Source(
            "closure",
            10,
            (1, 2, 0o040000),
            2,
            "8:1",
            ("nix", "store", "root"),
            None,
            "directory",
        )
        ordinary = (
            "1 99 8:1 / / rw - ext4 /dev/root rw\n"
            "2 1 8:1 /nix/store/root /nix/store/root rw - ext4 /dev/store rw\n"
        )
        helper._validate_original_sources({"closure": source}, ordinary)
        nested = ordinary + (
            "3 2 8:1 /nested /nix/store/root/nested rw - ext4 /dev/store rw\n"
        )
        with self.assertRaisesRegex(helper.LaunchError, "nested or shadowing"):
            helper._validate_original_sources({"closure": source}, nested)

    def test_original_ext4_root_mount_is_supported_without_nested_mounts(self) -> None:
        source = helper.Source(
            "repository",
            10,
            (1, 2, 0o040000),
            1,
            "8:1",
            ("home", "operator", "repository"),
            None,
            "directory",
        )
        root_mount = "1 99 8:1 / / rw - ext4 /dev/root rw\n"
        helper._validate_original_sources({"repository": source}, root_mount)

    def test_tmpfs_scratch_plan_uses_only_private_namespace_mount(self) -> None:
        before = "1 99 8:1 / / rw - ext4 /dev/root rw\n"
        after = before + "2 1 0:42 / /tmp rw - tmpfs tmpfs rw\n"
        with (
            mock.patch.object(
                helper,
                "_read_text_limited",
                side_effect=[before, after],
            ),
            mock.patch.object(
                helper, "_run_bounded", return_value=(0, b"", b"")
            ) as run,
        ):
            helper._prepare_tmpfs_scratch(Path(self.paths["mount_executable"]))
        self.assertEqual(
            run.call_args.args[0][-6:],
            ["-t", "tmpfs", "-o", "mode=1777,nosuid,nodev", "tmpfs", "/tmp"],
        )

    def test_closure_scanner_rejects_unlisted_symlink_hop_that_reenters(self) -> None:
        store = self.root / "nix" / "store"
        listed = store / "listed-root"
        listed.mkdir(parents=True)
        (listed / "payload").write_text("inside", encoding="utf-8")
        (store / "unlisted-link").symlink_to(listed, target_is_directory=True)
        (listed / "handoff").symlink_to(store / "unlisted-link" / "payload")

        with self.assertRaisesRegex(helper.LaunchError, "symlink hop is outside"):
            helper._check_closure_links((listed,), store=store)

    def test_closure_scanner_allows_symlink_staying_inside_listed_root(self) -> None:
        store = self.root / "nix" / "store"
        listed = store / "listed-root"
        listed.mkdir(parents=True)
        (listed / "payload").write_text("inside", encoding="utf-8")
        (listed / "link").symlink_to("payload")

        helper._check_closure_links((listed,), store=store)

    def test_fixed_plan_has_fixed_mcp_command_and_fd_bindings(self) -> None:
        sources = {
            "public mirror": helper.Source(
                "public mirror",
                10,
                (1, 2, 0o040000),
                1,
                "8:1",
                ("tmp", "mirror"),
                None,
                "directory",
            ),
            "dedicated state": helper.Source(
                "dedicated state",
                11,
                (1, 3, 0o040000),
                2,
                "8:1",
                ("tmp", "state"),
                None,
                "directory",
            ),
            "closure abc": helper.Source(
                "closure abc",
                12,
                (1, 4, 0o040000),
                3,
                "8:1",
                ("nix", "store", "abc"),
                None,
                "directory",
            ),
        }
        config = self.base_config()
        config["runtime_python"] = "/nix/store/python/bin/python"
        config["basic_memory"] = "/nix/store/app/bin/basic-memory"
        config["bubblewrap"] = self.paths["bubblewrap"]
        argv = helper._fixed_bwrap_argv(config, sources, ["/nix/store/abc"])
        self.assertIn("--ro-bind-fd", argv)
        self.assertIn("--bind-fd", argv)
        self.assertNotIn("--ro-bind", argv)
        self.assertNotIn("--bind", argv)
        self.assertEqual(
            argv[-6:],
            [
                "/nix/store/app/bin/basic-memory",
                "mcp",
                "--transport",
                "stdio",
                "--project",
                "sot-public",
            ],
        )
        sources["repository"] = helper.Source(
            "repository", 13, (1, 5, 0o040000), 4, "8:1", ("repo",), None, "directory"
        )
        command = ("project", "index", "sot-public")
        prepare_argv = helper._fixed_bwrap_argv(
            config, sources, ["/nix/store/abc"], preparation_command=command
        )
        self.assertEqual(prepare_argv[-5:], ["--", config["basic_memory"], *command])
        self.assertEqual(
            prepare_argv[9:18],
            ["--bind-fd", "10", "/workspace", "--bind-fd", "11", "/state", "--ro-bind-fd", "12", "/nix/store/abc"],
        )
        self.assertNotIn("13", prepare_argv)
        self.assertNotIn("--ro-bind", prepare_argv)
        self.assertNotIn("--bind", prepare_argv)

    def test_launch_closes_outer_descriptor_when_private_setup_fails(self) -> None:
        config = self.base_config()
        self.write_config(config)
        mount_fd = os.open("/dev/null", os.O_RDONLY)
        user_fd = os.open("/dev/null", os.O_RDONLY)
        with (
            mock.patch.object(helper, "_assert_namespace"),
            mock.patch.object(helper, "_run_bounded", return_value=(1, b"", b"denied")),
            self.assertRaisesRegex(helper.LaunchError, "propagation setup failed"),
        ):
            helper.launch(self.config_path, mount_fd, user_fd, 1000, 982)
        for fd in (mount_fd, user_fd):
            with self.assertRaises(OSError):
                os.fstat(fd)

    def test_launch_cleans_validated_sources_if_exec_fails(self) -> None:
        config = self.base_config()
        self.write_config(config)
        mount_fd = os.open("/dev/null", os.O_RDONLY)
        user_fd = os.open("/dev/null", os.O_RDONLY)
        mountinfo = Path("/proc/self/mountinfo").read_text(encoding="utf-8")
        scratch_root = self.root / "scratch"
        scratch_root.mkdir()
        scratch = helper.Scratch(scratch_root, [])
        exec_error = OSError("simulated exec failure")
        bubblewrap_path = Path(self.paths["bubblewrap"])
        bubblewrap_info = bubblewrap_path.stat()
        bubblewrap_identity = (
            bubblewrap_info.st_dev,
            bubblewrap_info.st_ino,
            stat.S_IFMT(bubblewrap_info.st_mode),
        )
        execution_fd = os.open(bubblewrap_path, os.O_RDONLY | os.O_CLOEXEC)
        mirror_source = helper._open_source(
            "public mirror", Path(self.paths["public_mirror"]), "directory"
        )
        state_source = helper._open_source(
            "dedicated state", Path(self.paths["state_root"]), "directory"
        )
        self.addCleanup(os.close, mirror_source.fd)
        self.addCleanup(os.close, state_source.fd)
        sources = {
            "public mirror": mirror_source,
            "dedicated state": state_source,
        }
        with (
            mock.patch.object(helper, "_assert_namespace"),
            mock.patch.object(helper, "_assert_private_propagation"),
            mock.patch.object(helper, "_prepare_tmpfs_scratch"),
            mock.patch.object(helper, "_prepare_tmpfs_scratch"),
            mock.patch.object(helper, "_run_bounded", return_value=(0, b"", b"")),
            mock.patch.object(
                helper,
                "_validate",
                return_value=(
                    sources,
                    [],
                    mountinfo,
                    {"bubblewrap": bubblewrap_identity},
                    scratch,
                ),
            ),
            mock.patch.object(
                helper, "_fixed_bwrap_argv", return_value=["/fixed/bwrap"]
            ),
            mock.patch.object(helper.os, "execve", side_effect=exec_error),
            mock.patch.object(
                helper, "_open_checked_executable", return_value=execution_fd
            ),
            mock.patch.object(
                helper,
                "_bound_tree_digest",
                side_effect=[config["public_mirror_sha256"], config["state_digest"]],
            ),
            mock.patch.object(helper, "_cleanup_sources") as cleanup,
            self.assertRaisesRegex(OSError, "simulated exec failure"),
        ):
            helper.launch(self.config_path, mount_fd, user_fd, 1000, 982)
        cleanup.assert_called_once_with(
            sources, scratch, Path(self.paths["umount_executable"])
        )
        for fd in (mount_fd, user_fd):
            with self.assertRaises(OSError):
                os.fstat(fd)
        with self.assertRaises(OSError):
            os.fstat(execution_fd)


if __name__ == "__main__":
    unittest.main()
