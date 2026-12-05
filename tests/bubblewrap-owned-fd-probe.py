"""Exercise a single-threaded Python-to-Bubblewrap descriptor handoff.

This is a synthetic test helper, not a production launcher. Its use of
``preexec_fn`` is limited to this single-threaded process because Python warns
that it can deadlock when used by a multithreaded application.
"""

from __future__ import annotations

import argparse
import errno
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
from collections.abc import Callable
from pathlib import Path


def identity(file_descriptor: int) -> tuple[int, int, int]:
    metadata = os.fstat(file_descriptor)
    return metadata.st_dev, metadata.st_ino, stat.S_IFMT(metadata.st_mode)


def assert_parent_descriptors(
    selected_fd: int,
    selected_identity: tuple[int, int, int],
    unrelated_fd: int,
    unrelated_identity: tuple[int, int, int],
) -> None:
    assert identity(selected_fd) == selected_identity, (
        "selected parent descriptor was replaced or closed"
    )
    assert identity(unrelated_fd) == unrelated_identity, (
        "unrelated parent descriptor was replaced or closed"
    )
    assert not os.get_inheritable(selected_fd), (
        "selected parent descriptor lost CLOEXEC"
    )
    assert not os.get_inheritable(unrelated_fd), (
        "unrelated parent descriptor lost CLOEXEC"
    )


def assert_closed(file_descriptor: int) -> None:
    try:
        os.fstat(file_descriptor)
    except OSError as error:
        assert error.errno == errno.EBADF, (
            f"descriptor cleanup failed unexpectedly: {error!r}"
        )
    else:
        raise AssertionError("descriptor owner did not close its descriptor")


def make_preexec_check(
    selected_fd: int,
    selected_identity: tuple[int, int, int],
    unrelated_fd: int,
    unrelated_identity: tuple[int, int, int],
    *,
    replacement_path: Path | None = None,
) -> Callable[[], None]:
    def check_in_child() -> None:
        # The parent-side active_count guard is the authoritative single-thread check.
        # This post-fork guard only catches unexpected state visible in the child.
        if threading.active_count() != 1:
            raise RuntimeError("preexec_fn requires a single-threaded launcher process")

        if replacement_path is not None:
            replacement_fd = os.open(replacement_path, os.O_RDONLY | os.O_DIRECTORY)
            try:
                os.dup2(replacement_fd, selected_fd, inheritable=True)
            finally:
                os.close(replacement_fd)

        # CPython invokes preexec_fn before it closes unlisted descriptors.
        # The final exec must not see this descriptor; the child checks that.
        if identity(unrelated_fd) != unrelated_identity:
            raise RuntimeError("unlisted descriptor changed before the close_fds step")

        if identity(selected_fd) != selected_identity:
            raise RuntimeError("selected descriptor identity changed before exec")
        if not os.get_inheritable(selected_fd):
            raise RuntimeError(
                "pass_fds did not make the selected descriptor inheritable before preexec_fn"
            )

    return check_in_child


def child_code() -> str:
    return """\
import json, os, sys
expected_selected = (int(sys.argv[1]), int(sys.argv[2]))
expected_private = (int(sys.argv[3]), int(sys.argv[4]))
content = open('/input/public-canary.txt', encoding='utf-8').read()
if content != 'synthetic public directory canary\\n':
    raise SystemExit('mounted public directory content changed')
selected_leaks = []
private_leaks = []
for name in os.listdir('/proc/self/fd'):
    try:
        metadata = os.stat('/proc/self/fd/' + name)
    except OSError:
        continue
    identity = (metadata.st_dev, metadata.st_ino)
    if identity == expected_selected:
        selected_leaks.append(int(name))
    if identity == expected_private:
        private_leaks.append(int(name))
if selected_leaks:
    raise SystemExit('selected mount-source descriptor reached the final child')
if private_leaks:
    raise SystemExit('unlisted private descriptor reached the final child')
print(json.dumps({'content': content.strip(), 'selected_fd_leaks': selected_leaks, 'private_fd_leaks': private_leaks}))
"""


