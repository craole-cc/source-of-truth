#!/usr/bin/env python3
"""Synthetic, test-only checks for descriptor-to-mount topology mapping."""

from __future__ import annotations

from dataclasses import dataclass
import unittest


class TopologyError(ValueError):
    """The synthetic mount table cannot establish a supported topology."""


@dataclass(frozen=True)
class Descriptor:
    number: int
    mount_id: int
    device: str


@dataclass(frozen=True)
class Mount:
    mount_id: int
    parent_id: int
    device: str
    root: str | None
    mountpoint: str
    filesystem: str


_SUPPORTED_FILESYSTEMS = frozenset({"ext4", "xfs"})
_OPAQUE_ROOT_FILESYSTEMS = frozenset({"nsfs"})
_MOUNTINFO_ESCAPES = {"040": " ", "011": "\t", "012": "\n", "134": "\\"}


def _unescape_mountinfo(value: str) -> str:
    result: list[str] = []
    index = 0
    while index < len(value):
        if value[index] != "\\":
            result.append(value[index])
            index += 1
            continue
        escape = value[index + 1 : index + 4]
        if len(escape) != 3 or escape not in _MOUNTINFO_ESCAPES:
            raise TopologyError(f"unsupported mountinfo escape in {value!r}")
        result.append(_MOUNTINFO_ESCAPES[escape])
        index += 4
    return "".join(result)


def _absolute_components(path: str) -> tuple[str, ...]:
    if not path.startswith("/"):
        raise TopologyError(f"mount path is not absolute: {path!r}")
    parts = tuple(part for part in path.split("/") if part)
    if any(part in {".", ".."} for part in parts):
        raise TopologyError(f"mount path is not normalized: {path!r}")
    return parts


def _is_at_or_below(path: tuple[str, ...], parent: tuple[str, ...]) -> bool:
    return len(path) >= len(parent) and path[: len(parent)] == parent


def _parse_mountinfo(source: str) -> tuple[Mount, ...]:
    mounts: list[Mount] = []
    seen_mount_ids: set[int] = set()
    for line_number, line in enumerate(source.splitlines(), start=1):
        if not line:
            raise TopologyError(f"blank mountinfo line {line_number}")
        halves = line.split(" - ")
        if len(halves) != 2:
            raise TopologyError(f"malformed mountinfo line {line_number}")
        left, right = halves
        before = left.split()
        after = right.split()
        if len(before) < 6 or len(after) < 3:
            raise TopologyError(f"incomplete mountinfo line {line_number}")
        try:
            mount_id = int(before[0])
            parent_id = int(before[1])
        except ValueError as error:
            raise TopologyError(f"invalid mount ID on line {line_number}") from error
        if mount_id <= 0 or parent_id <= 0:
            raise TopologyError(f"mount IDs must be positive on line {line_number}")
        if mount_id in seen_mount_ids:
            raise TopologyError(f"duplicate mount ID {mount_id}")
        seen_mount_ids.add(mount_id)
        device = before[2]
        if device.count(":") != 1 or not all(part.isdecimal() for part in device.split(":")):
            raise TopologyError(f"invalid device number on line {line_number}")
        filesystem = after[0]
        raw_root = _unescape_mountinfo(before[3])
        if raw_root.startswith("/"):
            _absolute_components(raw_root)
            root: str | None = raw_root
        elif filesystem in _OPAQUE_ROOT_FILESYSTEMS:
            root = None
        else:
            raise TopologyError(f"mount root is not absolute on line {line_number}")
        mountpoint = _unescape_mountinfo(before[4])
        _absolute_components(mountpoint)
        mounts.append(Mount(mount_id, parent_id, device, root, mountpoint, filesystem))

    if not mounts:
        raise TopologyError("mountinfo table is empty")
    by_id = {mount.mount_id: mount for mount in mounts}
    namespace_roots = [mount for mount in mounts if mount.mountpoint == "/"]
    if len(namespace_roots) != 1:
        raise TopologyError("mountinfo table must contain one namespace root")
    namespace_root = namespace_roots[0]
    if namespace_root.parent_id in by_id:
        raise TopologyError("namespace root must have an external parent")

    for mount in mounts:
        if mount.mount_id == namespace_root.mount_id:
            continue
        parent = by_id.get(mount.parent_id)
        if parent is None:
            raise TopologyError(f"mount {mount.mount_id} has a missing parent mount")
        if parent.mount_id == mount.mount_id:
            raise TopologyError("mount parent graph contains a cycle")
        child_path = _absolute_components(mount.mountpoint)
        parent_path = _absolute_components(parent.mountpoint)
        if child_path == parent_path:
            raise TopologyError("stacked mountpoints are unsupported")
        if not _is_at_or_below(child_path, parent_path):
            raise TopologyError(f"mount {mount.mount_id} is outside its parent's mountpoint")
        seen = {mount.mount_id}
        current = parent
        while current.mount_id != namespace_root.mount_id:
            if current.mount_id in seen:
                raise TopologyError("mount parent graph contains a cycle")
            seen.add(current.mount_id)
            parent = by_id.get(current.parent_id)
            if parent is None:
                raise TopologyError(f"mount {mount.mount_id} does not reach the namespace root")
            current = parent
    return tuple(mounts)


