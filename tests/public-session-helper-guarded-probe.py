#!/usr/bin/env python3
"""Run the internal public-session helper with synthetic data in private namespaces.

This probe skips only when the no-mount user/mount namespace preflight is
unavailable. Once that preflight succeeds, every helper setup or MCP failure
is an error. No host-mount fallback is attempted.
"""

from __future__ import annotations

import fcntl
import hashlib
import importlib.util
import json
import os
import platform
import selectors
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

NS_GET_USERNS = 0xB701
NS_GET_NSTYPE = 0xB703
CLONE_NEWNS = 0x00020000
CLONE_NEWUSER = 0x10000000
CAPTURE_LIMIT = 1024 * 1024
FRAME_LIMIT = 256 * 1024
DEADLINE = 300
PUBLIC_NOTE = "synthetic-public-note.md"
PRIVATE_NOTE = "skills/private-companion.md"
HELPER_PATH = Path(__file__).resolve().parents[1] / "build/public-session-helper.py"
HELPER_SPEC = importlib.util.spec_from_file_location(
    "guarded_public_session_helper", HELPER_PATH
)
assert HELPER_SPEC is not None and HELPER_SPEC.loader is not None
HELPER = importlib.util.module_from_spec(HELPER_SPEC)
sys.modules[HELPER_SPEC.name] = HELPER
HELPER_SPEC.loader.exec_module(HELPER)


class ProbeError(RuntimeError):
    """A guarded helper run failed after namespace capability preflight."""


def resolve_executable(name: str) -> Path:
    found = shutil.which(name)
    if found is None:
        raise ProbeError(f"required executable is unavailable: {name}")
    path = Path(found).resolve(strict=True)
    metadata = path.stat()
    if not stat.S_ISREG(metadata.st_mode) or not os.access(path, os.X_OK):
        raise ProbeError(f"required executable is not a regular executable: {path}")
    if len(path.parents) < 3 or path.parents[2] != Path("/nix/store"):
        raise ProbeError(f"required executable is outside the Nix store: {path}")
    return path


def require_same_package(paths: tuple[Path, ...], package_suffix: str) -> None:
    roots = {path.parents[1] for path in paths}
    if len(roots) != 1:
        raise ProbeError("fixed tools do not share one Nix package output")
    root = next(iter(roots))
    if not root.name.endswith(package_suffix):
        raise ProbeError(f"fixed tools do not come from *-{package_suffix}: {root}")


def current_nix_system() -> str:
    machine = platform.machine()
    arch = {"x86_64": "x86_64", "amd64": "x86_64", "aarch64": "aarch64", "arm64": "aarch64"}.get(machine)
    if arch is None or sys.platform != "linux":
        raise ProbeError(f"unsupported host for pinned Nix outputs: {machine}/{sys.platform}")
    return f"{arch}-linux"


def pinned_output(package: str, nix: Path) -> Path:
    """The realized store path of one pinned flake package for THIS host.

    The pin must follow the running architecture: a hardcoded x86_64-linux
    attribute evaluates fine on any host but can never be realized on an
    aarch64 machine, so the fixture would wait on a store path that no
    native build produces.
    """
    return nix_output(f".#packages.{current_nix_system()}.{package}.outPath", nix)


def nix_output(attribute: str, nix: Path) -> Path:
    status, stdout, stderr = run_bounded(
        [str(nix), "eval", "--raw", attribute],
        timeout=120,
        env=os.environ.copy(),
    )
    if status:
        raise ProbeError(
            f"could not evaluate pinned flake output {attribute}: "
            f"{stderr.decode(errors='replace')}"
        )
    return Path(stdout.decode("utf-8", errors="strict").strip()).resolve(strict=True)


def namespace_fds() -> tuple[int, int, int, int]:
    mount_fd = os.open("/proc/self/ns/mnt", os.O_RDONLY | os.O_CLOEXEC)
    try:
        user_fd = os.open("/proc/self/ns/user", os.O_RDONLY | os.O_CLOEXEC)
    except BaseException:
        os.close(mount_fd)
        raise
    try:
        if fcntl.ioctl(mount_fd, NS_GET_NSTYPE) != CLONE_NEWNS:
            raise ProbeError("parent mount descriptor is not a mount namespace")
        if fcntl.ioctl(user_fd, NS_GET_NSTYPE) != CLONE_NEWUSER:
            raise ProbeError("parent user descriptor is not a user namespace")
        owner_fd = fcntl.ioctl(mount_fd, NS_GET_USERNS)
        try:
            owner_info = os.fstat(owner_fd)
            user_info = os.fstat(user_fd)
            if (owner_info.st_dev, owner_info.st_ino) != (
                user_info.st_dev,
                user_info.st_ino,
            ):
                raise ProbeError("parent mount namespace owner does not match user FD")
        finally:
            os.close(owner_fd)
        return mount_fd, user_fd, os.getuid(), os.getgid()
    except BaseException:
        os.close(mount_fd)
        os.close(user_fd)
        raise


