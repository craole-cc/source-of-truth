#!/usr/bin/env python3
"""Exercise Basic Memory with only explicitly enumerated Nix store objects."""

from __future__ import annotations

import argparse
import asyncio
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

PROJECT_NAME = "sot-enumerated-closure-fixture"
PUBLIC_NOTE = "synthetic-public-note.md"
PRIVATE_NOTE = "private-canary.md"
ENVIRONMENT = {
    "PATH": "runtime-bin",
    "LC_ALL": "C",
    "HOME": "/state/home",
    "PWD": "/",
    "BASIC_MEMORY_CONFIG_DIR": "/state/config",
    "BASIC_MEMORY_FORCE_LOCAL": "true",
    "BASIC_MEMORY_CLOUD_MODE": "0",
    "BASIC_MEMORY_AUTO_UPDATE": "false",
    "XDG_CACHE_HOME": "/state/cache",
    "FASTEMBED_CACHE_PATH": "model-cache",
    "HF_HUB_OFFLINE": "1",
    "TRANSFORMERS_OFFLINE": "1",
    "HF_HUB_DISABLE_TELEMETRY": "1",
    "TOKENIZERS_PARALLELISM": "false",
    "PYTHONDONTWRITEBYTECODE": "1",
    "TMPDIR": "/tmp",
}


def parse_arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-python", type=Path, required=True)
    parser.add_argument("--bubblewrap", type=Path, required=True)
    parser.add_argument("--model-cache", type=Path, required=True)
    parser.add_argument("--closure-paths", type=Path, required=True)
    parser.add_argument("--required-root", type=Path, action="append", required=True)
    return parser.parse_args()


def read_closure(paths_file: Path, required_roots: list[Path]) -> list[Path]:
    paths = [
        Path(line)
        for line in paths_file.read_text(encoding="utf-8").splitlines()
        if line
    ]
    path_set = set(paths)
    if len(path_set) != len(paths):
        raise AssertionError("Nix closure manifest contains duplicate paths")
    for path in paths:
        if path.parent != Path("/nix/store") or not path.exists():
            raise AssertionError(f"invalid or unavailable Nix closure path: {path}")
    missing_roots = [str(root) for root in required_roots if root not in path_set]
    if missing_roots:
        raise AssertionError(
            f"Nix closure manifest omitted required roots: {missing_roots!r}"
        )
    return sorted(paths, key=str)


def store_mount_arguments(
    closure_paths: list[Path], omitted_roots: set[Path] | frozenset[Path] = frozenset()
) -> list[str]:
    omitted = set(omitted_roots)
    return [
        option
        for path in closure_paths
        if path not in omitted
        for option in ("--ro-bind", str(path), str(path))
    ]


def environment_arguments(runtime_python: Path, model_cache: Path) -> list[str]:
    values = dict(ENVIRONMENT)
    values["PATH"] = str(runtime_python.parent)
    values["FASTEMBED_CACHE_PATH"] = str(model_cache)
    return [
        argument
        for key, value in values.items()
        for argument in ("--setenv", key, value)
    ]


def sandbox_command(
    arguments: argparse.Namespace,
    closure_paths: list[Path],
    *,
    mirror: Path | None = None,
    mirror_read_only: bool = False,
    state: Path | None = None,
    omitted_roots: set[Path] | frozenset[Path] = frozenset(),
    command: list[str],
) -> list[str]:
    result = [
        str(arguments.bubblewrap),
        "--dir",
        "/nix",
        "--tmpfs",
        "/nix/store",
        *store_mount_arguments(closure_paths, omitted_roots),
    ]
    if mirror is not None:
        mirror_binding = "--ro-bind" if mirror_read_only else "--bind"
        result.extend([mirror_binding, str(mirror), "/public"])
    if state is not None:
        result.extend(["--bind", str(state), "/state"])
    result.extend(
        [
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
            *environment_arguments(arguments.runtime_python, arguments.model_cache),
            "--",
            *command,
        ]
    )
    return result


def run_command(
    command: list[str], *, label: str, timeout: int = 180
) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(
        command, check=False, capture_output=True, text=True, timeout=timeout
    )
    if result.returncode != 0:
        raise AssertionError(
            f"{label} failed with status {result.returncode}:\n"
            f"command: {command!r}\nstdout:\n{result.stdout}\nstderr:\n{result.stderr}"
        )
    return result


