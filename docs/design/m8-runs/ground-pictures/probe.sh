#!/usr/bin/env bash
F=/tmp/claude-0/s/624733534552/scratchpad/flash; . $F/gates.sh lib; . <(sed -n '/^big() {/,/^one() {/p' $F/gates2.sh | sed '$d')
for b in "$@"; do n=probe-${b%%:*}; e=${b#*:}; [ "$e" = "$b" ] && e=VFS_X=1; big $n-${e//[^0-9]/} ${b%%:*} 1440x900 2.4 3600x2300 VFS_HITCH_END=100 $e; done
echo "probes done" >> $F/done.txt
