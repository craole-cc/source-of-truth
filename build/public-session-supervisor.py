#!/usr/bin/env python3
"""Single-threaded, unrouted process supervisor for the public-session helper.

This component supplies process transport only. Its caller-selected paths do
not authenticate a public generation, establish a trusted broker, validate
mount topology, or provide same-user isolation. It captures the current
namespace descriptors and passes them to the existing fixed-argv helper. It
does not invoke a shell.
"""

from __future__ import annotations

import ctypes
import fcntl
import os
import selectors
import signal
import stat
import subprocess
import sys
import threading
import time
from pathlib import Path
from types import FrameType

FRAME_LIMIT = 8 * 1024 * 1024
QUEUE_LIMIT = 16 * 1024 * 1024
STDERR_CAPTURE_LIMIT = 64 * 1024
READ_SIZE = 64 * 1024
SHUTDOWN_GRACE_SECONDS = 1.0
# Leave more than the broker's 15-second MCP request timeout after input EOF.
# This remains a bounded prototype contract, not a guarantee for queued work.
EOF_GRACE_SECONDS = 30.0
REAP_GRACE_SECONDS = 2.0
DIAGNOSTIC_FLUSH_SECONDS = 0.25
ATTESTED_CLEANUP_EXIT = 74
PR_SET_PDEATHSIG = 1
PR_SET_CHILD_SUBREAPER = 36
WAIT_ALL_CHILDREN = 0x40000000  # Linux __WALL includes clone children.
NS_GET_NSTYPE = 0xB703
NS_GET_USERNS = 0xB701
CLONE_NEWNS = 0x00020000
CLONE_NEWUSER = 0x10000000


class SupervisorError(RuntimeError):
    """An invalid supervisor input or bounded relay failure."""


def _executable(value: str, label: str) -> str:
    path = Path(value)
    if not path.is_absolute():
        raise SupervisorError(f"{label} must be an absolute path")
    try:
        resolved = path.resolve(strict=True)
        metadata = resolved.stat()
    except OSError as error:
        raise SupervisorError(f"{label} cannot be resolved: {error}") from error
    if (
        resolved != path
        or not stat.S_ISREG(metadata.st_mode)
        or not os.access(path, os.X_OK)
    ):
        raise SupervisorError(f"{label} must be a canonical executable file")
    return str(path)


def _config_path(value: str) -> str:
    path = Path(value)
    if not path.is_absolute():
        raise SupervisorError("config must be an absolute path")
    try:
        resolved = path.resolve(strict=True)
        metadata = resolved.stat()
    except OSError as error:
        raise SupervisorError(f"config cannot be resolved: {error}") from error
    if resolved != path or not stat.S_ISREG(metadata.st_mode):
        raise SupervisorError("config must be a canonical regular file")
    return str(path)


def _open_namespace(name: str) -> int:
    path = f"/proc/self/ns/{name}"
    descriptor: int | None = None
    try:
        descriptor = os.open(path, os.O_RDONLY | os.O_CLOEXEC)
        metadata = os.fstat(descriptor)
        if not stat.S_ISREG(metadata.st_mode):
            raise SupervisorError(f"current {name} namespace FD is not regular")
        return descriptor
    except OSError as error:
        if descriptor is not None:
            os.close(descriptor)
        raise SupervisorError(
            f"cannot capture current {name} namespace: {error}"
        ) from error
    except BaseException:
        if descriptor is not None:
            os.close(descriptor)
        raise


def _assert_namespace_pair(mount_fd: int, user_fd: int) -> None:
    try:
        if fcntl.ioctl(mount_fd, NS_GET_NSTYPE) != CLONE_NEWNS:
            raise SupervisorError("captured mount namespace has the wrong type")
        if fcntl.ioctl(user_fd, NS_GET_NSTYPE) != CLONE_NEWUSER:
            raise SupervisorError("captured user namespace has the wrong type")
        owner_fd = fcntl.ioctl(mount_fd, NS_GET_USERNS)
    except OSError as error:
        raise SupervisorError(
            f"cannot validate captured namespace ownership: {error}"
        ) from error
    try:
        owner = os.fstat(owner_fd)
        user = os.fstat(user_fd)
        if (owner.st_dev, owner.st_ino) != (user.st_dev, user.st_ino):
            raise SupervisorError("captured mount namespace has a different user owner")
    finally:
        os.close(owner_fd)


