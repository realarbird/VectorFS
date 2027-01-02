#!/usr/bin/env bash
# gates4.sh: the first commit's GP2 at the other sizes (the flight ends 30 s after the standing), then Kennedy whole
JFK="KJFK,31L,40.6928,-73.9903"; F=/tmp/claude-0/s/624733534552/scratchpad/flash; part=$1; . $F/gates.sh lib; . <(sed -n '/^big() {/,/^case /p' $F/gates2.sh | sed '$d')
while ! grep -q "gp1-3456-4k:" $F/done.txt; do sleep 2; done
for p in $(pgrep -f "gates3.sh count4"); do kill $p; done; sleep 1; pkill -f "xvfb-run.*$F/vectorfs-4k"; pkill -f "$F/vectorfs-4k"; sleep 2
for z in 5120 2880 3840; do one $z 4k gp2 VFS_HITCH_STAND=120 VFS_HITCH_END=150; done
small gp1-jfk-4k 4k $JFK $F/cache-kjfk VFS_HITCH_STAND=120
echo "gates4 through" >> $F/done.txt
