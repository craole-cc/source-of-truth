"""Conservative test-only validation for opened directory and file sources.

This adapter supplements ``test_topology_model`` with live FD metadata. It is
not a production boundary: it depends on Linux procfs and treats descriptor
paths as point-in-time diagnostic metadata, not durable identity or proof
against concurrent rename, remount, or same-user mutation.
"""

from __future__ import annotations

import os
import stat
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

import test_topology_model as topology


class SourceTopologyError(ValueError):
    """An opened source cannot be placed in the supported mount model."""


@dataclass(frozen=True)
class OpenSource:
    label: str
    descriptor: topology.Descriptor
    identity: tuple[int, int, int]
    path: str
    mountpoint: str
    relative_path: tuple[str, ...]
    kind: str = "directory"


@dataclass(frozen=True)
class SourceSnapshot:
    mount_namespace_inode: int
    mountinfo: str
    sources: tuple[OpenSource, ...]


def _identity(fd: int, expected_kind: str = "directory") -> tuple[int, int, int]:
    metadata = os.fstat(fd)
    accepted = {
        "directory": stat.S_ISDIR,
        "file": stat.S_ISREG,
    }.get(expected_kind)
    if accepted is None or not accepted(metadata.st_mode):
        detail = (
            "is not a directory"
            if expected_kind == "directory"
            else f"is not a regular file (expected {expected_kind})"
        )
        raise SourceTopologyError(f"source descriptor {fd} {detail}")
    return metadata.st_dev, metadata.st_ino, stat.S_IFMT(metadata.st_mode)


def _mount_id(fd: int) -> int:
    fields = [
        line.partition(":")[2].strip()
        for line in Path(f"/proc/self/fdinfo/{fd}")
        .read_text(encoding="ascii")
        .splitlines()
        if line.partition(":")[0] == "mnt_id"
    ]
    if len(fields) != 1 or not fields[0].isdecimal() or int(fields[0]) <= 0:
        raise SourceTopologyError(
            f"fdinfo for source descriptor {fd} has missing or ambiguous mount ID"
        )
    return int(fields[0])


def _namespace_inode() -> int:
    return os.stat("/proc/self/ns/mnt").st_ino


def _components(path: str) -> tuple[str, ...]:
    try:
        return topology._absolute_components(path)
    except topology.TopologyError as error:
        raise SourceTopologyError(f"unsupported descriptor path: {error}") from error


def _relative_to_mount(path: str, mountpoint: str) -> tuple[str, ...]:
    path_parts = _components(path)
    mount_parts = _components(mountpoint)
    if (
        len(path_parts) < len(mount_parts)
        or path_parts[: len(mount_parts)] != mount_parts
    ):
        raise SourceTopologyError(
            f"descriptor path {path!r} is outside its mountpoint {mountpoint!r}"
        )
    return path_parts[len(mount_parts) :]


def capture_open_sources(
    sources: Mapping[str, int], *, kinds: Mapping[str, str] | None = None
) -> SourceSnapshot:
    """Capture source FD identities, mount IDs, paths, and one mount table.

    Sources default to directories. Regular files must be explicitly identified
    by ``kinds`` so an accidental FIFO, device, or socket fails closed.
    """
    if not sources:
        raise SourceTopologyError("source descriptor set is empty")
    if any(not label for label in sources):
        raise SourceTopologyError("source descriptor labels must be non-empty")
    if len(set(sources.values())) != len(sources):
        raise SourceTopologyError("source descriptor numbers must be unique")
    source_kinds = dict.fromkeys(sources, "directory")
    if kinds is not None:
        if set(kinds) != set(sources):
            raise SourceTopologyError(
                "source kind labels must match source descriptors"
            )
        source_kinds.update(kinds)
    if any(kind not in {"directory", "file"} for kind in source_kinds.values()):
        raise SourceTopologyError("source kind must be 'directory' or 'file'")

    namespace_before = _namespace_inode()
    before: dict[str, tuple[tuple[int, int, int], int, str]] = {}
    for label, fd in sources.items():
        try:
            before[label] = (
                _identity(fd, source_kinds[label]),
                _mount_id(fd),
                os.readlink(f"/proc/self/fd/{fd}"),
            )
        except OSError as error:
            raise SourceTopologyError(
                f"could not inspect {label} source descriptor {fd}: {error}"
            ) from error
        if before[label][2].endswith(" (deleted)"):
            raise SourceTopologyError(f"{label} descriptor resolves to a deleted path")

    mountinfo = Path("/proc/self/mountinfo").read_text(encoding="utf-8")
    try:
        mounts = topology._parse_mountinfo(mountinfo)
    except topology.TopologyError as error:
        raise SourceTopologyError(f"mount table is unsupported: {error}") from error
    mount_by_id = {mount.mount_id: mount for mount in mounts}

    captured: list[OpenSource] = []
    for label, fd in sources.items():
        identity, mount_id, path = before[label]
        mount = mount_by_id.get(mount_id)
        if mount is None:
            raise SourceTopologyError(
                f"{label} descriptor mount ID {mount_id} is absent from captured mount table"
            )
        metadata = os.fstat(fd)
        device = f"{os.major(metadata.st_dev)}:{os.minor(metadata.st_dev)}"
        descriptor = topology.Descriptor(fd, mount_id, device)
        captured.append(
            OpenSource(
                label,
                descriptor,
                identity,
                path,
                mount.mountpoint,
                _relative_to_mount(path, mount.mountpoint),
                source_kinds[label],
            )
        )

    if _namespace_inode() != namespace_before:
        raise SourceTopologyError("mount namespace changed during source capture")
    for source in captured:
        fd = source.descriptor.number
        if (
            _identity(fd, source.kind) != source.identity
            or _mount_id(fd) != source.descriptor.mount_id
            or os.readlink(f"/proc/self/fd/{fd}") != source.path
        ):
            raise SourceTopologyError(
                f"{source.label} descriptor changed during topology capture"
            )
    return SourceSnapshot(namespace_before, mountinfo, tuple(captured))


