#!/usr/bin/env bash
# gates5.sh PART: the second commit (5k) and limit 2 (6k). One flight at a time: the stand-in writes all under the last one's name.
JFK="KJFK,31L,40.6928,-73.9903"; F=/tmp/claude-0/s/624733534552/scratchpad/flash; part=$1; . $F/gates.sh lib; . <(sed -n '/^big() {/,/^case /p' $F/gates2.sh | sed '$d')
case $part in
 time) i=0; for o in "4k 5k 6k" "6k 5k 4k" "5k 6k 4k" "4k 6k 5k"; do i=$((i+1)); for b in $o; do small gp7c-small-$i-$b $b $J $H/cache-kjac VFS_HITCH_END=100; done; for b in $o; do big gp7c-big-$i-$b $b 1440x900 2.4 3600x2300 VFS_HITCH_END=100; done; done;;
 cold) for i in 1 2 3; do for b in 4k 5k; do rm -rf $F/cold; small gp8-cold-$i-$b $b $J $F/cold VFS_HITCH_END=2; done; done; rm -rf $F/cold;;
 count) for b in 5k 6k; do for z in 1440 2880 3456 3840 5120; do one $z $b gp1 VFS_HITCH_STAND=120; done; small gp1-jfk-$b $b $JFK $F/cache-kjfk VFS_HITCH_STAND=120; done;;
 spin) for z in 3456 5120; do for b in 4k 5k 6k; do one $z $b spin VFS_HITCH_SPIN=1; done; done;;
 same) for r in 5k 6k; do ( cd /home/user/VectorFS; export VFS_STORAGE_ROOT=/home/user/VectorFS/.cache/runtime; . scripts/env.sh claude2-hitch
   export VFS_NO_MAP=1 VFS_ASSETS_OUT=$S/full/assets-out VFS_CACHE=$F/cap-cache VFS_CONFIG=$(mktemp -d) VFS_EXPOSURE=10; [ $r = 5k ] && export VFS_PLAIN=1; flight caps-$r; rm -rf $F/caps/fs3-$r-*
   for w in terrain airport; do timeout 1500 $F/vectorfs-$r --capture-$w $F/caps/fs3-$r-$w > $F/caps/fs3-$r-$w.log 2>&1 < /dev/null; echo "$(date -u +%H:%M:%S) fs3 $r $w exit $?" >> $F/done.txt; done ); done;;
esac
echo "gates5 $part through" >> $F/done.txt
