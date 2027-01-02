#!/usr/bin/env bash
F=/tmp/claude-0/s/624733534552/scratchpad/flash; cd /home/user/VectorFS/.cache/runtime/wt-flash; . /home/user/VectorFS/scripts/env.sh claude2-flash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/home/user/VectorFS/.cache/runtime/target/claude2-flash
keep() { for f in vfs-terrain/src/imagery vfs-terrain/src/bc7 vfs-terrain/src/room vfs-render/src/gpu; do cp crates/$f.rs $F/keep.$(basename $f).rs; done; }
back() { for f in vfs-terrain/src/imagery vfs-terrain/src/bc7 vfs-terrain/src/room vfs-render/src/gpu; do cp $F/keep.$(basename $f).rs crates/$f.rs; done; }
keep
for n in ${@:-$(seq 18)}; do
  python3 $F/plant-bc7.py $n || continue
  if nice cargo test --release --locked -p vfs-terrain --lib --no-run > $F/plant.build 2>&1; then
    b=$(ls -t $CARGO_TARGET_DIR/release/deps/vfs_terrain-* | grep -v "\.d$\|\.r" | head -1)
    (cd crates/vfs-terrain; nice timeout 200 $b imagery:: bc7:: room:: 2>&1) > $F/plant.out; echo "$(grep -c "FAILED$" $F/plant.out) failed: $(grep "FAILED$" $F/plant.out | sed 's/^test //; s/ \.\.\. FAILED//' | tr '\n' ' ')"
  else echo "doesn't build"; grep -E "^error" -A6 $F/plant.build | head -8; fi
  back
done; echo "planting done"
