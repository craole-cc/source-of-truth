#!/usr/bin/env python3
"""Unrouted draft of a descriptor-backed Basic Memory launcher.

This test-only draft is not an accepted process boundary or host-secret sandbox.
Before ``unshare --user --map-root-user --mount``, a trusted broker must capture
its mount/user namespace descriptors and UID/GID, verify the outer
mount namespace owner, then inherit those descriptors and provide them through
the fixed argv protocol. The generation-bound state receipt and expected digests
are caller-supplied consistency checks; they do not authenticate the caller or
the Git generation. A broker must keep the expected generation and state digest
in trusted state outside the mutable receipt. The state digest is checked before
spawn only: Basic Memory's database, cache and index remain writable and can
change during the serving session. It rejects any layout outside the supported
Linux mount model before starting Bubblewrap.
Source staging requires an initially
unmounted ``/tmp`` directory; the helper overlays a private tmpfs there so the
staging directory does not leave host-filesystem litter. The tmpfs and staging
mounts remain in the helper's private namespace until Bubblewrap releases it.
The namespace lifecycle passed a synthetic guarded test. No production broker
provides this caller contract, verified archive binding, or dedicated index.
"""

from __future__ import annotations

import errno
import fcntl
import hashlib
import json
import os
import selectors
import stat
import subprocess
import sys
import tempfile
import threading
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any

OUTPUT_LIMIT = 128 * 1024
CONFIG_LIMIT = 64 * 1024
CLOSURE_MANIFEST_LIMIT = 1024 * 1024
CLOSURE_ENTRY_LIMIT = 500_000
MAX_CLOSURE_SECONDS = 30
MOUNTINFO_LIMIT = 8 * 1024 * 1024
COMMAND_TIMEOUT = 30
STATE_ENTRY_LIMIT = 50_000
STATE_BYTE_LIMIT = 1024 * 1024 * 1024
STATE_SECONDS = 30
STATE_DEPTH_LIMIT = 128
NS_GET_NSTYPE = 0xB703
NS_GET_USERNS = 0xB701
CLONE_NEWNS = 0x00020000
CLONE_NEWUSER = 0x10000000
STORE = Path("/nix/store")
PROJECT = "sot-public"


class LaunchError(RuntimeError):
    """An explicit launch input or supported process boundary is invalid."""


@dataclass(frozen=True)
class Mount:
    mount_id: int
    parent_id: int
    device: str
    root: tuple[str, ...] | None
    point: tuple[str, ...]
    filesystem: str
    optional_fields: tuple[str, ...]


@dataclass(frozen=True)
class Source:
    label: str
    fd: int
    identity: tuple[int, int, int]
    mount_id: int
    device: str
    path: tuple[str, ...]
    mount: Mount | None
    kind: str


@dataclass
class ScratchTarget:
    path: Path
    kind: str
    mounted: bool = False


