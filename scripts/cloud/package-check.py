#!/usr/bin/env python3
"""Gates 1 to 4 of docs/design/m8-package.md on real trees from `cargo xtask package`.

    package-check.py --linux DIR/VectorFS --macos DIR/VectorFS.app --windows DIR/VectorFS \
        --checkout REPO --storage STORAGE_ROOT --target TRIPLE [--work DIR] [--offline-flight]

Gate 1: each tree's PACKAGE-MANIFEST.json lists every other file in it with its size and
SHA-256, and the macOS tree's Info.plist parses (plistlib) with the frozen keys. Each tree's
data/seed/ holds exactly the files the checkout's seed manifests list
(crates/vfs-world/data/seed/*/manifest.json), each matching its size and SHA-256
(docs/design/m8-offline-seed.md, gate 3).

Gate 2: the Linux tree is copied outside the checkout and run with only HOME (a fresh folder)
and PATH, under `strace -f -ff -y -e trace=%file`, first with --smoke and then with
--capture-flight OUT. It passes when both exit 0; no path under the checkout or the storage
root is looked at; every file in data/ and assets/ is opened, but for the seed's (data/seed/),
which a flight needn't all read (m8-offline-seed.md, gate 3: counted, not gated), and the shared
models' (assets/airports/common/), which no flight from Jackson Hole draws
(m8-shared-models-in-the-release.md: both must be there, and those opened are counted); nothing inside the
tree is created or opened for writing; outside /dev and /proc every path created or opened for writing is under
OUT, HOME/.cache/vectorfs, HOME/.cache/mesa_shader_cache or the app log's folder,
HOME/.local/state/vectorfs (m8-offline-seed.md, ruling 3); and the log's locations line names
Portable, with data, the seed and assets inside the tree and the cache and config under HOME (the
config folder since the settings store, aa9de3f7). One reading, settled
before the first run: creating a folder that is an ancestor of one of those folders (HOME/.cache,
say) counts as creating that folder. Each such folder is listed.

Gate 3: --smoke in a network namespace with no network (unshare -n) exits 0.

Gate 4: THIRD-PARTY.txt's crate list equals the normal dependencies reachable from vfs-app in
`cargo metadata --filter-platform TRIPLE`, without proc-macro crates and workspace members,
derived here independently. `cargo tree -e normal,no-proc-macro` is compared too, and its
difference is reported, not gated.

With --offline-flight, the capture flight also runs with no network, measured, not gated.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile

WRITE_FLAGS = ("O_WRONLY", "O_RDWR", "O_CREAT", "O_TRUNC", "O_APPEND")
# Calls that change the file system at their path arguments.
WRITE_CALLS = {"mkdir", "mkdirat", "rename", "renameat", "renameat2", "link", "linkat", "symlink",
               "symlinkat", "unlink", "unlinkat", "rmdir", "truncate", "creat"}
OPEN_CALLS = {"open", "openat", "openat2"}
LINE = re.compile(r"^(?P<call>\w+)\((?P<args>.*)\)\s+=\s+(?P<ret>-?\d+|\?)(?P<rest>.*)$")
STRING = re.compile(r'"((?:[^"\\]|\\.)*)"')
DIRFD = re.compile(r"^(?:AT_FDCWD|-?\d+<(?P<dir>[^>]*)>)")

FROZEN_PLIST = {
    "CFBundleExecutable": "vectorfs",
    "CFBundlePackageType": "APPL",
    "CFBundleShortVersionString": "0.2.0",
    "LSMinimumSystemVersion": "11.0",
    "NSHighResolutionCapable": True,
}


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def files_under(root: Path) -> list[str]:
    return sorted(p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file())


def seed_manifest(checkout: Path) -> dict[str, dict]:
    """Every seed file the checkout's manifests list, by its path under the seed."""
    files = {}
    for manifest in sorted((checkout / "crates" / "vfs-world" / "data" / "seed").glob("*/manifest.json")):
        for record in json.loads(manifest.read_text())["files"]:
            files[record["path"]] = record
    return files


