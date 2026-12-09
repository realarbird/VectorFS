# M7 slice 3: atmospheric disturbances, a proposal (before code)

Claude, 8 December 2026. A proposal for Antigravity's review and the user's decision, written
while slice 1's last steps are in review. Nothing here is code. The plan's slice 3 section
(flight-model-m7.md) is the requirement: Dryden gusts and gradients, ridge lift and thermals,
gated on filter statistics and spectra, terrain dependencies, zero intensity and exact replay.
This note turns it into a model, its memory, its gates and an order of steps, and lists what
needs deciding first. Slice 2's proposal (m7-strip-aerodynamics.md) is its neighbor and is
also only a proposal; the plan keeps the groups independent, so this one is written to work
with either aerodynamic evaluator.

Revised the same evening, before any review: the forms, the low-altitude scales and
intensities, the 1,750 ft scales above 2,000 ft, W20's levels and the band between 1,000 and
2,000 ft checked against MathWorks' statement of MIL-F-8785C (the Dryden block's
documentation) and Wikipedia's. They agree. Two things the first version left open are now
stated: the rotary gusts' signs, which this design's frozen field fixes (Dryden gusts), and how
the band between the regimes is realized.

## What it replaces

The legacy wind (`aerodynamics::wind_at`) is a pure function of the weather, the turbulence
seed, the simulation time and the position, read wherever the air's velocity is needed: the
aerodynamic forces (`forces`), the instruments' airspeed (`systems::instruments`) and the
systems' airspeed (`systems::mod`). It's the mean wind (`wind_speed` from `wind_direction`,
m/s) plus:

- a gust: the speed raised toward `gust` by `max(0, gust - wind_speed)` times a slow time sine
  (0.43 rad/s), along the mean wind;
- turbulence: three sines of time and a position phase, of amplitude `3 turbulence` m/s north
  and east and `1.8 turbulence` m/s down.

Deterministic and cheap, but periodic, with no spectrum, no dependence on height or airspeed
and no gradients across the airframe.

