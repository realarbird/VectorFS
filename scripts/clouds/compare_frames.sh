#!/usr/bin/env bash
# Whether two commits draw the same pictures, byte for byte (docs/design/m8-cloud-drawing.md, gate 1).
#
#   scripts/clouds/compare_frames.sh BEFORE AFTER DIR [--suite]
#
# Checks both out under DIR, has every frame their renderer's cloud, rain, reflection, city glow and
# temporal tests read back written out as it is, and compares the SHA-256 of each. --suite adds the
# bench suite's twelve shots, which stream ground: give both the same VFS_CACHE. The table goes to
# DIR/frames.tsv. Both run here, one after the other, on one adapter: the hashes are only good for
# comparing with each other.
#
# It leaves the two checkouts, DIR/before and DIR/after, registered as worktrees of this repository, so a
# second run needn't build all again. To remove them:
#   git worktree remove --force DIR/before; git worktree remove --force DIR/after
set -euo pipefail
repo=$(git rev-parse --show-toplevel)
before=$(git rev-parse "$1^{commit}")
after=$(git rev-parse "$2^{commit}")
mkdir -p "$3"
out=$(cd "$3" && pwd)
tests=(--test clouds --test precipitation --test reflections --test city_glow --test temporal)

for side in before after; do
    tree=$out/$side
    [ -e "$tree" ] || git -C "$repo" worktree add --quiet --detach "$tree" "${!side}"
    git -C "$tree" checkout --quiet --force "${!side}"
    rm -rf "$out/$side-frames" && mkdir "$out/$side-frames"
    # The one line each gets alike: frames go out as they're read back, named by test and number.
    python3 - "$tree/crates/vfs-render/src/capture.rs" <<'PY'
import sys
path = sys.argv[1]
text = open(path).read()
old = "        self.readback.unmap();\n        Ok(pixels)\n"
new = """        self.readback.unmap();
        if let Some(dir) = std::env::var_os("VFS_FRAMES") {
            use std::cell::Cell;
            thread_local!(static COUNT: Cell<usize> = const { Cell::new(0) });
            let n = COUNT.replace(COUNT.get() + 1);
            let name = std::thread::current().name().unwrap_or("main").replace("::", ".");
            let pixels: &Vec<u8> = &pixels;
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}-{n:03}")), pixels)?;
        }
        Ok(pixels)
"""
assert text.count(old) == 1, "capture.rs reads frames back otherwise than this knows"
open(path, "w").write(text.replace(old, new))
PY
    # Both checkouts build into one target folder, where a file older than what was last built there passes for
    # built, whichever checkout it was built from. So everything here is newer.
    find "$tree/crates" "$tree/tools" "$tree/xtask" -type f -exec touch {} +
    (cd "$tree" && VFS_FRAMES="$out/$side-frames" cargo test --quiet -p vfs-render "${tests[@]}")
    if [ "${4:-}" = --suite ]; then
        (cd "$tree" && cargo run --release --quiet -p vfs-app -- --bench-suite "$out/$side-suite" --frames 1)
        for shot in "$out/$side-suite"/*.png; do cp "$shot" "$out/$side-frames/"; done
    fi
    (cd "$out/$side-frames" && sha256sum -- * | awk '{print $2 "\t" $1}') > "$out/$side.tsv"
done

{
    printf 'picture\tbefore %s\tafter %s\n' "$before" "$after"
    join -t "$(printf '\t')" -a 1 -a 2 -e missing -o 0,1.2,2.2 "$out/before.tsv" "$out/after.tsv"
} > "$out/frames.tsv"
echo "To remove the checkouts: git worktree remove --force $out/before; git worktree remove --force $out/after"
awk -F '\t' 'NR > 1 && $2 != $3 { print $1 " differs"; differ++ }
    END { print NR - 1 " pictures, " differ + 0 " differ"; exit differ > 0 }' "$out/frames.tsv"
