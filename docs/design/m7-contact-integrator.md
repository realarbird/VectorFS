# M7 accepted contact integration policy

`ground/integrate.rs` is a test-only, transactional contact integrator candidate.
It takes four 1/480 s substeps and returns one candidate 1/120 s state plus the
four diagnostics. It never mutates the supplied accepted state. A prediction,
solver, non-finite or travel failure returns a typed error and publishes none
of the candidate substeps. The engine/recording adapter still has to commit the
returned candidate and its input/dependencies together. Frames never call it.
Production M7 admission remains refused; legacy integration is unchanged.

The supplied pure predictor takes time and immutable state. It returns smooth
generalized velocity, normal impulses, contact geometry, instantaneous mass,
material friction limits and commanded dynamic brake impulses. It supplies
smooth normal support, bearing, gravity, aerodynamic/propulsive, rotating-frame,
gyroscopic and articulated transport terms. The integrator owns the tangential
tyre, brake and optional steering linkage impulses. No predictor pose
is accepted, so velocity correction cannot leave its uncorrected position drift.

Translation and relative wheel/caster angles use the trapezoid of old and solved
rates. Attitude right-multiplies the body-rate exponential of the average of old
and solved ECEF-relative angular velocity, then uses scalar quaternion
normalization. These endpoint rates give a second-order orientation update;
time-varying noncommuting rotation is not asserted exact. The public inertial
angular-rate conversion belongs to the future live adapter.

Tyre and brake mode bits persist only in returned accepted-state memory. A tyre
may try static capacity when previously sticking or old contact slip is below
the approved 0.02 m/s recapture speed. A commanded brake may try its static
multiplier when previously holding or old relative wheel rate is below the
approved 0.1 rad/s. The caller supplies the reviewed policy; tests use multiplier
1.4. A candidate whose final row speed exceeds the unchanged 1e-6 m/s residual
criterion loses that bit, uses kinetic capacity and is solved again. Coupling
can invalidate another wheel, so bits only drop within a substep: at most six
drops and seven mode passes. They cannot recapture during the same solve. Loss
of loaded contact clears both bits; release clears brake hold. Airborne braking
still acts with its dynamic limit and its coupled opposite body reaction.

