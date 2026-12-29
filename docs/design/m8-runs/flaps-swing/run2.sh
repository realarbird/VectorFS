#!/bin/bash
S=WORK; cd $S/swing
for job in "main 1 251 again" "lane 2 251 again" "lane 2 121 -" "main 1 121 -" "main 1 121 again" "lane 2 121 again" "lane 1 251 -"; do
  set -- $job; o=$1-law$2-$3$([ $4 = again ] && echo -again).tsv
  ./$1-2 $2 $3 $4 > $o.part 2> $o.err; r=$?; [ $r = 0 ] && mv $o.part $o
  echo "$(date -u +%H:%M:%S) $1 law $2, $3 kg $4: exit $r, $(($(wc -l < $o)-1)) flights" >> run.log
done
echo "swing done" >> run.log
