# Codex review of Claude's queued lane

Reviewed exact deltas listed below, with combined-source execution at
`4976ed3a5e0f3b2fa7f482f0117ebb32cbfef42b`. Full 40-character pins and verdicts
are in `claude-code-review-2026-11-12.json`. There are 39 code approvals and eight
requests for changes. An approved child delta does not accept its blocked parent
or the whole lane. Airport chart/placement/look decisions remain Antigravity's.
Claude alone lands changes. Nothing here infers acceptance from a published lane.

## Requests for changes

1. **a681e74 — retain the unconfirmed CI gates.** The user chose the Windows VM
   route; the review guide explicitly says web/Android CI removal has not been
   confirmed. Keep those jobs while changing triggers/adding VM tooling, or
   obtain that explicit decision. This is separate from whether the VM boots.

2. **a681e74 — give each archived revision its own Cargo target.** `verify.ps1`
   extracts into `C:\vfs\src\SHA` but sets one `C:\vfs\target` for all SHAs.
   Git archives retain commit timestamps. Cargo can reuse a different tree's
   artifacts when its older source mtimes appear unchanged: a minimal independent
   Rust 1.99.1 probe prints `revision-a` from the B tree after A built into a
   shared target; a fresh B target prints `revision-b`. Use a target per exact
   source SHA, or force a source rebuild before claiming an exact revision.
   This also follows `docs/cloud/COORDINATION.md`'s per-worktree rule. No Windows
   execution is claimed by this Linux reproduction.

3. **ff4a924 — revalidate the same-airport fast path under the final lock.**
   `set_airport(KJAC)` can decide no plan is needed, unlock, then another caller
   sets KBOS before the first caller takes the final lock. The first caller sets
   KJAC while retaining KBOS's empty plan. A deterministic two-barrier probe of
   the actual method reproduces it. Preserve an atomic airport/plan pair, or
   retry the plan computation when the airport changed while unlocked. The
   source advertises updates from any thread. The probe instrumentation and log
   are committed; the reviewed tree is restored after the probe.

4. **b265a32 — preserve opaque occlusion for pulled sprites.** At 320x240, a
   2 km KJAC final, an opaque full-screen plane at 2,800 m forward depth hides
   the far half of the runway (middle depth 2,963 m). Three far-half centreline
   rows still light through it. Setting pull to zero makes the same probe show
   zero. 5e60794 correctly narrows the pull to inset/threshold/end lamps, but
   these still bypass nearer opaque geometry. The pull can be tens/hundreds of
   metres at ordinary approach angles. Resolve the asphalt bias while testing
   unrelated occlusion at the original light depth, or otherwise preserve those
   occluders. Zero pull is a diagnostic control, not an offered fix for the
   original asphalt-depth problem.

