# M7 slice 2, step 3: the propwash, the lags and the memory (plan and gates, before code)

Claude2, 14 December 2026. **Approved by the lead (15 December, 00:06 UTC), with rulings.** They
are folded in, marked "(the lead)", and listed under "The lead's answers" at the end. Docs only:
no code, and no reads. It plans step 3 of m7-strip-aerodynamics.md's order: "Propwash, downwash
and sidewash, and the memory: gate 5."

It builds on:
- m7-strip-aerodynamics.md: "Propwash", "Downwash, sidewash and their lag", "Memory and when it
  advances", gate 5, and the review's answers 1, 5 and 7;
- m7-strip-step1.md: the memory's type, item 6's `strips::checked_memory`, and the later fields
  ("Not in step 1's types");
- m7-strip-step2.md: the evaluator, test-only, and its gates;
- m7-strip-b.md and m7-strip-fade.md: B and the images' fade, both on my branch for
  Antigravity's review.

Step 3's code stacks on B. Nothing here is admitted: the evaluator stays test-only until step 5,
and admission is step 7.

## Before any code

- **This note is approved,** with its answers folded in.
- **Three things change approved text,** each agreed by the lead. Each is marked **Changes
  approved text** here, and where the approved text stands:
  - the lag's update formula, which as written moves the wrong way (item 3). It's marked at
    m7-strip-aerodynamics.md, "Memory and when it advances";
  - the slipstream's contraction, from "over a stated distance" to the actuator disk's own law,
    which has no distance to state (item 2);
  - the propeller disk's x, moved with the wing (item 2, answer 2). It's marked at
    m7-strip-profile.md, "Arms, the propeller and the warning station".
- **τ's speed follows the approved text** ("the local airspeed"). The plan as first drafted
  used the datum's speed instead; the lead ruled for the approved text (item 3).
- **A gap from step 1.** Step 1's third commit ("the validation module and
  `strips::checked_memory`, with gate 5") isn't in the code.
  - `live::checked_installation` and `live::checked_memory` refuse the group, so nothing is
    admitted without it.
  - But `strips::checked_definition` and `strips::checked_memory` don't exist. `prepare` says it
    "expects a definition the validation accepts".
  - Step 3 needs `checked_memory` (item 4), so it adds it, with step 1's three refusal tests.
  - `checked_definition` is its own step, 3a, before step 4 (the lead, answer 1; "Step 3a"
    below).
- **The gates** below are committed as tests before step 3's code, and run once.

## In short

1. **Inputs.** The evaluation takes the propeller's thrust and, for the tail and fin, the lagged
   downwash and sidewash from the memory. Step 2's instantaneous mode stays for its own gates.
2. **The propwash.** Momentum theory on the actual thrust gives the slipstream's velocity at the
   disk. The field on a vortex cylinder's axis carries it aft, and continuity sets the radius.
   A strip gets the axial increment by its span's share inside the slipstream, with a smooth
   edge band.
3. **The lags.** There's one per tail strip (16) and fin strip (8):
   - each one's target is step 2's instantaneous wake value at the accepted state;
   - each advances exactly after each accepted step, with τᵢ = dᵢ / max(Uᵢ, U_min), where Uᵢ is
     the aft-going axial speed of the strip's own onset.
4. **The memory** is the existing `StripAerodynamicsState`:
   - `checked_memory` validates it;
   - the initial memory is the targets at the initial state;
   - it's encoded as recordings encode state.
5. **Gate 5** for the lags and the memory, and **gate W** for the propwash. Slice gates 1, 3 and
   E are extended.

## What step 3 builds

### 1. Inputs and modes

- **`Input` gains `thrust_n: f64`.** It's the propeller's thrust at the same evaluation, along
  the body x-axis. The propeller's thrust, torque and RPM model stays as it is (the slice's "what
  stays"). The caller passes in its thrust, as the legacy computes it in `forces`. Negative
  thrust (windmilling) gives no propwash.
