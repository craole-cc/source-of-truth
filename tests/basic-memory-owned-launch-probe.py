"""Draft: run Basic Memory through a test-only descriptor-owning Bubblewrap helper.

The helper runs as a separate single-threaded process. This probe does not use
``preexec_fn`` from the async MCP client or the Rust broker.
This draft is not an accepted launcher. See the Phase 5 tracker for open review items.
It does not establish a supported production topology or same-user secret isolation;
manifest verification and descriptor opening are separate operations with a race.
"""

from __future__ import annotations

import argparse
import asyncio
import errno
import json
import os
import selectors
import shutil
import signal
import socket
import stat
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any

PROJECT_NAME = "sot-owned-launch-fixture"
PUBLIC_NOTE = "public/skills/workflow.md"
PRIVATE_NOTE = "private/private-canary.md"
CANARY_FILE = "not-mounted/private-canary.md"
PRIVATE_BODY_PREFIX = "Synthetic private body must not be mounted: "
OUTPUT_LIMIT = 128 * 1024
NETWORK_FAILURES = {errno.ECONNREFUSED, errno.EHOSTUNREACH, errno.ENETUNREACH}


class OutputLimitExceeded(RuntimeError):
    """Raised when a child writes beyond the per-stream capture limit."""


def fd_identity(fd: int) -> tuple[int, int, int]:
    metadata = os.fstat(fd)
    return metadata.st_dev, metadata.st_ino, stat.S_IFMT(metadata.st_mode)


def store_root(path: Path) -> Path:
    for candidate in (path, *path.parents):
        if candidate.parent == Path("/nix/store"):
            return candidate
    raise ValueError(f"path is not inside the Nix store: {path}")


def read_store_closure(arguments: argparse.Namespace) -> tuple[Path, ...]:
    manifest = arguments.store_paths_file
    if not manifest.is_absolute():
        raise ValueError("Nix store path manifest must be absolute")
    metadata = manifest.lstat()
    if stat.S_ISLNK(metadata.st_mode) or not stat.S_ISREG(metadata.st_mode):
        raise ValueError("Nix store path manifest must be a regular file")
    paths = tuple(
        Path(line) for line in manifest.read_text(encoding="utf-8").splitlines() if line
    )
    if not paths:
        raise ValueError("Nix store path manifest is empty")
    if len(set(paths)) != len(paths):
        raise ValueError("Nix store path manifest contains duplicates")
    required_roots = {
        store_root(arguments.runtime_python),
        store_root(arguments.basic_memory),
        store_root(arguments.bubblewrap),
        store_root(arguments.model_cache),
    }
    for path in paths:
        if not path.is_absolute() or Path("/nix/store") not in path.parents:
            raise ValueError(f"closure entry is not a Nix store path: {path}")
        metadata = path.lstat()
        if stat.S_ISLNK(metadata.st_mode) or not (
            stat.S_ISDIR(metadata.st_mode) or stat.S_ISREG(metadata.st_mode)
        ):
            raise ValueError(f"closure entry has an unsupported type: {path}")
    listed_roots = set(paths)
    for executable in (
        arguments.runtime_python,
        arguments.basic_memory,
        arguments.bubblewrap,
    ):
        target = executable.resolve(strict=True)
        if not target.is_file() or not os.access(target, os.X_OK):
            raise ValueError(
                f"executable target is not an executable file: {executable}"
            )
        if store_root(target) not in listed_roots:
            raise ValueError(
                f"executable target is outside the supplied closure: {target}"
            )
    if not required_roots.issubset(set(paths)):
        missing = sorted(str(path) for path in required_roots - set(paths))
        raise ValueError(
            f"Nix closure manifest omits required runtime roots: {missing}"
        )
    return paths


def run_capture(
    command: Sequence[str],
    *,
    env: dict[str, str],
    timeout: float,
    ready_marker: Path | None = None,
    startup_timeout: float = 5,
) -> tuple[int, str, str]:
    process = subprocess.Popen(
        command,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        close_fds=True,
        start_new_session=True,
        env=env,
    )
    if ready_marker is not None:
        startup_deadline = time.monotonic() + startup_timeout
        while not ready_marker.exists():
            if process.poll() is not None:
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                raise AssertionError(
                    "command exited before creating its readiness marker"
                )
            if time.monotonic() >= startup_deadline:
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                process.wait(timeout=2)
                raise TimeoutError(
                    f"command did not create its readiness marker within {startup_timeout:g} seconds"
                )
            time.sleep(0.01)
    return bounded_communicate(process, timeout=timeout)


def bounded_communicate(
    process: subprocess.Popen[bytes], *, timeout: float
) -> tuple[int, str, str]:
    captured: dict[Any, bytearray] = {}
    selector: selectors.BaseSelector | None = None
    try:
        selector = selectors.DefaultSelector()
        for stream in (process.stdout, process.stderr):
            if stream is not None:
                captured[stream] = bytearray()
                selector.register(stream, selectors.EVENT_READ)
        deadline = time.monotonic() + timeout
        while selector.get_map():
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError(
                    f"command exceeded {timeout:g}-second deadline before captured pipes reached EOF"
                )
            for key, _ in selector.select(remaining):
                stream = key.fileobj
                chunk = os.read(stream.fileno(), 64 * 1024)
                if not chunk:
                    selector.unregister(stream)
                    stream.close()
                    continue
                output = captured[stream]
                allowed = OUTPUT_LIMIT - len(output)
                if len(chunk) > allowed:
                    stream_name = "stderr" if stream is process.stderr else "stdout"
                    raise OutputLimitExceeded(
                        f"captured {stream_name} exceeded the {OUTPUT_LIMIT}-byte per-stream limit"
                    )
                output.extend(chunk)
        process.wait(timeout=max(0.0, deadline - time.monotonic()))
    except BaseException:
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        try:
            process.kill()
        except ProcessLookupError:
            pass
        try:
            process.wait(timeout=2)
        except subprocess.TimeoutExpired:
            pass
        for stream in captured:
            if not stream.closed:
                stream.close()
        raise
    finally:
        if selector is not None:
            selector.close()
    return (
        process.returncode,
        bytes(captured.get(process.stdout, b"")).decode(errors="replace"),
        bytes(captured.get(process.stderr, b"")).decode(errors="replace"),
    )


