"""Focused unit tests for bounded public-session preparation primitives."""

from __future__ import annotations

import importlib.util
import fcntl
import io
import json
import os
import selectors
import shutil
import signal
import subprocess
import sys
import tempfile
import textwrap
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

SCRIPT = Path(__file__).resolve().parents[1] / "build/public-session-prepare.py"
SPEC = importlib.util.spec_from_file_location("public_session_prepare", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
PREPARE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PREPARE)


class PreparationPrimitiveTests(unittest.TestCase):
    def test_catalog_uses_sealed_resources_and_only_public_source(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            source = root / "source"
            state = root / "state"
            source.mkdir()
            state.mkdir()
            source_fd = os.open(source, os.O_RDONLY | os.O_DIRECTORY)
            state_fd = os.open(state, os.O_RDONLY | os.O_DIRECTORY)
            helper = PREPARE._helper(SCRIPT.parents[1])
            seen = []

            def fake_run(argv, env, timeout, **kwargs):
                seen.extend(argv)
                self.assertIn("--unshare-net", argv)
                self.assertIn("--ro-bind-fd", argv)
                for descriptor in kwargs["pass_fds"][1:]:
                    seals = fcntl.fcntl(descriptor, fcntl.F_GET_SEALS)
                    self.assertTrue(seals & fcntl.F_SEAL_WRITE)
                return 0, (b"" if "--public-records" in argv else b"[]\n"), b""

            try:
                with patch.object(PREPARE, "_run_bounded", side_effect=fake_run):
                    PREPARE._prepare_skill_catalog(
                        {"runtime_python": "/nix/store/runtime/bin/python"},
                        {"resource_root": SCRIPT.parents[1], "bubblewrap": Path("/nix/store/bwrap/bin/bwrap")},
                        helper, {"public source": SimpleNamespace(fd=source_fd)}, (), 123, {}, state_fd,
                    )
                self.assertEqual((state / "skill-catalog.json").read_bytes(), b"[]\n")
                self.assertEqual((state / "bundle-catalog.txt").read_bytes(), b"")
                self.assertEqual((state / "rule-catalog.json").read_bytes(), b"[]\n")
                self.assertNotIn(str(SCRIPT.parents[1]), seen)
                self.assertIn("/workspace", seen)
                self.assertIn("--catalog", seen)
            finally:
                os.close(source_fd)
                os.close(state_fd)

    def test_preparation_supervisor_resource_rejects_symlinks(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            target = root / "target.py"
            target.write_text("", encoding="utf-8")
            (root / "public-session-supervisor.py").symlink_to(target)
            with self.assertRaises(PREPARE.PreparationError):
                PREPARE._fixed_script(root, "public-session-supervisor.py")

    def test_preparation_supervisor_attests_natural_failure_after_reaping(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            shutil.copyfile(SCRIPT.with_name("public-session-supervisor.py"), root / "public-session-supervisor.py")
            fake = root / "fake-preparation.py"
            fake.write_text("import sys\nprint('original failure', file=sys.stderr)\nsys.exit(7)\n", encoding="utf-8")
            runner = textwrap.dedent(f"""
                import runpy
                module = runpy.run_path({str(SCRIPT)!r})
                owner = module['_supervise_preparation']
                owner.__globals__['__file__'] = {str(fake)!r}
                raise SystemExit(owner('/unused'))
            """)
            result = subprocess.run([sys.executable, "-c", runner], capture_output=True, timeout=8, check=False)
            self.assertEqual(result.returncode, 74)
            self.assertIn(b"original failure", result.stderr)
            self.assertIn(b"preparation failed (7); owned descendants were reaped", result.stderr)

    @unittest.skipUnless(hasattr(os, "pidfd_open"), "requires Linux pidfds")
    def test_preparation_supervisor_reaps_its_process_group_before_success(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            shutil.copyfile(SCRIPT.with_name("public-session-supervisor.py"), root / "public-session-supervisor.py")
            ready = root / "child.pid"
            fake = root / "fake-preparation.py"
            fake.write_text(textwrap.dedent(f"""
                import pathlib, subprocess, sys, time
                child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)'],
                                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                pathlib.Path({str(ready)!r}).write_text(str(child.pid), encoding='ascii')
                time.sleep(0.5)
            """), encoding="utf-8")
            runner = textwrap.dedent(f"""
                import runpy
                module = runpy.run_path({str(SCRIPT)!r})
                owner = module['_supervise_preparation']
                owner.__globals__['__file__'] = {str(fake)!r}
                raise SystemExit(owner('/unused'))
            """)
            owner = subprocess.Popen([sys.executable, "-c", runner], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            child_fd = None
            try:
                for _ in range(300):
                    if ready.exists():
                        value = ready.read_text(encoding="ascii")
                        if value.isdecimal():
                            child_fd = os.pidfd_open(int(value))
                            break
                    if owner.poll() is not None:
                        self.fail("supervisor exited before the child reported readiness")
                    time.sleep(0.01)
                self.assertIsNotNone(child_fd, "child did not report readiness")
                _, stderr = owner.communicate(timeout=8)
                self.assertEqual(owner.returncode, 0, stderr.decode("utf-8", errors="replace"))
                with selectors.DefaultSelector() as exits:
                    exits.register(child_fd, selectors.EVENT_READ)
                    self.assertTrue(exits.select(0), "owned descendant survived successful attestation")
            finally:
                if owner.poll() is None:
                    owner.kill()
                    owner.wait(timeout=2)
                if child_fd is not None:
                    try:
                        signal.pidfd_send_signal(child_fd, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    os.close(child_fd)

    @unittest.skipUnless(hasattr(os, "pidfd_open"), "requires Linux pidfds")
    def test_preparation_supervisor_rejects_a_live_detached_descendant(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            shutil.copyfile(SCRIPT.with_name("public-session-supervisor.py"), root / "public-session-supervisor.py")
            ready = root / "child.pid"
            fake = root / "fake-preparation.py"
            fake.write_text(textwrap.dedent(f"""
                import pathlib, subprocess, sys
                child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)'],
                                         start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                pathlib.Path({str(ready)!r}).write_text(str(child.pid), encoding='ascii')
            """), encoding="utf-8")
            runner = textwrap.dedent(f"""
                import runpy
                module = runpy.run_path({str(SCRIPT)!r})
                owner = module['_supervise_preparation']
                owner.__globals__['__file__'] = {str(fake)!r}
                raise SystemExit(owner('/unused'))
            """)
            owner = subprocess.Popen([sys.executable, "-c", runner], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            child_fd = None
            try:
                for _ in range(300):
                    if ready.exists():
                        value = ready.read_text(encoding="ascii")
                        if value.isdecimal():
                            child_fd = os.pidfd_open(int(value))
                            break
                    if owner.poll() is not None:
                        self.fail("supervisor exited before the child reported readiness")
                    time.sleep(0.01)
                self.assertIsNotNone(child_fd, "detached child did not report readiness")
                _, stderr = owner.communicate(timeout=8)
                self.assertNotEqual(owner.returncode, 0, "live descendants cannot produce cleanup attestation")
                self.assertNotEqual(owner.returncode, 74, "live descendants cannot release the mirror lease")
                self.assertIn(b"descendants did not exit", stderr)
            finally:
                if owner.poll() is None:
                    owner.kill()
                    owner.wait(timeout=2)
                if child_fd is not None:
                    try:
                        signal.pidfd_send_signal(child_fd, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    os.close(child_fd)

    def test_config_accepts_digest_and_rejects_duplicate_or_bad_shape(self) -> None:
        config = {
            "schema": "sot-public-session-preparation-v1",
            **{
                key: f"/fixture/{key}"
                for key in PREPARE.PREP_CONFIG_FIELDS
                if key not in {"schema", "commit", "vault_path", "manifest_sha256"}
            },
            "commit": "a" * 40,
            "vault_path": "library",
            "manifest_sha256": "b" * 64,
            "verifier_timeout_seconds": "30",
        }
        encoded = json.dumps(config).encode("utf-8")
        fake_sys = SimpleNamespace(stdin=SimpleNamespace(buffer=io.BytesIO(encoded)))
        with patch.object(PREPARE, "sys", fake_sys):
            self.assertEqual(PREPARE._read_config(), config)
        duplicate = encoded[:-1] + b',"schema":"duplicate"}'
        fake_sys = SimpleNamespace(stdin=SimpleNamespace(buffer=io.BytesIO(duplicate)))
        with patch.object(PREPARE, "sys", fake_sys), self.assertRaises(PREPARE.PreparationError):
            PREPARE._read_config()

    def test_receipt_is_exclusive_private_and_matches_serving_schema(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state_fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY)
            self.addCleanup(os.close, state_fd)
            PREPARE._write_state_receipt(state_fd, "a" * 64, "b" * 64, "c" * 64, "d" * 64)
            path = root / "sot-public-state.json"
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)
            self.assertEqual(
                json.loads(path.read_text(encoding="utf-8")),
                {
                    "schema": "sot-basic-memory-state-v2",
                    "closure_manifest_sha256": "d" * 64,
                    "public_generation": "a" * 64,
                    "public_manifest_sha256": "b" * 64,
                    "public_mirror_sha256": "c" * 64,
                    "project": "sot-public",
                    "project_root": "/workspace",
                    "config_dir": "/state/config",
                    "home": "/state/home",
                },
            )
            with self.assertRaises(FileExistsError):
                PREPARE._write_state_receipt(state_fd, "e" * 64, "f" * 64, "0" * 64, "1" * 64)

    def test_preparation_rejects_unsupported_topology_before_writing_state(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            paths = {name: root / name for name in PREPARE.PREP_CONFIG_FIELDS}
            paths["state_root"].mkdir()
            helper = Mock()
            helper._capture_topology.side_effect = PREPARE.PreparationError("nested mount")
            with self.assertRaisesRegex(PREPARE.PreparationError, "nested mount"):
                PREPARE._index_verified_sources({}, paths, helper, paths["resource_root"], (), "a" * 64, "b" * 64)
            self.assertEqual(list(paths["state_root"].iterdir()), [])
            checked_sources = helper._capture_topology.call_args.args[0]
            self.assertEqual(checked_sources["verifier resources"], (paths["resource_root"], "directory"))
            self.assertEqual(checked_sources["repository"], (paths["repository"], "directory"))

    def test_verification_uses_the_explicit_archive_runtime(self) -> None:
        config = {key: f"/fixture/{key}" for key in PREPARE.PREP_CONFIG_FIELDS}
        config["verifier_timeout_seconds"] = "3.5"
        config["git_executable"] = "/fixture/git-bin/git"
        with patch.object(PREPARE, "_run_bounded", return_value=(0, b"", b"")) as runner:
            PREPARE._run_verifier(config, Path("/fixture/verify-public-archive.py"))
        argv, environment, _ = runner.call_args.args
        self.assertEqual(argv[0], config["verifier_python"])
        self.assertEqual(argv[-2:], ["--timeout-seconds", "3.5"])
        self.assertEqual(environment["PATH"], "/fixture/git-bin")
        self.assertEqual(environment["HOME"], config["verifier_home"])
        self.assertEqual(environment["PYTHONNOUSERSITE"], "1")
        self.assertEqual(runner.call_args.kwargs["cwd"], config["repository"])

    def test_bounded_runner_preserves_bind_fds_and_closes_execution_fd(self) -> None:
        with tempfile.TemporaryFile() as source:
            source.write(b"source bytes")
            source.seek(0)
            executable_fd = os.open(sys.executable, os.O_RDONLY | os.O_CLOEXEC)
            try:
                child = f"import os; print(os.read({source.fileno()}, 32)); print(os.path.exists('/proc/self/fd/{executable_fd}'))"
                result = PREPARE._run_bounded(
                    [sys.executable, "-c", child], {}, 5, pass_fds=(source.fileno(),), executable_fd=executable_fd
                )
            finally:
                os.close(executable_fd)
            self.assertEqual(result, (0, b"b'source bytes'\nFalse\n", b""))

    def test_manifest_reader_rejects_symlink_replacement(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            real = root / "real"
            real.write_bytes(b"manifest")
            link = root / "manifest"
            link.symlink_to(real)
            with self.assertRaises(PREPARE.PreparationError):
                PREPARE._read_manifest(link)

    def test_bounded_runner_stops_on_output_overflow(self) -> None:
        with self.assertRaises(PREPARE.PreparationError):
            PREPARE._run_bounded(
                [os.fspath(Path(os.sys.executable)), "-c", "print('x' * 140000)"],
                {"PATH": os.environ.get("PATH", "")},
                5,
            )
        with self.assertRaises(PREPARE.PreparationError):
            PREPARE._run_bounded(
                [
                    os.fspath(Path(os.sys.executable)),
                    "-c",
                    "import sys; sys.stdout.write('x' * 70000); sys.stderr.write('y' * 70000)",
                ],
                {"PATH": os.environ.get("PATH", "")},
                5,
            )

    @unittest.skipUnless(hasattr(os, "pidfd_open"), "requires Linux pidfds")
    def test_cancellation_stops_preparation_child_and_grandchild(self) -> None:
        grandchild = "import time; time.sleep(30)"
        child = textwrap.dedent(f"""
            import os, subprocess, sys, time
            descendant = subprocess.Popen([sys.executable, '-c', {grandchild!r}])
            pending = sys.argv[1] + '.pending'
            with open(pending, 'w', encoding='ascii') as ready:
                ready.write(f'{{os.getpid()}} {{descendant.pid}}')
            os.replace(pending, sys.argv[1])
            time.sleep(30)
        """)
        runner = textwrap.dedent(f"""
            import runpy, sys
            module = runpy.run_path({str(SCRIPT)!r})
            module['_run_bounded']([sys.executable, '-c', {child!r}, sys.argv[1]], {{}}, timeout=5)
        """)

        with tempfile.TemporaryDirectory() as temporary, selectors.DefaultSelector() as exits:
            ready = Path(temporary) / "ready"
            process = subprocess.Popen([sys.executable, "-c", runner, str(ready)], process_group=0)
            children = []
            try:
                for _ in range(300):
                    if ready.exists():
                        break
                    if process.poll() is not None:
                        self.fail("preparation exited before its child reported readiness")
                    time.sleep(0.01)
                else:
                    self.fail("preparation child did not report readiness")
                pids = ready.read_text(encoding="ascii").split()
                self.assertEqual(len(pids), 2)
                for pid in map(int, pids):
                    pidfd = os.pidfd_open(pid)
                    children.append(pidfd)
                    exits.register(pidfd, selectors.EVENT_READ)

                os.killpg(process.pid, signal.SIGKILL)
                self.assertEqual(process.wait(timeout=2), -signal.SIGKILL)
                deadline = time.monotonic() + 2
                while exits.get_map():
                    ready_fds = exits.select(max(0, deadline - time.monotonic()))
                    self.assertTrue(ready_fds, "preparation descendant survived cancellation")
                    for key, _ in ready_fds:
                        exits.unregister(key.fd)
            finally:
                if process.poll() is None:
                    os.killpg(process.pid, signal.SIGKILL)
                    process.wait(timeout=2)
                for pidfd in children:
                    try:
                        signal.pidfd_send_signal(pidfd, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    finally:
                        os.close(pidfd)


if __name__ == "__main__":
    unittest.main()
