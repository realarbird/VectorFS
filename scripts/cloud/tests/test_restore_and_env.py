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
SPEC = importlib.util.spec_from_file_location("cloud_pack", ROOT / "scripts/cloud/pack-assets.py")
pack = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(pack)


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


class PackTests(unittest.TestCase):
    """Gates S2 and S3 of docs/design/m8-shared-models-in-the-release.md."""
    NAMES = ["assets-out/airports/common/kit/b.glb", "assets-out/airports/common/kit/a.glb"]

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(); self.root = Path(self.temp.name)

    def tearDown(self): self.temp.cleanup()

    def storage(self, name, when):
        root = self.root / name
        for path in self.NAMES:
            file = root / path; file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(path[-5:].encode() * 100); os.utime(file, (when, when))
        return root

    def test_the_same_files_give_the_same_archive(self):
        one = pack.pack(self.storage("one", 1_000_000_000), self.NAMES, self.root / "x.tar.gz")
        with mock.patch("time.time", return_value=2_000_000_000.0):  # gzip writes the time of day by itself
            two = pack.pack(self.storage("two", 1_700_000_000), self.NAMES[::-1], self.root / "two" / "x.tar.gz")
        self.assertEqual(one, two)
        self.assertEqual((self.root / "x.tar.gz").read_bytes(), (self.root / "two/x.tar.gz").read_bytes())
        with tarfile.open(self.root / "x.tar.gz") as tar:
            self.assertEqual(sorted(tar.getnames()), sorted(self.NAMES + ["FILE-MANIFEST.json"]))

    def test_a_restore_cut_short_leaves_no_manifest(self):
        entry = pack.pack(self.storage("one", 0), self.NAMES, self.root / "x.tar.gz")
        original, restored = os.link, self.root / "restored"
        for whole in range(len(self.NAMES) + 1):
            left = [whole]
            def full(source, destination):
                if not left[0]: raise OSError(28, "No space left on device")
                left[0] -= 1; original(source, destination)
            with mock.patch.object(restore.os, "link", side_effect=full), self.assertRaises(OSError):
                restore.restore(self.root / "x.tar.gz", entry["sha256"], restored, "a-manifest")
            self.assertFalse((restored / "manifests/a-manifest.json").exists())
            shutil.rmtree(restored)
        restore.restore(self.root / "x.tar.gz", entry["sha256"], restored, "a-manifest")
        self.assertTrue((restored / "manifests/a-manifest.json").exists())

    def test_what_isn_t_a_file_under_assets_out_is_refused(self):
        storage = self.storage("one", 0); (storage / "other").write_bytes(b"x")
        (storage / "assets-out/link").symlink_to(storage / "other")
        for names in ([], self.NAMES * 2, ["other"], ["assets-out/../other"], ["/etc/hosts"], ["assets-out/no"],
                      ["assets-out/link"], ["assets-out/airports"], ["assets-out//airports/common/kit/a.glb"]):
            with self.subTest(names=names), self.assertRaises(ValueError):
                pack.pack(storage, names, self.root / "x.tar.gz")
        self.assertFalse((self.root / "x.tar.gz").exists())

    def test_two_archives_of_assets_restore_side_by_side(self):
        first, second = self.storage("one", 0), self.storage("two", 0)
        entries = [pack.pack(first, self.NAMES[:1], self.root / "r2.tar.gz"),
                   pack.pack(second, self.NAMES[1:], self.root / "shared.tar.gz")]
        del entries[0]["manifest"]
        checkout, storage = self.root / "checkout", self.root / "restored"
        (checkout / "docs/cloud").mkdir(parents=True); (checkout / "scripts/cloud").mkdir(parents=True)
        shutil.copy2(ROOT / "scripts/cloud/restore.py", checkout / "scripts/cloud/restore.py")
        listing = {"repository": "o/r", "release": "r", "artifacts": entries}
        (checkout / "docs/cloud/artifacts.json").write_text(json.dumps(listing))
        def fetch(repository, release, name, directory):
            return Path(shutil.copy2(self.root / name, Path(directory) / name))
        def run():
            with (mock.patch.object(restore, "__file__", str(checkout / "scripts/cloud/restore.py")),
                  mock.patch.object(restore, "download", fetch),
                  mock.patch.object(sys, "argv", ["restore.py", "--only", "assets", "--storage", str(storage)])):
                return restore.main()
        def held(): return {str(p.relative_to(storage)): p.read_bytes() for p in storage.rglob("*") if p.is_file()}
        self.assertEqual(run(), 0)
        now = held()
        self.assertEqual(sorted(now), sorted(self.NAMES + ["manifests/assets.json", "manifests/shared-models.json"]))
        for name, manifest in zip(self.NAMES, ("assets", "shared-models")):
            self.assertEqual([r["path"] for r in json.loads(now[f"manifests/{manifest}.json"])], [name])
        self.assertEqual(run(), 0)
        self.assertEqual(held(), now)
        # A byte of the second archive changed: refused, and what's there stays.
        archive = self.root / "shared.tar.gz"; body = bytearray(archive.read_bytes()); body[-9] ^= 1
        archive.write_bytes(bytes(body))
        with self.assertRaises(ValueError): run()
        self.assertEqual(held(), now)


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
