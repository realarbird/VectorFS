# M7 slice 2: strip aerodynamics, a proposal (before code)

Claude, 8 December 2026. A proposal for Antigravity's review and the user's decision, written
while slice 1's last steps are in review. Nothing here is code, and slice 2's code waits for
slice 1's gate ("Boundary and order" in flight-model-m7.md: static hold, overload, braking,
steering, materials, replay, legacy bits and the user's cockpit taxi review). The plan's slice 2
section is the requirement; this note turns it into a model, its memory, its gates and an
order of steps, and lists what needs deciding first.

## What it replaces

The legacy evaluator (`aerodynamics::forces`) builds the airframe's aerodynamic force from four
authored surfaces (two wing halves, the horizontal tail and the fin), each a whole-surface lift
curve at one point, plus:

- three body terms: a drag area of 0.19 m², a side force of 0.9 q sin β and a normal force of
  0.5 q sin α;
- a wing pitching moment;
- a stall buffet, a pitching moment varying with a time sine;
- the propwash, as a blend of the tail's and fin's axial speed toward the slipstream's;
- a downwash of 0.38 α at the tail, at any speed.

With the strip group installed, all of the airframe's aerodynamics come from the strips and an
explicit body element. No whole-wing force, wing moment, body term or downwash of the legacy
evaluator stays enabled beside them (the plan: "no duplicate authored whole-wing force remains
enabled").

What stays as it is:

- the fixed-pitch propeller's thrust, torque and RPM model, and its gyroscopic moment;
- M3's engine, systems and electrics;
- the ground group's contact (slice 1).

The legacy evaluator stays intact for every aircraft without the group.

## The model

### Geometry

Each lifting surface (two wing halves, two horizontal half-tails, the fin) is defined by its
leading edge's root and tip points in the body frame, its root and tip chords, its twist (the
incidence at root and tip, linear between), its section polar, its strip count (16 per wing
half, 8 per half-tail, 8 on the fin; 12 and 32 per wing half for the convergence gate), and
its control's span extent and chord fraction. Strips are equal in span, in definition order,
each with a stable ID; that order fixes every accumulation.

A strip's reference point is its quarter chord at mid-span. Its axes are chordwise, normal and
spanwise, from the surface's plane and the strip's twist. Validation refuses:

- wing halves whose areas don't sum to the aircraft's `wing_area` (within a stated rounding);
- a strip outside its surface, or a control extent outside its surface;
- a non-finite or unbounded table;
- polars that aren't full-angle;
- a wing half that doesn't mirror the other across the body's xz-plane, to the bit.

### Section polars

Tables of cl, cd and cm against the angle of attack over the full circle, at a stated Reynolds
number, interpolated linearly in fixed order. Each table carries provenance as the ground
group's materials do:

- The wing: NACA 2412, a common section for this class of trainer. Attached flow from Abbott
  and von Doenhoff's *Theory of Wing Sections* at the Reynolds number nearest the trainer's
  (about 3 to 6 million at 30 to 60 m/s on a 1.49 m chord).
- The tail and fin: a symmetric NACA four-digit section, settled with its provenance in step
  1.
- Beyond stall: extended to 180 degrees by the Viterna-Corrigan method (NASA CP-2230, 1982), a
  published flat-plate-limit extension. There is no authored curve without a source.

The legacy surfaces' coefficients are initial estimates and aren't carried over.

Controls change a strip's section where the control spans it. The effective angle is the
deflection times thin-airfoil flap theory's effectiveness for the control's chord fraction
(Glauert), with a stated reduction at large deflections. The flaps also raise cl_max by a
stated increment. Each value carries its provenance, and none is fitted before slice 4.

### Local flow

At every strip and every force evaluation, the strip's air velocity is, in the body frame:

- the aircraft's air-relative velocity (the wind removed, as now);
- plus ω × r for the strip's point;
- plus the propwash, where the strip is in the slipstream;
- plus the velocity induced by the lifting line (below);
- at the tail and fin, plus the lagged downwash and sidewash (below);
- slice 3's gust field, zero until then.

