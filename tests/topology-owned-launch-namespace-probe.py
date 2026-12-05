#!/usr/bin/env python3
"""Probe synthetic source/state/closure mounts against the live topology model.

This is test-only evidence. It uses a disposable user/mount namespace and
synthetic directories; it neither launches Basic Memory nor establishes the
topology of a later Bubblewrap namespace.
"""

from __future__ import annotations

import fcntl
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

from owned_launch_topology import (
    SourceTopologyError,
    capture_open_sources,
    validate_source_topology,
)

SKIP = 77
NS_GET_NSTYPE = 0xB703
CLONE_NEWNS = 0x00020000


def run(
    argv: list[str], *, pass_fds: tuple[int, ...] = ()
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        argv,
        capture_output=True,
        text=True,
        timeout=20,
        check=False,
        pass_fds=pass_fds,
    )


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


def bind(
    mount: str,
    source: Path,
    target: Path,
    mounted: list[Path],
    *,
    capability_skip_allowed: bool = False,
) -> None:
    result = run([mount, "--bind", str(source), str(target)])
    if result.returncode:
        if capability_skip_allowed and capability_unavailable(result.stderr):
            raise NotImplementedError(result.stderr.strip())
        raise RuntimeError(f"bind mount failed: {result.stderr.strip()}")
    mounted.append(target)


def unmount_all(umount: str, mounted: list[Path]) -> None:
    failures = []
    for target in reversed(mounted):
        result = run([umount, str(target)])
        if result.returncode:
            failures.append(f"{target}: {result.stderr.strip()}")
    mounted.clear()
    if failures:
        raise RuntimeError(
            "could not unmount synthetic sources: " + "; ".join(failures)
        )


def open_and_validate(sources: dict[str, Path]) -> dict[int, object]:
    descriptors: dict[str, int] = {}
    try:
        for label, path in sources.items():
            descriptors[label] = os.open(
                path, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC
            )
        snapshot = capture_open_sources(descriptors)
        return validate_source_topology(snapshot)
    finally:
        for descriptor in descriptors.values():
            os.close(descriptor)


def assert_rejected(sources: dict[str, Path], expected: str, case: str) -> None:
    try:
        open_and_validate(sources)
    except SourceTopologyError as error:
        if expected not in str(error):
            raise RuntimeError(
                f"{case} failed for the wrong reason: {error}"
            ) from error
        print(f"{case}: rejected as expected ({error})")
        return
    raise RuntimeError(f"{case} unexpectedly passed topology validation")


def require_separate_mount_namespace(outer_namespace_fd: int) -> None:
    outer_namespace = os.fstat(outer_namespace_fd)
    if fcntl.ioctl(outer_namespace_fd, NS_GET_NSTYPE) != CLONE_NEWNS:
        raise RuntimeError("inherited outer namespace FD is not a mount namespace")
    current_namespace = os.stat("/proc/self/ns/mnt")
    if (outer_namespace.st_dev, outer_namespace.st_ino) == (
        current_namespace.st_dev,
        current_namespace.st_ino,
    ):
        raise NotImplementedError(
            "refusing to change mount propagation outside a distinct mount namespace"
        )