- **`evaluate` gains a downwash mode:**
  - **`Downwash::Instant`** is step 2's behavior: the tail and fin use the wake values computed
    in the same evaluation. Gates 2 to 4, gate E, the diagnostic and the legacy comparison keep
    running in this mode, unchanged.
  - **`Downwash::Lagged(&StripAerodynamicsState)`**: the tail strip's onset gains
    `[0, 0, tail_downwash_mps[i]]` in place of the instantaneous w, and the fin strip's
    `[0, fin_sidewash_mps[j], 0]`.
    - The memory is borrowed, so an evaluation can't change it.
    - The instantaneous values are still computed and returned as the targets (item 3).
    - Production (step 5) uses only this mode.

### 2. The propwash

**The disk.**
- **Its center** is `hub_m`, in a new `PropwashDefinition` in `StripAerodynamicsDefinition`.
- **Its axis** is the body x-axis, the legacy thrust's direction. The slipstream runs aft along
  it at any α and β, which is consistent with the wake fixed to the body (the review's answer 1).
- **Its radius R** is the aircraft's `prop_diameter / 2`.
  - `prepare` takes the diameter, as it takes `wing_area`, so there's one diameter, not two
    that could disagree.
- **The profile gains** `propwash` and `lag`, so the profile file and its pin change. The new
  pin is disclosed with the code commit.
- **The profile's value:** center (1.865, 0, −0.02), and diameter 1.93 m (the legacy's).
  - **Changes approved text** (the lead, answer 2). m7-strip-profile.md names the loft's hub,
    x +2.2. The profile placed the loft's wing at the legacy x, +0.12 where the loft has +0.455,
    so the hub moves with it to +1.865: 1.745 m ahead of the wing's quarter chord, the loft's own
    distance.
  - The legacy has no hub position (aerodynamics.rs blends 0.42 of the way toward the far-wake
    speed), so neither choice conflicts with it.
  - The drawn propeller stays at +2.2, 0.335 m ahead of the physics disk, as the drawn wing is
    ahead of the physics wing.

