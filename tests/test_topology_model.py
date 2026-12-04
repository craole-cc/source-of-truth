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
    device: str
    root: str
    mountpoint: str
    filesystem: str


_SUPPORTED_FILESYSTEMS = frozenset({"ext4", "xfs"})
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
    for line_number, line in enumerate(source.splitlines(), start=1):
        if not line:
            continue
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
            int(before[1])  # Parent mount ID must be an integer too.
        except ValueError as error:
            raise TopologyError(f"invalid mount ID on line {line_number}") from error
        device = before[2]
        if device.count(":") != 1 or not all(part.isdecimal() for part in device.split(":")):
            raise TopologyError(f"invalid device number on line {line_number}")
        root = _unescape_mountinfo(before[3])
        mountpoint = _unescape_mountinfo(before[4])
        _absolute_components(root)
        _absolute_components(mountpoint)
        mounts.append(Mount(mount_id, device, root, mountpoint, after[0]))
    return tuple(mounts)


def map_descriptors(descriptors: tuple[Descriptor, ...], mountinfo: str) -> dict[int, Mount]:
    """Map descriptors only when each resolves uniquely into a supported table."""
    mounts = _parse_mountinfo(mountinfo)
    by_id: dict[int, list[Mount]] = {}
    for mount in mounts:
        by_id.setdefault(mount.mount_id, []).append(mount)

    mapped: dict[int, Mount] = {}
    seen_descriptors: set[int] = set()
    for descriptor in descriptors:
        if descriptor.number in seen_descriptors:
            raise TopologyError(f"duplicate descriptor number {descriptor.number}")
        seen_descriptors.add(descriptor.number)
        candidates = by_id.get(descriptor.mount_id, [])
        if len(candidates) != 1:
            raise TopologyError(f"descriptor {descriptor.number} has missing or ambiguous mount mapping")
        mount = candidates[0]
        if descriptor.device != mount.device:
            raise TopologyError(f"descriptor {descriptor.number} device disagrees with mount table")
        if mount.filesystem not in _SUPPORTED_FILESYSTEMS:
            raise TopologyError(f"unsupported filesystem {mount.filesystem!r}")
        mapped[descriptor.number] = mount

    # This model compares whole mount roots, not the descriptor's exact path
    # inside each root. It intentionally rejects some safe subdirectory layouts.
    # Mount IDs and mountpoints alone do not establish bind-alias separation.
    for index, left in enumerate(mapped.values()):
        left_root = _absolute_components(left.root)
        for right in tuple(mapped.values())[index + 1 :]:
            if left.device != right.device:
                continue
            right_root = _absolute_components(right.root)
            if _is_at_or_below(left_root, right_root) or _is_at_or_below(right_root, left_root):
                raise TopologyError(
                    f"filesystem-relative roots overlap on device {left.device}: "
                    f"{left.root!r} and {right.root!r}"
                )

    selected_mountpoints = [(_absolute_components(m.mountpoint), m.mount_id) for m in mapped.values()]
    for mount in mounts:
        candidate = _absolute_components(mount.mountpoint)
        for selected_path, selected_id in selected_mountpoints:
            if mount.mount_id == selected_id:
                continue
            if _is_at_or_below(candidate, selected_path) or _is_at_or_below(selected_path, candidate):
                raise TopologyError("nested or shadowing mountpoints are unsupported")
    return mapped


def record(mount_id: int, device: str, root: str, mountpoint: str, filesystem: str = "ext4") -> str:
    return f"{mount_id} 1 {device} {root} {mountpoint} rw,relatime - {filesystem} /dev/test rw"


