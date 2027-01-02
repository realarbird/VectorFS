#!/usr/bin/env bash
# build5f.sh: the counting build of the second commit with four times what's in use in place of three
set -e; F=/tmp/claude-0/s/624733534552/scratchpad/flash; cd /home/user/VectorFS/.cache/runtime/wt-hitch
. /home/user/VectorFS/scripts/env.sh claude2-hitch; export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 CARGO_TARGET_DIR=/home/user/VectorFS/.cache/runtime/target/claude2-hitch
[ -z "$(git status --short)" ]; git checkout -q --detach 8b13de26
. <(sed -n '/^settle() {/,/^make() /p' $F/build78.sh)
grep -q "^const TIMES: f32 = 3.0;" crates/vfs-terrain/src/imagery.rs; sed -i 's/^const TIMES: f32 = 3.0;/const TIMES: f32 = 4.0;/' crates/vfs-terrain/src/imagery.rs
make 5f count5-with-four
echo "5f built" >> $F/done.txt