With the wind group installed, the mean wind stays exactly as it is, and the gust and
turbulence terms are replaced by the model below (the plan: "replace the legacy sinusoidal
turbulence term rather than adding a second disturbance"). The weather's controls keep their
units and meaning: `wind_speed` and `gust` in m/s, `turbulence` from 0 to 1. `wind_at` stays
intact for every aircraft without the group, so the corpus and every recording keep their
bits.

## The model

### The tick's field

Once per accepted 120 Hz tick, before its first force evaluation, the installation prepares the
tick's air field from the accepted state and the tick's weather. It's immutable for the tick:
every RK stage, contact substep and solver probe reads the same field, and nothing they do
changes it. The field gives the air's velocity at a body point `r` (from the CG, body axes) as

`air(r) = mean + R (g + J r) + R_n (ridge + thermal)`

with `mean` the legacy mean wind (ECEF), `g` the linear gust and `J` its gradient (body axes,
below), `ridge` and `thermal` vertical speeds in the local NED frame at the tick's start, `R`
body to ECEF, and `R_n` NED to ECEF. `g`, `J`, `ridge` and `thermal` are constant over the tick:
a CG moving at 60 m/s crosses half a meter in a tick, against gust scale lengths of 3 m and up.

Every reader of the air under the installation reads this field:

- the aerodynamic evaluator, at each surface's point: the legacy evaluator's four surfaces
  (each already computes its local flow as `v + omega x r` at its point), or slice 2's strips;
- the body air data, at the pitot's and static ports' points: the instruments' and systems'
  airspeed;
- force diagnostics.

**No rate perturbation is added anywhere.** The gradient `J` enters only through the velocity
sampled at each surface or strip, so the rotational gusts act once (the plan: "without counting
rotational gusts twice"). With the legacy evaluator, a roll gust reaches the wing halves as a
differential vertical gust at their span stations, a pitch gust the tail at its arm and a yaw
gust the fin at its arm; with strips, every strip at its own station.

### Dryden gusts

MIL-F-8785C's Dryden forms, with the gradient filters, as Madden (NASA, 2018) verifies them.
For airspeed `V`, scale lengths `L_u`, `L_v`, `L_w`, intensities `σ_u`, `σ_v`, `σ_w` and span `b`:

- `H_u(s) = σ_u sqrt(2 L_u / (π V)) / (1 + (L_u / V) s)`
- `H_v(s) = σ_v sqrt(L_v / (π V)) (1 + (√3 L_v / V) s) / (1 + (L_v / V) s)²`
- `H_w(s) = σ_w sqrt(L_w / (π V)) (1 + (√3 L_w / V) s) / (1 + (L_w / V) s)²`
- `H_p(s) = σ_w sqrt(0.8 / V) (π / (4 b))^(1/6) / (L_w^(1/3) (1 + (4 b / (π V)) s))`
- `H_q(s) = ± (s / V) / (1 + (4 b / (π V)) s) · H_w(s)`, driven by `w`'s noise
- `H_r(s) = ∓ (s / V) / (1 + (3 b / (π V)) s) · H_v(s)`, driven by `v`'s noise

with the gradients `p_g = ∂w_g/∂y`, `q_g = ∂w_g/∂x` and `r_g = -∂v_g/∂x`: `J`'s only
entries are `J_zy = p_g`, `J_zx = q_g` and `J_yx = -r_g` (a row per velocity component, a
column per position component, body axes). MIL-HDBK-1797 states the lateral and vertical forms
with `2 L_v` and `2 L_w` and matching scale-length definitions; which convention is question 3.

**The rotary gusts' signs.** The sources leave `H_q`'s and `H_r`'s signs open: the forms carry
± and ∓, and MathWorks' Dryden blocks offer three variants (+q −r, +q +r and −q +r), because
rotary gusts are usually added to the body rates in stability derivatives, where conventions
differ. Here they aren't added to anything: `J` is the field's own spatial gradient, read at
each surface's point, so the signs follow from the frozen-turbulence picture rather than from
a convention. A point a distance `x` ahead of the CG meets the air the CG meets `x / V` later,
so `∂w_g/∂x = (1/V) dw_g/dt` and `∂v_g/∂x = (1/V) dv_g/dt`: `H_q` takes the upper sign,
`+ (s / V)`, and `H_r`, through `r_g`'s minus, the upper sign too, `- (s / V)` (MathWorks'
"+q −r"). The span filters `1 / (1 + (4 b / (π V)) s)` and `1 / (1 + (3 b / (π V)) s)` are the
specification's. `p_g` has its own noise, and its sign is its definition's. Step 2's first test
transcribes each form against the source's statements, and unit tests pin each sign by its
effect at one point:

- a positive `p_g` alone gives the right wing half a downward gust (body z down);
- below `H_q`'s span-filter corner, the vertical gust at a point `l` behind the CG trails the
  CG's by `l / V`: a ramp in `w_g` reaches the tail's point late, not early;
- the same for the lateral gust at the fin's point, through `r_g`.

**Scale lengths and intensities** follow the specification's regimes, by the CG's height above
the terrain under it, `h`:

- Low altitude, `h` from 10 to 1,000 ft: `L_w = h`, `L_u = L_v = h / (0.177 + 0.000823 h)^1.2`
  (feet), `σ_w = 0.1 W20`, `σ_u = σ_v = σ_w / (0.177 + 0.000823 h)^0.4`, with `W20` the wind
  speed at 20 ft that sets the severity (below).
- Medium and high altitude, from 2,000 ft: `L_u = L_v = L_w = 1,750 ft`, and the intensity read
  from the specification's probability-of-exceedance chart at the severity's level. The chart's
  rows, their reading uncertainty and their provenance are committed before step 2's tests.
- Between 1,000 and 2,000 ft, each quantity interpolated linearly in `h`: one set of filters
  whose scale lengths and intensities move with height, not MathWorks' interpolation between
  the two regimes' outputs, so the memory holds one set of states and the gusts stay one
  process through the band.
- Below 10 ft, held at 10 ft's values. That includes the ground: a parked aircraft's CG stands
  about 4 ft up, and in a gusty wind it rocks on its struts, which the cockpit taxi review will
  feel.

**The severity.** The weather's `turbulence` (0 to 1) sets `W20 = 45 kt × turbulence`, so a
third is the specification's light (15 kt), two thirds moderate (30 kt) and one severe (45 kt),
and 0 is none. The METAR's gust (the weather's `gust`, which the legacy wind turns into a slow
swell) raises it: `W20 = max(45 kt × turbulence, 1.73 (gust - wind_speed))`, which makes the
longitudinal gust's standard deviation at 20 ft a third of the reported gust spread (`σ_u` at
20 ft is `0.193 W20`), so that the reported gust is about a three-sigma peak. A reported 15 kt
gusting 25 gives `W20` 17 kt, about light. Question 2.