All solves retain the original 48 sweeps, bounds, residual and work gates. There
are no cached impulses or previous-iterate warm starts (a solve with an active stop
starts from its own system's interior minimum, [below](#caster-stop-revision-claude-7-december-2026)). Up to two solves per
mode pass are possible with a caster stop (a free solve then the active stop),
so worst-case cost needs measurement at the later performance gate. Diagnostics
give mode passes, final impulses/speeds, residual and work. Suspension penetration
and normal support diagnostics must come from the predictor/binder.

A caster travel bound is converted to an endpoint rate bound consistent with
trapezoidal angle integration. The active unilateral stop is selected from the
FREE COUPLED solve: tyre impulses themselves can drive a caster into a stop.
Its row lever must match the assembly. Stop work is checked by the original
solver; a correction that needs unaccounted positive work fails instead of
clamping angle or airframe yaw. The returned angle is checked again. No caster
requires zero caster angle/rate and an assembly without that coordinate. The
stop no longer reflects the caster, and it is solved with its wheel
([revision](#caster-stop-revision-claude-7-december-2026)).

For a linked caster, held right pedal moves the linkage towards positive travel
at the profile's slew rate. The average linkage angle includes any time spent at
the target within the substep. The predictor solves the spring and fork-to-body
damper at the free midpoint and applies the resulting internal impulse through
the coupled inverse mass. The 20 N m limiter acts on the spring. Damper torque
depends on relative caster rate. Tyre and stop impulses then correct the free
prediction. Linkage angle, caster angle and caster rate advance together when
the tick succeeds. Airborne tests check the body reaction, spring limit and
damper work. Turn radius and shimmy require the full aircraft predictor.

The instantaneous mass uses on-axis rotors. The test-only authored mass binder
resolves the caster against the gear ID and checks the transverse wheel-inertia
floor. The revised Trainer 180 profile assigns 0.3212 kg m² to the assembled
caster, including the 8 kg wheel's parallel-axis term. The profile documents
the omitted wheel-centre translation at full and zero fuel. The free prediction
below adds the body-rotation and transport terms; the physical steering and
shimmy checks follow. [Inertia buildup](m7-profile-revision.md#assembled-steering-inertia)

Checks cover constrained-pose rest with a fully balanced synthetic wrench,
brake overload without freezing, low-speed recapture, persistent lateral slip,
release/contact loss, airborne brake/body reactions, both caster stops,
constant-rate translation/rotation/wheel pose, late terrain rejection and exact
retry. The wrench check now includes a nonidentity attitude. The illustrative
rest fixture balances the external moment at the circular tread point, including
its radius; it is not a trainer static-hold fixture. Existing frozen physical
fixtures, solver tests and tolerances are unchanged. Full aircraft predictor,
geographic/material binding, v4 replay, pure frame observations and the
frozen physical/native performance gates remain separate integration work.

## Caster stop revision (Claude, 7 December 2026)

Slice 1's energy gate ([energy](m7-ground-energy.md)) met two systems the solver couldn't
bring inside the 1e-6 m/s residual in 48 sweeps, both with the trainer braked on one main at
5 kt with the engine off and its nosewheel driven into a stop. Each was captured from the
failing substep and is a solver test. Three changes follow; solves without an active stop
are unchanged bit for bit.

**The stop is solved with its wheel.** The stop row and the caster's tyre lateral row both
turn mostly the caster's small inertia: in the first captured system they are 0.93 alike
(their correlation in the effective-mass metric), and solved in turn, the stop after the
wheels each sweep, 48 sweeps left 2.1e-5 m/s. `Stop` now names its wheel, and that wheel's
block takes the stop as a fourth row (`local_with_stop`). At the block's minimum the brake
and the stop are each at a bound or free; for each of those nine active sets the bound rows
are fixed and the free ones eliminated by their Schur complement onto the tyre, whose disc
problem `disc` solves as before. The feasible candidate with the lowest objective wins, by a
deterministic comparison; an unbounded side of the stop's interval is never a candidate
bound, and a brake with no capacity is held at zero. A dense grid over each block's feasible
set confirms the minimum. The captured system now converges.

**The stop doesn't reflect the caster.** The trapezoidal angle step bounds the end rate so
that the angle lands on the stop: `2 (limit - angle) / h - rate` for the upper stop. When
the caster arrives fast that bound is negative, and the stop turned the caster back at up to
its arrival rate, a perfectly elastic bounce; held against its stop, the caster chattered
off it every substep. The stop's target is now that bound or zero, whichever is nearer the
caster's rest: an arriving caster stops dead and the tyre's alignment takes it away. Where
the trapezoid would then carry the angle past the stop, the returned angle is the stop's
(`clamp` to the limit, only in a substep whose stop acted). Kinetic energy is unchanged by
it, and the linkage spring's can only fall: the linkage travels 10 degrees each way, inside
the caster's 30, so a caster past its stop is further from the linkage than one on it. The
solver's work check is unchanged and still refuses a correction that needs positive work;
the clamp removes only travel the trapezoid's endpoint rule gave a caster that had already
met its stop. At 5 kt, with a caster kicked into its stop at 40 rad/s, the substep in which
the stop acts now does -182 J of contact work (-44 J under the bounce, which sent the caster
back at 28 rad/s).

**A stop's solve starts from its interior minimum.** In the second captured system the
aircraft is all but stopped, every tyre holds and the caster is locked on its stop. Three
holding tyres over-constrain the airframe's motion in the ground plane (the mains' lateral
rows are alike to 1e-12, rank 7 of 10), and the sweeps contract only about 0.93 each: 48
left 6.4e-6 m/s. With a stop active, the solve now first takes the exact minimum with every
row that has room to act at its target (each tyre with a nonzero disc, each brake with a
nonzero interval, and the stop): Cholesky in row order, a row whose pivot falls under 1e-9
of its diagonal depending on those before it and taking no impulse. If that minimum lies
inside every disc and interval the 48 sweeps start from it, otherwise from zero as before.
It is computed from the substep's own system, not carried from an earlier one. The sweeps
and every gate still decide the result; from this start the captured system meets the gate.
An exact interior start for every solve was tried for the static hold and dropped there
([static hold](m7-static-hold.md)); the stop's case is narrower, a locked caster at rest.

Each change has a test that fails without it: the first captured system, solved with the
stop in turn after the wheels (2.1e-5 m/s); the second, from zero (6.4e-6 m/s); and a
caster arriving at its stop at 4 rad/s, which the reflecting target sends back at 3.9 rad/s
and the revised one stops with the angle on the stop. The shimmy gate's stop kicks and the
energy gate run through all three.

## Free prediction (Claude, 7 December 2026)

`ground/predict.rs` (test-only) gives the smooth generalized velocity the integrator
corrects: `predict(old, mass, steered, loads, earth_rate, h)`. The caller supplies
the loads held over the substep: aerodynamic, propulsive and smooth normal-support
force (ECEF) and moment (body, about the CG), normal gravity with its centrifugal
part, bearing torques on the wheels and any caster torque besides the linkage's.
The predictor adds what no load supplies, from the same coupled mass the solver
uses (`T = ½ u·M(ψ) u`, inertial body rates, only the steered axle depending on
the caster angle ψ), by Lagrange's equations in quasi-velocities:

- airframe: `M u̇ = τ - ω × H - I_n s_n ȧ_n`, with H the total body angular momentum,
  so the wheels' spins precess the airframe;
- each wheel: its axial momentum `I_r (a_r·ω + s_r)` changes only by its own torque,
  so the steered wheel's relative spin trades with its axle's turn;
- the caster: `ṗ_c = τ_c + I_n s_n (c × a_n)·ω`, the spinning wheel's gyroscopic
  torque about the steering axis.

Here `ȧ_n = ψ̇ c × a_n`. Rates relative to ECEF become inertial by adding the
Earth's rate in body axes, and return with its transport `ω × R'Ω`; the linear
motion takes the Coriolis term as `dynamics::derivatives` does. The step is the
explicit midpoint rule, the half-step pose turning the steered axle
(`Mass::steered`) and the attitude (`integrate::turned`, the integrator's own
exponential, factored out unchanged). It omits what the profile omits: the
locked inertia's change as the steered axle turns and the wheel centre's
translation with the caster.

Tests: a free tumble through `tick` for one second, every rotor turning and the
caster swinging 0.36 rad clear of its stops, keeps the energy to 5e-13, the
inertial angular momentum to 5e-9 and each wheel's axial momentum to 1e-9 (bounds
1e-10, 1e-7, 1e-8); the error falls 4.05 times as the step halves; a nose wheel
spinning forwards steers right as the airframe rolls right (a bicycle's front
wheel steering into a lean), the other way spinning backwards, not at all with no
spin; a tumble seen from a frame turning at an exaggerated 0.5 rad/s matches the
inertial one to 1.5e-9; on the turning Earth the linear motion takes gravity and
Coriolis to second order, and an airframe at rest whose z axis lies along the
Earth's starts to pitch at `Ω² I_xz / I_yy`, as its xz product needs a torque to
keep turning with the Earth; a bearing torque spins a wheel down with the
opposite reaction on the airframe; inconsistent installations fail closed. Each of
eleven sign flips or omissions in the terms fails at least one test.

Still open for slice 1: the live adapter that evaluates these loads from the
aircraft (aerodynamics, the suspension's normal support, its bearing drag),
binds the surface and records the dependencies; v4 replay; and the material, braking and
performance gates. The static hold, 5 kt steering, shimmy, energy, substep-halving and
bumps gates pass in the test-only taxi harness ([static hold](m7-static-hold.md),
[steering and shimmy](m7-taxi-steering.md), [energy](m7-ground-energy.md),
[halving](m7-substep-halving.md), [bumps](m7-bumps-and-materials.md)); for halving,
`tick_with` runs a tick as any constant number of substeps, four being `tick`'s 480 Hz
policy unchanged. On rough ground the harness binds each strut to its roughened surface and
the tyres' rows to the plane under it: per-wheel tilted planes left the mains' sideways rows
nearly dependent, and their exact solve squeezed the mains against each other.
