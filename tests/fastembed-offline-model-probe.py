#!/usr/bin/env python3
"""Verify the pinned FastEmbed cache with no network in the embedding process."""

from __future__ import annotations

import argparse
import errno
import os
import shutil
import socket
import subprocess
import sys
import tempfile
from pathlib import Path

MODEL_NAME = "BAAI/bge-small-en-v1.5"
MODEL_REPOSITORY = "qdrant/bge-small-en-v1.5-onnx-q"
MODEL_REVISION = "aa8f8b060edb00e03bfdd08813a2949946c8ba55"
EXPECTED_FILES = {
    ".gitattributes",
    "README.md",
    "config.json",
    "model_optimized.onnx",
    "ort_config.json",
    "special_tokens_map.json",
    "tokenizer.json",
    "tokenizer_config.json",
    "vocab.txt",
}
EXPECTED_FILE_SIZES = {
    ".gitattributes": 1519,
    "README.md": 900,
    "config.json": 706,
    "model_optimized.onnx": 66465124,
    "ort_config.json": 1272,
    "special_tokens_map.json": 695,
    "tokenizer.json": 711396,
    "tokenizer_config.json": 1242,
    "vocab.txt": 231508,
}
EXPECTED_NETWORK_FAILURES = {
    errno.ECONNREFUSED,
    errno.EHOSTUNREACH,
    errno.ENETUNREACH,
}


def parse_arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model-cache", type=Path, required=True)
    parser.add_argument("--runtime-python", type=Path, required=True)
    parser.add_argument("--bubblewrap", type=Path, required=True)
    parser.add_argument("--child", action="store_true")
    parser.add_argument("--canary-port", type=int)
    parser.add_argument("--parent-net-namespace", type=int)
    return parser.parse_args()


def check_canary_is_unreachable(port: int) -> None:
    try:
        with socket.create_connection(("127.0.0.1", port), timeout=2):
            raise AssertionError("the host loopback listener was reachable in the child namespace")
    except OSError as error:
        if error.errno not in EXPECTED_NETWORK_FAILURES:
            raise AssertionError(
                f"loopback canary failed for an unexpected reason: {error!r}"
            ) from error


def check_cached_tree(model_cache: Path) -> None:
    from huggingface_hub import get_cached_repo_tree

    files = get_cached_repo_tree(
        MODEL_REPOSITORY,
        revision=MODEL_REVISION,
        cache_dir=model_cache,
    )
    cached_names = {file.path for file in files}
    if cached_names != EXPECTED_FILES:
        raise AssertionError(f"cached model tree differs from the pinned tree: {cached_names!r}")
    cached_sizes = {file.path: file.size for file in files}
    if cached_sizes != EXPECTED_FILE_SIZES:
        raise AssertionError(f"cached model sizes differ from the pinned tree: {cached_sizes!r}")


def check_snapshot_download(model_cache: Path) -> Path:
    from huggingface_hub import snapshot_download

    return Path(
        snapshot_download(
            repo_id=MODEL_REPOSITORY,
            cache_dir=str(model_cache),
            allow_patterns=[
                "config.json",
                "tokenizer.json",
                "tokenizer_config.json",
                "special_tokens_map.json",
                "preprocessor_config.json",
                "model_optimized.onnx",
            ],
            local_files_only=True,
        )
    )


def run_embedding(model_cache: Path) -> None:
    import numpy
    from fastembed import TextEmbedding

    embedding = TextEmbedding(
        model_name=MODEL_NAME,
        cache_dir=str(model_cache),
        threads=1,
        providers=["CPUExecutionProvider"],
        local_files_only=True,
    )
    vector = next(embedding.embed(["Synthetic public model cache canary."]))
    vector_array = numpy.asarray(vector)
    if vector_array.shape != (384,):
        raise AssertionError(f"unexpected embedding shape: {vector_array.shape!r}")
    if not numpy.isfinite(vector_array).all():
        raise AssertionError("synthetic embedding contains a non-finite value")