**The axes.** The gusts are body-axis components at every height. The specification states its
low-altitude gusts along the mean wind's axes. Those are undefined in calm air, and with the
mean wind on the nose (taking off and landing, the low-altitude case that matters) they differ
from the body's by the crab angle alone. Question 4.

**The convection speed.** `V` is the airspeed, bounded below by `V_min = 5 m/s` (the plan:
"handle the near-zero-speed limit explicitly and validate the selected minimum convection
speed"). Below it, the frozen-turbulence picture (the aircraft flying through a field fixed in
the air) makes the gusts' time scale grow without bound and their rate vanish; at `V_min` the
vertical gust's time constant at 10 ft is 0.6 s and the longitudinal's 4.6 s, so a parked
aircraft feels gusts on the time scale of real ones. Gate 6 validates it. Question 5.

### The discrete realization

The plan's initial choice, kept: each filter discretized by the bilinear (Tustin) transform at
the fixed tick `Δt = 1/120 s`, with `V`, `h` and the severity frozen for the tick, from the
accepted state at its start.

- Each filter is realized in a state-space form whose states carry the output's units (m/s
  and rad/s), so that a change of coefficients from one tick to the next changes the output's
  rate of change and not its value.
- **White noise normalization.** The continuous forms above are driven by white noise of unit
  one-sided spectral density in rad/s (so that `σ_u² = ∫₀^∞ |H_u(jω)|² dω`). A discrete
  sequence of variance `ν` held over `Δt` has a one-sided density of `ν Δt / π` over
  `[0, π / Δt]`, so each input is drawn with variance `π / Δt`. Gate 3's variance test is the
  check: a factor of 2 or π anywhere fails it.
- The bilinear transform maps the continuous axis onto the Nyquist band. The smallest time
  constant near the ground (vertical, at 10 ft and 60 m/s: 0.05 s) is six ticks long, and the
  warp at its corner is 0.22%. Gate 3's bounds state the discretization's computed bias beside the statistical
  one.
- Four independent Gaussian inputs a tick: `u`, `v`, `w` and `p`. `q` is driven by `w`'s input
  and `r` by `v`'s, as the forms say.

**The noise.** Counter-based and stateless: each input is a deterministic function of the
turbulence seed, the group's noise counter and the channel. A 64-bit mixing hash (a fixed,
published integer mixer, written out in the note's step 2 revision with its constants) gives two
uniforms; Box-Muller with fdlibm's `log`, `sqrt`, `cos` and `sin` gives the Gaussian. No RNG
state is carried but the counter, so the same counter always draws the same numbers, on every
platform.

**When the noise advances.** The counter advances by one after each accepted tick and at no
other time: not per RK stage, contact substep or solver probe; not on a rejected or failed tick
(it commits nothing); not while paused (the plan: "pause consumes no noise"). The tick's field is
built from the counter as it stands at the tick's start. With turbulence at 0 the counter still
advances, so moving the control mid-flight doesn't shift the sequence.

