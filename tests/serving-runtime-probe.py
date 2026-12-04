#!/usr/bin/env python3
"""Probe an explicitly enumerated synthetic Bubblewrap serving runtime."""

from __future__ import annotations

import fcntl
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile


SKIP = 77


def run(argv: list[str], *, pass_fds: tuple[int, ...] = (), env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    return subprocess.run(argv, pass_fds=pass_fds, env=env, capture_output=True, text=True, timeout=30, check=False)


def namespace_unavailable(message: str) -> bool:
    lowered = message.lower()
    return any(
        phrase in lowered
        for phrase in (
            "user namespaces are not enabled",
            "no permissions to create a new namespace",
            "failed to create user namespace",
            "creating new namespace failed",
        )
    )


def runtime_closure(executable: Path) -> list[Path]:
    nix_store = shutil.which("nix-store")
    if not nix_store:
        raise FileNotFoundError("nix-store is unavailable")
    result = run([nix_store, "-qR", str(executable)])
    if result.returncode:
        raise RuntimeError(f"could not enumerate interpreter closure: {result.stderr.strip()}")
    paths = sorted({Path(line) for line in result.stdout.splitlines() if line})
    if not paths or any(not path.is_absolute() or not str(path).startswith("/nix/store/") for path in paths):
        raise RuntimeError("interpreter closure contains an empty or non-store path")
    if executable.parent.parent not in paths:
        raise RuntimeError("interpreter's store object is missing from its enumerated closure")
    return paths


def sandbox_args(bwrap: str, closure: list[Path], state: Path, public_fd: int) -> list[str]:
    args = [bwrap, "--unshare-all", "--die-with-parent", "--new-session", "--clearenv"]
    args.extend(("--setenv", "SOT_SYNTHETIC_EXPECTED", "visible"))
    args.extend(("--dir", "/nix", "--dir", "/nix/store"))
    for path in closure:
        args.extend(("--ro-bind", str(path), str(path)))
    args.extend(
        (
            "--ro-bind-fd",
            str(public_fd),
            "/public",
            "--bind",
            str(state),
            "/state",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--tmpfs",
            "/tmp",
            "--chdir",
            "/state",
            "--",
            str(Path(sys.executable).resolve()),
        )
    )
    return args


def preflight(bwrap: str, closure: list[Path]) -> int:
    argv = [bwrap, "--unshare-all", "--die-with-parent", "--clearenv", "--dir", "/nix", "--dir", "/nix/store"]
    for path in closure:
        argv.extend(("--ro-bind", str(path), str(path)))
    argv.extend(("--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--", str(Path(sys.executable).resolve()), "-c", "pass"))
    result = run(argv)
    if result.returncode == 0:
        return 0
    if namespace_unavailable(result.stderr):
        print(f"SKIP: Bubblewrap namespace unavailable: {result.stderr.strip()}")
        return SKIP
    raise RuntimeError(f"Bubblewrap runtime preflight failed ({result.returncode}): {result.stderr.strip()}")


def check_runtime(bwrap: str, closure: list[Path], root: Path) -> int:
    public = root / "public"
    state = root / "state"
    hidden = root / "host-only-canary"
    public.mkdir()
    state.mkdir()
    (public / "public-canary.txt").write_text("synthetic-public-canary\n", encoding="utf-8")
    hidden.write_text("synthetic-outside-canary\n", encoding="utf-8")

    listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    listener.settimeout(2)
    listener.bind(("127.0.0.1", 0))
    listener.listen(1)
    port = listener.getsockname()[1]
    control = socket.create_connection(("127.0.0.1", port), timeout=2)
    accepted, _ = listener.accept()
    control.close()
    accepted.close()

    opened_public_fd = os.open(public, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    try:
        public_fd = fcntl.fcntl(opened_public_fd, fcntl.F_DUPFD_CLOEXEC, 128)
    finally:
        os.close(opened_public_fd)
    try:
        script = "\n".join(
            (
                "import errno, os, pathlib, socket, sys",
                "allowed = {'SOT_SYNTHETIC_EXPECTED', 'PWD', 'PYTHONNOUSERSITE', 'LC_CTYPE'}",
                "assert set(os.environ) <= allowed, list(os.environ)",
                "assert 'SOT_HOST_ENV_CANARY' not in os.environ",
                "assert os.environ['PWD'] == '/state'",
                "assert os.environ['SOT_SYNTHETIC_EXPECTED'] == 'visible'",
                "assert pathlib.Path('/public/public-canary.txt').read_text() == 'synthetic-public-canary\\n'",
                "try:",
                "    pathlib.Path('/public/write-check').write_text('must fail')",
                "except OSError as error:",
                "    assert error.errno == errno.EROFS, error",
                "else:",
                "    raise AssertionError('public input is writable')",
                "assert not pathlib.Path(sys.argv[1]).exists(), 'outside canary is visible'",
                "assert not pathlib.Path('/etc').exists(), 'host root contents are visible'",
                "pathlib.Path('/state/write-check').write_text('writable synthetic state')",
                "pathlib.Path('/tmp/write-check').write_text('writable synthetic tmp')",
                "assert os.stat('/proc/self/ns/net').st_ino != int(sys.argv[2]), 'network namespace was not unshared'",
                "probe = socket.socket(socket.AF_INET, socket.SOCK_STREAM)",
                "probe.settimeout(2)",
                "try:",
                "    probe.connect(('127.0.0.1', int(sys.argv[4])))",
                "except OSError as error:",
                "    if error.errno not in (errno.ENETUNREACH, errno.EHOSTUNREACH, errno.ECONNREFUSED):",
                "        raise",
                "else:",
                "    raise AssertionError('host loopback listener is reachable in the serving namespace')",
                "finally:",
                "    probe.close()",
                "try:",
                "    os.fstat(int(sys.argv[3]))",
                "except OSError as error:",
                "    assert error.errno == errno.EBADF, error",
                "else:",
                "    raise AssertionError('public mount descriptor leaked into serving process')",
            )
        )
        host_net_inode = os.stat("/proc/self/ns/net").st_ino
        argv = sandbox_args(bwrap, closure, state, public_fd) + [
            "-c",
            script,
            str(hidden),
            str(host_net_inode),
            str(public_fd),
            str(port),
        ]
        child_env = dict(os.environ)
        child_env["SOT_HOST_ENV_CANARY"] = "must-not-pass"
        result = run(argv, pass_fds=(public_fd,), env=child_env)
        if result.returncode:
            raise RuntimeError(f"synthetic serving runtime failed ({result.returncode}): {result.stderr.strip()}")
        if not (state / "write-check").is_file():
            raise RuntimeError("serving process could not write its isolated state")
        if not hidden.is_file():
            raise RuntimeError("outside canary fixture disappeared")
        if (public / "write-check").exists() or (public / "public-canary.txt").read_text(encoding="utf-8") != "synthetic-public-canary\n":
            raise RuntimeError("read-only public fixture changed during the serving probe")
    finally:
        os.close(public_fd)
        listener.close()

    print(f"PASS: interpreter closure contains {len(closure)} explicit Nix store paths")
    print("PASS: synthetic public input is read-only and visible; outside canary and host /etc are absent")
    print("PASS: environment is cleared; isolated state and tmp are writable")
    print("PASS: host positive control reached its loopback listener; the serving namespace cannot reach it")
    print("PASS: network namespace differs from the host and the public mount descriptor is closed in the child")
    return 0


def check_missing_runtime_fails(bwrap: str, closure: list[Path], root: Path) -> None:
    interpreter_root = Path(sys.executable).resolve().parent.parent
    reduced = [path for path in closure if path != interpreter_root]
    if len(reduced) == len(closure):
        raise RuntimeError("could not identify the interpreter store object to omit")
    public = root / "missing-public"
    state = root / "missing-state"
    public.mkdir()
    state.mkdir()
    public_fd = os.open(public, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    try:
        argv = sandbox_args(bwrap, reduced, state, public_fd) + ["-c", "pass"]
        result = run(argv, pass_fds=(public_fd,))
    finally:
        os.close(public_fd)
    if result.returncode == 0:
        raise RuntimeError("runtime still launched after its interpreter store object was omitted")
    expected_path = str(Path(sys.executable).resolve())
    if expected_path not in result.stderr or "No such file or directory" not in result.stderr:
        raise RuntimeError(
            "omitted-runtime failure did not identify the missing interpreter executable: "
            f"{result.stderr.strip()}"
        )


def main() -> int:
    if not sys.platform.startswith("linux"):
        print("SKIP: Linux is required")
        return SKIP
    bwrap = shutil.which("bwrap")
    if not bwrap:
        print("SKIP: Bubblewrap is unavailable")
        return SKIP
    executable = Path(sys.executable).resolve()
    if not str(executable).startswith("/nix/store/"):
        print("SKIP: run this probe with the Nix development interpreter")
        return SKIP
    if "--ro-bind-fd" not in run([bwrap, "--help"]).stdout:
        print("SKIP: installed Bubblewrap does not support --ro-bind-fd")
        return SKIP
    try:
        closure = runtime_closure(executable)
        namespace_status = preflight(bwrap, closure)
        if namespace_status:
            return namespace_status
        with tempfile.TemporaryDirectory(prefix="sot-serving-runtime-") as directory:
            root = Path(directory)
            result = check_runtime(bwrap, closure, root)
            if result:
                return result
            check_missing_runtime_fails(bwrap, closure, root)
            print("PASS: omitting the interpreter store object prevents the serving command from starting")
            return 0
    except (FileNotFoundError, OSError, subprocess.TimeoutExpired, RuntimeError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
