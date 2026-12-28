#!/usr/bin/env python3
"""Pack built files into an archive that restore.py restores.

    pack-assets.py --storage DIR --out ARCHIVE.tar.gz assets-out/PATH [assets-out/PATH ...]

The paths are the files' own, from the storage folder. The same files give the same archive to
the byte, whatever their order here, their times or their owner. It prints the archive's entry for
docs/cloud/artifacts.json.
"""
from __future__ import annotations
import argparse
import gzip
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import sys
import tarfile


def pack(storage, names, out):
    """Writes the archive `out` of the files `names` under `storage`, and returns its entry."""
    names = sorted(names)
    if not names or len(set(names)) != len(names): raise ValueError("Name each file once, and one at least")
    files = {}
    for name in names:
        path = PurePosixPath(name)
        if path.is_absolute() or ".." in path.parts or path.as_posix() != name or path.parts[0] != "assets-out":
            raise ValueError(f"Not a path under assets-out: {name}")
        source = Path(storage) / name
        if source.is_symlink() or not source.is_file(): raise ValueError(f"No such file: {source}")
        files[name] = source.read_bytes()
    records = [{"path": name, "bytes": len(body), "sha256": hashlib.sha256(body).hexdigest()}
               for name, body in files.items()]
    files["FILE-MANIFEST.json"] = (json.dumps(records, indent=1) + "\n").encode()
    plain = io.BytesIO()
    with tarfile.open(fileobj=plain, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for name, body in files.items():
            member = tarfile.TarInfo(name)
            member.size, member.mode = len(body), 0o644
            tar.addfile(member, io.BytesIO(body))
    out = Path(out)
    with out.open("xb") as target, gzip.GzipFile("", "wb", 9, target, mtime=0) as packed:
        packed.write(plain.getvalue())
    archive = out.read_bytes()
    return {"name": out.name, "bytes": len(archive), "sha256": hashlib.sha256(archive).hexdigest(),
            "files": len(records), "uncompressed_bytes": sum(r["bytes"] for r in records),
            "kind": "assets", "manifest": "shared-models", "restore_default": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--storage", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("files", nargs="+")
    args = parser.parse_args()
    print(json.dumps(pack(args.storage, args.files, args.out), indent=2))
    return 0


if __name__ == "__main__":
    try: sys.exit(main())
    except (ValueError, OSError) as error:
        print(f"pack assets: {error}", file=sys.stderr); sys.exit(1)