def _pdeathsig(parent_pid: int) -> None:
    """Set a direct-child parent-death signal before the helper execs."""
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(PR_SET_PDEATHSIG, signal.SIGKILL, 0, 0, 0) != 0:
        error_number = ctypes.get_errno()
        raise OSError(error_number, os.strerror(error_number))
    if os.getppid() != parent_pid:
        os.kill(os.getpid(), signal.SIGKILL)


def _arm_broker_death_signal(expected_broker_pid: int) -> None:
    """Terminate the supervisor if its broker parent disappears."""
    if expected_broker_pid <= 1 or os.getppid() != expected_broker_pid:
        raise SupervisorError("supervisor parent does not match the broker PID")
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(PR_SET_PDEATHSIG, signal.SIGTERM, 0, 0, 0) != 0:
        error_number = ctypes.get_errno()
        raise OSError(error_number, os.strerror(error_number))
    if os.getppid() != expected_broker_pid:
        os.kill(os.getpid(), signal.SIGTERM)


def _leader_exit_info(pid: int) -> os.waitid_result | None:
    """Observe child exit without reaping it (the PID anchors its group)."""
    if not all(
        hasattr(os, name)
        for name in ("waitid", "P_PID", "WEXITED", "WNOHANG", "WNOWAIT")
    ):
        raise SupervisorError(
            "Linux waitid(WNOWAIT) is required for safe group cleanup"
        )
    try:
        return os.waitid(os.P_PID, pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
    except ChildProcessError as error:
        raise SupervisorError(
            "owned child was reaped before process-group cleanup"
        ) from error


def _signal_owned_group(
    process: subprocess.Popen[bytes], number: int, *, anchor_confirmed: bool
) -> None:
    """Signal only the session created by this still-unreaped Popen child."""
    if not anchor_confirmed or process.returncode is not None:
        raise SupervisorError("refusing process-group signal after child was reaped")
    try:
        os.killpg(process.pid, number)
    except ProcessLookupError:
        pass


def _enable_subreaper() -> None:
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) != 0:
        error_number = ctypes.get_errno()
        raise OSError(error_number, os.strerror(error_number))


def _reap_owned_descendants(deadline: float) -> bool:
    """Wait for adopted descendants after the direct child has been reaped."""
    while time.monotonic() < deadline:
        try:
            exited = os.waitid(os.P_ALL, 0, os.WEXITED | os.WNOHANG | WAIT_ALL_CHILDREN)
        except ChildProcessError:
            return True
        if exited is None:
            time.sleep(0.02)
    return False


def _independent_nonblocking_stdio(fd: int, flags: int, label: str) -> int:
    """Reopen a pipe through procfs so O_NONBLOCK does not change the caller OFD."""
    opened: int | None = None
    try:
        original = os.fstat(fd)
        if not stat.S_ISFIFO(original.st_mode):
            raise SupervisorError(f"MCP {label} must be a pipe")
        opened = os.open(f"/proc/self/fd/{fd}", flags | os.O_NONBLOCK | os.O_CLOEXEC)
        current = os.fstat(opened)
        if (current.st_dev, current.st_ino, stat.S_IFMT(current.st_mode)) != (
            original.st_dev,
            original.st_ino,
            stat.S_IFMT(original.st_mode),
        ):
            os.close(opened)
            opened = None
            raise SupervisorError(f"MCP {label} identity changed while opening")
        if fcntl.fcntl(fd, fcntl.F_GETFL) & os.O_NONBLOCK:
            os.close(opened)
            opened = None
            raise SupervisorError(f"MCP {label} unexpectedly shares nonblocking flags")
        return opened
    except OSError as error:
        if opened is not None:
            os.close(opened)
        raise SupervisorError(
            f"cannot establish bounded MCP {label}: {error}"
        ) from error
    except BaseException:
        if opened is not None:
            os.close(opened)
        raise


def _complete_frames(pending: bytearray, chunk: bytes, label: str) -> bytes:
    """Buffer partial JSON-RPC lines and release only complete bounded frames."""
    complete = bytearray()
    for byte in chunk:
        if byte == 0x0A:
            if len(pending) > FRAME_LIMIT:
                raise SupervisorError(f"MCP {label} frame exceeds {FRAME_LIMIT} bytes")
            pending.append(byte)
            complete.extend(pending)
            pending.clear()
        else:
            pending.append(byte)
            if len(pending) > FRAME_LIMIT:
                raise SupervisorError(f"MCP {label} frame exceeds {FRAME_LIMIT} bytes")
    return bytes(complete)


