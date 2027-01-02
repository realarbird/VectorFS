#!/usr/bin/env bash
# The gates of the pictures' two commits (docs/design/m8-ground-pictures.md). Builds: 3k before, 4k the rule alone,
# 5k compressed and with the room. Every picture of the ground is the stand-in's.
F=/tmp/claude-0/s/624733534552/scratchpad/flash; . $F/gates.sh lib
JFK="KJFK,31L,40.6928,-73.9903"
big() { # NAME BUILD WINDOW SCALE SCREEN [VAR=VALUE...]
  n=$1 b=$2 w=$3 k=$4 s=$5; shift 5; flight $n; WINIT_X11_SCALE_FACTOR=$k SCREEN=$s $F/fly-big.sh $n $b $J $H/cache-kjac VFS_NO_MAP=1 VFS_WINDOW=$w VFS_DRAWS=1 "$@"; echo "  $n: $(asked $n)" >> $F/done.txt; }
small() { n=$1 b=$2 to=$3 c=$4; shift 4; flight $n; $F/fly.sh $n $b $to $c VFS_NO_MAP=1 VFS_DRAWS=1 "$@"; echo "  $n: $(asked $n)" >> $F/done.txt; }
one() { # SIZE_NAME BUILD PREFIX [VAR=VALUE...]
  z=$1 b=$2 p=$3; shift 3
  case $z in 1440) small $p-$z-$b $b $J $H/cache-kjac "$@";; 2880) big $p-$z-$b $b 1440x900 2.0 3000x1900 "$@";; 3456) big $p-$z-$b $b 1440x931 2.4 3600x2400 "$@";;
    3840) big $p-$z-$b $b 1600x900 2.4 4000x2300 "$@";; 5120) big $p-$z-$b $b 1600x900 3.2 5200x2960 "$@";; esac; }
card() { # NAME BUILD SIZE: one settled picture with the build's own room
  ( n=$1 b=$2 s=$3; cd /home/user/VectorFS; export VFS_STORAGE_ROOT=/home/user/VectorFS/.cache/runtime; . scripts/env.sh claude2-hitch
  export VFS_NO_MAP=1 VFS_DRAWS=1 VFS_UPLOADS=3000 VFS_ASSETS_OUT=$S/full/assets-out VFS_CACHE=$F/cap-cache VFS_CONFIG=$(mktemp -d) VFS_SHOT=01-kjac-final-north
  d=$F/fs/$n; rm -rf $d; mkdir -p $d; flight $n; timeout 2400 $F/vectorfs-$b --bench-suite $d --size $s --frames 1 --render-scale 1.0 > $d.log 2>&1 < /dev/null & p=$!
  for i in $(seq 1200); do sleep 2; [ -s $d/01-kjac-final-north.png ] && break; kill -0 $p 2>/dev/null || break; done; sleep 2; pkill -P $p; kill $p 2>/dev/null; wait $p 2>/dev/null
  echo "$(date -u +%H:%M:%S) $n: $(grep -h "settled" $d.log | grep -v kit | cut -c1-60) $(grep -h '^held' $d.log | tail -1); $(asked $n); $(grep -h '^card' $d.log | sort -t' ' -k2n | tail -1)" >> $F/done.txt )
}
part=${1:?which part}
case $part in
 count) # GP1 to GP3: two minutes standing, then the recorded flight
  for z in 1440 3456 5120 2880 3840; do for b in 5k 4k; do one $z $b gp1 VFS_HITCH_STAND=120; done; done
  for b in 5k 4k 3k; do small gp1-jfk-$b $b $JFK $F/cache-kjfk VFS_HITCH_STAND=120; done
  for z in 1440 3456; do one $z 3k gp1 VFS_HITCH_STAND=120; done
  for z in 3456 5120; do for b in 5k 4k; do one $z $b spin VFS_HITCH_SPIN=1; done; done;;
 card) # GP4
  for b in 5k 4k 3k; do for s in 1440x900 2880x1800 3456x2234 3840x2160 5120x2880; do card card-$b-$s $b $s; done; done;;
 time) # GP7 and GP9: the three builds in turn
  i=0; for o in "2k 3k 4k 5k" "5k 4k 3k 2k" "3k 2k 5k 4k" "4k 5k 2k 3k"; do i=$((i+1)); for b in $o; do small gp7-small-$i-$b $b $J $H/cache-kjac VFS_HITCH_END=100; done; done
  i=0; for o in "3k 4k 5k" "5k 4k 3k" "4k 5k 3k" "3k 5k 4k"; do i=$((i+1)); for b in $o; do big gp7-big-$i-$b $b 1440x900 2.4 3600x2300 VFS_HITCH_END=100; done; done;;
 same) # GP6 for the rule alone, and GP10: the same bytes with the stand-in's pictures
  for r in 4k 5k; do ( cd /home/user/VectorFS; export VFS_STORAGE_ROOT=/home/user/VectorFS/.cache/runtime; . scripts/env.sh claude2-hitch
   export VFS_NO_MAP=1 VFS_PLAIN=1 VFS_ASSETS_OUT=$S/full/assets-out VFS_CACHE=$F/cap-cache VFS_CONFIG=$(mktemp -d) VFS_EXPOSURE=10; flight caps-$r
   for w in terrain airport; do timeout 1500 $F/vectorfs-$r --capture-$w $F/caps/fs3-$r-$w > $F/caps/fs3-$r-$w.log 2>&1 < /dev/null; echo "$(date -u +%H:%M:%S) fs3 $r $w exit $?" >> $F/done.txt; done ); done;;
esac
echo "part $part done" >> $F/done.txt