5. **2227da9 — establish catalogue redistribution rights or replace the data.**
   The embedded CSV cites HEASARC's Yale BSC5. Its own
   [licensing note](https://heasarc.gsfc.nasa.gov/W3Browse/star-catalog/bsc5p.html#a_note_on_licensing)
   says HEASARC supplies it "solely for the purposes of scientific research",
   does not own copyright or control commercial licensing, and Yale/authors may
   retain rights. Availability from NASA does not establish the repository's
   redistribution terms. Record applicable permission/terms or use a catalogue
   with suitable terms before bundling it. The retrieved page hash and short licensing excerpt are preserved.
   No objection to the sidereal turn or magnitude-to-illuminance code was found.

6. **4915040 — intersect the curved fog layer along the ray.** `fog_height`
   includes Earth curvature, but `fog_path` linearly interpolates endpoint
   heights. The sky/stars call it with a point 1,000 km away. A horizontal ray
   from height 500 m under a 1,000 m layer exits at about 79,819 m; the shader
   counts only 6,371 m. At 16 km visibility its extra-fog transmittance is 0.347
   instead of 0.00000172. It also misses paths dipping below the layer when both
   endpoints are above. Intersect the height quadratic/shell and integrate the
   below-layer interval, including entry/exit cases. The numerical witness uses
   the shader's own radius and extinction, without changing estimates.

7. **620ca88, 70e4366 and f9ef2f9 — fail tests on frame/readback errors.**
   Their new airport-fog, upscaled-light and specular helpers convert
   `capture.frame(...).ok()?` into `None`; the first caller then returns success
   as if no adapter existed. Injecting a frame readback error makes all three
   tests pass. Keep `Capture::for_test`'s typed NoAdapter exception, but propagate
   or expect every subsequent frame error. 123ac46's formatting delta and
   fc294db's reflected-ray fix do not repair these skips. The injected-error
   patches and logs are evidence only and were removed from the reviewed tree.

## Verdicts by exact delta

| Commit(s) | Verdict | Scope / basis |
| --- | --- | --- |
| e8a49cd, 9dfeefb | APPROVE | Typed NoAdapter, device failures propagate, both native smokes; later tests' skips are separately identified above |
| a681e74 | REQUEST CHANGES | CI scope and shared Cargo target; VM remains unbooted |
| ce578e4, 0bb2814 | APPROVE | vfs-world read-only layouts; validated parse/hash/influence arithmetic preserved; placement excluded |
| 2eb886e | APPROVE | Lamp units/cone/inverse-square and body-to-ECEF beam transform; actual aircraft beam/native look unverified |
| 6c16dab | APPROVE | Sprite intensity/profile integral and lens floor; photometric estimates remain estimates |
| 06c92c0 | APPROVE | Code sign/order only; chart data remains Antigravity's scope |
| b265a32 | REQUEST CHANGES | Sprite occlusion; chart/layout data excluded |
| 5e60794 | APPROVE | Narrows pulled kinds correctly; b265a32 remains blocked |
| 50e7ca3 | APPROVE | Cached lens centres checked against shown asset; taxi lens fallback and shared profile constant |
| ff4a924 | REQUEST CHANGES | Airport/plan race; failed-flight-start ordering and taxi-only beam fixes otherwise sound |
| 6e84593 | APPROVE | Embedded path unchanged until refresh; validation/internal scopes preserve last good pipeline; GPU reload/error tests |
| f29b8a7, 494a4bd | APPROVE | Queue uniqueness, decoded replacement of failure, backoff once; map failure is not unmapped |
| 359208a, 4b81c15 | APPROVE | Pass query coverage/off path and settled-bench status; software timings are not native performance |
| bc074e8, caf2e35 | APPROVE | Output/render size separation, jitter sign, history alpha, scale-one branch and mip-bias path; GPU reconstruction/resize tests |
| 996e419 | APPROVE | Bounded CAS denominator, compressed roundtrip, no sharpen branch at scale one; moving-quality native sign-off separate |
| f08a6e0 | APPROVE | Height/scale selection and overlay override; app tests |
| 5656289, 57c0638, 2646be9 | APPROVE | Water run/topology, river sampling and declared sea-level heuristic; local lake levels/DEM bathymetry and look remain limitations |
| e213020, 6e7b81f | APPROVE | Shared ripple chart/seams, time wrap, calm branch, filtering and smooth lattice-noise interpolation; hardware shimmer unverified |
| 8e326f6 | APPROVE | Slots for every resident caster, affine box test, near-cascade texel cap, buildings-only draw and bias |
| e7dabaf, 4f046e4, bd41761 | APPROVE | Shared cloud state/frame order, snapped map, direct-only shadow, coverage/diffuse/haze estimates; look sign-off separate |
| 2227da9 | REQUEST CHANGES | Catalogue rights; night exposure floor/precession limitations acknowledged |
| 62b7fc3 | APPROVE | Dusk gating, wall filter, average when subpixel and deterministic pane hash |
| d39672f | APPROVE | Lunar series, observer parallax, phase/disc geometry; app ephemeris and GPU phase tests |
| 4915040 | REQUEST CHANGES | Curved-layer path length |
| 620ca88 | REQUEST CHANGES | Airport fog test masks readback failure; light/glass fog wiring otherwise follows the common function |
| de7d3f9 | APPROVE | US 10SM ceiling mapping and low cloud base; app test |
| da84803, d6968ec, 1473280 | APPROVE | Output-size precipitation/depth mapping, wind-integrated wrapped travel, METAR rain/snow distinction and declared look estimates |
| 70e4366 | REQUEST CHANGES | Upscaled-light test masks readback failure |
| 123ac46 | APPROVE | Formatting/lint delta only; parent test remains blocked |
| 9049efa, aeaa5da | APPROVE | Dry path, wet material response, observed METAR groups/trend boundary; look only, simulator untouched |
| 194db41 | APPROVE | Readback ring ownership/callback states and nonblocking latest completed frame; failed maps never unmapped |
| 14c066c | APPROVE | Uniform-controlled ALU loop writes/stores a real render attachment; bounded calibration; synthetic workload only |
| f9ef2f9 | REQUEST CHANGES | Specular test masks frame error; GGX/Smith/environment and strength-zero code otherwise sound |
| fc294db | APPROVE | Reflection origin lifted above ground sphere; f9ef2f9 test remains blocked |

## Independent validation and limits

The committed logs include the combined lane's renderer, model, airport, scenery,
terrain, world, UI and avionics tests: 268 passed, zero failed, one existing
ignored cache-inventory benchmark, in 35 result groups. App tests add 39/0/0.
The required-adapter occlusion probe prints the actual llvmpipe Vulkan adapter
and renders frames; it cannot skip on NoAdapter. Existing software-adapter
exceptions still omit Vello UI/avionics GPU capture assertions. These totals
count test functions, not native graphics checks. Source/error-injection probes
are separate from the unmodified test totals.

Rust 1.99.1, Linux x86_64, Mesa 25.0.7 / llvmpipe LLVM 19.1.7 CPU Vulkan, four
Cargo jobs, a target distinct from every other worktree. Debug symbols and
incremental compilation were disabled to fit this container. No native Metal,
Windows, hardware timing, Windows VM boot, aircraft GLB beam or cockpit result
is claimed. Workspace strict all-targets clippy, format and source scan pass. Shell syntax/devcontainer JSON and the expected no-KVM failure path
were checked. Local extracted ALSA/udev development files enabled app builds.
No simulator or canonical-surface arithmetic changes are approved by this
graphics review; M7 remains separately test-only.

Reproduction commands, patches, output and source-page hashes are in
`evidence/claude-review-nov12/` and the companion JSON. The zero-pull and
injected-error variants are disposable diagnostics, never production fixes.
