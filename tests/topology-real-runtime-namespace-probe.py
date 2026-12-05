#!/usr/bin/env python3
"""Exercise actual checkout and Nix closure roots with the live topology model.

Test-only evidence: all selected source paths are bind-mounted into a disposable
user/mount namespace and opened there. This does not launch Basic Memory or
establish a production mount namespace or same-user isolation boundary.
Directory descriptors describe selected roots only; the probe does not
inventory hard links or aliases inside their contents.
"""

from __future__ import annotations

import argparse
import fcntl
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import test_topology_model as mount_topology
from owned_launch_topology import (
    SourceTopologyError,
    capture_open_sources,
    validate_source_topology,
)

SKIP = 77
NS_GET_NSTYPE = 0xB703
CLONE_NEWNS = 0x00020000
STORE = Path("/nix/store")


def command(
    argv: list[str], *, pass_fds: tuple[int, ...] = ()
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        argv,
        capture_output=True,
        text=True,
        timeout=30,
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


def store_root(path: Path, store: Path = STORE) -> Path:
    for candidate in (path, *path.parents):
        if candidate.parent == store:
            return candidate
    raise ValueError(f"path does not resolve inside {store}: {path}")


def resolve_closure_link(link: Path, closure: set[Path], store: Path = STORE) -> Path:
    """Resolve a path component by component, checking every symlink hop."""
    lexical = Path(link)
    if not lexical.is_absolute():
        raise RuntimeError(f"closure link path is not absolute: {link}")
    pending: list[tuple[str, Path | None]] = [
        (part, None) for part in lexical.parts[1:]
    ]
    resolved = Path("/")
    symlink_hops = 0

    def is_store_prefix(path: Path) -> bool:
        return store.parts[: len(path.parts)] == path.parts

    while pending:
        component, confined_root = pending.pop(0)
        if component in {"", "."}:
            continue
        if component == "..":
            if not resolved.is_dir():
                raise RuntimeError(
                    f"non-directory path component precedes '..': {resolved}"
                )
            resolved = resolved.parent
            if confined_root is not None and not resolved.is_relative_to(confined_root):
                raise RuntimeError(
                    f"symlink target escapes its listed closure root: {resolved}"
                )
            if resolved == store:
                raise RuntimeError("'..' resolution escapes a closure root")
            if is_store_prefix(resolved):
                raise RuntimeError("'..' resolution escapes a closure root")
            else:
                try:
                    parent_root = store_root(resolved, store)
                except ValueError as error:
                    raise RuntimeError(
                        f"'..' resolution leaves the listed closure: {resolved}"
                    ) from error
                if parent_root not in closure:
                    raise RuntimeError(
                        f"'..' resolution leaves the listed closure: {resolved}"
                    )
            continue
        candidate = resolved / component
        try:
            metadata = candidate.lstat()
        except OSError as error:
            raise RuntimeError(
                f"closure link target is unavailable: {candidate}"
            ) from error
        if stat.S_ISLNK(metadata.st_mode):
            symlink_hops += 1
            if symlink_hops > 40:
                raise RuntimeError(f"closure symlink chain is too long: {link}")
            raw_target = Path(os.readlink(candidate))
            if raw_target.is_absolute():
                parts = raw_target.parts
                if (
                    len(parts) <= len(store.parts)
                    or parts[: len(store.parts)] != store.parts
                ):
                    raise RuntimeError(
                        f"intermediate symlink target leaves the listed closure: {candidate} -> {raw_target}"
                    )
                target_root = Path(*parts[: len(store.parts) + 1])
                if target_root not in closure:
                    raise RuntimeError(
                        f"intermediate symlink target is absent from closure: {candidate} -> {raw_target}"
                    )
                resolved = Path("/")
                pending = [
                    (part, target_root) for part in raw_target.parts[1:]
                ] + pending
            else:
                try:
                    target_root = store_root(candidate, store)
                except ValueError as error:
                    raise RuntimeError(
                        f"relative symlink is outside a listed closure root: {candidate}"
                    ) from error
                if target_root not in closure:
                    raise RuntimeError(
                        f"relative symlink root is absent from closure: {candidate}"
                    )
                pending = [(part, target_root) for part in raw_target.parts] + pending
            continue
        resolved = candidate
        if not is_store_prefix(resolved):
            try:
                component_root = store_root(resolved, store)
            except ValueError as error:
                raise RuntimeError(
                    f"intermediate resolved path leaves /nix/store: {resolved}"
                ) from error
            if component_root not in closure:
                raise RuntimeError(
                    f"intermediate resolved path is absent from closure: {resolved}"
                )
        if pending and not stat.S_ISDIR(metadata.st_mode):
            raise RuntimeError(
                f"non-final path component is not a directory: {resolved}"
            )
    try:
        strict = lexical.resolve(strict=True)
    except OSError as error:
        raise RuntimeError(
            f"closure link path does not resolve strictly: {link}"
        ) from error
    if resolved != strict:
        raise RuntimeError(
            f"component resolver disagrees with strict kernel path resolution: {resolved} != {strict}"
        )
    return resolved


def verify_symlink_resolution_semantics() -> None:
    with tempfile.TemporaryDirectory(prefix="closure-link-semantics-") as directory:
        store = Path(directory) / "store"
        root = store / "runtime-root"
        (root / "bin").mkdir(parents=True)
        (root / "share").mkdir()
        (root / "share" / "existing").write_text("ok", encoding="ascii")
        (root / "bin" / "relative").symlink_to("../share/existing")
        closure = {root}
        if resolve_closure_link(root / "bin" / "relative", closure, store) != (
            root / "share" / "existing"
        ):
            raise RuntimeError("valid relative symlink resolution changed")

        (root / "bin" / "missing-component").symlink_to("missing/../share/existing")
        try:
            resolve_closure_link(root / "bin" / "missing-component", closure, store)
        except RuntimeError as error:
            if "unavailable" not in str(error):
                raise RuntimeError(
                    f"missing/../existing was rejected for the wrong reason: {error}"
                ) from error
        else:
            raise RuntimeError("symlink missing/../existing was falsely accepted")

        (root / "bin" / "regular").write_text("file", encoding="ascii")
        (root / "bin" / "non-directory-parent").symlink_to("regular/../share/existing")
        try:
            resolve_closure_link(root / "bin" / "non-directory-parent", closure, store)
        except RuntimeError as error:
            if "not a directory" not in str(error):
                raise RuntimeError(
                    f"file/../existing was rejected for the wrong reason: {error}"
                ) from error
        else:
            raise RuntimeError("symlink file/../existing was falsely accepted")

        external = store / "unlisted-root"
        external.mkdir()
        (external / "target").write_text("outside", encoding="ascii")
        (root / "bin" / "external-hop").symlink_to(external / "target")
        try:
            resolve_closure_link(root / "bin" / "external-hop", closure, store)
        except RuntimeError as error:
            if "absent from closure" not in str(error):
                raise RuntimeError(
                    f"unlisted intermediate root failed for the wrong reason: {error}"
                ) from error
        else:
            raise RuntimeError("symlink to an unlisted closure root was accepted")

        outside = Path(directory) / "outside"
        outside.mkdir()
        (outside / "back-inside").symlink_to(root / "share" / "existing")
        (root / "bin" / "outside-reentry").symlink_to(outside / "back-inside")
        try:
            resolve_closure_link(root / "bin" / "outside-reentry", closure, store)
        except RuntimeError as error:
            if "leaves the listed closure" not in str(error):
                raise RuntimeError(
                    f"outside symlink re-entry failed for the wrong reason: {error}"
                ) from error
        else:
            raise RuntimeError(
                "outside symlink that re-enters a closure root was accepted"
            )


def checked_directory_argument(path: Path, label: str) -> Path:
    if not path.is_absolute() or Path(os.path.abspath(path)) != path:
        raise RuntimeError(f"{label} path must be absolute and normalized: {path}")
    current = Path("/")
    for component in path.parts[1:]:
        current /= component
        metadata = current.lstat()
        if stat.S_ISLNK(metadata.st_mode):
            raise RuntimeError(f"{label} path traverses a symlink: {current}")
    if not stat.S_ISDIR(path.lstat().st_mode):
        raise RuntimeError(f"{label} path is not a directory: {path}")
    return path


def reject_symlink_tree(path: Path, label: str) -> int:
    count = 0

    def traversal_error(error: OSError) -> None:
        raise RuntimeError(f"could not inspect {label} tree: {error}") from error

    for current, directories, files in os.walk(
        path, followlinks=False, onerror=traversal_error
    ):
        for name in tuple(directories) + tuple(files):
            candidate = Path(current) / name
            if candidate.is_symlink():
                raise RuntimeError(f"{label} tree contains a symlink: {candidate}")
        count += len(directories) + len(files)
    return count


def require_executable_regular_file(path: Path, label: str) -> Path:
    target = path.resolve(strict=True)
    metadata = target.stat()
    if not stat.S_ISREG(metadata.st_mode) or not os.access(target, os.X_OK):
        raise RuntimeError(
            f"{label} must resolve to an executable regular file: {path}"
        )
    return target


def checked_store_paths(roots: tuple[Path, ...]) -> tuple[Path, ...]:
    result = subprocess.run(
        ["nix-store", "--query", "--requisites", *(str(root) for root in roots)],
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )
    if result.returncode:
        raise RuntimeError(f"could not enumerate Nix closure: {result.stderr.strip()}")
    paths = tuple(Path(line) for line in result.stdout.splitlines() if line)
    if not paths or len(set(paths)) != len(paths):
        raise RuntimeError("Nix closure listing is empty or has duplicate paths")
    for path in paths:
        if not path.is_absolute() or path.parent != STORE:
            raise RuntimeError(f"closure member is not a Nix store root: {path}")
        info = path.lstat()
        if stat.S_ISLNK(info.st_mode) or not (
            stat.S_ISDIR(info.st_mode) or stat.S_ISREG(info.st_mode)
        ):
            raise RuntimeError(f"closure member has unsupported root type: {path}")
    if not {store_root(root.resolve(strict=True)) for root in roots}.issubset(paths):
        raise RuntimeError("Nix closure omitted a required runtime or model root")
    closure = tuple(sorted(paths, key=str))
    closure_set = set(closure)
    checked_links = 0
    for store_path in closure:
        if not store_path.is_dir():
            continue

        def traversal_error(error: OSError, root: Path = store_path) -> None:
            raise RuntimeError(
                f"could not traverse Nix closure root {root}: {error}"
            ) from error

        for current, directories, files in os.walk(
            store_path, followlinks=False, onerror=traversal_error
        ):
            names = tuple(directories) + tuple(files)
            for name in names:
                link = Path(current) / name
                if not link.is_symlink():
                    continue
                try:
                    target = resolve_closure_link(link, closure_set)
                    target_root = store_root(target)
                except (OSError, RuntimeError, ValueError) as error:
                    raise RuntimeError(
                        f"closure symlink has a broken or external target: {link}"
                    ) from error
                if target_root not in closure_set:
                    raise RuntimeError(
                        f"closure symlink target is absent from enumerated roots: {link} -> {target}"
                    )
                checked_links += 1
            directories[:] = [
                name for name in directories if not (Path(current) / name).is_symlink()
            ]
    print(
        f"enumerated {len(closure)} Nix closure roots and checked "
        f"{checked_links} symlink targets against that closure"
    )
    return closure


def destination_parts(destination: str) -> tuple[str, ...]:
    path = Path(destination)
    if (
        path.is_absolute()
        or not path.parts
        or any(part in {"", ".", ".."} for part in path.parts)
    ):
        raise RuntimeError(f"invalid relative mount destination: {destination!r}")
    return path.parts


def validate_destinations(entries: list[dict[str, str]]) -> None:
    by_destination: dict[tuple[str, ...], str] = {}
    for entry in entries:
        parts = destination_parts(entry["destination"])
        for existing, label in by_destination.items():
            if (
                parts == existing
                or parts[: len(existing)] == existing
                or existing[: len(parts)] == parts
            ):
                raise RuntimeError(
                    f"mount destination collision between {entry['label']} and {label}"
                )
        by_destination[parts] = entry["label"]


def verify_destination_rejections(entries: list[dict[str, str]]) -> None:
    first = entries[0]
    negative_cases = (
        ([first, {**entries[1], "destination": first["destination"]}], "duplicate"),
        (
            [first, {**entries[1], "destination": first["destination"] + "/nested"}],
            "nested",
        ),
    )
    for plan, label in negative_cases:
        try:
            validate_destinations(plan)
        except RuntimeError as error:
            if "destination collision" not in str(error):
                raise RuntimeError(
                    f"{label} destination failed for the wrong reason: {error}"
                ) from error
        else:
            raise RuntimeError(f"destination planner accepted {label} overlap")


def fd_mount_id(fd: int) -> int:
    values = [
        line.partition(":")[2].strip()
        for line in Path(f"/proc/self/fdinfo/{fd}")
        .read_text(encoding="ascii")
        .splitlines()
        if line.partition(":")[0] == "mnt_id"
    ]
    if len(values) != 1 or not values[0].isdecimal():
        raise RuntimeError(f"descriptor {fd} has no unique mount ID")
    return int(values[0])


def require_separate_namespace(outer_fd: int) -> None:
    outer = os.fstat(outer_fd)
    if fcntl.ioctl(outer_fd, NS_GET_NSTYPE) != CLONE_NEWNS:
        raise RuntimeError("inherited outer FD is not a mount namespace")
    current = os.stat("/proc/self/ns/mnt")
    if (outer.st_dev, outer.st_ino) == (current.st_dev, current.st_ino):
        raise RuntimeError(
            "worker is not in a mount namespace distinct from its parent"
        )


def bind_one(
    mount: str,
    source: Path,
    target: Path,
    mounted: list[Path],
    *,
    allow_first_capability_skip: bool,
) -> None:
    result = command([mount, "--bind", str(source), str(target)])
    if result.returncode:
        if allow_first_capability_skip and capability_unavailable(result.stderr):
            raise NotImplementedError(result.stderr.strip())
        raise RuntimeError(
            f"bind failed for {source} -> {target}: {result.stderr.strip()}"
        )
    mounted.append(target)


def unmount_all(umount: str, mounted: list[Path]) -> None:
    errors: list[str] = []
    for target in reversed(mounted):
        result = command([umount, str(target)])
        if result.returncode:
            errors.append(f"{target}: {result.stderr.strip()}")
    mounted.clear()
    if errors:
        raise RuntimeError("mount cleanup failed: " + "; ".join(errors))


def inside(plan_path: str, mount: str, umount: str, outer_fd: int) -> int:
    require_separate_namespace(outer_fd)
    plan = json.loads(Path(plan_path).read_text(encoding="utf-8"))
    entries = plan["entries"]
    validate_destinations(entries)

    isolated = command([mount, "--make-rprivate", "/"])
    if isolated.returncode:
        if capability_unavailable(isolated.stderr):
            print(
                f"SKIP: private mount propagation unavailable: {isolated.stderr.strip()}"
            )
            return SKIP
        raise RuntimeError(
            f"could not privatize mount propagation: {isolated.stderr.strip()}"
        )

    target_root = Path(plan["target_root"])
    mounted: list[Path] = []
    opened: dict[str, int] = {}
    kinds: dict[str, str] = {}
    try:
        for entry in entries:
            source = Path(entry["source"])
            target = target_root.joinpath(*destination_parts(entry["destination"]))
            if entry["kind"] == "directory":
                target.mkdir(parents=True)
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
                target.touch(exist_ok=False)
            try:
                bind_one(
                    mount,
                    source,
                    target,
                    mounted,
                    allow_first_capability_skip=(not mounted),
                )
            except NotImplementedError as error:
                if mounted:
                    raise
                print(f"SKIP: initial bind capability unavailable: {error}")
                return SKIP

        for entry in entries:
            target = target_root.joinpath(*destination_parts(entry["destination"]))
            if entry["kind"] == "directory":
                opened[entry["label"]] = os.open(
                    target, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC
                )
                kinds[entry["label"]] = "directory"
            else:
                opened[entry["label"]] = os.open(target, os.O_PATH | os.O_CLOEXEC)
                kinds[entry["label"]] = "file"

        snapshot = capture_open_sources(opened, kinds=kinds)
        mapped = validate_source_topology(snapshot)
        mount_ids = {item.descriptor.mount_id for item in snapshot.sources}
        validated_source_count = len(snapshot.sources)
        if len(mount_ids) != len(opened) or set(mapped) != {
            next(
                item.descriptor.number
                for item in snapshot.sources
                if item.descriptor.mount_id == mount_id
            )
            for mount_id in mount_ids
        }:
            raise RuntimeError(
                "not every directory and file source has a distinct validated mount"
            )
        by_label = {item.label: item for item in snapshot.sources}
        for entry in entries:
            target = target_root.joinpath(*destination_parts(entry["destination"]))
            source = by_label[entry["label"]]
            if source.mountpoint != str(target) or source.path != str(target):
                raise RuntimeError(
                    f"{entry['label']} descriptor does not resolve to its planned mount destination"
                )
            descriptor_info = os.fstat(source.descriptor.number)
            source_info = os.stat(entry["source"])
            if (source_info.st_dev, source_info.st_ino) != (
                descriptor_info.st_dev,
                descriptor_info.st_ino,
            ):
                raise RuntimeError(
                    f"{entry['label']} destination identity differs from its source"
                )
        current_mounts = mount_topology._parse_mountinfo(
            Path("/proc/self/mountinfo").read_text(encoding="utf-8")
        )
        for entry in entries:
            if entry["kind"] != "file":
                continue
            target = target_root.joinpath(*destination_parts(entry["destination"]))
            source = by_label[entry["label"]]
            fd = source.descriptor.number
            mount_id = source.descriptor.mount_id
            if os.readlink(f"/proc/self/fd/{fd}") != str(target):
                raise RuntimeError(
                    f"{entry['label']} file FD does not resolve to its planned mount destination"
                )
            info = os.fstat(fd)
            source_info = os.stat(entry["source"])
            if not stat.S_ISREG(info.st_mode) or (
                info.st_dev,
                info.st_ino,
                stat.S_IFMT(info.st_mode),
            ) != (
                source_info.st_dev,
                source_info.st_ino,
                stat.S_IFMT(source_info.st_mode),
            ):
                raise RuntimeError(
                    f"{entry['label']} file destination identity differs from its source"
                )
            mount_record = next(
                (
                    record
                    for record in current_mounts
                    if record.mount_id == mount_id and record.mountpoint == str(target)
                ),
                None,
            )
            if mount_record is None:
                raise RuntimeError(
                    f"{entry['label']} file mountinfo row does not match its planned destination"
                )

        for fd in opened.values():
            os.close(fd)
        opened.clear()
        unmount_all(umount, mounted)
        file_entry = next(entry for entry in entries if entry["kind"] == "file")
        alias_a = target_root / "file-aliases" / "first"
        alias_b = target_root / "file-aliases" / "second"
        alias_a.parent.mkdir(parents=True)
        alias_a.touch()
        alias_b.touch()
        bind_one(
            mount,
            Path(file_entry["source"]),
            alias_a,
            mounted,
            allow_first_capability_skip=False,
        )
        bind_one(
            mount,
            Path(file_entry["source"]),
            alias_b,
            mounted,
            allow_first_capability_skip=False,
        )
        alias_fds: dict[str, int] = {}
        try:
            alias_fds["first file alias"] = os.open(alias_a, os.O_PATH | os.O_CLOEXEC)
            alias_fds["second file alias"] = os.open(alias_b, os.O_PATH | os.O_CLOEXEC)
            try:
                validate_source_topology(
                    capture_open_sources(
                        alias_fds, kinds=dict.fromkeys(alias_fds, "file")
                    )
                )
            except SourceTopologyError as error:
                if "same opened file identity" not in str(error):
                    raise RuntimeError(
                        f"file alias failed for wrong reason: {error}"
                    ) from error
            else:
                raise RuntimeError("same-source file bind aliases were accepted")
        finally:
            for fd in alias_fds.values():
                os.close(fd)
        unmount_all(umount, mounted)

        state_entry = next(
            entry for entry in entries if entry["label"] == "dedicated state"
        )
        state_target = target_root.joinpath(
            *destination_parts(state_entry["destination"])
        )
        nested_target = state_target / "home" / "nested-file-probe"
        bind_one(
            mount,
            Path(state_entry["source"]),
            state_target,
            mounted,
            allow_first_capability_skip=False,
        )
        bind_one(
            mount,
            Path(file_entry["source"]),
            nested_target,
            mounted,
            allow_first_capability_skip=False,
        )
        nested_fds: dict[str, int] = {}
        try:
            nested_fds["state directory"] = os.open(
                state_target, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC
            )
            nested_fds["nested runtime file"] = os.open(
                nested_target, os.O_PATH | os.O_CLOEXEC
            )
            try:
                validate_source_topology(
                    capture_open_sources(
                        nested_fds,
                        kinds={
                            "state directory": "directory",
                            "nested runtime file": "file",
                        },
                    )
                )
            except SourceTopologyError as error:
                if "nested or shadowing mountpoints" not in str(error):
                    raise RuntimeError(
                        f"nested file mount failed for wrong reason: {error}"
                    ) from error
            else:
                raise RuntimeError("nested file mount beneath state was accepted")
        finally:
            for fd in nested_fds.values():
                os.close(fd)
        unmount_all(umount, mounted)

        for required in ("repository", "public input copy", "dedicated state"):
            if required not in by_label:
                raise RuntimeError(f"missing required non-closure source {required!r}")
        print(
            f"accepted {validated_source_count} actual directory and file source descriptors across "
            f"{len(mount_ids)} distinct mounts"
        )
        print(
            "runtime, model, and Bubblewrap roots: "
            + ", ".join(plan["required_labels"])
        )
        print("file bind alias and nested file mount controls: rejected")
        print("duplicate and nested destination collision controls: rejected")
        return 0
    finally:
        for fd in opened.values():
            os.close(fd)
        if mounted:
            unmount_all(umount, mounted)


def make_plan(
    repository: Path,
    public_source: Path,
    state: Path,
    target_root: Path,
    closure: tuple[Path, ...],
    required_roots: tuple[tuple[str, Path], ...],
) -> dict[str, object]:
    public_snapshot = target_root.parent / "public-input-copy"
    reject_symlink_tree(public_source, "public input")
    shutil.copytree(public_source, public_snapshot, symlinks=True)
    reject_symlink_tree(public_snapshot, "copied public input")
    state.mkdir()
    for child in ("home", "config", "cache"):
        (state / child).mkdir()
    (state / "home" / "nested-file-probe").touch()

    entries = [
        {
            "label": "repository",
            "source": str(repository),
            "destination": "inputs/repository",
            "kind": "directory",
        },
        {
            "label": "public input copy",
            "source": str(public_snapshot),
            "destination": "workspace/public",
            "kind": "directory",
        },
        {
            "label": "dedicated state",
            "source": str(state),
            "destination": "state",
            "kind": "directory",
        },
    ]
    labels_by_root: dict[Path, list[str]] = {}
    for required_label, required_path in required_roots:
        labels_by_root.setdefault(required_path, []).append(required_label)
    required_store_roots = set(labels_by_root)
    entry_by_source: dict[Path, dict[str, str]] = {}
    for store_path in closure:
        kind = "directory" if store_path.is_dir() else "file"
        label = " / ".join(
            labels_by_root.get(store_path, [f"closure:{store_path.name}"])
        )
        entry = {
            "label": label,
            "source": str(store_path),
            "destination": f"nix/store/{store_path.name}",
            "kind": kind,
        }
        if store_path in required_store_roots and kind != "directory":
            raise RuntimeError(
                f"required runtime/model root is not a directory: {store_path}"
            )
        entries.append(entry)
        entry_by_source[store_path] = entry
    missing = required_store_roots - entry_by_source.keys()
    if missing:
        raise RuntimeError(
            f"required roots absent from closure plan: {sorted(missing)}"
        )
    validate_destinations(entries)
    labels = [label for label, _ in required_roots]
    return {
        "target_root": str(target_root),
        "entries": entries,
        "required_labels": labels,
    }


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", type=Path, required=True)
    parser.add_argument("--public-source", type=Path, required=True)
    parser.add_argument("--runtime", type=Path, required=True)
    parser.add_argument("--basic-memory", type=Path, required=True)
    parser.add_argument("--bubblewrap", type=Path, required=True)
    parser.add_argument("--model-cache", type=Path, required=True)
    return parser.parse_args()


def main(arguments: argparse.Namespace) -> int:
    if not sys.platform.startswith("linux"):
        print("SKIP: Linux required")
        return SKIP
    unshare = shutil.which("unshare")
    mount = shutil.which("mount")
    umount = shutil.which("umount")
    if not unshare or not mount or not umount:
        print("SKIP: util-linux unshare, mount and umount are required")
        return SKIP

    for label, path in (
        ("repository", arguments.repository),
        ("public source", arguments.public_source),
        ("runtime Python", arguments.runtime),
        ("Basic Memory", arguments.basic_memory),
        ("Bubblewrap", arguments.bubblewrap),
        ("model cache", arguments.model_cache),
    ):
        if not path.is_absolute() or not path.exists():
            raise RuntimeError(f"missing absolute {label} path: {path}")
    repository = checked_directory_argument(arguments.repository, "repository")
    public_source = checked_directory_argument(arguments.public_source, "public input")
    public_entries = reject_symlink_tree(public_source, "public input")
    verify_symlink_resolution_semantics()
    print(
        "symlink path controls: valid relative links accepted; missing/../existing, "
        "file/../existing, and unlisted-root hops rejected"
    )
    runtime = checked_directory_argument(arguments.runtime, "Basic Memory runtime")
    model_cache = checked_directory_argument(arguments.model_cache, "model cache")
    if runtime.parent != STORE:
        raise RuntimeError(
            "runtime path must be the Basic Memory environment store root"
        )
    runtime_root = runtime
    python_path = arguments.runtime / "bin" / "python"
    python_target = require_executable_regular_file(python_path, "runtime Python")
    basic_memory_target = require_executable_regular_file(
        arguments.basic_memory, "Basic Memory executable"
    )
    bubblewrap_target = require_executable_regular_file(
        arguments.bubblewrap, "Bubblewrap executable"
    )
    python_root = store_root(python_target)
    cli_root = store_root(basic_memory_target)
    bwrap_root = store_root(bubblewrap_target)
    model_root = model_cache
    required_roots = (
        ("Basic Memory environment root", runtime_root),
        ("Python interpreter root", python_root),
        ("Basic Memory root", cli_root),
        ("Bubblewrap root", bwrap_root),
        ("offline model root", model_root),
    )
    closure = checked_store_paths(tuple(path for _, path in required_roots))

    with tempfile.TemporaryDirectory(prefix="real-runtime-topology-") as temp:
        root = Path(temp)
        target_root = root / "mounts"
        target_root.mkdir()
        state = root / "dedicated-state"
        plan = make_plan(
            repository,
            public_source,
            state,
            target_root,
            closure,
            required_roots,
        )
        verify_destination_rejections(plan["entries"])
        print(
            f"caller-selected repository/public inputs: {public_entries} "
            "public-tree entries checked for symlinks; snapshot identity not authenticated"
        )
        plan_path = root / "plan.json"
        plan_path.write_text(json.dumps(plan, separators=(",", ":")), encoding="utf-8")
        namespace_check = command(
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
                    f"SKIP: private namespace unavailable: {namespace_check.stderr.strip()}"
                )
                return SKIP
            raise RuntimeError(
                f"namespace preflight failed: {namespace_check.stderr.strip()}"
            )

        outer_fd = os.open("/proc/self/ns/mnt", os.O_RDONLY | os.O_CLOEXEC)
        try:
            worker = (
                "import runpy,sys\n"
                "p=runpy.run_path(sys.argv[1])\n"
                "try:\n"
                " status=p['inside'](sys.argv[2],sys.argv[3],sys.argv[4],int(sys.argv[5]))\n"
                "except NotImplementedError as e:\n"
                " print(f'SKIP: {e}')\n"
                " raise SystemExit(p['SKIP'])\n"
                "except Exception as e:\n"
                " print(f'FAIL: {e}',file=sys.stderr)\n"
                " raise SystemExit(1)\n"
                "raise SystemExit(status)\n"
            )
            result = command(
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
                    str(plan_path),
                    mount,
                    umount,
                    str(outer_fd),
                ],
                pass_fds=(outer_fd,),
            )
        finally:
            os.close(outer_fd)
        print(result.stdout, end="")
        if result.returncode == SKIP:
            return SKIP
        if result.returncode:
            print(result.stderr, end="", file=sys.stderr)
            return result.returncode
        print(
            "PASS: real checkout/public/state roots and enumerated Nix closure "
            "were mounted and checked in a disposable private namespace"
        )
        return 0


if __name__ == "__main__":
    if len(sys.argv) == 1:
        print(
            "FAIL: required runtime topology paths were not supplied", file=sys.stderr
        )
        raise SystemExit(2)
    try:
        raise SystemExit(main(parse_args()))
    except (
        OSError,
        subprocess.TimeoutExpired,
        RuntimeError,
        SourceTopologyError,
    ) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        raise SystemExit(1) from error
