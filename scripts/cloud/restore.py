#!/usr/bin/env python3
"""Download the private GitHub handoff archives and verify them before restoring."""
from __future__ import annotations
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import sys
import tarfile
import tempfile


def sha256(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""): digest.update(chunk)
    return digest.hexdigest()


def restore(archive, expected_sha, destination, label):
    if sha256(archive) != expected_sha:
        raise ValueError(f"Checksum mismatch for {archive.name}; nothing restored")
    destination = Path(destination).resolve()
    destination.mkdir(parents=True, exist_ok=True)
    # Stage inside the destination filesystem, including when it is a mount root.
    with tempfile.TemporaryDirectory(prefix=".vectorfs-restore-", dir=destination) as temp:
        stage = Path(temp)
        with tarfile.open(archive, "r:gz") as tar:
            members = tar.getmembers()
            paths = set()
            for member in members:
                path = PurePosixPath(member.name)
                if (path.is_absolute() or not path.parts or ".." in path.parts or "\\" in member.name
                        or any(":" in part for part in path.parts) or not (member.isfile() or member.isdir())
                        or path.as_posix() in paths):
                    raise ValueError(f"Unsafe or duplicate archive entry: {member.name}")
                paths.add(path.as_posix())
            # Manual regular-file extraction also supports Python 3.11 on Debian.
            for member in members:
                target = stage.joinpath(*PurePosixPath(member.name).parts)
                if member.isdir(): target.mkdir(parents=True, exist_ok=True)
                else:
                    target.parent.mkdir(parents=True, exist_ok=True)
                    with tar.extractfile(member) as source, target.open("wb") as output:
                        shutil.copyfileobj(source, output)
            manifest = stage / "FILE-MANIFEST.json"
            records = json.loads(manifest.read_text())
            regular = {m.name for m in members if m.isfile()} - {"FILE-MANIFEST.json"}
            if regular != {r["path"] for r in records} or len(records) != len(regular):
                raise ValueError("File manifest does not match archive members")
            for r in records:
                source = stage / r["path"]
                if source.stat().st_size != r["bytes"] or sha256(source) != r["sha256"]:
                    raise ValueError(f"File manifest mismatch: {r['path']}")
            manifest_target = stage / "manifests" / (label + ".json")
            manifest_target.parent.mkdir(parents=True, exist_ok=True)
            manifest.rename(manifest_target)
            files = sorted(p for p in stage.rglob("*") if p.is_file())
            # Preflight everything before publishing any restored file. Never follow
            # existing symlink parents, or overwrite changed cloud-authored work.
            for source in files:
                target = destination / source.relative_to(stage)
                for part in (target, *target.parents):
                    if part == destination.parent: break
                    if part.is_symlink(): raise ValueError(f"Symlink at restore destination: {part}")
                    if part != target and part.exists() and not part.is_dir():
                        raise ValueError(f"File blocks restore directory: {part}")
                if target.exists() and (not target.is_file() or sha256(target) != sha256(source)):
                    raise ValueError(f"Changed file already exists; restore into a fresh directory: {target}")
            for source in files:
                target = destination / source.relative_to(stage)
                target.parent.mkdir(parents=True, exist_ok=True)
                # Atomic no-replace publication. A file created after preflight
                # must never be overwritten, even by a concurrent restoration.
                if not target.exists(): os.link(source, target)
    return len(records)


def main():
    root = Path(__file__).resolve().parents[2]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--only", choices=("assets", "evidence", "workspaces", "cache"), action="append")
    parser.add_argument("--storage", type=Path, default=Path(os.environ.get("VFS_STORAGE_ROOT", root / ".cache/runtime")))
    parser.add_argument("--recovery", type=Path, default=root / ".cache/cloud-recovery")
    args = parser.parse_args()
    manifest = json.loads((root / "docs/cloud/artifacts.json").read_text())
    with tempfile.TemporaryDirectory(prefix="vectorfs-download-") as temp:
        for entry in manifest["artifacts"]:
            if args.only and entry["kind"] not in args.only: continue
            if not args.only and not entry.get("restore_default", True): continue
            subprocess.run(["gh", "release", "download", manifest["release"], "--repo", manifest["repository"],
                            "--pattern", entry["name"], "--dir", temp], check=True)
            archive = Path(temp) / entry["name"]
            if archive.stat().st_size != entry["bytes"]: raise ValueError("Archive length mismatch")
            destination = args.storage if entry["kind"] in ("assets", "cache") else args.recovery
            count = restore(archive, entry["sha256"], destination, entry["kind"])
            print(f"Verified and restored {count} files from {entry['name']} into {destination}")
    return 0


if __name__ == "__main__":
    try: sys.exit(main())
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print(f"cloud restore: {error}", file=sys.stderr); sys.exit(1)
