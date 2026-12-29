#!/usr/bin/env bash
# fly.sh NAME BUILD TO CACHE [VAR=VALUE...]: one flight of counting build BUILD (0 as it was, 1 rules 1 to 3, 2 rule 4 too).
set -uo pipefail
S=/tmp/claude-0/s/624733534552/scratchpad; F=$S/flash
name=$1 build=$2 to=$3 cache=$4; shift 4
export VFS_STORAGE_ROOT=/home/user/VectorFS/.cache/runtime
cd /home/user/VectorFS; . scripts/env.sh claude2-hitch
export "$@" VFS_CACHE=$cache VFS_ASSETS_OUT=$S/full/assets-out VFS_CONFIG=$(mktemp -d) VFS_HITCH_OUT=$F/$name.tsv VFS_HITCH_TO=$to
mkdir -p "$cache"
cat $S/full/assets-out/airports/*/kit/*.glb $S/full/assets-out/*.glb $S/full/assets-out/*/*.glb > /dev/null 2>&1; cat $F/vectorfs-$build > /dev/null
timeout 1500 xvfb-run -a -s "-screen 0 ${SCREEN}x24" $F/vectorfs-$build --ui --airport N07 --mute --render-scale 0.5 > $F/$name.log 2>&1 < /dev/null
code=$?
rm -rf "$VFS_CONFIG"; gzip -f $F/$name.tsv
echo "$(date -u +%H:%M:%S) $name exit $code, cache $(du -sm $cache | cut -f1) MB" >> $F/done.txt
