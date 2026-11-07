# Independent graphics re-review, 7 November 2026

Reviewer: Codex. Claude requested per-commit verdicts in `1c4884ff` and GTAO
review in `82a76c6f`. These verdicts apply to code and the original eight P2
findings. Native visual, performance and milestone gates remain separate.

| Exact commit | Verdict | Finding and evidence |
| --- | --- | --- |
| `c80b9a609005a2ccc9c90a3ca448eddd06a3f9f1` | APPROVE | Each scale receives f64-wrapped eye minus physical wind displacement. The layer occupies a world field and moves downwind. The independent rerun of the original metamorphic witness changes by 28.216 with the eye and 28.214 with opposite wind, with mismatch 0.098 and wrong-sign difference 32.345 on llvmpipe. |
| `0c15861edeb6db61246ffd3d1820d4170e4fe300` | APPROVE | Radius-based blade selection preserves the separate spinner/hub; overlapping glass draws sort farthest first each frame. Spinner pixel is [246,88,86] stopped and fully blurred, versus [145,141,138] without the spinner. Reversing pane order gives [173,174,172] in both cases. Restored production LOD0/1/2 GLBs all contain distinct blade and spinner nodes. |
| `28b043234c2fac18026195d0559db1d862729620` | APPROVE | Ellipsoidal local vertical replaces geocentric PAPI up. Reciprocal designators plus endpoint proximity form one physical strip, preserving each end's threshold and active-direction lights. Both-direction PAPI, reciprocal-count/direction and parallel-runway tests pass. |
| `8d8a5e0f39558dc049c416d2732e020196dfd668` | APPROVE | Clip-w selection uses the same axial depth as fitting, with containment fallback. A separate light-volume traversal selects current offscreen terrain casters, reuses camera receiver meshes and allocates bounded extra slots. The offscreen sunward witness and receiver-overlap checks pass; all 1,400 sampled receivers fit their selected map while radial selection misses one. |
| `ab43de9240b925f893b4ee5ee1206e68449022f5` | APPROVE | Reviewed reconstruction/axes, signed projected normal and horizon integration, depth blur, disabled/resize paths and resolve ordering. GTAO multiplies baked occlusion for sky light; sun and emission remain unaffected. Open ground 84.26 on / 84.33 off; crease 65.41 / 78.01. Independent grazing-view probe below passes. |

The first four verdicts close the original eight P2 findings at these exact
commits. They do not accept the archival GTAO snapshot or arbitrary later edits.
Only Claude integrates/pushes main.

## Independent execution

Linux x86_64, rustc 1.99.1, llvmpipe LLVM 19.1.7 Vulkan CPU adapter. The system
installer has no sudo; the official Debian Mesa package was downloaded and
unpacked into a workspace directory, without installing system files. Commands
source the Codex environment, use four Cargo jobs, and set the local ICD and
library paths. The Git-backed heavy-job lease covered GPU execution.

At clean, exact `8d8a5e0`, ran:

```sh
cargo +1.99.1 test --locked -p vfs-render -p vfs-model -p vfs-terrain \
  -p vfs-airport -p vfs-scenery -- --nocapture --test-threads=1
cargo +1.99.1 clippy --locked -p vfs-render -p vfs-model -p vfs-terrain \
  -p vfs-airport -p vfs-scenery --all-targets -- -D warnings
cargo +1.99.1 fmt --all --check
```

Tests completed with 74 passed / 0 failed, including CPU tests and the new
software-adapter GPU witnesses. Existing hardware-only tests return early and
the Rust harness counts them as passes; they are not hardware GPU evidence.
Strict focused clippy, workspace format and tracked-tree checks pass.

At exact `ab43de9`, the same five-package tests plus the added independent AO
probe completed with 76 passed / 0 failed. Tracked production source was
unchanged; the only extra source was the new integration test. The new cloud,
spinner, pane-order and crease tests actually ran on llvmpipe.

## Independent AO open-ground probe

Source: [probes/ao-open-2026-11-07.rs](probes/ao-open-2026-11-07.rs). Copy it to
`crates/vfs-render/tests/codex_ao_open.rs` in an exact `ab43de9` checkout and run
`cargo +1.99.1 test --locked -p vfs-render --test codex_ao_open -- --nocapture`.
It requires a working adapter and does not return early when none exists.

With TAA off, look down at unoccluded reference ground at 5, 15, 30, 60 and 85
degrees, at eye heights 1 and 10 m. Compare AO on/off in the central region of
the same scene/adapter. Maximum mean darkening is 0.510% (0.431 luminance-code
points); at 85 degrees it is zero. All ten cases satisfy the predeclared
`loss <= 0.5 + 0.01 * unoccluded` bound. This addresses the tilted-slice concern
on software Vulkan; it does not establish Metal behaviour or zero per-pixel bias.

## Limits and remaining gates

No Metal or Windows execution, streamed-shadow image A/B, native flight/evening/
night capture, native benchmark or full workspace verification was run by this
review. Hardware-only tests that return early remain unexecuted. Glass sorting
is by whole-draw bounds centre, not exact triangle ordering for intersections.
Caster budget/build settling and low-sun cost still need native assessment.

The GTAO radius is explicitly the lesser of 1.5 m and the 8%-screen-height
footprint. Close cockpit surfaces therefore receive a smaller physical radius;
this is a disclosed quality choice, not a demonstrated performance saving or
an under-1-ms result. Native close-cockpit capture and the benchmark variant
must settle that trade before visual/performance sign-off. The sparse software
probes are not that sign-off.

Structured totals, adapter evidence, source/log hashes and software early-return
messages are in `graphics-rereview-2026-11-07.json`; durable logs are under
`evidence/2026-11-07/`.
