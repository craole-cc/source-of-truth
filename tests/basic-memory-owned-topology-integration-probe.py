#!/usr/bin/env python3
"""Run a test-only descriptor/topology check before synthetic Basic Memory MCP.

This probe composes the draft owned-launch fixture with a real source topology
check in a disposable user/mount namespace. It is not a production launcher,
public broker, Git snapshot proof, or same-user isolation boundary.
"""

from __future__ import annotations

import argparse
import asyncio
import fcntl
import importlib.util
import json
import os
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import threading
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import owned_launch_topology as topology

SKIP = 77
NS_GET_NSTYPE = 0xB703
CLONE_NEWNS = 0x00020000
OUTPUT_CAP = 128 * 1024


def load_probe(filename: str, module_name: str) -> Any:
    spec = importlib.util.spec_from_file_location(
        module_name, Path(__file__).resolve().with_name(filename)
    )
    if spec is None or spec.loader is None:
        raise RuntimeError(f"could not load test helper {filename}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[module_name] = module
    spec.loader.exec_module(module)
    return module


owned = load_probe("basic-memory-owned-launch-probe.py", "owned_launch_fixture")
mount_probe = load_probe(
    "topology-real-runtime-namespace-probe.py", "owned_runtime_topology_probe"
)


def command(
    argv: list[str], *, pass_fds: tuple[int, ...] = (), timeout: float = 30
) -> subprocess.CompletedProcess[str]:
    process = subprocess.Popen(
        argv,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        close_fds=True,
        pass_fds=pass_fds,
        start_new_session=True,
    )
    status, stdout, stderr = owned.bounded_communicate(process, timeout=timeout)
    return subprocess.CompletedProcess(argv, status, stdout, stderr)


def require_separate_namespace(outer_fd: int) -> None:
    outer = os.fstat(outer_fd)
    if fcntl.ioctl(outer_fd, NS_GET_NSTYPE) != CLONE_NEWNS:
        raise RuntimeError("inherited outer FD is not a mount namespace")
    current = os.stat("/proc/self/ns/mnt")
    if (outer.st_dev, outer.st_ino) == (current.st_dev, current.st_ino):
        raise RuntimeError("worker is not in a distinct mount namespace")


def mount_source(mount: str, source: Path, target: Path, mounted: list[Path]) -> None:
    result = command([mount, "--bind", str(source), str(target)])
    if result.returncode:
        raise RuntimeError(
            f"bind failed for {source} -> {target}: {result.stderr.strip()}"
        )
    mounted.append(target)


def unmount_all(umount: str, mounted: list[Path]) -> None:
    failures = []
    for target in reversed(mounted):
        result = command([umount, str(target)])
        if result.returncode:
            failures.append(f"{target}: {result.stderr.strip()}")
    mounted.clear()
    if failures:
        raise RuntimeError("mount cleanup failed: " + "; ".join(failures))


def entries_for(
    fixture: argparse.Namespace, validation_root: Path
) -> list[dict[str, Any]]:
    closure = owned.read_store_closure(fixture)
    closure_roots = {
        mount_probe.store_root(path.resolve(strict=True))
        for path in (
            fixture.runtime_python,
            fixture.basic_memory,
            fixture.bubblewrap,
            fixture.model_cache,
            fixture.git_executable,
        )
    }
    checked_closure = set(mount_probe.checked_store_paths(tuple(closure_roots)))
    if checked_closure != set(closure):
        raise RuntimeError("verified Nix closure differs from fixed launcher manifest")
    fixed_verifier = fixture.resource_root / "build/verify-public-archive.py"
    entries: list[dict[str, Any]] = [
        {
            "label": "synthetic Git repository",
            "source": fixture.repository,
            "kind": "directory",
            "child": False,
        },
        {
            "label": "public source copy",
            "source": fixture.source_root,
            "kind": "directory",
            "child": False,
        },
        {
            "label": "public mirror",
            "source": fixture.mirror_root,
            "kind": "directory",
            "child": True,
        },
        {
            "label": "dedicated state",
            "source": fixture.state,
            "kind": "directory",
            "child": True,
        },
        {
            "label": "snapshot manifest",
            "source": fixture.manifest,
            "kind": "file",
            "child": False,
        },
        {
            "label": "snapshot commit marker",
            "source": fixture.generation / "snapshot.commit",
            "kind": "file",
            "child": False,
        },
        {
            "label": "fixed public verifier",
            "source": fixed_verifier,
            "kind": "file",
            "child": False,
        },
        {
            "label": "helper process state",
            "source": fixture.helper_home,
            "kind": "directory",
            "child": False,
        },
    ]
    for store_path in closure:
        entries.append(
            {
                "label": f"closure:{store_path.name}",
                "source": store_path,
                "kind": "directory" if store_path.is_dir() else "file",
                "child": True,
                "store_path": store_path,
            }
        )

    validation_entries: list[dict[str, str]] = []
    child_destinations: list[dict[str, str]] = []
    for index, entry in enumerate(entries):
        entry["target"] = validation_root / f"source-{index:04d}"
        validation_entries.append(
            {
                "label": entry["label"],
                "source": str(entry["source"]),
                "destination": f"validation/source-{index:04d}",
            }
        )
        if entry["child"]:
            if "store_path" in entry:
                destination = f"/nix/store/{entry['store_path'].name}"
            elif entry["label"] == "public mirror":
                destination = "/workspace"
            else:
                destination = "/state"
            entry["child_destination"] = destination
            child_destinations.append(
                {"label": entry["label"], "destination": destination}
            )
    mount_probe.validate_destinations(validation_entries)
    mount_probe.validate_destinations(
        [
            {"label": item["label"], "destination": item["destination"][1:]}
            for item in child_destinations
        ]
    )
    return entries


def open_and_capture(
    entries: list[dict[str, Any]],
) -> tuple[dict[str, int], topology.SourceSnapshot]:
    opened: dict[str, int] = {}
    kinds: dict[str, str] = {}
    try:
        for entry in entries:
            target = entry["target"]
            if entry["kind"] == "directory":
                opened[entry["label"]] = os.open(
                    target, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC
                )
            else:
                opened[entry["label"]] = os.open(target, os.O_PATH | os.O_CLOEXEC)
            kinds[entry["label"]] = entry["kind"]
        snapshot = topology.capture_open_sources(opened, kinds=kinds)
        return opened, snapshot
    except BaseException:
        for fd in opened.values():
            os.close(fd)
        raise


def validate_bound_sources(
    entries: list[dict[str, Any]],
    opened: dict[str, int],
    snapshot: topology.SourceSnapshot,
) -> None:
    mapped = topology.validate_source_topology(snapshot)
    by_label = {source.label: source for source in snapshot.sources}
    if len(mapped) != len(snapshot.sources):
        raise RuntimeError("not every selected source has a separately validated mount")
    for entry in entries:
        source = by_label[entry["label"]]
        target = entry["target"]
        if source.mountpoint != str(target) or source.path != str(target):
            raise RuntimeError(
                f"{entry['label']} descriptor differs from its planned destination"
            )
        info = os.fstat(opened[entry["label"]])
        original = os.stat(entry["source"])
        if (info.st_dev, info.st_ino, stat.S_IFMT(info.st_mode)) != (
            original.st_dev,
            original.st_ino,
            stat.S_IFMT(original.st_mode),
        ):
            raise RuntimeError(f"{entry['label']} FD identity differs from its source")


def check_file_alias(
    mount: str, umount: str, entries: list[dict[str, Any]], temp_root: Path
) -> None:
    file_entry = next(
        entry for entry in entries if entry["kind"] == "file" and entry.get("child")
    )
    aliases = [temp_root / "alias-a", temp_root / "alias-b"]
    mounted: list[Path] = []
    fds: dict[str, int] = {}
    try:
        for target in aliases:
            target.touch()
            mount_source(mount, file_entry["source"], target, mounted)
        for label, target in zip(
            ("first file alias", "second file alias"), aliases, strict=True
        ):
            fds[label] = os.open(target, os.O_PATH | os.O_CLOEXEC)
        snapshot = topology.capture_open_sources(fds, kinds=dict.fromkeys(fds, "file"))
        try:
            topology.validate_source_topology(snapshot)
        except topology.SourceTopologyError as error:
            if "same opened file identity" not in str(error):
                raise RuntimeError(
                    f"file alias control failed for wrong reason: {error}"
                ) from error
        else:
            raise RuntimeError("same-source file aliases were accepted")
    finally:
        for fd in fds.values():
            os.close(fd)
        if mounted:
            unmount_all(umount, mounted)


def check_nested_file_mount(
    mount: str, umount: str, entries: list[dict[str, Any]], opened: dict[str, int]
) -> None:
    state_entry = next(
        entry for entry in entries if entry["label"] == "dedicated state"
    )
    file_entry = next(
        entry for entry in entries if entry["kind"] == "file" and entry.get("child")
    )
    state_target = state_entry["target"]
    nested_target = state_target / "home" / "topology-nested-file"
    mounted: list[Path] = []
    file_fd = -1
    try:
        mount_source(mount, file_entry["source"], nested_target, mounted)
        file_fd = os.open(nested_target, os.O_PATH | os.O_CLOEXEC)
        sources = {
            "state root": opened["dedicated state"],
            "nested runtime file": file_fd,
        }
        snapshot = topology.capture_open_sources(
            sources, kinds={"state root": "directory", "nested runtime file": "file"}
        )
        try:
            topology.validate_source_topology(snapshot)
        except topology.SourceTopologyError as error:
            if "nested or shadowing mountpoints" not in str(error):
                raise RuntimeError(
                    f"nested-file control failed for wrong reason: {error}"
                ) from error
        else:
            raise RuntimeError("file mount nested below state was accepted")
    finally:
        if file_fd >= 0:
            os.close(file_fd)
        if mounted:
            unmount_all(umount, mounted)


def check_source_replacement(
    entries: list[dict[str, Any]], opened: dict[str, int]
) -> None:
    state_entry = next(
        entry for entry in entries if entry["label"] == "dedicated state"
    )
    # This is specifically a dedicated-state file rename/reopen check. It does
    # not simulate replacement of the verified public mirror or Git snapshot.
    source_path = state_entry["source"] / "home" / "state-file-replacement-probe"
    moved_path = source_path.with_name("source-replacement-probe.moved")
    source_path.write_text("synthetic replacement control", encoding="ascii")
    fd = os.open(
        state_entry["target"] / "home" / source_path.name, os.O_PATH | os.O_CLOEXEC
    )
    try:
        snapshot = topology.capture_open_sources(
            {"replacement file": fd}, kinds={"replacement file": "file"}
        )
        source_path.rename(moved_path)
        try:
            topology.validate_source_topology(snapshot)
        except topology.SourceTopologyError as error:
            if "descriptor changed after source capture" not in str(error):
                raise RuntimeError(
                    f"replacement control failed for wrong reason: {error}"
                ) from error
        else:
            raise RuntimeError("renamed source was accepted after capture")
        moved_path.rename(source_path)
        topology.validate_source_topology(snapshot)
    finally:
        if moved_path.exists():
            moved_path.rename(source_path)
        os.close(fd)


def preexec_check(
    descriptors: tuple[int, ...],
    identities: dict[int, tuple[int, int, int]],
    mount_ids: dict[int, int],
    paths: dict[int, str],
    marker: Path,
) -> Any:
    def check() -> None:
        if threading.active_count() != 1:
            marker.write_text("preexec was not single-threaded\n", encoding="ascii")
            raise RuntimeError("descriptor preexec requires a single-threaded worker")
        for fd in descriptors:
            if (
                topology._identity(
                    fd, "file" if not stat.S_ISDIR(identities[fd][2]) else "directory"
                )
                != identities[fd]
            ):
                marker.write_text(f"identity mismatch {fd}\n", encoding="ascii")
                raise RuntimeError("descriptor identity changed before bwrap exec")
            if topology._mount_id(fd) != mount_ids[fd]:
                marker.write_text(f"mount ID mismatch {fd}\n", encoding="ascii")
                raise RuntimeError("descriptor mount changed before bwrap exec")
            if os.readlink(f"/proc/self/fd/{fd}") != paths[fd]:
                marker.write_text(f"path mismatch {fd}\n", encoding="ascii")
                raise RuntimeError("descriptor path changed before bwrap exec")
            if not os.get_inheritable(fd):
                marker.write_text(f"not inheritable {fd}\n", encoding="ascii")
                raise RuntimeError("validated source FD is not inheritable in preexec")

    return check


def bwrap_argv(
    fixture: argparse.Namespace,
    entries: list[dict[str, Any]],
    opened: dict[str, int],
    command: list[str],
    *,
    read_only_workspace: bool = True,
) -> tuple[list[str], tuple[int, ...]]:
    child_entries = [entry for entry in entries if entry["child"]]
    args = [
        str(fixture.bubblewrap),
        "--die-with-parent",
        "--unshare-net",
        "--unshare-pid",
        "--new-session",
        "--dir",
        "/nix",
        "--dir",
        "/nix/store",
    ]
    fds: list[int] = []
    for entry in child_entries:
        fd = opened[entry["label"]]
        fds.append(fd)
        bind_option = (
            "--bind-fd" if entry["label"] == "dedicated state" else "--ro-bind-fd"
        )
        args.extend((bind_option, str(fd), entry["child_destination"]))
    model_entry = next(
        entry
        for entry in child_entries
        if entry["label"].startswith("closure:")
        and entry["store_path"] == fixture.model_cache
    )
    model_path = model_entry["child_destination"]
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
            str(fixture.runtime_python.parent),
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
            model_path,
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
            "--setenv",
            "PYTHONWARNINGS",
            "error",
            "--",
            *command,
        )
    )
    if "--ro-bind" in args or "--bind" in args:
        raise RuntimeError(
            "fixed descriptor argv unexpectedly contains path-based bind"
        )
    if not read_only_workspace:
        raise RuntimeError("integration probe does not support writable workspace mode")
    return args, tuple(fds)


