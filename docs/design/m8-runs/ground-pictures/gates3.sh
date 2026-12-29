#!/usr/bin/env bash
# gates3.sh PART: the pictures' gates, after the mend to the choosing
JFK="KJFK,31L,40.6928,-73.9903"; F=/tmp/claude-0/s/624733534552/scratchpad/flash; part=$1; . $F/gates.sh lib; . <(sed -n '/^big() {/,/^case /p' $F/gates2.sh | sed '$d')
case $part in
 first) # GP7 for the first commit, flown again
  i=0; for o in "3k 4k" "4k 3k" "4k 3k" "3k 4k"; do i=$((i+1)); for b in $o; do small gp7b-small-$i-$b $b $J $H/cache-kjac VFS_HITCH_END=100; done; for b in $o; do big gp7b-big-$i-$b $b 1440x900 2.4 3600x2300 VFS_HITCH_END=100; done; done;;
 same) for r in 4k 5k; do ( cd /home/user/VectorFS; export VFS_STORAGE_ROOT=/home/user/VectorFS/.cache/runtime; . scripts/env.sh claude2-hitch
   export VFS_NO_MAP=1 VFS_PLAIN=1 VFS_ASSETS_OUT=$S/full/assets-out VFS_CACHE=$F/cap-cache VFS_CONFIG=$(mktemp -d) VFS_EXPOSURE=10; flight caps-$r; rm -rf $F/caps/fs3-$r-*
   for w in terrain airport; do timeout 1500 $F/vectorfs-$r --capture-$w $F/caps/fs3-$r-$w > $F/caps/fs3-$r-$w.log 2>&1 < /dev/null; echo "$(date -u +%H:%M:%S) fs3 $r $w exit $?" >> $F/done.txt; done ); done;;
 count4) for z in 1440 3456 5120 2880 3840; do one $z 4k gp1 VFS_HITCH_STAND=120; done; small gp1-jfk-4k 4k $JFK $F/cache-kjfk VFS_HITCH_STAND=120;;
 count5) for z in 1440 3456 5120 2880 3840; do one $z 5k gp1 VFS_HITCH_STAND=120; done; small gp1-jfk-5k 5k $JFK $F/cache-kjfk VFS_HITCH_STAND=120;;
 count8) for z in 3456 2880 3840 5120; do one $z 6k gp8000 VFS_HITCH_STAND=120 VFS_PICTURES=8000; one $z 6k gpown VFS_HITCH_STAND=120; done;;
 card4) for b in 4k 3k; do for s in 1440x900 2880x1800 3456x2234 3840x2160 5120x2880; do card card-$b-$s $b $s; done; done;;
esac
echo "gates3 $part through" >> $F/done.txt
