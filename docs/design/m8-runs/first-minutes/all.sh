#!/usr/bin/env bash
# Every flight of the plan, airport by airport: a cold one, three warm ones on its cache, and a second cold one.
H=/tmp/claude-0/s/624733534552/scratchpad/hitch
one() { # ICAO TO FROM
    rm -rf "$H/cache-$1"
    $H/run.sh $1-cold1 "$2" $H/cache-$1 $3
    for i in 1 2 3; do $H/run.sh $1-warm$i "$2" $H/cache-$1 $3; done
    rm -rf "$H/cache-$1"
    $H/run.sh $1-cold2 "$2" $H/cache-$1 $3
    rm -rf "$H/cache-$1"
}
for a in "$@"; do case $a in
    EHAM) one EHAM "EHAM,09,52.3728,4.8936" KJAC ;;
    KLGA) one KLGA "KLGA,22,40.7549,-73.9840" KJAC ;;
    KJFK) one KJFK "KJFK,31L,40.6928,-73.9903" KJAC ;;
    KJAC) one KJAC "KJAC,19,43.4799,-110.7624" N07 ;;
    N07) one N07 "N07,01,40.9168,-74.1718" KJAC ;;
esac; done
echo "all done" >> $H/done.txt
