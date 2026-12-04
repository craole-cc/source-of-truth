#!/usr/bin/env python3
"""Exercise the synthetic mount model against a disposable private namespace."""

from __future__ import annotations

import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True

import test_topology_model as topology


SKIP = 77


def run(argv: list[str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(argv, capture_output=True, text=True, timeout=20, check=False)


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


def descriptor_for(fd: int) -> topology.Descriptor:
    mount_ids = []
    for line in Path(f"/proc/self/fdinfo/{fd}").read_text(encoding="utf-8").splitlines():
        key, separator, value = line.partition(":")
        if separator and key == "mnt_id":
            mount_ids.append(int(value.strip()))
    if len(mount_ids) != 1:
        raise RuntimeError(f"fdinfo for descriptor {fd} has {len(mount_ids)} mnt_id fields")
    status = os.fstat(fd)
    device = f"{os.major(status.st_dev)}:{os.minor(status.st_dev)}"
    return topology.Descriptor(fd, mount_ids[0], device)


def canary_for(fd: int) -> str:
    canary_fd = os.open("canary", os.O_RDONLY | os.O_CLOEXEC, dir_fd=fd)
    try:
        with os.fdopen(canary_fd, "r", encoding="utf-8", closefd=False) as canary:
            return canary.read()
    finally:
        os.close(canary_fd)


def table_snapshot(descriptors: tuple[topology.Descriptor, ...]) -> tuple[str, tuple[topology.Mount, ...]]:
    mountinfo = Path("/proc/self/mountinfo").read_text(encoding="utf-8")
    mounts = topology._parse_mountinfo(mountinfo)
    by_id = {mount.mount_id: mount for mount in mounts}
    for descriptor in descriptors:
        if descriptor.mount_id not in by_id:
            raise RuntimeError(f"descriptor {descriptor.number} mount ID is absent from the same-namespace table")
        selected = by_id[descriptor.mount_id]
        if selected.device != descriptor.device:
            raise RuntimeError(f"descriptor {descriptor.number} device changed during mountinfo capture")
        if selected.filesystem not in topology._SUPPORTED_FILESYSTEMS:
            raise NotImplementedError(f"selected filesystem {selected.filesystem!r} is unsupported")
    return mountinfo, mounts


def bind(mount_bin: str, source: Path, target: Path) -> None:
    result = run([mount_bin, "--bind", str(source), str(target)])
    if result.returncode:
        if capability_unavailable(result.stderr):
            raise NotImplementedError(f"bind mounts unavailable: {result.stderr.strip()}")
        raise RuntimeError(f"bind mount failed: {result.stderr.strip()}")


def expect_model_rejection(
    descriptors: tuple[topology.Descriptor, ...],
    mountinfo: str,
    expected: str,
    case_name: str,
) -> None:
    try:
        topology.map_descriptors(descriptors, mountinfo)
    except topology.TopologyError as error:
        if expected not in str(error):
            raise RuntimeError(f"{case_name} rejected for the wrong reason: {error}") from error
        print(f"{case_name}: rejected as expected ({error})")
        return
    raise RuntimeError(f"{case_name} unexpectedly passed the synthetic topology model")


def inside(root_text: str, mount_bin: str) -> int:
    root = Path(root_text)
    source_a = root / "source-a"
    source_b = root / "source-b"
    mount_a = root / "mount-a"
    mount_b = root / "mount-b"
    alias_a = root / "alias-a"
    alias_b = root / "alias-b"
    private = run([mount_bin, "--make-rprivate", "/"])
    if private.returncode:
        if capability_unavailable(private.stderr):
            print(f"SKIP: could not make mount propagation private: {private.stderr.strip()}")
            return SKIP
        raise RuntimeError(f"failed to make mount propagation private: {private.stderr.strip()}")

    bind(mount_bin, source_a, mount_a)
    bind(mount_bin, source_b, mount_b)
    fd_a = os.open(mount_a, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    fd_b = os.open(mount_b, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    try:
        if canary_for(fd_a) != "sibling-a":
            raise RuntimeError("first bind mount did not expose its source canary")
        if canary_for(fd_b) != "sibling-b":
            raise RuntimeError("second bind mount did not expose its source canary")
        descriptor_a = descriptor_for(fd_a)
        descriptor_b = descriptor_for(fd_b)
        if descriptor_a.mount_id == descriptor_b.mount_id:
            raise RuntimeError("sibling bind mounts did not receive distinct mount IDs")
        mountinfo, mounts = table_snapshot((descriptor_a, descriptor_b))
        by_id = {mount.mount_id: mount for mount in mounts}
        if by_id[descriptor_a.mount_id].root == by_id[descriptor_b.mount_id].root:
            raise RuntimeError("sibling bind mounts unexpectedly share one mount root")
        mapped = topology.map_descriptors((descriptor_a, descriptor_b), mountinfo)
        if set(mapped) != {fd_a, fd_b}:
            raise RuntimeError("model did not return both sibling descriptors")
        print(
            "siblings: accepted "
            f"fd={fd_a}/mnt_id={descriptor_a.mount_id}/dev={descriptor_a.device} and "
            f"fd={fd_b}/mnt_id={descriptor_b.mount_id}/dev={descriptor_b.device}"
        )
    finally:
        os.close(fd_b)
        os.close(fd_a)

    bind(mount_bin, source_a, alias_a)
    bind(mount_bin, source_a, alias_b)
    alias_fd_a = os.open(alias_a, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    alias_fd_b = os.open(alias_b, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    try:
        alias_a_descriptor = descriptor_for(alias_fd_a)
        alias_b_descriptor = descriptor_for(alias_fd_b)
        if canary_for(alias_fd_a) != "sibling-a" or canary_for(alias_fd_b) != "sibling-a":
            raise RuntimeError("alias bind mounts did not expose their shared source canary")
        if alias_a_descriptor.mount_id == alias_b_descriptor.mount_id:
            raise RuntimeError("bind aliases did not receive distinct mount IDs")
        mountinfo, _ = table_snapshot((alias_a_descriptor, alias_b_descriptor))
        expect_model_rejection(
            (alias_a_descriptor, alias_b_descriptor),
            mountinfo,
            "roots overlap",
            "same-source aliases",
        )
    finally:
        os.close(alias_fd_b)
        os.close(alias_fd_a)

    parent_fd = os.open(mount_a, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    try:
        parent_descriptor = descriptor_for(parent_fd)
        bind(mount_bin, source_b, mount_a / "nested")
        nested_fd = os.open(mount_a / "nested", os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
        try:
            nested_descriptor = descriptor_for(nested_fd)
            if canary_for(nested_fd) != "sibling-b":
                raise RuntimeError("nested bind mount did not expose its source canary")
            if parent_descriptor.mount_id == nested_descriptor.mount_id:
                raise RuntimeError("nested bind mount did not receive a distinct mount ID")
            mountinfo, _ = table_snapshot((parent_descriptor, nested_descriptor))
            expect_model_rejection(
                (parent_descriptor,),
                mountinfo,
                "nested or shadowing mountpoints",
                "nested mount",
            )
        finally:
            os.close(nested_fd)
    finally:
        os.close(parent_fd)

    return 0


def main() -> int:
    if not sys.platform.startswith("linux"):
        print("SKIP: Linux is required")
        return SKIP
    unshare = shutil.which("unshare")
    mount = shutil.which("mount")
    if not unshare or not mount:
        print("SKIP: util-linux unshare and mount are required")
        return SKIP

    with tempfile.TemporaryDirectory(prefix="sot-topology-model-") as temporary:
        root = Path(temporary)
        source_a = root / "source-a"
        source_b = root / "source-b"
        source_a.mkdir()
        source_b.mkdir()
        (source_a / "nested").mkdir()
        for name, directory in (("sibling-a", source_a), ("sibling-b", source_b)):
            (directory / "canary").write_text(name, encoding="utf-8")
        for target in ("mount-a", "mount-b", "alias-a", "alias-b"):
            (root / target).mkdir()
        namespace_args = [
            unshare,
            "--user",
            "--map-root-user",
            "--mount",
            "--",
            sys.executable,
            str(Path(__file__).resolve()),
            "--inside",
            str(root),
            mount,
        ]
        namespace_check = run([unshare, "--user", "--map-root-user", "--mount", "--", sys.executable, "-c", "pass"])
        if namespace_check.returncode:
            if capability_unavailable(namespace_check.stderr):
                print("SKIP: private user/mount namespace unavailable: " + namespace_check.stderr.strip())
                return SKIP
            print("FAIL: private namespace probe failed unexpectedly: " + namespace_check.stderr.strip(), file=sys.stderr)
            return namespace_check.returncode

        result = run(namespace_args)
        if result.returncode == SKIP:
            print(result.stdout, end="")
            return SKIP
        if result.returncode:
            print(result.stdout, end="")
            print("FAIL: " + result.stderr.strip(), file=sys.stderr)
            return result.returncode
        print(result.stdout, end="")
        print("PASS: live private-namespace records matched the synthetic mount topology model")
        return 0


if __name__ == "__main__":
    try:
        if len(sys.argv) == 4 and sys.argv[1] == "--inside":
            status = inside(sys.argv[2], sys.argv[3])
        else:
            status = main()
        sys.exit(status)
    except NotImplementedError as error:
        print(f"SKIP: {error}")
        sys.exit(SKIP)
    except (OSError, subprocess.TimeoutExpired, RuntimeError, topology.TopologyError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        sys.exit(1)