def _close_pipe(stream: object | None) -> None:
    if stream is not None:
        try:
            stream.close()  # type: ignore[attr-defined]
        except OSError:
            pass


def _flush_diagnostics(fd: int, content: bytearray) -> None:
    """Best-effort, nonblocking stderr flush with a fixed wall-time bound."""
    deadline = time.monotonic() + DIAGNOSTIC_FLUSH_SECONDS
    offset = 0
    with selectors.DefaultSelector() as diagnostic_selector:
        diagnostic_selector.register(fd, selectors.EVENT_WRITE)
        while offset < len(content):
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not diagnostic_selector.select(remaining):
                return
            try:
                offset += os.write(fd, content[offset : offset + READ_SIZE])
            except BlockingIOError:
                continue
            except BrokenPipeError:
                return


def _report_error(error: BaseException) -> None:
    """Emit a short launch diagnostic without blocking on broker stderr."""
    descriptor: int | None = None
    try:
        descriptor = os.open(
            "/proc/self/fd/2", os.O_WRONLY | os.O_NONBLOCK | os.O_CLOEXEC
        )
        if not stat.S_ISFIFO(os.fstat(descriptor).st_mode):
            return
        message = f"public session supervisor failed closed: {error}\n".encode(
            "utf-8", errors="replace"
        )[:2048]
        _flush_diagnostics(descriptor, bytearray(message))
    except (OSError, ValueError):
        return
    finally:
        if descriptor is not None:
            os.close(descriptor)