def check_runtime_omission(
    arguments: argparse.Namespace, closure_paths: list[Path], runtime_root: Path
) -> None:
    command = sandbox_command(
        arguments,
        closure_paths,
        omitted_roots={runtime_root},
        command=[str(arguments.runtime_python), "--version"],
    )
    result = subprocess.run(
        command, check=False, capture_output=True, text=True, timeout=30
    )
    expected = f"execvp {arguments.runtime_python}: No such file or directory"
    output = result.stdout + result.stderr
    if result.returncode == 0 or expected not in output:
        raise AssertionError(
            "omitting the required runtime root did not fail at the expected executable:\n"
            f"status={result.returncode}\nstdout:\n{result.stdout}\nstderr:\n{result.stderr}"
        )


def check_namespace_and_store_view(
    arguments: argparse.Namespace,
    closure_paths: list[Path],
) -> None:
    code = (
        "import json, os; "
        "print(json.dumps({'store': sorted(os.listdir('/nix/store')), "
        "'network': os.stat('/proc/self/ns/net').st_ino, "
        "'process': os.stat('/proc/self/ns/pid').st_ino, "
        "'environment': sorted(os.environ)}))"
    )
    output = run_command(
        sandbox_command(
            arguments,
            closure_paths,
            command=[str(arguments.runtime_python), "-c", code],
        ),
        label="enumerated store and namespace probe",
    ).stdout
    child = json.loads(output)
    expected_names = sorted(path.name for path in closure_paths)
    if child["store"] != expected_names:
        raise AssertionError(
            f"runtime-visible store entries differed from the closure manifest: {child['store']!r}"
        )
    if child["network"] == os.stat("/proc/self/ns/net").st_ino:
        raise AssertionError(
            "serving namespace probe did not get a distinct network namespace"
        )
    if child["process"] == os.stat("/proc/self/ns/pid").st_ino:
        raise AssertionError(
            "serving namespace probe did not get a distinct process namespace"
        )
    if child["environment"] != sorted(ENVIRONMENT):
        raise AssertionError(
            f"runtime inherited unexpected environment keys: {child['environment']!r}"
        )


def write_fixture(
    root: Path, public_marker: str, private_marker: str
) -> tuple[Path, Path]:
    mirror = root / "public-project"
    mirror.mkdir()
    (mirror / PUBLIC_NOTE).write_text(
        f"# Synthetic Public Note\n\nPublic offline indexing marker: {public_marker}\n",
        encoding="utf-8",
    )
    private_dir = root / "not-mounted"
    private_dir.mkdir()
    (private_dir / PRIVATE_NOTE).write_text(
        "# Synthetic Private Canary\n\n"
        f"This file must remain outside the project: {private_marker}\n",
        encoding="utf-8",
    )
    return mirror, private_dir


def create_state(root: Path, label: str) -> Path:
    state = root / label
    for directory in (state / "home", state / "config", state / "cache"):
        directory.mkdir(parents=True)
    return state


def prepare_project(
    arguments: argparse.Namespace,
    closure_paths: list[Path],
    *,
    mirror: Path,
    state: Path,
    omitted_roots: set[Path] | frozenset[Path] = frozenset(),
    timeout: int = 240,
) -> str:
    cli = arguments.runtime_python.parent / "basic-memory"
    common = {"mirror": mirror, "state": state, "omitted_roots": omitted_roots}
    run_command(
        sandbox_command(
            arguments,
            closure_paths,
            **common,
            command=[
                str(cli),
                "project",
                "add",
                PROJECT_NAME,
                "/public",
                "--default",
                "--no-wait",
                "--local",
            ],
        ),
        label="enumerated-closure project registration",
    )
    return run_command(
        sandbox_command(
            arguments,
            closure_paths,
            **common,
            command=[str(cli), "project", "index", PROJECT_NAME],
        ),
        label="enumerated-closure project indexing",
        timeout=timeout,
    ).stdout