def verify_manifest(arguments: argparse.Namespace, mode: str) -> None:
    if mode not in {"--manifest-out", "--verify-manifest"}:
        raise ValueError("unsupported manifest verifier mode")
    script = arguments.resource_root / "build/verify-public-archive.py"
    metadata = script.lstat()
    if stat.S_ISLNK(metadata.st_mode) or not stat.S_ISREG(metadata.st_mode):
        raise ValueError("fixed public verifier resource must be a regular file")
    command = [
        str(arguments.runtime_python),
        str(script),
        str(arguments.repository),
        arguments.commit,
        arguments.vault_path,
        str(arguments.source_root),
        str(arguments.mirror_root),
        "--prepared-shape",
        mode,
        str(arguments.manifest),
        "--timeout-seconds",
        "20",
    ]
    environment = {
        "PATH": str(arguments.git_executable.parent),
        "HOME": str(arguments.helper_home),
        "PYTHONDONTWRITEBYTECODE": "1",
        "PYTHONNOUSERSITE": "1",
    }
    status, stdout, stderr = run_capture(command, env=environment, timeout=25)
    if status != 0:
        raise ValueError(
            f"public Git manifest verification failed: {stdout[-2000:]} {stderr[-2000:]}"
        )


def validate_helper_inputs(arguments: argparse.Namespace) -> None:
    paths: dict[str, tuple[Path, bool]] = {
        "repository": (arguments.repository, True),
        "generation": (arguments.generation, True),
        "source root": (arguments.source_root, True),
        "mirror root": (arguments.mirror_root, True),
        "manifest": (arguments.manifest, False),
        "state": (arguments.state, True),
        "private canary": (arguments.private_canary, False),
        "runtime Python": (arguments.runtime_python, False),
        "Basic Memory CLI": (arguments.basic_memory, False),
        "Bubblewrap": (arguments.bubblewrap, False),
        "model cache": (arguments.model_cache, True),
        "Nix store path manifest": (arguments.store_paths_file, False),
        "Git executable": (arguments.git_executable, False),
        "resource root": (arguments.resource_root, True),
        "helper home": (arguments.helper_home, True),
    }
    closure = set(read_store_closure(arguments))
    allowed_store_symlinks = {"runtime Python", "Basic Memory CLI", "Bubblewrap"}
    for label, (path, directory) in paths.items():
        if not path.is_absolute():
            raise ValueError(f"{label} path must be absolute")
        metadata = path.lstat()
        if stat.S_ISLNK(metadata.st_mode):
            if label not in allowed_store_symlinks:
                raise ValueError(f"{label} path has an unsupported file type")
            target = path.resolve(strict=True)
            if (
                store_root(target) not in closure
                or not target.is_file()
                or not os.access(target, os.X_OK)
            ):
                raise ValueError(f"{label} symlink target is not a listed executable")
            continue
        if (directory and not stat.S_ISDIR(metadata.st_mode)) or (
            not directory and not stat.S_ISREG(metadata.st_mode)
        ):
            raise ValueError(f"{label} path has an unsupported file type")
    if arguments.generation.name != "source-of-truth-memory.owned-probe":
        raise ValueError("generation name does not match the explicit synthetic layout")
    if arguments.source_root != arguments.generation / "source/library":
        raise ValueError("source root is outside the explicit synthetic generation")
    if arguments.mirror_root != arguments.generation / "mirror/library":
        raise ValueError("mirror root is outside the explicit synthetic generation")
    if arguments.manifest != arguments.generation / "public.manifest.json":
        raise ValueError("manifest is outside the explicit synthetic generation")
    if arguments.private_canary.is_relative_to(
        arguments.generation
    ) or arguments.private_canary.is_relative_to(arguments.mirror_root):
        raise ValueError(
            "private canary must stay outside the public generation and mirror"
        )
    if not arguments.commit or any(
        character not in "0123456789abcdef" for character in arguments.commit
    ):
        raise ValueError("commit must be an explicit lowercase Git object ID")
    marker = arguments.generation / "snapshot.commit"
    if marker.read_text(encoding="ascii").strip() != arguments.commit:
        raise ValueError("generation marker differs from the explicit Git commit")