def descriptor_child_code() -> str:
    return """\
import json, os, stat, sys
selected_fd, unrelated_fd = map(int, sys.argv[1:3])
selected_identity = tuple(map(int, sys.argv[3:6]))
unrelated_identity = tuple(map(int, sys.argv[6:9]))
actual = os.fstat(selected_fd)
actual_identity = (actual.st_dev, actual.st_ino, stat.S_IFMT(actual.st_mode))
if actual_identity != selected_identity:
    raise SystemExit('selected descriptor identity changed after exec')
if not os.get_inheritable(selected_fd):
    raise SystemExit('selected descriptor did not survive exec as inheritable')
leaks = []
for name in os.listdir('/proc/self/fd'):
    try:
        actual = os.stat('/proc/self/fd/' + name)
    except OSError:
        continue
    actual_identity = (actual.st_dev, actual.st_ino, stat.S_IFMT(actual.st_mode))
    if actual_identity == unrelated_identity:
        leaks.append(int(name))
if leaks:
    raise SystemExit('unlisted private descriptor survived close_fds and exec')
print(json.dumps({'selected_fd': selected_fd, 'unlisted_fd_closed': True}))
"""


def bubblewrap_command(
    bubblewrap: str,
    selected_fd: int,
    python: str,
    selected_identity: tuple[int, int, int],
    private_identity: tuple[int, int, int],
) -> list[str]:
    return [
        bubblewrap,
        "--die-with-parent",
        "--unshare-net",
        "--ro-bind",
        "/nix/store",
        "/nix/store",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--dir",
        "/tmp",
        "--ro-bind-fd",
        str(selected_fd),
        "/input",
        "--chdir",
        "/input",
        "--clearenv",
        "--setenv",
        "HOME",
        "/tmp",
        "--setenv",
        "PYTHONDONTWRITEBYTECODE",
        "1",
        "--",
        python,
        "-c",
        child_code(),
        str(selected_identity[0]),
        str(selected_identity[1]),
        str(private_identity[0]),
        str(private_identity[1]),
    ]


def run_launch(
    command: list[str],
    selected_fd: int,
    unrelated_fd: int,
    selected_identity: tuple[int, int, int],
    unrelated_identity: tuple[int, int, int],
    *,
    replacement_path: Path | None = None,
) -> subprocess.CompletedProcess[str]:
    if threading.active_count() != 1:
        raise AssertionError("preexec_fn launcher must remain single-threaded")
    return subprocess.run(
        command,
        check=False,
        capture_output=True,
        text=True,
        timeout=30,
        close_fds=True,
        pass_fds=(selected_fd,),
        preexec_fn=make_preexec_check(
            selected_fd,
            selected_identity,
            unrelated_fd,
            unrelated_identity,
            replacement_path=replacement_path,
        ),
    )