class TopologyModelTests(unittest.TestCase):
    def test_maps_descriptor_to_unique_supported_mount(self) -> None:
        descriptor = Descriptor(number=9, mount_id=11, device="8:1")
        result = map_descriptors((descriptor,), record(11, "8:1", "/vault", "/srv/vault"))
        self.assertEqual(result[9], Mount(11, "8:1", "/vault", "/srv/vault", "ext4"))

    def test_missing_descriptor_mount_mapping_is_rejected(self) -> None:
        with self.assertRaisesRegex(TopologyError, "missing or ambiguous"):
            map_descriptors((Descriptor(9, 11, "8:1"),), "")

    def test_ambiguous_descriptor_mount_mapping_is_rejected(self) -> None:
        table = "\n".join((record(11, "8:1", "/a", "/srv/a"), record(11, "8:1", "/b", "/srv/b")))
        with self.assertRaisesRegex(TopologyError, "missing or ambiguous"):
            map_descriptors((Descriptor(9, 11, "8:1"),), table)

    def test_duplicate_descriptor_number_is_rejected(self) -> None:
        descriptors = (Descriptor(9, 11, "8:1"), Descriptor(9, 12, "8:2"))
        table = "\n".join((record(11, "8:1", "/a", "/srv/a"), record(12, "8:2", "/b", "/srv/b")))
        with self.assertRaisesRegex(TopologyError, "duplicate descriptor number"):
            map_descriptors(descriptors, table)

    def test_same_device_unequal_overlapping_roots_are_rejected(self) -> None:
        descriptors = (Descriptor(9, 11, "8:1"), Descriptor(10, 12, "8:1"))
        table = "\n".join((record(11, "8:1", "/data", "/srv/first"), record(12, "8:1", "/data/private", "/srv/second")))
        with self.assertRaisesRegex(TopologyError, "roots overlap"):
            map_descriptors(descriptors, table)

    def test_non_overlapping_same_device_roots_and_prefix_lookalikes_are_allowed(self) -> None:
        descriptors = (Descriptor(9, 11, "8:1"), Descriptor(10, 12, "8:1"))
        table = "\n".join((record(11, "8:1", "/data", "/srv/first"), record(12, "8:1", "/database", "/srv/second")))
        self.assertEqual(set(map_descriptors(descriptors, table)), {9, 10})

    def test_mountinfo_escaped_space_is_decoded_before_path_checks(self) -> None:
        descriptor = Descriptor(9, 11, "8:1")
        result = map_descriptors((descriptor,), record(11, "8:1", r"/vault\040archive", r"/srv/vault\040archive"))
        self.assertEqual(result[9].root, "/vault archive")
        self.assertEqual(result[9].mountpoint, "/srv/vault archive")

    def test_mountinfo_escaped_backslash_is_decoded(self) -> None:
        descriptor = Descriptor(9, 11, "8:1")
        result = map_descriptors((descriptor,), record(11, "8:1", r"/vault\134archive", "/srv/vault"))
        self.assertEqual(result[9].root, "/vault\\archive")

    def test_invalid_escape_and_traversal_path_are_rejected(self) -> None:
        descriptor = Descriptor(9, 11, "8:1")
        for bad_root in ("/vault\\999", "/vault/../private", "relative"):
            with self.subTest(root=bad_root), self.assertRaises(TopologyError):
                map_descriptors((descriptor,), record(11, "8:1", bad_root, "/srv/vault"))

    def test_unsupported_filesystem_and_nested_mountpoints_are_rejected(self) -> None:
        descriptor = Descriptor(9, 11, "8:1")
        with self.assertRaisesRegex(TopologyError, "unsupported filesystem"):
            map_descriptors((descriptor,), record(11, "8:1", "/vault", "/srv/vault", "overlay"))

        descriptors = (Descriptor(9, 11, "8:1"),)
        table = "\n".join((record(11, "8:1", "/vault", "/srv/vault"), record(12, "8:2", "/", "/srv/vault/nested")))
        with self.assertRaisesRegex(TopologyError, "nested or shadowing"):
            map_descriptors(descriptors, table)

    def test_descriptor_device_mismatch_is_rejected(self) -> None:
        with self.assertRaisesRegex(TopologyError, "device disagrees"):
            map_descriptors((Descriptor(9, 11, "8:2"),), record(11, "8:1", "/vault", "/srv/vault"))


if __name__ == "__main__":
    unittest.main()