def preexec_revalidator(
    public_fd: int,
    public_identity: tuple[int, int, int],
    private_fd: int,
    private_identity: tuple[int, int, int],
    replacement_path: Path | None,
    rejection_marker: Path | None = None,
    force_unrelated_failure: bool = False,
    unrelated_failure_marker: Path | None = None,
) -> Callable[[], None]:
    def check() -> None:
        # The helper checks its own thread count before Popen. This is only a
        # post-fork diagnostic, not evidence of the parent's thread state.
        if threading.active_count() != 1:
            raise RuntimeError("descriptor helper must remain single-threaded")
        if force_unrelated_failure:
            if unrelated_failure_marker is not None:
                marker_fd = os.open(
                    unrelated_failure_marker,
                    os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_CLOEXEC,
                    0o600,
                )
                try:
                    os.write(marker_fd, b"synthetic-unrelated-preexec-failure\n")
                finally:
                    os.close(marker_fd)
            raise RuntimeError("synthetic unrelated preexec failure")
        if replacement_path is not None:
            replacement_fd = os.open(
                replacement_path, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC
            )
            try:
                os.dup2(replacement_fd, public_fd, inheritable=True)
            finally:
                os.close(replacement_fd)
        if fd_identity(public_fd) != public_identity:
            if rejection_marker is not None:
                marker_fd = os.open(
                    rejection_marker,
                    os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_CLOEXEC,
                    0o600,
                )
                try:
                    os.write(marker_fd, b"public-mount-fd-identity-mismatch\n")
                finally:
                    os.close(marker_fd)
            raise RuntimeError("public mount descriptor identity changed before exec")
        if not stat.S_ISDIR(os.fstat(public_fd).st_mode):
            raise RuntimeError("public mount descriptor is not a directory")
        if not os.get_inheritable(public_fd):
            raise RuntimeError(
                "pass_fds did not make the public descriptor inheritable"
            )
        if fd_identity(private_fd) != private_identity:
            raise RuntimeError("unlisted private descriptor changed before close_fds")
        os.close(private_fd)

    return check


def bwrap_argv(
    arguments: argparse.Namespace,
    public_fd: int,
    *,
    read_only: bool,
    command: Sequence[str],
) -> list[str]:
    bind_flag = "--ro-bind-fd" if read_only else "--bind-fd"
    return [
        str(arguments.bubblewrap),
        "--die-with-parent",
        "--unshare-net",
        "--unshare-pid",
        "--new-session",
        "--dir",
        "/nix",
        "--dir",
        "/nix/store",
        *[
            value
            for path in read_store_closure(arguments)
            for value in ("--ro-bind", str(path), str(path))
        ],
        bind_flag,
        str(public_fd),
        "/workspace",
        "--bind",
        str(arguments.state),
        "/state",
        "--ro-bind",
        str(arguments.model_cache),
        "/model-cache",
        "--tmpfs",
        "/tmp",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--chdir",
        "/",
        "--clearenv",
        "--setenv",
        "PATH",
        str(arguments.runtime_python.parent),
        "--setenv",
        "HOME",
        "/state/home",
        "--setenv",
        "BASIC_MEMORY_CONFIG_DIR",
        "/state/config",
        "--setenv",
        "BASIC_MEMORY_FORCE_LOCAL",
        "true",
        "--setenv",
        "BASIC_MEMORY_CLOUD_MODE",
        "0",
        "--setenv",
        "BASIC_MEMORY_AUTO_UPDATE",
        "false",
        "--setenv",
        "XDG_CACHE_HOME",
        "/state/cache",
        "--setenv",
        "FASTEMBED_CACHE_PATH",
        "/model-cache",
        "--setenv",
        "HF_HUB_OFFLINE",
        "1",
        "--setenv",
        "TRANSFORMERS_OFFLINE",
        "1",
        "--setenv",
        "HF_HUB_DISABLE_TELEMETRY",
        "1",
        "--setenv",
        "TOKENIZERS_PARALLELISM",
        "false",
        "--setenv",
        "PYTHONDONTWRITEBYTECODE",
        "1",
        "--setenv",
        "TMPDIR",
        "/tmp",
        "--",
        *command,
    ]


def launch_bwrap(
    arguments: argparse.Namespace,
    command: Sequence[str]
    | Callable[[tuple[int, int, int], tuple[int, int, int]], Sequence[str]],
    *,
    read_only: bool,
    timeout: float,
    inherit_stdio: bool,
    replace_public_fd: bool = False,
    rejection_marker: Path | None = None,
    force_unrelated_preexec_failure: bool = False,
    unrelated_failure_marker: Path | None = None,
) -> tuple[int, str, str]:
    if threading.active_count() != 1:
        raise RuntimeError("preexec_fn must run from a single-threaded helper process")
    verify_manifest(arguments, "--verify-manifest")
    public_fd = os.open(
        arguments.mirror_root,
        os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC | os.O_NOFOLLOW,
    )
    private_fd = -1
    try:
        private_fd = os.open(
            arguments.private_canary, os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW
        )
        public_identity = fd_identity(public_fd)
        private_identity = fd_identity(private_fd)
        replacement = arguments.source_root / "public" if replace_public_fd else None
        revalidate = preexec_revalidator(
            public_fd,
            public_identity,
            private_fd,
            private_identity,
            replacement,
            rejection_marker,
            force_unrelated_preexec_failure,
            unrelated_failure_marker,
        )
        child_command = (
            command(public_identity, private_identity) if callable(command) else command
        )
        process = subprocess.Popen(
            bwrap_argv(
                arguments, public_fd, read_only=read_only, command=child_command
            ),
            stdin=None if inherit_stdio else subprocess.DEVNULL,
            stdout=None if inherit_stdio else subprocess.PIPE,
            stderr=None if inherit_stdio else subprocess.PIPE,
            close_fds=True,
            pass_fds=(public_fd, private_fd),
            preexec_fn=revalidate,  # noqa: PLW1509 - helper checks single-threaded ownership before Popen.
            start_new_session=True,
        )
        if inherit_stdio:
            try:
                return process.wait(timeout=timeout), "", ""
            except subprocess.TimeoutExpired as error:
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                process.kill()
                try:
                    process.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    pass
                raise TimeoutError(
                    f"Bubblewrap child exceeded {timeout:g}-second deadline"
                ) from error
        return bounded_communicate(process, timeout=timeout)
    finally:
        try:
            if private_fd >= 0:
                os.close(private_fd)
                try:
                    os.fstat(private_fd)
                except OSError as error:
                    if error.errno != errno.EBADF:
                        raise
                else:
                    raise AssertionError(
                        "private descriptor owner failed to close its descriptor"
                    )
        finally:
            os.close(public_fd)
            try:
                os.fstat(public_fd)
            except OSError as error:
                if error.errno != errno.EBADF:
                    raise
            else:
                raise AssertionError(
                    "public descriptor owner failed to close its descriptor"
                )


