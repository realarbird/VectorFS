#!/usr/bin/env python3
"""Gates 3 (its runs), 4, 5 and 6 of docs/design/m8-offline-seed.md on a packaged Linux tree.

    seed-check.py --linux DIR/VectorFS [--work DIR] [--gates 4,5,6] [--exe-override BINARY]

The tree is copied outside the checkout, once with its seed and once without (data/seed removed).
Each run has only HOME (a fresh folder unless a gate shares one) and PATH.

Gate 4, with no network (unshare -n):
  (a) --capture-flight: exit 0, "bit for bit" replayed;
  (b) the same with --runway 01;
  (c) --capture-airport --airport KJAC: exit 0 (its fail-closed checks are the capture's own);
  (d) each log names the seed root; the data status names imagery and buildings missing, and not
      elevation or land cover (reported per run);
  (e) without the seed, (a) exits 1 with "terrain under the start never arrived".
  Gate 3's third check is read from (a) to (c): each log has elevation's and land cover's
  first-hit lines.
Gate 5, online with a warm cache: a warm-up run without the seed, then a run without it and a run
with it under strace, sharing the cache. The two runs' shots are compared byte for byte, and no
path under the seed may be opened. A second run without the seed is a control: if it differs
from the first, the comparison measures the capture's own variation, not the seed's.
Gate 5b, measured: the same with --capture-airport, byte-exact run to run since 5cd21409.
Gate 6, online with an empty cache, with the seed: exit 0, and the cache afterwards holds none of
the seed's files. The bytes the cache took are reported against m8-package.md's row 3.

Measured and reported, not judged here: the verdict on each gate is the as-run's, against the
note. `--exe-override` runs another build's binary in the copied trees, for the mutations.
"""
from __future__ import annotations

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

FIRST_HITS = ("elevation: read from the seed (", "land cover: read from the seed (")
SOURCES = ("elevation", "imagery", "land cover", "buildings")


def files_under(root: Path) -> list[str]:
    return sorted(p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file())


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


class Runner:
    def __init__(self, work: Path):
        self.work = work

    def run(self, name: str, exe: Path, args: list[str], home: Path, offline: bool,
            trace: bool = False, timeout: int = 2400) -> dict:
        home.mkdir(parents=True, exist_ok=True)
        log = self.work / f"{name}.log"
        command = [str(exe), *args]
        trace_dir = None
        if trace:
            trace_dir = self.work / f"trace-{name}"
            trace_dir.mkdir()
            command = ["strace", "-f", "-ff", "-qq", "-y", "-s", "4096", "-e", "trace=%file",
                       "-o", str(trace_dir / "t"), *command]
        if offline:
            command = ["unshare", "-n", "--", *command]
        env = {"HOME": str(home), "PATH": "/usr/bin:/bin"}
        started = time.monotonic()
        with log.open("w") as out:
            try:
                code = subprocess.run(command, env=env, cwd=self.work, stdout=out,
                                      stderr=subprocess.STDOUT, timeout=timeout).returncode
            except subprocess.TimeoutExpired:
                code = "timeout"
        seconds = time.monotonic() - started
        text = log.read_text(errors="replace")
        # The app's own log file, when it wrote one: its lines are the ones log:: writes.
        logs = sorted((home / ".cache" / "vectorfs").rglob("*.log")) if (home / ".cache").exists() else []
        logged = "\n".join(p.read_text(errors="replace") for p in logs)
        result = {"name": name, "code": code, "seconds": seconds, "log": log, "text": text + "\n" + logged,
                  "trace": trace_dir}
        print(f"{name}: exit {code} after {seconds:.0f} s")
        return result


def lines_with(text: str, needle: str) -> list[str]:
    return [line for line in text.splitlines() if needle in line]


def missing_sources(text: str) -> list[str]:
    named = set()
    for line in lines_with(text, "streamed data missing: ") + lines_with(text, "streamed data still missing: "):
        after = line.split("missing: ", 1)[1]
        for source in SOURCES:
            if after.startswith(source + ","):
                named.add(source)
    return sorted(named)


def report_run(result: dict, seed: Path | None) -> None:
    text = result["text"]
    for needle in ("terrain ready after", "bit for bit", "never arrived", "kit", "locations ("):
        for line in lines_with(text, needle)[:2]:
            print(f"    {line.strip()[:220]}")
    for hit in FIRST_HITS:
        found = lines_with(text, hit)
        print(f"    first hit {hit.split(':')[0]}: {'yes' if found else 'NO'}"
              + (f" ({found[0].split('(', 1)[1][:160]}" if found else ""))
    print(f"    data status named missing: {missing_sources(text) or 'nothing'}")
    for line in lines_with(text, "streamed data")[:8]:
        print(f"      {line.strip()[:200]}")
    for line in lines_with(text, "a seed file is damaged")[:3]:
        print(f"    damaged: {line.strip()[:200]}")
    if seed is not None:
        named = [l for l in lines_with(text, "locations (") if f"seed {seed}" in l]
        print(f"    the locations line names the seed root: {'yes' if named else 'NO'}")


def shots(folder: Path) -> dict[str, str]:
    return {p: sha256(folder / p) for p in files_under(folder) if p.endswith(".png")} if folder.exists() else {}


