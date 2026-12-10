import contextlib
import io
import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock


SCRIPT = Path(__file__).resolve().parents[1] / "build/check-rust-api.py"
SPEC = importlib.util.spec_from_file_location("check_rust_api", SCRIPT)
assert SPEC and SPEC.loader
DRIVER = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = DRIVER
SPEC.loader.exec_module(DRIVER)


class WorkspaceLibraryTests(unittest.TestCase):
    def test_selects_all_library_crate_types_from_workspace_members(self):
        metadata = {
            "workspace_members": ["local-a", "local-b"],
            "packages": [
                {
                    "id": "local-a",
                    "name": "alpha",
                    "manifest_path": "/repo/alpha/Cargo.toml",
                    "targets": [
                        {"name": "alpha", "kind": ["lib"], "crate_types": ["rlib"]},
                        {"name": "alpha_tool", "kind": ["bin"]},
                        {"name": "alpha_tests", "kind": ["test"]},
                        {"name": "alpha_dynamic", "kind": ["cdylib"], "crate_types": ["cdylib"]},
                        {"name": "alpha_static", "kind": ["staticlib"], "crate_types": ["staticlib"]},
                    ],
                },
                {
                    "id": "local-b",
                    "name": "beta-macros",
                    "manifest_path": "/repo/beta/Cargo.toml",
                    "targets": [
                        {"name": "beta_macros", "kind": ["proc-macro"], "crate_types": ["proc-macro"]},
                        {"name": "beta_shared", "kind": ["lib"], "crate_types": ["dylib"]},
                    ],
                },
                {
                    "id": "dependency",
                    "name": "external",
                    "manifest_path": "/cache/external/Cargo.toml",
                    "targets": [{"name": "external", "kind": ["lib"]}],
                },
            ],
        }

        self.assertEqual(
            DRIVER.workspace_libraries(metadata),
            [
                DRIVER.LibraryTarget("alpha", "alpha", "/repo/alpha/Cargo.toml"),
                DRIVER.LibraryTarget("alpha", "alpha_dynamic", "/repo/alpha/Cargo.toml"),
                DRIVER.LibraryTarget("alpha", "alpha_static", "/repo/alpha/Cargo.toml"),
                DRIVER.LibraryTarget("beta-macros", "beta_macros", "/repo/beta/Cargo.toml"),
                DRIVER.LibraryTarget("beta-macros", "beta_shared", "/repo/beta/Cargo.toml"),
            ],
        )

    def test_uses_cargo_metadata_target_directory_for_json(self):
        target = DRIVER.LibraryTarget("alpha", "alpha_lib", "/repo/alpha/Cargo.toml")

        self.assertEqual(
            DRIVER.rustdoc_json_path({"target_directory": "/tmp/cargo-target"}, target),
            Path("/tmp/cargo-target/doc/alpha_lib.json"),
        )


class DriverOrchestrationTests(unittest.TestCase):
    def invoke(self, rustdoc_status=0, create_json=True, checker_status=None, stale_json=False):
        with tempfile.TemporaryDirectory() as directory:
            target_dir = Path(directory) / "target"
            metadata = {
                "workspace_members": ["member"],
                "target_directory": str(target_dir),
                "packages": [
                    {
                        "id": "member",
                        "name": "alpha",
                        "manifest_path": "/repo/alpha/Cargo.toml",
                        "targets": [{"name": "alpha", "kind": ["lib"], "crate_types": ["rlib"]}],
                    }
                ],
            }
            completed = subprocess.CompletedProcess([], 0, json.dumps(metadata), "")
            rustdoc_path = target_dir / "doc" / "alpha.json"
            if stale_json:
                rustdoc_path.parent.mkdir(parents=True, exist_ok=True)
                rustdoc_path.write_text("stale output")
            calls = []

            def fake_run(command, cwd):
                calls.append(command)
                if command[:2] == ["cargo", "rustdoc"]:
                    if rustdoc_status == 0 and create_json:
                        rustdoc_path.parent.mkdir(parents=True, exist_ok=True)
                        rustdoc_path.write_text("{}")
                    return rustdoc_status
                checker = Path(command[1]).name
                return (checker_status or {}).get(checker, 0)

            stdout = io.StringIO()
            stderr = io.StringIO()
            with mock.patch.object(DRIVER.subprocess, "run", return_value=completed):
                with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
                    status = DRIVER.main(run=fake_run)
            return status, calls, stdout.getvalue(), stderr.getvalue(), rustdoc_path.exists()

    def test_rustdoc_failure_is_fatal_and_skips_checkers(self):
        status, calls, _, stderr, _ = self.invoke(rustdoc_status=1)

        self.assertEqual(status, 1)
        self.assertEqual(len(calls), 1)
        self.assertIn("rustdoc failed", stderr)

    def test_metadata_failure_stops_before_rustdoc(self):
        calls = []
        stderr = io.StringIO()
        metadata_error = subprocess.CalledProcessError(1, ["cargo", "metadata"])
        with mock.patch.object(DRIVER.subprocess, "run", side_effect=metadata_error):
            with contextlib.redirect_stderr(stderr):
                status = DRIVER.main(run=lambda command, cwd: calls.append(command) or 0)

        self.assertEqual(status, 2)
        self.assertEqual(calls, [])
        self.assertIn("cannot read Cargo workspace metadata", stderr.getvalue())

    def test_missing_json_after_successful_rustdoc_is_fatal(self):
        status, calls, _, stderr, stale_path_exists = self.invoke(create_json=False, stale_json=True)

        self.assertEqual(status, 1)
        self.assertEqual(len(calls), 1)
        self.assertIn("did not create", stderr)
        self.assertFalse(stale_path_exists)

    def test_checker_failure_is_fatal_and_does_not_skip_other_checkers(self):
        status, calls, _, stderr, _ = self.invoke(checker_status={DRIVER.CHECKERS[0]: 1})

        self.assertEqual(status, 1)
        self.assertEqual(len(calls), 1 + len(DRIVER.CHECKERS))
        self.assertIn("Rust API checks failed", stderr)

    def test_rustdoc_uses_locked_private_json_for_selected_library(self):
        target = DRIVER.LibraryTarget("alpha", "alpha", "/repo/alpha/Cargo.toml")

        self.assertEqual(
            DRIVER.rustdoc_command(target),
            [
                "cargo",
                "rustdoc",
                "--manifest-path",
                "/repo/alpha/Cargo.toml",
                "--package",
                "alpha",
                "--lib",
                "--locked",
                "--",
                "-Z",
                "unstable-options",
                "--output-format",
                "json",
                "--document-private-items",
            ],
        )


if __name__ == "__main__":
    unittest.main()