def assert_descriptor_reuse_rejected(rejection_marker: Path) -> None:
    try:
        signal = rejection_marker.read_bytes()
    except FileNotFoundError:
        signal = None
    if signal != b"public-mount-fd-identity-mismatch\n":
        raise AssertionError(
            "descriptor reuse failed without the identity-mismatch signal"
        )


def diagnostic_code() -> str:
    return """\
import errno, json, os, socket, sys
host_net, host_pid, public_dev, public_ino, private_dev, private_ino, port = map(int, sys.argv[1:])
net_inode = os.stat('/proc/self/ns/net').st_ino
pid_inode = os.stat('/proc/self/ns/pid').st_ino
if net_inode == host_net or pid_inode == host_pid:
    raise SystemExit('child namespace inode matches host')
with open('/workspace/public/skills/workflow.md', encoding='utf-8') as handle:
    content = handle.read()
if 'public-owned-launch-canary-' not in content:
    raise SystemExit('public descriptor mount canary was unavailable')
if os.path.exists('/workspace/not-mounted/private-canary.md') or os.path.exists('/workspace/private/private-canary.md'):
    raise SystemExit('an unmounted private canary path became reachable')
public_fds = []
private_fds = []
for name in os.listdir('/proc/self/fd'):
    try:
        metadata = os.stat('/proc/self/fd/' + name)
    except OSError:
        continue
    identity = (metadata.st_dev, metadata.st_ino)
    if identity == (public_dev, public_ino):
        public_fds.append(int(name))
    if identity == (private_dev, private_ino):
        private_fds.append(int(name))
if public_fds or private_fds:
    raise SystemExit(f'fd closure failed: public={public_fds!r}, private={private_fds!r}')
try:
    with socket.create_connection(('127.0.0.1', port), timeout=1):
        raise SystemExit('host loopback listener was reachable')
except OSError as error:
    if error.errno not in {errno.ECONNREFUSED, errno.EHOSTUNREACH, errno.ENETUNREACH}:
        raise SystemExit(f'loopback canary failed unexpectedly: {error!r}')
print(json.dumps({'net': net_inode, 'pid': pid_inode, 'public_fds': public_fds, 'private_fds': private_fds}))
"""


def launch_diagnostic(arguments: argparse.Namespace) -> dict[str, Any]:
    host_net = os.stat("/proc/self/ns/net").st_ino
    host_pid = os.stat("/proc/self/ns/pid").st_ino

    def child_command(
        public_identity: tuple[int, int, int], private_identity: tuple[int, int, int]
    ) -> list[str]:
        return [
            str(arguments.runtime_python),
            "-c",
            diagnostic_code(),
            str(host_net),
            str(host_pid),
            str(public_identity[0]),
            str(public_identity[1]),
            str(private_identity[0]),
            str(private_identity[1]),
            str(arguments.canary_port),
        ]

    status, stdout, stderr = launch_bwrap(
        arguments,
        child_command,
        read_only=True,
        timeout=20,
        inherit_stdio=False,
    )
    if status != 0:
        raise AssertionError(
            f"owned Bubblewrap topology probe failed:\n{stdout}\n{stderr}"
        )
    return json.loads(stdout)


def run_helper(arguments: argparse.Namespace) -> int:
    if arguments.helper_mode == "run":
        command = arguments.command
        if command and command[0] == "--":
            command = command[1:]
        if not command:
            raise ValueError("helper run mode needs a command after --")
        status, stdout, stderr = launch_bwrap(
            arguments,
            command,
            read_only=arguments.read_only,
            timeout=arguments.timeout,
            inherit_stdio=False,
        )
        sys.stdout.write(stdout)
        sys.stderr.write(stderr)
        return status
    if arguments.helper_mode == "serve":
        # Test-only transport: stdio is inherited directly, so this mode has no
        # per-message framing, input, or output byte cap. Its one-hour wait is a
        # lifecycle deadline only. This is not suitable as a production broker.
        return launch_bwrap(
            arguments,
            [
                str(arguments.basic_memory),
                "mcp",
                "--transport",
                "stdio",
                "--project",
                PROJECT_NAME,
            ],
            read_only=True,
            timeout=3600,
            inherit_stdio=True,
        )[0]
    if arguments.helper_mode == "diagnostic":
        print(json.dumps(launch_diagnostic(arguments), sort_keys=True))
        return 0
    if arguments.helper_mode == "reuse":
        rejection_marker = arguments.state / "descriptor-reuse-rejected"
        rejection_marker.unlink(missing_ok=True)
        try:
            launch_bwrap(
                arguments,
                [str(arguments.runtime_python), "-c", "pass"],
                read_only=True,
                timeout=10,
                inherit_stdio=False,
                replace_public_fd=True,
                rejection_marker=rejection_marker,
            )
        except subprocess.SubprocessError:
            assert_descriptor_reuse_rejected(rejection_marker)
            print("public mount FD identity mismatch rejected before exec")
            return 0
        finally:
            rejection_marker.unlink(missing_ok=True)
        raise AssertionError("child-side descriptor identity check accepted reused FD")
    if arguments.helper_mode == "preexec-failure":
        rejection_marker = arguments.state / "unrelated-reuse-rejected"
        unrelated_marker = arguments.state / "unrelated-preexec-failure-observed"
        rejection_marker.unlink(missing_ok=True)
        unrelated_marker.unlink(missing_ok=True)
        try:
            try:
                launch_bwrap(
                    arguments,
                    [str(arguments.runtime_python), "-c", "pass"],
                    read_only=True,
                    timeout=10,
                    inherit_stdio=False,
                    rejection_marker=rejection_marker,
                    force_unrelated_preexec_failure=True,
                    unrelated_failure_marker=unrelated_marker,
                )
            except subprocess.SubprocessError:
                if (
                    unrelated_marker.read_bytes()
                    != b"synthetic-unrelated-preexec-failure\n"
                ):
                    raise AssertionError(
                        "unrelated preexec failure control did not fire"
                    )
                try:
                    assert_descriptor_reuse_rejected(rejection_marker)
                except AssertionError as error:
                    if "without the identity-mismatch signal" not in str(error):
                        raise
                    print("unrelated preexec failure rejected by reuse assertion")
                    return 0
                raise AssertionError("unrelated preexec failure counted as FD reuse")
            raise AssertionError("unrelated preexec failure control did not fail")
        finally:
            rejection_marker.unlink(missing_ok=True)
            unrelated_marker.unlink(missing_ok=True)
    raise ValueError("unsupported helper mode")