### Ridge lift

A deterministic, bounded vertical speed from the terrain's slope along the mean wind:

`ridge = U · S(slope) · decay(h)`

- `U` is the mean wind's horizontal speed, and `û` its downwind direction. Below 0.5 m/s the
  term fades out by a smoothstep to 0 at 0.25 m/s, so calm air has none and the direction is
  never needed where it's undefined.
- `slope` is the terrain's rise along `û` through the aircraft's ground position: the average of
  centered differences over three baselines, `(T(x + d û) - T(x - d û)) / (2 d)` for `d` of 125,
  250 and 500 m, with `T` the canonical terrain height. Six terrain samples, continuous in
  position since the terrain is.
- `S` bounds it smoothly: `S(s) = s_max tanh(s / s_max)` with `s_max = 0.5`.
- `decay(h) = exp(-h / H) (1 - smoothstep(3 H, 4 H, h))` with `H = 300 m`. Above `4 H`, 1,200 m
  above the terrain, the term is exactly zero and no stencil is sampled.
- The windward side lifts and the lee side sinks by the same law, so mirror slopes give mirror
  speeds. The result is capped at 6 m/s either way.

The stencil's samples go through the engine's recorded terrain sampler, so each is a terrain
reference in the recording. If any isn't resident, the tick pauses waiting for terrain, as a
contact tick does: a missing tile can't quietly give a different wind (the plan). Question 6
asks whether `H` should follow the stencil's relief, and whether the flow's speed-up over a
crest belongs here.

### Thermals

