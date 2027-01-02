#!/usr/bin/env bash
# gates7.sh PART: what's left for the landing. 5k the pictures' second commit, 8k everything; 5l and 8l the same with GN1's ten looks.
F=/tmp/claude-0/s/624733534552/scratchpad/flash; part=$1; . $F/gates.sh lib; . <(sed -n '/^big() {/,/^case /p' $F/gates2.sh | sed '$d')
JFK="KJFK,31L,40.6928,-73.9903"
case $part in
 og10) small og10-jac-9d 9d $J $H/cache-kjac VFS_HITCH_STAND=45; small og10-jfk-9d 9d $JFK $F/cache-kjfk VFS_HITCH_STAND=45;;
 looks) for z in 3456 3840; do for b in 5l 8l; do one $z $b gn1 VFS_HITCH_LOOKS=1; done; done;;
 same) for r in "gp10 5k 1" "kb4 5k" "kb4 8k"; do set -- $r; n=$1-$2; ( cd /home/user/VectorFS; export VFS_STORAGE_ROOT=/home/user/VectorFS/.cache/runtime; . scripts/env.sh claude2-hitch
   export VFS_NO_MAP=1 VFS_ASSETS_OUT=$S/full/assets-out VFS_CACHE=$F/cap-cache VFS_CONFIG=$(mktemp -d) VFS_EXPOSURE=10; [ -n "$3" ] && export VFS_PLAIN=1; flight caps-$n; rm -rf $F/caps/$n-*
   for w in terrain airport; do timeout 1500 $F/vectorfs-$2 --capture-$w $F/caps/$n-$w > $F/caps/$n-$w.log 2>&1 < /dev/null; echo "$(date -u +%H:%M:%S) $n $w exit $?" >> $F/done.txt; done ); done;;
esac
echo "gates7 $part through" >> $F/done.txt