def start_bwrap(
    fixture: argparse.Namespace,
    entries: list[dict[str, Any]],
    opened: dict[str, int],
    snapshot: topology.SourceSnapshot,
    command: list[str],
    *,
    stdin: int | None = subprocess.DEVNULL,
) -> subprocess.Popen[bytes]:
    if threading.active_count() != 1:
        raise RuntimeError("descriptor handoff requires a single-threaded worker")
    topology.validate_source_topology(snapshot)
    records = {source.descriptor.number: source for source in snapshot.sources}
    child_fds = tuple(opened[entry["label"]] for entry in entries if entry["child"])
    identities = {fd: records[fd].identity for fd in child_fds}
    mount_ids = {fd: records[fd].descriptor.mount_id for fd in child_fds}
    paths = {fd: records[fd].path for fd in child_fds}
    argv, pass_fds = bwrap_argv(fixture, entries, opened, command)
    marker = fixture.helper_home / "topology-preexec-rejected"
    marker.unlink(missing_ok=True)
    process = subprocess.Popen(
        argv,
        stdin=stdin,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        close_fds=True,
        pass_fds=pass_fds,
        preexec_fn=preexec_check(pass_fds, identities, mount_ids, paths, marker),  # noqa: PLW1509 - this worker is kept single-threaded before Popen.
        start_new_session=True,
        bufsize=0,
    )
    marker.unlink(missing_ok=True)
    return process