def check_missing_model_file_fails(model_cache: Path) -> None:
    from fastembed import TextEmbedding

    with tempfile.TemporaryDirectory(prefix="fastembed-missing-model-") as temp_root:
        broken_cache = Path(temp_root) / "cache"
        shutil.copytree(model_cache, broken_cache, symlinks=True)
        for directory in (broken_cache, *[path for path in broken_cache.rglob("*") if path.is_dir()]):
            directory.chmod(0o755)
        snapshot = (
            broken_cache
            / "models--qdrant--bge-small-en-v1.5-onnx-q"
            / "snapshots"
            / MODEL_REVISION
        )
        (snapshot / "model_optimized.onnx").unlink()
        try:
            TextEmbedding(
                model_name=MODEL_NAME,
                cache_dir=str(broken_cache),
                threads=1,
                providers=["CPUExecutionProvider"],
                local_files_only=True,
            )
        except ValueError as error:
            expected = f"Could not load model {MODEL_NAME} from any source."
            if expected not in str(error):
                raise AssertionError(
                    f"missing model failed with an unexpected error: {error!r}"
                ) from error
        else:
            raise AssertionError("FastEmbed accepted a cache without model_optimized.onnx")


def run_child(arguments: argparse.Namespace) -> None:
    if arguments.canary_port is None:
        raise AssertionError("child requires the controlled loopback canary port")
    if arguments.parent_net_namespace is None:
        raise AssertionError("child requires the parent network namespace inode")
    child_net_namespace = os.stat("/proc/self/ns/net").st_ino
    if child_net_namespace == arguments.parent_net_namespace:
        raise AssertionError("Bubblewrap did not create a distinct network namespace")
    check_canary_is_unreachable(arguments.canary_port)
    check_cached_tree(arguments.model_cache)
    check_snapshot_download(arguments.model_cache)
    run_embedding(arguments.model_cache)
    check_missing_model_file_fails(arguments.model_cache)
    print("offline embedding: 1 synthetic vector, dimension 384")
    print("missing model_optimized.onnx: rejected")
    print("network namespace inode: distinct from parent")
    print("host IPv4 loopback canary: unreachable in unshared network namespace")


def run_parent(arguments: argparse.Namespace) -> None:
    if not arguments.runtime_python.is_file():
        raise AssertionError(f"runtime interpreter does not exist: {arguments.runtime_python}")
    if not arguments.bubblewrap.is_file():
        raise AssertionError(f"Bubblewrap executable does not exist: {arguments.bubblewrap}")

    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(5)
        host, port = listener.getsockname()
        with socket.create_connection((host, port), timeout=2):
            accepted, _ = listener.accept()
            accepted.close()

        with tempfile.TemporaryDirectory(prefix="fastembed-offline-") as temp_root:
            Path(temp_root, "home").mkdir()
            command = [
                str(arguments.bubblewrap),
                "--unshare-net",
                "--clearenv",
                "--ro-bind",
                "/nix/store",
                "/nix/store",
                "--proc",
                "/proc",
                "--dev",
                "/dev",
                "--bind",
                temp_root,
                "/tmp",
                "--chdir",
                "/tmp",
                "--setenv",
                "HOME",
                "/tmp/home",
                "--setenv",
                "TMPDIR",
                "/tmp",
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
                "PYTHONDONTWRITEBYTECODE",
                "1",
                "--setenv",
                "TOKENIZERS_PARALLELISM",
                "false",
                "--",
                str(arguments.runtime_python),
                str(Path(__file__).resolve()),
                "--model-cache",
                str(arguments.model_cache),
                "--runtime-python",
                str(arguments.runtime_python),
                "--bubblewrap",
                str(arguments.bubblewrap),
                "--canary-port",
                str(port),
                "--parent-net-namespace",
                str(os.stat("/proc/self/ns/net").st_ino),
                "--child",
            ]
            result = subprocess.run(
                command,
                check=False,
                capture_output=True,
                text=True,
                timeout=180,
            )
            if result.returncode != 0:
                raise AssertionError(
                    "offline FastEmbed child failed:\n"
                    f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}"
                )
            if "offline embedding: 1 synthetic vector, dimension 384" not in result.stdout:
                raise AssertionError(f"offline embedding success marker missing: {result.stdout!r}")
            print(result.stdout, end="")


def main() -> int:
    arguments = parse_arguments()
    if arguments.child:
        run_child(arguments)
    else:
        run_parent(arguments)
    return 0


if __name__ == "__main__":
    sys.exit(main())