@dataclass
class Scratch:
    root: Path
    targets: list[ScratchTarget]

    def cleanup(self, umount_executable: Path) -> None:
        failures = []
        for target in reversed(self.targets):
            if not target.mounted:
                continue
            status, _, stderr = _run_bounded(
                [str(umount_executable), "--", str(target.path)]
            )
            if status:
                failures.append(
                    f"could not unmount {target.path}: {stderr.decode(errors='replace')}"
                )
            else:
                target.mounted = False
        if failures:
            raise LaunchError(
                "source mount cleanup failed; scratch path retained: "
                + "; ".join(failures)
            )
        mountinfo = _read_text_limited(
            Path("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo"
        )
        mounts = _parse_mountinfo(mountinfo)
        for target in self.targets:
            point = _parts(str(target.path))
            if any(_is_at_or_below(mount.point, point) for mount in mounts.values()):
                raise LaunchError(
                    f"scratch target still has a mount; retained {target.path}"
                )
        for target in reversed(self.targets):
            try:
                if target.kind == "directory":
                    target.path.rmdir()
                else:
                    target.path.unlink()
            except FileNotFoundError:
                continue
            except OSError as error:
                raise LaunchError(
                    f"scratch target was not empty after unmount; retained {target.path}: {error}"
                ) from error
        try:
            self.root.rmdir()
        except OSError as error:
            raise LaunchError(
                f"scratch directory was not empty after unmount; retained {self.root}: {error}"
            ) from error


def _read_text_limited(
    path: Path, maximum: int, label: str, *, private: bool = False
) -> str:
    content = _read_bytes_limited(path, maximum, label, private=private)
    try:
        return content.decode("utf-8", errors="strict")
    except UnicodeDecodeError as error:
        raise LaunchError(f"{label} is not valid UTF-8") from error


def _read_bytes_limited(
    path: Path, maximum: int, label: str, *, private: bool = False, stable: bool = False
) -> bytes:
    try:
        fd = os.open(
            path,
            os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW | os.O_NONBLOCK,
        )
    except OSError as error:
        raise LaunchError(f"could not open {label}: {error}") from error
    try:
        metadata = os.fstat(fd)
        if not stat.S_ISREG(metadata.st_mode):
            raise LaunchError(f"{label} is not a regular file")
        if private and (
            metadata.st_uid != os.geteuid() or stat.S_IMODE(metadata.st_mode) & 0o077
        ):
            raise LaunchError(f"{label} must be caller-owned and private")
        if stable and metadata.st_size > maximum:
            raise LaunchError(f"{label} exceeds its {maximum}-byte limit")
        content = bytearray()
        while len(content) <= maximum:
            chunk = os.read(fd, min(64 * 1024, maximum + 1 - len(content)))
            if not chunk:
                break
            content.extend(chunk)
        if len(content) > maximum:
            raise LaunchError(f"{label} exceeds its {maximum}-byte limit")
        if stable:
            after = os.fstat(fd)
            if (
                len(content) != metadata.st_size
                or after.st_size != metadata.st_size
                or after.st_mtime_ns != metadata.st_mtime_ns
                or after.st_ctime_ns != metadata.st_ctime_ns
            ):
                raise LaunchError(f"{label} changed while being read")
        return bytes(content)
    finally:
        os.close(fd)


def _decode_mount_field(value: str) -> str:
    supported = {"040": " ", "011": "\t", "012": "\n", "134": "\\"}
    output = bytearray()
    index = 0
    encoded = value.encode("utf-8", errors="strict")
    while index < len(encoded):
        if encoded[index : index + 1] == b"\\":
            if index + 3 >= len(encoded):
                raise LaunchError("mountinfo contains a truncated escape")
            octal = encoded[index + 1 : index + 4].decode("ascii", errors="strict")
            if octal not in supported:
                raise LaunchError("mountinfo contains an invalid escape")
            output.extend(supported[octal].encode("utf-8"))
            index += 4
        else:
            output.append(encoded[index])
            index += 1
    try:
        return output.decode("utf-8", errors="strict")
    except UnicodeDecodeError as error:
        raise LaunchError("mountinfo path is not valid UTF-8") from error


def _parts(path: str) -> tuple[str, ...]:
    value = Path(path)
    if not value.is_absolute() or ".." in value.parts:
        raise LaunchError(f"path is not a normalized absolute path: {path!r}")
    return tuple(part for part in value.parts if part != "/")


def _is_at_or_below(path: tuple[str, ...], root: tuple[str, ...]) -> bool:
    return len(path) >= len(root) and path[: len(root)] == root


def _parse_mountinfo(contents: str) -> dict[int, Mount]:
    mounts: dict[int, Mount] = {}
    for line_number, line in enumerate(contents.splitlines(), start=1):
        if not line:
            raise LaunchError(f"mountinfo has a blank record at line {line_number}")
        halves = line.split(" - ")
        if len(halves) != 2:
            raise LaunchError(f"mountinfo record {line_number} is malformed")
        before = halves[0].split()
        after = halves[1].split()
        if len(before) < 6 or len(after) < 3:
            raise LaunchError(f"mountinfo record {line_number} is incomplete")
        try:
            mount_id = int(before[0])
            parent_id = int(before[1])
            major, minor = before[2].split(":", maxsplit=1)
            if (
                mount_id <= 0
                or parent_id <= 0
                or not major.isdecimal()
                or not minor.isdecimal()
            ):
                raise ValueError
        except ValueError as error:
            raise LaunchError("mountinfo contains an invalid ID or device") from error
        if mount_id in mounts:
            raise LaunchError("mountinfo contains a duplicate mount ID")
        raw_root = _decode_mount_field(before[3])
        filesystem = after[0]
        if raw_root.startswith("/"):
            root = _parts(raw_root)
        elif filesystem == "nsfs":
            root = None
        else:
            raise LaunchError(f"mountinfo root is not absolute at line {line_number}")
        point = _parts(_decode_mount_field(before[4]))
        mounts[mount_id] = Mount(
            mount_id,
            parent_id,
            f"{major}:{minor}",
            root,
            point,
            filesystem,
            tuple(before[6:]),
        )
    if not mounts:
        raise LaunchError("mountinfo is empty")

    by_id = mounts
    roots = [mount for mount in mounts.values() if not mount.point]
    if len(roots) != 1:
        raise LaunchError("mountinfo must contain exactly one namespace root")
    namespace_root = roots[0]
    if namespace_root.parent_id in by_id:
        raise LaunchError("namespace root has a parent inside its mount table")
    for mount in mounts.values():
        if mount.mount_id == namespace_root.mount_id:
            continue
        parent = by_id.get(mount.parent_id)
        if parent is None:
            raise LaunchError(f"mount {mount.mount_id} has a missing parent")
        if parent.mount_id == mount.mount_id or parent.point == mount.point:
            raise LaunchError("mount parent cycle or stacked mountpoint is unsupported")
        if not _is_at_or_below(mount.point, parent.point):
            raise LaunchError(f"mount {mount.mount_id} escapes its parent mountpoint")
        seen = {mount.mount_id}
        current = parent
        while current.mount_id != namespace_root.mount_id:
            if current.mount_id in seen:
                raise LaunchError("mount parent graph contains a cycle")
            seen.add(current.mount_id)
            current = by_id.get(current.parent_id)
            if current is None:
                raise LaunchError("mount parent graph does not reach namespace root")
    return mounts


def _assert_private_propagation(contents: str) -> None:
    mounts = _parse_mountinfo(contents)
    shared = [
        mount.mount_id
        for mount in mounts.values()
        if any(
            field.startswith(("shared:", "master:", "propagate_from:"))
            for field in mount.optional_fields
        )
    ]
    if shared:
        raise LaunchError(
            "mount namespace still has shared propagation relationships: "
            + ", ".join(map(str, shared[:8]))
        )


def _validate_original_sources(sources: dict[str, Source], mountinfo: str) -> None:
    mounts = _parse_mountinfo(mountinfo)
    for source in sources.values():
        mount = mounts.get(source.mount_id)
        if mount is None or mount.device != source.device:
            raise LaunchError(
                f"{source.label} original mount record disagrees with its descriptor"
            )
        if mount.filesystem not in {"ext4", "xfs"}:
            raise LaunchError(
                f"{source.label} original filesystem is unsupported: {mount.filesystem}"
            )
        if mount.root is None:
            raise LaunchError(f"{source.label} has an opaque original mount root")
        if not _is_at_or_below(source.path, mount.point):
            raise LaunchError(f"{source.label} original path escapes its mountpoint")
        if any(
            candidate.mount_id != mount.mount_id and candidate.point == mount.point
            for candidate in mounts.values()
        ):
            raise LaunchError(f"{source.label} original path has a stacked mount")
        if source.kind == "directory":
            for candidate in mounts.values():
                if candidate.mount_id != mount.mount_id and _is_at_or_below(
                    candidate.point, source.path
                ):
                    raise LaunchError(
                        f"{source.label} contains original nested or shadowing mount "
                        f"{candidate.mount_id} at {candidate.point!r}"
                    )


def _descriptor_mount_id(fd: int) -> int:
    records = [
        line.partition(":")[2].strip()
        for line in Path(f"/proc/self/fdinfo/{fd}")
        .read_text(encoding="ascii")
        .splitlines()
        if line.partition(":")[0] == "mnt_id"
    ]
    if len(records) != 1 or not records[0].isdecimal() or int(records[0]) <= 0:
        raise LaunchError(f"descriptor {fd} has an absent or ambiguous mount ID")
    return int(records[0])


def _open_source(label: str, path: Path, kind: str) -> Source:
    if not path.is_absolute():
        raise LaunchError(f"{label} path must be absolute")
    try:
        resolved = path.resolve(strict=True)
    except OSError as error:
        raise LaunchError(f"{label} path does not resolve: {error}") from error
    if resolved != path:
        raise LaunchError(f"{label} path contains a symlink or noncanonical component")
    flags = os.O_PATH | os.O_CLOEXEC
    fd = os.open(path, flags)
    try:
        metadata = os.fstat(fd)
        if kind == "directory" and not stat.S_ISDIR(metadata.st_mode):
            raise LaunchError(f"{label} is not a directory")
        if kind == "file" and not stat.S_ISREG(metadata.st_mode):
            raise LaunchError(f"{label} is not a regular file")
        proc_path = os.readlink(f"/proc/self/fd/{fd}")
        if proc_path.endswith(" (deleted)") or Path(proc_path) != path:
            raise LaunchError(f"{label} descriptor does not name its configured path")
        device = f"{os.major(metadata.st_dev)}:{os.minor(metadata.st_dev)}"
        mount_id = _descriptor_mount_id(fd)
        identity = (metadata.st_dev, metadata.st_ino, stat.S_IFMT(metadata.st_mode))
        return Source(
            label, fd, identity, mount_id, device, _parts(proc_path), None, kind
        )
    except BaseException:
        os.close(fd)
        raise


def _prepare_tmpfs_scratch(mount_executable: Path) -> None:
    scratch_mountpoint = Path("/tmp")
    try:
        metadata = scratch_mountpoint.lstat()
    except OSError as error:
        raise LaunchError(
            f"private scratch mountpoint is unavailable: {error}"
        ) from error
    if not stat.S_ISDIR(metadata.st_mode):
        raise LaunchError("private scratch mountpoint must be a real directory")
    before = _read_text_limited(
        Path("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo"
    )
    if any(mount.point == ("tmp",) for mount in _parse_mountinfo(before).values()):
        raise LaunchError("private scratch layout requires /tmp not to be a mountpoint")
    status, _, stderr = _run_bounded(
        [
            str(mount_executable),
            "-t",
            "tmpfs",
            "-o",
            "mode=1777,nosuid,nodev",
            "tmpfs",
            "/tmp",
        ]
    )
    if status:
        raise LaunchError(
            f"could not prepare private tmpfs scratch: {stderr.decode(errors='replace')}"
        )
    after = _read_text_limited(
        Path("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo"
    )
    _assert_private_propagation(after)
    tmp_mounts = [
        mount for mount in _parse_mountinfo(after).values() if mount.point == ("tmp",)
    ]
    if len(tmp_mounts) != 1 or tmp_mounts[0].filesystem != "tmpfs":
        raise LaunchError("private scratch mount is not exactly one tmpfs at /tmp")


def _capture_topology(
    paths: dict[str, tuple[Path, str]],
    mount_executable: Path,
    umount_executable: Path,
) -> tuple[dict[str, Source], str, Scratch]:
    original: dict[str, Source] = {}
    bound: dict[str, Source] = {}
    scratch_root = Path(tempfile.mkdtemp(prefix="sot-public-source-fds-", dir="/tmp"))
    scratch = Scratch(scratch_root, [])
    deadline = time.monotonic() + COMMAND_TIMEOUT
    try:
        for label, (path, kind) in paths.items():
            original[label] = _open_source(label, path, kind)
        original_mountinfo = _read_text_limited(
            Path("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "original mountinfo"
        )
        _validate_original_sources(original, original_mountinfo)
        for index, (label, source) in enumerate(original.items()):
            _validate_original_sources(
                original,
                _read_text_limited(
                    Path("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo"
                ),
            )
            target = scratch_root / f"source-{index:04d}"
            if source.kind == "directory":
                target.mkdir()
            else:
                target.touch()
            target_record = ScratchTarget(target, source.kind)
            scratch.targets.append(target_record)
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("source bind sequence exceeded its deadline")
            status, _, stderr = _run_bounded(
                [
                    str(mount_executable),
                    "--bind",
                    f"/proc/self/fd/{source.fd}",
                    str(target),
                ],
                timeout=remaining,
                pass_fds=(source.fd,),
            )
            if status:
                raise LaunchError(
                    f"could not bind {label} FD into validation namespace: "
                    f"{stderr.decode(errors='replace')}"
                )
            target_record.mounted = True
            bound[label] = _open_source(label, target, source.kind)
            if bound[label].identity != source.identity:
                raise LaunchError(f"bound {label} FD does not preserve source identity")
        _validate_original_sources(
            original,
            _read_text_limited(
                Path("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo"
            ),
        )
        if len({source.mount_id for source in bound.values()}) != len(bound):
            raise LaunchError("source binds did not produce unique mount IDs")
        mountinfo = _read_text_limited(
            Path("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo"
        )
        mounts = _parse_mountinfo(mountinfo)
        updated: dict[str, Source] = {}
        identities: dict[tuple[int, int, int], str] = {}
        source_rows: list[Source] = []
        namespace_root = next(mount for mount in mounts.values() if not mount.point)
        for source in bound.values():
            mount = mounts.get(source.mount_id)
            if mount is None or mount.device != source.device:
                raise LaunchError(
                    f"{source.label} mount record disagrees with its descriptor"
                )
            if mount.filesystem not in {"ext4", "xfs"}:
                raise LaunchError(
                    f"{source.label} uses unsupported filesystem {mount.filesystem!r}"
                )
            if mount.mount_id == namespace_root.mount_id:
                raise LaunchError(f"{source.label} is on the namespace root mount")
            if mount.root is None:
                raise LaunchError(
                    f"{source.label} has an opaque filesystem-relative root"
                )
            if not _is_at_or_below(source.path, mount.point):
                raise LaunchError(
                    f"{source.label} descriptor path escapes its mountpoint"
                )
            if source.identity in identities:
                raise LaunchError(
                    f"{source.label} aliases the opened object {identities[source.identity]}"
                )
            identities[source.identity] = source.label
            for previous in source_rows:
                if source.device == previous.device and (
                    mount.root is None
                    or previous.mount.root is None
                    or _is_at_or_below(mount.root, previous.mount.root)
                    or _is_at_or_below(previous.mount.root, mount.root)
                ):
                    raise LaunchError(
                        f"filesystem-relative roots overlap on device {source.device}: "
                        f"{mount.root!r} and {previous.mount.root!r}"
                    )
            validated = Source(
                source.label,
                source.fd,
                source.identity,
                source.mount_id,
                source.device,
                source.path,
                mount,
                source.kind,
            )
            source_rows.append(validated)
            updated[source.label] = validated

        for source in updated.values():
            ancestors = set()
            current = mounts[source.mount.parent_id]
            while current.mount_id != namespace_root.mount_id:
                ancestors.add(current.mount_id)
                current = mounts[current.parent_id]
            ancestors.add(namespace_root.mount_id)
            for candidate in mounts.values():
                if candidate.mount_id == source.mount_id:
                    continue
                if candidate.point == source.mount.point:
                    raise LaunchError("stacked mountpoints are unsupported")
                if _is_at_or_below(candidate.point, source.mount.point):
                    raise LaunchError(
                        f"{source.label} contains nested or shadowing mount {candidate.mount_id}"
                    )
                if (
                    _is_at_or_below(source.mount.point, candidate.point)
                    and candidate.mount_id not in ancestors
                ):
                    raise LaunchError(
                        "selected mountpoint has an unrecognized mount ancestor"
                    )
        if (
            _read_text_limited(
                Path("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo"
            )
            != mountinfo
        ):
            raise LaunchError("mount topology changed during validation")
        for source in updated.values():
            current = os.fstat(source.fd)
            current_path = os.readlink(f"/proc/self/fd/{source.fd}")
            if (
                (current.st_dev, current.st_ino, stat.S_IFMT(current.st_mode))
                != source.identity
                or _descriptor_mount_id(source.fd) != source.mount_id
                or Path(current_path) != Path(*("/", *source.path))
            ):
                raise LaunchError(
                    f"{source.label} descriptor changed during validation"
                )
        for source in original.values():
            os.close(source.fd)
        return updated, mountinfo, scratch
    except BaseException as error:
        for source in (*original.values(), *bound.values()):
            try:
                os.close(source.fd)
            except OSError:
                pass
        try:
            scratch.cleanup(umount_executable)
        except (LaunchError, OSError) as cleanup_error:
            error.add_note(f"scratch cleanup also failed: {cleanup_error}")
        raise


def _cleanup_sources(
    sources: dict[str, Source],
    scratch: Scratch,
    umount_executable: Path,
) -> None:
    for source in sources.values():
        try:
            os.close(source.fd)
        except OSError:
            pass
    scratch.cleanup(umount_executable)


def _assert_captured_topology(sources: dict[str, Source], mountinfo: str) -> None:
    if _read_text_limited(Path("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo") != mountinfo:
        raise LaunchError("mount topology changed after validation")
    for source in sources.values():
        current = os.fstat(source.fd)
        if (
            (current.st_dev, current.st_ino, stat.S_IFMT(current.st_mode)) != source.identity
            or _descriptor_mount_id(source.fd) != source.mount_id
            or os.readlink(f"/proc/self/fd/{source.fd}") != str(Path("/", *source.path))
        ):
            raise LaunchError(f"{source.label} source descriptor changed before exec")


def _namespace_identity(fd: int, expected_type: int, label: str) -> tuple[int, int]:
    if fd <= 2:
        raise LaunchError(f"{label} namespace FD must not alias standard I/O")
    try:
        namespace_type = fcntl.ioctl(fd, NS_GET_NSTYPE)
    except OSError as error:
        raise LaunchError(f"{label} descriptor is not an nsfs namespace FD") from error
    if namespace_type != expected_type:
        raise LaunchError(f"{label} descriptor has the wrong namespace type")
    metadata = os.fstat(fd)
    return metadata.st_dev, metadata.st_ino


def _namespace_owner_identity(fd: int, label: str) -> tuple[int, int]:
    owner_fd = fcntl.ioctl(fd, NS_GET_USERNS)
    try:
        if fcntl.ioctl(owner_fd, NS_GET_NSTYPE) != CLONE_NEWUSER:
            raise LaunchError(f"{label} namespace owner has the wrong type")
        metadata = os.fstat(owner_fd)
        return metadata.st_dev, metadata.st_ino
    finally:
        os.close(owner_fd)


def _uid_gid_map_matches(name: str, operator_id: int) -> bool:
    fields = _read_text_limited(Path(f"/proc/self/{name}"), 4096, name).split()
    return (
        len(fields) == 3
        and fields[0] == "0"
        and fields[1] == str(operator_id)
        and fields[2] == "1"
    )


def _assert_namespace(
    outer_mount_fd: int,
    outer_user_fd: int,
    operator_uid: int,
    operator_gid: int,
) -> None:
    if any(
        isinstance(value, bool) or not isinstance(value, int) or value < 0
        for value in (outer_mount_fd, outer_user_fd, operator_uid, operator_gid)
    ):
        raise LaunchError("namespace handoff values must be nonnegative integers")
    outer_mount = _namespace_identity(outer_mount_fd, CLONE_NEWNS, "outer mount")
    outer_user = _namespace_identity(outer_user_fd, CLONE_NEWUSER, "outer user")

    current_mount_fd = os.open("/proc/self/ns/mnt", os.O_RDONLY | os.O_CLOEXEC)
    current_user_fd = os.open("/proc/self/ns/user", os.O_RDONLY | os.O_CLOEXEC)
    try:
        current_mount = _namespace_identity(
            current_mount_fd, CLONE_NEWNS, "current mount"
        )
        current_user = _namespace_identity(
            current_user_fd, CLONE_NEWUSER, "current user"
        )
        if outer_mount == current_mount:
            raise LaunchError("helper is not running in a distinct mount namespace")
        if outer_user == current_user:
            raise LaunchError("helper is not running in a distinct user namespace")
        if _namespace_owner_identity(current_mount_fd, "current mount") != current_user:
            raise LaunchError("current mount namespace has an unexpected owner")
    finally:
        os.close(current_mount_fd)
        os.close(current_user_fd)

    if os.geteuid() != 0:
        raise LaunchError("helper is not root inside its delegated user namespace")
    if not _uid_gid_map_matches("uid_map", operator_uid):
        raise LaunchError("helper UID map does not match the broker handoff")
    if not _uid_gid_map_matches("gid_map", operator_gid):
        raise LaunchError("helper GID map does not match the broker handoff")


def _run_bounded(
    argv: list[str], *, timeout: float = COMMAND_TIMEOUT, pass_fds: tuple[int, ...] = ()
) -> tuple[int, bytes, bytes]:
    process = subprocess.Popen(
        argv,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        close_fds=True,
        pass_fds=pass_fds,
        env={"PATH": str(Path(argv[0]).parent), "LANG": "C", "LC_ALL": "C"},
    )
    captured: dict[Any, bytearray] = {}
    selector = selectors.DefaultSelector()
    try:
        for stream in (process.stdout, process.stderr):
            if stream is not None:
                captured[stream] = bytearray()
                selector.register(stream, selectors.EVENT_READ)
        deadline = time.monotonic() + timeout
        while selector.get_map():
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError(f"command exceeded {timeout:g}-second deadline")
            for key, _ in selector.select(remaining):
                stream = key.fileobj
                chunk = os.read(stream.fileno(), 64 * 1024)
                if not chunk:
                    selector.unregister(stream)
                    stream.close()
                    continue
                output = captured[stream]
                if len(output) + len(chunk) > OUTPUT_LIMIT:
                    raise LaunchError("bounded helper command exceeded output cap")
                output.extend(chunk)
        process.wait(timeout=max(0.0, deadline - time.monotonic()))
        return (
            process.returncode,
            bytes(captured[process.stdout]),
            bytes(captured[process.stderr]),
        )
    except BaseException:
        process.kill()
        try:
            process.wait(timeout=2)
        except subprocess.TimeoutExpired:
            pass
        for stream in captured:
            if not stream.closed:
                stream.close()
        raise
    finally:
        selector.close()


def _load_config(path: Path) -> dict[str, Any]:
    try:
        config = json.loads(
            _read_text_limited(path, CONFIG_LIMIT, "runtime config", private=True),
            parse_constant=lambda value: (_ for _ in ()).throw(
                ValueError(f"invalid JSON constant {value}")
            ),
            object_pairs_hook=_unique_json_object,
        )
    except (OSError, UnicodeError, ValueError, LaunchError) as error:
        raise LaunchError(
            f"could not read fixed public runtime config: {error}"
        ) from error
    expected = {
        "mount_executable",
        "umount_executable",
        "bubblewrap",
        "runtime_python",
        "basic_memory",
        "model_cache",
        "public_mirror",
        "state_root",
        "repository",
        "public_source",
        "closure_manifest",
        "closure_manifest_sha256",
        "public_generation",
        "public_manifest_sha256",
        "public_mirror_sha256",
        "state_digest",
    }
    if not isinstance(config, dict) or set(config) != expected:
        raise LaunchError("public runtime config has missing or unexpected fields")
    digest_fields = {
        "closure_manifest_sha256",
        "public_generation",
        "public_manifest_sha256",
        "public_mirror_sha256",
        "state_digest",
    }
    path_fields = expected - digest_fields
    if any(not isinstance(config[key], str) for key in path_fields):
        raise LaunchError("public runtime config path fields must be strings")
    for key in digest_fields:
        value = config[key]
        if (
            not isinstance(value, str)
            or len(value) != 64
            or any(character not in "0123456789abcdef" for character in value)
        ):
            raise LaunchError(f"public runtime config {key} must be lowercase SHA-256")
    return config


def _bound_tree_digest(root: Path | int, public_generation: str, label: str) -> str:
    """Hash a bounded, symlink-free tree under one generation domain."""
    if len(public_generation) != 64 or any(
        character not in "0123456789abcdef" for character in public_generation
    ):
        raise LaunchError("public tree generation is not a lowercase SHA-256 value")
    deadline = time.monotonic() + STATE_SECONDS
    digest = hashlib.sha256()
    digest.update(f"sot-{label.replace(' ', '-')}-v1\0".encode("ascii"))
    digest.update(bytes.fromhex(public_generation))
    root_flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
    root_fd = -1
    try:
        if isinstance(root, int):
            expected = os.fstat(root)
            root_fd = os.open(
                f"/proc/self/fd/{root}",
                os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC,
            )
            opened = os.fstat(root_fd)
            if (expected.st_dev, expected.st_ino) != (opened.st_dev, opened.st_ino):
                raise LaunchError(f"{label} source descriptor changed while opening")
        else:
            root_fd = os.open(root, root_flags)
        root_metadata = os.fstat(root_fd)
        root_mount_id = _descriptor_mount_id(root_fd)
    except OSError as error:
        if root_fd >= 0:
            os.close(root_fd)
        raise LaunchError(f"could not open {label} root: {error}") from error
    except BaseException:
        if root_fd >= 0:
            os.close(root_fd)
        raise
    entries_seen = 0
    bytes_seen = 0

    def add_path(kind: bytes, relative: bytes, metadata: os.stat_result) -> None:
        digest.update(kind)
        digest.update(len(relative).to_bytes(4, "big"))
        digest.update(relative)
        digest.update(stat.S_IMODE(metadata.st_mode).to_bytes(4, "big"))
        digest.update(metadata.st_size.to_bytes(8, "big"))

    def visit(directory_fd: int, relative_prefix: bytes, depth: int) -> None:
        nonlocal entries_seen, bytes_seen
        if depth > STATE_DEPTH_LIMIT:
            raise LaunchError(f"{label} exceeds the directory depth limit")
        names: list[bytes] = []
        try:
            with os.scandir(directory_fd) as entries:
                for entry in entries:
                    entries_seen += 1
                    if entries_seen > STATE_ENTRY_LIMIT:
                        raise LaunchError(f"{label} exceeds the entry limit")
                    name = os.fsencode(entry.name)
                    if not name or b"/" in name or name in (b".", b".."):
                        raise LaunchError(f"{label} contains an invalid filename")
                    names.append(name)
        except OSError as error:
            raise LaunchError(f"could not enumerate {label}: {error}") from error
        for name in sorted(names):
            if time.monotonic() >= deadline:
                raise LaunchError(f"{label} digest exceeded its time limit")
            relative = name if not relative_prefix else relative_prefix + b"/" + name
            try:
                before = os.stat(name, dir_fd=directory_fd, follow_symlinks=False)
            except OSError as error:
                raise LaunchError(f"could not stat {label} entry: {error}") from error
            if stat.S_ISDIR(before.st_mode):
                flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
                try:
                    child_fd = os.open(name, flags, dir_fd=directory_fd)
                except OSError as error:
                    raise LaunchError(
                        f"could not open {label} directory: {error}"
                    ) from error
                try:
                    current = os.fstat(child_fd)
                    if (
                        (before.st_dev, before.st_ino, before.st_mode)
                        != (current.st_dev, current.st_ino, current.st_mode)
                        or current.st_dev != root_metadata.st_dev
                        or _descriptor_mount_id(child_fd) != root_mount_id
                    ):
                        raise LaunchError(f"{label} topology changed while hashing")
                    add_path(b"D", relative, current)
                    visit(child_fd, relative, depth + 1)
                    after_directory = os.fstat(child_fd)
                    if (
                        current.st_dev,
                        current.st_ino,
                        current.st_mode,
                        current.st_mtime_ns,
                        current.st_ctime_ns,
                    ) != (
                        after_directory.st_dev,
                        after_directory.st_ino,
                        after_directory.st_mode,
                        after_directory.st_mtime_ns,
                        after_directory.st_ctime_ns,
                    ):
                        raise LaunchError(f"{label} directory changed while hashing")
                finally:
                    os.close(child_fd)
                continue
            if not stat.S_ISREG(before.st_mode) or before.st_nlink != 1:
                raise LaunchError(f"{label} contains a non-regular or linked file")
            flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK
            try:
                file_fd = os.open(name, flags, dir_fd=directory_fd)
            except OSError as error:
                raise LaunchError(f"could not open {label} file: {error}") from error
            try:
                current = os.fstat(file_fd)
                if (
                    (before.st_dev, before.st_ino, before.st_mode, before.st_nlink)
                    != (
                        current.st_dev,
                        current.st_ino,
                        current.st_mode,
                        current.st_nlink,
                    )
                    or current.st_dev != root_metadata.st_dev
                    or _descriptor_mount_id(file_fd) != root_mount_id
                ):
                    raise LaunchError(f"{label} file changed while hashing")
                add_path(b"F", relative, current)
                read_bytes = 0
                while True:
                    if time.monotonic() >= deadline:
                        raise LaunchError(f"{label} digest exceeded its time limit")
                    chunk = os.read(
                        file_fd, min(64 * 1024, STATE_BYTE_LIMIT + 1 - bytes_seen)
                    )
                    if not chunk:
                        break
                    read_bytes += len(chunk)
                    bytes_seen += len(chunk)
                    if bytes_seen > STATE_BYTE_LIMIT:
                        raise LaunchError(f"{label} exceeds the byte limit")
                    digest.update(chunk)
                after = os.fstat(file_fd)
                if read_bytes != current.st_size or (
                    current.st_dev,
                    current.st_ino,
                    current.st_size,
                    current.st_mtime_ns,
                    current.st_ctime_ns,
                ) != (
                    after.st_dev,
                    after.st_ino,
                    after.st_size,
                    after.st_mtime_ns,
                    after.st_ctime_ns,
                ):
                    raise LaunchError(f"{label} file changed while hashing")
            finally:
                os.close(file_fd)

    try:
        visit(root_fd, b"", 0)
        root_after = os.fstat(root_fd)
        if (
            root_metadata.st_dev,
            root_metadata.st_ino,
            root_metadata.st_mtime_ns,
            root_metadata.st_ctime_ns,
        ) != (
            root_after.st_dev,
            root_after.st_ino,
            root_after.st_mtime_ns,
            root_after.st_ctime_ns,
        ):
            raise LaunchError(f"{label} root changed while hashing")
        return digest.hexdigest()
    finally:
        os.close(root_fd)


def _generation_from_manifest(manifest_digest: str) -> str:
    if len(manifest_digest) != 64 or any(
        character not in "0123456789abcdef" for character in manifest_digest
    ):
        raise LaunchError("public manifest digest is not a lowercase SHA-256 value")
    return hashlib.sha256(
        b"sot-public-generation-v1\0" + bytes.fromhex(manifest_digest)
    ).hexdigest()


def _read_state_receipt(state_root: Path) -> dict[str, Any]:
    path = state_root / "sot-public-state.json"
    try:
        raw = _read_text_limited(path, 4096, "public state receipt", private=True)
        document = json.loads(
            raw,
            object_pairs_hook=_unique_json_object,
            parse_constant=lambda value: (_ for _ in ()).throw(
                ValueError(f"invalid JSON constant {value}")
            ),
        )
    except (OSError, UnicodeError, ValueError, LaunchError) as error:
        raise LaunchError(
            f"could not read generation-bound state receipt: {error}"
        ) from error
    expected = {
        "schema": "sot-basic-memory-state-v2",
        "closure_manifest_sha256": "",
        "public_generation": "",
        "public_manifest_sha256": "",
        "public_mirror_sha256": "",
        "project": "sot-public",
        "project_root": "/workspace",
        "config_dir": "/state/config",
        "home": "/state/home",
    }
    if not isinstance(document, dict) or set(document) != set(expected):
        raise LaunchError("generation-bound state receipt has an invalid shape")
    for field, value in expected.items():
        if value and document.get(field) != value:
            raise LaunchError(f"generation-bound state receipt has invalid {field}")
    for field in (
        "closure_manifest_sha256",
        "public_generation",
        "public_manifest_sha256",
        "public_mirror_sha256",
    ):
        value = document.get(field)
        if (
            not isinstance(value, str)
            or len(value) != 64
            or any(character not in "0123456789abcdef" for character in value)
        ):
            raise LaunchError(f"generation-bound state receipt has invalid {field}")
    if (
        json.dumps(document, ensure_ascii=True, sort_keys=True, separators=(",", ":"))
        + "\n"
        != raw
    ):
        raise LaunchError("generation-bound state receipt is not canonical JSON")
    return document


def _unique_json_object(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON field {key!r}")
        result[key] = value
    return result


def _path(config: dict[str, Any], key: str) -> Path:
    value = config[key]
    if not isinstance(value, str) or not Path(value).is_absolute():
        raise LaunchError(f"configured {key} path must be an absolute string")
    path = Path(value)
    try:
        resolved = path.resolve(strict=True)
    except OSError as error:
        raise LaunchError(f"configured {key} path does not resolve: {error}") from error
    if resolved != path:
        raise LaunchError(f"configured {key} path is not canonical")
    return path


def _read_closure_manifest(path: Path) -> bytes:
    return _read_bytes_limited(
        path, CLOSURE_MANIFEST_LIMIT, "explicit Nix closure manifest", stable=True
    )


def _closure(
    path: Path, roots: tuple[Path, ...], *, expected_sha256: str | None = None
) -> tuple[tuple[Path, ...], str]:
    manifest = _read_closure_manifest(path)
    digest = hashlib.sha256(manifest).hexdigest()
    if expected_sha256 is not None and digest != expected_sha256:
        raise LaunchError("Nix closure manifest changed after Basic Memory index preparation")
    try:
        declared = tuple(
            sorted(
                Path(line)
                for line in manifest.decode("utf-8", errors="strict").splitlines()
                if line
            )
        )
    except UnicodeError as error:
        raise LaunchError(
            f"could not decode explicit Nix closure manifest: {error}"
        ) from error
    if not declared:
        raise LaunchError("explicit Nix closure manifest is empty")
    if len(set(declared)) != len(declared):
        raise LaunchError("Nix closure contains duplicate paths")
    if not set(roots).issubset(set(declared)):
        raise LaunchError("explicit Nix closure omits a runtime or model root")
    for root in declared:
        if not root.is_absolute() or root.parent != STORE:
            raise LaunchError(f"closure member is not a direct Nix store child: {root}")
        metadata = os.lstat(root)
        if stat.S_ISLNK(metadata.st_mode):
            raise LaunchError(f"closure member root must not be a symlink: {root}")
        if not (stat.S_ISDIR(metadata.st_mode) or stat.S_ISREG(metadata.st_mode)):
            raise LaunchError(f"closure member has unsupported type: {root}")
    return declared, digest


def _store_root(path: Path, store: Path = STORE) -> Path:
    resolved = path.resolve(strict=True)
    for candidate in (resolved, *resolved.parents):
        if candidate.parent == store:
            return candidate
    raise LaunchError(f"runtime path is not within a direct Nix store root: {path}")


def _check_closure_links(closure: tuple[Path, ...], *, store: Path = STORE) -> None:
    roots = set(closure)
    deadline = time.monotonic() + MAX_CLOSURE_SECONDS
    entries_seen = 0

    def inside_or_prefix(path: Path) -> bool:
        return (
            path == store
            or store.parts[: len(path.parts)] == path.parts
            or inside_root(path)
        )

    def inside_root(path: Path) -> bool:
        return any(
            len(path.parts) >= len(root.parts)
            and path.parts[: len(root.parts)] == root.parts
            for root in roots
        )

    def validate_link(path: Path) -> None:
        try:
            resolved = path.resolve(strict=True)
        except OSError as error:
            raise LaunchError(f"closure symlink does not resolve: {path}") from error
        if not inside_root(resolved):
            raise LaunchError(
                f"closure symlink resolves outside listed roots: {path} -> {resolved}"
            )
        # Check every traversed component so a link cannot escape the set of
        # listed store roots and later re-enter one before its final target.
        prefix = Path(path.anchor)
        pending = list(path.parts[1:])
        symlink_hops = 0
        while pending:
            part = pending.pop(0)
            candidate = prefix / part
            if part == "..":
                if not prefix.is_dir():
                    raise LaunchError(
                        f"closure path traverses through a non-directory: {prefix}"
                    )
                prefix = prefix.parent
            else:
                try:
                    info = candidate.lstat()
                except OSError as error:
                    raise LaunchError(
                        f"closure path component is missing: {candidate}"
                    ) from error
                if stat.S_ISLNK(info.st_mode):
                    if not inside_or_prefix(candidate):
                        raise LaunchError(
                            f"closure symlink hop is outside listed roots: {candidate}"
                        )
                    symlink_hops += 1
                    if symlink_hops > 40:
                        raise LaunchError(f"closure symlink chain is too long: {path}")
                    target = Path(os.readlink(candidate))
                    if target.is_absolute():
                        prefix = Path(target.anchor)
                        pending = list(target.parts[1:]) + pending
                    else:
                        pending = list(target.parts) + pending
                else:
                    prefix = candidate
                    if pending and not stat.S_ISDIR(info.st_mode):
                        raise LaunchError(
                            f"closure path component is not a directory: {candidate}"
                        )
            if not inside_or_prefix(prefix):
                raise LaunchError(f"closure traversal leaves listed roots at {prefix}")
        if prefix != resolved:
            raise LaunchError(
                f"closure path resolution disagrees: {prefix} != {resolved}"
            )

    for root in closure:
        try:
            root_metadata = root.lstat()
        except OSError as error:
            raise LaunchError(
                f"could not inspect closure root {root}: {error}"
            ) from error
        entries_seen += 1
        if entries_seen > CLOSURE_ENTRY_LIMIT:
            raise LaunchError("enumerated Nix closure exceeds its entry limit")
        if time.monotonic() > deadline:
            raise LaunchError("enumerated Nix closure traversal exceeded its deadline")
        if stat.S_ISLNK(root_metadata.st_mode):
            raise LaunchError(f"closure root is a symlink: {root}")
        if not stat.S_ISDIR(root_metadata.st_mode):
            continue
        try:
            iterators = [(root, os.scandir(root))]
        except OSError as error:
            raise LaunchError(
                f"could not traverse closure root {root}: {error}"
            ) from error
        try:
            while iterators:
                current, entries = iterators[-1]
                try:
                    entry = next(entries)
                except StopIteration:
                    entries.close()
                    iterators.pop()
                    continue
                except OSError as error:
                    raise LaunchError(
                        f"could not traverse closure directory {current}: {error}"
                    ) from error
                entries_seen += 1
                if entries_seen > CLOSURE_ENTRY_LIMIT:
                    raise LaunchError("enumerated Nix closure exceeds its entry limit")
                if time.monotonic() > deadline:
                    raise LaunchError(
                        "enumerated Nix closure traversal exceeded its deadline"
                    )
                child = Path(entry.path)
                try:
                    metadata = entry.stat(follow_symlinks=False)
                except OSError as error:
                    raise LaunchError(
                        f"could not inspect closure entry {child}: {error}"
                    ) from error
                if stat.S_ISLNK(metadata.st_mode):
                    validate_link(child)
                elif stat.S_ISDIR(metadata.st_mode):
                    try:
                        iterators.append((child, os.scandir(child)))
                    except OSError as error:
                        raise LaunchError(
                            f"could not traverse closure directory {child}: {error}"
                        ) from error
        finally:
            for _, entries in reversed(iterators):
                entries.close()


def _validate(
    config: dict[str, Any],
) -> tuple[
    dict[str, Source],
    list[str],
    str,
    dict[str, tuple[int, int, int]],
    Scratch,
]:
    values = {
        key: _path(config, key)
        for key in config
        if key
        not in {
            "outer_mount_namespace_fd",
            "closure_manifest_sha256",
            "public_generation",
            "public_manifest_sha256",
            "public_mirror_sha256",
            "state_digest",
        }
    }
    for key in (
        "bubblewrap",
        "runtime_python",
        "basic_memory",
        "mount_executable",
        "umount_executable",
    ):
        if not values[key].is_file() or not os.access(values[key], os.X_OK):
            raise LaunchError(f"configured {key} is not an executable regular file")
    model_info = os.stat(values["model_cache"])
    if not stat.S_ISDIR(model_info.st_mode):
        raise LaunchError("offline model cache must be a directory")
    for key in ("public_mirror", "state_root", "repository", "public_source"):
        if not values[key].is_dir():
            raise LaunchError(f"configured {key} is not a directory")
    state_info = os.stat(values["state_root"])
    if state_info.st_uid != os.geteuid() or stat.S_IMODE(state_info.st_mode) & 0o077:
        raise LaunchError(
            "dedicated public state root must be caller-owned and private"
        )
    if config["public_generation"] != _generation_from_manifest(
        config["public_manifest_sha256"]
    ):
        raise LaunchError(
            "public generation does not match the verified manifest digest"
        )
    receipt = _read_state_receipt(values["state_root"])
    expected_receipt = {
        "public_generation": config["public_generation"],
        "public_manifest_sha256": config["public_manifest_sha256"],
        "public_mirror_sha256": config["public_mirror_sha256"],
    }
    if any(receipt.get(key) != value for key, value in expected_receipt.items()):
        raise LaunchError(
            "dedicated state receipt belongs to a different public generation"
        )
    if receipt["closure_manifest_sha256"] != config["closure_manifest_sha256"]:
        raise LaunchError("dedicated state receipt does not match the expected Nix closure manifest")
    mirror_digest = _bound_tree_digest(
        values["public_mirror"], config["public_generation"], "public mirror"
    )
    if mirror_digest != config["public_mirror_sha256"]:
        raise LaunchError("public mirror changed after Basic Memory index preparation")
    actual_state_digest = _bound_tree_digest(
        values["state_root"], config["public_generation"], "dedicated state"
    )
    if actual_state_digest != config["state_digest"]:
        raise LaunchError("dedicated Basic Memory state is stale or tampered")

    roots = tuple(
        sorted(
            {
                _store_root(values[key])
                for key in (
                    "runtime_python",
                    "basic_memory",
                    "bubblewrap",
                    "model_cache",
                )
            }
        )
    )
    closure, _ = _closure(
        values["closure_manifest"], roots, expected_sha256=config["closure_manifest_sha256"]
    )
    if _store_root(values["runtime_python"]) not in closure:
        raise LaunchError("runtime Python root is absent from enumerated closure")
    if _store_root(values["basic_memory"]) not in closure:
        raise LaunchError("Basic Memory root is absent from enumerated closure")
    if _store_root(values["bubblewrap"]) not in closure:
        raise LaunchError("Bubblewrap root is absent from enumerated closure")
    if _store_root(values["model_cache"]) not in closure:
        raise LaunchError("offline model root is absent from enumerated closure")
    _check_closure_links(closure)
    if values["basic_memory"].name != "basic-memory":
        raise LaunchError("Basic Memory executable selection is invalid")

    paths: dict[str, tuple[Path, str]] = {
        "repository": (values["repository"], "directory"),
        "public source": (values["public_source"], "directory"),
        "public mirror": (values["public_mirror"], "directory"),
        "dedicated state": (values["state_root"], "directory"),
    }
    for path in closure:
        paths[f"closure {path.name}"] = (
            path,
            "directory" if path.is_dir() else "file",
        )
    sources, mountinfo, scratch = _capture_topology(
        paths, values["mount_executable"], values["umount_executable"]
    )
    try:
        closure_sources = {path: sources[f"closure {path.name}"] for path in closure}
        executable_identities: dict[str, tuple[int, int, int]] = {}
        for key in ("basic_memory", "bubblewrap", "runtime_python"):
            executable = values[key]
            root = _store_root(executable)
            root_source = closure_sources.get(root)
            if root_source is None or not executable.is_relative_to(root):
                raise LaunchError(
                    f"configured {key} is outside its validated closure root"
                )
            relative = executable.relative_to(root)
            fd = os.open(
                f"/proc/self/fd/{root_source.fd}/{relative}",
                os.O_RDONLY | os.O_CLOEXEC,
            )
            try:
                metadata = os.fstat(fd)
                if not stat.S_ISREG(metadata.st_mode) or not metadata.st_mode & 0o111:
                    raise LaunchError(
                        f"configured {key} is not an executable regular file"
                    )
                if _descriptor_mount_id(fd) != root_source.mount_id:
                    raise LaunchError(
                        f"configured {key} crossed an unvalidated mount boundary"
                    )
                executable_identities[key] = (
                    metadata.st_dev,
                    metadata.st_ino,
                    stat.S_IFMT(metadata.st_mode),
                )
            finally:
                os.close(fd)
        for key in ("model_cache",):
            if _store_root(values[key]) not in closure_sources:
                raise LaunchError(
                    f"configured {key} is outside its validated closure root"
                )
        return (
            sources,
            [str(path) for path in closure],
            mountinfo,
            executable_identities,
            scratch,
        )
    except BaseException:
        _cleanup_sources(sources, scratch, values["umount_executable"])
        raise


def _fixed_bwrap_argv(
    config: dict[str, Any],
    sources: dict[str, Source],
    closure: list[str],
    *,
    preparation_command: tuple[str, ...] | None = None,
) -> list[str]:
    bubblewrap = str(_path(config, "bubblewrap"))
    args = [
        bubblewrap,
        "--die-with-parent",
        "--unshare-net",
        "--unshare-pid",
        "--new-session",
        "--dir",
        "/nix",
        "--dir",
        "/nix/store",
    ]
    mirror_option = "--ro-bind-fd" if preparation_command is None else "--bind-fd"
    for label, destination, option in (
        ("public mirror", "/workspace", mirror_option),
        ("dedicated state", "/state", "--bind-fd"),
    ):
        args.extend((option, str(sources[label].fd), destination))
    for path in closure:
        root = Path(path)
        args.extend(
            ("--ro-bind-fd", str(sources[f"closure {root.name}"].fd), str(root))
        )
    args.extend(
        (
            "--tmpfs",
            "/tmp",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--chdir",
            "/",
            "--clearenv",
            "--setenv",
            "PATH",
            str(Path(config["runtime_python"]).parent),
            "--setenv",
            "HOME",
            "/state/home",
            "--setenv",
            "BASIC_MEMORY_CONFIG_DIR",
            "/state/config",
            "--setenv",
            "BASIC_MEMORY_FORCE_LOCAL",
            "true",
            "--setenv",
            "BASIC_MEMORY_CLOUD_MODE",
            "0",
            "--setenv",
            "BASIC_MEMORY_AUTO_UPDATE",
            "false",
            "--setenv",
            "XDG_CACHE_HOME",
            "/state/cache",
            "--setenv",
            "FASTEMBED_CACHE_PATH",
            str(config["model_cache"]),
            "--setenv",
            "HF_HUB_OFFLINE",
            "1",
            "--setenv",
            "TRANSFORMERS_OFFLINE",
            "1",
            "--setenv",
            "TOKENIZERS_PARALLELISM",
            "false",
            "--setenv",
            "PYTHONDONTWRITEBYTECODE",
            "1",
        )
    )
    if preparation_command is None:
        args.extend(("--setenv", "PYTHONWARNINGS", "error"))
        command = ("mcp", "--transport", "stdio", "--project", PROJECT)
    else:
        command = preparation_command
    args.extend(("--", str(config["basic_memory"])))
    args.extend(command)
    if "--ro-bind" in args or "--bind" in args:
        raise LaunchError("fixed public launch unexpectedly uses path-based binds")
    return args


def _open_checked_executable(
    config: dict[str, Any],
    key: str,
    sources: dict[str, Source],
    expected_identity: tuple[int, int, int] | None = None,
) -> int:
    executable = _path(config, key)
    root = _store_root(executable)
    root_source = sources.get(f"closure {root.name}")
    if root_source is None or not executable.is_relative_to(root):
        raise LaunchError(f"configured {key} is outside its validated closure root")
    relative = executable.relative_to(root)
    fd = os.open(
        f"/proc/self/fd/{root_source.fd}/{relative}",
        os.O_RDONLY | os.O_CLOEXEC,
    )
    try:
        metadata = os.fstat(fd)
        identity = (metadata.st_dev, metadata.st_ino, stat.S_IFMT(metadata.st_mode))
        if (
            not stat.S_ISREG(metadata.st_mode)
            or not metadata.st_mode & 0o111
            or (expected_identity is not None and identity != expected_identity)
            or _descriptor_mount_id(fd) != root_source.mount_id
        ):
            raise LaunchError(f"configured {key} executable changed before exec")
        return fd
    except BaseException:
        os.close(fd)
        raise


def launch(
    config_path: Path,
    outer_mount_fd: int,
    outer_user_fd: int,
    operator_uid: int,
    operator_gid: int,
) -> None:
    config = _load_config(config_path)
    sources: dict[str, Source] | None = None
    scratch: Scratch | None = None
    mount_executable = _path(config, "mount_executable")
    primary_error: BaseException | None = None
    execution_fd: int | None = None
    try:
        _assert_namespace(outer_mount_fd, outer_user_fd, operator_uid, operator_gid)
        status, _, stderr = _run_bounded(
            [str(mount_executable), "--make-rprivate", "/"]
        )
        if status:
            raise LaunchError(
                f"mount propagation setup failed: {stderr.decode(errors='replace')}"
            )
        _assert_private_propagation(
            _read_text_limited(
                Path("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo"
            )
        )
        _prepare_tmpfs_scratch(mount_executable)
        sources, closure, mountinfo, executable_identities, scratch = _validate(config)
        argv = _fixed_bwrap_argv(config, sources, closure)
        _assert_captured_topology(sources, mountinfo)
        operand_labels = {
            "public mirror",
            "dedicated state",
            *(f"closure {Path(path).name}" for path in closure),
        }
        allowed_fds = {
            source.fd for label, source in sources.items() if label in operand_labels
        }
        if threading.active_count() != 1:
            raise LaunchError("descriptor handoff requires a single-threaded helper")
        fd_directory = os.open(
            "/proc/self/fd", os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC
        )
        try:
            for name in os.listdir(fd_directory):
                try:
                    fd = int(name)
                except ValueError:
                    continue
                if fd <= 2 or fd == fd_directory or fd in allowed_fds:
                    continue
                try:
                    os.set_inheritable(fd, False)
                except OSError as error:
                    if error.errno != errno.EBADF:
                        raise
        finally:
            os.close(fd_directory)
        for label, source in sources.items():
            os.set_inheritable(source.fd, label in operand_labels)
        os.set_inheritable(outer_mount_fd, False)
        os.set_inheritable(outer_user_fd, False)
        if (
            _read_text_limited(
                Path("/proc/self/mountinfo"), MOUNTINFO_LIMIT, "mountinfo"
            )
            != mountinfo
        ):
            raise LaunchError("mount topology changed immediately before exec")
        for source in sources.values():
            current = os.fstat(source.fd)
            if (
                current.st_dev,
                current.st_ino,
                stat.S_IFMT(current.st_mode),
            ) != source.identity or _descriptor_mount_id(source.fd) != source.mount_id:
                raise LaunchError(f"{source.label} source FD was replaced before exec")
        for key, identity in executable_identities.items():
            checked_fd = _open_checked_executable(config, key, sources, identity)
            if key == "bubblewrap":
                execution_fd = checked_fd
            else:
                os.close(checked_fd)
        if execution_fd is None:
            raise LaunchError("validated Bubblewrap executable FD is absent")
        # Rehash through the held source descriptors immediately before exec;
        # this verifies the same roots captured by the mount plan rather than
        # reopening caller-selected pathnames.
        mirror_digest = _bound_tree_digest(
            sources["public mirror"].fd,
            config["public_generation"],
            "public mirror",
        )
        if mirror_digest != config["public_mirror_sha256"]:
            raise LaunchError(
                "public mirror changed after Basic Memory index preparation"
            )
        state_digest = _bound_tree_digest(
            sources["dedicated state"].fd,
            config["public_generation"],
            "dedicated state",
        )
        if state_digest != config["state_digest"]:
            raise LaunchError("dedicated Basic Memory state changed before spawn")
        argv[0] = f"/proc/self/fd/{execution_fd}"
        # The outer namespace reference is only needed to establish this
        # helper's invocation context. It must not reach Bubblewrap or MCP.
        os.close(outer_mount_fd)
        os.close(outer_user_fd)
        os.execve(
            argv[0],
            argv,
            {"PATH": str(Path(config["runtime_python"]).parent), "LANG": "C"},
        )
    except BaseException as error:
        primary_error = error
        raise
    finally:
        if sources is not None and scratch is not None:
            try:
                _cleanup_sources(sources, scratch, _path(config, "umount_executable"))
            except Exception as cleanup_error:
                if primary_error is None:
                    raise
                primary_error.add_note(f"source cleanup also failed: {cleanup_error}")
        if execution_fd is not None:
            try:
                os.close(execution_fd)
            except OSError:
                pass
        for namespace_fd in (outer_mount_fd, outer_user_fd):
            try:
                os.close(namespace_fd)
            except OSError:
                pass


def _parse_invocation(argv: list[str]) -> tuple[Path, int, int, int, int]:
    expected = [
        "--config",
        None,
        "--outer-mount-fd",
        None,
        "--outer-user-fd",
        None,
        "--operator-uid",
        None,
        "--operator-gid",
        None,
    ]
    if len(argv) != len(expected) or any(
        wanted is not None and actual != wanted
        for actual, wanted in zip(argv, expected, strict=True)
    ):
        raise LaunchError("expected the fixed broker namespace-handoff argv")
    try:
        numbers = tuple(int(argv[index], 10) for index in (3, 5, 7, 9))
    except ValueError as error:
        raise LaunchError(
            "broker namespace-handoff values must be decimal integers"
        ) from error
    if any(value < 0 for value in numbers):
        raise LaunchError("broker namespace-handoff values must be nonnegative")
    return Path(argv[1]), *numbers


def main() -> int:
    config_path, outer_mount_fd, outer_user_fd, operator_uid, operator_gid = (
        _parse_invocation(sys.argv[1:])
    )
    launch(
        config_path,
        outer_mount_fd,
        outer_user_fd,
        operator_uid,
        operator_gid,
    )
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, LaunchError, ValueError, TypeError) as error:
        print(f"public session launch failed closed: {error}", file=sys.stderr)
        raise SystemExit(1) from error