def check_fd_reuse_rejected(
    fixture: argparse.Namespace,
    entries: list[dict[str, Any]],
    opened: dict[str, int],
    snapshot: topology.SourceSnapshot,
) -> None:
    public_fd = opened["public mirror"]
    state_fd = opened["dedicated state"]
    if public_fd == state_fd:
        raise RuntimeError("FD reuse control needs distinct source descriptors")
    if threading.active_count() != 1:
        raise RuntimeError("FD reuse control requires a single-threaded worker")
    topology.validate_source_topology(snapshot)
    records = {source.descriptor.number: source for source in snapshot.sources}
    child_fds = tuple(opened[entry["label"]] for entry in entries if entry["child"])
    identities = {fd: records[fd].identity for fd in child_fds}
    mount_ids = {fd: records[fd].descriptor.mount_id for fd in child_fds}
    paths = {fd: records[fd].path for fd in child_fds}
    argv, pass_fds = bwrap_argv(
        fixture, entries, opened, [str(fixture.runtime_python), "-c", "pass"]
    )
    marker = fixture.helper_home / "fd-reuse-preexec-rejected"
    marker.unlink(missing_ok=True)
    base_check = preexec_check(pass_fds, identities, mount_ids, paths, marker)

    def reuse_then_check() -> None:
        os.dup2(state_fd, public_fd, inheritable=True)
        base_check()

    process = None
    try:
        process = subprocess.Popen(
            argv,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            close_fds=True,
            pass_fds=pass_fds,
            preexec_fn=reuse_then_check,  # noqa: PLW1509 - this worker is kept single-threaded before Popen.
            start_new_session=True,
            bufsize=0,
        )
    except subprocess.SubprocessError:
        reason = marker.read_text(encoding="ascii") if marker.exists() else ""
        if f"identity mismatch {public_fd}" not in reason:
            raise RuntimeError(
                f"FD reuse rejected for an unexpected reason: {reason!r}"
            )
    else:
        if process is not None:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            try:
                process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=2)
        raise RuntimeError("reused source descriptor was accepted by preexec")
    finally:
        if process is not None:
            for stream in (process.stdout, process.stderr):
                if stream is not None:
                    stream.close()
        marker.unlink(missing_ok=True)


