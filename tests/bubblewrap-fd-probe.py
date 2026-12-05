#!/usr/bin/env python3
"""Exercise descriptor-backed mounts on a disposable Linux/Nix fixture."""

import fcntl
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def run(argv, *, pass_fds=()):
    return subprocess.run(argv, pass_fds=pass_fds, capture_output=True, text=True, timeout=20, check=False)


def check_descriptor_replacement_and_inheritance(root):
    original = root / "descriptor-original"
    replacement = root / "descriptor-replacement"
    original.mkdir()
    replacement.mkdir()
    (original / "marker").write_text("original-synthetic\n", encoding="utf-8")
    (replacement / "marker").write_text("replacement-synthetic\n", encoding="utf-8")

    original_fd = os.open(original, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    fd = fcntl.fcntl(original_fd, fcntl.F_DUPFD_CLOEXEC, 100)
    os.close(original_fd)
    try:
        replacement_fd = os.open(replacement, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
        try:
            os.dup2(replacement_fd, fd, inheritable=False)
        finally:
            os.close(replacement_fd)

        child = (
            "import os, sys; fd = int(sys.argv[1]); "
            "marker = os.open('marker', os.O_RDONLY, dir_fd=fd); "
            "value = os.read(marker, 128).decode(); os.close(marker); "
            "sys.exit(0 if value == 'replacement-synthetic\\n' else 1)"
        )
        inherited = run([sys.executable, "-c", child, str(fd)], pass_fds=(fd,))
        if inherited.returncode:
            raise RuntimeError("explicitly inherited descriptor did not expose its replacement object")
        os.set_inheritable(fd, False)

        closed_child = (
            "import errno, os, sys\n"
            "fd = int(sys.argv[1])\n"
            "try:\n"
            "    os.fstat(fd)\n"
            "except OSError as error:\n"
            "    sys.exit(0 if error.errno == errno.EBADF else 1)\n"
            "sys.exit(1)\n"
        )
        closed = run([sys.executable, "-c", closed_child, str(fd)])
        if closed.returncode:
            raise RuntimeError("descriptor without explicit inheritance remained open in the child")
    finally:
        os.close(fd)

    print("PASS: descriptor reuse exposes the replacement; pass_fds inherits it and default exec closes it")


def check_explicit_inheritance_preserves_parent_ownership(root):
    selected = root / "descriptor-selected"
    unrelated = root / "descriptor-unrelated"
    selected.mkdir()
    unrelated.mkdir()
    (selected / "marker").write_text("selected-synthetic\n", encoding="utf-8")
    (unrelated / "marker").write_text("unrelated-synthetic\n", encoding="utf-8")

    selected_fd = os.open(selected, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    unrelated_fd = None
    try:
        unrelated_fd = os.open(unrelated, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
        selected_identity = os.fstat(selected_fd)
        unrelated_identity = os.fstat(unrelated_fd)
        child = (
            "import errno, os, sys\n"
            "selected_fd, unrelated_fd = map(int, sys.argv[1:])\n"
            "marker_fd = os.open('marker', os.O_RDONLY, dir_fd=selected_fd)\n"
            "try:\n"
            "    value = os.read(marker_fd, 128).decode()\n"
            "finally:\n"
            "    os.close(marker_fd)\n"
            "if value != 'selected-synthetic\\n':\n"
            "    sys.exit(1)\n"
            "try:\n"
            "    os.fstat(unrelated_fd)\n"
            "except OSError as error:\n"
            "    sys.exit(0 if error.errno == errno.EBADF else 2)\n"
            "sys.exit(3)\n"
        )
        inherited = run(
            [sys.executable, "-c", child, str(selected_fd), str(unrelated_fd)],
            pass_fds=(selected_fd,),
        )
        if inherited.returncode:
            raise RuntimeError("child did not inherit only the explicitly selected descriptor")
        if os.fstat(selected_fd) != selected_identity or os.fstat(unrelated_fd) != unrelated_identity:
            raise RuntimeError("parent descriptor ownership changed after a successful child launch")
        if os.get_inheritable(selected_fd) or os.get_inheritable(unrelated_fd):
            raise RuntimeError("pass_fds changed parent descriptor inheritance flags")

        try:
            subprocess.run(
                [str(root / "missing-executable")],
                pass_fds=(selected_fd,),
                capture_output=True,
                text=True,
                timeout=20,
                check=False,
            )
        except FileNotFoundError:
            pass
        else:
            raise RuntimeError("missing executable unexpectedly launched")
        if (
            os.fstat(selected_fd) != selected_identity
            or os.fstat(unrelated_fd) != unrelated_identity
            or os.get_inheritable(selected_fd)
            or os.get_inheritable(unrelated_fd)
        ):
            raise RuntimeError("parent descriptor ownership or close-on-exec state changed after launch failure")
    finally:
        if unrelated_fd is not None:
            os.close(unrelated_fd)
        os.close(selected_fd)

    print("PASS: only the selected FD reaches the child; the parent retains both CLOEXEC FDs across success and failure")


def main():
    with tempfile.TemporaryDirectory(prefix="sot-fd-synthetic-") as directory:
        root = Path(directory)
        check_descriptor_replacement_and_inheritance(root)
        check_explicit_inheritance_preserves_parent_ownership(root)

    bwrap = shutil.which("bwrap")
    shell = shutil.which("bash")
    if not sys.platform.startswith("linux") or not bwrap or not shell:
        print("SKIP: Linux, Bubblewrap and Bash are required")
        return 77
    shell = os.path.realpath(shell)
    if not shell.startswith("/nix/store/") or not Path("/nix/store").is_dir():
        print("SKIP: this probe requires a Bash runtime under /nix/store")
        return 77
    if "--ro-bind-fd" not in run([bwrap, "--help"]).stdout:
        print("SKIP: Bubblewrap lacks --ro-bind-fd")
        return 77

    base = [bwrap, "--unshare-all", "--die-with-parent", "--ro-bind", "/nix/store", "/nix/store",
            "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp"]
    preflight = run(base + ["--", shell, "-c", ":"])
    if preflight.returncode:
        print("SKIP: Bubblewrap namespace preflight failed: " + preflight.stderr.strip())
        return 77

    with tempfile.TemporaryDirectory(prefix="sot-bwrap-fd-") as directory:
        root = Path(directory)
        source = root / "source"
        source.mkdir()
        (source / "marker").write_text("original-synthetic\n", encoding="utf-8")
        opened = os.open(source, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
        try:
            fd = fcntl.fcntl(opened, fcntl.F_DUPFD_CLOEXEC, 100)
        finally:
            os.close(opened)
        try:
            source.rename(root / "renamed")
            source.mkdir()
            (source / "marker").write_text("replacement-synthetic\n", encoding="utf-8")
            check = (f'IFS= read -r marker < /data/marker; [ "$marker" = original-synthetic ] || exit 1; '
                     f'[ ! -e /proc/self/fd/{fd} ] || exit 2')
            result = run(base + ["--ro-bind-fd", str(fd), "/data", "--", shell, "-c", check], pass_fds=(fd,))
            if result.returncode:
                raise RuntimeError(f"pinned mount or descriptor closure failed: {result.stderr.strip()}")
            missing = run(base + ["--ro-bind-fd", str(fd), "/data", "--", shell, "-c", ":"])
            if missing.returncode == 0 or f"/proc/self/fd/{fd}" not in missing.stderr:
                raise RuntimeError("uninherited descriptor was not rejected as a missing source")
        finally:
            os.close(fd)
        print("PASS: renamed source remains pinned; descriptor closed in child; uninherited descriptor rejected")

        unshare = shutil.which("unshare")
        mount = shutil.which("mount")
        if not unshare or not mount:
            print("SKIP: private bind-alias probe requires unshare and mount")
            return 0
        alias = root / "alias"
        alias.mkdir()
        script = ('"$1" --bind "$2" "$3" || exit 90; '
                  'IFS= read -r marker < "$3/marker" && [ "$marker" = original-synthetic ] || exit 91')
        result = run([unshare, "--user", "--map-root-user", "--mount", "--propagation", "private", shell,
                      "-c", script, "probe", mount, str(root / "renamed"), str(alias)])
        if result.returncode == 91:
            raise RuntimeError("private bind alias did not expose the expected synthetic marker")
        if result.returncode:
            print("SKIP: private bind-alias probe unavailable: " + result.stderr.strip())
        else:
            print("PASS: synthetic bind alias created in private namespace")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, subprocess.TimeoutExpired, RuntimeError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        sys.exit(1)
