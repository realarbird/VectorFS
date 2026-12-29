#!/bin/bash
S=WORK; cd $S/swing
while read -r who law load rest; do
  o=$who-law$law-$load$(for r in $rest; do printf -- "-%s" $r; done).tsv
  ./$who-3 $law $load $rest > $o.part 2> $o.err; r=$?; [ $r = 0 ] && mv $o.part $o
  echo "$(date -u +%H:%M:%S) $who law $law, $load kg $rest: exit $r, $(($(wc -l < $o)-1)) flights" >> run.log
done <<'J'
lane 2 251 same
main 1 251 same
lane 2 251 same again
main 1 251 same again
lane 2 121 again
main 1 121 again
lane 2 121
main 1 121
lane 1 251
J
echo "swing done" >> run.log
