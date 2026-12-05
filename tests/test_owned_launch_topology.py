"""Tests for actual-FD capture and conservative topology validation."""

from __future__ import annotations

import os
import stat
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path

import test_topology_model as topology
from owned_launch_topology import (
    OpenSource,
    SourceSnapshot,
    SourceTopologyError,
    capture_open_sources,
    validate_source_records,
    validate_source_topology,
)


def source(
    label: str,
    number: int,
    mount_id: int,
    device: str,
    path: str,
    mountpoint: str,
    kind: str = "directory",
) -> OpenSource:
    mount_parts = topology._absolute_components(mountpoint)
    path_parts = topology._absolute_components(path)
    return OpenSource(
        label,
        topology.Descriptor(number, mount_id, device),
        (
            os.makedev(*map(int, device.split(":"))),
            number,
            stat.S_IFDIR if kind == "directory" else stat.S_IFREG,
        ),
        path,
        mountpoint,
        path_parts[len(mount_parts) :],
        kind,
    )


def mount_table(*records: str) -> str:
    root = topology.record(1, "8:1", "/", "/", parent_id=999)
    return "\n".join((root, *records))


class OwnedLaunchTopologyTests(unittest.TestCase):
    def test_captures_actual_open_source_descriptors(self) -> None:
        with tempfile.TemporaryDirectory(prefix="owned-launch-sources-") as directory:
            root = Path(directory)
            public = root / "public"
            state = root / "state"
            public.mkdir()
            state.mkdir()
            fds = {
                "public mirror": os.open(
                    public, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC
                ),
                "dedicated state": os.open(
                    state, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC
                ),
            }
            try:
                snapshot = capture_open_sources(fds)
                self.assertEqual({item.label for item in snapshot.sources}, set(fds))
                for item in snapshot.sources:
                    self.assertEqual(
                        (item.identity[0], item.identity[1]),
                        (
                            os.fstat(item.descriptor.number).st_dev,
                            os.fstat(item.descriptor.number).st_ino,
                        ),
                    )
                    self.assertIn(str(item.descriptor.mount_id), snapshot.mountinfo)

                try:
                    mapped = validate_source_topology(snapshot)
                except SourceTopologyError as error:
                    # The root filesystem is intentionally unsupported by the
                    # current model. This is the current container's layout.
                    self.assertIn("source mount topology is unsupported", str(error))
                    if any(item.mountpoint == "/" for item in snapshot.sources):
                        self.assertIn("namespace root mount", str(error))
                else:
                    expected_representatives = set()
                    seen_mounts = set()
                    for item in snapshot.sources:
                        if item.descriptor.mount_id not in seen_mounts:
                            seen_mounts.add(item.descriptor.mount_id)
                            expected_representatives.add(item.descriptor.number)
                    self.assertEqual(
                        set(mapped),
                        expected_representatives,
                    )
            finally:
                for fd in fds.values():
                    os.close(fd)

    def test_captures_actual_regular_file_descriptor_when_explicitly_requested(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory(
            prefix="owned-launch-file-source-"
        ) as directory:
            path = Path(directory) / "source.bin"
            path.write_bytes(b"synthetic runtime data")
            fd = os.open(path, os.O_PATH | os.O_CLOEXEC)
            try:
                snapshot = capture_open_sources(
                    {"runtime file": fd}, kinds={"runtime file": "file"}
                )
                source_record = snapshot.sources[0]
                self.assertEqual(source_record.kind, "file")
                self.assertEqual(source_record.identity[2], stat.S_IFREG)
                self.assertEqual(source_record.path, str(path))
                with self.assertRaisesRegex(SourceTopologyError, "not a directory"):
                    capture_open_sources({"runtime file": fd})
            finally:
                os.close(fd)

    def test_directory_rename_after_capture_invalidates_snapshot(self) -> None:
        with tempfile.TemporaryDirectory(prefix="owned-launch-rename-") as directory:
            root = Path(directory)
            source_path = root / "public"
            moved_path = root / "public-moved"
            source_path.mkdir()
            fd = os.open(source_path, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
            try:
                snapshot = capture_open_sources({"public mirror": fd})
                source_path.rename(moved_path)
                with self.assertRaisesRegex(
                    SourceTopologyError, "descriptor changed after source capture"
                ):
                    validate_source_topology(snapshot)
            finally:
                os.close(fd)

    def test_reused_descriptor_number_after_capture_invalidates_snapshot(self) -> None:
        with tempfile.TemporaryDirectory(prefix="owned-launch-fd-reuse-") as directory:
            root = Path(directory)
            public = root / "public"
            replacement = root / "replacement"
            public.mkdir()
            replacement.mkdir()
            public_fd = os.open(public, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
            replacement_fd = os.open(
                replacement, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC
            )
            try:
                snapshot = capture_open_sources({"public mirror": public_fd})
                os.dup2(replacement_fd, public_fd)
                with self.assertRaisesRegex(
                    SourceTopologyError, "descriptor changed after source capture"
                ):
                    validate_source_topology(snapshot)
            finally:
                os.close(replacement_fd)
                os.close(public_fd)

    def test_disjoint_siblings_on_one_mount_are_accepted(self) -> None:
        table = mount_table(topology.record(11, "8:1", "/data", "/srv/data"))
        mapped = validate_source_records(
            (
                source("public mirror", 9, 11, "8:1", "/srv/data/public", "/srv/data"),
                source("state", 10, 11, "8:1", "/srv/data/state", "/srv/data"),
            ),
            table,
        )
        self.assertEqual(set(mapped), {9})

    def test_same_mount_alias_is_rejected(self) -> None:
        table = mount_table(topology.record(11, "8:1", "/data", "/srv/data"))
        with self.assertRaisesRegex(SourceTopologyError, "paths overlap"):
            validate_source_records(
                (
                    source("mirror", 9, 11, "8:1", "/srv/data/public", "/srv/data"),
                    source("alias", 10, 11, "8:1", "/srv/data/public", "/srv/data"),
                ),
                table,
            )

    def test_same_mount_nested_source_is_rejected(self) -> None:
        table = mount_table(topology.record(11, "8:1", "/data", "/srv/data"))
        with self.assertRaisesRegex(SourceTopologyError, "paths overlap"):
            validate_source_records(
                (
                    source("mirror", 9, 11, "8:1", "/srv/data", "/srv/data"),
                    source(
                        "state",
                        10,
                        11,
                        "8:1",
                        "/srv/data/state",
                        "/srv/data",
                    ),
                ),
                table,
            )

    def test_forged_disjoint_relative_path_is_rejected(self) -> None:
        table = mount_table(topology.record(11, "8:1", "/data", "/srv/data"))
        public = source("public", 9, 11, "8:1", "/srv/data/public", "/srv/data")
        forged_alias = replace(
            public,
            label="forged",
            descriptor=topology.Descriptor(10, 11, "8:1"),
            relative_path=("state",),
        )
        with self.assertRaisesRegex(SourceTopologyError, "relative path disagrees"):
            validate_source_records((public, forged_alias), table)

    def test_forged_mountpoint_is_rejected(self) -> None:
        table = mount_table(topology.record(11, "8:1", "/data", "/srv/data"))
        captured = source("source", 9, 11, "8:1", "/srv/data/public", "/srv/data")
        forged = replace(captured, mountpoint="/srv/other")
        with self.assertRaisesRegex(SourceTopologyError, "mountpoint disagrees"):
            validate_source_records((forged,), table)

    def test_outside_mount_path_is_rejected_even_with_forged_relative_path(
        self,
    ) -> None:
        table = mount_table(topology.record(11, "8:1", "/data", "/srv/data"))
        outside = source("outside", 9, 11, "8:1", "/outside/mount/state", "/srv/data")
        with self.assertRaisesRegex(SourceTopologyError, "outside its mountpoint"):
            validate_source_records((outside,), table)

    def test_later_same_mount_descriptor_device_is_still_validated(self) -> None:
        table = mount_table(topology.record(11, "8:1", "/data", "/srv/data"))
        public = source("public", 9, 11, "8:1", "/srv/data/public", "/srv/data")
        forged_state = replace(
            source("state", 10, 11, "8:1", "/srv/data/state", "/srv/data"),
            descriptor=topology.Descriptor(10, 11, "8:2"),
        )
        with self.assertRaisesRegex(SourceTopologyError, "device disagrees"):
            validate_source_records((public, forged_state), table)

    def test_equal_open_directory_identity_is_rejected_before_mount_dedup(self) -> None:
        table = mount_table(topology.record(11, "8:1", "/data", "/srv/data"))
        public = source("public", 9, 11, "8:1", "/srv/data/public", "/srv/data")
        alias = replace(
            source("alias", 10, 11, "8:1", "/srv/data/alias", "/srv/data"),
            identity=public.identity,
        )
        with self.assertRaisesRegex(
            SourceTopologyError, "same opened directory identity"
        ):
            validate_source_records((public, alias), table)

    def test_equal_open_file_identity_is_rejected_before_mount_dedup(self) -> None:
        table = mount_table(topology.record(11, "8:1", "/data", "/srv/data"))
        first = source(
            "first file", 9, 11, "8:1", "/srv/data/first", "/srv/data", "file"
        )
        alias = replace(
            source("file alias", 10, 11, "8:1", "/srv/data/alias", "/srv/data", "file"),
            identity=first.identity,
        )
        with self.assertRaisesRegex(SourceTopologyError, "same opened file identity"):
            validate_source_records((first, alias), table)

    def test_nested_file_mount_beneath_directory_source_is_rejected(self) -> None:
        table = mount_table(
            topology.record(11, "8:1", "/vault", "/srv/vault"),
            topology.record(
                12,
                "8:2",
                "/runtime/file",
                "/srv/vault/runtime.bin",
                parent_id=11,
            ),
        )
        with self.assertRaisesRegex(SourceTopologyError, "nested or shadowing"):
            validate_source_records(
                (
                    source("public source", 9, 11, "8:1", "/srv/vault", "/srv/vault"),
                    source(
                        "runtime file",
                        10,
                        12,
                        "8:2",
                        "/srv/vault/runtime.bin",
                        "/srv/vault/runtime.bin",
                        "file",
                    ),
                ),
                table,
            )

    def test_bind_aliases_with_overlapping_filesystem_roots_are_rejected(self) -> None:
        table = mount_table(
            topology.record(11, "8:1", "/data/public", "/srv/first"),
            topology.record(12, "8:1", "/data/public", "/srv/second"),
        )
        with self.assertRaisesRegex(SourceTopologyError, "roots overlap"):
            validate_source_records(
                (
                    source("first alias", 9, 11, "8:1", "/srv/first", "/srv/first"),
                    source("second alias", 10, 12, "8:1", "/srv/second", "/srv/second"),
                ),
                table,
            )

    def test_nested_mount_beneath_source_is_rejected(self) -> None:
        table = mount_table(
            topology.record(11, "8:1", "/vault", "/srv/vault"),
            topology.record(
                12,
                "8:2",
                "/private",
                "/srv/vault/private",
                parent_id=11,
            ),
        )
        with self.assertRaisesRegex(SourceTopologyError, "nested or shadowing"):
            validate_source_records(
                (source("public source", 9, 11, "8:1", "/srv/vault", "/srv/vault"),),
                table,
            )

    def test_malformed_mount_table_fails_closed(self) -> None:
        with self.assertRaisesRegex(SourceTopologyError, "malformed mountinfo"):
            validate_source_records(
                (source("source", 9, 11, "8:1", "/srv/data", "/srv/data"),),
                "not a mountinfo row",
            )

    def test_changed_mount_namespace_rejects_snapshot(self) -> None:
        snapshot = SourceSnapshot(0, "", ())
        with self.assertRaisesRegex(SourceTopologyError, "namespace changed"):
            validate_source_topology(snapshot)


if __name__ == "__main__":
    unittest.main()
