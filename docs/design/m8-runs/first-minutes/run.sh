#!/usr/bin/env bash
# run.sh NAME TO CACHE FROM: one flight of the timing build. TO is "ICAO,runway,lat,lon" of the city, FROM the first airport.
set -uo pipefail
S=/tmp/claude-0/s/624733534552/scratchpad; H=$S/hitch
name=$1 to=$2 cache=$3 from=$4
export VFS_STORAGE_ROOT=/home/user/VectorFS/.cache/runtime
cd /home/user/VectorFS; . scripts/env.sh claude2-hitch
export VFS_CACHE=$cache VFS_ASSETS_OUT=$S/full/assets-out VFS_CONFIG=$(mktemp -d) VFS_HITCH_OUT=$H/$name.tsv VFS_HITCH_TO=$to
mkdir -p "$cache"
cat $S/full/assets-out/airports/*/kit/*.glb $S/full/assets-out/*.glb $S/full/assets-out/*/*.glb > /dev/null 2>&1; cat $H/vectorfs > /dev/null
timeout 1200 xvfb-run -a -s "-screen 0 1600x900x24" $H/vectorfs --ui --airport "$from" --mute > $H/$name.log 2>&1 < /dev/null
code=$?
rm -rf "$VFS_CONFIG"; gzip -f $H/$name.tsv
echo "$(date -u +%H:%M:%S) $name exit $code, cache $(du -sm $cache | cut -f1) MB" >> $H/done.txt