def run_bounded(
    argv: list[str],
    *,
    timeout: float,
    pass_fds: tuple[int, ...] = (),
    input_bytes: bytes | None = None,
    env: dict[str, str] | None = None,
    own_process_group: bool = True,
) -> tuple[int, bytes, bytes]:
    process = subprocess.Popen(
        argv,
        stdin=subprocess.PIPE if input_bytes is not None else subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        close_fds=True,
        pass_fds=pass_fds,
        start_new_session=own_process_group,
        env=env
        or {"PATH": str(Path(sys.executable).parent), "LANG": "C", "LC_ALL": "C"},
    )
    selector = selectors.DefaultSelector()
    output: dict[Any, bytearray] = {}
    try:
        for stream in (process.stdout, process.stderr):
            if stream is not None:
                output[stream] = bytearray()
                selector.register(stream, selectors.EVENT_READ)
        if input_bytes is not None and process.stdin is not None:
            process.stdin.write(input_bytes)
            process.stdin.close()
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
                if sum(map(len, output.values())) + len(chunk) > CAPTURE_LIMIT:
                    raise ProbeError("bounded subprocess output exceeded its cap")
                output[stream].extend(chunk)
        process.wait(timeout=max(0.0, deadline - time.monotonic()))
        return (
            process.returncode,
            bytes(output[process.stdout]),
            bytes(output[process.stderr]),
        )
    except BaseException:
        if own_process_group:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        else:
            process.kill()
        try:
            process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            pass
        for stream in output:
            if not stream.closed:
                stream.close()
        raise
    finally:
        selector.close()


def namespace_preflight(
    unshare: Path,
    python: Path,
    mount_fd: int,
    user_fd: int,
    operator_uid: int,
    operator_gid: int,
) -> bool:
    code = (
        "import fcntl,os,sys; "
        "m,u,uid,gid=map(int,sys.argv[1:]); "
        "assert fcntl.ioctl(m,0xB703)==0x20000; "
        "assert fcntl.ioctl(u,0xB703)==0x10000000; "
        "cm=os.open('/proc/self/ns/mnt',os.O_RDONLY|os.O_CLOEXEC); "
        "cu=os.open('/proc/self/ns/user',os.O_RDONLY|os.O_CLOEXEC); "
        "assert os.fstat(cm).st_ino!=os.fstat(m).st_ino; "
        "assert os.fstat(cu).st_ino!=os.fstat(u).st_ino; "
        "assert os.geteuid()==0; "
        "assert open('/proc/self/uid_map').read().split()==['0',str(uid),'1']; "
        "assert open('/proc/self/gid_map').read().split()==['0',str(gid),'1']; "
        "owner=fcntl.ioctl(cm,0xB701); "
        "assert os.fstat(owner).st_ino==os.fstat(cu).st_ino; "
        "os.close(owner); os.close(cm); os.close(cu); print('NAMESPACE_PREFLIGHT_OK')"
    )
    argv = [
        str(unshare),
        "--user",
        "--map-root-user",
        "--mount",
        "--propagation",
        "private",
        "--",
        str(python),
        "-c",
        code,
        str(mount_fd),
        str(user_fd),
        str(operator_uid),
        str(operator_gid),
    ]
    status, stdout, stderr = run_bounded(argv, timeout=15, pass_fds=(mount_fd, user_fd))
    if status == 0 and stdout.strip() == b"NAMESPACE_PREFLIGHT_OK":
        return True
    if b"NAMESPACE_PREFLIGHT_OK" in stdout:
        raise ProbeError(
            f"namespace preflight assertions failed: {stderr.decode(errors='replace')}"
        )
    if _is_unshare_capability_rejection(status, stdout, stderr):
        detail = stderr.decode("utf-8", errors="replace").strip()
        print(f"SKIP: kernel rejected no-mount namespace preflight: {detail}")
        return False
    if status != 0:
        detail = (stdout + stderr).decode(errors="replace").strip()
        raise ProbeError(f"namespace preflight failed unexpectedly: {detail}")
    raise ProbeError(f"namespace preflight returned unexpected output: {stdout!r}")


def _is_unshare_capability_rejection(status: int, stdout: bytes, stderr: bytes) -> bool:
    """Recognize only the fixed unshare utility's known syscall failures."""
    return (
        status != 0
        and not stdout.strip()
        and stderr.strip()
        in {
            b"unshare: unshare failed: Operation not permitted",
            b"unshare: unshare failed: Permission denied",
        }
    )


def write_config(path: Path, values: dict[str, str]) -> None:
    path.write_text(json.dumps(values, sort_keys=True), encoding="utf-8")
    path.chmod(0o600)


