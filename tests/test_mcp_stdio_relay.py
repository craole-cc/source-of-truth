"""Behavior tests for the test-only bounded MCP stdio relay."""

from __future__ import annotations

import asyncio
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from mcp_stdio_relay import RelayError, relay_mcp_stdio


class CaptureWriter:
    def __init__(self) -> None:
        self.data = bytearray()

    def write(self, data: bytes) -> None:
        self.data.extend(data)

    async def drain(self) -> None:
        await asyncio.sleep(0)


class BlockedWriter(CaptureWriter):
    def __init__(self) -> None:
        super().__init__()
        self.started = asyncio.Event()
        self.cancelled = False

    async def drain(self) -> None:
        self.started.set()
        try:
            await asyncio.Event().wait()
        except asyncio.CancelledError:
            self.cancelled = True
            raise


def reader_with(data: bytes | None, *, limit: int = 4096) -> asyncio.StreamReader:
    reader = asyncio.StreamReader(limit=limit)
    if data is not None:
        reader.feed_data(data)
        reader.feed_eof()
    return reader


def child_code(source: str) -> list[str]:
    return [sys.executable, "-c", source]


async def wait_for_path(path: Path) -> None:
    while not path.exists():
        await asyncio.sleep(0.01)


class McpStdioRelayTests(unittest.IsolatedAsyncioTestCase):
    async def relay(
        self,
        code: str,
        input_bytes: bytes | None,
        **limits: float,
    ) -> tuple[int, CaptureWriter, CaptureWriter]:
        output = CaptureWriter()
        stderr = CaptureWriter()
        status = await relay_mcp_stdio(
            child_code(code),
            reader_with(input_bytes),
            output,
            stderr,
            **limits,
        )
        return status, output, stderr

    async def test_forwards_multiple_json_lines_and_stderr(self) -> None:
        messages = b'{"jsonrpc":"2.0","id":1}\n{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
        code = (
            "import sys; "
            "sys.stderr.buffer.write(b'relay-child-ready\\n'); sys.stderr.flush(); "
            "[ (sys.stdout.buffer.write(line), sys.stdout.buffer.flush()) "
            "for line in sys.stdin.buffer ]"
        )

        status, output, stderr = await self.relay(code, messages)

        self.assertEqual(status, 0)
        self.assertEqual(output.data, messages)
        self.assertEqual(stderr.data, b"relay-child-ready\n")

    async def test_rejects_oversized_client_frame_and_kills_child(self) -> None:
        code = "import sys,time; time.sleep(30)"
        with self.assertRaisesRegex(RelayError, "client input MCP line exceeded"):
            await self.relay(
                code,
                b'{"payload":"' + b"x" * 100 + b'"}\n',
                max_frame_bytes=64,
                frame_timeout=2,
                session_timeout=3,
            )

    async def test_rejects_session_total_above_byte_cap(self) -> None:
        messages = b'{"id":1}\n{"id":2}\n'
        code = (
            "import sys; "
            "[ (sys.stdout.buffer.write(line), sys.stdout.buffer.flush()) "
            "for line in sys.stdin.buffer ]"
        )
        with self.assertRaisesRegex(
            RelayError, "client input exceeded the 15-byte session limit"
        ):
            await self.relay(
                code,
                messages,
                max_frame_bytes=64,
                max_session_bytes=15,
                frame_timeout=2,
                session_timeout=3,
            )

    async def test_rejects_oversized_child_frame(self) -> None:
        frame = '{"payload":"' + "x" * 100 + '"}\n'
        code = f"import sys; sys.stdout.write({frame!r}); sys.stdout.flush()"
        with self.assertRaisesRegex(RelayError, "child output MCP line exceeded"):
            await self.relay(
                code,
                b"",
                max_frame_bytes=64,
                frame_timeout=2,
                session_timeout=3,
            )

    async def test_stderr_limit_terminates_noisy_child(self) -> None:
        code = "import sys,time; sys.stderr.write('x' * 4096); sys.stderr.flush(); time.sleep(30)"
        with self.assertRaisesRegex(
            RelayError, "child stderr exceeded the 256-byte limit"
        ):
            await self.relay(
                code,
                b"",
                max_stderr_bytes=256,
                frame_timeout=2,
                session_timeout=3,
            )

    async def test_frame_deadline_kills_descendant_with_inherited_pipes(self) -> None:
        with tempfile.TemporaryDirectory(prefix="mcp-relay-timeout-") as directory:
            ready = Path(directory) / "descendant-ready"
            marker = Path(directory) / "descendant-survived"
            descendant = (
                f"import pathlib,time; pathlib.Path({str(ready)!r}).write_text('ready'); "
                "time.sleep(2); "
                f"pathlib.Path({str(marker)!r}).write_text('alive')"
            )
            code = (
                "import subprocess,sys,time; "
                f"subprocess.Popen([sys.executable, '-c', {descendant!r}]); "
                "time.sleep(30)"
            )
            client_input = reader_with(None)
            output = CaptureWriter()
            stderr = CaptureWriter()
            relay_task = asyncio.create_task(
                relay_mcp_stdio(
                    child_code(code),
                    client_input,
                    output,
                    stderr,
                    frame_timeout=0.3,
                    session_timeout=3,
                )
            )
            await asyncio.wait_for(wait_for_path(ready), timeout=1)
            client_input.feed_data(b"{")
            with self.assertRaisesRegex(RelayError, "client input MCP frame exceeded"):
                await relay_task
            await asyncio.sleep(2.1)
            self.assertFalse(
                marker.exists(), "process-group cleanup left a descendant alive"
            )

    async def test_session_deadline_kills_descendant(self) -> None:
        with tempfile.TemporaryDirectory(
            prefix="mcp-relay-session-timeout-"
        ) as directory:
            ready = Path(directory) / "descendant-ready"
            marker = Path(directory) / "descendant-survived"
            descendant = (
                f"import pathlib,time; pathlib.Path({str(ready)!r}).write_text('ready'); "
                "time.sleep(2); "
                f"pathlib.Path({str(marker)!r}).write_text('alive')"
            )
            code = (
                "import subprocess,sys,time; "
                f"subprocess.Popen([sys.executable, '-c', {descendant!r}]); "
                "time.sleep(30)"
            )
            relay_task = asyncio.create_task(
                self.relay(
                    code,
                    None,
                    frame_timeout=2,
                    session_timeout=1,
                )
            )
            await asyncio.wait_for(wait_for_path(ready), timeout=0.7)
            with self.assertRaises(TimeoutError):
                await relay_task
            await asyncio.sleep(2.1)
            self.assertFalse(marker.exists(), "session timeout left a descendant alive")

    async def test_session_deadline_kills_pipe_holder_after_leader_exits(self) -> None:
        with tempfile.TemporaryDirectory(
            prefix="mcp-relay-exited-leader-"
        ) as directory:
            ready = Path(directory) / "descendant-ready"
            marker = Path(directory) / "descendant-survived"
            descendant = (
                f"import pathlib,time; pathlib.Path({str(ready)!r}).write_text('ready'); "
                "time.sleep(3); "
                f"pathlib.Path({str(marker)!r}).write_text('alive')"
            )
            code = (
                "import subprocess,sys; "
                f"subprocess.Popen([sys.executable, '-c', {descendant!r}])"
            )
            process_holder = []
            spawned = asyncio.Event()
            original_spawn = asyncio.create_subprocess_exec

            async def capture_process(*args, **kwargs):
                process = await original_spawn(*args, **kwargs)
                process_holder.append(process)
                spawned.set()
                return process

            with patch(
                "mcp_stdio_relay.asyncio.create_subprocess_exec", capture_process
            ):
                relay_task = asyncio.create_task(
                    relay_mcp_stdio(
                        child_code(code),
                        reader_with(b""),
                        CaptureWriter(),
                        CaptureWriter(),
                        frame_timeout=2,
                        session_timeout=2,
                    )
                )
                await asyncio.wait_for(spawned.wait(), timeout=0.5)
                await asyncio.wait_for(wait_for_path(ready), timeout=0.5)
            leader_status = await asyncio.wait_for(
                process_holder[0].wait(), timeout=0.5
            )
            self.assertEqual(leader_status, 0)
            self.assertFalse(
                relay_task.done(),
                "relay ended before the session deadline despite descendant-held pipes",
            )
            with self.assertRaises(TimeoutError):
                await relay_task
            await asyncio.sleep(3.1)
            self.assertFalse(
                marker.exists(),
                "session timeout left a pipe-holding descendant after its leader exited",
            )

    async def test_rejects_unterminated_input_line(self) -> None:
        with self.assertRaisesRegex(RelayError, "unterminated line"):
            await self.relay(
                "import time; time.sleep(30)",
                b'{"jsonrpc":"2.0"}',
                frame_timeout=2,
                session_timeout=3,
            )

    async def test_rejects_non_utf8_json_even_when_json_module_detects_utf16(
        self,
    ) -> None:
        utf16_frame = '{"jsonrpc":"2.0"}'.encode("utf-16-be") + b"\n"
        with self.assertRaisesRegex(RelayError, "not valid UTF-8 JSON"):
            await self.relay(
                "import time; time.sleep(30)",
                utf16_frame,
                frame_timeout=2,
                session_timeout=3,
            )

    async def test_rejects_nonstandard_json_numeric_constants(self) -> None:
        for constant in (b"NaN", b"Infinity", b"-Infinity"):
            with (
                self.subTest(constant=constant),
                self.assertRaisesRegex(RelayError, "non-standard JSON constant"),
            ):
                await self.relay(
                    "import time; time.sleep(30)",
                    b'{"value":' + constant + b"}\n",
                    frame_timeout=2,
                    session_timeout=3,
                )

    async def test_cleanup_cancels_blocked_writer_and_closes_child_pipes(self) -> None:
        code = "import sys; sys.stdout.write('{}\\n' * 20000); sys.stdout.flush()"
        writer = BlockedWriter()
        stderr = CaptureWriter()
        process_holder = []
        original_spawn = asyncio.create_subprocess_exec

        async def capture_process(*args, **kwargs):
            process = await original_spawn(*args, **kwargs)
            pipes = tuple(
                process._transport.get_pipe_transport(descriptor)
                for descriptor in (0, 1, 2)
            )
            process_holder.append((process, pipes))
            return process

        with (
            patch("mcp_stdio_relay.asyncio.create_subprocess_exec", capture_process),
            self.assertRaises(TimeoutError),
        ):
            await relay_mcp_stdio(
                child_code(code),
                reader_with(b""),
                writer,
                stderr,
                max_frame_bytes=64,
                frame_timeout=2,
                session_timeout=0.1,
            )
        self.assertTrue(writer.started.is_set())
        self.assertTrue(writer.cancelled, "cleanup did not cancel blocked output drain")
        self.assertEqual(len(process_holder), 1)
        process, pipes = process_holder[0]
        self.assertIsNotNone(process.returncode, "relay cleanup did not reap its child")
        for descriptor, pipe in enumerate(pipes):
            with self.subTest(descriptor=descriptor):
                self.assertIsNotNone(pipe, f"child pipe {descriptor} was not captured")
                self.assertTrue(
                    pipe.is_closing(), f"child pipe {descriptor} is not closing"
                )
                file_object = pipe.get_extra_info("pipe")
                self.assertIsNotNone(file_object)
                self.assertTrue(
                    file_object.closed, f"child pipe {descriptor} file stayed open"
                )


if __name__ == "__main__":
    unittest.main()