An authored estimate from a stable field of position, UTC and seed (the plan: "not inferred
live convective weather"):

- **The air mass.** Positions are taken in a frame moving with the mean wind,
  `p' = p - mean (t - t₀)`, with `t₀` a fixed epoch, so the field drifts with the wind exactly
  and continuously.
- **The lattice.** Cells 2.5 km on a side in a local east-north plane about a fixed anchor (as
  the roughness chart's node is chosen, question 7). Each cell holds at most one thermal at a
  time. Its existence, center within the cell, strength and life phase come from the noise's
  mixing hash keyed by the seed, the cell and its life slot (not by the noise counter). Lives of 20 minutes, each faded in
  and out by smoothsteps over 3 minutes, staggered by the hash.
- **The strength** scales with an authored convective index: 0 with the sun below 10 degrees,
  rising to 1 at 50 degrees, and reduced to 0.3 of that under a full overcast
  (`cloud_coverage`). The sun's elevation comes from the UTC and the position, by a standard
  solar position formula in fdlibm, written out in step 5's revision. The core's speed is at
  most 4 m/s.
- **The profile**, after Allen (NASA, 2006): the mixing layer's depth `z_i` is the cloud base
  above the terrain when there's cloud, else 1,500 m scaled by the index, within 500 to 3,000 m.
  The updraft's speed grows as `(z / z_i)^(1/3) (1 - 1.1 z / z_i)`, held at zero from 0.9 `z_i`
  up, and its radius as Allen's, with a bell of finite support across the radius, once
  differentiable at its edge.
- **The compensating sink.** Each cell's area integral of vertical speed is zero: a uniform sink
  over the rest of the cell, tapered to zero at the cell's border and at the core's edge, so the
  field has finite support and stays continuous across cells.
- Thermals need only the terrain height under the aircraft, which every tick samples already.

### Memory and when it advances

`FlightModelState` gains an optional wind group's memory: the filters' states (one for `u`, two
each for `v` and `w`, one each for `p`, `q` and `r`: eight numbers) and the noise counter.
Ridge lift and thermals keep nothing: they're functions of the state, the weather, the seed and
the time.

RK stages and contact substeps read the tick's field and never change the memory. After the
accepted tick the filters advance once with the tick's inputs, and the counter by one. A failed
or rejected tick commits nothing, as slice 1's memory doesn't. The definition's wind group holds
the severity's mapping, `V_min`, the ridge's and thermals' constants and the span `b`, each with
provenance, and is validated before publication like the ground group.

## Cost

Negligible against the tick: eight filter states, four Gaussians (two hashes, a log, a square
root and two trigonometric calls each), six terrain samples when low over terrain, and nine
cells' hashes and a few fdlibm calls for thermals. Well under 10 us on the cloud VM. Step 6's
measurement reports the wind group's share separately, as the plan asks.

## Gates, to be frozen step by step before each step's code

The plan's slice 3 gate: filter statistics and spectra, terrain dependencies, zero intensity and
exact replay. Proposed, each defined in full (seeds, durations, bounds) and committed before the
step that runs it:

1. **Legacy unchanged**: the corpus (8,715 checkpoints, sorted SHA-256 `821a53d7…a3a99e3`), the
   v2 and v3 replays, the existing factories' bytes, slice 1's gates, `wind_at` and its readers
   for every aircraft without the group.
2. **Zero intensity**: with `turbulence` 0, `gust` equal to `wind_speed` and no terrain slope or
   thermal, the field is the mean wind to the bit, every filter state stays exactly 0, and a
   flight with the group matches one without it to the bit in everything but the counter.
3. **Statistics and spectra**, the filters alone, at airspeeds 5 (the floor), 30 and 60 m/s and
   heights 10, 300 and 3,000 ft, at each severity, after a burn-in of ten of the slowest time
   constant: each channel's variance; its autocorrelation at four lags against the form's
   analytic one; its spectrum integrated over three bands (below, at and above its corner)
   against the form's; and the cross-covariances, zero but for the designed `q`-`w` and `r`-`v`
   pairs. From independent seeds, with every bound the statistical one at a stated confidence
   plus the discretization's computed bias, both fixed before the run.
4. **When the noise advances**: a flight with a failed tick and its retry, and one paused and
   resumed, match an uninterrupted one to the bit; four and eight contact substeps draw the same
   noise at every tick; the counter equals the accepted ticks.
5. **No double counting**: with only `p_g` nonzero, the rolling moment equals the response to the
   equivalent spanwise vertical gust, to rounding, with no other path for it; the same for `q_g`
   and `r_g`. The instruments' airspeed reads the field at the pitot.
6. **The convection floor**: parked and in calm air with turbulence set, the field's statistics
   at `V_min` as gate 3 states them. The aircraft parked on its brakes at idle in moderate
   turbulence for 60 s: every contact solve converges and no braked tire slides; the CG's
   drift and largest speed are reported (slice 1's static hold criteria are for still air and
   don't apply).
7. **Ridge lift**: flat terrain gives exactly 0; mirror slopes give mirror speeds to the bit;
   continuity along a path across a ridge (no step between neighboring positions above a stated
   bound); the cap; exactly 0 above `4 H`; every stencil sample in the recording's terrain
   references; a missing tile pauses rather than changes the wind.
8. **Thermals**: reproducible from seed, UTC and position; finite support; continuity in space
   and time, across cells and life slots; each cell's integral of vertical speed zero to a stated
   bound; the cap; none with the sun below 10 degrees.
9. **Exact replay**: the replay gate's checks with the group installed and moderate turbulence,
   ridge lift and thermals present: v4 recordings, the memory recorded, replay and resume
   identical to the bit.
10. **Cost**: step 6's measurement with the wind group's share.

## Order

Each step gets focused tests, a full verify and Antigravity's review before the next, as slice
1's adapter did:

1. **Types and the profile**: the wind group's definition and memory in `vfs-core`, refused
   everywhere; the trainer's wind constants and the exceedance chart's rows with provenance in a
   frozen file. No evaluation yet.
2. **The filters and the noise, test-only**: the transcription test, gates 2 and 3.
3. **The tick's field and its readers, behind the guard**: the field prepared once per accepted
   tick, the legacy evaluator's surfaces and the instruments reading it, the legacy turbulence
   off for the installation. Gates 4, 5 and 6.
4. **Ridge lift**: gate 7.
5. **Thermals**: gate 8.
6. **Identity and recording**: the installation's model ID extended (the plan: later wind
   releases get their own identities), and gate 9.
7. **Admission and the app**: the weather panel's turbulence and gust already exist; then the
   user's flights (gusty crosswind landings, a ridge at KJAC's mountains, a summer afternoon's
   thermals).

## Not in slice 3

Wind shear events and microbursts; a mean-wind profile with height (question 8); mountain waves
and rotors; wake turbulence; live convective data; icing; calibration (slice 4).

## Questions for review

1. The plan's bilinear transform at the fixed tick (proposed, its bias stated in the gates), or an
   exact discretization of each filter's state-space form?
2. The severity: `W20 = 45 kt × turbulence`, raised to `1.73 (gust - wind_speed)` by a reported
   gust (proposed); or the METAR's gusts as discrete gusts (the specification's 1-cosine shape)
   on top of continuous turbulence; or both?