def map_descriptors(descriptors: tuple[Descriptor, ...], mountinfo: str) -> dict[int, Mount]:
    """Map descriptors only when each resolves uniquely into a supported table."""
    if not descriptors:
        raise TopologyError("descriptor set is empty")
    mounts = _parse_mountinfo(mountinfo)
    by_id = {mount.mount_id: mount for mount in mounts}
    namespace_root = next(mount for mount in mounts if mount.mountpoint == "/")

    mapped: dict[int, Mount] = {}
    seen_descriptors: set[int] = set()
    for descriptor in descriptors:
        if descriptor.number in seen_descriptors:
            raise TopologyError(f"duplicate descriptor number {descriptor.number}")
        seen_descriptors.add(descriptor.number)
        mount = by_id.get(descriptor.mount_id)
        if mount is None:
            raise TopologyError(f"descriptor {descriptor.number} has missing or ambiguous mount mapping")
        if mount.mount_id == namespace_root.mount_id:
            raise TopologyError(f"descriptor {descriptor.number} is on the namespace root mount")
        if descriptor.device != mount.device:
            raise TopologyError(f"descriptor {descriptor.number} device disagrees with mount table")
        if mount.filesystem not in _SUPPORTED_FILESYSTEMS:
            raise TopologyError(f"unsupported filesystem {mount.filesystem!r}")
        if mount.root is None:
            raise TopologyError("selected mount has an opaque filesystem root")
        mapped[descriptor.number] = mount

    # This model compares whole mount roots, not the descriptor's exact path
    # inside each root. It intentionally rejects some safe subdirectory layouts.
    # Mount IDs and mountpoints alone do not establish bind-alias separation.
    for index, left in enumerate(mapped.values()):
        left_root = _absolute_components(left.root or "")
        for right in tuple(mapped.values())[index + 1 :]:
            if left.device != right.device:
                continue
            right_root = _absolute_components(right.root or "")
            if _is_at_or_below(left_root, right_root) or _is_at_or_below(right_root, left_root):
                raise TopologyError(
                    f"filesystem-relative roots overlap on device {left.device}: "
                    f"{left.root!r} and {right.root!r}"
                )

    selected_mountpoints = []
    for mount in mapped.values():
        ancestors = set()
        current = by_id[mount.parent_id]
        while current.mount_id != namespace_root.mount_id:
            ancestors.add(current.mount_id)
            current = by_id[current.parent_id]
        ancestors.add(namespace_root.mount_id)
        selected_mountpoints.append((_absolute_components(mount.mountpoint), mount.mount_id, ancestors))
    for mount in mounts:
        candidate = _absolute_components(mount.mountpoint)
        for selected_path, selected_id, ancestors in selected_mountpoints:
            if mount.mount_id == selected_id:
                continue
            if candidate == selected_path:
                raise TopologyError("stacked mountpoints are unsupported")
            if _is_at_or_below(candidate, selected_path):
                raise TopologyError("nested or shadowing mountpoints are unsupported")
            if _is_at_or_below(selected_path, candidate) and mount.mount_id not in ancestors:
                raise TopologyError("mountpoint ancestor is outside the selected mount's parent chain")
    return mapped


def record(
    mount_id: int,
    device: str,
    root: str,
    mountpoint: str,
    filesystem: str = "ext4",
    parent_id: int = 1,
) -> str:
    return f"{mount_id} {parent_id} {device} {root} {mountpoint} rw,relatime - {filesystem} /dev/test rw"


