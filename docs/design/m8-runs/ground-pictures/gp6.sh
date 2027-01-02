#!/usr/bin/env bash
# gp6.sh: GP6 with Esri's own pictures at 1440 x 900, before (VFS_PLAIN=1: as they come) and after (compressed)
S=/tmp/claude-0/s/624733534552/scratchpad; F=$S/flash; H=$S/hitch; export VFS_STORAGE_ROOT=/home/user/VectorFS/.cache/runtime; cd /home/user/VectorFS; . scripts/env.sh claude2-hitch
export VFS_NO_MAP=1 VFS_ASSETS_OUT=$S/full/assets-out VFS_CACHE=$F/cap-cache VFS_CONFIG=$(mktemp -d) VFS_EXPOSURE=10 VFS_SETTLE=600
cap() { local n=$1; shift; rm -rf $F/caps/$n; nice -n 5 timeout 1500 $F/vectorfs-5e "$@" > $F/caps/$n.log 2>&1 < /dev/null; echo "$(date -u +%H:%M:%S) $n exit $?" >> $F/gp6.out; }
for p in before after; do
  if [ $p = before ]; then export VFS_PLAIN=1; else unset VFS_PLAIN; fi
  cap gp6-$p-final --capture-airport $F/caps/gp6-$p-final --airport KJAC --view final:43.6520,-110.7262,187,190,-6
  cap gp6-$p-kbfi --capture-airport $F/caps/gp6-$p-kbfi --airport KBFI --view city:47.5935,-122.3360,345,450,-22 --view water:47.6050,-122.4000,60,500,-20 --view snow:46.9300,-121.7600,180,900,-12
  cap gp6-$p-terrain --capture-terrain $F/caps/gp6-$p-terrain
  cap gp6-$p-kjac --capture-airport $F/caps/gp6-$p-kjac
done
rm -rf $VFS_CONFIG; echo "gp6 through" >> $F/gp6.out