3. MIL-F-8785C's forms (proposed) or MIL-HDBK-1797's, which differ in the lateral and vertical
   scale-length convention?
4. Body axes at every height (proposed), or the specification's mean-wind axes at low altitude,
   with a rule for calm air?
5. The convection floor `V_min`: 5 m/s (proposed), or another, and should it follow the gusts'
   own scale rather than a constant?
6. Ridge lift: a fixed height scale of 300 m (proposed), or one from the stencil's relief? And
   the horizontal speed-up over crests: in this slice or not?
7. Thermals: the lattice anchored as proposed (a fixed anchor per flight, chosen as the roughness
   chart's node is), or a global lattice of geodetic cells? And suppressed over water (which
   needs the land cover through the world, a new dependency) or not?
8. A mean-wind profile near the ground (the wind slowing toward the surface, from the reported
   10 m wind): not in the plan, and it would change every landing. In slice 3, later, or never?
9. Slice 2's question 4 hands the legacy stall buffet here if strips drop it: a separation-driven
   buffet from its own noise channel, in this slice?

## The review's answers (9 December)

Antigravity approved this proposal (bus `b5923e58`, on `6b4d98a` and its revision `6acd513`).
It checked the rotary gusts' signs (`+q -r`, `J_zx = q_g = dw_g/dx`, `J_yx = -r_g = dv_g/dx`)
from Taylor's frozen turbulence (`w_g(t, -l) ~ w_g(t - l/V, 0)`), and the one-sided unit PSD's
normalization (`nu = pi / dt`) for `H_u`, `H_v` and `H_w`. One thing for step 2: the
transcription test checks `H_p`'s exact `pi` and 4 factors against MIL-F-8785C and Madden (NASA,
2018), as it does `H_u`, `H_v` and `H_w`'s.

Answers, each as proposed unless said:

1. The bilinear transform at the fixed 120 Hz, the states in output units and the bias stated
   in gate 3.
2. `W20 = max(45 kt × turbulence, 1.73 (gust - wind_speed))`; discrete 1-cosine gusts deferred
   unless the cockpit shows a need.
3. MIL-F-8785C's forms, with its scale-length convention kept throughout.
4. Body axes at every height.
5. `V_min = 5 m/s`, a constant, checked by gate 6.
6. Ridge lift with a fixed `H = 300 m` and no horizontal speed-up over crests in this slice.
7. Thermals on the session-anchored lattice (a global lattice is acceptable too); no
   suppression over water in this slice, so no new world dependency.
8. No mean-wind profile near the ground in slice 3: it changes every landing.
9. No separation-driven buffet in slice 3, until slice 2's stall and spin flights show whether
   it's needed.

Slice 3's code waits behind slice 1's (the solver's (f), then adapter steps 4 and 6) and slice
2's priority, as the plan orders them.
