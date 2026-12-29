#!/bin/bash
S=WORK; cd $S/swing
until grep -q "swing done" run.log; do sleep 5; done
export LEVELS=$(python3 - <<'P'
L=[]
for stop in '123':
    v=[]
    for f in ('lane-law2-121-again.tsv','main-law1-121-again.tsv'):
        for l in open(f).read().split('\n')[1:]:
            c=l.split('\t')
            if len(c)>16 and c[:4]==[stop,'level','level','still']: v.append(float(c[15]))
    assert len(v)==2; L.append('%.2f'%(sum(v)/2+1e-9))
print(','.join(L))
P
)
echo "$(date -u +%H:%M:%S) LEVELS at 121 kg: $LEVELS" >> run.log
while read -r who law load rest; do
  o=$who-law$law-$load$(for r in $rest; do printf -- "-%s" $r; done).tsv
  ./$who-4 $law $load $rest > $o.part 2> $o.err; r=$?; [ $r = 0 ] && mv $o.part $o
  echo "$(date -u +%H:%M:%S) $who law $law, $load kg $rest: exit $r, $(($(wc -l < $o)-1)) flights" >> run.log
done <<'J'
lane 2 121 same
main 1 121 same
lane 2 121 same again
main 1 121 same again
J
echo "all swing sets done" >> run.log