def spawn_bwrap(
    fixture: argparse.Namespace,
    entries: list[dict[str, Any]],
    opened: dict[str, int],
    snapshot: topology.SourceSnapshot,
    command: list[str],
    *,
    timeout: float = 60,
) -> tuple[int, str, str]:
    process = start_bwrap(fixture, entries, opened, snapshot, command)
    return owned.bounded_communicate(process, timeout=timeout)


def assert_source_fd_closure(
    fixture: argparse.Namespace,
    entries: list[dict[str, Any]],
    opened: dict[str, int],
    snapshot: topology.SourceSnapshot,
) -> None:
    identities = sorted(
        {(os.fstat(fd).st_dev, os.fstat(fd).st_ino) for fd in opened.values()}
    )
    network_namespace = os.stat("/proc/self/ns/net").st_ino
    process_namespace = os.stat("/proc/self/ns/pid").st_ino
    code = (
        "import json,os; expected={tuple(x) for x in json.loads("
        + repr(json.dumps(identities))
        + ")}; "
        + f"outer_net={network_namespace}; outer_pid={process_namespace}; "
        "found=[]; "
        "\nfor name in os.listdir('/proc/self/fd'):\n"
        " try:\n  info=os.stat('/proc/self/fd/'+name); ident=(info.st_dev,info.st_ino)\n"
        " except OSError: continue\n"
        " if ident in expected: found.append((int(name),ident))\n"
        "if found: raise SystemExit(f'source FDs leaked into Basic Memory namespace: {found!r}')\n"
        "if os.stat('/proc/self/ns/net').st_ino == outer_net: raise SystemExit('network namespace was not isolated')\n"
        "if os.stat('/proc/self/ns/pid').st_ino == outer_pid: raise SystemExit('process namespace was not isolated')\n"
        "if not os.path.isfile('/state/home/state-file-replacement-probe'): raise SystemExit('dedicated state canary missing')\n"
        "if os.path.exists('/workspace/private/private-canary.md'): raise SystemExit('private companion path appeared in workspace')\n"
        "if os.path.exists('/inputs/repository'): raise SystemExit('validation-only repository appeared in child')\n"
        "print('validated source FDs closed in Bwrap child')"
    )
    status, stdout, stderr = spawn_bwrap(
        fixture,
        entries,
        opened,
        snapshot,
        [str(fixture.runtime_python), "-c", code],
        timeout=20,
    )
    if status != 0 or "validated source FDs closed" not in stdout:
        raise RuntimeError(f"descriptor closure check failed: {stdout} {stderr}")