def gate_1(trees: dict[str, Path], seed: dict[str, dict]) -> list[str]:
    failures = []
    for name, tree in trees.items():
        data = next(p for p in (tree / "data", tree / "Contents" / "Resources" / "data") if p.is_dir())
        held = files_under(data / "seed") if (data / "seed").is_dir() else []
        if held != sorted(seed):
            failures.append(f"{name}: data/seed holds {len(held)} files, not the manifests' {len(seed)}"
                            f" (extra {sorted(set(held) - set(seed))[:5]}, missing {sorted(set(seed) - set(held))[:5]})")
        for path in set(held) & set(seed):
            file, record = data / "seed" / path, seed[path]
            if file.stat().st_size != record["bytes"] or sha256(file) != record["sha256"]:
                failures.append(f"{name}: seed file {path} doesn't match its manifest")
        print(f"gate 1: {name}: data/seed holds {len(held)} files; the seed manifests list {len(seed)}")
        manifest_path = next(tree.rglob("PACKAGE-MANIFEST.json"))
        manifest = json.loads(manifest_path.read_text())
        listed = {f["path"]: f for f in manifest["files"]}
        present = [p for p in files_under(tree) if tree / p != manifest_path]
        if sorted(listed) != present:
            failures.append(f"{name}: the manifest's files differ from the tree's")
        for path, record in listed.items():
            file = tree / path
            if not file.is_file() or file.stat().st_size != record["bytes"] or sha256(file) != record["sha256"]:
                failures.append(f"{name}: {path} doesn't match the manifest")
        print(f"gate 1: {name}: {len(listed)} files listed, every one matched")
    plist = plistlib.loads((trees["macos"] / "Contents" / "Info.plist").read_bytes())
    for key, value in FROZEN_PLIST.items():
        if plist.get(key) != value:
            failures.append(f"Info.plist: {key} is {plist.get(key)!r}, not {value!r}")
    print(f"gate 1: Info.plist parses; identifier {plist.get('CFBundleIdentifier')}")
    return failures


def unescape(text: str) -> str:
    return text.encode("latin-1", "backslashreplace").decode("unicode_escape")


def calls(trace_files: list[Path], cwd: Path):
    """Each traced call: its name, the paths it names (made absolute with -y's dirfd paths, or
    against the working folder `cwd`), its return value and whether it opened for writing."""
    for trace in trace_files:
        for line in trace.read_text(errors="replace").splitlines():
            match = LINE.match(line.strip())
            if not match:
                continue
            call, args, ret = match["call"], match["args"], match["ret"]
            paths = []
            for found in STRING.finditer(args):
                path = unescape(found[1])
                if not path:
                    continue  # an fd's own path (AT_EMPTY_PATH), which -y already names
                if not path.startswith("/"):
                    before = args[: found.start()].rstrip(", ").split(", ")[-1] if found.start() else ""
                    dirfd = DIRFD.match(before)
                    path = os.path.join(dirfd["dir"] if dirfd and dirfd["dir"] else str(cwd), path)
                paths.append(os.path.normpath(path))
            writing = call in WRITE_CALLS or (call in OPEN_CALLS and any(f in args for f in WRITE_FLAGS))
            yield call, paths, ret, writing


def under(path: str, root: Path) -> bool:
    root = str(root)
    return path == root or path.startswith(root + "/")


def run_traced(exe: Path, args: list[str], env: dict, work: Path, name: str, timeout: int):
    trace_dir = work / f"trace-{name}"
    trace_dir.mkdir()
    log = work / f"{name}.log"
    with log.open("w") as out:
        command = ["strace", "-f", "-ff", "-qq", "-y", "-s", "4096", "-e", "trace=%file",
                   "-o", str(trace_dir / "t"), str(exe), *args]
        code = subprocess.run(command, env=env, cwd=work, stdout=out, stderr=subprocess.STDOUT,
                              timeout=timeout).returncode
    return code, sorted(trace_dir.iterdir()), log


def allowed_roots(home: Path, out: Path) -> list[Path]:
    """Where gate 2 lets a packaged run create or write, outside /dev and /proc: the capture's OUT,
    the cache, lavapipe's shader cache, and the app log's folder (m8-app-log.md; the seed's ruling
    3, bus 27e97347, in m8-offline-seed.md)."""
    return [out, home / ".cache" / "vectorfs", home / ".cache" / "mesa_shader_cache",
            home / ".local" / "state" / "vectorfs"]


