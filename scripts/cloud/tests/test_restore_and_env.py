import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location("cloud_restore", ROOT / "scripts/cloud/restore.py")
restore = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(restore)


class RestoreTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(); self.root = Path(self.temp.name)
        self.archive = self.root / "assets.tar.gz"; self.destination = self.root / "restored"

    def tearDown(self): self.temp.cleanup()

    def make_archive(self, extras=(), bad_file_hash=False):
        data = b"authored model bytes"
        records = [{"path": "assets-out/model.glb", "bytes": len(data),
                    "sha256": "0" * 64 if bad_file_hash else hashlib.sha256(data).hexdigest()}]
        with tarfile.open(self.archive, "w:gz") as tar:
            for name, body in [("assets-out/model.glb", data), ("FILE-MANIFEST.json", json.dumps(records).encode())]:
                info = tarfile.TarInfo(name); info.size = len(body); tar.addfile(info, io.BytesIO(body))
            for info, body in extras: tar.addfile(info, io.BytesIO(body) if body is not None else None)
        return restore.sha256(self.archive)

    def test_download_takes_the_named_asset_by_rest(self):
        calls = []
        def run(args, check, **kwargs):
            calls.append(args)
            if args[-1].endswith("/releases/tags/r1"):
                assets = [{"name": "other.tar.gz", "id": 1}, {"name": "assets.tar.gz", "id": 7}]
                return subprocess.CompletedProcess(args, 0, stdout=json.dumps({"assets": assets}))
            kwargs["stdout"].write(b"archive bytes")
            return subprocess.CompletedProcess(args, 0)
        with mock.patch.object(restore.subprocess, "run", run):
            target = restore.download("o/r", "r1", "assets.tar.gz", self.root)
            self.assertEqual(target.read_bytes(), b"archive bytes")
            self.assertEqual(calls[1][-1], "repos/o/r/releases/assets/7")
            self.assertNotIn("release", calls[0][1:2])
            with self.assertRaises(ValueError): restore.download("o/r", "r1", "missing.tar.gz", self.root)

    def test_verified_restore_is_idempotent(self):
        digest = self.make_archive()
        self.assertEqual(restore.restore(self.archive, digest, self.destination, "assets"), 1)
        self.assertEqual(restore.restore(self.archive, digest, self.destination, "assets"), 1)
        self.assertEqual((self.destination / "assets-out/model.glb").read_bytes(), b"authored model bytes")

    def test_wrong_archive_or_file_hash_publishes_no_model(self):
        digest = self.make_archive(bad_file_hash=True)
        with self.assertRaises(ValueError): restore.restore(self.archive, "0" * 64, self.destination, "assets")
        with self.assertRaises(ValueError): restore.restore(self.archive, digest, self.destination, "assets")
        self.assertFalse((self.destination / "assets-out/model.glb").exists())

    def test_traversal_and_symlink_members_are_rejected(self):
        for name in ("../escaped", "/tmp/escaped", "C:/escaped", "..\\escaped"):
            with self.subTest(name=name):
                info = tarfile.TarInfo(name); info.size = 1
                digest = self.make_archive([(info, b"x")])
                with self.assertRaises(ValueError): restore.restore(self.archive, digest, self.destination, "assets")
        link = tarfile.TarInfo("assets-out/link"); link.type = tarfile.SYMTYPE; link.linkname = "../../escaped"
        digest = self.make_archive([(link, None)])
        with self.assertRaises(ValueError): restore.restore(self.archive, digest, self.destination, "assets")

    def test_changed_file_and_symlink_parent_are_preserved(self):
        digest = self.make_archive(); folder = self.destination / "assets-out"; folder.mkdir(parents=True)
        target = folder / "model.glb"; target.write_bytes(b"new cloud edit")
        with self.assertRaises(ValueError): restore.restore(self.archive, digest, self.destination, "assets")
        self.assertEqual(target.read_bytes(), b"new cloud edit")
        target.unlink(); folder.rmdir(); outside = self.root / "outside"; outside.mkdir(); folder.symlink_to(outside)
        with self.assertRaises(ValueError): restore.restore(self.archive, digest, self.destination, "assets")
        self.assertEqual(list(outside.iterdir()), [])

    def test_file_created_after_preflight_is_not_overwritten(self):
        digest = self.make_archive(); original = os.link
        def raced_link(source, destination):
            Path(destination).write_bytes(b"concurrent cloud edit")
            original(source, destination)
        with mock.patch.object(restore.os, "link", side_effect=raced_link):
            with self.assertRaises(FileExistsError):
                restore.restore(self.archive, digest, self.destination, "assets")
        self.assertEqual((self.destination / "assets-out/model.glb").read_bytes(), b"concurrent cloud edit")


class EnvironmentTests(unittest.TestCase):
    def test_bash_and_zsh_support_relocated_clone_and_explicit_paths(self):
        with tempfile.TemporaryDirectory(prefix="vectorfs cloud ") as directory:
            root = Path(directory); (root / "scripts").mkdir()
            shutil.copy2(ROOT / "scripts/env.sh", root / "scripts/env.sh")
            subprocess.run(["git", "init", "--quiet", str(root)], check=True)
            env = {k: v for k, v in os.environ.items() if not k.startswith(("VFS_", "CARGO_", "RUSTUP_", "BLENDER"))}
            env.update(VFS_STORAGE_ROOT=str(root / "runtime"), CARGO_HOME=str(root / "own cargo"),
                       RUSTUP_HOME=str(root / "own rustup"))
            for shell in ("bash", "zsh"):
                if not shutil.which(shell): continue
                command = 'source "$1/scripts/env.sh" codex || exit; exec "$2" -c '\
                          + "'import os,json; print(json.dumps({k:os.environ.get(k) for k in [\"VFS_MAIN\",\"VFS_LANE\",\"CARGO_HOME\",\"RUSTUP_HOME\",\"CARGO_TARGET_DIR\",\"CARGO_BUILD_JOBS\"]}))'"
                out = subprocess.check_output([shell, "-c", command, "test", str(root), sys.executable], cwd="/", env=env)
                result = json.loads(out)
                self.assertEqual(Path(result["VFS_MAIN"]), root.resolve())
                self.assertEqual(result["VFS_LANE"], "codex")
                self.assertEqual(result["CARGO_HOME"], env["CARGO_HOME"])
                self.assertEqual(result["RUSTUP_HOME"], env["RUSTUP_HOME"])
                self.assertEqual(result["CARGO_TARGET_DIR"], str(root / "runtime/target/codex"))
                self.assertEqual(result["CARGO_BUILD_JOBS"], "4")


if __name__ == "__main__": unittest.main()
