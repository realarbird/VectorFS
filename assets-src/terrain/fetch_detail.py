#!/usr/bin/env python3
"""Fetches the CC0 material sets detail.toml lists from ambientCG into a sources directory.

Each set's 1K JPG zip is downloaded once, refused unless its size and SHA-256 match the pins,
and only its Color and NormalGL images are extracted, to <sources>/<asset>/. The zips also hold
Blender and USD files, which are never extracted. Run with Python 3.11 or later:

    python3 -I assets-src/terrain/fetch_detail.py "$VFS_ASSETS_OUT/sources/ambientcg"

then bake them with vfs-bake's `detail` command (see README.md).
"""

import hashlib
import pathlib
import sys
import tomllib
import urllib.request
import zipfile

CONFIG = pathlib.Path(__file__).with_name("detail.toml")
URL = "https://ambientcg.com/get?file={asset}_1K-JPG.zip"
IMAGES = ("Color", "NormalGL")


def fetch(layer, sources):
    asset = layer["asset"]
    archive = sources / f"{asset}.zip"
    if archive.exists():
        data = archive.read_bytes()
    else:
        request = urllib.request.Request(URL.format(asset=asset), headers={"User-Agent": "VectorFS asset fetch"})
        with urllib.request.urlopen(request, timeout=120) as response:
            data = response.read(layer["bytes"] + 1)
    digest = hashlib.sha256(data).hexdigest()
    if len(data) != layer["bytes"] or digest != layer["sha256"]:
        archive.unlink(missing_ok=True)
        sys.exit(f"{asset}: {len(data)} bytes, sha256 {digest}; expected {layer['bytes']}, {layer['sha256']}")
    # Only a zip that matches its pin is kept under its own name.
    if not archive.exists():
        partial = archive.with_suffix(".partial")
        partial.write_bytes(data)
        partial.rename(archive)
    out = sources / asset
    out.mkdir(exist_ok=True)
    with zipfile.ZipFile(archive) as z:
        for image in IMAGES:
            name = f"{asset}_1K-JPG_{image}.jpg"
            (out / name).write_bytes(z.read(name))
    print(f"{asset}: {layer['name']}")


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    sources = pathlib.Path(sys.argv[1])
    sources.mkdir(parents=True, exist_ok=True)
    for layer in tomllib.loads(CONFIG.read_text())["layer"]:
        fetch(layer, sources)


if __name__ == "__main__":
    main()
