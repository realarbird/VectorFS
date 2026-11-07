#!/usr/bin/env python3
"""Reproduce the one-time, byte-preserving repair of the pinned evidence archive.

Usage: python3 repair-evidence-r2.py ORIGINAL.tar.gz NEW-OUTPUT-DIRECTORY
The original and restore.py are never modified. The output directory must be new.
"""
import hashlib
import json
from pathlib import Path, PurePosixPath
import subprocess
import sys

ORIGINAL_BYTES = 354686075
ORIGINAL_SHA = "a510c3609ba2a8d0695c1d11828d0b235e480fa00fc16a395dbf09737ba92cf7"
RENAMES = (
    "evidence/volume/openfreemap-verify-before-resident-deadline.log",
    "evidence/volume/review-m3-post-detached-displays-1960x960.png",
    "evidence/volume/stage-a-review-fixes-legacy-bits.sorted.txt",
)


def sha256(path):
    h = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def repair(original, output):
    import tarfile
    original = Path(original).resolve()
    output = Path(output).resolve()
    require(original.stat().st_size == ORIGINAL_BYTES and sha256(original) == ORIGINAL_SHA, "original archive pin mismatch")
    output.mkdir()  # Fail if a prior run or another writer owns this destination.
    stage = output / "stage"
    stage.mkdir()
    with tarfile.open(original) as archive:
        names = set()
        regular = set()
        for member in archive.getmembers():
            path = PurePosixPath(member.name)
            require(not path.is_absolute() and path.parts and ".." not in path.parts, "unsafe member path")
            require("\\" not in member.name and all(":" not in part for part in path.parts), "unsafe member name")
            require(member.name not in names and (member.isfile() or member.isdir()), "duplicate or nonregular member")
            names.add(member.name)
            if member.isfile():
                regular.add(member.name)
        manifest_bytes = archive.extractfile("FILE-MANIFEST.json").read()
        records = json.loads(manifest_bytes)
    expected = {record["path"] for record in records}
    require(len(expected) == len(records) == 9562, "unexpected manifest records")
    require(regular - {"FILE-MANIFEST.json"} - expected == {p + "/" + Path(p).name for p in RENAMES}, "unexpected extra members")
    require(expected - regular == set(RENAMES), "unexpected missing members")
    subprocess.run(["tar", "--extract", "--gzip", "--file", str(original), "--directory", str(stage),
                    "--no-same-owner", "--no-same-permissions"], check=True)
    for i, name in enumerate(RENAMES):
        destination = stage / name
        source = destination / Path(name).name
        temporary = output / f"move-{i}"
        source.rename(temporary)
        destination.rmdir()  # It must contain exactly the one misplaced file.
        temporary.rename(destination)
    require((stage / "FILE-MANIFEST.json").read_bytes() == manifest_bytes, "manifest bytes changed")
    require({p.relative_to(stage).as_posix() for p in stage.rglob("*") if p.is_file()} == expected | {"FILE-MANIFEST.json"}, "repaired member set mismatch")
    for record in records:
        p = stage / record["path"]
        require(p.is_file() and not p.is_symlink(), "nonregular manifest file")
        require(p.stat().st_size == record["bytes"] and sha256(p) == record["sha256"], record["path"])
    print(f"Verified all {len(records)} original manifest records after exactly three path moves", flush=True)
    corrected = output / "vectorfs-review-evidence-r2.tar.gz"
    # Exact root layout (no './' prefixes). Normalise archive metadata, not file bytes.
    with corrected.open("xb") as target:
        tar = subprocess.Popen(["tar", "--sort=name", "--format=pax", "--mtime=@0", "--owner=0", "--group=0",
                                "--numeric-owner", "--pax-option=exthdr.name=%d/PaxHeaders/%f,delete=atime,delete=ctime", "--directory", str(stage),
                                "--create", "--file", "-", "FILE-MANIFEST.json", "evidence"], stdout=subprocess.PIPE)
        gzip = subprocess.Popen(["gzip", "-n", "-6"], stdin=tar.stdout, stdout=target)
        tar.stdout.close()
        gzip_code = gzip.wait()
        tar_code = tar.wait()
        require(tar_code == gzip_code == 0, f"tar/gzip failed: {tar_code}/{gzip_code}")
    result = dict(name=corrected.name, bytes=corrected.stat().st_size, sha256=sha256(corrected),
                  files=len(records), uncompressed_bytes=sum(r["bytes"] for r in records),
                  manifest_sha256=hashlib.sha256(manifest_bytes).hexdigest(),
                  original_name=original.name, original_bytes=ORIGINAL_BYTES, original_sha256=ORIGINAL_SHA,
                  corrected_paths=list(RENAMES), all_original_manifest_records_unchanged=True)
    (output / "repair.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2), flush=True)


if __name__ == "__main__":
    repair(*sys.argv[1:])
