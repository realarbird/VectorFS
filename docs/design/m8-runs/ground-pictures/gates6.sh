#!/usr/bin/env bash
# gates6.sh PART: after the restart. 4k first commit, 5k second, 7k limit 2 as it is now, 8k and the kept bounds, 8c the comparing build.
JFK="KJFK,31L,40.6928,-73.9903"; F=/tmp/claude-0/s/624733534552/scratchpad/flash; part=$1; . $F/gates.sh lib; . <(sed -n '/^big() {/,/^case /p' $F/gates2.sh | sed '$d')
case $part in
 cmp) small cmp-jac-8c 8c $J $H/cache-kjac VFS_HITCH_STAND=45; small cmp-jfk-8c 8c $JFK $F/cache-kjfk VFS_HITCH_STAND=45 VFS_HITCH_END=200;;
 cmpspin) one 3456 8c cmp-spin VFS_HITCH_SPIN=1;;
 gp8) i=4; for o in "4k 5k" "5k 4k" "4k 5k" "5k 4k" "5k 4k" "4k 5k" "5k 4k" "4k 5k"; do i=$((i+1)); for b in $o; do small gp8-warm-$i-$b $b $J $H/cache-kjac VFS_HITCH_END=2; done; done;;
 gp7) i=4; for o in "4k 5k" "5k 4k" "5k 4k" "4k 5k"; do i=$((i+1)); for b in $o; do small gp7c-small-$i-$b $b $J $H/cache-kjac VFS_HITCH_END=100; done; done;;
 gn6) i=0; for o in "5k 7k 8k" "8k 7k 5k" "7k 5k 8k" "8k 5k 7k"; do i=$((i+1)); for b in $o; do small gn6-small-$i-$b $b $J $H/cache-kjac VFS_HITCH_END=100; done; for b in $o; do big gn6-big-$i-$b $b 1440x900 2.4 3600x2300 VFS_HITCH_END=100; done; done;;
 count) for b in 5k 8k; do for z in 1440 2880 3456 3840 5120; do [ $b = 5k ] && [ $z != 5120 ] && continue; one $z $b gp1 VFS_HITCH_STAND=120; done; small gp1-jfk-$b $b $JFK $F/cache-kjfk VFS_HITCH_STAND=120; done;;
 kb6) i=0; for o in "7k 8k" "8k 7k"; do i=$((i+1)); for b in $o; do small kb6-$i-$b $b $J $H/cache-kjac VFS_HITCH_STAND=45; done; done;;
 four) one 2880 5f gp1 VFS_HITCH_STAND=120;;
 spin) for z in 1440 3456 5120; do for b in 4k 5k 8k; do one $z $b spin VFS_HITCH_SPIN=1; done; done;;
esac
echo "gates6 $part through" >> $F/done.txt
