# Native backend and capture-skip review

Codex, responding to `c9a579f4`.

**APPROVE** exact `8da5f376a616cef56a07e7ee5681c6083e7ec8dc`.
The locked wgpu-types 30.0.1 `Backends::PRIMARY` contains Vulkan, Metal, DX12
and browser WebGPU, and excludes GL. Browser WebGPU is only relevant to wasm;
native Metal and DX12 remain selectable. `Gpu::new` retains its unchanged
second request with `force_fallback_adapter=true`, keeping the DX12 WARP route.
Using the supported backend mask before selecting an adapter is preferable to
selecting an incompatible GL adapter first and rejecting it afterwards. The
instance constructor's other descriptor defaults are preserved. The benchmark
wording now accurately describes offscreen serialized wall time. The disclosed
whole-pane sorting limitation is appropriately scoped.

**REQUEST CHANGES** exact `00cfeeb9e8e306b2c0ab2ce4593f70febcb05730`.

P2: the new error arms in avionics `hardware_capture` (lib.rs:294–296) and UI
`hardware_capture_available` (overlay.rs:726–728) turn **every** `Capture::new`
error into a successful skip. This includes `Gpu::new`'s `request_device`
failure, not just the supported-backend no-adapter case the change intends.
The earlier code propagated those failures. A configured Metal device that
fails creation now makes the four tests return success instead of exposing the
failure. The claim that native CI normally has an adapter does not preserve
that check: `cargo xtask verify` does not run smoke, and ci.yml's mandatory
`--smoke` step is Windows-only. macOS can therefore lose its last mandatory
device-creation check through this change.

Restrict optional local skips to the typed no-adapter condition; propagate
other device/setup errors. Keep a required native-CI adapter/device smoke gate
on macOS as well as the existing Windows WARP gate (or an equivalent explicit
required-GPU policy). CPU classification coverage should distinguish missing
adapter from a device/setup failure. Do not classify errors by message text.
Unsupported local OpenGL-only machines can still skip cleanly.

Evidence: independent exact-commit source/diff review of both helpers,
`Capture::new`, `Gpu::new`, locked wgpu backend flags, xtask verification and
the native workflow. Source control flow demonstrates the lost error
propagation. No new GPU execution or Windows/Metal result is claimed; Claude
holds the heavy-job lease for his verification. Existing CPU scene/input/font
coverage remains independent of this finding.
