#!/usr/bin/env bash
# The gates of limit 1 (docs/design/m8-ground-full-screen.md). Every picture of the ground is the stand-in's.
S=/tmp/claude-0/s/624733534552/scratchpad; F=$S/flash; H=$S/hitch; J=KJAC,19,43.4799,-110.7624
flight() { curl -s http://127.0.0.1:8018/flight/$1 > /dev/null; }
asked() { echo "$(wc -l < $F/requests/$1.txt) asked, $(cut -d' ' -f2 $F/requests/$1.txt | sort -u | wc -l) different"; }
shots() { # NAME BUILD SIZE LAST_SHOT [VAR=VALUE...]
  ( n=$1 b=$2 s=$3 last=$4; shift 4; cd /home/user/VectorFS; export VFS_STORAGE_ROOT=/home/user/VectorFS/.cache/runtime; . scripts/env.sh claude2-hitch
  export VFS_NO_MAP=1 VFS_DRAWS=1 VFS_PICTURES=9000 VFS_UPLOADS=3000 VFS_ASSETS_OUT=$S/full/assets-out VFS_CACHE=$F/cap-cache VFS_CONFIG=$(mktemp -d) "$@"
  d=$F/fs/$n; rm -rf $d; mkdir -p $d; flight $n; timeout 2400 $F/vectorfs-$b --bench-suite $d --size $s --frames 1 --render-scale ${SCALE:-0.5} > $d.log 2>&1 < /dev/null & p=$!
  for i in $(seq 1200); do sleep 2; [ -s $d/$last.png ] && break; kill -0 $p 2>/dev/null || break; done; sleep 2; pkill -P $p; kill $p 2>/dev/null; wait $p 2>/dev/null
  echo "$(date -u +%H:%M:%S) $n: $(grep -h "settled" $d.log | grep -v kit | cut -c1-60) $(grep -h '^draws' $d.log | sort -t' ' -k2n | tail -1); $(asked $n); $(grep -h '^card' $d.log | tail -1)" >> $F/done.txt )
}
[ "${1:-}" = lib ] && return 0
b=2k; for shot in 01-kjac-final-north 02-kjac-final-south; do shots pic-$b-$shot $b 5120x2880 $shot VFS_SHOT=$shot VFS_MAX_DRAWS=8192; done
for b in 3k 2k; do shots pic-$b-03-kbos-final $b 5120x2880 03-kbos-final VFS_SHOT=03-kbos-final VFS_MAX_DRAWS=8192 VFS_SETTLE=400; done
for s in 3456x2234 3840x2160 4480x2520; do for shot in 01-kjac-final-north 02-kjac-final-south; do shots count-$s-$shot 3k $s $shot VFS_SHOT=$shot; done; done
flight fs-spin-5k; WINIT_X11_SCALE_FACTOR=3.2 SCREEN=5200x2960 $F/fly-big.sh fs-spin-5k 3k $J $H/cache-kjac VFS_NO_MAP=1 VFS_HITCH_SPIN=1 VFS_WINDOW=1600x900 VFS_PICTURES=6000 VFS_DRAWS=1
echo "part one of the gates done, spin: $(asked fs-spin-5k)" >> $F/done.txt
i=0; for b in 2 3 3 2 2 3 3 2; do i=$((i+1)); n=fs-small-$i-$b; flight $n; $F/fly.sh $n ${b}k $J $H/cache-kjac VFS_NO_MAP=1 VFS_HITCH_END=100; echo "  $n: $(asked $n)" >> $F/done.txt; done
i=0; for b in 2 3 3 2 2 3 3 2; do i=$((i+1)); n=fs-big-$i-$b; flight $n; WINIT_X11_SCALE_FACTOR=2.4 SCREEN=3600x2300 $F/fly-big.sh $n ${b}k $J $H/cache-kjac VFS_NO_MAP=1 VFS_HITCH_END=100 VFS_PICTURES=6000 VFS_MAX_DRAWS=8192; echo "  $n: $(asked $n)" >> $F/done.txt; done
for r in 2k 3k; do ( cd /home/user/VectorFS; export VFS_STORAGE_ROOT=/home/user/VectorFS/.cache/runtime; . scripts/env.sh claude2-hitch
  export VFS_NO_MAP=1 VFS_ASSETS_OUT=$S/full/assets-out VFS_CACHE=$F/cap-cache VFS_CONFIG=$(mktemp -d) VFS_EXPOSURE=10; flight caps-$r
  for w in terrain airport; do timeout 1500 $F/vectorfs-$r --capture-$w $F/caps/fs3-$r-$w > $F/caps/fs3-$r-$w.log 2>&1 < /dev/null; echo "$(date -u +%H:%M:%S) fs3 $r $w exit $?" >> $F/done.txt; done ); done
echo "gates done" >> $F/done.txt
for s in 1440x900 2880x1800 3456x2234 3840x2160 5120x2880; do SCALE=1.0 shots card-$s 3k $s 01-kjac-final-north VFS_SHOT=01-kjac-final-north VFS_PICTURES=9000; done
echo "card done" >> $F/done.txt