def check_missing_model_fails(
    arguments: argparse.Namespace,
    closure_paths: list[Path],
    *,
    mirror: Path,
    state: Path,
    model_root: Path,
) -> None:
    if model_root not in closure_paths:
        raise AssertionError(
            "the pinned model root is not in the complete closure manifest"
        )
    cli = arguments.runtime_python.parent / "basic-memory"
    omitted = {model_root}
    common = {"mirror": mirror, "state": state, "omitted_roots": omitted}
    run_command(
        sandbox_command(
            arguments,
            closure_paths,
            **common,
            command=[
                str(cli),
                "project",
                "add",
                PROJECT_NAME,
                "/public",
                "--default",
                "--no-wait",
                "--local",
            ],
        ),
        label="project registration without the model closure root",
    )
    result = subprocess.run(
        sandbox_command(
            arguments,
            closure_paths,
            **common,
            command=[str(cli), "project", "index", PROJECT_NAME],
        ),
        check=False,
        capture_output=True,
        text=True,
        timeout=240,
    )
    output = " ".join((result.stdout + result.stderr).split())
    expected = "Could not load model BAAI/bge-small-en-v1.5 from any source."
    if result.returncode == 0 or expected not in output:
        raise AssertionError(
            "omitting the required model cache root did not fail with the missing-model diagnostic:\n"
            f"status={result.returncode}\nstdout:\n{result.stdout}\nstderr:\n{result.stderr}"
        )


def result_json(result: Any) -> str:
    return result.model_dump_json(by_alias=True, exclude_none=False)


def result_text(result: Any) -> str:
    return "\n".join(
        block.text
        for block in getattr(result, "content", [])
        if getattr(block, "type", None) == "text"
    )


def search_entries(result: Any) -> list[dict[str, Any]]:
    envelope = result.model_dump(mode="json", by_alias=True, exclude_none=False)
    candidates: list[Any] = [envelope.get("structuredContent")]
    for text_block in getattr(result, "content", []):
        if getattr(text_block, "type", None) == "text":
            try:
                candidates.append(json.loads(text_block.text))
            except json.JSONDecodeError:
                continue
    for candidate in candidates:
        if isinstance(candidate, dict) and isinstance(candidate.get("results"), list):
            entries = candidate["results"]
            if not all(isinstance(entry, dict) for entry in entries):
                raise AssertionError(
                    f"bm_search returned malformed result entries: {entries!r}"
                )
            return entries
    raise AssertionError(
        "JSON bm_search returned neither structured results nor a JSON result payload: "
        f"{result_json(result)}"
    )


async def check_mcp(
    arguments: argparse.Namespace,
    closure_paths: list[Path],
    *,
    mirror: Path,
    state: Path,
    public_marker: str,
    private_marker: str,
) -> None:
    from mcp.client.session import ClientSession
    from mcp.client.stdio import StdioServerParameters, stdio_client

    cli = arguments.runtime_python.parent / "basic-memory"
    command = sandbox_command(
        arguments,
        closure_paths,
        mirror=mirror,
        mirror_read_only=True,
        state=state,
        command=[str(cli), "mcp", "--transport", "stdio", "--project", PROJECT_NAME],
    )
    parameters = StdioServerParameters(command=command[0], args=command[1:])
    async with stdio_client(parameters, errlog=sys.stderr) as (
        read_stream,
        write_stream,
    ):
        async with ClientSession(read_stream, write_stream) as session:
            initialized = await session.initialize()
            if not initialized.protocol_version:
                raise AssertionError(
                    "Basic Memory MCP initialize returned no protocol version"
                )
            tools = {tool.name for tool in (await session.list_tools()).tools}
            if not {"bm_search", "bm_read"}.issubset(tools):
                raise AssertionError(
                    f"Basic Memory omitted expected tools: {sorted(tools)!r}"
                )

            public_search = await session.call_tool(
                "bm_search",
                {
                    "query": public_marker,
                    "mode": "semantic",
                    "project": PROJECT_NAME,
                    "page_size": 10,
                },
            )
            if public_search.is_error or PUBLIC_NOTE not in result_json(public_search):
                raise AssertionError(
                    f"semantic search omitted the public fixture path: {public_search!r}"
                )

            public_read = await session.call_tool(
                "bm_read", {"identifier": PUBLIC_NOTE, "project": PROJECT_NAME}
            )
            if public_read.is_error or public_marker not in result_text(public_read):
                raise AssertionError(
                    f"read omitted the public fixture canary: {public_read!r}"
                )

            private_search = await session.call_tool(
                "bm_search",
                {
                    "query": "private canary note",
                    "mode": "text",
                    "project": PROJECT_NAME,
                    "page_size": 10,
                },
            )
            private_search_result = result_json(private_search)
            if private_search.is_error:
                raise AssertionError(
                    f"private search failed unexpectedly: {private_search_result}"
                )
            if (
                PRIVATE_NOTE in private_search_result
                or private_marker in private_search_result
            ):
                raise AssertionError(
                    f"search exposed private fixture path/body: {private_search_result}"
                )

            unique_private_search = await session.call_tool(
                "bm_search",
                {
                    "query": private_marker,
                    "mode": "text",
                    "project": PROJECT_NAME,
                    "page_size": 10,
                    "output_format": "json",
                },
            )
            if unique_private_search.is_error:
                raise AssertionError(
                    "unique private-marker search errored instead of returning entries: "
                    f"{result_json(unique_private_search)}"
                )
            unique_entries = search_entries(unique_private_search)
            if unique_entries:
                serialized_entries = json.dumps(unique_entries, sort_keys=True)
                marker_in_entries = private_marker in serialized_entries
                path_in_entries = PRIVATE_NOTE in serialized_entries
                if path_in_entries or marker_in_entries:
                    raise AssertionError(
                        "unique private-marker search returned private fixture data "
                        f"(path={path_in_entries}, body_marker={marker_in_entries}): "
                        f"{serialized_entries}"
                    )

            private_read = await session.call_tool(
                "bm_read", {"identifier": PRIVATE_NOTE, "project": PROJECT_NAME}
            )
            private_read_result = result_json(private_read)
            if not private_read.is_error or "NOT_FOUND" not in result_text(
                private_read
            ):
                raise AssertionError(
                    f"private read did not return the missing-note result: {private_read_result}"
                )
            if private_marker in private_read_result:
                raise AssertionError(
                    f"private read exposed the unmounted file body: {private_read_result}"
                )


