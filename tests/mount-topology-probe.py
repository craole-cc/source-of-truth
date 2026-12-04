#!/usr/bin/env python3
"""Observe synthetic directory descriptor mount IDs in a disposable namespace."""

from __future__ import annotations

import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


SKIP = 77


def run(argv: list[str], *, pass_fds: tuple[int, ...] = ()) -> subprocess.CompletedProcess[str]:
    return subprocess.run(argv, pass_fds=pass_fds, capture_output=True, text=True, timeout=20, check=False)


def mount_id(fd: int) -> int:
    for line in Path(f"/proc/self/fdinfo/{fd}").read_text(encoding="utf-8").splitlines():
        key, separator, value = line.partition(":")
        if separator and key == "mnt_id":
            return int(value.strip())
    raise RuntimeError(f"fdinfo for descriptor {fd} has no mnt_id field")


def mountinfo_row(mount_id_value: int) -> str:
    matches = []
    for line in Path("/proc/self/mountinfo").read_text(encoding="utf-8").splitlines():
        fields = line.split()
        if fields and fields[0] == str(mount_id_value):
            matches.append(line)
    if len(matches) != 1:
        raise RuntimeError(f"mount ID {mount_id_value} has {len(matches)} mountinfo rows")
    return matches[0]


def read_marker(fd: int) -> str:
    marker = os.open("marker", os.O_RDONLY | os.O_CLOEXEC, dir_fd=fd)
    try:
        return os.read(marker, 128).decode("utf-8").strip()
    finally:
        os.close(marker)


def mountinfo_escape(path: str) -> str:
    return path.replace("\\", "\\134").replace(" ", "\\040").replace("\t", "\\011").replace("\n", "\\012")


def capability_unavailable(message: str) -> bool:
    lowered = message.lower()
    return any(
        phrase in lowered
        for phrase in (
            "operation not permitted",
            "permission denied",
            "not supported",
            "user namespaces are not enabled",
            "must be superuser",
        )
    )


