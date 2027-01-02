#!/usr/bin/env bash
# gates8.sh ROUND...: OG3 to OG5 (docs/design/m8-ground-off-the-main-thread.md). One binary: "t" builds on the thread, "f" in the frame as today. Alone on the machine.
JFK="KJFK,31L,40.6928,-73.9903"; F=SCRATCH/flash; rounds="$*"; part=og; . $F/gates.sh lib; . <(sed -n '/^big() {/,/^case /p' $F/gates2.sh | sed '$d')
for i in $rounds; do
  [ $((i % 2)) = 1 ] && order="t f" || order="f t"
  for place in jac jfk full; do for w in $order; do
    set -- VFS_HITCH_STAND=45; [ $w = f ] && set -- "$@" VFS_IN_FRAME=1
    case $place in
      jac) small og-jac-$i-$w 9k $J $H/cache-kjac "$@";;
      jfk) small og-jfk-$i-$w 9k $JFK $F/cache-kjfk "$@";;
      full) big og-full-$i-$w 9k 1440x900 2.4 3600x2300 "$@";;
    esac; done; done; done
echo "gates8 $rounds through" >> $F/done.txt
