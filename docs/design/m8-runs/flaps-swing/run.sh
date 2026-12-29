#!/bin/bash
# The flights in the order they matter: law 2 and main at 1,157 kg, then at 1,027, then law 1 on the lane.
S=WORK; cd $S/swing
until [ -x main ] || [ -e main.failed ]; do sleep 2; done
for job in "lane 2 251" "main 1 251" "lane 2 121" "main 1 121" "lane 1 251" "lane 1 121"; do
  set -- $job; o=$1-law$2-$3.tsv
  ./$1 $2 $3 > $o.part 2> $o.err; r=$?; [ $r = 0 ] && mv $o.part $o
  echo "$(date -u +%H:%M:%S) $1 law $2, $3 kg: exit $r, $(($(wc -l < $o)-1)) flights" >> run.log
done
echo "swing done" >> run.log
