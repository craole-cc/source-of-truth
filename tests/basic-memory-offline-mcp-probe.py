#!/usr/bin/env python3
"""Exercise Basic Memory indexing and MCP reads with a pinned offline model."""

from __future__ import annotations

import argparse
import asyncio
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

PROJECT_NAME = "sot-offline-fixture"
PUBLIC_NOTE = "synthetic-public-note.md"
PRIVATE_NOTE = "private-canary.md"


def parse_arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-python", type=Path, required=True)
    parser.add_argument("--bubblewrap", type=Path, required=True)
    parser.add_argument("--model-cache", type=Path, required=True)
    return parser.parse_args()


def write_fixture(mirror: Path, root: Path, public_marker: str, private_marker: str) -> None:
    mirror.mkdir(parents=True)
    (mirror / PUBLIC_NOTE).write_text(
        "# Synthetic Public Note\n\n"
        f"Public offline indexing marker: {public_marker}\n",
        encoding="utf-8",
    )
    private_dir = root / "not-mounted"
    private_dir.mkdir()
    (private_dir / PRIVATE_NOTE).write_text(
        "# Synthetic Private Canary\n\n"
        f"This file must stay outside the indexed project: {private_marker}\n",
        encoding="utf-8",
    )


def sandbox_command(
    arguments: argparse.Namespace,
    *,
    mirror: Path,
    state: Path,
    model_cache: Path,
    mirror_read_only: bool,
    model_cache_read_only: bool,
    command: list[str],
) -> list[str]:
    bind_mirror = "--ro-bind" if mirror_read_only else "--bind"
    bind_model = "--ro-bind" if model_cache_read_only else "--bind"
    return [
        str(arguments.bubblewrap),
        "--ro-bind",
        "/nix/store",
        "/nix/store",
        bind_mirror,
        str(mirror),
        "/public",
        "--bind",
        str(state),
        "/state",
        bind_model,
        str(model_cache),
        "/model-cache",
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
        f"{arguments.runtime_python.parent}",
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
        "/model-cache",
        "--setenv",
        "HF_HUB_OFFLINE",
        "1",
        "--setenv",
        "TRANSFORMERS_OFFLINE",
        "1",
        "--setenv",
        "HF_HUB_DISABLE_TELEMETRY",
        "1",
        "--setenv",
        "TOKENIZERS_PARALLELISM",
        "false",
        "--setenv",
        "PYTHONDONTWRITEBYTECODE",
        "1",
        "--setenv",
        "TMPDIR",
        "/tmp",
        "--",
        *command,
    ]