def opened_under(trace_dir: Path, root: Path) -> list[str]:
    hits = set()
    needle = str(root) + "/"
    for trace in trace_dir.iterdir():
        for line in trace.read_text(errors="replace").splitlines():
            if needle in line and line.split("(", 1)[0].strip() in ("open", "openat", "openat2", "stat", "statx",
                                                                     "newfstatat", "access", "faccessat2"):
                hits.add(line.strip()[:200])
    return sorted(hits)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--linux", type=Path, required=True)
    parser.add_argument("--work", type=Path)
    parser.add_argument("--gates", default="4,5,6")
    parser.add_argument("--exe-override", type=Path)
    parser.add_argument("--only", help="run only these named runs, comma separated (4a,4b,4c,4e,5,5b,6)")
    args = parser.parse_args()
    gates = set(args.gates.split(","))
    only = set(args.only.split(",")) if args.only else None
    want = lambda name: only is None or name in only
    work = Path(tempfile.mkdtemp(prefix="vfs-seed-", dir=args.work))
    print(f"work folder: {work}")
    seeded = work / "seeded" / "VectorFS"
    bare = work / "bare" / "VectorFS"
    shutil.copytree(args.linux, seeded)
    shutil.copytree(args.linux, bare)
    shutil.rmtree(bare / "data" / "seed")
    if args.exe_override:
        for tree in (seeded, bare):
            shutil.copy2(args.exe_override, tree / "vectorfs")
    seed = seeded / "data" / "seed"
    seed_files = set(files_under(seed))
    print(f"the seed: {len(seed_files)} files, {sum((seed / p).stat().st_size for p in seed_files) / 2**20:.1f} MiB")
    runner = Runner(work)
    exe, bare_exe = seeded / "vectorfs", bare / "vectorfs"

    if "4" in gates:
        for name, extra in (("4a", []), ("4b", ["--runway", "01"])):
            if want(name):
                r = runner.run(f"gate-{name}", exe, ["--capture-flight", str(work / f"out-{name}"), *extra],
                               work / f"home-{name}", offline=True)
                report_run(r, seed)
        if want("4c"):
            r = runner.run("gate-4c", exe, ["--capture-airport", str(work / "out-4c"), "--airport", "KJAC"],
                           work / "home-4c", offline=True)
            report_run(r, seed)
        if want("4e"):
            r = runner.run("gate-4e", bare_exe, ["--capture-flight", str(work / "out-4e")], work / "home-4e",
                           offline=True)
            report_run(r, None)

    if "5" in gates and want("5"):
        home = work / "home-5"
        warm = runner.run("gate-5-warm-up", bare_exe, ["--capture-flight", str(work / "out-5-warm")], home, offline=False)
        report_run(warm, None)
        without = runner.run("gate-5-without", bare_exe, ["--capture-flight", str(work / "out-5-without")], home,
                             offline=False)
        report_run(without, None)
        control = runner.run("gate-5-control", bare_exe, ["--capture-flight", str(work / "out-5-control")], home,
                             offline=False)
        report_run(control, None)
        with_seed = runner.run("gate-5-with", exe, ["--capture-flight", str(work / "out-5-with")], home,
                               offline=False, trace=True)
        report_run(with_seed, seed)
        a, b, c = shots(work / "out-5-without"), shots(work / "out-5-with"), shots(work / "out-5-control")
        print(f"gate 5: {len(a)} shots without the seed, {len(b)} with it")
        print(f"gate 5: shots that differ, without vs with the seed: {sorted(k for k in a if a.get(k) != b.get(k)) or 'none'}")
        print(f"gate 5 (control): shots that differ between two runs without it: "
              f"{sorted(k for k in a if a.get(k) != c.get(k)) or 'none'}")
        touched = opened_under(with_seed["trace"], seed)
        print(f"gate 5: calls naming a path under the seed: {len(touched)}")
        for line in touched[:10]:
            print(f"    {line}")

    if "5b" in gates and want("5b"):
        # Measured, not the gate: gate 5 with --capture-airport, byte-exact run to run since
        # 5cd21409, where --capture-flight's release time varies online.
        home = work / "home-5b"
        airport = ["--airport", "KJAC"]
        runs = {}
        for name, tree_exe, trace in (("warm-up", bare_exe, False), ("without", bare_exe, False),
                                      ("control", bare_exe, False), ("with", exe, True)):
            runs[name] = runner.run(f"gate-5b-{name}", tree_exe,
                                    ["--capture-airport", str(work / f"out-5b-{name}"), *airport], home,
                                    offline=False, trace=trace)
            report_run(runs[name], seed if tree_exe == exe else None)
        a, b, c = (shots(work / f"out-5b-{n}") for n in ("without", "with", "control"))
        print(f"gate 5b: {len(a)} shots without the seed, {len(b)} with it")
        print(f"gate 5b: shots that differ, without vs with the seed: {sorted(k for k in a if a.get(k) != b.get(k)) or 'none'}")
        print(f"gate 5b (control): shots that differ between two runs without it: "
              f"{sorted(k for k in a if a.get(k) != c.get(k)) or 'none'}")
        touched = opened_under(runs["with"]["trace"], seed)
        print(f"gate 5b: calls naming a path under the seed: {len(touched)}")
        for line in touched[:10]:
            print(f"    {line}")

    if "6" in gates and want("6"):
        home = work / "home-6"
        r = runner.run("gate-6", exe, ["--capture-flight", str(work / "out-6")], home, offline=False)
        report_run(r, seed)
        cache = home / ".cache" / "vectorfs"
        cached = set(files_under(cache)) if cache.exists() else set()
        both = sorted(cached & seed_files)
        print(f"gate 6: the cache holds {len(cached)} files; of them in the seed: {len(both)} {both[:10]}")
        for folder in ("terrarium", "worldcover", "openfreemap"):
            path = cache / folder
            if path.exists():
                files = [p for p in path.rglob("*") if p.is_file()]
                print(f"gate 6: cache/{folder}: {len(files)} files, {sum(p.stat().st_size for p in files) / 1e6:.1f} MB")
    print(f"work folder kept: {work}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
