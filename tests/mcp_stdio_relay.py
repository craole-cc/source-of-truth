"""Test-only bounded relay for newline-framed MCP stdio subprocesses.

This module is an experiment, not a production launcher. It currently relies
on CPython's private subprocess transport interface to close child pipes.
Callers must provide the trusted command and already-open client streams. The
child runs in a new process group so failures can terminate its descendants.
"""

from __future__ import annotations

import asyncio
import json
import os
import signal
from collections.abc import Sequence
from typing import Protocol


class RelayError(RuntimeError):
    """The MCP stream exceeded its framing, byte, or time limits."""


class AsyncByteWriter(Protocol):
    def write(self, data: bytes) -> object: ...

    async def drain(self) -> None: ...


class _FrameReader:
    def __init__(self, reader: asyncio.StreamReader) -> None:
        self.reader = reader
        self.pending = bytearray()
        self.pending_since: float | None = None

    async def read_json_line(
        self, *, label: str, max_bytes: int, timeout: float
    ) -> bytes | None:
        loop = asyncio.get_running_loop()
        frame_started = self.pending_since
        try:
            while True:
                newline = self.pending.find(b"\n")
                if newline >= 0:
                    frame_size = newline + 1
                    frame = bytes(self.pending[:frame_size])
                    del self.pending[:frame_size]
                    self.pending_since = loop.time() if self.pending else None
                    break
                if len(self.pending) > max_bytes:
                    raise RelayError(
                        f"{label} MCP line exceeded the {max_bytes}-byte limit"
                    )
                read_size = min(8_192, max_bytes + 1 - len(self.pending))
                if frame_started is None:
                    # An idle MCP stream is normal while the other direction
                    # waits for a request. Start this deadline on first bytes.
                    chunk = await self.reader.read(read_size)
                else:
                    remaining = frame_started + timeout - loop.time()
                    if remaining <= 0:
                        raise RelayError(
                            f"{label} MCP frame exceeded its {timeout:g}-second deadline"
                        )
                    async with asyncio.timeout(remaining):
                        chunk = await self.reader.read(read_size)
                if not chunk:
                    if not self.pending:
                        return None
                    raise RelayError(
                        f"{label} MCP stream ended with an unterminated line"
                    )
                if frame_started is None:
                    frame_started = loop.time()
                self.pending.extend(chunk)
                self.pending_since = frame_started
        except TimeoutError as error:
            raise RelayError(
                f"{label} MCP frame exceeded its {timeout:g}-second deadline"
            ) from error

        if len(frame) > max_bytes:
            raise RelayError(f"{label} MCP line exceeded the {max_bytes}-byte limit")
        try:
            text = frame[:-1].decode("utf-8", errors="strict")

            def reject_constant(value: str) -> None:
                raise RelayError(
                    f"{label} MCP line contains non-standard JSON constant {value}"
                )

            value = json.loads(text, parse_constant=reject_constant)
        except RelayError:
            raise
        except (UnicodeDecodeError, json.JSONDecodeError) as error:
            raise RelayError(f"{label} MCP line is not valid UTF-8 JSON") from error
        if not isinstance(value, dict):
            raise RelayError(f"{label} MCP frame must be a JSON object")
        return frame


async def _write_frame(
    writer: AsyncByteWriter, frame: bytes, *, label: str, timeout: float
) -> None:
    try:
        async with asyncio.timeout(timeout):
            writer.write(frame)
            await writer.drain()
    except TimeoutError as error:
        raise RelayError(
            f"{label} MCP frame write exceeded its {timeout:g}-second deadline"
        ) from error


async def _pump_input(
    source: _FrameReader,
    destination: asyncio.StreamWriter,
    *,
    max_frame_bytes: int,
    max_session_bytes: int,
    frame_timeout: float,
) -> None:
    total = 0
    while (
        frame := await source.read_json_line(
            label="client input", max_bytes=max_frame_bytes, timeout=frame_timeout
        )
    ) is not None:
        total += len(frame)
        if total > max_session_bytes:
            raise RelayError(
                f"client input exceeded the {max_session_bytes}-byte session limit"
            )
        await _write_frame(
            destination, frame, label="child input", timeout=frame_timeout
        )
    destination.close()
    try:
        await destination.wait_closed()
    except (BrokenPipeError, ConnectionResetError):
        pass


async def _pump_output(
    source: _FrameReader,
    destination: AsyncByteWriter,
    *,
    max_frame_bytes: int,
    max_session_bytes: int,
    frame_timeout: float,
) -> None:
    total = 0
    while (
        frame := await source.read_json_line(
            label="child output", max_bytes=max_frame_bytes, timeout=frame_timeout
        )
    ) is not None:
        total += len(frame)
        if total > max_session_bytes:
            raise RelayError(
                f"child output exceeded the {max_session_bytes}-byte session limit"
            )
        await _write_frame(
            destination, frame, label="client output", timeout=frame_timeout
        )


async def _pump_stderr(
    source: asyncio.StreamReader,
    destination: AsyncByteWriter,
    *,
    max_bytes: int,
    write_timeout: float,
) -> None:
    total = 0
    while chunk := await source.read(8_192):
        total += len(chunk)
        if total > max_bytes:
            raise RelayError(f"child stderr exceeded the {max_bytes}-byte limit")
        await _write_frame(
            destination, chunk, label="client stderr", timeout=write_timeout
        )


