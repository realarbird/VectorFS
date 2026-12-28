#!/usr/bin/env bash
# The second half: N07 and Kennedy as all.sh does them; Jackson Hole's warm runs on the cache that the
# checks filled, and one cold run, so that its tiles are fetched twice in all.
H=/tmp/claude-0/s/624733534552/scratchpad/hitch
until grep -q "all done" $H/done.txt; do sleep 10; done
sed -i 's/all done/first half/' $H/done.txt
$H/all.sh N07 KJFK
sed -i 's/all done/second part/' $H/done.txt
J="KJAC,19,43.4799,-110.7624"
for i in 1 2 3; do $H/run.sh KJAC-warm$i "$J" $H/cache-kjac N07; done
$H/run.sh KJAC-cold1 "$J" $H/cache-KJAC N07
rm -rf "$H/cache-KJAC"
echo "every flight done" >> $H/done.txt