def inside(root_text: str, mount: str, umount: str, outer_namespace_fd: int) -> int:
    # Guard before any mount command: a direct or malformed --inside invocation
    # must never alter propagation in the caller's mount namespace.
    require_separate_mount_namespace(outer_namespace_fd)
    root = Path(root_text)
    sources = root / "sources"
    targets = root / "mounts"
    sources.mkdir()
    targets.mkdir()
    source_paths = {
        "public mirror": sources / "public-mirror",
        "state": sources / "state",
        "python runtime": sources / "closure-python",
        "Basic Memory runtime": sources / "closure-basic-memory",
        "Bubblewrap runtime": sources / "closure-bubblewrap",
        "offline model": sources / "closure-model",
        "runtime dependency": sources / "closure-dependency",
    }
    for path in source_paths.values():
        path.mkdir()
        (path / "synthetic-canary").write_text(path.name, encoding="ascii")
    (source_paths["public mirror"] / "child").mkdir()

    private = run([mount, "--make-rprivate", "/"])
    if private.returncode:
        if capability_unavailable(private.stderr):
            print(
                f"SKIP: private mount propagation unavailable: {private.stderr.strip()}"
            )
            return SKIP
        raise RuntimeError(
            f"could not isolate mount propagation: {private.stderr.strip()}"
        )

    mounted: list[Path] = []
    try:
        workspace_target = targets / "workspace"
        state_target = targets / "state"
        store_target = targets / "nix" / "store"
        workspace_target.mkdir()
        state_target.mkdir()
        store_target.mkdir(parents=True)
        target_by_label = {
            "public mirror": workspace_target,
            "state": state_target,
        }
        for index, label in enumerate(
            (
                "python runtime",
                "Basic Memory runtime",
                "Bubblewrap runtime",
                "offline model",
                "runtime dependency",
            )
        ):
            target = store_target / f"synthetic-closure-{index}"
            target.mkdir()
            target_by_label[label] = target

        for index, (label, source_path) in enumerate(source_paths.items()):
            try:
                bind(
                    mount,
                    source_path,
                    target_by_label[label],
                    mounted,
                    capability_skip_allowed=(index == 0),
                )
            except NotImplementedError as error:
                if index != 0:
                    raise
                print(f"SKIP: initial bind capability unavailable: {error}")
                return SKIP

        mapped = open_and_validate(target_by_label)
        if len(mapped) != len(target_by_label):
            raise RuntimeError(
                "not every independently mounted synthetic source received a topology record"
            )
        print(
            "separate public, state, and individually enumerated closure mounts: accepted"
        )
        unmount_all(umount, mounted)

        alias_a = targets / "alias-a"
        alias_b = targets / "alias-b"
        alias_a.mkdir()
        alias_b.mkdir()
        bind(mount, source_paths["public mirror"], alias_a, mounted)
        bind(mount, source_paths["public mirror"], alias_b, mounted)
        assert_rejected(
            {"first alias": alias_a, "second alias": alias_b},
            "same opened directory identity",
            "same-source bind aliases",
        )
        unmount_all(umount, mounted)

        parent_target = targets / "nested-parent"
        nested_target = parent_target / "child"
        parent_target.mkdir()
        bind(mount, source_paths["public mirror"], parent_target, mounted)
        # The parent bind exposes the precreated source subdirectory.
        bind(mount, source_paths["state"], nested_target, mounted)
        assert_rejected(
            {"parent source": parent_target},
            "nested or shadowing",
            "nested bind below public source",
        )
        unmount_all(umount, mounted)

        overlap_a = targets / "overlap-parent"
        overlap_b = targets / "overlap-child"
        overlap_a.mkdir()
        overlap_b.mkdir()
        child_source = source_paths["public mirror"] / "child"
        bind(mount, source_paths["public mirror"], overlap_a, mounted)
        bind(mount, child_source, overlap_b, mounted)
        assert_rejected(
            {"parent source": overlap_a, "nested source": overlap_b},
            "roots overlap",
            "overlapping source roots",
        )
        unmount_all(umount, mounted)
        return 0
    finally:
        if mounted:
            unmount_all(umount, mounted)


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

    with tempfile.TemporaryDirectory(prefix="owned-launch-topology-") as directory:
        namespace_check = run(
            [
                unshare,
                "--user",
                "--map-root-user",
                "--mount",
                "--",
                sys.executable,
                "-c",
                "pass",
            ]
        )
        if namespace_check.returncode:
            if capability_unavailable(namespace_check.stderr):
                print(
                    f"SKIP: private user/mount namespace unavailable: {namespace_check.stderr.strip()}"
                )
                return SKIP
            raise RuntimeError(
                f"private namespace check failed: {namespace_check.stderr.strip()}"
            )

        outer_namespace_fd = os.open("/proc/self/ns/mnt", os.O_RDONLY | os.O_CLOEXEC)
        try:
            # Keep the worker entry inside this fixed harness command. The
            # script's public CLI accepts no arguments, so callers cannot pass
            # an unrelated namespace FD through a --inside option.
            worker = (
                "import runpy, sys; "
                "probe = runpy.run_path(sys.argv[1]); "
                "raise SystemExit(probe['inside']("
                "sys.argv[2], sys.argv[3], sys.argv[4], int(sys.argv[5])))"
            )
            result = run(
                [
                    unshare,
                    "--user",
                    "--map-root-user",
                    "--mount",
                    "--",
                    sys.executable,
                    "-c",
                    worker,
                    str(Path(__file__).resolve()),
                    directory,
                    mount,
                    umount,
                    str(outer_namespace_fd),
                ],
                pass_fds=(outer_namespace_fd,),
            )
        finally:
            os.close(outer_namespace_fd)
        print(result.stdout, end="")
        if result.returncode == SKIP:
            return SKIP
        if result.returncode:
            print(f"FAIL: {result.stderr.strip()}", file=sys.stderr)
            return result.returncode
        print(
            "PASS: dedicated synthetic mounts passed the live topology adapter; alias, nested, and overlap cases failed closed"
        )
        return 0


if __name__ == "__main__":
    try:
        if len(sys.argv) != 1:
            raise RuntimeError("this test probe does not accept command-line arguments")
        status = main()
        sys.exit(status)
    except NotImplementedError as error:
        print(f"SKIP: {error}")
        sys.exit(SKIP)
    except (
        OSError,
        ValueError,
        subprocess.TimeoutExpired,
        RuntimeError,
        SourceTopologyError,
    ) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        sys.exit(1)
