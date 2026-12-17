#!/usr/bin/env python3
"""Exercise explicit public archive staging with disposable Git repositories."""

import importlib.util
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import tarfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "build/prepare-public-generation.py"
VERIFIER = ROOT / "build/verify-public-archive.py"
GIT = Path(shutil.which("git")).resolve()
SPEC = importlib.util.spec_from_file_location("public_generation_stager", SCRIPT)
STAGER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(STAGER)

EXAMPLE = "---\nid: example-a\ntype: fact\nvisibility: public\n---\nPublic synthetic content.\n"
SECRET = "---\nid: secret-a\ntype: fact\nvisibility: private\n---\nSynthetic private canary.\n"


class PublicGenerationTest(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="sot-public-stage-test-")
        self.root = Path(self.temporary.name)
        self.repo = self.root / "repo"
        self.parent = self.root / "generations"
        self.repo.mkdir()
        self.parent.mkdir()
        (self.repo / "library/public/rules").mkdir(parents=True)
        (self.repo / "library/private").mkdir()
        (self.repo / "library/public/rules/example.md").write_text(EXAMPLE)
        (self.repo / "library/private/secret.md").write_text(SECRET)
        self.git("init", "--quiet")

    def tearDown(self):
        self.temporary.cleanup()

    def git(self, *args):
        return subprocess.check_output([str(GIT), "-C", str(self.repo), *args], env={**os.environ, "GIT_CONFIG_GLOBAL": "/dev/null"})

    def commit(self):
        self.git("add", "library")
        self.git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "--quiet", "-m", "fixture")
        return self.git("rev-parse", "HEAD").decode().strip()

    def stage(self, commit, *extra, env=None):
        return subprocess.run([sys.executable, str(SCRIPT), "--repository", str(self.repo), "--commit", commit,
                               "--vault", "library", "--parent", str(self.parent), "--git", str(GIT),
                               "--verifier", str(VERIFIER), *extra], capture_output=True, text=True, timeout=60, env=env)

    def test_verified_generation_excludes_private_and_worktree_changes(self):
        commit = self.commit()
        (self.repo / "library/public/rules/example.md").write_text("uncommitted change\n")
        result = self.stage(commit)
        self.assertEqual(result.returncode, 0, result.stderr)
        output = json.loads(result.stdout)
        source, mirror = Path(output["source"]), Path(output["mirror"])
        self.assertEqual((source / "public/rules/example.md").read_text(), EXAMPLE)
        self.assertEqual((mirror / "public/rules/example.md").read_text(), EXAMPLE)
        self.assertFalse((source / "private").exists())
        self.assertFalse((mirror / "private").exists())
        self.assertTrue(Path(output["manifest"]).is_file())
        self.assertFalse(os.access(Path(output["generation"]) / "serve-mcp.sh", os.X_OK))

    def test_inherited_git_environment_does_not_redirect_archive(self):
        commit = self.commit()
        result = self.stage(commit, env={**os.environ, "GIT_DIR": str(self.root / "missing")})
        self.assertEqual(result.returncode, 0, result.stderr)
        source = Path(json.loads(result.stdout)["source"])
        self.assertEqual((source / "public/rules/example.md").read_text(), EXAMPLE)

    def test_public_symlink_is_rejected(self):
        (self.repo / "library/public/rules/link.md").symlink_to("../../private/secret.md")
        result = self.stage(self.commit())
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("tracked symlinks exist in the committed public/ tree", result.stderr)

    def test_export_ignore_cannot_omit_public_entries(self):
        (self.repo / "library/public/.gitattributes").write_text("rules/example.md export-ignore\n")
        result = self.stage(self.commit())
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("export-ignore or export-subst affects the committed public tree", result.stderr)

    def test_archive_traversal_is_rejected_before_extraction(self):
        archive = self.root / "hostile.tar"
        with tarfile.open(archive, "w") as tar:
            entry = tarfile.TarInfo("public/../escape")
            entry.size = 1
            tar.addfile(entry, io.BytesIO(b"x"))
        source, mirror = self.root / "source", self.root / "mirror"
        source.mkdir()
        mirror.mkdir()
        with self.assertRaises(STAGER.PreparationError):
            STAGER.extract_archive(archive, source, mirror)
        self.assertFalse((self.root / "escape").exists())

    def test_rejects_abbreviated_commit(self):
        result = self.stage(self.commit()[:12])
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("full lowercase Git object ID", result.stderr)


if __name__ == "__main__":
    unittest.main()
