#!/usr/bin/env python3
"""Synthetic transport and process-lifecycle tests for the unrouted supervisor."""

from __future__ import annotations

import importlib.util
import os
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
SUPERVISOR_PATH = ROOT / "build/public-session-supervisor.py"
RUNTIME_PYTHON = str(Path(sys.executable).resolve())
SPEC = importlib.util.spec_from_file_location(
    "public_session_supervisor", SUPERVISOR_PATH
)
assert SPEC is not None and SPEC.loader is not None
supervisor = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = supervisor
SPEC.loader.exec_module(supervisor)


class PublicSessionSupervisorTest(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name)
        self.config = self.root / "config.json"
        self.config.write_text("{}\n", encoding="utf-8")
        self.config.chmod(0o600)
        self.helper = self.root / "fake-helper.py"
        self.unshare = self.root / "fake-unshare.py"
        self.unshare.write_text(
            "#!/usr/bin/env python3\n"
            "import os, sys\n"
            "assert sys.argv[1:6] == ['--user', '--map-root-user', '--mount', '--propagation', 'private']\n"
            "index = sys.argv.index('--')\n"
            "os.execv(sys.argv[index + 1], sys.argv[index + 1:])\n",
            encoding="utf-8",
        )
        self.unshare.chmod(0o700)

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def write_helper(self, source: str) -> None:
        self.helper.write_text("#!/usr/bin/env python3\n" + source, encoding="utf-8")
        self.helper.chmod(0o700)

    def start_supervisor(
        self, *, ignore_sigchld: bool = False, attest_cleanup: bool = False
    ) -> subprocess.Popen[bytes]:
        def ignore_children() -> None:
            signal.signal(signal.SIGCHLD, signal.SIG_IGN)

        return subprocess.Popen(
            [
                RUNTIME_PYTHON,
                str(SUPERVISOR_PATH),
                "--broker-pid",
                str(os.getpid()),
                "--unshare",
                str(self.unshare),
                "--runtime-python",
                RUNTIME_PYTHON,
                "--helper",
                str(self.helper),
                "--config",
                str(self.config),
                *(["--attest-cleanup"] if attest_cleanup else []),
            ],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            close_fds=True,
            start_new_session=True,
            preexec_fn=ignore_children if ignore_sigchld else None,  # noqa: PLW1509 -- dedicated test process has no threads
        )

    def test_fixed_argv_namespace_descriptors_and_mcp_lines(self) -> None:
        self.write_helper(
            "import json, os, sys\n"
            "args = sys.argv[1:]\n"
            "mount_fd = int(args[args.index('--outer-mount-fd') + 1])\n"
            "user_fd = int(args[args.index('--outer-user-fd') + 1])\n"
            "assert os.fstat(mount_fd) and os.fstat(user_fd)\n"
            "assert args[0] == '--config'\n"
            "for line in sys.stdin.buffer:\n"
            "    sys.stdout.buffer.write(line)\n"
            "    sys.stdout.buffer.flush()\n"
        )
        process = self.start_supervisor()
        stdout, stderr = process.communicate(b'{"jsonrpc":"2.0","id":1}\n', timeout=8)
        self.assertEqual(process.returncode, 0, stderr.decode(errors="replace"))
        self.assertEqual(stdout, b'{"jsonrpc":"2.0","id":1}\n')

    def test_response_after_input_eof_can_exceed_five_seconds(self) -> None:
        self.write_helper(
            "import sys, time\n"
            "sys.stdin.buffer.read()\n"
            "time.sleep(6)\n"
            "sys.stdout.buffer.write(b'{\\\"ok\\\":true}\\n')\n"
            "sys.stdout.buffer.flush()\n"
        )
        process = self.start_supervisor()
        stdout, stderr = process.communicate(b"{}\n", timeout=12)
        self.assertEqual(process.returncode, 0, stderr.decode(errors="replace"))
        self.assertEqual(stdout, b'{"ok":true}\n')

    def test_signal_after_input_eof_still_stops_helper_promptly(self) -> None:
        self.write_helper(
            "import sys, time\n"
            "sys.stdin.buffer.read()\n"
            "sys.stdout.buffer.write(b'{\\\"ready\\\":true}\\n')\n"
            "sys.stdout.buffer.flush()\n"
            "time.sleep(60)\n"
        )
        process = self.start_supervisor()
        assert process.stdin is not None and process.stdout is not None
        process.stdin.close()
        process.stdin = None
        self.assertEqual(process.stdout.readline(), b'{"ready":true}\n')
        process.send_signal(signal.SIGTERM)
        process.communicate(timeout=5)
        self.assertNotEqual(process.returncode, 0)

    def test_signal_escalates_when_helper_ignores_sigterm(self) -> None:
        self.write_helper(
            "import signal, sys, time\n"
            "signal.signal(signal.SIGTERM, signal.SIG_IGN)\n"
            "sys.stdout.buffer.write(b'{\\\"ready\\\":true}\\n')\n"
            "sys.stdout.buffer.flush()\n"
            "time.sleep(60)\n"
        )
        process = self.start_supervisor(attest_cleanup=True)
        assert process.stdout is not None
        self.assertEqual(process.stdout.readline(), b'{"ready":true}\n')
        process.send_signal(signal.SIGTERM)
        process.communicate(timeout=5)
        self.assertNotEqual(process.returncode, 0)
        self.assertNotEqual(process.returncode, supervisor.ATTESTED_CLEANUP_EXIT)

    def test_attests_a_normal_eof_exit(self) -> None:
        self.write_helper("import sys\nsys.stdin.buffer.read()\n")
        process = self.start_supervisor(attest_cleanup=True)
        _, stderr = process.communicate(timeout=8)
        self.assertEqual(process.returncode, supervisor.ATTESTED_CLEANUP_EXIT, stderr)

    def test_failed_helper_can_attest_reaped_descendants(self) -> None:
        self.write_helper("raise SystemExit(3)\n")
        process = self.start_supervisor(attest_cleanup=True)
        _, stderr = process.communicate(timeout=8)
        self.assertEqual(process.returncode, supervisor.ATTESTED_CLEANUP_EXIT, stderr)
        self.assertIn(b"helper exited unsuccessfully (3)", stderr)

    def test_attestation_waits_for_an_adopted_child_with_closed_stdio(self) -> None:
        marker = self.root / "adopted-child-exit"
        self.write_helper(
            "import os, sys, time\n"
            "from pathlib import Path\n"
            "sys.stdin.buffer.read()\n"
            "reader, writer = os.pipe()\n"
            "if os.fork() == 0:\n"
            "    os.close(reader)\n"
            "    os.setsid()\n"
            "    for fd in (0, 1, 2): os.close(fd)\n"
            "    os.write(writer, b'R')\n"
            "    os.close(writer)\n"
            "    time.sleep(0.3)\n"
            f"    Path({str(marker)!r}).touch()\n"
            "    os._exit(0)\n"
            "os.close(writer)\n"
            "assert os.read(reader, 1) == b'R'\n"
        )
        process = self.start_supervisor(attest_cleanup=True)
        _, stderr = process.communicate(timeout=8)
        self.assertEqual(process.returncode, supervisor.ATTESTED_CLEANUP_EXIT, stderr)
        self.assertTrue(marker.is_file())

    def test_a_helper_exit_code_cannot_attest_supervisor_cleanup(self) -> None:
        self.write_helper(f"raise SystemExit({supervisor.ATTESTED_CLEANUP_EXIT})\n")
        process = self.start_supervisor(attest_cleanup=True)
        process.communicate(timeout=8)
        self.assertEqual(process.returncode, 1)

    def test_setup_errors_do_not_block_on_nonreading_broker_stderr(self) -> None:
        long_runtime = "/tmp/" + "x" * 5000
        process = subprocess.Popen(
            [
                RUNTIME_PYTHON,
                str(SUPERVISOR_PATH),
                "--broker-pid",
                str(os.getpid()),
                "--unshare",
                str(self.unshare),
                "--runtime-python",
                long_runtime,
                "--helper",
                str(self.helper),
                "--config",
                str(self.config),
            ],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            close_fds=True,
        )
        assert process.stdin is not None
        process.stdin.close()
        self.assertNotEqual(process.wait(timeout=2), 0)
        assert process.stderr is not None and process.stdout is not None
        self.assertLessEqual(len(process.stderr.read()), 2048)
        self.assertEqual(process.stdout.read(), b"")
        process.stderr.close()
        process.stdout.close()

    def test_namespace_fd_is_closed_when_post_open_fstat_fails(self) -> None:
        real_open = os.open
        real_fstat = os.fstat
        opened: list[int] = []

        def capture_open(path: str, flags: int) -> int:
            descriptor = real_open(path, flags)
            opened.append(descriptor)
            return descriptor

        with (
            mock.patch.object(supervisor.os, "open", side_effect=capture_open),
            mock.patch.object(
                supervisor.os,
                "fstat",
                side_effect=OSError("injected namespace fstat failure"),
            ),
            self.assertRaisesRegex(supervisor.SupervisorError, "capture current"),
        ):
            supervisor._open_namespace("mnt")
        self.assertEqual(len(opened), 1)
        with self.assertRaises(OSError):
            real_fstat(opened[0])

    def test_stdio_fd_is_closed_when_post_open_fstat_fails(self) -> None:
        read_fd, write_fd = os.pipe()
        real_open = os.open
        real_fstat = os.fstat
        opened: list[int] = []
        fstat_calls = [0]

        def capture_open(path: str, flags: int) -> int:
            descriptor = real_open(path, flags)
            opened.append(descriptor)
            return descriptor

        def fail_second_fstat(_descriptor: int) -> os.stat_result:
            fstat_calls[0] += 1
            if fstat_calls[0] == 1:
                return real_fstat(write_fd)
            raise OSError("injected reopened stdio fstat failure")

        try:
            with (
                mock.patch.object(supervisor.os, "open", side_effect=capture_open),
                mock.patch.object(
                    supervisor.os, "fstat", side_effect=fail_second_fstat
                ),
                self.assertRaisesRegex(
                    supervisor.SupervisorError, "reopened stdio fstat failure"
                ),
            ):
                supervisor._independent_nonblocking_stdio(write_fd, os.O_WRONLY, "test")
            self.assertEqual(len(opened), 1)
            with self.assertRaises(OSError):
                real_fstat(opened[0])
        finally:
            os.close(read_fd)
            os.close(write_fd)

    def test_stdio_fd_is_closed_when_original_flags_cannot_be_checked(self) -> None:
        read_fd, write_fd = os.pipe()
        real_open = os.open
        real_fstat = os.fstat
        opened: list[int] = []

        def capture_open(path: str, flags: int) -> int:
            descriptor = real_open(path, flags)
            opened.append(descriptor)
            return descriptor

        try:
            with (
                mock.patch.object(supervisor.os, "open", side_effect=capture_open),
                mock.patch.object(
                    supervisor.fcntl,
                    "fcntl",
                    side_effect=OSError("injected original flag inspection failure"),
                ),
                self.assertRaisesRegex(
                    supervisor.SupervisorError, "original flag inspection failure"
                ),
            ):
                supervisor._independent_nonblocking_stdio(write_fd, os.O_WRONLY, "test")
            self.assertEqual(len(opened), 1)
            with self.assertRaises(OSError):
                real_fstat(opened[0])
        finally:
            os.close(read_fd)
            os.close(write_fd)

    def test_stderr_is_drained_and_capture_is_capped(self) -> None:
        self.write_helper(
            "import os, sys\n"
            "os.write(2, b'x' * (128 * 1024))\n"
            "sys.stdout.buffer.write(b'{\\\"ok\\\":true}\\n')\n"
            "sys.stdout.buffer.flush()\n"
            "for _ in sys.stdin.buffer: pass\n"
        )
        process = self.start_supervisor()
        stdout, stderr = process.communicate(b"", timeout=8)
        self.assertEqual(process.returncode, 0, stderr.decode(errors="replace"))
        self.assertEqual(stdout, b'{"ok":true}\n')
        self.assertEqual(len(stderr), supervisor.STDERR_CAPTURE_LIMIT)

    def test_nonreading_stderr_client_cannot_block_supervisor_exit(self) -> None:
        self.write_helper(
            "import os, sys\n"
            "os.write(2, b'x' * (128 * 1024))\n"
            "sys.stdout.buffer.write(b'{\\\"ok\\\":true}\\n')\n"
            "sys.stdout.buffer.flush()\n"
            "for _ in sys.stdin.buffer: pass\n"
        )
        process = self.start_supervisor()
        assert process.stdin is not None
        assert process.stdout is not None
        process.stdin.close()
        self.assertEqual(process.stdout.readline(), b'{"ok":true}\n')
        self.assertEqual(process.wait(timeout=3), 0)
        assert process.stderr is not None
        self.assertLessEqual(len(process.stderr.read()), 64 * 1024)
        process.stdout.close()
        process.stderr.close()

    def test_exited_leader_does_not_leave_descendant_holding_stdio(self) -> None:
        marker = self.root / "descendant.pid"
        self.write_helper(
            "import subprocess, sys, time\n"
            f"marker = {str(marker)!r}\n"
            "child = subprocess.Popen([sys.executable, '-c', "
            "'import time; time.sleep(60)'])\n"
            "open(marker, 'w', encoding='ascii').write(str(child.pid))\n"
            "sys.stdout.buffer.write(b'{\\\"started\\\":true}\\n')\n"
            "sys.stdout.buffer.flush()\n"
            ""
        )
        process = self.start_supervisor()
        stdout, stderr = process.communicate(timeout=8)
        self.assertEqual(process.returncode, 0, stderr.decode(errors="replace"))
        self.assertEqual(stdout, b'{"started":true}\n')
        child_pid = int(marker.read_text(encoding="ascii"))
        deadline = time.monotonic() + 2
        while time.monotonic() < deadline:
            try:
                os.kill(child_pid, 0)
            except ProcessLookupError:
                break
            time.sleep(0.02)
        else:
            self.fail("descendant remained after owned process-group cleanup")

    def test_ignored_sigchld_is_reset_before_child_spawn(self) -> None:
        self.write_helper(
            "import sys\n"
            "sys.stdout.buffer.write(b'{\\\"ok\\\":true}\\n')\n"
            "sys.stdout.buffer.flush()\n"
            "for _ in sys.stdin.buffer: pass\n"
        )
        process = self.start_supervisor(ignore_sigchld=True)
        stdout, stderr = process.communicate(b"", timeout=8)
        self.assertEqual(process.returncode, 0, stderr.decode(errors="replace"))
        self.assertEqual(stdout, b'{"ok":true}\n')

    def test_supervisor_signal_stops_its_owned_group(self) -> None:
        marker = self.root / "signal-descendant.pid"
        self.write_helper(
            "import subprocess, sys, time\n"
            f"marker = {str(marker)!r}\n"
            "child = subprocess.Popen([sys.executable, '-c', "
            "'import time; time.sleep(60)'])\n"
            "open(marker, 'w', encoding='ascii').write(str(child.pid))\n"
            "sys.stdout.buffer.write(b'{\\\"ready\\\":true}\\n')\n"
            "sys.stdout.buffer.flush()\n"
            "time.sleep(60)\n"
        )
        process = self.start_supervisor()
        assert process.stdout is not None
        self.assertEqual(process.stdout.readline(), b'{"ready":true}\n')
        deadline = time.monotonic() + 2
        while not marker.exists() and time.monotonic() < deadline:
            time.sleep(0.01)
        self.assertTrue(marker.exists(), "helper did not establish descendant")
        child_pid = int(marker.read_text(encoding="ascii"))
        process.send_signal(signal.SIGTERM)
        stdout, stderr = process.communicate(timeout=6)
        self.assertLessEqual(len(stdout), 1)
        self.assertLessEqual(len(stderr), supervisor.STDERR_CAPTURE_LIMIT + 256)
        deadline = time.monotonic() + 2
        while time.monotonic() < deadline:
            try:
                os.kill(child_pid, 0)
            except ProcessLookupError:
                break
            time.sleep(0.02)
        else:
            self.fail("descendant remained after supervisor signal cleanup")

    def test_broker_parent_death_stops_supervisor_and_owned_group(self) -> None:
        marker = self.root / "parent-death-descendant.pid"
        self.write_helper(
            "import subprocess, sys, time\n"
            f"marker = {str(marker)!r}\n"
            "child = subprocess.Popen([sys.executable, '-c', "
            "'import time; time.sleep(60)'])\n"
            "open(marker, 'w', encoding='ascii').write(str(child.pid))\n"
            "sys.stdout.buffer.write(b'{\\\"ready\\\":true}\\n')\n"
            "sys.stdout.buffer.flush()\n"
            "time.sleep(60)\n"
        )
        supervisor_command = [
            RUNTIME_PYTHON,
            str(SUPERVISOR_PATH),
            "--unshare",
            str(self.unshare),
            "--runtime-python",
            RUNTIME_PYTHON,
            "--helper",
            str(self.helper),
            "--config",
            str(self.config),
        ]
        wrapper = subprocess.Popen(
            [
                RUNTIME_PYTHON,
                "-c",
                "import os, subprocess, sys; child = subprocess.Popen([sys.argv[1], sys.argv[2], '--broker-pid', str(os.getpid()), *sys.argv[3:]], close_fds=True); child.wait()",
                *supervisor_command,
            ],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            close_fds=True,
            start_new_session=True,
        )
        assert wrapper.stdout is not None
        child_pid: int | None = None
        try:
            ready = wrapper.stdout.readline()
            if ready != b'{"ready":true}\n':
                _, diagnostics = wrapper.communicate(timeout=6)
                self.fail(f"supervisor did not become ready: {diagnostics!r}")
            deadline = time.monotonic() + 2
            while not marker.exists() and time.monotonic() < deadline:
                time.sleep(0.01)
            self.assertTrue(marker.exists(), "helper did not establish descendant")
            child_pid = int(marker.read_text(encoding="ascii"))
            wrapper.kill()
            stdout, stderr = wrapper.communicate(timeout=6)
            self.assertEqual(wrapper.returncode, -signal.SIGKILL)
            self.assertEqual(stdout, b"")
            self.assertLessEqual(len(stderr), supervisor.STDERR_CAPTURE_LIMIT + 256)
        finally:
            if wrapper.poll() is None:
                wrapper.kill()
                wrapper.communicate(timeout=6)
        if child_pid is not None:
            deadline = time.monotonic() + 2
            while time.monotonic() < deadline:
                try:
                    os.kill(child_pid, 0)
                except ProcessLookupError:
                    break
                time.sleep(0.02)
            else:
                self.fail("descendant remained after broker parent-death cleanup")

    def test_spawning_thread_exit_stops_supervisor_while_parent_lives(self) -> None:
        self.write_helper(
            "import sys, time\n"
            "sys.stdout.buffer.write(b'{\\\"ready\\\":true}\\n')\n"
            "sys.stdout.buffer.flush()\n"
            "time.sleep(60)\n"
        )
        wrapper_source = """\
import os, select, subprocess, sys, threading, time
children = []
errors = []
ready = threading.Event()
release = threading.Event()
def launch():
    try:
        child = subprocess.Popen(
            [sys.argv[1], sys.argv[2], '--broker-pid', str(os.getpid()), *sys.argv[3:]],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        children.append(child)
        expected = b'{"ready":true}\\n'
        message = b''
        deadline = time.monotonic() + 8
        while len(message) < len(expected):
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not select.select([child.stdout], [], [], remaining)[0]:
                raise RuntimeError('helper readiness timed out')
            chunk = os.read(child.stdout.fileno(), len(expected) - len(message))
            if not chunk:
                break
            message += chunk
        if message != expected:
            raise RuntimeError('helper did not start')
    except BaseException as error:
        errors.append(error)
    finally:
        ready.set()
    release.wait(timeout=10)
thread = threading.Thread(target=launch)
thread.start()
try:
    if not ready.wait(timeout=10) or errors or not children:
        raise RuntimeError(f'launch failed: {errors!r}')
    child = children[0]
    if child.poll() is not None:
        raise RuntimeError('supervisor exited before launch thread')
    release.set()
    thread.join(timeout=3)
    if thread.is_alive():
        raise RuntimeError('launch thread did not finish')
    status = child.wait(timeout=5)
    if status == 0:
        raise RuntimeError('supervisor unexpectedly exited successfully')
    print('parent still alive; supervisor stopped')
finally:
    release.set()
    thread.join(timeout=10)
    for child in children:
        if child.poll() is None:
            try:
                child.terminate()
            except ProcessLookupError:
                pass
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait(timeout=5)
        for stream in (child.stdin, child.stdout, child.stderr):
            if stream is not None:
                stream.close()
"""
        result = subprocess.run(
            [
                RUNTIME_PYTHON,
                "-c",
                wrapper_source,
                RUNTIME_PYTHON,
                str(SUPERVISOR_PATH),
                "--unshare",
                str(self.unshare),
                "--runtime-python",
                RUNTIME_PYTHON,
                "--helper",
                str(self.helper),
                "--config",
                str(self.config),
            ],
            capture_output=True,
            timeout=35,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr.decode(errors="replace"))
        self.assertIn(b"parent still alive; supervisor stopped", result.stdout)

    def test_oversized_mcp_frame_fails_closed(self) -> None:
        self.write_helper(
            "import os, sys\n"
            "os.write(1, b'x' * (8 * 1024 * 1024 + 1))\n"
            "for _ in sys.stdin.buffer: pass\n"
        )
        process = self.start_supervisor()
        stdout, stderr = process.communicate(timeout=8)
        self.assertNotEqual(process.returncode, 0)
        self.assertLessEqual(len(stdout), supervisor.FRAME_LIMIT)
        self.assertIn(b"frame exceeds", stderr)

    def test_fixed_argv_parser_rejects_reordered_or_extra_arguments(self) -> None:
        with self.assertRaisesRegex(supervisor.SupervisorError, "fixed broker"):
            supervisor._arguments(
                [
                    "--helper",
                    "h",
                    "--runtime-python",
                    "p",
                    "--config",
                    "c",
                    "--broker-pid",
                    "9",
                ]
            )
        with self.assertRaisesRegex(supervisor.SupervisorError, "fixed broker"):
            supervisor._arguments(
                [
                    "--broker-pid",
                    "9",
                    "--unshare",
                    "u",
                    "--runtime-python",
                    "p",
                    "--helper",
                    "h",
                    "--config",
                    "c",
                    "extra",
                ]
            )


if __name__ == "__main__":
    unittest.main()