That velocity, projected into the strip's chordwise-normal plane, gives the strip's angle of
attack and dynamic pressure. The spanwise component is dropped (no sweep correction; the
trainer's surfaces are nearly unswept). Section lift, drag and pitching moment act at the
strip's point and sum into the body force and moment in strip order.

### The lifting line

The finite-span induced velocity comes from a discrete nonlinear lifting line (Phillips and
Snyder, "Modern adaptation of Prandtl's classic lifting-line theory", J. Aircraft 37(4), 2000).
Each wing and horizontal-tail strip carries a horseshoe vortex: bound along its quarter chord,
trailing legs aft along the body's x-axis. Each strip's circulation must give, through the
induced velocity at its point, the section lift its polar gives at that angle. That couples the
strips across the span, so the induced drag and the lift's span loading come out of the solve,
not from an aspect-ratio correction on top of a 2-D slope (the plan's warning).

- **The wake fixed to the body.** The influence coefficients depend only on the geometry, so
  they are computed once per definition. A freestream-aligned wake would recompute them every
  evaluation (question 1).
- **A bounded solve.** The linear (attached) problem solved directly with a factorization fixed
  per definition, then a fixed number of damped fixed-point iterations on the full polar. No
  iteration count depends on the data, so the work is bounded and the result deterministic.
  The final iterate's residual is a diagnostic, and a gate bounds it across the envelope.
- **Beyond stall** the coupled problem can have several solutions, and fixed-point iteration
  on a falling lift curve can oscillate. That's where this proposal is least sure (question 2).
  The options are the same bounded iteration with stronger damping, or freezing the induced
  angle at the strip's last attached solution beyond stall, as decoupled strip methods do.
  Slice 1's solver finding (`caf6c1ec`, an ill-posed contact problem) is a reason to ask now.

**Ground effect** by image vortices: the horseshoes mirrored in the ground plane under the
aircraft, their influence added within a stated height. The image's coefficients depend on the
height and attitude, so they're computed per evaluation while it applies (question 3).

### Propwash

The slipstream's axial velocity from momentum theory on the actual thrust and the disk's area,
contracting downstream to its far-wake value over a stated distance. A strip is in it by the
share of its span inside the slipstream's circle at the strip's station, blended smoothly over a
band at the edge so the force is continuous. Swirl, the slipstream's rotation (the trainer's
left-turning tendency at high power and low speed), is question 7.

### Downwash, sidewash and their lag

The wing's trailing vortices induce a downwash at each horizontal-tail strip and a sidewash at
each fin strip. With the body-fixed wake, those come from the solved circulation through
coefficients fixed per definition. The tail feels them late, by the time the flow takes to
travel from the wing (the plan's "explicit convective lag states per receiving tail strip").
Each tail and fin strip has one lag state, and the evaluation uses the lagged values.

At rest the wing has no circulation, so there is no downwash: the reason the ground branch
fades the legacy downwash at rest (`evaluate_forces_faded_downwash`) goes away.

### Memory and when it advances

`FlightModelState` gains an optional strip group's memory: the lagged downwash of each
horizontal-tail strip and the lagged sidewash of each fin strip, 24 numbers for the trainer.
Nothing else: no separation hysteresis in the first release (question 5), no circulation
carried between evaluations (each solve starts from the linear solution), no cache.

RK stages and contact substeps read the memory as it was at the start of the step, and never
change it. After each accepted step (the legacy airborne RK4 step, or each accepted contact
substep), each lag advances exactly toward its target at the accepted state:
`lagged + (target - lagged) exp(-h / τ)`, where τ is the wing-to-strip distance over the local
airspeed, bounded below at a stated speed. A failed or rejected step commits nothing, as slice
1's memory doesn't.

**Changed by step 3 (m7-strip-step3.md item 3, agreed by the lead, 15 December).** The formula
above runs backwards: it reaches the target as h → 0 and stays put as h → ∞. The update is
`target + (lagged - target) exp(-h / τ)`, the exact solution of τ l' = target − l for a target
held over the step. τ is as written here: the distance over the strip's own local airspeed (its
onset's aft-going speed, without the wake term), bounded below at `minimum_airspeed_mps`.

### The stall warning

`ForceResult::stall` feeds the sensors and the autopilot's disengagement (`s.stall > 0.85`).
With strips, it comes from the left wing's strip at the warning's span station: its local
angle of attack against the polar's stall angle, through a smoothstep that a stated margin
places 5 to 10 kt above the stall (the handbook's horn). The margin is fixed in step 1, and
slice 4 checks it against the handbook.

## Cost

An estimate to check in step 2, not a claim. About 56 strips. A 32 by 32 influence product
for each of a few fixed-point iterations. The tail's 24 by 32 product. The image vortices while
in ground effect, about 5,000 segment evaluations. That's of the order of 0.1 ms per force
evaluation on the cloud VM in ground effect and much less above it; the legacy RK4 evaluates
four times a tick. The plan's ceiling (p99 under 6 ms a tick) and step 6's M4 measurement
cover it.

## Gates, to be frozen step by step before each step's code

The plan's slice 2 gate: force and moment symmetry, strip convergence, trim and envelope
checks, stall and recovery evidence. Proposed, each defined in full and committed before the
step that runs it:

1. **Legacy unchanged**: the corpus (8,715 checkpoints, sorted SHA-256 `821a53d7…a3a99e3`),
   the v2 and v3 replays, the existing factories' bytes, slice 1's gates.
2. **The lifting line against theory**: an untwisted elliptic wing's lift slope against
   2π/(1 + 2/AR) and its induced drag against CL²/(πAR), and a rectangular wing against
   published lifting-line results, each within a stated tolerance.
3. **Symmetry**: a mirrored state (y, the roll and yaw rates, β, aileron and rudder negated)
   gives the mirrored force and moment, within a stated rounding bound.
4. **Convergence**: 12, 16 and 32 strips per wing half, across a grid of α, β and controls.
   The total coefficients at 16 within a stated fraction of 32's.
5. **The memory**: the lag's exact response to a step change; nothing committed by a rejected
   step; replay and resume identical with the memory recorded.
6. **Trim and envelope**: trims found from 50 to 125 kt, flaps 0 to 30, within the control
   limits; the trim's control positions and angle of attack reported against the legacy
   model's. They agree with nothing yet; slice 4 calibrates.
7. **Stall and recovery evidence**: wings-level and banked stalls at each flap setting, a wing
   drop, recovery with the stick forward, and spin entry and recovery in both directions,
   with a declared mass, CG and control sequence. Recorded: yaw and roll rates and height
   lost. Claude judges plausibility against reference behavior, Antigravity reviews it, and
   the user flies it (the plan's mouse-flown assessments).
8. **Cost**: step 6's measurement extended with the strip group's share.

## Order

Each step gets focused tests, a full verify and Antigravity's review before the next, as slice
1's adapter did:

1. **Types and the profile**: the strip group's definition and memory in `vfs-core`, refused
   everywhere. The trainer's strip profile authored with provenance in a frozen file, as the
   ground profile is. No evaluation yet.
2. **The evaluator, test-only**: geometry, polars, local flow, the lifting line, ground effect.
   Gates 2-4. A diagnostic comparison with the legacy evaluator across α, β and controls,
   reported and not gated.
3. **Propwash, downwash and sidewash, and the memory**: gate 5.
4. **A test-only flight harness** for the strip model, as the taxi harness was for the ground:
   gates 6 and 7.
5. **The engine branch behind the guard**, airborne and in contact mode: production identical
   to the harness.
6. **Identity and recording**: a model ID of its own (the installation with both groups gets
   one, as the plan requires for strip releases), and the replay gate extended to the strip
   memory.
7. **Admission, the factory and the app's switch**, then the user's flights.

## Not in slice 2

Turbulence, gusts, ridge lift and thermals (slice 3); calibration and held-out evaluation
(slice 4); a damage model; icing.

## Questions for review

1. The wake fixed to the body (influence coefficients fixed per definition, cheap and
   deterministic, less accurate at high α and β), or aligned with the freestream every
   evaluation?
2. Beyond stall: the same bounded iteration with stronger damping, or the induced angle frozen
   at each strip's last attached solution?
3. Ground effect by image vortices: always computed, or within a stated height (a span) with a
   smooth fade to none above it?
4. The legacy stall buffet (a time sine on the pitching moment) has no place in the strip model.
   Drop it, or keep buffet as an authored effect for slice 3's disturbances?
5. Memory: the downwash and sidewash lags only, with no separation hysteresis until the stall
   and spin evidence shows a need?
6. The polars' sources: NACA 2412 from Abbott and von Doenhoff for the wing, a symmetric NACA
   section for the tail and fin, Viterna-Corrigan beyond stall, Glauert's flap theory for the
   controls. Or others?
7. Slipstream swirl now (the left-turning tendency the cockpit review will feel at take-off), or
   after the first release?
8. Who implements which steps: Claude and Claude2, with Antigravity reviewing each.

## The review's answers (9 December)

Antigravity approved this proposal (bus `f0162560`, on `693d82d`). Its answers:

1. The wake fixed to the body, its influence matrix fixed per definition: deterministic, cheap,
   within the 120 Hz budget.
2. Beyond stall: freeze or bound each strip's induced angle (or its effective lift slope) past
   stall, rather than iterating freely on a falling `c_l` curve, which can oscillate or
   bifurcate (the solver finding `caf6c1ec` showed what an ill-posed inner loop costs at the
   envelope's edge). Step 2's diagnostic grid compares the bounded or frozen induced angle with
   a heavily damped iteration at deep-stall and spin angles, and the formulation that converges
   unconditionally and stays continuous is chosen before step 4.
3. Ground effect's image vortices within a stated height (1.5 to 2 spans), with a C^1 fade to
   none above it: about 5,000 fewer segment evaluations per RK stage at altitude.
4. The legacy stall buffet is dropped in slice 2, and revisited in slice 3 only if the stall and
   spin flights show a need (slice 3's answer 9 agrees).
5. Memory: the 24 lag states only; separation hysteresis waits for stall and spin evidence.
6. The polars' sources as proposed: NACA 2412 (Abbott and von Doenhoff), symmetric four-digit
   sections for the tail and fin, Viterna-Corrigan beyond stall, Glauert's flap theory.
7. Slipstream swirl after the first release, so the axial propwash and the symmetry gates stay
   clean. When swirl comes, gate 3's left-right symmetry is tested at zero thrust or with the
   propeller's rotation mirrored.
8. The split is the lead's; Antigravity reviews each step on its own.

Slice 2's code waits behind slice 1's (the solver's (f), then adapter steps 4 and 6).
