#!/usr/bin/env python3
"""Prepare one disposable offline Basic Memory index for an explicit public archive.

This helper is a bounded consistency producer, not an authenticated broker or sandbox boundary. It indexes
only the supplied prepared mirror in a caller-selected Bubblewrap runtime, then returns digests and a state
receipt. Digests bind the later serving check to these observed bytes; they do not authenticate who selected
the archive, prove approval, prevent same-user mutation, or establish mount topology.
"""

from __future__ import annotations

import hashlib
import fcntl
import importlib.util
import json
import os
import selectors
import signal
import stat
import subprocess
import sys
import threading
import time
from functools import partial
from pathlib import Path
from typing import Any

CONFIG_LIMIT = 64 * 1024
OUTPUT_LIMIT = 128 * 1024
MANIFEST_LIMIT = 32 * 1024 * 1024
PREP_COMMAND_TIMEOUT = 240
VERIFY_TIMEOUT = 40
CATALOG_LIMIT = 4_000_000
CATALOG_TIMEOUT = 10
# Preserve the pinned Basic Memory runtime's default exclusions. Bundle files are
# served as verified resources, not indexed or rewritten as vault notes.
INDEX_IGNORE = b""".*
*.db
*.db-shm
*.db-wal
config.json
.git
.svn
__pycache__
*.pyc
*.pyo
*.pyd
.pytest_cache
.coverage
*.egg-info
.tox
.mypy_cache
.ruff_cache
.venv
venv
env
.env
node_modules
build
dist
.cache
.idea
.vscode
.DS_Store
Thumbs.db
desktop.ini
.obsidian
*.tmp
*.swp
*.swo
*~
public/skills/*/**
"""
PREP_CONFIG_FIELDS = {
    "schema",
    "resource_root",
    "runtime_python",
    "verifier_python",
    "verifier_home",
    "verifier_timeout_seconds",
    "git_executable",
    "basic_memory",
    "bubblewrap",
    "mount_executable",
    "umount_executable",
    "model_cache",
    "closure_manifest",
    "public_mirror",
    "state_root",
    "repository",
    "public_source",
    "manifest",
    "commit",
    "vault_path",
    "manifest_sha256",
}
NON_PATH_FIELDS = {"schema", "commit", "vault_path", "manifest_sha256", "verifier_timeout_seconds"}


class PreparationError(RuntimeError):
    """An invalid preparation input or failed bounded indexing step."""