def writes(traces: list[Path], cwd: Path, tree: Path, checkout: Path, storage: Path,
           allowed: list[Path]) -> dict:
    """Gate 2's sort of the traced calls: the count; the files opened for reading ("opened"); the
    paths looked at under the checkout or storage root ("looked"); and each path created or opened
    for writing, outside /dev and /proc, as inside the tree ("inside"), under an allowed folder
    (left out), a folder made on the way to one ("ancestors"), or elsewhere ("elsewhere")."""
    found = {"count": 0, "opened": set(), "looked": set(), "inside": set(), "elsewhere": set(),
             "ancestors": set()}
    for call, paths, ret, writing in calls(traces, cwd):
        found["count"] += 1
        succeeded = ret not in ("?",) and int(ret) >= 0
        for path in paths:
            if under(path, checkout) or under(path, storage):
                found["looked"].add(f"{call} {path}")
            if call in OPEN_CALLS and succeeded and not writing:
                found["opened"].add(path)
            if writing and succeeded:
                if under(path, tree):
                    found["inside"].add(f"{call} {path}")
                elif not (path.startswith("/dev/") or path.startswith("/proc/")):
                    if any(under(path, root) for root in allowed):
                        continue
                    if call in ("mkdir", "mkdirat") and any(under(str(root), Path(path)) for root in allowed):
                        found["ancestors"].add(path)
                        continue
                    found["elsewhere"].add(f"{call} {path}")
    return found


def gate_2_and_3(linux: Path, checkout: Path, storage: Path, work: Path, offline_flight: bool) -> list[str]:
    failures = []
    tree = work / "pkg" / "VectorFS"
    shutil.copytree(linux, tree)
    home, out = work / "home", work / "out"
    home.mkdir()
    env = {"HOME": str(home), "PATH": "/usr/bin:/bin"}
    exe = tree / "vectorfs"
    smoke, smoke_traces, smoke_log = run_traced(exe, ["--smoke"], env, work, "smoke", 1800)
    flight, flight_traces, flight_log = run_traced(exe, ["--capture-flight", str(out)], env, work, "flight", 5400)
    print(f"gate 2: --smoke exited {smoke}, --capture-flight exited {flight}")
    for name, code in (("--smoke", smoke), ("--capture-flight", flight)):
        if code != 0:
            failures.append(f"{name} exited {code}")
    found = writes(smoke_traces + flight_traces, work, tree, checkout, storage, allowed_roots(home, out))
    opened, looked, inside, elsewhere, ancestors = (found["opened"], found["looked"], found["inside"],
                                                    found["elsewhere"], found["ancestors"])
    print(f"gate 2: {found['count']} traced calls")
    seed = tree / "data" / "seed"
    shared = tree / "assets" / "airports" / "common"
    needed = [tree / part / p for part in ("data", "assets") for p in files_under(tree / part)]
    needed = [p for p in needed if not under(str(p), seed) and not under(str(p), shared)]
    unopened = [str(p.relative_to(tree)) for p in needed if str(p) not in opened]
    print(f"gate 2: {len(needed) - len(unopened)} of {len(needed)} data and assets files opened, "
          "the seed's and the shared models' aside")
    for name in ("common_beacon_tower.glb", "common_windsock.glb"):
        if not (shared / "kit" / name).is_file(): failures.append(f"the shared model {name} isn't in the tree")
    for name, folder in (("seed files", seed), ("shared models", shared)):
        if folder.is_dir():
            held = [folder / p for p in files_under(folder)]
            print(f"gate 2 (counted): {sum(str(p) in opened for p in held)} of {len(held)} {name} opened")
    print(f"gate 2: ancestors created on the way to an allowed folder: {sorted(ancestors) or 'none'}")
    for label, found in (("looked at under the checkout or storage root", looked),
                         ("written inside the tree", inside), ("written elsewhere", elsewhere)):
        print(f"gate 2: {label}: {len(found)}")
        for item in sorted(found)[:40]:
            print(f"    {item}")
        if found:
            failures.append(f"{len(found)} paths {label}")
    if unopened:
        failures.append(f"never opened: {unopened}")
    lines = [l for l in flight_log.read_text(errors="replace").splitlines() if "locations (" in l]
    seed_part = f"seed {seed}" if seed.is_dir() else "no seed"
    want = (f'locations (Portable {{ root: "{tree}" }}): data {tree / "data"}, {seed_part}, '
            f'assets Some("{tree / "assets"}"), cache Some("{home / ".cache" / "vectorfs"}"), '
            f'config Some("{home / ".config" / "vectorfs"}")')
    print(f"gate 2: locations line: {lines[0].split('] ', 1)[-1] if lines else 'none'}")
    if not lines or not lines[0].endswith(want):
        failures.append(f"the locations line isn't {want}")

    offline = subprocess.run(["unshare", "-n", "--", str(exe), "--smoke"], env=env, cwd=work,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=1800).returncode
    print(f"gate 3: --smoke with no network exited {offline}")
    if offline != 0:
        failures.append(f"offline --smoke exited {offline}")

    if offline_flight:
        offline_out = work / "out-offline"
        log = work / "flight-offline.log"
        try:
            with log.open("w") as f:
                code = subprocess.run(["unshare", "-n", "--", str(exe), "--capture-flight", str(offline_out)],
                                      env=env, cwd=work, stdout=f, stderr=subprocess.STDOUT, timeout=1800).returncode
            result = f"exited {code}"
        except subprocess.TimeoutExpired:
            result = "still running after 30 minutes, stopped"
        tail = log.read_text(errors="replace").splitlines()[-6:]
        print(f"measured: the capture flight with no network {result}; its last lines:")
        for line in tail:
            print(f"    {line[:200]}")
    return failures