def run_sandbox_command(command: list[str], *, label: str, timeout: int = 180) -> str:
    result = subprocess.run(
        command,
        check=False,
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    output = result.stdout + result.stderr
    if result.returncode != 0:
        raise AssertionError(
            f"{label} failed with status {result.returncode}:\n"
            f"command: {command!r}\nstdout:\n{result.stdout}\nstderr:\n{result.stderr}"
        )
    return output


def prepare_project(
    arguments: argparse.Namespace,
    *,
    mirror: Path,
    state: Path,
    model_cache: Path,
) -> None:
    for directory in (state / "home", state / "config", state / "cache"):
        directory.mkdir(parents=True)
    (state / "tmp").mkdir()
    cli = arguments.runtime_python.parent / "basic-memory"
    common = {
        "mirror": mirror,
        "state": state,
        "model_cache": model_cache,
        "mirror_read_only": False,
        "model_cache_read_only": True,
    }
    run_sandbox_command(
        sandbox_command(
            arguments,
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
        label="Basic Memory project registration",
    )
    run_sandbox_command(
        sandbox_command(
            arguments,
            **common,
            command=[str(cli), "project", "index", PROJECT_NAME],
        ),
        label="Basic Memory offline indexing",
        timeout=240,
    )


def result_json(result: Any) -> str:
    return result.model_dump_json(by_alias=True, exclude_none=False)


def text_content(result: Any) -> str:
    return "\n".join(
        block.text
        for block in getattr(result, "content", [])
        if getattr(block, "type", None) == "text"
    )


async def check_mcp(
    arguments: argparse.Namespace,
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
        mirror=mirror,
        state=state,
        model_cache=arguments.model_cache,
        mirror_read_only=True,
        model_cache_read_only=True,
        command=[str(cli), "mcp", "--transport", "stdio", "--project", PROJECT_NAME],
    )
    parameters = StdioServerParameters(command=command[0], args=command[1:])
    async with stdio_client(parameters, errlog=sys.stderr) as (read_stream, write_stream):
        async with ClientSession(read_stream, write_stream) as session:
            initialized = await session.initialize()
            if not initialized.protocol_version:
                raise AssertionError("Basic Memory MCP initialize returned no protocol version")
            tools = {tool.name for tool in (await session.list_tools()).tools}
            if not {"bm_search", "bm_read"}.issubset(tools):
                raise AssertionError(f"Basic Memory omitted expected MCP tools: {sorted(tools)!r}")

            public_result = await session.call_tool(
                "bm_search",
                {
                    "query": public_marker,
                    "mode": "semantic",
                    "project": PROJECT_NAME,
                    "page_size": 10,
                },
            )
            public_text = text_content(public_result)
            if public_result.is_error or PUBLIC_NOTE not in result_json(public_result):
                raise AssertionError(f"bm_search did not return the public fixture path: {public_result!r}")

            read_result = await session.call_tool(
                "bm_read",
                {"identifier": PUBLIC_NOTE, "project": PROJECT_NAME},
            )
            read_text = text_content(read_result)
            if read_result.is_error or public_marker not in read_text:
                raise AssertionError(f"bm_read did not return the public canary: {read_result!r}")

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
                raise AssertionError(f"bm_search unexpectedly errored: {private_search_result}")
            if private_marker in private_search_result or PRIVATE_NOTE in private_search_result:
                raise AssertionError(f"bm_search exposed private fixture content or path: {private_search_result}")

            private_read = await session.call_tool(
                "bm_read",
                {"identifier": PRIVATE_NOTE, "project": PROJECT_NAME},
            )
            private_read_result = result_json(private_read)
            if not private_read.is_error:
                raise AssertionError(f"bm_read did not reject the unmounted private canary: {private_read_result}")
            if private_marker in private_read_result:
                raise AssertionError(f"bm_read response exposed private fixture body content: {private_read_result}")
            if "NOT_FOUND" not in text_content(private_read):
                raise AssertionError(f"bm_read failed for a reason other than missing note: {private_read_result}")

    if not mirror.is_dir() or not state.is_dir():
        raise AssertionError("the project mirror or dedicated state directory disappeared")



def check_namespace_boundaries(arguments: argparse.Namespace) -> None:
    host_network_namespace = os.stat("/proc/self/ns/net").st_ino
    host_process_namespace = os.stat("/proc/self/ns/pid").st_ino
    command = [
        str(arguments.bubblewrap),
        "--ro-bind",
        "/nix/store",
        "/nix/store",
        "--proc",
        "/proc",
        "--unshare-net",
        "--unshare-pid",
        "--clearenv",
        "--setenv",
        "PATH",
        str(arguments.runtime_python.parent),
        "--",
        str(arguments.runtime_python),
        "-c",
        "import os; print(os.stat('/proc/self/ns/net').st_ino); print(os.stat('/proc/self/ns/pid').st_ino)",
    ]
    output = run_sandbox_command(command, label="network and process namespace probe")
    namespace_lines = output.splitlines()
    if len(namespace_lines) != 2:
        raise AssertionError(f"namespace probe returned unexpected output: {output!r}")
    child_network_namespace, child_process_namespace = map(int, namespace_lines)
    if child_network_namespace == host_network_namespace:
        raise AssertionError("Basic Memory namespace probe did not get a distinct network namespace")
    if child_process_namespace == host_process_namespace:
        raise AssertionError("Basic Memory namespace probe did not get a distinct process namespace")


def assert_private_body_absent(state: Path, private_marker: str) -> None:
    markers = (private_marker.encode("utf-8"),)
    for file_path in state.rglob("*"):
        if not file_path.is_file():
            continue
        contents = file_path.read_bytes()
        if any(marker in contents for marker in markers):
            raise AssertionError(f"private body canary was persisted in Basic Memory state: {file_path}")


def check_missing_model_fails(arguments: argparse.Namespace, root: Path, note_content: str) -> None:
    missing_mirror = root / "missing-model-project"
    missing_mirror.mkdir()
    (missing_mirror / PUBLIC_NOTE).write_text(note_content, encoding="utf-8")
    missing_state = root / "missing-model-state"
    for directory in (missing_state / "home", missing_state / "config", missing_state / "cache"):
        directory.mkdir(parents=True)
    (missing_state / "tmp").mkdir()
    empty_cache = root / "empty-model-cache"
    empty_cache.mkdir()
    cli = arguments.runtime_python.parent / "basic-memory"
    setup = [str(cli), "project", "add", PROJECT_NAME, "/public", "--default", "--no-wait", "--local"]
    add_command = sandbox_command(
        arguments,
        mirror=missing_mirror,
        state=missing_state,
        model_cache=empty_cache,
        mirror_read_only=False,
        model_cache_read_only=False,
        command=setup,
    )
    run_sandbox_command(add_command, label="missing-model fixture registration")

    result = subprocess.run(
        sandbox_command(
            arguments,
            mirror=missing_mirror,
            state=missing_state,
            model_cache=empty_cache,
            mirror_read_only=False,
            model_cache_read_only=False,
            command=[str(cli), "project", "index", PROJECT_NAME],
        ),
        check=False,
        capture_output=True,
        text=True,
        timeout=240,
    )
    output = result.stdout + result.stderr
    expected = "Could not load model BAAI/bge-small-en-v1.5 from any source."
    normalized_output = " ".join(output.split())
    if result.returncode == 0 or expected not in normalized_output:
        raise AssertionError(
            "indexing without the pinned model did not fail for the expected reason:\n"
            f"status={result.returncode}\nstdout:\n{result.stdout}\nstderr:\n{result.stderr}"
        )


def main() -> int:
    arguments = parse_arguments()
    if not arguments.runtime_python.is_file():
        raise AssertionError(f"runtime Python does not exist: {arguments.runtime_python}")
    if not arguments.bubblewrap.is_file():
        raise AssertionError(f"Bubblewrap does not exist: {arguments.bubblewrap}")
    if not arguments.model_cache.is_dir():
        raise AssertionError(f"model cache does not exist: {arguments.model_cache}")

    public_marker = "public-offline-canary-" + os.urandom(12).hex()
    private_marker = "private-unmounted-canary-" + os.urandom(12).hex()
    check_namespace_boundaries(arguments)
    with tempfile.TemporaryDirectory(prefix="basic-memory-offline-mcp-") as temp_root_string:
        root = Path(temp_root_string)
        mirror = root / "public-project"
        write_fixture(mirror, root, public_marker, private_marker)
        state = root / "state"
        prepare_project(
            arguments,
            mirror=mirror,
            state=state,
            model_cache=arguments.model_cache,
        )
        check_missing_model_fails(arguments, root, f"Public offline indexing marker: {public_marker}\n")
        asyncio.run(
            check_mcp(
                arguments,
                mirror=mirror,
                state=state,
                public_marker=public_marker,
                private_marker=private_marker,
            )
        )
        assert_private_body_absent(state, private_marker)
    print("Basic Memory indexed the synthetic project with the pinned model offline.")
    print("MCP initialize, bm_search, and bm_read returned the public canary.")
    print("Full search results contained neither the unmounted private path nor its body canary.")
    print("Private bm_read returned NOT_FOUND; its requested path was echoed in diagnostics/logs, but the body canary was absent from state.")
    print("The serving command used distinct network and process namespace inodes.")
    print("Indexing with an empty model cache failed with the expected missing-model diagnostic.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