def _unique_object(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    result: dict[str, Any] = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate config key {key!r}")
        result[key] = value
    return result


def _read_config() -> dict[str, Any]:
    raw = sys.stdin.buffer.read(CONFIG_LIMIT + 1)
    if len(raw) > CONFIG_LIMIT:
        raise PreparationError("preparation config exceeds its byte limit")
    try:
        config = json.loads(
            raw,
            object_pairs_hook=_unique_object,
            parse_constant=lambda value: (_ for _ in ()).throw(ValueError(value)),
        )
    except (UnicodeError, ValueError) as error:
        raise PreparationError(f"preparation config is invalid JSON: {error}") from error
    if not isinstance(config, dict) or set(config) != PREP_CONFIG_FIELDS:
        raise PreparationError("preparation config has missing or unexpected fields")
    if config["schema"] != "sot-public-session-preparation-v1":
        raise PreparationError("preparation config has an unsupported schema")
    for key in PREP_CONFIG_FIELDS - {"schema"}:
        if not isinstance(config[key], str) or not config[key]:
            raise PreparationError(f"preparation config field {key} must be a non-empty string")
        if key not in NON_PATH_FIELDS and not Path(config[key]).is_absolute():
            raise PreparationError(f"preparation path {key} must be absolute")
    if not 0 < float(config["verifier_timeout_seconds"]) <= 30:
        raise PreparationError("preparation verifier timeout must be between zero and 30 seconds")
    if len(config["commit"]) not in (40, 64) or any(
        character not in "0123456789abcdef" for character in config["commit"]
    ):
        raise PreparationError("preparation commit must be a full lowercase Git object ID")
    if len(config["manifest_sha256"]) != 64 or any(
        character not in "0123456789abcdef" for character in config["manifest_sha256"]
    ):
        raise PreparationError("preparation manifest digest must be lowercase SHA-256")
    vault_path = Path(config["vault_path"])
    if vault_path.is_absolute() or not config["vault_path"] or any(part in (".", "..") for part in vault_path.parts):
        raise PreparationError("preparation vault path must be normalized and relative")
    return config


def _canonical_path(config: dict[str, Any], key: str, *, directory: bool) -> Path:
    path = Path(config[key])
    try:
        metadata = os.lstat(path)
        canonical = path.resolve(strict=True)
    except OSError as error:
        raise PreparationError(f"configured {key} cannot be resolved: {error}") from error
    if stat.S_ISLNK(metadata.st_mode) or canonical != path:
        raise PreparationError(f"configured {key} must be canonical and not a symlink")
    if directory and not stat.S_ISDIR(metadata.st_mode):
        raise PreparationError(f"configured {key} must be a directory")
    if not directory and not stat.S_ISREG(metadata.st_mode):
        raise PreparationError(f"configured {key} must be a regular file")
    return path


def _read_manifest(path: Path) -> bytes:
    flags = os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW | os.O_NONBLOCK
    try:
        fd = os.open(path, flags)
    except OSError as error:
        raise PreparationError(f"could not open public manifest safely: {error}") from error
    try:
        before = os.fstat(fd)
        if not stat.S_ISREG(before.st_mode) or before.st_size > MANIFEST_LIMIT:
            raise PreparationError("public manifest must be a bounded regular file")
        chunks = bytearray()
        while len(chunks) <= MANIFEST_LIMIT:
            chunk = os.read(fd, min(64 * 1024, MANIFEST_LIMIT + 1 - len(chunks)))
            if not chunk:
                break
            chunks.extend(chunk)
        after = os.fstat(fd)
        if len(chunks) > MANIFEST_LIMIT or (
            before.st_dev,
            before.st_ino,
            before.st_size,
            before.st_mtime_ns,
            before.st_ctime_ns,
        ) != (
            after.st_dev,
            after.st_ino,
            after.st_size,
            after.st_mtime_ns,
            after.st_ctime_ns,
        ):
            raise PreparationError("public manifest changed while being read")
        return bytes(chunks)
    finally:
        os.close(fd)


def _run_bounded(
    argv: list[str],
    env: dict[str, str],
    timeout: float,
    *,
    pass_fds: tuple[int, ...] = (),
    executable_fd: int | None = None,
    cwd: str | None = None,
    output_limit: int = OUTPUT_LIMIT,
) -> tuple[int, bytes, bytes]:
    if executable_fd is not None and threading.active_count() != 1:
        raise PreparationError("executable descriptor handoff requires a single-threaded preparer")
    captured: list[bytearray] = [bytearray(), bytearray()]
    deadline = time.monotonic() + timeout
    with selectors.DefaultSelector() as selector:
        # The controller owns the common host-side process group. Bubblewrap ties its
        # sandbox PID namespace to the host monitor with --die-with-parent.
        process = subprocess.Popen(
            argv,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            close_fds=True,
            pass_fds=pass_fds if executable_fd is None else (*pass_fds, executable_fd),
            executable=None if executable_fd is None else f"/proc/self/fd/{executable_fd}",
            # The entrypoint is single-threaded. Keep the execution FD open through
            # executable resolution and close it on exec so Bubblewrap cannot pass it on.
            preexec_fn=None if executable_fd is None else partial(os.set_inheritable, executable_fd, False),  # noqa: PLW1509
            env=env,
            cwd=cwd,
        )
        streams = [process.stdout, process.stderr]
        try:
            for index, stream in enumerate(streams):
                if stream is not None:
                    selector.register(stream, selectors.EVENT_READ, index)
            while selector.get_map():
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise TimeoutError(f"child exceeded {timeout:g}-second deadline")
                for key, _ in selector.select(remaining):
                    stream = key.fileobj
                    chunk = os.read(stream.fileno(), 64 * 1024)
                    if not chunk:
                        selector.unregister(stream)
                        stream.close()
                        continue
                    output = captured[key.data]
                    if sum(map(len, captured)) + len(chunk) > output_limit:
                        raise PreparationError("preparation child output exceeded its byte limit")
                    output.extend(chunk)
            status = process.wait(timeout=max(0.0, deadline - time.monotonic()))
            return status, bytes(captured[0]), bytes(captured[1])
        except BaseException:
            process.kill()
            try:
                process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                pass
            raise
        finally:
            for stream in streams:
                if stream is not None and not stream.closed:
                    stream.close()


def _helper(resource_root: Path) -> Any:
    path = _fixed_script(resource_root, "build/public-session-helper.py")
    spec = importlib.util.spec_from_file_location("sot_public_session_helper", path)
    if spec is None or spec.loader is None:
        raise PreparationError("could not load the fixed public session helper")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def _fixed_script(resource_root: Path, relative: str) -> Path:
    path = resource_root / relative
    metadata = os.lstat(path)
    if stat.S_ISLNK(metadata.st_mode) or not stat.S_ISREG(metadata.st_mode) or path.resolve(strict=True) != path:
        raise PreparationError(f"fixed public resource {relative} is not a canonical regular file")
    return path


def _sealed_script(resource_root: Path, name: str, helper: Any) -> int:
    """Capture a fixed selector resource without mounting the host checkout."""
    path = _fixed_script(resource_root, f"build/{name}")
    content = helper._read_bytes_limited(path, 2_000_000, name, stable=True)
    fd = os.memfd_create(name, os.MFD_CLOEXEC | os.MFD_ALLOW_SEALING)
    try:
        view = memoryview(content)
        while view:
            written = os.write(fd, view)
            if written <= 0:
                raise PreparationError(f"could not capture {name}")
            view = view[written:]
        fcntl.fcntl(fd, fcntl.F_ADD_SEALS, fcntl.F_SEAL_WRITE | fcntl.F_SEAL_GROW | fcntl.F_SEAL_SHRINK | fcntl.F_SEAL_SEAL)
        os.lseek(fd, 0, os.SEEK_SET)
        return fd
    except BaseException:
        os.close(fd)
        raise


def _prepare_skill_catalog(
    config: dict[str, Any], paths: dict[str, Path], helper: Any, sources: dict[str, Any],
    closure: tuple[Path, ...], executable_fd: int, environment: dict[str, str], state_fd: int,
) -> tuple[str, str, str]:
    """Run the selector with only the captured public source and fixed runtime."""
    scripts: list[int] = []
    try:
        for name in ("select-skills.py", "validate-skill-bundles.py", "select-rules.py", "rule-projects.json"):
            scripts.append(_sealed_script(paths["resource_root"], name, helper))
        args = [str(paths["bubblewrap"]), "--die-with-parent", "--unshare-net", "--unshare-pid", "--new-session",
                "--dir", "/nix", "--dir", "/nix/store", "--dir", "/scripts",
                "--ro-bind-fd", str(sources["public source"].fd), "/workspace"]
        for path in closure:
            args.extend(("--ro-bind-fd", str(sources[f"closure {path.name}"].fd), str(path)))
        for name, fd in zip(("select-skills.py", "validate-skill-bundles.py", "select-rules.py", "rule-projects.json"), scripts, strict=True):
            args.extend(("--ro-bind-data", str(fd), f"/scripts/{name}"))
        args.extend(("--tmpfs", "/tmp", "--proc", "/proc", "--dev", "/dev", "--chdir", "/",
                     "--clearenv", "--setenv", "HOME", "/tmp", "--setenv", "PYTHONDONTWRITEBYTECODE", "1",
                     "--", config["runtime_python"], "-I", "-B"))
        descriptors = (sources["public source"].fd, *scripts, *(sources[f"closure {path.name}"].fd for path in closure))
        digests = []
        for name, command in (
            ("skill-catalog.json", ("/scripts/select-skills.py", "--vault-root", "/workspace", "--catalog")),
            ("bundle-catalog.txt", ("/scripts/validate-skill-bundles.py", "--public-records", "/workspace")),
            ("rule-catalog.json", ("/scripts/select-rules.py", "--vault-root", "/workspace", "--catalog", "--project-map", "/scripts/rule-projects.json")),
        ):
            for fd in scripts:
                os.lseek(fd, 0, os.SEEK_SET)
            status, stdout, stderr = _run_bounded(args + list(command), environment, CATALOG_TIMEOUT,
                                                  pass_fds=descriptors, executable_fd=executable_fd,
                                                  output_limit=CATALOG_LIMIT + 4096)
            if status or len(stdout) > CATALOG_LIMIT:
                detail = stderr.decode("utf-8", errors="replace")[:4096]
                raise PreparationError(f"public skill catalog preparation failed ({status}): {detail}")
            fd = os.open(name, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_CLOEXEC, 0o600, dir_fd=state_fd)
            with os.fdopen(fd, "wb") as output:
                output.write(stdout)
            digests.append(hashlib.sha256(stdout).hexdigest())
        return digests[0], digests[1], digests[2]
    finally:
        for fd in scripts:
            os.close(fd)


def _run_verifier(config: dict[str, Any], verifier: Path) -> None:
    env = {
        "PATH": str(Path(config["git_executable"]).parent),
        "HOME": config["verifier_home"],
        "LANG": "C",
        "LC_ALL": "C",
        "GIT_TERMINAL_PROMPT": "0",
        "GIT_NO_REPLACE_OBJECTS": "1",
        "GIT_NO_LAZY_FETCH": "1",
        "GIT_ALLOW_PROTOCOL": "",
        "PYTHONDONTWRITEBYTECODE": "1",
        "PYTHONNOUSERSITE": "1",
    }
    argv = [
        config["verifier_python"],
        str(verifier),
        config["repository"],
        config["commit"],
        config["vault_path"],
        config["public_source"],
        config["public_mirror"],
        "--prepared-shape",
        "--prepared-project",
        "sot-public",
        "--verify-manifest",
        config["manifest"],
        "--timeout-seconds",
        config["verifier_timeout_seconds"],
    ]
    status, stdout, stderr = _run_bounded(argv, env, VERIFY_TIMEOUT, cwd=config["repository"])
    if status:
        detail = (stdout + stderr).decode("utf-8", errors="replace")[:4096]
        raise PreparationError(f"public snapshot verification failed ({status}): {detail}")


def _write_state_receipt(
    state_fd: int, generation: str, manifest_sha256: str, mirror_sha256: str, closure_sha256: str
) -> None:
    receipt = {
        "schema": "sot-basic-memory-state-v2",
        "closure_manifest_sha256": closure_sha256,
        "public_generation": generation,
        "public_manifest_sha256": manifest_sha256,
        "public_mirror_sha256": mirror_sha256,
        "project": "sot-public",
        "project_root": "/workspace",
        "config_dir": "/state/config",
        "home": "/state/home",
    }
    encoded = json.dumps(receipt, ensure_ascii=True, sort_keys=True, separators=(",", ":")).encode("utf-8") + b"\n"
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_CLOEXEC | os.O_NOFOLLOW
    fd = os.open("sot-public-state.json", flags, 0o600, dir_fd=state_fd)
    try:
        with os.fdopen(fd, "wb", closefd=False) as stream:
            stream.write(encoded)
            stream.flush()
            os.fsync(fd)
    finally:
        os.close(fd)
    os.fsync(state_fd)


def _prepare(config: dict[str, Any], helper: Any) -> dict[str, str]:
    paths = {
        key: _canonical_path(
            config,
            key,
            directory=key
            in {
                "resource_root",
                "model_cache",
                "public_mirror",
                "state_root",
                "repository",
                "public_source",
                "verifier_home",
            },
        )
        for key in PREP_CONFIG_FIELDS - NON_PATH_FIELDS
    }
    for key in (
        "runtime_python",
        "verifier_python",
        "git_executable",
        "basic_memory",
        "bubblewrap",
        "mount_executable",
        "umount_executable",
    ):
        if not os.access(paths[key], os.X_OK):
            raise PreparationError(f"configured {key} must be executable")
    if paths["basic_memory"].name != "basic-memory":
        raise PreparationError("Basic Memory executable selection is invalid")
    if paths["git_executable"].name != "git":
        raise PreparationError("Git executable selection is invalid")
    with os.scandir(paths["verifier_home"]) as entries:
        if next(entries, None) is not None:
            raise PreparationError("explicit public verifier home must be empty")
    manifest_bytes = _read_manifest(paths["manifest"])
    manifest_sha256 = hashlib.sha256(manifest_bytes).hexdigest()
    if manifest_sha256 != config["manifest_sha256"]:
        raise PreparationError("public manifest does not match the expected digest")

    verifier = _fixed_script(paths["resource_root"], "build/verify-public-archive.py")
    _run_verifier(config, verifier)
    if hashlib.sha256(_read_manifest(paths["manifest"])).hexdigest() != manifest_sha256:
        raise PreparationError("public manifest changed during pre-index verification")

    closure, closure_sha256 = helper._closure(
        paths["closure_manifest"],
        tuple(
            sorted(
                {
                    helper._store_root(paths[key])
                    for key in ("runtime_python", "basic_memory", "bubblewrap", "model_cache")
                }
            )
        ),
    )
    helper._check_closure_links(closure)
    return _index_verified_sources(config, paths, helper, verifier, closure, manifest_sha256, closure_sha256)


def _index_verified_sources(
    config: dict[str, Any],
    paths: dict[str, Path],
    helper: Any,
    verifier: Path,
    closure: tuple[Path, ...],
    manifest_sha256: str,
    closure_sha256: str,
) -> dict[str, str]:
    topology = {
        "repository": (paths["repository"], "directory"),
        "public source": (paths["public_source"], "directory"),
        "public mirror": (paths["public_mirror"], "directory"),
        "dedicated state": (paths["state_root"], "directory"),
        "verifier home": (paths["verifier_home"], "directory"),
    }
    if paths["resource_root"] != paths["repository"]:
        topology["verifier resources"] = (paths["resource_root"], "directory")
    for path in closure:
        topology[f"closure {path.name}"] = (path, "directory" if path.is_dir() else "file")
    helper._prepare_tmpfs_scratch(paths["mount_executable"])
    sources, mountinfo, scratch = helper._capture_topology(
        topology, paths["mount_executable"], paths["umount_executable"]
    )
    try:
        state_fd = os.open(".", os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC, dir_fd=sources["dedicated state"].fd)
        try:
            return _index(
                config, paths, helper, verifier, closure, manifest_sha256, closure_sha256, sources, mountinfo, state_fd
            )
        finally:
            os.close(state_fd)
    finally:
        helper._cleanup_sources(sources, scratch, paths["umount_executable"])


def _index(
    config: dict[str, Any],
    paths: dict[str, Path],
    helper: Any,
    verifier: Path,
    closure: tuple[Path, ...],
    manifest_sha256: str,
    closure_sha256: str,
    sources: dict[str, Any],
    mountinfo: str,
    state_fd: int,
) -> dict[str, str]:
    state_info = os.fstat(state_fd)
    if state_info.st_uid != os.geteuid() or stat.S_IMODE(state_info.st_mode) & 0o077:
        raise PreparationError("dedicated public state root must be caller-owned and private")
    with os.scandir(state_fd) as entries:
        if next(entries, None) is not None:
            raise PreparationError("dedicated public state root must be empty before preparation")
    helper._assert_captured_topology(sources, mountinfo)
    environment = {
        "PATH": str(paths["bubblewrap"].parent),
        "LANG": "C",
        "LC_ALL": "C",
        "PYTHONDONTWRITEBYTECODE": "1",
    }
    storage_fds = tuple(
        sources[label].fd
        for label in ("public mirror", "dedicated state", *(f"closure {path.name}" for path in closure))
    )
    closure_names = [str(path) for path in closure]
    for key in ("runtime_python", "basic_memory"):
        os.close(helper._open_checked_executable(config, key, sources))
    executable_fd = helper._open_checked_executable(config, "bubblewrap", sources)
    try:
        for name in ("home", "config", "cache"):
            os.mkdir(name, mode=0o700, dir_fd=state_fd)
        config_fd = os.open("config", os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC | os.O_NOFOLLOW, dir_fd=state_fd)
        try:
            ignore_fd = os.open(".bmignore", os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_CLOEXEC, 0o600, dir_fd=config_fd)
            with os.fdopen(ignore_fd, "wb") as ignore:
                ignore.write(INDEX_IGNORE)
        finally:
            os.close(config_fd)
        for command in (
            ("project", "add", "sot-public", "/workspace", "--default", "--no-wait", "--local"),
            ("project", "index", "sot-public"),
        ):
            helper._assert_captured_topology(sources, mountinfo)
            status, stdout, stderr = _run_bounded(
                helper._fixed_bwrap_argv(config, sources, closure_names, preparation_command=command),
                environment,
                PREP_COMMAND_TIMEOUT,
                pass_fds=storage_fds,
                executable_fd=executable_fd,
            )
            if status:
                detail = (stdout + stderr).decode("utf-8", errors="replace")[:4096]
                raise PreparationError(f"Basic Memory index preparation failed ({status}): {detail}")
        helper._assert_captured_topology(sources, mountinfo)
        catalog_sha256, bundle_catalog_sha256, rule_catalog_sha256 = _prepare_skill_catalog(
            config, paths, helper, sources, closure, executable_fd, environment, state_fd
        )
    finally:
        os.close(executable_fd)

    if hashlib.sha256(_read_manifest(paths["manifest"])).hexdigest() != manifest_sha256:
        raise PreparationError("public manifest changed during indexing")
    _run_verifier(config, verifier)
    if hashlib.sha256(_read_manifest(paths["manifest"])).hexdigest() != manifest_sha256:
        raise PreparationError("public manifest changed during post-index verification")
    if hashlib.sha256(helper._read_closure_manifest(paths["closure_manifest"])).hexdigest() != closure_sha256:
        raise PreparationError("Nix closure manifest changed during index preparation")
    generation = helper._generation_from_manifest(manifest_sha256)
    helper._assert_captured_topology(sources, mountinfo)
    mirror_sha256 = helper._bound_tree_digest(sources["public mirror"].fd, generation, "public mirror")
    _write_state_receipt(state_fd, generation, manifest_sha256, mirror_sha256, closure_sha256)
    state_digest = helper._bound_tree_digest(state_fd, generation, "dedicated state")
    return {
        "schema": "sot-public-session-preparation-result-v1",
        "commit": config["commit"],
        "manifest_sha256": manifest_sha256,
        "closure_manifest_sha256": closure_sha256,
        "public_generation": generation,
        "public_mirror": str(paths["public_mirror"]),
        "public_mirror_sha256": mirror_sha256,
        "state_root": str(paths["state_root"]),
        "state_digest": state_digest,
        "skill_catalog_sha256": catalog_sha256,
        "bundle_catalog_sha256": bundle_catalog_sha256,
        "rule_catalog_sha256": rule_catalog_sha256,
    }


def _enter_namespace(unshare: Path) -> None:
    if not unshare.is_absolute() or unshare.resolve(strict=True) != unshare or not unshare.is_file():
        raise PreparationError("configured unshare must be a canonical executable file")
    outer_mount_fd = os.open("/proc/self/ns/mnt", os.O_RDONLY | os.O_CLOEXEC)
    try:
        outer_user_fd = os.open("/proc/self/ns/user", os.O_RDONLY | os.O_CLOEXEC)
        try:
            for fd in (outer_mount_fd, outer_user_fd):
                os.set_inheritable(fd, True)
            argv = [
                str(unshare),
                "--user",
                "--map-root-user",
                "--mount",
                "--propagation",
                "private",
                "--",
                sys.executable,
                __file__,
                "--namespaced",
                str(outer_mount_fd),
                str(outer_user_fd),
                str(os.geteuid()),
                str(os.getegid()),
            ]
            os.execve(unshare, argv, {"LANG": "C", "LC_ALL": "C", "PYTHONDONTWRITEBYTECODE": "1"})
        finally:
            os.close(outer_user_fd)
    finally:
        os.close(outer_mount_fd)


def _supervise_preparation(unshare: str) -> int:
    """Attest that the preparation's owned descendants have exited before success."""
    supervisor_path = _fixed_script(Path(__file__).parent, "public-session-supervisor.py")
    spec = importlib.util.spec_from_file_location("sot_preparation_supervisor", supervisor_path)
    if spec is None or spec.loader is None:
        raise PreparationError("could not load the fixed preparation supervisor")
    supervisor = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = supervisor
    spec.loader.exec_module(supervisor)
    supervisor._enable_subreaper()
    process = subprocess.Popen(
        [sys.executable, __file__, "--unshare", unshare],
        stdin=sys.stdin.buffer,
        stdout=sys.stdout.buffer,
        stderr=sys.stderr.buffer,
        start_new_session=True,
        close_fds=True,
        preexec_fn=partial(supervisor._pdeathsig, os.getpid()),  # noqa: PLW1509
    )
    try:
        while supervisor._leader_exit_info(process.pid) is None:
            time.sleep(0.02)
        # Keep the leader unreaped while signalling its original group, so its PID cannot be reused.
        supervisor._signal_owned_group(process, signal.SIGKILL, anchor_confirmed=True)
        status = process.wait()
        if not supervisor._reap_owned_descendants(time.monotonic() + supervisor.REAP_GRACE_SECONDS):
            raise PreparationError("preparation descendants did not exit before the cleanup deadline")
        if status != 0:
            print(f"preparation failed ({status}); owned descendants were reaped", file=sys.stderr)
            return supervisor.ATTESTED_CLEANUP_EXIT
        return 0
    except BaseException:
        if process.returncode is None:
            try:
                supervisor._leader_exit_info(process.pid)
                supervisor._signal_owned_group(process, signal.SIGKILL, anchor_confirmed=True)
                process.wait(timeout=supervisor.REAP_GRACE_SECONDS)
            except (OSError, subprocess.SubprocessError, supervisor.SupervisorError):
                pass
        raise


def main() -> int:
    if os.getpgrp() != os.getpid():
        raise PreparationError("public session preparation requires a dedicated process group")
    arguments = sys.argv[1:]
    if len(arguments) == 2 and arguments[0] == "--supervise":
        return _supervise_preparation(arguments[1])
    if len(arguments) == 2 and arguments[0] == "--unshare":
        _enter_namespace(Path(arguments[1]))
    if (
        len(arguments) != 5
        or arguments[0] != "--namespaced"
        or not all(arg.isascii() and arg.isdecimal() for arg in arguments[1:])
    ):
        raise PreparationError("expected fixed preparation namespace handoff")
    outer_mount_fd, outer_user_fd, operator_uid, operator_gid = map(int, arguments[1:])
    if min(outer_mount_fd, outer_user_fd) <= 2 or outer_mount_fd == outer_user_fd:
        raise PreparationError("preparation namespace descriptors must be distinct and outside standard I/O")
    config = _read_config()
    helper = _helper(_canonical_path(config, "resource_root", directory=True))
    try:
        helper._assert_namespace(outer_mount_fd, outer_user_fd, operator_uid, operator_gid)
    finally:
        os.close(outer_mount_fd)
        os.close(outer_user_fd)
    helper._assert_private_propagation(
        helper._read_text_limited(Path("/proc/self/mountinfo"), helper.MOUNTINFO_LIMIT, "mountinfo")
    )
    result = _prepare(config, helper)
    encoded = json.dumps(result, ensure_ascii=True, sort_keys=True, separators=(",", ":")).encode("utf-8") + b"\n"
    if len(encoded) > OUTPUT_LIMIT:
        raise PreparationError("preparation result exceeded its output limit")
    sys.stdout.buffer.write(encoded)
    sys.stdout.buffer.flush()
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, RuntimeError, ValueError, TypeError, subprocess.SubprocessError) as error:
        print(f"public session preparation failed closed: {error}", file=sys.stderr)
        raise SystemExit(1) from error