def run_checked(
    argv: list[str], *, timeout: float, env: dict[str, str] | None = None
) -> bytes:
    status, stdout, stderr = run_bounded(argv, timeout=timeout, env=env)
    if status:
        raise ProbeError(
            f"command failed ({status}): {stdout.decode(errors='replace')} "
            f"{stderr.decode(errors='replace')}"
        )
    return stdout


def create_public_snapshot(
    git: Path,
    repository: Path,
    source_root: Path,
    mirror_root: Path,
    public_marker: str,
    private_marker: str,
    *,
    include_skill: bool = False,
) -> str:
    vault = repository / "library"
    public = vault / "public"
    private = vault / "private"
    public.mkdir(parents=True)
    (private / "skills").mkdir(parents=True)
    (public / PUBLIC_NOTE).write_text(
        "---\npermalink: sot-fixtures/synthetic-public-note\n"
        "id: synthetic-public-note\ntype: note\nvisibility: public\n---\n\n"
        f"# Synthetic Public Note\n\nPublic marker: {public_marker}\n",
        encoding="utf-8",
    )
    (private / PRIVATE_NOTE).write_text(
        ("---\nid: skill-private-companion\ntype: skill\ntitle: Synthetic Private Companion\n"
         "created: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\n"
         "visibility: private\nlifecycle: active\nstatus: active\ndescription: Synthetic private companion.\n"
         "tools: []\nagents: [pi, claude]\nsecrets: []\nversion: 1\ntags: []\n---\n\n"
         f"{private_marker}\n"),
        encoding="utf-8",
    )
    if include_skill:
        rules = public / "rules"
        rules.mkdir()
        (rules / "synthetic.md").write_text(
            "---\nid: rule-synthetic\ntype: rule\ntitle: Synthetic Rule\n"
            "created: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\n"
            "visibility: public\nlifecycle: active\ntags: []\nversion: 1\n"
            "scope: {projects: [source-of-truth], languages: [rust]}\n"
            "summary: Synthetic scoped rule.\n---\n\nSynthetic rule body.\n", encoding="utf-8"
        )
        skills = public / "skills"
        skills.mkdir()
        (skills / "synthetic.md").write_text(
            "---\nid: skill-synthetic\ntype: skill\ntitle: Synthetic Skill\n"
            'created: "2026-12-03"\nmodified: "2026-12-03"\nauthor: manual\nsource_tool: manual\n'
            "visibility: public\nlifecycle: active\nstatus: active\ndescription: Synthetic fixture skill.\n"
            "tools: []\nagents: [pi, claude]\nsecrets: []\ncompanion: skill-private-companion\n"
            "version: 1\ntags: []\n---\n\nSynthetic skill body.\n",
            encoding="utf-8",
        )
        bundle = skills / "synthetic-bundle"
        (bundle / "references").mkdir(parents=True)
        metadata = {
            "id": "skill-synthetic-bundle", "type": "skill", "title": "Synthetic bundle",
            "created": "2026-12-03", "modified": "2026-12-03", "author": "manual", "source_tool": "manual",
            "visibility": "public", "lifecycle": "active", "tags": [], "version": 1,
            "status": "active", "tools": [], "agents": ["pi", "claude"], "secrets": [],
        }
        sot = json.dumps(metadata, separators=(",", ":"))
        (bundle / "SKILL.md").write_text(
            "---\nname: synthetic-bundle\n"
            "id: skill-synthetic-bundle\ntype: skill\nvisibility: public\n"
            "description: Use when asked whether synthetic public bundle delivery succeeded.\n"
            f"metadata:\n  sot: '{sot}'\n---\n\n"
            "For these checks, read `references/guide.md` relative to the directory containing this SKILL.md. "
            "Report the exact synthetic marker from the reference and do not guess.\n",
            encoding="utf-8",
        )
        (bundle / "references/guide.md").write_text(
            "---\nid: guide-synthetic-bundle\ntype: note\nvisibility: public\n---\n\n"
            "Synthetic sidecar content.\n", encoding="utf-8"
        )
    run_checked([str(git), "-C", str(repository), "init", "--quiet"], timeout=20)
    run_checked([str(git), "-C", str(repository), "add", "library"], timeout=20)
    run_checked(
        [
            str(git),
            "-C",
            str(repository),
            "-c",
            "user.name=Synthetic Public Probe",
            "-c",
            "user.email=public-probe@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "synthetic public generation",
        ],
        timeout=20,
    )
    commit = (
        run_checked([str(git), "-C", str(repository), "rev-parse", "HEAD"], timeout=20)
        .decode("ascii", errors="strict")
        .strip()
    )
    source_public = source_root / "public"
    mirror_public = mirror_root / "public"
    shutil.copytree(public, source_public)
    shutil.copytree(public, mirror_public)
    return commit