def validate_source_topology(snapshot: SourceSnapshot) -> dict[int, topology.Mount]:
    """Validate a captured descriptor set against the conservative model."""
    if _namespace_inode() != snapshot.mount_namespace_inode:
        raise SourceTopologyError("mount namespace changed after source capture")
    if Path("/proc/self/mountinfo").read_text(encoding="utf-8") != snapshot.mountinfo:
        raise SourceTopologyError("mount table changed after source capture")

    for source in snapshot.sources:
        fd = source.descriptor.number
        if (
            _identity(fd, source.kind) != source.identity
            or _mount_id(fd) != source.descriptor.mount_id
            or os.readlink(f"/proc/self/fd/{fd}") != source.path
        ):
            raise SourceTopologyError(
                f"{source.label} descriptor changed after source capture"
            )

    return validate_source_records(snapshot.sources, snapshot.mountinfo)


def validate_source_records(
    sources: tuple[OpenSource, ...], mountinfo: str
) -> dict[int, topology.Mount]:
    """Validate captured source records against supplied mountinfo text.

    This lower-level entry point supports synthetic tests. Production callers
    must not treat caller-supplied records or mountinfo as trusted evidence.
    """
    if not sources:
        raise SourceTopologyError("source descriptor set is empty")
    if len({source.descriptor.number for source in sources}) != len(sources):
        raise SourceTopologyError("source descriptor numbers must be unique")

    try:
        mounts = topology._parse_mountinfo(mountinfo)
    except topology.TopologyError as error:
        raise SourceTopologyError(f"mount table is unsupported: {error}") from error
    mount_by_id = {mount.mount_id: mount for mount in mounts}

    identities: dict[tuple[int, int, int], str] = {}
    validated_sources: list[OpenSource] = []
    for source in sources:
        descriptor = source.descriptor
        mount = mount_by_id.get(descriptor.mount_id)
        if mount is None:
            raise SourceTopologyError(
                f"{source.label} descriptor mount ID {descriptor.mount_id} is absent from mountinfo"
            )
        if len(source.identity) != 3:
            raise SourceTopologyError(
                f"{source.label} has an invalid {source.kind} identity record"
            )
        valid_kind = source.kind in {"directory", "file"}
        valid_mode = (
            stat.S_ISDIR(source.identity[2])
            if source.kind == "directory"
            else stat.S_ISREG(source.identity[2])
        )
        if len(source.identity) != 3 or not valid_kind or not valid_mode:
            raise SourceTopologyError(
                f"{source.label} has an invalid {source.kind} identity record"
            )
        identity_device = (
            f"{os.major(source.identity[0])}:{os.minor(source.identity[0])}"
        )
        if descriptor.device != identity_device or descriptor.device != mount.device:
            raise SourceTopologyError(
                f"{source.label} descriptor device disagrees with its identity or mountinfo"
            )
        if source.mountpoint != mount.mountpoint:
            raise SourceTopologyError(
                f"{source.label} mountpoint disagrees with its descriptor mount ID"
            )
        if source.path.endswith(" (deleted)"):
            raise SourceTopologyError(
                f"{source.label} descriptor resolves to a deleted path"
            )
        relative_path = _relative_to_mount(source.path, mount.mountpoint)
        if source.relative_path != relative_path:
            raise SourceTopologyError(
                f"{source.label} relative path disagrees with its descriptor path and mountpoint"
            )
        if source.identity in identities:
            raise SourceTopologyError(
                f"{source.label} has the same opened {source.kind} identity as {identities[source.identity]}"
            )
        identities[source.identity] = source.label
        validated_sources.append(source)

    mount_representatives: dict[int, OpenSource] = {}
    for source in validated_sources:
        mount_representatives.setdefault(source.descriptor.mount_id, source)

    # The existing model compares whole mount roots. Run it once per distinct
    # mount ID, then compare exact procfs-derived paths only within a shared
    # mount. A path relation is a conservative rejection signal, not proof that
    # aliases or concurrent namespace changes are absent.
    for index, left in enumerate(validated_sources):
        for right in validated_sources[index + 1 :]:
            if left.descriptor.mount_id != right.descriptor.mount_id:
                continue
            if topology._is_at_or_below(
                left.relative_path, right.relative_path
            ) or topology._is_at_or_below(right.relative_path, left.relative_path):
                raise SourceTopologyError(
                    f"source paths overlap within mount ID {left.descriptor.mount_id}: "
                    f"{left.label} and {right.label}"
                )

    representatives = tuple(
        source.descriptor for source in mount_representatives.values()
    )
    try:
        return topology.map_descriptors(representatives, mountinfo)
    except topology.TopologyError as error:
        raise SourceTopologyError(
            f"source mount topology is unsupported: {error}"
        ) from error
