#!/usr/bin/env bash
# build4x.sh: the counting builds as they land, with four times the pictures: 7k limit 2, 8k and the kept bounds (and the widest bounds counted)
set -e; F=/tmp/claude-0/s/624733534552/scratchpad/flash; cd /home/user/VectorFS/.cache/runtime/wt-hitch
. /home/user/VectorFS/scripts/env.sh claude2-hitch; export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 CARGO_TARGET_DIR=/home/user/VectorFS/.cache/runtime/target/claude2-hitch
. <(sed -n '/^settle() {/,/^make() /p' $F/build78.sh)
for p in "7k ea9e93c119fd90fc1db39226133a5e20a7c5f974" "8k d447907f6d9f961b664c7106b67ab69c679e1693"; do set -- $p
  [ -z "$(git status --short)" ]; git checkout -q --detach $2; f=crates/vfs-terrain/src/imagery.rs; grep -q "^const TIMES: f32 = 3.0;" $f; sed -i 's/^const TIMES: f32 = 3.0;/const TIMES: f32 = 4.0;/' $f
  mv $F/vectorfs-$1 $F/vectorfs-$1-three; make $1 "$2-with-four"
done
mv $F/vectorfs-5k $F/vectorfs-5k-three; cp $F/vectorfs-5f $F/vectorfs-5k; echo "5k is 5f now" | tee -a $F/commits.txt; echo "4x built" >> $F/done.txt