def verify_public_snapshot(
    python: Path,
    verifier: Path,
    git: Path,
    repository: Path,
    commit: str,
    source_root: Path,
    mirror_root: Path,
    manifest: Path,
    *,
    write_manifest: bool,
    prepared_project: str = "sot-fixtures",
) -> bytes:
    args = [
        str(python),
        str(verifier),
        str(repository),
        commit,
        "library",
        str(source_root),
        str(mirror_root),
        "--prepared-shape",
        "--prepared-project",
        prepared_project,
    ]
    args.extend(
        ("--manifest-out", str(manifest))
        if write_manifest
        else ("--verify-manifest", str(manifest))
    )
    env = {
        "PATH": os.pathsep.join((str(python.parent), str(git.parent))),
        "LANG": "C",
        "LC_ALL": "C",
        "GIT_TERMINAL_PROMPT": "0",
        "PYTHONDONTWRITEBYTECODE": "1",
    }
    return run_checked(args, timeout=120, env=env)


def write_state_receipt(
    state: Path,
    public_generation: str,
    manifest_sha256: str,
    mirror_sha256: str,
    closure_sha256: str,
) -> None:
    receipt = {
        "schema": "sot-basic-memory-state-v2",
        "closure_manifest_sha256": closure_sha256,
        "public_generation": public_generation,
        "public_manifest_sha256": manifest_sha256,
        "public_mirror_sha256": mirror_sha256,
        "project": "sot-public",
        "project_root": "/workspace",
        "config_dir": "/state/config",
        "home": "/state/home",
    }
    path = state / "sot-public-state.json"
    path.write_text(
        json.dumps(receipt, ensure_ascii=True, sort_keys=True, separators=(",", ":"))
        + "\n",
        encoding="utf-8",
    )
    path.chmod(0o600)


def helper_public_mirror_digest(root: Path, generation: str) -> str:
    return HELPER._bound_tree_digest(root, generation, "public mirror")


def helper_state_digest(root: Path, generation: str) -> str:
    return HELPER._bound_tree_digest(root, generation, "dedicated state")


def require_helper_rejection(
    command: list[str],
    pass_fds: tuple[int, ...],
    config_path: Path,
    values: dict[str, str],
    expected_diagnostic: str,
) -> None:
    write_config(config_path, values)
    status, stdout, stderr = run_bounded(command, timeout=30, pass_fds=pass_fds)
    detail = (stdout + stderr).decode("utf-8", errors="replace")
    if status == 0 or expected_diagnostic not in detail:
        raise ProbeError(
            f"helper did not reject invalid generation-bound state as expected "
            f"(status {status}): {detail}"
        )


def prep_bwrap(
    bwrap: Path,
    runtime: Path,
    basic_memory: Path,
    model_cache: Path,
    closure: tuple[Path, ...],
    mirror: Path,
    state: Path,
    command: list[str],
) -> list[str]:
    argv = [str(bwrap), "--dir", "/nix", "--dir", "/nix/store"]
    for root in closure:
        argv.extend(("--ro-bind", str(root), str(root)))
    argv.extend(
        (
            # Basic Memory's initial project index adds frontmatter to files.
            # This is a disposable synthetic tree; the helper launch itself
            # uses the public mirror read-only.
            "--bind",
            str(mirror),
            "/workspace",
            "--bind",
            str(state),
            "/state",
            "--tmpfs",
            "/tmp",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--unshare-net",
            "--unshare-pid",
            "--die-with-parent",
            "--new-session",
            "--chdir",
            "/",
            "--clearenv",
            "--setenv",
            "PATH",
            str(runtime.parent),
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
            str(model_cache),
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
            "--",
            str(basic_memory),
            *command,
        )
    )
    return argv


def prepare_basic_memory(
    bwrap: Path,
    runtime: Path,
    basic_memory: Path,
    model_cache: Path,
    closure: tuple[Path, ...],
    mirror: Path,
    state: Path,
) -> None:
    for directory in (state / "home", state / "config", state / "cache"):
        directory.mkdir(parents=True, exist_ok=True)
    for command in (
        [
            "project",
            "add",
            "sot-public",
            "/workspace",
            "--default",
            "--no-wait",
            "--local",
        ],
        ["project", "index", "sot-public"],
    ):
        status, stdout, stderr = run_bounded(
            prep_bwrap(
                bwrap,
                runtime,
                basic_memory,
                model_cache,
                closure,
                mirror,
                state,
                command,
            ),
            timeout=240,
        )
        if status:
            raise ProbeError(
                f"synthetic Basic Memory preparation failed ({status}): "
                f"{stdout.decode(errors='replace')} {stderr.decode(errors='replace')}"
            )