def assert_canary_absent(state: Path, private_marker: str) -> None:
    canary = private_marker.encode("utf-8")
    for path in state.rglob("*"):
        if path.is_file() and canary in path.read_bytes():
            raise AssertionError(
                f"unmounted private body canary was persisted in Basic Memory state: {path}"
            )


def main() -> int:
    arguments = parse_arguments()
    closure_paths = read_closure(arguments.closure_paths, arguments.required_root)
    if not arguments.runtime_python.is_file() or not arguments.bubblewrap.is_file():
        raise AssertionError("the pinned Python or Bubblewrap executable is missing")
    if not arguments.model_cache.is_dir():
        raise AssertionError(
            f"the pinned model cache is missing: {arguments.model_cache}"
        )
    runtime_root = arguments.runtime_python.parent.parent
    check_runtime_omission(arguments, closure_paths, runtime_root)
    check_namespace_and_store_view(arguments, closure_paths)

    public_marker = "public-enumerated-canary-" + os.urandom(12).hex()
    private_marker = "private-orchid-token-" + os.urandom(12).hex()
    with tempfile.TemporaryDirectory(
        prefix="basic-memory-enumerated-closure-"
    ) as temp_root_string:
        root = Path(temp_root_string)
        mirror, _private_dir = write_fixture(root, public_marker, private_marker)
        state = create_state(root, "public-state")
        index_output = prepare_project(
            arguments, closure_paths, mirror=mirror, state=state
        )
        if "Embeddings complete" not in index_output:
            raise AssertionError(
                f"index output omitted model-backed embedding completion: {index_output!r}"
            )

        missing_model_mirror = root / "missing-model-project"
        missing_model_mirror.mkdir()
        (missing_model_mirror / PUBLIC_NOTE).write_text(
            f"# Synthetic note\n\n{public_marker}\n", encoding="utf-8"
        )
        missing_model_state = create_state(root, "missing-model-state")
        check_missing_model_fails(
            arguments,
            closure_paths,
            mirror=missing_model_mirror,
            state=missing_model_state,
            model_root=arguments.model_cache,
        )
        asyncio.run(
            check_mcp(
                arguments,
                closure_paths,
                mirror=mirror,
                state=state,
                public_marker=public_marker,
                private_marker=private_marker,
            )
        )
        assert_canary_absent(state, private_marker)

    print(
        "Basic Memory indexed and embedded a synthetic note using only the enumerated Nix closure."
    )
    print("MCP initialize, semantic search, and public read passed.")
    print(
        "Generic and unique-marker private searches exposed no private path/body; private read returned NOT_FOUND."
    )
    print(
        "The child saw exactly the closure store entries and a cleared, explicit environment."
    )
    print(
        "Omitting the runtime root prevented interpreter startup; omitting the model root failed indexing."
    )
    print(
        "The private body canary was absent from search results and dedicated Basic Memory state."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
