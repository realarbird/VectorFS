#!/usr/bin/env bash
F=/tmp/claude-0/s/624733534552/scratchpad/flash; H=/tmp/claude-0/s/624733534552/scratchpad/hitch; export SCREEN=3600x2300 WINIT_X11_SCALE_FACTOR=2.4
J=KJAC,19,43.4799,-110.7624
$F/fly-big.sh big-1-first 1s $J $H/cache-kjac VFS_NO_MAP=1 VFS_HITCH_END=240
for b in 0 2 1; do $F/fly-big.sh big-$b ${b}s $J $H/cache-kjac VFS_NO_MAP=1 VFS_HITCH_END=240; done
for b in 0 1 2; do $F/fly-big.sh big-spin-$b ${b}s $J $H/cache-kjac VFS_NO_MAP=1 VFS_HITCH_SPIN=1; done
echo "big done" >> $F/done.txt
