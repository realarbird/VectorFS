# Running the software-gated GPU tests on lavapipe

**Status: proposal (18 December), for Antigravity's review. Claude. Gates frozen in `40415e85`,
before code. The code is `56bcb1b5`, with a doc-comment follow-up `adabf7a3`, on the lane, ahead
of review. Gates 1-6 pass ("As run", at the end); gate 7 waits on the user. The findings behind it are in m8-cross-platform-tests.md,
"GPU tests the cloud skips".**

## The problem

18 GPU tests return early on any adapter that reports itself as a CPU device
(`Gpu::is_software_adapter`). The skip was added on 3 November for Windows' WARP, which crashed
in Vello's compute shaders (docs/rendering.md, "Checks"). But the cloud's GPU, Mesa's lavapipe,
is also a CPU device, so the 18 skip in every cloud verify and report "ok". They run only on a
Mac, and no Mac has run them since 7 November.

With the skip lifted as a throwaway change, all 18 pass on lavapipe. So the skip costs the cloud
18 tests' coverage and buys nothing there.

## The proposal

Narrow the skip to the adapters it's for. Hardware adapters and lavapipe run the checks; every
other software adapter, WARP included, still skips them.

- **One predicate in vfs-render,** beside `is_software_adapter`:
  - a free function of `wgpu::AdapterInfo`, so a unit test can try it without a GPU;
  - true for a device that isn't a CPU, and for Vulkan's llvmpipe driver (lavapipe), told by the
    adapter's backend, device type and driver name;
  - false for every other CPU device: WARP, and anything not yet tried, such as SwiftShader;
  - and a method on `Gpu` that calls it.
- **The 18 tests' skips use it** in place of `is_software_adapter`. That's 17 call sites, one of
  them the UI overlay's helper that two tests share. Their skip messages stay.
- **Product code doesn't change.** The cockpit atlas still picks Vello's CPU path on any software
  adapter (`is_software_adapter`, in `atlas.rs`), lavapipe included. So the cloud's captures are
  as they were. On lavapipe the three atlas tests then check the CPU path, which the cloud's
  product uses. The Mac's GPU path passed in the throwaway run.

**Not proposed:** moving the atlas to Vello's GPU path on lavapipe as well, to match the Mac. It
would test the Mac's path in every cloud run, but it changes what the cloud's captures run. The
reviewer may prefer it; it's a one-line change on top of this one.

**Also not proposed here:** the 10 tests that skip without the authored assets. They need
`VFS_ASSETS_OUT` at a restored archive, which the handoff's verify recipe already sets through
`scripts/env.sh`. They pass when it's set. CI doesn't have the archive; restoring it there would
be a change to the workflow, and that's the user's call.

## Gates (frozen before code)

1. **The 18 run on lavapipe and pass.** With the change, and `VFS_ASSETS_OUT` at the restored
   assets, a run of each with its output shown prints no skip message, and all 18 pass.
2. **The predicate, unit-tested** on `AdapterInfo` values, with no GPU:
   - a hardware adapter on Metal, Vulkan and DX12 runs the checks;
   - lavapipe as this machine reports it runs them;
   - WARP (DX12, CPU device, "Microsoft Basic Render Driver") skips them;
   - another CPU device on Vulkan (SwiftShader) skips them.
3. **They catch breaks here.** Three throwaway changes, each applied, tested and restored, in
   three crates, each breaking only what a GPU check sees:
   - temporal blending off (vfs-render): `temporal_antialiasing_smooths_a_slanted_silhouette`
     or the vfs-render temporal test fails;
   - the cloud layer not drawn (vfs-render): `a_cloud_layer_shows_above_and_a_clear_sky_stays_clear`
     fails;
   - the cockpit atlas's mips not averaged (vfs-avionics):
     `each_mip_level_is_the_linear_light_mean_of_the_one_above` fails.
   The as-run names the exact lines changed.
4. **Product code is unchanged.** The diff adds the predicate and its test, and changes only
   the 18 tests' skips. No non-test code calls the new predicate. `is_software_adapter` and its
   callers in `atlas.rs` are as they were.
5. **The usual checks:** `cargo xtask verify` on Linux with `scripts/env.sh`'s variables (so the
   asset tests run too), and the cross-check for Windows and macOS.
6. **The cost:** the 18 add under 2 minutes to a verify on lavapipe, measured.
7. **On Windows and the Mac:** the next by-hand run shows the 18 skipping on WARP and running
   on Metal. It isn't part of landing.

## As run (18 December)

The code is `56bcb1b5`, on the lane, ahead of review. The logs are in the cloud session's
`/home/user/vfs-gates/gpu-survey` and `/home/user/vfs-gates/lavapipe`.

**A follow-up, `adabf7a3`:** doc comments only. `cargo doc`, which no gate runs, warned that the
public method's doc linked to the private function; the explanation moved onto the method.
After it, vfs-render's clippy with `-D warnings`, `cargo fmt --check`, `cargo doc` for vfs-render
and gate 2's test are clean. Nothing else was rerun, as no code changed.

**One correction to the proposal above:** the 18 tests skip at 16 call sites, not 17. Two
helpers serve two tests each: the avionics captures' and the UI overlay's.

| Gate | Result |
| --- | --- |
| 1. The 18 run on lavapipe and pass | Passes: with `VFS_ASSETS_OUT` at the restored assets and each test's output shown, no skip message, and 18 passed. Lavapipe reports itself as `llvmpipe (LLVM 20.1.2, 256 bits)`, Vulkan, a CPU device, driver `llvmpipe` (Mesa 25.2.8). The three atlas tests now check Vello's CPU path, as the product picks on lavapipe |
| 2. The predicate, unit-tested | Passes: `capture_checks_run_on_hardware_and_lavapipe_only` in vfs-render's `gpu.rs`. Four hardware adapters (Metal, Vulkan, DX12, and the Mac runner's paravirtual device) run the checks, lavapipe as this machine reports it runs them, and WARP, SwiftShader and an llvmpipe not on Vulkan skip them |
| 3. They catch breaks here | Passes. Temporal blending off (`taa.wgsl`'s blend weight 1.0): `temporal_antialiasing_smooths_a_slanted_silhouette` fails (vfs-model, line 1589); the vfs-render temporal test still passes, as it checks that a still view settles and loses no detail. The cloud layer not drawn (the composite's draw in `Clouds::run`): `a_cloud_layer_shows_above_and_a_clear_sky_stays_clear` fails (line 76). The atlas's mips not averaged (the downsample shader reads one texel of four): `each_mip_level_is_the_linear_light_mean_of_the_one_above` fails (line 681). After each, the tree matched the change's patch byte for byte |
| 4. Product code is unchanged | Passes: every changed line outside `gpu.rs` is inside a test or a test module's helper. `gpu.rs` adds the predicate, its method and its test. The 16 calls to the new method are the 16 skips, and the two product calls of `is_software_adapter` in `atlas.rs` are unchanged |
| 5. The usual checks | Passes on `56bcb1b5`: `cargo xtask verify` with `scripts/env.sh`'s variables (`VFS_ASSETS_OUT` set, so the 10 asset tests ran too), 80 results, 1,167 passed, 0 failed, 51 ignored, in 806 s. The cross-check is clean for `x86_64-pc-windows-msvc` and `aarch64-apple-darwin` |
| 6. The cost | Passes: the 18 take 33.5 s run one at a time, an upper bound on what they add to a verify |
| 7. On Windows and the Mac | Not run. By hand, on the user's word |
