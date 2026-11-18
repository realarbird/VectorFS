#!/usr/bin/env python3
"""Disposable reproduction of the VM's cross-revision target reuse, using no dependencies."""
import os
from pathlib import Path
import subprocess
import tempfile

with tempfile.TemporaryDirectory(prefix="vectorfs-vm-cargo-cache-") as scratch:
    root = Path(scratch)
    for name in ("a", "b"):
        source = root / name
        (source / "src").mkdir(parents=True)
        (source / "Cargo.toml").write_text(
            '[package]\nname="vectorfs-vm-cache-probe"\nversion="0.1.0"\nedition="2024"\n[workspace]\n'
        )
        (source / "src/main.rs").write_text('fn main() { println!("revision-' + name + '"); }\n')
        for path in (source / "Cargo.toml", source / "src/main.rs"):
            os.utime(path, (1577836800, 1577836800))
    results = []
    for source, target in (("a", "shared"), ("b", "shared"), ("b", "target-b")):
        output = subprocess.check_output(
            ["cargo", "+1.99.1", "run", "--offline", "--quiet", "--manifest-path",
             str(root / source / "Cargo.toml"), "--target-dir", str(root / target)], text=True
        ).strip()
        print(f"source={source}, target={target}: {output}")
        results.append(output)
    assert results == ["revision-a", "revision-a", "revision-b"], results
