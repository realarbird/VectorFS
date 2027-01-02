#!/usr/bin/env bash
S=/tmp/claude-0/s/624733534552/scratchpad; F=$S/flash; cd /home/user/VectorFS; export VFS_STORAGE_ROOT=/home/user/VectorFS/.cache/runtime; . scripts/env.sh claude2-hitch
export VFS_NO_MAP=1 VFS_ASSETS_OUT=$S/full/assets-out VFS_CACHE=$F/cap-cache VFS_CONFIG=$(mktemp -d)
for b in ${BUILDS:-1n 1m}; do d=$F/caps/5k-$b; rm -rf $d; mkdir -p $d; $F/vectorfs-$b --bench-suite $d --size ${SIZE:-5120x2880} --frames 1 --render-scale 0.5 > $d.log 2>&1 < /dev/null & p=$!
for i in $(seq 200); do sleep 2; [ -s $d/01-kjac-final.png ] && break; done; sleep 2; kill $p; wait $p 2>/dev/null; echo "$b: $(grep -c 'terrain drew' $d.log) frames cut; $(grep 'terrain drew' $d.log | tail -1 | cut -c40-120)"; done