def supervise(
    runtime_python: str,
    helper: str,
    config: str,
    unshare: str,
    *,
    attest_cleanup: bool = False,
) -> int:
    if threading.active_count() != 1:
        raise SupervisorError("supervisor must remain single-threaded")
    runtime_python = _executable(runtime_python, "runtime Python")
    helper = _executable(helper, "helper")
    unshare = _executable(unshare, "unshare")
    config = _config_path(config)
    if attest_cleanup:
        _enable_subreaper()

    opened: list[int] = []
    try:
        client_in = _independent_nonblocking_stdio(0, os.O_RDONLY, "stdin")
        opened.append(client_in)
        client_out = _independent_nonblocking_stdio(1, os.O_WRONLY, "stdout")
        opened.append(client_out)
        client_err = _independent_nonblocking_stdio(2, os.O_WRONLY, "stderr")
        opened.append(client_err)
        mount_fd = _open_namespace("mnt")
        opened.append(mount_fd)
        user_fd = _open_namespace("user")
        opened.append(user_fd)
        _assert_namespace_pair(mount_fd, user_fd)
    except BaseException:
        for descriptor in opened:
            try:
                os.close(descriptor)
            except OSError:
                pass
        raise
    process: subprocess.Popen[bytes] | None = None
    selector = selectors.DefaultSelector()
    child_input = bytearray()
    client_output = bytearray()
    stderr_capture = bytearray()
    input_frame = bytearray()
    output_frame = bytearray()
    input_eof = False
    child_stdout_eof = False
    child_stderr_eof = False
    requested_signal: int | None = None
    signal_forwarded = False
    shutdown_deadline: float | None = None
    killed_at: float | None = None
    parent_pid = os.getpid()
    group_anchor_confirmed = False
    forced_shutdown = False

    def note_signal(number: int, _frame: FrameType | None) -> None:
        nonlocal requested_signal
        requested_signal = number

    prior_handlers = {signal.SIGCHLD: signal.signal(signal.SIGCHLD, signal.SIG_DFL)}
    prior_handlers.update(
        {
            number: signal.signal(number, note_signal)
            for number in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP)
        }
    )
    try:
        argv = [
            unshare,
            "--user",
            "--map-root-user",
            "--mount",
            "--propagation",
            "private",
            "--",
            runtime_python,
            helper,
            "--config",
            config,
            "--outer-mount-fd",
            str(mount_fd),
            "--outer-user-fd",
            str(user_fd),
            "--operator-uid",
            str(os.geteuid()),
            "--operator-gid",
            str(os.getegid()),
        ]
        process = subprocess.Popen(
            argv,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            close_fds=True,
            pass_fds=(mount_fd, user_fd),
            start_new_session=True,
            preexec_fn=lambda: _pdeathsig(parent_pid),  # noqa: PLW1509 -- single-threaded process entrypoint
            env={"PATH": str(Path(runtime_python).parent), "LANG": "C", "LC_ALL": "C"},
            bufsize=0,
        )
        os.close(mount_fd)
        mount_fd = -1
        os.close(user_fd)
        user_fd = -1
        assert (
            process.stdin is not None
            and process.stdout is not None
            and process.stderr is not None
        )
        for stream in (process.stdin, process.stdout, process.stderr):
            os.set_blocking(stream.fileno(), False)

        selector.register(client_in, selectors.EVENT_READ, "client-in")
        selector.register(process.stdout, selectors.EVENT_READ, "child-out")
        selector.register(process.stderr, selectors.EVENT_READ, "child-err")

        while True:
            now = time.monotonic()
            exit_info = _leader_exit_info(process.pid)
            group_anchor_confirmed = True
            if exit_info is not None and exit_info.si_pid and killed_at is None:
                # The unreaped leader keeps its PID/PGID reserved while any
                # descendants are stopped.
                _signal_owned_group(
                    process, signal.SIGKILL, anchor_confirmed=group_anchor_confirmed
                )
                killed_at = now
            if requested_signal is not None and not signal_forwarded:
                if exit_info is None:
                    forced_shutdown = True
                _signal_owned_group(
                    process, signal.SIGTERM, anchor_confirmed=group_anchor_confirmed
                )
                signal_forwarded = True
                shutdown_deadline = now + SHUTDOWN_GRACE_SECONDS
            if input_eof and shutdown_deadline is None:
                shutdown_deadline = now + EOF_GRACE_SECONDS
            if (
                shutdown_deadline is not None
                and now >= shutdown_deadline
                and killed_at is None
            ):
                forced_shutdown = True
                _signal_owned_group(
                    process, signal.SIGKILL, anchor_confirmed=group_anchor_confirmed
                )
                killed_at = now

            if child_input and process.stdin is not None:
                try:
                    selector.modify(process.stdin, selectors.EVENT_WRITE, "child-in")
                except KeyError:
                    selector.register(process.stdin, selectors.EVENT_WRITE, "child-in")
            elif process.stdin is not None:
                try:
                    selector.unregister(process.stdin)
                except KeyError:
                    pass

            if client_output:
                try:
                    selector.register(client_out, selectors.EVENT_WRITE, "client-out")
                except KeyError:
                    selector.modify(client_out, selectors.EVENT_WRITE, "client-out")
            else:
                try:
                    selector.unregister(client_out)
                except KeyError:
                    pass

            if (
                exit_info is not None
                and child_stdout_eof
                and child_stderr_eof
                and not client_output
            ):
                break
            if killed_at is not None and now - killed_at > REAP_GRACE_SECONDS:
                raise SupervisorError(
                    "owned process group did not close its output pipes"
                )

            timeout = 0.1
            if shutdown_deadline is not None:
                timeout = min(timeout, max(0.0, shutdown_deadline - now))
            for key, _ in selector.select(timeout):
                kind = key.data
                fd = key.fd
                if kind == "client-in":
                    chunk = os.read(fd, READ_SIZE)
                    if not chunk:
                        if input_frame:
                            raise SupervisorError(
                                "MCP request ended with an incomplete frame"
                            )
                        input_eof = True
                        selector.unregister(client_in)
                        if not child_input and process.stdin is not None:
                            try:
                                selector.unregister(process.stdin)
                            except KeyError:
                                pass
                            _close_pipe(process.stdin)
                            process.stdin = None
                        continue
                    framed = _complete_frames(input_frame, chunk, "request")
                    if len(child_input) + len(framed) > QUEUE_LIMIT:
                        raise SupervisorError("MCP request queue exceeded its bound")
                    child_input.extend(framed)
                elif kind == "child-in":
                    try:
                        written = os.write(fd, child_input[:READ_SIZE])
                    except BrokenPipeError:
                        child_input.clear()
                        if process.stdin is not None:
                            selector.unregister(process.stdin)
                            _close_pipe(process.stdin)
                            process.stdin = None
                        continue
                    del child_input[:written]
                    if input_eof and not child_input and process.stdin is not None:
                        selector.unregister(process.stdin)
                        _close_pipe(process.stdin)
                        process.stdin = None
                elif kind == "child-out":
                    chunk = os.read(fd, READ_SIZE)
                    if not chunk:
                        if output_frame:
                            raise SupervisorError(
                                "MCP response ended with an incomplete frame"
                            )
                        child_stdout_eof = True
                        selector.unregister(process.stdout)
                        _close_pipe(process.stdout)
                        process.stdout = None
                        continue
                    framed = _complete_frames(output_frame, chunk, "response")
                    if len(client_output) + len(framed) > QUEUE_LIMIT:
                        raise SupervisorError("MCP response queue exceeded its bound")
                    client_output.extend(framed)
                elif kind == "child-err":
                    chunk = os.read(fd, READ_SIZE)
                    if not chunk:
                        child_stderr_eof = True
                        selector.unregister(process.stderr)
                        _close_pipe(process.stderr)
                        process.stderr = None
                        continue
                    remaining = STDERR_CAPTURE_LIMIT - len(stderr_capture)
                    if remaining > 0:
                        stderr_capture.extend(chunk[:remaining])
                elif kind == "client-out":
                    try:
                        written = os.write(client_out, client_output[:READ_SIZE])
                    except BrokenPipeError:
                        client_output.clear()
                        requested_signal = signal.SIGPIPE
                        continue
                    del client_output[:written]

        # The leader remains unreaped through group signalling and is reaped once.
        status = process.wait(timeout=REAP_GRACE_SECONDS)
        if not attest_cleanup:
            return status

        # The fixed monitor may exit before its sandbox PID 1. The subreaper must
        # see its adopted children exit as well. This only covers the owned subtree.
        descendants_reaped = _reap_owned_descendants(
            time.monotonic() + REAP_GRACE_SECONDS
        )
        if status != ATTESTED_CLEANUP_EXIT and not forced_shutdown and descendants_reaped:
            if status != 0:
                message = f"helper exited unsuccessfully ({status}); owned descendants were reaped\n".encode()
                stderr_capture.extend(message[: max(0, STDERR_CAPTURE_LIMIT - len(stderr_capture))])
            return ATTESTED_CLEANUP_EXIT
        if not descendants_reaped or status == ATTESTED_CLEANUP_EXIT:
            return 1
        return status
    except BaseException:
        if process is not None and process.returncode is None:
            try:
                _leader_exit_info(process.pid)
                _signal_owned_group(process, signal.SIGKILL, anchor_confirmed=True)
                process.wait(timeout=REAP_GRACE_SECONDS)
            except (
                ChildProcessError,
                OSError,
                subprocess.TimeoutExpired,
                SupervisorError,
            ):
                pass
        raise
    finally:
        if stderr_capture:
            _flush_diagnostics(client_err, stderr_capture)
        for stream in (client_in, client_out, client_err):
            try:
                os.close(stream)
            except OSError:
                pass
        if mount_fd >= 0:
            os.close(mount_fd)
        if user_fd >= 0:
            os.close(user_fd)
        if process is not None:
            _close_pipe(process.stdin)
            _close_pipe(process.stdout)
            _close_pipe(process.stderr)
        selector.close()
        for number, prior in prior_handlers.items():
            signal.signal(number, prior)