def send_rpc(proc: subprocess.Popen[bytes], message: dict[str, Any]) -> None:
    if proc.stdin is None:
        raise ProbeError("helper stdin is unavailable")
    encoded = json.dumps(message, separators=(",", ":")).encode("utf-8") + b"\n"
    if len(encoded) > FRAME_LIMIT:
        raise ProbeError("outgoing MCP message exceeded the frame limit")
    proc.stdin.write(encoded)
    proc.stdin.flush()


def search_entries(reply: dict[str, Any]) -> list[dict[str, Any]]:
    result = reply.get("result")
    if not isinstance(result, dict):
        raise ProbeError("bm_search MCP reply has no result object")
    candidates = [result.get("structuredContent")]
    for block in result.get("content", []):
        if isinstance(block, dict) and isinstance(block.get("text"), str):
            try:
                candidates.append(json.loads(block["text"]))
            except json.JSONDecodeError:
                continue
    for candidate in candidates:
        if isinstance(candidate, dict) and isinstance(candidate.get("results"), list):
            entries = candidate["results"]
            if not all(isinstance(entry, dict) for entry in entries):
                raise ProbeError("bm_search result entries are malformed")
            return entries
    raise ProbeError("bm_search returned no JSON result entries")


def receive_rpc(
    proc: subprocess.Popen[bytes],
    request_id: int,
    deadline: float,
    selector: selectors.BaseSelector,
    buffers: dict[Any, bytearray],
    totals: dict[str, int],
) -> dict[str, Any]:
    while True:
        stdout = proc.stdout
        if stdout is None:
            raise ProbeError("helper stdout is unavailable")
        buffer = buffers[stdout]
        while b"\n" in buffer:
            line, _, remainder = buffer.partition(b"\n")
            buffer[:] = remainder
            if not line:
                continue
            if len(line) > FRAME_LIMIT:
                raise ProbeError("helper returned an oversized MCP frame")
            try:
                message = json.loads(line.decode("utf-8", errors="strict"))
            except (UnicodeError, json.JSONDecodeError) as error:
                raise ProbeError("helper returned malformed MCP JSON") from error
            if isinstance(message, dict) and message.get("id") == request_id:
                return message
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError("guarded helper MCP request exceeded deadline")
        ready = selector.select(remaining)
        if not ready:
            raise TimeoutError("guarded helper MCP request exceeded deadline")
        for key, _ in ready:
            stream = key.fileobj
            chunk = os.read(stream.fileno(), 64 * 1024)
            if not chunk:
                selector.unregister(stream)
                stream.close()
                if stream is stdout:
                    raise ProbeError("helper exited before its MCP response")
                continue
            name = "stdout" if stream is stdout else "stderr"
            totals[name] += len(chunk)
            if totals[name] > CAPTURE_LIMIT:
                raise ProbeError(f"helper {name} exceeded aggregate output cap")
            buffers[stream].extend(chunk)
            if stream is stdout and len(buffers[stream]) > FRAME_LIMIT:
                raise ProbeError("helper MCP frame exceeded the line limit")


def drain_shutdown(
    proc: subprocess.Popen[bytes],
    selector: selectors.BaseSelector,
    buffers: dict[Any, bytearray],
    totals: dict[str, int],
) -> None:
    if proc.stdin is not None and not proc.stdin.closed:
        proc.stdin.close()
    deadline = time.monotonic() + 15
    while selector.get_map():
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError("helper pipes did not close after MCP shutdown")
        ready = selector.select(remaining)
        if not ready:
            raise TimeoutError("helper pipes did not close after MCP shutdown")
        for key, _ in ready:
            stream = key.fileobj
            chunk = os.read(stream.fileno(), 64 * 1024)
            if not chunk:
                selector.unregister(stream)
                stream.close()
                continue
            name = "stdout" if stream is proc.stdout else "stderr"
            totals[name] += len(chunk)
            if totals[name] > CAPTURE_LIMIT:
                raise ProbeError(
                    f"helper {name} exceeded aggregate output cap at shutdown"
                )
            buffers[stream].extend(chunk)
    proc.wait(timeout=max(0.0, deadline - time.monotonic()))


