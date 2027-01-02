#!/usr/bin/env bash
# plant-bounds.sh [N...]: each bug in release, where the tests alone have to catch it, and in debug, where the check does too
F=/tmp/claude-0/s/624733534552/scratchpad/flash; cd /home/user/VectorFS/.cache/runtime/wt-flash; . /home/user/VectorFS/scripts/env.sh claude2-flash; unset VFS_ASSETS_OUT
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/home/user/VectorFS/.cache/runtime/target/claude2-flash; L=crates/vfs-terrain/src/lib.rs; cp $L $F/keepb.rs
for n in ${@:-$(seq 7)}; do
  python3 $F/plant-bounds.py $n || continue
  for p in --release --profile=dev; do nice cargo test $p --locked -p vfs-terrain --lib -- kept_bounds a_node_said compared_with only_current choosing_asks > $F/plant.out 2>&1; echo -n "[$p] $(grep -c "FAILED$" $F/plant.out) failed; $(grep -A1 "panicked at" $F/plant.out | grep -v "panicked at\|^--" | cut -c1-90 | tr '\n' ';') "; grep -q "^error\[" $F/plant.out && echo -n "DOESN'T BUILD "; done; echo
  cp $F/keepb.rs $L
done; echo "planting done"