async def _kill_process_group(process: asyncio.subprocess.Process) -> None:
    # The leader may have exited while a descendant still owns a pipe, so kill
    # the process group even when ``process.returncode`` is already populated.
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    if process.returncode is None:
        try:
            await asyncio.wait_for(process.wait(), timeout=2)
        except TimeoutError:
            try:
                process.kill()
            except ProcessLookupError:
                pass
            try:
                await asyncio.wait_for(process.wait(), timeout=2)
            except TimeoutError as error:
                raise RelayError(
                    "child process could not be reaped after group termination"
                ) from error


def _close_child_pipes(process: asyncio.subprocess.Process) -> None:
    """Close the asyncio subprocess transports owned by this relay."""
    if process.stdin is not None:
        process.stdin.close()
    transport = getattr(process, "_transport", None)
    get_pipe_transport = getattr(transport, "get_pipe_transport", None)
    if not callable(get_pipe_transport):
        raise RelayError(
            "this Python runtime has no supported child-pipe close operation"
        )
    for descriptor in (0, 1, 2):
        pipe = get_pipe_transport(descriptor)
        if pipe is not None:
            pipe.close()


async def relay_mcp_stdio(
    command: Sequence[str],
    client_input: asyncio.StreamReader,
    client_output: AsyncByteWriter,
    client_stderr: AsyncByteWriter,
    *,
    max_frame_bytes: int = 24 * 1024 * 1024 + 256 * 1024,
    max_session_bytes: int = 64 * 1024 * 1024,
    max_stderr_bytes: int = 1024 * 1024,
    frame_timeout: float = 15,
    session_timeout: float = 3600,
    env: dict[str, str] | None = None,
) -> int:
    """Relay bounded JSON-lines between a client and a child until either ends.

    The client input reader should use a bounded asyncio stream transport. The
    relay itself reads only up to one byte past each configured line limit and
    retains at most one bounded line plus an 8 KiB read chunk.
    """
    if os.name != "posix":
        raise RelayError("the process-group relay prototype requires POSIX")
    if not command or min(max_frame_bytes, max_session_bytes, max_stderr_bytes) <= 0:
        raise ValueError("command and byte limits must be non-empty and positive")
    if frame_timeout <= 0 or session_timeout <= 0:
        raise ValueError("deadlines must be positive")

    process = await asyncio.create_subprocess_exec(
        *command,
        stdin=asyncio.subprocess.PIPE,
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.PIPE,
        start_new_session=True,
        limit=max_frame_bytes + 1,
        env=env,
    )
    assert process.stdin is not None
    assert process.stdout is not None
    assert process.stderr is not None

    input_task = asyncio.create_task(
        _pump_input(
            _FrameReader(client_input),
            process.stdin,
            max_frame_bytes=max_frame_bytes,
            max_session_bytes=max_session_bytes,
            frame_timeout=frame_timeout,
        )
    )
    output_task = asyncio.create_task(
        _pump_output(
            _FrameReader(process.stdout),
            client_output,
            max_frame_bytes=max_frame_bytes,
            max_session_bytes=max_session_bytes,
            frame_timeout=frame_timeout,
        )
    )
    stderr_task = asyncio.create_task(
        _pump_stderr(
            process.stderr,
            client_stderr,
            max_bytes=max_stderr_bytes,
            write_timeout=frame_timeout,
        )
    )
    wait_task = asyncio.create_task(process.wait())
    pumps = {input_task, output_task, stderr_task}
    wait_finished = False
    try:
        async with asyncio.timeout(session_timeout):
            while pumps:
                watched = set(pumps)
                if not wait_finished:
                    watched.add(wait_task)
                done, _ = await asyncio.wait(
                    watched, return_when=asyncio.FIRST_COMPLETED
                )
                if wait_task in done:
                    wait_finished = True
                    input_task.cancel()
                for task in done & pumps:
                    if not task.cancelled():
                        task.result()
                    pumps.remove(task)
            return await wait_task
    except BaseException as primary_error:
        all_tasks = (input_task, output_task, stderr_task, wait_task)
        for task in all_tasks:
            if not task.done():
                task.cancel()
        try:
            _close_child_pipes(process)
        except BaseException as cleanup_error:  # noqa: BLE001 - keep the triggering error primary.
            primary_error.add_note(f"child-pipe cleanup also failed: {cleanup_error!r}")
        try:
            await _kill_process_group(process)
        except BaseException as cleanup_error:  # noqa: BLE001 - preserve cancellation and relay errors.
            # Cleanup must not replace the framing, timeout, or cancellation
            # error that caused this path.
            primary_error.add_note(
                f"process-group cleanup also failed: {cleanup_error!r}"
            )
        try:
            await asyncio.wait_for(
                asyncio.gather(*all_tasks, return_exceptions=True), timeout=2
            )
        except BaseException as cleanup_error:  # noqa: BLE001 - preserve the original failure.
            for task in all_tasks:
                if not task.done():
                    task.cancel()
            primary_error.add_note(f"pump-task cleanup also failed: {cleanup_error!r}")
        raise