def run_probe(bubblewrap: str) -> None:
    resolved_bubblewrap = shutil.which(bubblewrap) or bubblewrap
    if not Path(resolved_bubblewrap).is_file():
        raise AssertionError(f"Bubblewrap executable does not exist: {bubblewrap}")
    if not Path("/nix/store").is_dir():
        raise AssertionError("this Linux probe expects the repository's Nix runtime")
    if threading.active_count() != 1:
        raise AssertionError("the launcher prototype must remain single-threaded")

    with tempfile.TemporaryDirectory(prefix="bubblewrap-owned-fd-") as temp_root:
        root = Path(temp_root)
        selected_directory = root / "public"
        selected_directory.mkdir()
        (selected_directory / "public-canary.txt").write_text(
            "synthetic public directory canary\n",
            encoding="utf-8",
        )
        replacement_directory = root / "replacement"
        replacement_directory.mkdir()
        private_file = root / "private-canary.txt"
        private_file.write_text(
            "synthetic private descriptor canary\n", encoding="utf-8"
        )

        selected_fd = os.open(
            selected_directory, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC
        )
        unrelated_fd = -1
        try:
            unrelated_fd = os.open(private_file, os.O_RDONLY | os.O_CLOEXEC)
            selected_identity = identity(selected_fd)
            unrelated_identity = identity(unrelated_fd)
            assert not os.get_inheritable(selected_fd)
            assert not os.get_inheritable(unrelated_fd)

            command = bubblewrap_command(
                resolved_bubblewrap,
                selected_fd,
                sys.executable,
                selected_identity,
                unrelated_identity,
            )
            descriptor_command = [
                sys.executable,
                "-c",
                descriptor_child_code(),
                str(selected_fd),
                str(unrelated_fd),
                *(str(value) for value in selected_identity),
                *(str(value) for value in unrelated_identity),
            ]
            descriptor_result = run_launch(
                descriptor_command,
                selected_fd,
                unrelated_fd,
                selected_identity,
                unrelated_identity,
            )
            if descriptor_result.returncode != 0:
                raise AssertionError(
                    f"descriptor exec canary failed:\nstdout:\n{descriptor_result.stdout}\n"
                    f"stderr:\n{descriptor_result.stderr}"
                )
            assert json.loads(descriptor_result.stdout) == {
                "selected_fd": selected_fd,
                "unlisted_fd_closed": True,
            }
            assert_parent_descriptors(
                selected_fd, selected_identity, unrelated_fd, unrelated_identity
            )

            result = run_launch(
                command,
                selected_fd,
                unrelated_fd,
                selected_identity,
                unrelated_identity,
            )
            if result.returncode != 0:
                raise AssertionError(
                    f"Bubblewrap child failed:\nstdout:\n{result.stdout}\nstderr:\n{result.stderr}"
                )
            output = json.loads(result.stdout)
            assert output == {
                "content": "synthetic public directory canary",
                "selected_fd_leaks": [],
                "private_fd_leaks": [],
            }, f"unexpected child result: {output!r}"
            assert_parent_descriptors(
                selected_fd, selected_identity, unrelated_fd, unrelated_identity
            )

            try:
                run_launch(
                    command,
                    selected_fd,
                    unrelated_fd,
                    selected_identity,
                    unrelated_identity,
                    replacement_path=replacement_directory,
                )
            except subprocess.SubprocessError as error:
                if "preexec_fn" not in str(error):
                    raise AssertionError(
                        f"descriptor reuse failed unexpectedly: {error!r}"
                    ) from error
            else:
                raise AssertionError(
                    "child-side revalidation accepted a reused selected descriptor"
                )
            assert_parent_descriptors(
                selected_fd, selected_identity, unrelated_fd, unrelated_identity
            )

            missing_executable = str(root / "does-not-exist")
            try:
                run_launch(
                    [missing_executable, *command[1:]],
                    selected_fd,
                    unrelated_fd,
                    selected_identity,
                    unrelated_identity,
                )
            except FileNotFoundError:
                pass
            else:
                raise AssertionError(
                    "launch with a missing executable unexpectedly succeeded"
                )
            assert_parent_descriptors(
                selected_fd, selected_identity, unrelated_fd, unrelated_identity
            )
        finally:
            try:
                if unrelated_fd >= 0:
                    os.close(unrelated_fd)
                    assert_closed(unrelated_fd)
            finally:
                os.close(selected_fd)
                assert_closed(selected_fd)

    print(
        "Bubblewrap descriptor handoff: selected directory identity verified in preexec_fn"
    )
    print(
        "Python preexec ordering: selected fd inheritable; unlisted fd closed before exec"
    )
    print("Direct exec canary: selected fd retained; unlisted private fd closed")
    print("Synthetic fd reuse: rejected before exec")
    print(
        "Launch failure: parent descriptors retained identity and CLOEXEC, then closed by owner"
    )
    print(
        "Final child: mounted public canary readable; private descriptor canary absent"
    )
    print("Final child: selected mount-source descriptor absent")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bubblewrap", default="bwrap")
    arguments = parser.parse_args()
    run_probe(arguments.bubblewrap)
    return 0


if __name__ == "__main__":
    sys.exit(main())
