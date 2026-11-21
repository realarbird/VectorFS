# Reproduction

Unmodified source: detached `4976ed3a5e0f3b2fa7f482f0117ebb32cbfef42b` in
`/workspace/VectorFS-review`. Build target: `codex-review-nov12`, distinct from
the main/M7 and archive worktrees. `source /workspace/VectorFS/scripts/env.sh
codex-review-nov12` selects Rust/cache paths and four Cargo jobs.

Additional build environment:

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
export LD_LIBRARY_PATH=/workspace/VectorFS/.cache/software-vulkan/usr/lib/x86_64-linux-gnu:${LD_LIBRARY_PATH:-}
export VK_ICD_FILENAMES=/workspace/VectorFS/.cache/software-vulkan/usr/share/vulkan/icd.d/lvp_icd.json
export XDG_RUNTIME_DIR=/tmp/vectorfs-xdg
export MESA_SHADER_CACHE_DIR=/workspace/VectorFS/.cache/mesa-shader-cache
```

Unmodified tests:

```sh
cargo +1.99.1 test --locked -p vfs-render -p vfs-model -p vfs-airport -p vfs-scenery -p vfs-terrain -p vfs-world -p vfs-ui -p vfs-avionics -- --test-threads=1
```

ALSA/udev development packages were downloaded from the official Debian trixie
archive and extracted into `.cache/native-dev`. Local linker symlinks point to
the already installed `libasound.so.2` and `libudev.so.1`. No system files changed.
For the app and workspace clippy:

```sh
export PKG_CONFIG_PATH=/workspace/VectorFS/.cache/native-dev/usr/lib/x86_64-linux-gnu/pkgconfig
export PKG_CONFIG_SYSROOT_DIR=/workspace/VectorFS/.cache/native-dev
export LIBRARY_PATH=/workspace/VectorFS/.cache/native-dev/usr/lib/x86_64-linux-gnu:${LIBRARY_PATH:-}
cargo +1.99.1 test --locked -p vfs-app -- --test-threads=1
cargo +1.99.1 fmt --all --check
cargo +1.99.1 xtask scan
cargo +1.99.1 clippy --workspace --all-targets --locked -- -D warnings
```

The race patch inserts a two-barrier scheduling hook only in unit-test builds and
adds one deterministic test. Apply to a disposable worktree, then run
`cargo test --locked -p vfs-airport same_airport_fast_path_keeps_plan_consistent -- --nocapture`.
It fails with KJAC retaining KBOS's empty plan. Remove the entire diagnostic patch
afterwards.

For occlusion, copy `occlusion-probe.rs` to the disposable tree's
`crates/vfs-airport/tests/codex_occlusion_probe.rs`, then
`cargo test --locked -p vfs-airport --test codex_occlusion_probe -- --nocapture`.
It requires an actual adapter and reports three lit centreline rows through an
opaque screen. Apply `occlusion-zero-pull.patch` and repeat: zero rows, pass.
This variant is a control, not a production fix. Remove both files/patches.

For swallowed readback errors, apply `frame-failure-mutants.patch` in a disposable
tree. Run these individually (the `fog` target exists in both packages):

```sh
cargo test --locked -p vfs-airport --test upscaled_lights -- --nocapture
cargo test --locked -p vfs-airport --test fog -- --nocapture
cargo test --locked -p vfs-render --test specular -- --nocapture
```

All pass after frame calls are replaced by explicit errors. The combined first
log ran render/fog rather than airport/fog; `airport-fog-frame-mutant.log` is the
separate airport reproduction. Remove diagnostic patches. Touch/rebuild affected
source after restoring it; the final app tests/clippy ran on restored source.

`cargo-cache-probe.py` independently creates two tiny source trees with archived
mtimes and reproduces A/A/B for shared/shared/fresh targets. `fog-path-probe.py`
prints the layer-path witness. Neither changes VectorFS source or physics data.

Windows tooling checks: `bash -n scripts/cloud/windows-vm.sh`, JSON parse of
`.devcontainer/windows-vm/devcontainer.json`, and `bash scripts/cloud/windows-vm.sh
check` (expected exit 1: no `/dev/kvm`). Docker/PowerShell/Windows were not run.

HEASARC page fetched with `curl -L --fail --max-time 25
https://heasarc.gsfc.nasa.gov/W3Browse/star-catalog/bsc5p.html`; the source record preserves its URL, retrieval hash and a short licensing excerpt.