def gate_4(linux: Path, checkout: Path, target: str) -> list[str]:
    text = (linux / "licenses" / "THIRD-PARTY.txt").read_text()
    body = text.split("\n\n", 1)[1].split("\nCrates that ship no license file", 1)[0]
    listed = {tuple(line.split("  ", 1)[0].rsplit(" ", 1)) for line in body.strip().splitlines()}
    metadata = json.loads(subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
        cwd=checkout, capture_output=True, check=True).stdout)
    packages = {p["id"]: p for p in metadata["packages"]}
    members = set(metadata["workspace_members"])
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    proc_macro = lambda p: any("proc-macro" in t["kind"] for t in p["targets"])
    app = next(i for i in members if packages[i]["name"] == "vfs-app")
    seen, queue = {app}, [app]
    while queue:
        for dep in nodes[queue.pop()]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]) and dep["pkg"] not in seen \
                    and not proc_macro(packages[dep["pkg"]]):
                seen.add(dep["pkg"])
                queue.append(dep["pkg"])
    derived = {(packages[i]["name"], packages[i]["version"]) for i in seen - members}
    print(f"gate 4: THIRD-PARTY.txt lists {len(listed)} crates; cargo metadata gives {len(derived)}")
    failures = []
    if listed != derived:
        failures.append(f"THIRD-PARTY.txt differs: extra {sorted(listed - derived)}, missing {sorted(derived - listed)}")
    tree = subprocess.run(
        ["cargo", "tree", "--locked", "-p", "vfs-app", "-e", "normal,no-proc-macro", "--target", target,
         "--prefix", "none", "--format", "{p}"], cwd=checkout, capture_output=True, text=True, check=True).stdout
    built = set()
    for line in tree.splitlines():
        line = line.replace(" (*)", "").strip()
        if not line or "(" in line:
            continue  # workspace members carry their path
        name, version = line.rsplit(" ", 1)
        built.add((name, version.lstrip("v")))
    print(f"gate 4 (reported): cargo tree gives {len(built)}; in the list but not cargo tree: "
          f"{sorted(listed - built) or 'none'}; in cargo tree but not the list: {sorted(built - listed) or 'none'}")
    without = text.split("Crates that ship no license file, named by their license expression alone:\n", 1)[1]
    without = [l[2:] for l in without.split("\n\n", 1)[0].splitlines() if l.startswith("- ")]
    print(f"gate 4: crates that ship no license file: {without or 'none'}")
    fonts = text.split("with the notices each font's own name table carries:\n", 1)
    fonts = [l[2:] for l in fonts[1].split("\n\n", 1)[0].splitlines() if l.startswith("- ")] if len(fonts) > 1 else []
    print(f"gate 4 (reported): fonts the crates ship: {fonts or 'none'}")
    return failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--linux", type=Path, required=True)
    parser.add_argument("--macos", type=Path, required=True)
    parser.add_argument("--windows", type=Path, required=True)
    parser.add_argument("--checkout", type=Path, required=True)
    parser.add_argument("--storage", type=Path, required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("--work", type=Path)
    parser.add_argument("--offline-flight", action="store_true")
    args = parser.parse_args()
    checkout, storage = args.checkout.resolve(), args.storage.resolve()
    work = Path(tempfile.mkdtemp(prefix="vfs-package-", dir=args.work))
    if under(str(work), checkout):
        print("the work folder must be outside the checkout")
        return 2
    print(f"work folder: {work}")
    failures = gate_1({"linux": args.linux, "macos": args.macos, "windows": args.windows}, seed_manifest(checkout))
    failures += gate_2_and_3(args.linux.resolve(), checkout, storage, work, args.offline_flight)
    failures += gate_4(args.linux, checkout, args.target)
    for failure in failures:
        print(f"FAILED: {failure}")
    print("gates 1-4:", "FAILED" if failures else "passed")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