async def check_mcp_session(
    process: subprocess.Popen[bytes], fixture: argparse.Namespace
) -> None:
    import anyio
    from mcp.client.session import ClientSession
    from mcp.client.stdio import _parse_line
    from mcp.shared.message import SessionMessage

    frame_limit = 24 * 1024 * 1024
    session_byte_limit = 64 * 1024 * 1024
    frame_timeout = 30
    loop = asyncio.get_running_loop()
    read_transport = write_transport = stderr_transport = None
    write_pipe = None
    stderr_task = None
    stderr_overflow = asyncio.Event()
    stdout_finished = asyncio.Event()
    session_finished = asyncio.Event()
    byte_counts = {"stdout": 0, "stdin": 0}
    captured_stderr = bytearray()
    failure: BaseException | None = None

    async def abort_process() -> None:
        if process.returncode is None:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            try:
                await asyncio.to_thread(process.wait, timeout=2)
            except subprocess.TimeoutExpired:
                try:
                    process.kill()
                except ProcessLookupError:
                    pass
                try:
                    await asyncio.to_thread(process.wait, timeout=2)
                except subprocess.TimeoutExpired:
                    pass

    async def close_transport(transport: Any, stream: Any) -> None:
        if transport is not None:
            transport.close()
        if stream is not None:
            try:
                stream.close()
            except OSError:
                pass

    try:
        reader = asyncio.StreamReader(limit=frame_limit + 1)
        read_protocol = asyncio.StreamReaderProtocol(reader)
        read_transport, _ = await loop.connect_read_pipe(
            lambda: read_protocol, process.stdout
        )
        write_reader = asyncio.StreamReader()
        write_protocol = asyncio.StreamReaderProtocol(write_reader)
        write_transport, write_protocol = await loop.connect_write_pipe(
            lambda: write_protocol, process.stdin
        )
        write_pipe = asyncio.StreamWriter(
            write_transport, write_protocol, write_reader, loop
        )
        stderr_reader = asyncio.StreamReader(limit=64 * 1024)
        stderr_protocol = asyncio.StreamReaderProtocol(stderr_reader)
        stderr_transport, _ = await loop.connect_read_pipe(
            lambda: stderr_protocol, process.stderr
        )

        async def drain_stderr() -> None:
            while chunk := await stderr_reader.read(64 * 1024):
                remaining = max(0, OUTPUT_CAP - len(captured_stderr))
                captured_stderr.extend(chunk[:remaining])
                if len(chunk) > remaining:
                    stderr_overflow.set()

        stderr_task = asyncio.create_task(drain_stderr())
        read_send, read_receive = anyio.create_memory_object_stream[
            SessionMessage | Exception
        ](0)
        write_send, write_receive = anyio.create_memory_object_stream[SessionMessage](0)

        def add_bytes(direction: str, amount: int) -> None:
            byte_counts[direction] += amount
            if byte_counts[direction] > session_byte_limit:
                raise RuntimeError(f"MCP {direction} exceeded the session byte limit")

        async def stdout_pump() -> None:
            async with read_send:
                try:
                    while True:
                        try:
                            line = await asyncio.wait_for(
                                reader.readline(), timeout=frame_timeout
                            )
                        except ValueError as error:
                            if "limit" in str(error).lower():
                                raise RuntimeError(
                                    "MCP stdout frame exceeded the frame byte limit"
                                ) from error
                            raise
                        if not line:
                            return
                        if len(line) > frame_limit:
                            raise RuntimeError(
                                "MCP stdout frame exceeded the frame byte limit"
                            )
                        if not line.endswith(b"\n"):
                            raise RuntimeError(
                                "MCP stdout ended with an unterminated frame"
                            )
                        add_bytes("stdout", len(line))
                        text = line.decode("utf-8", errors="strict").rstrip("\r\n")
                        message = _parse_line(text)
                        if isinstance(message, Exception):
                            raise TypeError(
                                "MCP stdout contained invalid JSON-RPC"
                            ) from message
                        if not session_finished.is_set():
                            try:
                                await read_send.send(message)
                            except anyio.BrokenResourceError:
                                if not session_finished.is_set():
                                    raise
                finally:
                    stdout_finished.set()

        async def stdin_pump() -> None:
            async with write_receive:
                async for message in write_receive:
                    payload = (
                        message.message.model_dump_json(
                            by_alias=True, exclude_unset=True
                        )
                        + "\n"
                    ).encode("utf-8")
                    if len(payload) > frame_limit:
                        raise RuntimeError(
                            "MCP stdin frame exceeded the frame byte limit"
                        )
                    add_bytes("stdin", len(payload))
                    write_pipe.write(payload)
                    await asyncio.wait_for(write_pipe.drain(), timeout=frame_timeout)

        async def stderr_overflow_watch() -> None:
            overflow_wait = asyncio.create_task(stderr_overflow.wait())
            stdout_wait = asyncio.create_task(stdout_finished.wait())
            waiters = (overflow_wait, stdout_wait)
            try:
                done, _ = await asyncio.wait(
                    waiters, return_when=asyncio.FIRST_COMPLETED
                )
                if overflow_wait in done and stderr_overflow.is_set():
                    raise RuntimeError("Basic Memory MCP stderr exceeded capture cap")
            finally:
                for task in waiters:
                    if not task.done():
                        task.cancel()
                await asyncio.gather(*waiters, return_exceptions=True)

        async with anyio.create_task_group() as group:
            group.start_soon(stdout_pump)
            group.start_soon(stdin_pump)
            group.start_soon(stderr_overflow_watch)
            try:
                async with ClientSession(read_receive, write_send) as session:
                    initialized = await session.initialize()
                    if not initialized.protocol_version:
                        raise AssertionError(
                            "topology-bound Basic Memory failed MCP initialization"
                        )
                    tools = {tool.name for tool in (await session.list_tools()).tools}
                    if not {"bm_search", "bm_read"}.issubset(tools):
                        raise AssertionError(
                            f"Basic Memory omitted tools: {sorted(tools)!r}"
                        )
                    search = await session.call_tool(
                        "bm_search",
                        {
                            "query": fixture.public_marker,
                            "mode": "semantic",
                            "project": owned.PROJECT_NAME,
                            "page_size": 10,
                        },
                    )
                    if (
                        search.is_error
                        or owned.PUBLIC_NOTE
                        not in search.model_dump_json(by_alias=True)
                    ):
                        raise AssertionError(
                            f"public synthetic note was absent: {search.model_dump_json(by_alias=True)}"
                        )
                    read = await session.call_tool(
                        "bm_read",
                        {
                            "identifier": owned.PUBLIC_NOTE,
                            "project": owned.PROJECT_NAME,
                        },
                    )
                    read_body = "\n".join(
                        block.text
                        for block in read.content
                        if getattr(block, "type", None) == "text"
                    )
                    if read.is_error or fixture.public_marker not in read_body:
                        raise AssertionError(
                            "public canary was absent from Basic Memory MCP read"
                        )
                    private_search = await session.call_tool(
                        "bm_search",
                        {
                            "query": fixture.private_body_marker,
                            "mode": "text",
                            "project": owned.PROJECT_NAME,
                            "page_size": 10,
                            "output_format": "json",
                        },
                    )
                    if private_search.is_error:
                        raise AssertionError("private-canary absence search errored")
                    private_entries = owned.search_entries(private_search)
                    serialized = json.dumps(private_entries, sort_keys=True)
                    if (
                        any(
                            item.get("file_path") != owned.PUBLIC_NOTE
                            for item in private_entries
                        )
                        or owned.PRIVATE_NOTE in serialized
                        or fixture.private_body_marker in serialized
                    ):
                        raise AssertionError(
                            f"private canary appeared in MCP search: {serialized}"
                        )
                    private_read = await session.call_tool(
                        "bm_read",
                        {
                            "identifier": owned.PRIVATE_NOTE,
                            "project": owned.PROJECT_NAME,
                        },
                    )
                    response = private_read.model_dump_json(by_alias=True)
                    if not private_read.is_error or "NOT_FOUND" not in response:
                        raise AssertionError(
                            f"private read was not missing: {response}"
                        )
                    if fixture.private_body_marker in response:
                        raise AssertionError(
                            "private body marker appeared in private read"
                        )
            except BaseException:
                await write_send.aclose()
                await read_receive.aclose()
                group.cancel_scope.cancel()
                raise
            else:
                session_finished.set()
                await write_send.aclose()
                await read_receive.aclose()
                write_pipe.close()
    except BaseException as error:  # noqa: BLE001 - preserve cancellation and original cleanup failures.
        failure = error
    finally:
        if failure is not None:
            await abort_process()
        if write_pipe is not None:
            if not write_pipe.is_closing():
                write_pipe.close()
            try:
                await asyncio.wait_for(write_pipe.wait_closed(), timeout=5)
            except (BrokenPipeError, ConnectionResetError, TimeoutError):
                if failure is None:
                    failure = RuntimeError("MCP stdin transport did not close cleanly")
                    await abort_process()
        if stderr_task is not None:
            try:
                await asyncio.wait_for(stderr_task, timeout=30)
            except TimeoutError:
                if failure is None:
                    failure = TimeoutError(
                        "Basic Memory MCP stderr pipe did not reach EOF"
                    )
                await abort_process()
        if stderr_overflow.is_set() and failure is None:
            failure = RuntimeError("Basic Memory MCP stderr exceeded capture cap")
            await abort_process()
        if failure is None and process.returncode is None:
            try:
                await asyncio.to_thread(process.wait, timeout=30)
            except subprocess.TimeoutExpired:
                failure = TimeoutError("Basic Memory MCP did not exit after client EOF")
                await abort_process()
        await close_transport(read_transport, process.stdout)
        await close_transport(write_transport, process.stdin)
        await close_transport(stderr_transport, process.stderr)
        if process.returncode is None:
            await abort_process()

    if failure is not None:
        if stderr_overflow.is_set():
            raise RuntimeError(
                "Basic Memory MCP stderr exceeded capture cap"
            ) from failure
        raise failure
    if process.returncode != 0:
        raise RuntimeError(
            f"Basic Memory MCP exited {process.returncode}: "
            f"{bytes(captured_stderr).decode(errors='replace')}"
        )
    stderr_text = bytes(captured_stderr).decode("utf-8", errors="replace")
    lowered_stderr = stderr_text.lower()
    if "resourcewarning" in lowered_stderr or "exception ignored in" in lowered_stderr:
        raise RuntimeError(
            "Basic Memory MCP stderr contained a ResourceWarning or ignored exception:\n"
            + stderr_text
        )