def exercise_mcp(
    command: list[str],
    pass_fds: tuple[int, ...],
    public_marker: str,
    private_marker: str,
    *,
    supervised: bool = False,
) -> None:
    proc = subprocess.Popen(
        command,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        close_fds=True,
        pass_fds=pass_fds,
        start_new_session=True,
        env={"PATH": str(Path(sys.executable).parent), "LANG": "C", "LC_ALL": "C"},
    )
    selector = selectors.DefaultSelector()
    buffers: dict[Any, bytearray] = {}
    totals = {"stdout": 0, "stderr": 0}
    try:
        for stream in (proc.stdout, proc.stderr):
            if stream is not None:
                buffers[stream] = bytearray()
                selector.register(stream, selectors.EVENT_READ)
        deadline = time.monotonic() + DEADLINE
        send_rpc(
            proc,
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-03-26",
                    "capabilities": {},
                    "clientInfo": {
                        "name": "guarded-public-session-probe",
                        "version": "1",
                    },
                },
            },
        )
        initialized = receive_rpc(proc, 1, deadline, selector, buffers, totals)
        if "error" in initialized or not isinstance(initialized.get("result"), dict):
            raise ProbeError(f"MCP initialize failed: {initialized!r}")
        if proc.stdin is None:
            raise ProbeError("helper stdin is unavailable")
        proc.stdin.write(b'{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
        proc.stdin.flush()

        send_rpc(
            proc, {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}
        )
        tools_reply = receive_rpc(proc, 2, deadline, selector, buffers, totals)
        tool_names = {
            tool.get("name")
            for tool in tools_reply.get("result", {}).get("tools", [])
            if isinstance(tool, dict)
        }
        if not {"bm_search", "bm_read"}.issubset(tool_names):
            raise ProbeError(
                f"Basic Memory MCP tools are missing: {sorted(tool_names)!r}"
            )

        send_rpc(
            proc,
            {
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "bm_search",
                    "arguments": {
                        "query": public_marker,
                        "mode": "semantic",
                        "project": "sot-public",
                        "page_size": 10,
                        "output_format": "json",
                    },
                },
            },
        )
        search_reply = receive_rpc(proc, 3, deadline, selector, buffers, totals)
        search_result = search_reply.get("result")
        if not isinstance(search_result, dict) or search_result.get("isError"):
            raise ProbeError(f"public MCP search failed: {search_reply!r}")
        public_entries = search_entries(search_reply)
        if not any(
            entry.get("file_path") == PUBLIC_NOTE
            and public_marker in json.dumps(entry, ensure_ascii=False)
            for entry in public_entries
        ):
            raise ProbeError(
                "public MCP search did not return the synthetic note/canary"
            )

        send_rpc(
            proc,
            {
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "bm_read",
                    "arguments": {
                        "identifier": PUBLIC_NOTE,
                        "project": "sot-public",
                    },
                },
            },
        )
        read_reply = receive_rpc(proc, 4, deadline, selector, buffers, totals)
        read_result = read_reply.get("result")
        if (
            not isinstance(read_result, dict)
            or read_result.get("isError")
            or public_marker not in json.dumps(read_reply, ensure_ascii=False)
        ):
            raise ProbeError("public MCP read did not return the synthetic canary")

        send_rpc(
            proc,
            {
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {
                    "name": "bm_search",
                    "arguments": {
                        "query": private_marker,
                        "mode": "text",
                        "project": "sot-public",
                        "page_size": 10,
                        "output_format": "json",
                    },
                },
            },
        )
        private_reply = receive_rpc(proc, 5, deadline, selector, buffers, totals)
        private_search_result = private_reply.get("result")
        if not isinstance(private_search_result, dict) or private_search_result.get(
            "isError"
        ):
            raise ProbeError(f"private MCP search failed: {private_reply!r}")
        private_entries = search_entries(private_reply)
        private_entries_json = json.dumps(private_entries, ensure_ascii=False)
        unexpected_private_entries = [
            entry for entry in private_entries if entry.get("file_path") != PUBLIC_NOTE
        ]
        if (
            unexpected_private_entries
            or PRIVATE_NOTE in private_entries_json
            or private_marker in private_entries_json
        ):
            raise ProbeError("private search returned a companion path or canary")

        send_rpc(
            proc,
            {
                "jsonrpc": "2.0",
                "id": 6,
                "method": "tools/call",
                "params": {
                    "name": "bm_read",
                    "arguments": {
                        "identifier": PRIVATE_NOTE,
                        "project": "sot-public",
                    },
                },
            },
        )
        private_read = receive_rpc(proc, 6, deadline, selector, buffers, totals)
        private_read_json = json.dumps(private_read, ensure_ascii=False)
        private_read_result = private_read.get("result")
        content_text = " ".join(
            block.get("text", "")
            for block in (
                private_read_result.get("content", [])
                if isinstance(private_read_result, dict)
                else []
            )
            if isinstance(block, dict)
        )
        if (
            not isinstance(private_read_result, dict)
            or not private_read_result.get("isError")
            or "NOT_FOUND" not in content_text
            or private_marker in private_read_json
        ):
            raise ProbeError(
                "private read did not return NOT_FOUND without the body canary"
            )

        drain_shutdown(proc, selector, buffers, totals)
        if proc.returncode != 0:
            raise ProbeError(f"helper exited with status {proc.returncode}")
        stderr = b"".join(
            bytes(buffers[stream])
            for stream in (proc.stderr,)
            if stream is not None and stream in buffers
        )
        if b"ResourceWarning" in stderr or b"Exception ignored in" in stderr:
            raise ProbeError("helper emitted a resource warning during shutdown")
    except BaseException:
        if supervised and proc.poll() is None:
            try:
                proc.terminate()
            except ProcessLookupError:
                pass
            try:
                proc.wait(timeout=4)
            except subprocess.TimeoutExpired:
                pass
        if not supervised or proc.returncode is None:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            pass
        raise
    finally:
        for stream in (proc.stdin, proc.stdout, proc.stderr):
            if stream is not None and not stream.closed:
                stream.close()
        selector.close()


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    helper_path = root / "build/public-session-helper.py"
    if os.geteuid() == 0:
        raise ProbeError("run the guarded helper probe as an unprivileged user")
    if not os.environ.get("IN_NIX_SHELL"):
        raise ProbeError(
            "run this probe inside the repository's declared Nix develop shell"
        )
    nix = resolve_executable("nix")
    runtime = pinned_output("basic-memory-runtime-prototype", nix)
    model_cache = pinned_output("fastembed-model-cache-prototype", nix)
    mount = resolve_executable("mount")
    umount = resolve_executable("umount")
    unshare = resolve_executable("unshare")
    git = resolve_executable("git")
    verifier = root / "build/verify-public-archive.py"
    # `bwrap` comes from the repository's locked Nixpkgs input through
    # `nix develop`; do not resolve a registry flake independently here.
    bubblewrap = resolve_executable("bwrap")
    # Nix splits mount/umount and unshare into separate outputs of the same
    # locked util-linux derivation. Keep the version pinned and ensure the
    # mount pair comes from one package output.
    require_same_package((mount, umount), "util-linux-2.42.2-mount")
    require_same_package((unshare,), "util-linux-2.42.2-bin")
    require_same_package((nix,), "nix-2.35.6")
    version_status, version_stdout, version_stderr = run_bounded(
        [str(bubblewrap), "--version"], timeout=10
    )
    if version_status or b"0.11.2" not in version_stdout + version_stderr:
        raise ProbeError("Bubblewrap is not the pinned 0.11.2 binary")
    runtime_python = (runtime / "bin/python").resolve(strict=True)
    basic_memory = (runtime / "bin/basic-memory").resolve(strict=True)
    if not runtime_python.is_file() or not basic_memory.is_file():
        raise ProbeError("pinned Basic Memory runtime outputs are missing")
    closure_status, closure_stdout, closure_stderr = run_bounded(
        [
            str(nix),
            "path-info",
            "--recursive",
            str(runtime),
            str(model_cache),
            str(bubblewrap.parents[1]),
        ],
        timeout=60,
    )
    if closure_status:
        raise ProbeError(
            f"could not enumerate pinned Nix closure: "
            f"{closure_stderr.decode(errors='replace')}"
        )
    closure = tuple(
        sorted({Path(line) for line in closure_stdout.decode().splitlines()})
    )
    if not closure or any(path.parent != Path("/nix/store") for path in closure):
        raise ProbeError("pinned closure manifest contains invalid store roots")

    mount_fd, user_fd, operator_uid, operator_gid = namespace_fds()
    try:
        if not namespace_preflight(
            unshare,
            Path(sys.executable).resolve(strict=True),
            mount_fd,
            user_fd,
            operator_uid,
            operator_gid,
        ):
            return 77
        with tempfile.TemporaryDirectory(
            prefix="sot-public-session-probe-", dir="/var/tmp"
        ) as temporary:
            base = Path(temporary)
            repository = base / "repository"
            public_source = base / "public-source"
            mirror = base / "mirror"
            state = base / "state"
            config_dir = base / "config"
            repository.mkdir(mode=0o700)
            public_source.mkdir(mode=0o700)
            mirror.mkdir(mode=0o700)
            state.mkdir(mode=0o700)
            config_dir.mkdir(mode=0o700)
            public_marker = "PUBLIC_SESSION_CANARY_4d85d86258b744509e90"
            private_marker = "PRIVATE_COMPANION_CANARY_2509ff78c0d64f7480dd"
            commit = create_public_snapshot(
                git,
                repository,
                public_source,
                mirror,
                public_marker,
                private_marker,
            )
            state.chmod(0o700)
            if next(state.iterdir(), None) is not None:
                raise ProbeError("synthetic Basic Memory state was not fresh")
            closure_manifest = config_dir / "store-paths"
            closure_manifest.write_text(
                "".join(f"{path}\n" for path in closure), encoding="utf-8"
            )
            closure_bytes = closure_manifest.read_bytes()
            closure_digest = hashlib.sha256(closure_bytes).hexdigest()
            public_manifest = config_dir / "public-tree.manifest.json"
            verify_public_snapshot(
                Path(sys.executable).resolve(strict=True),
                verifier,
                git,
                repository,
                commit,
                public_source,
                mirror,
                public_manifest,
                write_manifest=True,
            )
            manifest_digest = hashlib.sha256(public_manifest.read_bytes()).hexdigest()
            public_generation = hashlib.sha256(
                b"sot-public-generation-v1\0" + bytes.fromhex(manifest_digest)
            ).hexdigest()
            public_mirror = mirror / "public"
            config = config_dir / "public-runtime.json"
            values: dict[str, str] = {
                "mount_executable": str(mount),
                "umount_executable": str(umount),
                "bubblewrap": str(bubblewrap),
                "runtime_python": str(runtime_python),
                "basic_memory": str(basic_memory),
                "model_cache": str(model_cache),
                "public_mirror": str(public_mirror),
                "state_root": str(state),
                "repository": str(repository),
                "public_source": str(public_source),
                "closure_manifest": str(closure_manifest),
                "closure_manifest_sha256": closure_digest,
                "public_generation": public_generation,
                "public_manifest_sha256": manifest_digest,
            }
            prepare_basic_memory(
                bubblewrap,
                runtime_python,
                basic_memory,
                model_cache,
                closure,
                public_mirror,
                state,
            )
            verify_public_snapshot(
                Path(sys.executable).resolve(strict=True),
                verifier,
                git,
                repository,
                commit,
                public_source,
                mirror,
                public_manifest,
                write_manifest=False,
            )
            public_mirror_digest = helper_public_mirror_digest(
                public_mirror, public_generation
            )
            write_state_receipt(
                state,
                public_generation,
                manifest_digest,
                public_mirror_digest,
                closure_digest,
            )
            values["public_mirror_sha256"] = public_mirror_digest
            values["state_digest"] = helper_state_digest(state, public_generation)
            write_config(config, values)
            command = [
                str(unshare),
                "--user",
                "--map-root-user",
                "--mount",
                "--propagation",
                "private",
                "--",
                str(Path(sys.executable).resolve(strict=True)),
                str(helper_path),
                "--config",
                str(config),
                "--outer-mount-fd",
                str(mount_fd),
                "--outer-user-fd",
                str(user_fd),
                "--operator-uid",
                str(operator_uid),
                "--operator-gid",
                str(operator_gid),
            ]
            stale_values = values.copy()
            stale_manifest_digest = "f" * 64
            stale_values["public_manifest_sha256"] = stale_manifest_digest
            stale_values["public_generation"] = hashlib.sha256(
                b"sot-public-generation-v1\0" + bytes.fromhex(stale_manifest_digest)
            ).hexdigest()
            require_helper_rejection(
                command,
                (mount_fd, user_fd),
                config,
                stale_values,
                "dedicated state receipt belongs to a different public generation",
            )
            wrong_closure = {**values, "closure_manifest_sha256": "f" * 64}
            require_helper_rejection(
                command,
                (mount_fd, user_fd),
                config,
                wrong_closure,
                "dedicated state receipt does not match the expected Nix closure manifest",
            )
            tampered = state / "tampered-after-index.txt"
            tampered.write_text("tampered state", encoding="utf-8")
            require_helper_rejection(
                command,
                (mount_fd, user_fd),
                config,
                values,
                "dedicated Basic Memory state is stale or tampered",
            )
            tampered.unlink()
            closure_manifest.write_bytes(closure_bytes + b"\n")
            require_helper_rejection(
                command,
                (mount_fd, user_fd),
                config,
                values,
                "Nix closure manifest changed after Basic Memory index preparation",
            )
            closure_manifest.write_bytes(closure_bytes)
            write_config(config, values)
            exercise_mcp(
                command,
                (mount_fd, user_fd),
                public_marker,
                private_marker,
            )
            # The serving process may write dedicated state during the first
            # session. Recheck its current digest before starting the second.
            values["state_digest"] = helper_state_digest(state, public_generation)
            write_config(config, values)
            supervisor_command = [
                str(Path(sys.executable).resolve(strict=True)),
                str(root / "build/public-session-supervisor.py"),
                "--broker-pid",
                str(os.getpid()),
                "--unshare",
                str(unshare),
                "--runtime-python",
                str(Path(sys.executable).resolve(strict=True)),
                "--helper",
                str(helper_path),
                "--config",
                str(config),
            ]
            exercise_mcp(
                supervisor_command, (), public_marker, private_marker, supervised=True
            )
        print(
            "PASS: verified one synthetic Git public generation before and after indexing; "
            "stale state and changes to state or closure bytes were rejected; direct and supervised guarded Basic Memory "
            "MCP served public data without the private companion canary"
        )
        return 0
    finally:
        os.close(mount_fd)
        os.close(user_fd)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ProbeError, TimeoutError, ValueError) as error:
        print(f"FAIL: guarded public-session helper probe: {error}", file=sys.stderr)
        raise SystemExit(1) from error
