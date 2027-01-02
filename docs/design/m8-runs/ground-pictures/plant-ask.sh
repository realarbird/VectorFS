#!/usr/bin/env bash
# plant-ask.sh: the device isn't asked whether it can read compressed pictures: always no, then always yes
F=/tmp/claude-0/s/624733534552/scratchpad/flash; cd /home/user/VectorFS/.cache/runtime/wt-flash; . /home/user/VectorFS/scripts/env.sh claude2-flash; unset VFS_ASSETS_OUT
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/home/user/VectorFS/.cache/runtime/target/claude2-flash
p=crates/vfs-terrain/src/imagery.rs; cp $p $F/keep-ask.rs; a='Self::fetching(gpu, gpu.device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC))'
for v in asked false true; do
  cp $F/keep-ask.rs $p; [ $v = asked ] || python3 - "$p" "$a" $v <<'P'
import sys
p,a,v=sys.argv[1:]; t=open(p).read(); assert t.count(a)==1; open(p,"w").write(t.replace(a,f"Self::fetching(gpu, {v})"))
P
  echo "== $v"; nice cargo test --release --locked -p vfs-terrain --lib -- imagery bc7 room 2>&1 | grep -E "^error|FAILED|test result|panicked|left|right" -A2 | head -14
done; cp $F/keep-ask.rs $p; echo "ask through"