def check_mcp_limits(
    fixture: argparse.Namespace,
    entries: list[dict[str, Any]],
    opened: dict[str, int],
    snapshot: topology.SourceSnapshot,
) -> None:
    def exception_text(error: BaseException) -> str:
        nested = getattr(error, "exceptions", ())
        return " ".join((str(error), *(exception_text(item) for item in nested)))

    def fake_mcp_server(
        *, late_frames: int = 0, frame_size: int = 0, malformed: bool = False
    ) -> str:
        payload = json.dumps(
            {
                "public_marker": fixture.public_marker,
                "public_note": owned.PUBLIC_NOTE,
                "private_marker": fixture.private_body_marker,
                "late_frames": late_frames,
                "frame_size": frame_size,
                "malformed": malformed,
            },
            separators=(",", ":"),
        )
        code_lines = [
            "import json,sys",
            f"cfg=json.loads({payload!r}); tools=['bm_search','bm_read']",
            "for line in sys.stdin:",
            " msg=json.loads(line); ident=msg.get('id'); method=msg.get('method')",
            " if ident is None: continue",
            " if method=='initialize': result={'protocolVersion':'2025-03-26','capabilities':{'tools':{}},'serverInfo':{'name':'synthetic','version':'1'}}",
            " elif method=='tools/list': result={'tools':[{'name':name,'inputSchema':{'type':'object'}} for name in tools]}",
            " elif method=='tools/call':",
            "  params=msg.get('params',{}); name=params.get('name'); args=params.get('arguments',{})",
            "  if name=='bm_search' and args.get('query')==cfg['public_marker']: result={'content':[{'type':'text','text':cfg['public_marker']}],'structuredContent':{'results':[{'file_path':cfg['public_note']}]}}",
            "  elif name=='bm_search': result={'content':[{'type':'text','text':'[]'}],'structuredContent':{'results':[]}}",
            "  elif name=='bm_read' and args.get('identifier')==cfg['public_note']: result={'content':[{'type':'text','text':cfg['public_marker']}] }",
            "  else: result={'content':[{'type':'text','text':'NOT_FOUND'}],'isError':True}",
            " else: raise SystemExit('unexpected MCP request: '+str(method))",
            " print(json.dumps({'jsonrpc':'2.0','id':ident,'result':result},separators=(',',':')),flush=True)",
            "late={'jsonrpc':'2.0','method':'notifications/message','params':{'data':'late'}}",
            "print(json.dumps(late,separators=(',',':')),flush=True)",
            "if cfg['malformed']: print('not JSON',flush=True)",
            "if cfg['late_frames']:",
            " data='x'*cfg['frame_size']",
            " for _ in range(cfg['late_frames']):",
            "  msg={'jsonrpc':'2.0','method':'notifications/message','params':{'data':data}}",
            "  print(json.dumps(msg,separators=(',',':')),flush=True)",
        ]
        return "\n".join(code_lines) + "\n"

    cases = (
        (
            "stdout frame limit",
            "import os; os.write(1, b'x' * (24 * 1024 * 1024 + 2))",
            "mcp stdout frame exceeded the frame byte limit",
            False,
        ),
        (
            "unterminated stdout frame",
            "import os; os.write(1, b'{}')",
            "unterminated frame",
            False,
        ),
        (
            "stderr capture overflow",
            "import os,time; os.write(2, b'x' * (128 * 1024 + 1)); time.sleep(60)",
            "stderr exceeded capture cap",
            False,
        ),
        (
            "late valid notification",
            fake_mcp_server(),
            "",
            True,
        ),
        (
            "late aggregate stdout limit",
            fake_mcp_server(late_frames=3, frame_size=23 * 1024 * 1024),
            "session byte limit",
            False,
        ),
        (
            "late malformed stdout",
            fake_mcp_server(malformed=True),
            "invalid json-rpc",
            False,
        ),
    )
    for label, code, expected, should_succeed in cases:
        process = start_bwrap(
            fixture,
            entries,
            opened,
            snapshot,
            [str(fixture.runtime_python), "-c", code],
            stdin=subprocess.PIPE,
        )
        failure: BaseException | None = None
        try:
            asyncio.run(
                asyncio.wait_for(check_mcp_session(process, fixture), timeout=45)
            )
        except BaseException as error:  # noqa: BLE001 - test must observe expected rejection.
            failure = error
        finally:
            if process.returncode is None:
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=2)
            for stream in (process.stdin, process.stdout, process.stderr):
                if stream is not None:
                    stream.close()
        if should_succeed:
            if failure is not None:
                raise RuntimeError(f"{label} control failed: {exception_text(failure)}")
            print("bounded MCP relay drained late valid notification")
            continue
        if failure is None or expected not in exception_text(failure).lower():
            raise RuntimeError(
                f"{label} control failed to reject for the expected reason: {failure!r}"
            )
        print(f"bounded MCP relay rejected {label}")