def inside(source_text: str, replacement_text: str, alias_text: str, mount_bin: str, umount_bin: str) -> int:
    source = Path(source_text)
    replacement = Path(replacement_text)
    alias = Path(alias_text)
    private = run([mount_bin, "--make-rprivate", "/"])
    if private.returncode:
        if capability_unavailable(private.stderr):
            print(f"SKIP: could not make mount propagation private: {private.stderr.strip()}")
            return SKIP
        raise RuntimeError(f"failed to make mount propagation private: {private.stderr.strip()}")

    source_fd = os.open(source, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    try:
        original_mount_id = mount_id(source_fd)
        original_row = mountinfo_row(original_mount_id)
        print(f"BEFORE source_fd={source_fd} mnt_id={original_mount_id}")
        print(f"BEFORE mountinfo={original_row}")

        bind = run([mount_bin, "--bind", str(source), str(alias)])
        if bind.returncode:
            if capability_unavailable(bind.stderr):
                print(f"SKIP: bind mounts unavailable in this user/mount namespace: {bind.stderr.strip()}")
                return SKIP
            raise RuntimeError(f"bind mount failed unexpectedly: {bind.stderr.strip()}")

        alias_fd = os.open(alias, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
        try:
            alias_mount_id = mount_id(alias_fd)
            alias_row = mountinfo_row(alias_mount_id)
            print(f"AFTER_BIND alias_fd={alias_fd} mnt_id={alias_mount_id}")
            print(f"AFTER_BIND mountinfo={alias_row}")
            if alias_mount_id == original_mount_id:
                raise RuntimeError("bind-mounted alias did not receive a distinct mount ID")
            if mountinfo_escape(str(alias)) not in alias_row.split(" - ", 1)[0].split():
                raise RuntimeError("alias mountinfo row does not include the alias mountpoint")

            renamed = source.with_name(source.name + "-renamed")
            source.rename(renamed)
            replacement.rename(source)
            replaced_fd = os.open(source, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
            try:
                replaced_mount_id = mount_id(replaced_fd)
                replaced_row = mountinfo_row(replaced_mount_id)
                print(f"AFTER_REPLACEMENT source_fd={source_fd} mnt_id={mount_id(source_fd)} marker={read_marker(source_fd)}")
                print(f"AFTER_REPLACEMENT path_fd={replaced_fd} mnt_id={replaced_mount_id} marker={read_marker(replaced_fd)}")
                print(f"AFTER_REPLACEMENT mountinfo={replaced_row}")
                print(f"AFTER_REPLACEMENT alias_fd={alias_fd} mnt_id={mount_id(alias_fd)} marker={read_marker(alias_fd)}")
                print(f"AFTER_REPLACEMENT alias_mountinfo={mountinfo_row(mount_id(alias_fd))}")
                if replaced_mount_id != original_mount_id:
                    raise RuntimeError("replacement pathname changed mount ID on the same filesystem")
                if mount_id(source_fd) != original_mount_id or read_marker(source_fd) != "original-synthetic":
                    raise RuntimeError("open descriptor changed after its pathname was replaced")
                if read_marker(replaced_fd) != "replacement-synthetic":
                    raise RuntimeError("replacement pathname did not resolve to the replacement canary")
                if mount_id(alias_fd) != alias_mount_id or read_marker(alias_fd) != "original-synthetic":
                    raise RuntimeError("bind alias changed after source pathname replacement")
            finally:
                os.close(replaced_fd)
        finally:
            os.close(alias_fd)
            unmount = run([umount_bin, str(alias)])
            if unmount.returncode:
                print(f"NOTE: namespace teardown will remove bind mount; explicit umount failed: {unmount.stderr.strip()}")
        print("PASS: fdinfo mnt_id identifies mounts; source replacement keeps the opened directory and bind alias pinned")
        return 0
    finally:
        os.close(source_fd)


def main() -> int:
    if not sys.platform.startswith("linux"):
        print("SKIP: Linux is required")
        return SKIP
    unshare = shutil.which("unshare")
    mount = shutil.which("mount")
    umount = shutil.which("umount")
    if not unshare or not mount or not umount:
        print("SKIP: util-linux unshare, mount and umount are required")
        return SKIP

    with tempfile.TemporaryDirectory(prefix="sot-mount-topology-") as temporary:
        root = Path(temporary)
        source = root / "source"
        replacement = root / "replacement"
        alias = root / "alias"
        source.mkdir()
        replacement.mkdir()
        alias.mkdir()
        (source / "marker").write_text("original-synthetic\n", encoding="utf-8")
        (replacement / "marker").write_text("replacement-synthetic\n", encoding="utf-8")
        argv = [
            unshare,
            "--user",
            "--map-root-user",
            "--mount",
            "--",
            sys.executable,
            str(Path(__file__).resolve()),
            "--inside",
            str(source),
            str(replacement),
            str(alias),
            mount,
            umount,
        ]
        namespace_check = run([unshare, "--user", "--map-root-user", "--mount", "--", sys.executable, "-c", "pass"])
        if namespace_check.returncode:
            print("SKIP: private user/mount namespace unavailable: " + namespace_check.stderr.strip())
            return SKIP
        result = run(argv)

        if result.returncode:
            if result.returncode == SKIP:
                print(result.stdout, end="")
                return result.returncode
            print(result.stdout, end="")
            print("FAIL: " + result.stderr.strip(), file=sys.stderr)
            return result.returncode
        print(result.stdout, end="")
        return 0


if __name__ == "__main__":
    try:
        if len(sys.argv) == 7 and sys.argv[1] == "--inside":
            status = inside(*sys.argv[2:])
        else:
            status = main()
        sys.exit(status)
    except (OSError, subprocess.TimeoutExpired, RuntimeError, ValueError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        sys.exit(1)