def _arguments(argv: list[str]) -> tuple[int, str, str, str, str]:
    expected = (
        "--broker-pid",
        "--unshare",
        "--runtime-python",
        "--helper",
        "--config",
    )
    if len(argv) != 10 or tuple(argv[index] for index in (0, 2, 4, 6, 8)) != expected:
        raise SupervisorError(
            "expected exactly fixed broker/unshare/runtime/helper/config argv"
        )
    try:
        broker_pid = int(argv[1], 10)
    except ValueError as error:
        raise SupervisorError("broker PID must be a decimal integer") from error
    if broker_pid <= 1:
        raise SupervisorError("broker PID must be greater than one")
    return broker_pid, argv[3], argv[5], argv[7], argv[9]


def main() -> int:
    if threading.active_count() != 1:
        raise SupervisorError("supervisor must start single-threaded")
    args = sys.argv[1:]
    attest_cleanup = args[-1:] == ["--attest-cleanup"]
    if attest_cleanup:
        args.pop()
    broker_pid, unshare, runtime_python, helper, config = _arguments(args)
    _arm_broker_death_signal(broker_pid)
    return supervise(
        runtime_python, helper, config, unshare, attest_cleanup=attest_cleanup
    )


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, SupervisorError, subprocess.TimeoutExpired, ValueError) as error:
        _report_error(error)
        raise SystemExit(1) from error