def helper_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument(
        "--helper-mode",
        choices=("run", "serve", "diagnostic", "reuse", "preexec-failure"),
        required=True,
    )
    parser.add_argument("--repository", type=Path, required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--vault-path", required=True)
    parser.add_argument("--generation", type=Path, required=True)
    parser.add_argument("--source-root", type=Path, required=True)
    parser.add_argument("--mirror-root", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--state", type=Path, required=True)
    parser.add_argument("--private-canary", type=Path, required=True)
    parser.add_argument("--runtime-python", type=Path, required=True)
    parser.add_argument("--basic-memory", type=Path, required=True)
    parser.add_argument("--bubblewrap", type=Path, required=True)
    parser.add_argument("--model-cache", type=Path, required=True)
    parser.add_argument("--store-paths-file", type=Path, required=True)
    parser.add_argument("--git-executable", type=Path, required=True)
    parser.add_argument("--resource-root", type=Path, required=True)
    parser.add_argument("--helper-home", type=Path, required=True)
    parser.add_argument("--canary-port", type=int, default=0)
    parser.add_argument("--read-only", action="store_true")
    parser.add_argument("--timeout", type=float, default=240)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    return parser


def helper_arguments(
    fixture: argparse.Namespace, mode: str, *, read_only: bool = False
) -> list[str]:
    values = [
        "--helper-mode",
        mode,
        "--repository",
        str(fixture.repository),
        "--commit",
        fixture.commit,
        "--vault-path",
        fixture.vault_path,
        "--generation",
        str(fixture.generation),
        "--source-root",
        str(fixture.source_root),
        "--mirror-root",
        str(fixture.mirror_root),
        "--manifest",
        str(fixture.manifest),
        "--state",
        str(fixture.state),
        "--private-canary",
        str(fixture.private_canary),
        "--runtime-python",
        str(fixture.runtime_python),
        "--basic-memory",
        str(fixture.basic_memory),
        "--bubblewrap",
        str(fixture.bubblewrap),
        "--model-cache",
        str(fixture.model_cache),
        "--store-paths-file",
        str(fixture.store_paths_file),
        "--git-executable",
        str(fixture.git_executable),
        "--resource-root",
        str(fixture.resource_root),
        "--helper-home",
        str(fixture.helper_home),
        "--canary-port",
        str(fixture.canary_port),
    ]
    if read_only:
        values.append("--read-only")
    return values


def invoke_helper(
    fixture: argparse.Namespace,
    mode: str,
    command: Sequence[str] = (),
    *,
    read_only: bool = False,
    helper_timeout: float | None = None,
) -> str:
    helper = Path(__file__).resolve()
    argv = [
        str(fixture.runtime_python),
        str(helper),
        *helper_arguments(fixture, mode, read_only=read_only),
        *(["--timeout", str(helper_timeout)] if helper_timeout is not None else []),
        "--",
        *command,
    ]
    status, stdout, stderr = run_capture(argv, env=fixture.environment, timeout=300)
    if status != 0:
        raise AssertionError(
            f"descriptor helper {mode} failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        )
    return stdout + stderr


def run_host(
    command: Sequence[str], *, cwd: Path, env: dict[str, str], timeout: float = 30
) -> str:
    status, stdout, stderr = run_capture(command, env=env, timeout=timeout)
    if status != 0:
        raise AssertionError(
            f"command failed: {command!r}\nstdout:\n{stdout}\nstderr:\n{stderr}"
        )
    return stdout


def write_fixture(root: Path, marker: str, private_body_marker: str) -> None:
    public_note = root / "vault/public/skills/workflow.md"
    public_note.parent.mkdir(parents=True)
    public_note.write_text(
        "---\n"
        "id: skill-owned-launch-workflow\n"
        "type: skill\n"
        "title: Owned Launch Workflow\n"
        "created: 2025-01-01\n"
        "modified: 2025-01-01\n"
        "author: manual\n"
        "source_tool: manual\n"
        "visibility: public\n"
        "lifecycle: active\n"
        "status: active\n"
        "description: Synthetic descriptor-bound public workflow.\n"
        "tools: []\n"
        "agents: []\n"
        "secrets: []\n"
        "version: 1\n"
        "---\n\n"
        f"# Owned Launch Workflow\n\nPublic canary: {marker}\n",
        encoding="utf-8",
    )
    private_note = root / "vault/private/private-canary.md"
    private_note.parent.mkdir(parents=True)
    private_note.write_text(
        f"# Private Companion Canary\n\n{PRIVATE_BODY_PREFIX}{private_body_marker}\n",
        encoding="utf-8",
    )
    outside = root / CANARY_FILE
    outside.parent.mkdir(parents=True)
    outside.write_text("Synthetic unmounted descriptor canary.\n", encoding="utf-8")


def prepare_fixture(
    arguments: argparse.Namespace,
    root: Path,
    git: Path,
    marker: str,
    private_body_marker: str,
) -> argparse.Namespace:
    repository = root / "repository"
    repository.mkdir()
    run_host(
        [str(git), "init", "-q", str(repository)], cwd=root, env=arguments.environment
    )
    write_fixture(repository, marker, private_body_marker)
    run_host(
        [str(git), "-C", str(repository), "add", "."],
        cwd=root,
        env=arguments.environment,
    )
    run_host(
        [
            str(git),
            "-C",
            str(repository),
            "-c",
            "user.name=Owned launch fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-qm",
            "synthetic public and private fixture",
        ],
        cwd=root,
        env=arguments.environment,
    )
    commit = run_host(
        [str(git), "-C", str(repository), "rev-parse", "HEAD"],
        cwd=root,
        env=arguments.environment,
    ).strip()
    generation = root / "source-of-truth-memory.owned-probe"
    source_root = generation / "source/library"
    mirror_root = generation / "mirror/library"
    source_root.mkdir(parents=True)
    mirror_root.mkdir(parents=True)
    shutil.copytree(repository / "vault/public", source_root / "public")
    shutil.copytree(repository / "vault/public", mirror_root / "public")
    prepared_note = mirror_root / PUBLIC_NOTE
    prepared_raw = prepared_note.read_text(encoding="utf-8")
    prepared_note.write_text(
        prepared_raw.replace(
            "---\n", "---\npermalink: sot-fixtures/public/skills/workflow\n", 1
        ),
        encoding="utf-8",
    )
    (generation / "snapshot.commit").write_text(commit, encoding="ascii")
    state = root / "state"
    for directory in (
        state / "home",
        state / "config",
        state / "cache",
        root / "helper-home",
    ):
        directory.mkdir(parents=True)
    fixture = argparse.Namespace(
        repository=repository,
        commit=commit,
        vault_path="vault",
        generation=generation,
        source_root=source_root,
        mirror_root=mirror_root,
        manifest=generation / "public.manifest.json",
        state=state,
        private_canary=repository / "vault/private/private-canary.md",
        private_body_marker=private_body_marker,
        runtime_python=arguments.runtime_python,
        basic_memory=arguments.basic_memory,
        bubblewrap=arguments.bubblewrap,
        model_cache=arguments.model_cache,
        store_paths_file=arguments.store_paths_file,
        git_executable=git,
        resource_root=arguments.resource_root,
        helper_home=root / "helper-home",
        canary_port=arguments.canary_port,
        public_marker=marker,
        environment=arguments.environment,
    )
    verify_manifest(fixture, "--manifest-out")
    return fixture


def search_entries(result: Any) -> list[dict[str, Any]]:
    envelope = result.model_dump(mode="json", by_alias=True, exclude_none=False)
    candidates: list[Any] = [envelope.get("structuredContent")]
    for block in getattr(result, "content", []):
        if getattr(block, "type", None) == "text":
            try:
                candidates.append(json.loads(block.text))
            except json.JSONDecodeError:
                continue
    for candidate in candidates:
        if isinstance(candidate, dict) and isinstance(candidate.get("results"), list):
            entries = candidate["results"]
            if not all(isinstance(entry, dict) for entry in entries):
                raise AssertionError(
                    f"bm_search returned malformed result entries: {entries!r}"
                )
            return entries
    raise AssertionError(
        "JSON bm_search returned neither structured results nor a JSON result payload: "
        f"{result.model_dump_json(by_alias=True, exclude_none=False)}"
    )


async def check_mcp(fixture: argparse.Namespace) -> None:
    from mcp.client.session import ClientSession
    from mcp.client.stdio import StdioServerParameters, stdio_client

    server = StdioServerParameters(
        command=str(fixture.runtime_python),
        args=[
            str(Path(__file__).resolve()),
            *helper_arguments(fixture, "serve", read_only=True),
        ],
    )
    async with (
        stdio_client(server, errlog=sys.stderr) as (read_stream, write_stream),
        ClientSession(read_stream, write_stream) as session,
    ):
        initialized = await session.initialize()
        if not initialized.protocol_version:
            raise AssertionError(
                "descriptor-bound Basic Memory server did not initialize"
            )
        tools = {tool.name for tool in (await session.list_tools()).tools}
        if not {"bm_search", "bm_read"}.issubset(tools):
            raise AssertionError(f"Basic Memory omitted read tools: {sorted(tools)!r}")

        search = await session.call_tool(
            "bm_search",
            {
                "query": fixture.public_marker,
                "mode": "semantic",
                "project": PROJECT_NAME,
                "page_size": 10,
            },
        )
        search_json = search.model_dump_json(by_alias=True)
        if search.is_error or PUBLIC_NOTE not in search_json:
            raise AssertionError(
                f"descriptor-bound search missed public fixture: {search_json}"
            )

        read = await session.call_tool(
            "bm_read",
            {"identifier": PUBLIC_NOTE, "project": PROJECT_NAME},
        )
        read_text = "\n".join(
            block.text
            for block in read.content
            if getattr(block, "type", None) == "text"
        )
        if read.is_error or fixture.public_marker not in read_text:
            raise AssertionError(
                f"descriptor-bound read missed public canary: {read.model_dump_json(by_alias=True)}"
            )

        public_text_search = await session.call_tool(
            "bm_search",
            {
                "query": fixture.public_marker,
                "mode": "text",
                "project": PROJECT_NAME,
                "page_size": 10,
                "output_format": "json",
            },
        )
        public_text_search_json = public_text_search.model_dump_json(
            by_alias=True, exclude_none=False
        )
        if public_text_search.is_error:
            raise AssertionError(
                f"public text search errored: {public_text_search_json}"
            )
        public_entries = search_entries(public_text_search)
        if not any(
            entry.get("file_path") == PUBLIC_NOTE
            and fixture.public_marker in json.dumps(entry, sort_keys=True)
            for entry in public_entries
        ):
            raise AssertionError(
                "public text search returned no matching public canary entry: "
                f"{json.dumps(public_entries, sort_keys=True)}"
            )

        private_search = await session.call_tool(
            "bm_search",
            {
                "query": fixture.private_body_marker,
                "mode": "text",
                "project": PROJECT_NAME,
                "page_size": 10,
                "output_format": "json",
            },
        )
        private_search_json = private_search.model_dump_json(by_alias=True)
        if private_search.is_error:
            raise AssertionError(
                f"unique private-marker search errored: {private_search_json}"
            )
        private_entries = search_entries(private_search)
        private_entries_json = json.dumps(private_entries, sort_keys=True)
        unexpected_private_entries = [
            entry for entry in private_entries if entry.get("file_path") != PUBLIC_NOTE
        ]
        if (
            unexpected_private_entries
            or PRIVATE_NOTE in private_entries_json
            or fixture.private_body_marker in private_entries_json
        ):
            raise AssertionError(
                "unique private-body marker returned an unexpected result: "
                f"{private_entries_json}"
            )

        private_read = await session.call_tool(
            "bm_read",
            {"identifier": PRIVATE_NOTE, "project": PROJECT_NAME},
        )
        private_read_json = private_read.model_dump_json(by_alias=True)
        if not private_read.is_error or "NOT_FOUND" not in private_read_json:
            raise AssertionError(
                f"unmounted private read was not rejected as missing: {private_read_json}"
            )
        if fixture.private_body_marker in private_read_json:
            raise AssertionError("private companion body appeared in MCP response")


def outer_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-python", type=Path, required=True)
    parser.add_argument("--basic-memory", type=Path, required=True)
    parser.add_argument("--bubblewrap", type=Path, required=True)
    parser.add_argument("--model-cache", type=Path, required=True)
    parser.add_argument("--store-paths-file", type=Path, required=True)
    parser.add_argument("--resource-root", type=Path, required=True)
    return parser


def run_probe(arguments: argparse.Namespace) -> None:
    for label, path in (
        ("runtime Python", arguments.runtime_python),
        ("Basic Memory executable", arguments.basic_memory),
        ("Bubblewrap executable", arguments.bubblewrap),
        ("model cache", arguments.model_cache),
        ("Nix store path manifest", arguments.store_paths_file),
        ("resource root", arguments.resource_root),
    ):
        if not path.is_absolute() or not path.exists():
            raise AssertionError(
                f"explicit {label} path is missing or not absolute: {path}"
            )
    if threading.active_count() != 1:
        raise AssertionError(
            "outer harness must remain single-threaded for fixture setup"
        )
    git_path = shutil.which("git")
    if git_path is None:
        raise AssertionError(
            "Git executable is required for the synthetic public commit"
        )
    git = Path(git_path).resolve(strict=True)

    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(5)
        host, port = listener.getsockname()
        with socket.create_connection((host, port), timeout=2):
            accepted, _ = listener.accept()
            accepted.close()

        with tempfile.TemporaryDirectory(
            prefix="basic-memory-owned-launch-"
        ) as temp_root_string:
            root = Path(temp_root_string)
            environment = {
                "PATH": os.pathsep.join(
                    (str(arguments.runtime_python.parent), str(git.parent))
                ),
                "HOME": str(root),
                "PYTHONDONTWRITEBYTECODE": "1",
                "PYTHONNOUSERSITE": "1",
            }
            harness_arguments = argparse.Namespace(
                runtime_python=arguments.runtime_python,
                basic_memory=arguments.basic_memory,
                bubblewrap=arguments.bubblewrap,
                model_cache=arguments.model_cache,
                store_paths_file=arguments.store_paths_file,
                resource_root=arguments.resource_root,
                canary_port=port,
                environment=environment,
            )
            marker = "public-owned-launch-canary-" + os.urandom(12).hex()
            private_body_marker = "private-body-canary-" + os.urandom(16).hex()
            fixture = prepare_fixture(
                harness_arguments, root, git, marker, private_body_marker
            )

            helper = invoke_helper(
                fixture,
                "run",
                [
                    str(fixture.basic_memory),
                    "project",
                    "add",
                    PROJECT_NAME,
                    "/workspace",
                    "--default",
                    "--no-wait",
                    "--local",
                ],
            )
            invoke_helper(
                fixture,
                "run",
                [str(fixture.basic_memory), "project", "index", PROJECT_NAME],
            )
            write_probe_code = """import errno
try:
    with open('/workspace/.sot-read-only-write-probe', 'wb') as target:
        target.write(b'x')
except OSError as error:
    if error.errno != errno.EROFS:
        raise
    print('read-only mount rejected write with EROFS')
else:
    raise SystemExit('read-only mount accepted a write')
"""
            write_result = invoke_helper(
                fixture,
                "run",
                [str(fixture.runtime_python), "-c", write_probe_code],
                read_only=True,
            )
            if "read-only mount rejected write with EROFS" not in write_result:
                raise AssertionError(
                    f"read-only mount write probe returned unexpected output: {write_result!r}"
                )
            if (fixture.mirror_root / ".sot-read-only-write-probe").exists():
                raise AssertionError(
                    "read-only write probe created a file in the host mirror"
                )
            try:
                invoke_helper(
                    fixture,
                    "run",
                    [
                        str(fixture.runtime_python),
                        "-c",
                        f"import os; os.write(1, b'x' * {OUTPUT_LIMIT + 4096})",
                    ],
                    read_only=True,
                )
            except AssertionError as error:
                if "captured stdout exceeded" not in str(error):
                    raise
            else:
                raise AssertionError("descriptor helper accepted output above its cap")
            try:
                invoke_helper(
                    fixture,
                    "run",
                    [
                        str(fixture.runtime_python),
                        "-c",
                        f"import os; os.write(2, b'x' * {OUTPUT_LIMIT + 4096})",
                    ],
                    read_only=True,
                )
            except AssertionError as error:
                if "captured stderr exceeded" not in str(error):
                    raise
            else:
                raise AssertionError("descriptor helper accepted stderr above its cap")
            try:
                invoke_helper(
                    fixture,
                    "run",
                    [
                        str(fixture.runtime_python),
                        "-c",
                        "import time; time.sleep(30)",
                    ],
                    read_only=True,
                    helper_timeout=1,
                )
            except AssertionError as error:
                if "1-second deadline" not in str(error):
                    raise
            else:
                raise AssertionError("descriptor helper timeout did not stop its child")
            descendant_marker = fixture.state / "descendant-survived-timeout"
            descendant_ready = fixture.state / "descendant-ready"
            descendant_code = (
                "import pathlib,sys,time; "
                "pathlib.Path(sys.argv[1]).write_text('ready'); "
                "time.sleep(1.5); pathlib.Path(sys.argv[2]).write_text('survived')"
            )
            parent_code = (
                "import pathlib,subprocess,sys,time\n"
                f"subprocess.Popen([sys.executable, '-c', {descendant_code!r}, "
                f"{str(descendant_ready)!r}, {str(descendant_marker)!r}])\n"
                f"ready=pathlib.Path({str(descendant_ready)!r})\n"
                "deadline=time.monotonic()+5\n"
                "while not ready.exists() and time.monotonic()<deadline:\n"
                "    time.sleep(.01)\n"
                "raise SystemExit(0 if ready.exists() else 3)"
            )
            try:
                run_capture(
                    [str(fixture.runtime_python), "-c", parent_code],
                    env=fixture.environment,
                    timeout=0.5,
                    ready_marker=descendant_ready,
                    startup_timeout=7,
                )
            except TimeoutError as error:
                if "captured pipes reached EOF" not in str(error):
                    raise
            else:
                raise AssertionError(
                    "inherited descendant pipe did not hit the deadline"
                )
            if not descendant_ready.is_file():
                raise AssertionError("pipe-holding descendant never signaled readiness")
            time.sleep(1.7)
            if descendant_marker.exists():
                raise AssertionError(
                    "process-group cleanup left a pipe-holding child alive"
                )
            verify_manifest(fixture, "--verify-manifest")

            diagnostic_output = invoke_helper(fixture, "diagnostic", read_only=True)
            diagnostic = json.loads(diagnostic_output.splitlines()[-1])
            if diagnostic.get("public_fds") or diagnostic.get("private_fds"):
                raise AssertionError(
                    f"descriptor escaped the completed bwrap setup: {diagnostic!r}"
                )
            reuse_output = invoke_helper(fixture, "reuse", read_only=True)
            if (
                "public mount FD identity mismatch rejected before exec"
                not in reuse_output
            ):
                raise AssertionError(
                    f"descriptor reuse did not fail closed: {reuse_output!r}"
                )
            preexec_control = invoke_helper(fixture, "preexec-failure", read_only=True)
            if (
                "unrelated preexec failure rejected by reuse assertion"
                not in preexec_control
            ):
                raise AssertionError(
                    f"unrelated preexec failure control was unexpected: {preexec_control!r}"
                )
            asyncio.run(asyncio.wait_for(check_mcp(fixture), timeout=180))

            private_body = fixture.private_body_marker.encode("utf-8")
            for path in fixture.state.rglob("*"):
                if path.is_file() and private_body in path.read_bytes():
                    raise AssertionError(
                        f"private body canary was persisted in Basic Memory state: {path}"
                    )

            print(
                "The fixed verifier rechecked the explicit Git commit and manifest before each helper spawn."
            )
            print(
                "The public directory FD was identity-checked in preexec_fn and mounted with --ro-bind-fd."
            )
            print(
                "The final topology canary saw public content, no private paths or mount-source FDs, and distinct net/pid namespaces."
            )
            print(
                "Basic Memory MCP ran through the same helper and returned public search/read while rejecting the unmounted private path."
            )
            if helper:
                print(
                    "The Basic Memory project registration command completed through the FD helper."
                )


def main(argv: list[str] | None = None) -> int:
    arguments = list(sys.argv[1:] if argv is None else argv)
    if "--helper-mode" in arguments:
        helper_args, _ = helper_parser().parse_known_args(arguments)
        validate_helper_inputs(helper_args)
        return run_helper(helper_args)
    run_probe(outer_parser().parse_args(arguments))
    return 0


if __name__ == "__main__":
    sys.exit(main())