def mount_table(*records: str) -> str:
    root = record(1, "8:1", "/", "/", parent_id=999)
    return "\n".join((root, *records))


class TopologyModelTests(unittest.TestCase):
    def test_maps_descriptor_to_unique_supported_mount(self) -> None:
        descriptor = Descriptor(number=9, mount_id=11, device="8:1")
        result = map_descriptors((descriptor,), mount_table(record(11, "8:1", "/vault", "/srv/vault")))
        self.assertEqual(result[9], Mount(11, 1, "8:1", "/vault", "/srv/vault", "ext4"))

    def test_missing_descriptor_mount_mapping_is_rejected(self) -> None:
        with self.assertRaisesRegex(TopologyError, "missing or ambiguous"):
            map_descriptors((Descriptor(9, 11, "8:1"),), mount_table())

    def test_empty_descriptor_set_is_rejected(self) -> None:
        with self.assertRaisesRegex(TopologyError, "descriptor set is empty"):
            map_descriptors((), mount_table())

    def test_namespace_root_descriptor_is_rejected(self) -> None:
        with self.assertRaisesRegex(TopologyError, "on the namespace root mount"):
            map_descriptors((Descriptor(9, 1, "8:1"),), mount_table())

    def test_duplicate_mount_id_anywhere_in_complete_table_is_rejected(self) -> None:
        table = mount_table(record(11, "8:1", "/a", "/srv/a"), record(11, "8:1", "/b", "/srv/b"))
        with self.assertRaisesRegex(TopologyError, "duplicate mount ID"):
            map_descriptors((Descriptor(9, 11, "8:1"),), table)

    def test_duplicate_descriptor_number_is_rejected(self) -> None:
        descriptors = (Descriptor(9, 11, "8:1"), Descriptor(9, 12, "8:2"))
        table = mount_table(record(11, "8:1", "/a", "/srv/a"), record(12, "8:2", "/b", "/srv/b"))
        with self.assertRaisesRegex(TopologyError, "duplicate descriptor number"):
            map_descriptors(descriptors, table)

    def test_same_device_unequal_overlapping_roots_are_rejected(self) -> None:
        descriptors = (Descriptor(9, 11, "8:1"), Descriptor(10, 12, "8:1"))
        table = mount_table(record(11, "8:1", "/data", "/srv/first"), record(12, "8:1", "/data/private", "/srv/second"))
        with self.assertRaisesRegex(TopologyError, "roots overlap"):
            map_descriptors(descriptors, table)

    def test_non_overlapping_same_device_roots_and_prefix_lookalikes_are_allowed(self) -> None:
        descriptors = (Descriptor(9, 11, "8:1"), Descriptor(10, 12, "8:1"))
        table = mount_table(record(11, "8:1", "/data", "/srv/first"), record(12, "8:1", "/database", "/srv/second"))
        self.assertEqual(set(map_descriptors(descriptors, table)), {9, 10})

    def test_equal_bind_alias_roots_are_rejected(self) -> None:
        descriptors = (Descriptor(9, 11, "8:1"), Descriptor(10, 12, "8:1"))
        table = mount_table(record(11, "8:1", "/data/public", "/srv/first"), record(12, "8:1", "/data/public", "/srv/second"))
        with self.assertRaisesRegex(TopologyError, "roots overlap"):
            map_descriptors(descriptors, table)

    def test_mountinfo_escaped_space_is_decoded_before_path_checks(self) -> None:
        descriptor = Descriptor(9, 11, "8:1")
        result = map_descriptors(
            (descriptor,), mount_table(record(11, "8:1", r"/vault\040archive", r"/srv/vault\040archive"))
        )
        self.assertEqual(result[9].root, "/vault archive")
        self.assertEqual(result[9].mountpoint, "/srv/vault archive")

    def test_mountinfo_escaped_backslash_is_decoded(self) -> None:
        descriptor = Descriptor(9, 11, "8:1")
        result = map_descriptors((descriptor,), mount_table(record(11, "8:1", r"/vault\134archive", "/srv/vault")))
        self.assertEqual(result[9].root, "/vault\\archive")

    def test_invalid_escape_and_traversal_path_are_rejected(self) -> None:
        descriptor = Descriptor(9, 11, "8:1")
        for bad_root in ("/vault\\999", "/vault/../private", "relative"):
            with self.subTest(root=bad_root), self.assertRaises(TopologyError):
                map_descriptors((descriptor,), mount_table(record(11, "8:1", bad_root, "/srv/vault")))

    def test_unsupported_filesystem_and_nested_mountpoints_are_rejected(self) -> None:
        descriptor = Descriptor(9, 11, "8:1")
        with self.assertRaisesRegex(TopologyError, "unsupported filesystem"):
            map_descriptors((descriptor,), mount_table(record(11, "8:1", "/vault", "/srv/vault", "overlay")))

        descriptors = (Descriptor(9, 11, "8:1"),)
        table = mount_table(
            record(11, "8:1", "/vault", "/srv/vault"),
            record(12, "8:2", "/", "/srv/vault/nested", parent_id=11),
        )
        with self.assertRaisesRegex(TopologyError, "nested or shadowing"):
            map_descriptors(descriptors, table)

    def test_descriptor_device_mismatch_is_rejected(self) -> None:
        with self.assertRaisesRegex(TopologyError, "device disagrees"):
            map_descriptors(
                (Descriptor(9, 11, "8:2"),), mount_table(record(11, "8:1", "/vault", "/srv/vault"))
            )

    def test_unrelated_nsfs_root_is_opaque_but_does_not_poison_supported_mapping(self) -> None:
        descriptor = Descriptor(9, 11, "8:1")
        table = mount_table(
            record(11, "8:1", "/vault", "/srv/vault"),
            record(12, "0:39", "net:[4026532723]", "/run/netns/vpn", "nsfs"),
        )
        result = map_descriptors((descriptor,), table)
        self.assertEqual(result[9].root, "/vault")
        self.assertIsNone(next(mount for mount in _parse_mountinfo(table) if mount.mount_id == 12).root)

    def test_selected_non_path_pseudo_filesystem_is_rejected(self) -> None:
        table = mount_table(record(12, "0:39", "net:[4026532723]", "/run/netns/vpn", "nsfs"))
        with self.assertRaisesRegex(TopologyError, "unsupported filesystem 'nsfs'"):
            map_descriptors((Descriptor(9, 12, "0:39"),), table)

    def test_proven_mountpoint_ancestor_chain_is_allowed(self) -> None:
        table = mount_table(
            record(2, "0:30", "/", "/run"),
            record(11, "8:1", "/vault", "/run/vault", parent_id=2),
        )
        result = map_descriptors((Descriptor(9, 11, "8:1"),), table)
        self.assertEqual(result[9].mountpoint, "/run/vault")

    def test_unrelated_ancestor_mountpoint_is_rejected(self) -> None:
        table = mount_table(
            record(2, "0:30", "/", "/run"),
            record(11, "8:1", "/vault", "/run/vault"),
        )
        with self.assertRaisesRegex(TopologyError, "ancestor is outside"):
            map_descriptors((Descriptor(9, 11, "8:1"),), table)

    def test_exact_stacked_mountpoint_is_rejected(self) -> None:
        table = mount_table(
            record(11, "8:1", "/vault", "/srv/vault"),
            record(12, "8:1", "/other", "/srv/vault"),
        )
        with self.assertRaisesRegex(TopologyError, "stacked mountpoints"):
            map_descriptors((Descriptor(9, 11, "8:1"),), table)

    def test_missing_parent_mount_is_rejected_even_when_unselected(self) -> None:
        table = mount_table(
            record(11, "8:1", "/vault", "/srv/vault"),
            record(12, "0:40", "/", "/mnt/unrelated", "tmpfs", parent_id=99),
        )
        with self.assertRaisesRegex(TopologyError, "missing parent mount"):
            map_descriptors((Descriptor(9, 11, "8:1"),), table)

    def test_self_parent_cycle_is_rejected(self) -> None:
        table = mount_table(record(11, "8:1", "/vault", "/srv/vault", parent_id=11))
        with self.assertRaisesRegex(TopologyError, "cycle"):
            map_descriptors((Descriptor(9, 11, "8:1"),), table)

    def test_unrelated_non_path_root_on_unsupported_filesystem_is_rejected(self) -> None:
        table = mount_table(
            record(11, "8:1", "/vault", "/srv/vault"),
            record(12, "0:40", "opaque-root", "/mnt/unrelated", "tmpfs"),
        )
        with self.assertRaisesRegex(TopologyError, "mount root is not absolute"):
            map_descriptors((Descriptor(9, 11, "8:1"),), table)


if __name__ == "__main__":
    unittest.main()