def worker(config_path: str, mount: str, umount: str, outer_fd: int) -> int:
    require_separate_namespace(outer_fd)
    data = json.loads(Path(config_path).read_text(encoding="utf-8"))
    fixture_data = data["fixture"]
    path_fields = {
        "repository",
        "generation",
        "source_root",
        "mirror_root",
        "manifest",
        "state",
        "private_canary",
        "runtime_python",
        "basic_memory",
        "bubblewrap",
        "model_cache",
        "store_paths_file",
        "git_executable",
        "resource_root",
        "helper_home",
    }
    fixture_values = {
        key: Path(value) if key in path_fields else value
        for key, value in fixture_data.items()
    }
    fixture = argparse.Namespace(**fixture_values)
    owned.validate_helper_inputs(
        argparse.Namespace(
            **{
                **vars(fixture),
                "helper_mode": "run",
                "command": [],
                "timeout": 20,
                "read_only": True,
                "canary_port": 0,
            }
        )
    )
    owned.verify_manifest(fixture, "--verify-manifest")

    private = command([mount, "--make-rprivate", "/"])
    if private.returncode:
        if mount_probe.capability_unavailable(private.stderr):
            print(
                f"SKIP: private mount propagation unavailable: {private.stderr.strip()}"
            )
            return SKIP
        raise RuntimeError(
            f"could not privatize mount propagation: {private.stderr.strip()}"
        )

    mount_root = Path(data["mount_root"])
    mount_root.mkdir()
    validation_root = mount_root / "sources"
    validation_root.mkdir()
    entries = entries_for(fixture, validation_root)
    mounted: list[Path] = []
    opened: dict[str, int] = {}
    state_nested = fixture.state / "home" / "topology-nested-file"
    state_nested.touch()
    try:
        for entry in entries:
            source = Path(entry["source"])
            target = entry["target"]
            if entry["kind"] == "directory":
                target.mkdir(parents=True)
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
                target.touch()
            mount_source(mount, source, target, mounted)

        opened, snapshot = open_and_capture(entries)
        validate_bound_sources(entries, opened, snapshot)
        print(
            f"topology accepted {len(opened)} actual directory/file descriptors "
            f"across {len({source.descriptor.mount_id for source in snapshot.sources})} mounts"
        )

        check_file_alias(mount, umount, entries, mount_root)
        check_nested_file_mount(mount, umount, entries, opened)
        check_source_replacement(entries, opened)
        topology.validate_source_topology(snapshot)
        print("file alias, nested mount, and source replacement controls: rejected")

        verify_code = (
            "import errno; "
            "p='/workspace/.topology-readonly-write'; "
            "\ntry:\n open(p,'wb').write(b'x')\n"
            "except OSError as e:\n"
            " if e.errno != errno.EROFS: raise\n"
            " print('workspace rejected writes with EROFS')\n"
            "else: raise SystemExit('workspace accepted a write')"
        )
        status, stdout, stderr = spawn_bwrap(
            fixture,
            entries,
            opened,
            snapshot,
            [str(fixture.runtime_python), "-c", verify_code],
            timeout=20,
        )
        if status != 0 or "EROFS" not in stdout:
            raise RuntimeError(f"workspace read-only control failed: {stdout} {stderr}")
        if (fixture.mirror_root / ".topology-readonly-write").exists():
            raise RuntimeError("read-only control modified the source mirror")

        check_fd_reuse_rejected(fixture, entries, opened, snapshot)
        print("descriptor reuse in preexec was rejected by identity check")
        assert_source_fd_closure(fixture, entries, opened, snapshot)
        check_mcp_limits(fixture, entries, opened, snapshot)

        for command_args in (
            [
                str(fixture.basic_memory),
                "project",
                "add",
                owned.PROJECT_NAME,
                "/workspace",
                "--default",
                "--no-wait",
                "--local",
            ],
            [str(fixture.basic_memory), "project", "index", owned.PROJECT_NAME],
        ):
            status, stdout, stderr = spawn_bwrap(
                fixture, entries, opened, snapshot, command_args, timeout=120
            )
            if status != 0:
                raise RuntimeError(f"Basic Memory setup failed: {stdout} {stderr}")
        server = start_bwrap(
            fixture,
            entries,
            opened,
            snapshot,
            [
                str(fixture.basic_memory),
                "mcp",
                "--transport",
                "stdio",
                "--project",
                owned.PROJECT_NAME,
            ],
            stdin=subprocess.PIPE,
        )
        try:
            asyncio.run(
                asyncio.wait_for(check_mcp_session(server, fixture), timeout=180)
            )
        finally:
            if server.poll() is None:
                try:
                    os.killpg(server.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                server.wait(timeout=3)
        print("Basic Memory MCP served the synthetic public note through validated FDs")
    finally:
        for fd in opened.values():
            os.close(fd)
        if mounted:
            unmount_all(umount, mounted)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-python", type=Path, required=True)
    parser.add_argument("--basic-memory", type=Path, required=True)
    parser.add_argument("--bubblewrap", type=Path, required=True)
    parser.add_argument("--model-cache", type=Path, required=True)
    arguments = parser.parse_args()

    for label, path in (
        ("runtime Python", arguments.runtime_python),
        ("Basic Memory", arguments.basic_memory),
        ("Bubblewrap", arguments.bubblewrap),
        ("model cache", arguments.model_cache),
    ):
        if not path.is_absolute() or not path.exists():
            raise RuntimeError(f"missing absolute {label} path: {path}")
    git_string = shutil.which("git")
    unshare = shutil.which("unshare")
    mount = shutil.which("mount")
    umount = shutil.which("umount")
    if not git_string or not unshare or not mount or not umount:
        print("SKIP: Git and util-linux unshare/mount/umount are required")
        return SKIP
    git = Path(git_string).resolve(strict=True)
    resource_root = Path(__file__).resolve().parents[1]
    store_roots = (
        mount_probe.store_root(arguments.runtime_python.resolve(strict=True)),
        mount_probe.store_root(arguments.model_cache.resolve(strict=True)),
        mount_probe.store_root(arguments.bubblewrap.resolve(strict=True)),
        mount_probe.store_root(git),
    )
    roots = subprocess.run(
        [
            "nix-store",
            "--query",
            "--requisites",
            *(str(path) for path in store_roots),
        ],
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )
    if roots.returncode:
        raise RuntimeError(f"Nix closure query failed: {roots.stderr.strip()}")

    with tempfile.TemporaryDirectory(prefix="owned-topology-mcp-") as directory:
        root = Path(directory)
        store_manifest = root / "store-paths.txt"
        store_manifest.write_text(roots.stdout, encoding="utf-8")
        environment = {
            "PATH": os.pathsep.join(
                (str(arguments.runtime_python.parent), str(git.parent))
            ),
            "HOME": str(root),
            "PYTHONDONTWRITEBYTECODE": "1",
            "PYTHONNOUSERSITE": "1",
        }
        harness = argparse.Namespace(
            runtime_python=arguments.runtime_python,
            basic_memory=arguments.basic_memory,
            bubblewrap=arguments.bubblewrap,
            model_cache=arguments.model_cache,
            store_paths_file=store_manifest,
            resource_root=resource_root,
            canary_port=0,
            environment=environment,
        )
        marker = "topology-public-canary-" + os.urandom(12).hex()
        private_marker = "topology-private-canary-" + os.urandom(16).hex()
        fixture = owned.prepare_fixture(harness, root, git, marker, private_marker)
        config = {
            "mount_root": str(root / "worker-mounts"),
            "fixture": {
                key: str(value) if isinstance(value, Path) else value
                for key, value in vars(fixture).items()
                if key not in {"environment"}
            }
            | {"environment": fixture.environment},
        }
        config_path = root / "worker-config.json"
        config_path.write_text(
            json.dumps(config, separators=(",", ":")), encoding="utf-8"
        )
        preflight = command(
            [
                unshare,
                "--user",
                "--map-root-user",
                "--mount",
                "--",
                str(arguments.runtime_python),
                "-c",
                "pass",
            ]
        )
        if preflight.returncode:
            if mount_probe.capability_unavailable(preflight.stderr):
                print(
                    f"SKIP: private namespace unavailable: {preflight.stderr.strip()}"
                )
                return SKIP
            raise RuntimeError(
                f"namespace preflight failed: {preflight.stderr.strip()}"
            )

        outer_fd = os.open("/proc/self/ns/mnt", os.O_RDONLY | os.O_CLOEXEC)
        try:
            fixed_worker = (
                "import runpy,sys\n"
                "p=runpy.run_path(sys.argv[1])\n"
                "try: status=p['worker'](sys.argv[2],sys.argv[3],sys.argv[4],int(sys.argv[5]))\n"
                "except Exception as e: print(f'FAIL: {e}',file=sys.stderr); raise SystemExit(1)\n"
                "raise SystemExit(status)\n"
            )
            result = command(
                [
                    unshare,
                    "--user",
                    "--map-root-user",
                    "--mount",
                    "--",
                    str(arguments.runtime_python),
                    "-W",
                    "error",
                    "-c",
                    fixed_worker,
                    str(Path(__file__).resolve()),
                    str(config_path),
                    mount,
                    umount,
                    str(outer_fd),
                ],
                pass_fds=(outer_fd,),
                timeout=300,
            )
        finally:
            os.close(outer_fd)
        print(result.stdout, end="")
        lowered_stderr = result.stderr.lower()
        if (
            "resourcewarning" in lowered_stderr
            or "exception ignored in" in lowered_stderr
        ):
            raise RuntimeError(
                "worker stderr contained a ResourceWarning or ignored exception:\n"
                + result.stderr
            )
        if result.returncode == SKIP:
            if result.stderr:
                print(result.stderr, end="", file=sys.stderr)
            return SKIP
        if result.returncode:
            print(result.stderr, end="", file=sys.stderr)
            return result.returncode
        if result.stderr:
            print(result.stderr, end="", file=sys.stderr)
        return 0


if __name__ == "__main__":
    try:
        if len(sys.argv) != 1 and sys.argv[1] == "--worker":
            raise RuntimeError("worker entry is internal to the fixed unshare command")
        raise SystemExit(main())
    except (OSError, RuntimeError, ValueError, topology.SourceTopologyError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        raise SystemExit(1) from error