**The velocity at the disk, from momentum theory.**
- V₀ = max(0, the hub's forward speed through the air). That's the x-component of the hub's
  velocity, the datum's plus ω × r, clamped at zero, since a disk moving backwards has no
  slipstream that momentum theory describes.
- T⁺ = max(0, thrust), and A = πR².
- The induced velocity v_i solves T⁺ = 2ρA v_i (V₀ + v_i). It's computed as
  `v_i = (T⁺ / (ρA)) / (V₀ + sqrt(V₀² + 2T⁺ / (ρA)))`, with v_i = 0 when T⁺ = 0:
  - that's exactly 0 at zero thrust;
  - it doesn't cancel when T⁺ is small next to V₀²;
  - at V₀ = 0 it's sqrt(T / (2ρA)).
- Far aft, the slipstream's increment is 2 v_i. That's the legacy's far-wake speed,
  sqrt(V₀² + 2T⁺/(ρA)) − V₀, which the legacy blends 0.42 of the way toward at the tail and fin.

**Aft of the disk.**
- **Changes approved text.** The approved note says the slipstream contracts "to its far-wake
  value over a stated distance". The proposal instead takes the actuator disk's own law, which
  has no distance to state.
- **The axial increment at ξ aft of the disk,** along its axis, is
  `Δu(ξ) = v_i (1 + ξ / sqrt(R² + ξ²))`. That's the axial velocity on the axis of a
  semi-infinite cylinder of uniform vorticity: the Biot–Savart law on the disk's wake, exact on
  the axis (the lead).
  - It's v_i at the disk and tends to 2 v_i far aft.
  - It's smooth, with no parameter.
- **The slipstream's radius** at ξ comes from continuity through the disk:
  `R_s(ξ) = R sqrt((V₀ + v_i) / (V₀ + Δu(ξ)))`, and R when v_i = 0.
- **The increment is uniform across each station** inside the edge band. That's the model's
  assumption, not the theory's (the lead). A radial profile is left out: it would need a blade
  loading, which the legacy propeller model doesn't have.

**The edge and the share.**
- **The edge.** At a point a distance ρ from the axis, the weight is
  `1 − smoothstep(R_s − b/2, R_s + b/2, ρ)`, with the band b = `edge_band_m`.
- **The share.** A strip's share s is the mean weight at 8 points at the midpoints of 8 equal
  parts of its quarter-chord span segment (fixed points, so the work is bounded).
  - s is 1 for a strip wholly inside R_s − b/2, and 0 wholly outside R_s + b/2, exactly.
- **The onset.** The strip's onset gains `[−s Δu(ξᵢ), 0, 0]`, where ξᵢ is its reference point's
  distance aft of the disk. On the fin that's added after the sideslip factor, which scales only
  the lateral part.
- **The wing** is in it too. The slipstream raises the inner wing's onset, so it raises the
  circulation and, through it, the tail's downwash targets.
  - On the profile, the wing's root sits 0.66 m above the axis, and the static slipstream's
    radius at the wing is about 0.70 m. So only the innermost strips are partly in it.
- **The body element** isn't in it, as in the legacy. Scrubbing drag would need its own source.
- **No swirl** (the review's answer 7). The hub is on y = 0, so the propwash is mirror-symmetric
  and gate 3 holds with thrust.

**The numbers (question 3): accepted as numerical choices (the lead).**
- `edge_band_m` 0.2. It has no source; it's a numerical width. It's about a tenth of the
  diameter, and more than four times the widest strip's sample spacing (0.34 m / 8), so the
  share stays smooth as the edge crosses the samples.
  - The choice is made visible in "Reported": the static full-power tail's mean Δu and the
    elevator's moment per unit command at bands 0.1 and 0.4 beside 0.2 (the lead).
- 8 samples per strip.

### 3. The lags

**The target** at each tail strip is the instantaneous downwash w (body z), and at each fin
strip the sidewash (body y): `scratch.tail_wake` and `scratch.fin_wake` in step 2. Both come from
the wing's solved circulation, through the fixed wing-to-tail and wing-to-fin coefficients, with
the ground's images while they apply. The wing is solved alone, before the tail and fin, and
neither feeds back into it. So **the targets don't depend on the memory** (gate 5, item 5).

**The time constant.** `τᵢ = dᵢ / max(Uᵢ, U_min)` (the lead).
- **dᵢ** is the wing's mean quarter-chord x minus strip i's reference x, along the body x-axis,
  since the wake is fixed to the body.
  - The wing's mean quarter-chord x is the area-weighted mean of the wing strips' reference x.
    On the profile it's 0.12, the straight, unswept quarter chord.
  - `prepare` refuses dᵢ ≤ 0: a receiving strip ahead of the wing.
  - On the profile, dᵢ is 4.33 to 4.42 m on the tail and 3.79 to 4.56 m on the fin.
- **Uᵢ** is the aft-going axial speed of strip i's onset: minus its body-x component.
  - The onset here includes the air-relative datum velocity, ω × r and the strip's own
    `s Δu`, and not the wake term (the instantaneous or lagged downwash or sidewash). So the
    targets and τ still don't depend on the memory.
  - This is the approved text's "local airspeed" (the lead). The datum's speed would be wrong
    in a full-power run-up: the inner tail strips sit in a slipstream of about 2 v_i, where the
    transport time is about 0.2 s, but τ with the datum's speed would be d / U_min, about 0.9 s.
- **U_min** is `minimum_airspeed_mps`, in a new `LagDefinition` (question 3: 5 m/s).
  - It's below every flying speed (the stall is about 25 m/s), so it changes no flying τ.
  - At rest with no thrust it makes the memory decay within about a second (τ up to 0.91 s),
    toward targets that are exactly 0 there.
  - At 40 m/s, τ is about 0.11 s.

**The update.** After each accepted step of length h (the airborne RK4 step, or each accepted
contact substep), from the targets tᵢ and τᵢ at the accepted state:
`lᵢ ← tᵢ + (lᵢ − tᵢ) e`, where `e = exp(−h / τᵢ)`, computed with fdlibm.
- **Changes approved text** (agreed by the lead; marked in m7-strip-aerodynamics.md too). The
  approved note writes `lagged + (target − lagged) exp(−h / τ)`. That reaches the target as
  h → 0 and stays put as h → ∞, the reverse of a lag. The form here is the exact solution of
  τ l' = t − l for a target held over the step, and it's what the note's "advances exactly
  toward its target" means.
- **It's exact for a step change.** n steps of h compose to exp(−nh/τ) within rounding
  (gate 5, item 1).
- **It holds still at its target.** If lᵢ = tᵢ, the update returns tᵢ to the bit, so a settled
  state's memory doesn't drift.
- **When it runs.** RK stages and contact substeps read the memory as it was at the step's
  start and never change it. A rejected or failed step commits nothing. The update is a function
  `advance(&StripAerodynamicsState, &Targets, h) -> StripAerodynamicsState`, and only the
  caller's acceptance stores its result.
  - In contact mode, h is each accepted substep's (the lead, answer 5).
- **Where the targets come from.** `targets(&Prepared, &Input) -> Targets` solves the wing alone
  and runs the wake products. It returns each lag's tᵢ and τᵢ at that state. That's one extra
  wing solve per accepted step (the lead, answer 4: (a)). Step 3 is test-only, so a scripted
  harness calls it. Steps 4 and 5 put it after acceptance.

### 4. The memory

- **The type exists** (step 1): `StripAerodynamicsState { tail_downwash_mps, fin_sidewash_mps }`,
  in surface and strip order, 16 and 8 on the profile.
- **`strips::checked_memory(&StripAerodynamicsDefinition, &StripAerodynamicsState)`** is
  step 1's item 6, added here. It refuses:
  - a tail length that isn't the HorizontalTail surfaces' strip sum;
  - a fin length that isn't the Fin's;
  - any value that isn't finite.
  - `live::checked_memory` still refuses strip memory outright until step 7.
- **The initial memory** is the targets at the initial state, `initial_memory(&Prepared,
  &Input)`. So a trimmed start begins settled, with no transient on the first tick. A start at
  rest with no thrust gets zeros, since with no onset there's no circulation. Step 7's factory
  and trim use it.
- **The mirror**, for gate 3: the left and right half-tails' strips swap, and the fin's sidewash
  is negated.
- **The encoding.** Resume and replay carry the memory as recordings carry state, in serde JSON.
  The workspace builds serde_json with `float_roundtrip`, so an f64 survives exactly. The replay
  gate's extension is step 6's.

### 5. Outputs

The output gains, for diagnostics and the gates:
- each strip's share and Δu;
- the targets (the instantaneous wake values) and each lag's τᵢ;
- the lagged values used;
- v_i and V₀.

## Gates, frozen before step 3's code

### Slice gate 1: legacy unchanged

The corpus digest, the v2 and v3 replays, the factories' bytes and slice 1's gates, on the full
`cargo xtask verify`. Nothing in production calls the strips module (gate P, unchanged: a scratch
grep).

### Slice gate 5: the lags and the memory

On the profile, through `prepare`, `targets`, `advance` and `evaluate`:

1. **The step response is exact.**
   - **Setup:** a state at V 40 m/s, α 4°, β 0, no rotation and thrust 0 (the lead) gives
     targets tᵢ and time constants τᵢ. Start from memory 0, and take n steps of h = 1/120 s at
     that state, for n up to 240.
   - **τᵢ** is within 1e-15 relative of `dᵢ / (V cos α)`: there, every strip's aft-going onset
     speed is the body-x airspeed.
   - **Each lᵢ** is within `1e-13 |tᵢ| + 1e-15` of `tᵢ (1 − exp(−nh/τᵢ))`, with τᵢ as `targets`
     returns it and exp from fdlibm.
   - **One step of 2h** equals two steps of h, within the same bound.
   - **Starting at the target**, one step returns tᵢ to the bit.
2. **At rest, thrust 0** (the lead):
   - the targets are exactly 0.0, ground effect on and off;
   - τᵢ = dᵢ / U_min to the bit;
   - from memory 1, one step gives `exp(−h / τᵢ)` with `τᵢ = dᵢ / U_min`, the code's own
     expression, to the bit, through the same fdlibm call. (Not `exp(−h U_min / dᵢ)`, which can
     round differently, the lead.)
   - **At rest with thrust** (added with the ruling on τ's speed): at the legacy's static
     full-power thrust, each τᵢ is within 1e-15 relative of `dᵢ / max(sᵢ Δuᵢ, U_min)`, with the
     strip's share and Δu as the evaluation reports them.
3. **Nothing is committed but an accepted step's update.**
   - Four RK-stage evaluations at four different states, in `Lagged` mode, then a rejection:
     the memory is equal to the bit.
   - Then an acceptance: the memory equals `advance(memory, targets(accepted), U, h)` to the bit.
   - (The borrow makes the first a compile-time fact. The test is for the harness's use.)
4. **Resume.**
   - **Setup:** 240 accepted steps of a scripted pitch ramp at 40 m/s with thrust 1,600 N (α
     from 0° to 8° at 4°/s).
   - **Then:** the memory, encoded and decoded as JSON after step 120, continues for 120 steps.
   - **Pass:** each later step's output and memory are equal to the bit with the uninterrupted
     run's.
5. **One way.** The targets are equal to the bit under two different memories at the same state.
6. **Step 2 unchanged.**
   - **Setup:** thrust 0, and the memory set to the state's own targets.
   - **Pass:** `Lagged` equals `Instant` to the bit, in force, moment and every strip's record.
   - **Cases:** gate 4's 87 free-air cases, and the same 87 at h/b 0.2 and 0.5.
7. **`checked_memory`.**
   - It refuses a tail of 15 and of 17, a fin of 7 and of 9, and a NaN and an infinity in each.
   - It accepts the profile's 24 zeros.
   - It's mutation-checked once, by deleting each of its three checks.

### Gate W: the propwash

1. **Zero thrust is step 2.**
   - **Setup:** thrust 0, and −500 N.
   - **Pass:** every strip's Δu is exactly 0.0, and the evaluation equals step 2's, in
     `Instant` mode (the lead), to the bit, on gate 4's 87 cases.
2. **Momentum theory.**
   - **Setup:** T in {200, 800, 1600} N and V₀ in {0, 20, 40} m/s, at sea-level standard density.
   - **Pass:**
     - T = 2ρA v_i (V₀ + v_i) within 1e-12 relative;
     - Δu(0) = v_i to the bit;
     - Δu(100R) is within 1e-4 relative of 2 v_i;
     - the flux (V₀ + Δu(ξ)) R_s(ξ)² equals (V₀ + v_i) R² within 1e-12 relative at ξ in
       {0.5, 2, 6.4} m.
3. **The share.**
   - A test strip wholly inside R_s − b/2 has share 1.0 exactly, and wholly outside R_s + b/2
     has 0.0.
   - Moved across the edge in 1 mm steps, its share changes by no more than
     `1.5 × 0.001 / b + 1e-15` per step. That's smoothstep's steepest slope, so the share is
     continuous with a bounded slope.
4. **Symmetry with thrust.**
   - **Setup:** gate 3's mirrored states at thrust 800 N, in `Lagged` mode, each with a mirrored
     memory (the targets of a nearby state).
   - **Pass:** gate 3's bound.
5. **Finiteness.**
   - **Setup:** T from 0 to the legacy's static thrust at 2,700 RPM, V₀ from −20 to 80 m/s
     (clamped at 0), rest, and gate E item 5's rates.
   - **Pass:** every output is finite.
6. **Determinism.** Gate E's repeat, with thrust and memory: equal to the bit.

### Reported, not gated

- **The lag's pitch damping.**
  - **Setup:** a slow α ramp at 40 and 60 m/s, comparing the pitching moment in `Lagged` and
    `Instant` modes.
  - **Reported:** the effective Cm_α̇, beside the textbook estimate −2 a_t η V_H (l_t / c̄)
    dε/dα, from the evaluator's own a_t and dε/dα.
  - This checks the lag's sign and size.
- **The tail in the slipstream, against the legacy.** At full power static, and at 30 m/s:
  - the half-tails' and fin's mean axial speed, beside the legacy's 0.42 blend;
  - the elevator's pitching moment per unit command from 0 to 20 m/s, with and without thrust.
- **The edge band's choice** (the lead). At full power static: the tail's mean Δu and the
  elevator's moment per unit command, at bands 0.1 and 0.4 m beside 0.2.
- **The propwash's own loads** (the lead). At full power static: the lift, drag and pitching
  moment the propwash adds, beside the legacy's, which has none at rest. They change the wheel
  loads in a run-up on the brakes.
- **The cost.** Step 2's cost harness, with thrust and `Lagged` mode, and `targets` timed
  separately.

## The gates as committed (15 December)

Gate 5 and gate W are tests in `crates/vfs-sim/src/strips/gate5.rs` and `gate_w.rs`, committed
before step 3's code. They run once on the code.

**The seam they call** carries no step 3 behavior:
- `Input.thrust_n`; `Downwash::{Instant, Lagged}` with `evaluate_with` and `try_evaluate_with`
  (`evaluate` and `try_evaluate` are `Instant`);
- the outputs: `Output.induced` and `Output.forward` (v_i and V₀), and in `Scratch` each strip's
  `share` and `increment` (Δu) by system, each lag's `tail_tau` and `fin_tau`, and the values
  the tail and fin used, `tail_used` and `fin_used`. They're in the scratch, not in
  `StripRecord`, so step 2's records are unchanged;
- `prepare(d, wing_area, prop_diameter)`, and `Prepared.propwash` and `Prepared.lag`, none for
  a test's strip sets;
- `strips::propwash` (`induced_velocity`, `increment`, `slipstream_radius`, `share`) and
  `strips::lag` (`Targets`, `targets`, `try_targets`, `advance`, `initial_memory`,
  `checked_memory`);
- `Legacy::static_thrust`, the legacy evaluator's thrust at 2,700 RPM at rest, for gate 5
  item 2 and gate W item 5.

In this commit the propwash functions return NaN, the targets and initial memory are NaN, the
update leaves the memory as it was, `checked_memory` accepts everything, and the lagged mode
reads a NaN wake. So every gate fails by design except W item 1, which holds on step 2's code by
construction.

**Where the tests choose what the text leaves open:**
- **Signatures.** `targets` and `initial_memory` also take the `Settings` and the `Scratch`, as
  `evaluate` does. Item 3's `advance(memory, targets(accepted), U, h)` has no U: the signature is
  `advance(memory, targets, h)`.
- **The formulation.** Every gate runs B as proposed. Gate 5 item 6 and gate W items 1, 4, 5 and
  6 run D at ω 0.2 as well, as gates 3 and E do.
- **Gate 5 item 2.** The ground is level, the wing's mean point at h/b 0.2. The static thrust's
  sᵢ and Δuᵢ are the ones an `Instant` evaluation at the same input reports.
- **Item 4.** Step k's state is α = 4°/s × k h, pitching at 4°/s. Each step evaluates in
  `Lagged` mode at its state with the memory before it, then accepts with `targets` at that
  state. The resumed half starts from a fresh `prepare` and scratch.
- **Item 5.** At α 6°, β 3°, q 0.1 rad/s and 1,600 N, ground on and off: the targets a `Lagged`
  evaluation reports, and `targets` called after it in the same scratch, under memories of 0
  and of (3, −2) m/s, against `targets` from a fresh scratch.
- **Item 7.** The NaN and the infinity are put at tail strip 5 and fin strip 3.
- **Gate W item 1.** The pin is the digest of step 2's outputs (force, moment, warning, every
  record, the wake values) on the 87 cases, B then D. It was computed on d8786cc, before this
  commit, and is the same on this commit's `Instant` mode.
- **Item 3.** The disk is the profile's, R_s 0.9 m, b 0.2 m. A spanwise strip 0.34 m wide and an
  upright one 0.25 m tall, 6.0 m behind the disk, are moved 1 m across the edge in 1 mm steps.
- **Item 4.** The nearby state is the case's at α 1° more, both at 800 N; at gate 3's three
  counts, on all 93 of its cases.
- **Item 5.** Thrust 0, ¼, ½, ¾ and 1 of the static thrust; the body-x speed −20, −10, −5, 0,
  5, 10, 20, 40, 60 and 80 m/s; gate E's 13 rates as Ω̂, with Ω = Ω̂ × 2 max(|u|, 5) / b. Each
  state's targets, and its `Instant` and `Lagged` evaluations at those targets. A
  fail-closed result counts as a failure.
- **Item 6.** Gate E's repeat at 800 N, with the memory at the targets of the same point moved
  1 m/s in v and w, and at 1,600 N between.

**The profile's pin moves.** The profile gains the propwash (hub (1.865, 0, −0.02), band 0.2)
and the lag (U_min 5) with their provenance entries. Gate 4's pin moves from bb38e19f… to
e5f4b2eb…. The fixtures' test definitions get a hub at (2, 0, 0) and the same band and U_min.

**Found while building the seam, not step 3's:** `m7_strip`'s
`gate_3_on_the_wind_model_the_group_is_refused_by_every_entry_point_that_builds_a_state` fails
on d8786cc, before this commit. It's the tripwire its comment describes ("when 7b admits its
trim, this fails here"): `SimulationEngine::new` on the wind factory itself now returns
`TrimFailed { residual: 1.12 }` at the parked start, not "flight model evaluator unavailable".
It's left for the lead: whether the factory should trim there is slice 3's question.

## Not in step 3

- Swirl (answer 7).
- The integrator's calls to `targets` and `advance` (steps 4 and 5).
- The replay gate's extension (step 6).
- Admission and the factory's initial memory (step 7).
- `strips::checked_definition`: step 3a, next (the lead, answer 1).

## Step 3a: `strips::checked_definition` (the lead, answer 1)

Its own step, after step 3 and before step 4. It's step 1's item 3 refusal list, as Antigravity's
catches amended it, plus the new fields' bounds (the lead):
- the hub's coordinates are finite;
- `0 < edge_band_m ≤ R / √2`, so `R_s − b/2` stays above 0. R_s ≥ R / √2 always, since
  Δu ≤ 2 v_i and V₀ ≥ 0;
- `minimum_airspeed_mps` is finite and > 0;
- each dᵢ > 0, checked there as well as in `prepare`.

Its gate is step 1's gate 5: one refusal test per check, each an edit of the profile, and each
mutation-checked once. The profile itself is accepted (gate 4's first clause). A short plan with
the check list, written down before the code, comes with it.

## The lead's answers (15 December, 00:06 UTC)

- **Approved,** with the rulings folded in above.
- **The two changes to approved text,** the lag and the contraction: both agreed. The lag is
  marked in m7-strip-aerodynamics.md too. The contraction's law is "exact on the axis"; its
  uniformity across a station is the model's assumption.
- **τ's speed:** the approved text's local airspeed, the strip's own aft-going onset speed
  without the wake term, not the datum's.
- **Answers:**
  1. `checked_definition` is step 3a, with the new fields' bounds. Step 1's third commit never
     landed, and the lead's review of step 1 didn't catch it either.
  2. The hub: (b), +1.865, marked as a change in m7-strip-profile.md. The drawn propeller stays
     at +2.2.
  3. The numbers are accepted as numerical choices. The band's effect is reported at 0.1 and
     0.4 beside 0.2.
  4. The targets' cost: (a).
  5. Contact mode: each accepted substep's h.
- **Gates' wording:** gate 5 items 1 and 2 state thrust 0, and item 2's expected value is the
  code's own expression. Gate W item 1 names `Instant` mode.
- **Reported, one more:** the propwash's lift, drag and pitching moment at full-power static.
- **The order:** fold this, freeze the gates as tests, code step 3, then step 3a. The code goes
  to Antigravity when it's back.

## The questions, as asked

1. **Step 1's missing validation.**
   - Step 3 adds `checked_memory`, which it needs.
   - Should `checked_definition` be a short step of its own before step 4, with step 1's refusal
     list and its own tests, and with the new fields' bounds added?
   - Or should it come with step 3?
   - I'd take its own step: it's a long list, and step 3's gates don't need it.
2. **The hub's x.**
   - The profile names the loft's hub, x +2.2. But the profile placed the loft's wing at the
     legacy x, +0.12 where the loft has +0.455.
   - (a) Keep +2.2, as approved: the hub is 2.08 m ahead of the wing's quarter chord.
   - (b) Move it with the wing, to +1.865: 1.745 m ahead, the loft's own distance.
   - The share hardly changes. Δu at the wing is 1.907 v_i under (a) and 1.875 v_i under (b).
   - I'd take (b): the slipstream's geometry relative to the wing is what the loft knows.
3. **The numbers without a source:** `edge_band_m` 0.2, 8 samples per strip, and U_min 5 m/s.
4. **The targets' cost.**
   - (a) A dedicated `targets` call after each accepted step: one extra wing solve.
   - (b) Reusing the next step's first stage, which solves the wing at the same state.
   - (b) is cheaper, but it ties the update to the integrator's stage order.
   - I'd take (a), with the cost reported, and (b) only if step 6's cost measurement needs it.
5. **Where the advance's h comes from in contact mode:** each accepted substep, as the approved
   text says, rather than the whole tick.
