# M7: flight feel, with ground handling first

Proposed by Codex for Claude's review, against main `8b1f94b`. No M7 evaluator or
shared types are implemented by this note. M7 is an explicit aircraft opt-in;
`trainer()` and `trainer_with_systems()` keep their current flight equations.

## Review follow-up (7 November 2026)

Claude approved the solver and instantaneous mass foundation as test-only code.
His material review identified cross-material friction inheritance; the follow-up
requires an override when the resolved material differs from the canonical class.
The proposed achieved-RMS roughness spectrum and spring-based steering estimate
are in [m7-profile-revision.md](m7-profile-revision.md), superseding the original
grass/dirt roughness and unsupported linkage-stiffness estimates below. They
remained pending independent approval until 7 December 2026, when Claude approved
them for slice 1's physical gates ([decision](m7-profile-revision.md#claudes-decision-7-december-2026)).
Fitting coefficients to trajectories is still not authorised before slice 4.

## Implementation checkpoint (6 November 2026)

The shared contracts landed on main `72379f1`; the current base is main
`f4ad282`. The contact impulse solver and pure material selection are now present
under `crates/vfs-sim/src/ground`, compiled only for unit tests. Explicit M7
installations are still refused by the production admission guard. No live M7
factory, trajectory, steering calibration or aircraft handling result is claimed.

The foundation has sixteen focused tests. The contact and material tests cover
local active-set minimization against an independent feasible grid, coupled
momentum sharing, the feasible 252.9 N m brake reaction, friction bounds, released
and airborne constraints, an energy-accounted unilateral caster stop, failed
convergence, and canonical/explicit material selection. The instantaneous mass
operator adds locked-rotor/body coupling, opposite airframe reactions for internal
wheel/caster impulses, full kinetic-work accounting, a symmetric contact operator,
and invalid-inertia/axis rejection. Its rotor axes are frozen during an impulse;
transport, gyroscopic prediction and the actual contact Jacobians remain work in
progress. No new aircraft coefficients or trajectories are fitted by these tests.

Strict sim clippy and workspace format checks pass. The thirteen legacy comparison
tests still emit all 8,715 checkpoints / 252,735 words with the sorted SHA-256 below
unchanged. The two types-only admission/replay refusal tests pass. With the external
drive restored, the preceding contact/material foundation at `0911964` passed full
workspace verification (353 passed, zero failed, one ignored) and native smoke on
Apple M4 Metal, including sky-colour checks. Those results do not include the
separate instantaneous mass follow-up; its exact-commit verification is reported
with that review request. There is no Windows execution result.

Since 7 December slice 1's first ground gates run, test-only, through a taxi harness on
the 480 Hz integrator with the frozen profile: a braked trainer holds still at idle,
run-up and full power, level and on grades, and slides where its brakes can't hold
([static hold](m7-static-hold.md)); full pedal at 5 kt turns inside both steering
windows, and a kicked nosewheel settles without shimmy at 0 to 30 kt
([steering and shimmy](m7-taxi-steering.md)); with the engine off the contact never adds
energy at 0 to 30 kt ([energy](m7-ground-energy.md)), after the caster stop was revised to
stop the caster rather than reflect it and to be solved with its wheel
([stop revision](m7-contact-integrator.md#caster-stop-revision-claude-7-december-2026));
halving the contact substep to 1/960 s moves stopping distance and ground-roll time by
a few millionths, against 2% ([substep halving](m7-substep-halving.md)); and on the
roughness field, grass shakes harder than asphalt at 5 to 30 kt, the contact adds no energy
on rough grass, the surface and the aircraft cross a material edge continuously, and a
braked trainer holds still on rough grass, after each strut was bound to its roughened
surface and the tyres' rows to the plane under it
([bumps and material edges](m7-bumps-and-materials.md)); and KJAC's runway, taxiway,
apron and outside queries resolve to their sources' materials
([KJAC materials](m7-kjac-materials.md)). The harness also derives each wheel's frame
observation for sound and rendering ([frame observations](m7-frame-observations.md)). The
live adapter, which the replay gate, the M4 measurement and the cockpit review wait for, is
proposed for review in [m7-live-adapter.md](m7-live-adapter.md); the admission guard stays
until that review decides. Its tick runs test-only in the harness on the systems trainer,
flying the legacy airborne path bit for bit, resuming exactly from the public state and ground
memory, passing the static hold, steering, shimmy, energy and bumps gates, and taking off
and landing across the airborne path and the contact branch
([adapter prototype](m7-adapter-prototype.md)). The roughness field's geographic chart binder
has its distortion bound ([roughness chart](m7-roughness-chart.md)). The paragraph below
predates them.

Remaining slice 1 work includes contact assembly, the accepted 480 Hz integrator
and mode hysteresis, steering/linkage dynamics, continuous roughness and recorded
material dependencies, v4 recording identity, frame observations, the physical
gates below, performance measurement and cockpit review. The additional authored
steering/recapture estimates are with Claude for review before any new trajectory
comparison.

## Boundary and order

The first deliverable is a trainer that starts cold, taxis, runs up, takes off and
flies a pattern from its existing cockpit controls. Start with coupled tyre and
brake contact and dry surface materials. Then add strip aerodynamics, atmospheric
disturbances and calibration in separately reviewed slices. The optional groups
are independent, so a ground-only M7 aircraft can be evaluated before the wing or
wind model changes.

| Slice | Change | Gate before the next slice |
| --- | --- | --- |
| 1 | Coupled ground contact, asphalt/concrete/grass/dirt, spatial taxi roughness | Static hold and overload tests, braking and steering, material transitions, replay, legacy bits; cockpit taxi review |
| 2 | Sixteen strips per wing, eight per horizontal half-tail, eight on the fin; local flow, propwash and downwash lag | Force/moment symmetry, strip convergence, trim/envelope checks, stall and recovery evidence |
| 3 | Dryden gusts and gradients, terrain ridge lift and thermals | Filter statistics and spectra, terrain dependencies, zero-intensity and exact replay checks |
| 4 | Calibration and independent held-out evaluation | Existing handbook rows and newly withheld rows pass; spin entry/recovery and cockpit pattern assessed by Claude |

The M3 gate still needs a real mouse-flown cold-and-dark start and pattern, sound
and readable instruments. CPU tests and a ground solver alone do not close that
gate. Claude owns app integration, audio and the independent review.

## What the current ground model does

`aerodynamics::evaluate_forces` resolves every wheel against `TerrainSampler`,
computes spring/damper normal load and a longitudinal bristle force, then caps
combined longitudinal/lateral force at `sample.friction * load`. Lateral force is
regularized with `tanh(v_side / 0.25)`. Rolling resistance is `0.018 * load` with
low-speed regularization. Wheel braking uses 230 N m per main wheel, with a 1.4
factor at zero wheel speed that decays towards the dynamic rating. The M3 parking
brake commands both main brakes; it supplies no extra physical capacity.

An independent scratch probe at the `6f3837f` tree uses calm standard weather,
flat `AnalyticTerrain` asphalt (`mu = 0.8`), full fuel, a warm engine, a set parking
brake, ten seconds of closed-throttle settling and then thirty seconds at the
listed throttle. Source and results will accompany the review as
`/Volumes/VectorFS/m7-ground-baseline-probe.{rs,log,json}`.

| Case | Distance in 30 s | Final ground speed | Final thrust |
| --- | ---: | ---: | ---: |
| Closed throttle | 0.00394 m | 0.00237 m/s | 129.7 N |
| 60% throttle | 0.04918 m | 0.07995 m/s | 1006.8 N |
| Full throttle | 9.92147 m | 0.55030 m/s | 1704.3 N |
| Full throttle, double brake torque (diagnostic only) | 0.18876 m | 0.01902 m/s | 1687.4 N |

At full power the original definition offers about 2146.7 N of combined static
brake capacity and 1533.3 N dynamically. The two main tyres' combined friction
capacity is about 6549 N in the measured final state. These are authored model
parameters, not measured C172 brake data. Total capacity does not prove each
wheel can supply the required longitudinal/lateral force and yaw moment.

The present hypothesis is a numerical or transition problem: a nominally feasible
stationary solution is escaping into the lower dynamic brake branch. Doubling
brake torque hides most of it and leaves motion, so that is not the proposed fix.
Before choosing a coefficient, log each main wheel's load, tyre demand, brake
reaction and wheel speed, together with the full force/moment balance in the
contact frame. Solve stationary feasibility, including nose rolling and lateral
constraints, over the initial transient and settled condition. Repeat with a
slow throttle ramp, several headings, fuel loads, mild slopes and both mu=0.8
analytic pavement and the world's mu=0.78 pavement.

If the demanded wrench exceeds the tyre or brake limits, the aircraft must move.
If it lies inside them, a solver should support rest without persistent drift.
A blanket position/velocity freeze while the parking brake is set is excluded.

A subsequent scratch static-equilibrium audit includes all three wheels, gravity,
engine/propeller moments, lateral reaction, suspension deflection and equilibrium
shaft RPM. At 2344.175 RPM and 1686.2 N thrust, the required normal loads are
3174.2/4373.6/3963.5 N (nose/left/right), with compressions 0.0423/0.0437/0.0396 m,
all inside the existing travel limits. Each main tyre requires 835.5 N against
3498.9/3170.8 N friction limits. Each main brake needs 250.62 N m: below its 322 N m
static limit but above its 230 N m dynamic limit. The nose also needs about 21.4 N
of lateral reaction; the mains share its opposite. Force/moment balance residuals
are below 1e-7 in SI units, with the support pose converged.

This proves a feasible rest solution under the authored limits, rather than
merely comparing total thrust and brake torque. It does not prove the exact
transient that leaves that solution. The existing lateral `tanh` law supplies no
reaction at exactly zero side speed, so lateral stiction and the brake transition
both need attention. Do not cure one by making all brakes stronger. Evidence:
`/Volumes/VectorFS/m7-ground-feasibility.{rs,log,json}`; the audit uses `05af4db`,
whose propulsion, contact and rigid-body equations match `6f3837f` (the intervening
change only alters engine thermal indications).

The transition trace now identifies the escape term in the current evaluator.
At accepted 120 Hz states, the right main first saturates at 1.825 s: tyre drive
324.99 N m exceeds the nearly stationary brake capacity of 321.997 N m, with wheel
speed only 0.00280 rad/s. Its longitudinal force is -1083.31 N, dominated by
-1059.80 N from the bristle spring `-180000 * z`. The left main follows at 1.833 s;
peak drive reaches 443.55 N m. Wheel spin then reduces the speed-dependent brake
capacity towards 230 N m, below the 250.62 N m needed at equilibrium. There is no
stick/hold hysteresis to preserve the feasible resting branch. A five-second
throttle ramp delays saturation to 5.0 s but still moves 7.64 m in thirty seconds.

The scratch audit checks its copied tyre/brake expression against the evaluator's
wheel derivatives within 1e-8; it samples accepted tick boundaries, not every RK
probe. Evidence: `/Volumes/VectorFS/m7-ground-transition.{rs,log,json}`. This
establishes the transient elastic-force overshoot and subsequent brake-capacity
drop in the authored profile. It is not a measurement of real tyre damping.
The proposed coupled constraints and explicit hold/slip hysteresis target that
mechanism; stronger brakes would conceal it.
Whether a particular real trainer holds a particular power setting depends on
brakes, weight, runway and technique; engine horsepower alone does not answer it.

## Slice 1: coupled contact

Keep the existing legacy evaluator intact, including arithmetic order. Add a
separate ground evaluator used only by an opted-in aircraft. It shares canonical
terrain height and normal, gear geometry, mass/inertia, throttle, steering and
brake commands. Normal support remains compliant and unilateral: the existing
spring/damper form is the starting estimate, never a tensile ground force.

At each accepted contact substep (1/480 s), predict smooth rigid-body and wheel
motion with aerodynamic, propulsion, gravity, suspension and bearing effects.
Exclude the old tangential tyre/brake force in this branch. Build contact
Jacobians for longitudinal slip `v_contact_forward - radius * wheel_omega`,
lateral speed and each braked main wheel's angular speed. Solve their impulses
together using body mass/inertia and wheel inertia; treating each brake as an
independent post-hoc torque is the failure mode to remove.

Use a small deterministic projected Gauss-Seidel solve: fixed wheel and row order,
48 sweeps, no scheduling-dependent reduction or early exit. Each tyre's two
impulses share a friction ellipse bounded by its actual normal impulse. Each
brake impulse is bounded by `command * torque_rating * h`, with an explicitly
estimated static multiplier. Unbraked wheels remain free to roll. Static/kinetic
transitions are driven by feasible constraint reactions and slip, with hysteresis
to prevent branch chatter. Friction must dissipate combined body-plus-wheel
energy; tyre rolling is not an arbitrary drag force on the airframe.

The contact branch must update pose from the constrained velocities, rather than
keeping a smooth predictor's position drift after canceling its velocity. Use
trapezoidal translation from old and solved velocity and the corresponding
quaternion update from constrained angular rates. Normalize with the scalar math
kernels. This is a new, versioned contact integrator; airborne RK4 and the legacy
branch stay intact. Convergence, stability and energy checks below decide whether
this numerical choice is acceptable before aircraft calibration.

Store per-wheel tyre-stick and brake-hold mode bits for hysteresis in the optional
ground state, committing them only after an accepted substep. Loss of contact
clears the applicable bits on acceptance. Start without cached impulse warm
starts; solve work buffers are local, not hidden persistent state. Convergence
uses the projected optimality residual;
nonzero slip at a saturated friction limit is allowed. If 48 sweeps fail that
residual gate in any supported contact configuration, return a typed failed tick
with no publication; investigate
the solver rather than silently publishing its last iterate or loosening a gate.
Suspension penetration, ground work, convergence residual and per-wheel slip and
brake reaction must be available to tests and diagnostics. Frames and RK probes
must never advance a solver, steering filter, roughness phase, system timer or RNG.

### Nose-wheel steering

Steering is part of slice 1, not a later handling adjustment. Specify the pedal
linkage's target angle and travel rate separately from the actual wheel angle.
The initial authored trainer estimates are linked travel of +/-10 degrees and a
60 degrees/s linkage rate. Allow the wheel to caster beyond the linkage, up to
+/-30 degrees under differential braking. These are C172-class estimates, not a
manufacturer calibration for the original Trainer 180.

A compliant, torque-limited linkage couples pedals to the nosewheel. Use a
positive geometric trail and the actual lateral contact reaction to produce its
aligning moment, with explicit steering inertia and damping. Caster angle and
rate, and the rate-limited linkage angle, are accepted-state memory. The caster
limit is a real unilateral stop: constrain the angle and outward rate without
adding energy or clamping the airframe's yaw. A stationary tyre may oppose
recentering; do not force it to centre merely because the pedals were released.

Add steering gates on smooth asphalt with roughness off. At 5 kt, measure the
CG turn radius for full left/right pedal, first without brakes, then with the
inside brake. Freeze these initial engineering windows before implementation:
7 to 12 m without braking and 2 to 5 m with the inside brake, with braking reducing
the radius by at least 25%. The linked-angle geometric reference is about
`wheelbase / tan(10 degrees)` (9.4 m for the current 1.65 m wheelbase); the caster
stop permits a tighter turn. These are estimates pending independent handling
review, not published handbook rows. Include the sign, left/right symmetry,
actual steering angle and stop contact in the results.

Check for shimmy at 0/5/15/30 kt. At rest, angle and energy must remain bounded
without a growing oscillation. When rolling, a five-degree steering perturbation
with neutral pedals must decay to no more than 10% of its initial envelope within
five seconds, with no sustained or growing oscillation. Check return from both
sides and contact with each stop. Keep these steering gates separate from tyre
coefficient and brake-torque fitting.

### Materials and taxi bumps

Today `TerrainSurface` has only asphalt, grass and water. World pavement resolves
asphalt at 0.78, grass at 0.42, and water at 0.08; `AnalyticTerrain` uses 0.8 for
its asphalt. Runway and pavement patches already win in the canonical resolver.
Do not change those legacy samples, serialized values or identities to enable M7.

Propose an additional defaultable sampler query for M7 contact material, paired
with a content identity. It returns authored/explicit dry material (asphalt,
concrete, grass or dirt), provenance and any surface multipliers. Missing detail
maps deterministically from the canonical sample: asphalt or grass, explicitly
marked inferred. Water retains its explicit low-friction fallback; this work adds
no float-plane model. Concrete and dirt need actual source/configuration data,
not guesses from an airport name. Runway patches beat intersecting taxi corridors,
and M4's configured widths, inferred 20 m default and round joins remain intact.

Proposed starting estimates, frozen for review before the first M7 output:

| Dry material | Static mu | Sliding/static ratio | Rolling coefficient | Roughness RMS |
| --- | ---: | ---: | ---: | ---: |
| Asphalt | canonical sample (normally 0.78) | 0.85 | 0.018 | 0.0015 m |
| Concrete | 0.80 | 0.85 | 0.018 | 0.0020 m |
| Grass | 0.42 | 0.85 | 0.040 | 0.0080 m |
| Dirt | 0.50 | 0.85 | 0.035 | 0.0120 m |

These values describe an estimated trainer profile, not universal measured runway
coefficients. Keep tyre limits distinct from rolling resistance and brake torque.
Do not multiply the asphalt/grass canonical coefficient by another copy of itself.
Wetness and hydroplaning wait for an independently specified weather/material model.

Taxi bumps are a continuous, band-limited spatial height field, sampled at each
wheel using stable geographic coordinates and a recorded seed. Start with 0.35 to
2 m wavelengths, height bounded to three times RMS and grade bounded to 0.04.
Derive height and normal from the same field; use continuous blends across material
edges. Its phase is positional, so parking cannot create time-driven vibration.
This represents unresolved sub-grid roughness, not a change to the DEM/runway
macro-height. Disable roughness for the analytic solver gates, then test it
separately for suspension response, energy and boundary continuity.

### Ground acceptance before tuning

Claude reviews these new engineering gates before the first M7 comparison:

- Feasible level stationary cases: after settling and the throttle transient,
  drift no more than 0.02 m over 60 s and ground speed no more than 0.001 m/s;
  include idle, run-up and full power where the full per-wheel wrench is feasible.
- Constraint residual no more than 1e-6 m/s in feasible sticking cases, with each
  impulse inside its declared limit. Check several headings, 0/50/100% fuel and
  representative 0/2/5% longitudinal and lateral grades. Infeasible demands slide;
  tests check movement direction and bounded forces rather than freezing them.
- With engine off, contact/brake work is non-positive within 1e-6 of the available
  step energy (or 1e-6 J, whichever is larger). Check touchdown, free rolling,
  locked-wheel braking, differential brakes and steering at 0/5/15/30 kt.
- Halving the contact step from 1/480 to 1/960 s in a test-only harness changes
  stopping distance and ground-roll time by no more than 2%; no production
  adaptive timestep and no change to the legacy 120 Hz contract.
- Identical input recordings replay bit for bit, including a resume with wheel
  motion, a material crossing and bumps. Pause, unavailable terrain and failed
  solver ticks consume neither memory nor input. Aircraft and surface hashes fail
  closed if any physical material/roughness dependency changes.
- KJAC runway/taxi/apron/outside-pavement queries agree between the contact
  material resolver and M4 source priorities. Validate explicit concrete/dirt on
  synthetic fixtures until an actual airport has licensed material data.

POH takeoff and landing rows remain additional calibration checks. These local
solver gates cannot replace them or justify changing a brake rating to make one
trajectory pass. The original frozen landing/parking tests run on the old model
with unchanged fixtures and tolerances.

## Slice 2: strip aerodynamics

Use 16 bounded, data-driven strips on each wing (12 and 32 for convergence checks),
8 on each horizontal half-tail and 8 on the fin. Definition order and stable IDs
fix accumulation order. Describe span bounds, chord, twist/incidence, control
extent, airfoil polar and aerodynamic centre. Validate total area, coordinates,
controls and finite bounded coefficient tables against aircraft geometry.

At every strip, compute local relative air velocity from translation, `omega x r`,
mean/gust flow, propwash and induced/downwash terms; project it into that strip's
axes before calculating angle of attack and sideslip. Integrate section lift,
drag and pitching moment into the body wrench. Flaps and ailerons act on their
actual spans. Avoid combining a two-dimensional section slope with a second,
duplicate finite-wing lift correction. A bounded lifting-line influence solve
provides finite-span induced velocity; calibrate section profile drag separately
from induced drag. Vertical-tail flow uses its own plane.

Keep the fixed-pitch propeller's existing torque/thrust model initially; derive
slipstream momentum from actual thrust and disk area and evaluate its footprint
at each affected strip. Downwash has explicit convective lag states per receiving
tail strip. Any separation/hysteresis memory is also declared per strip; all
advance only on accepted substeps. RK stages evaluate immutable candidate memory,
never modify it. No duplicate authored whole-wing force remains enabled.

Section polars need bounded full-angle post-stall behaviour and provenance.
Existing component polars are initial estimates only. Discretizing them does not
prove spin fidelity. Validate mirror symmetry, local gust and rotation response,
aileron authority through stall, wing drop, and spin entry and recovery in both
directions with a declared mass/CG and control sequence. Record yaw/roll rates,
height loss and recovery; Claude evaluates plausibility against reference
behaviour. Stable force signs and pilot recovery are necessary; a cinematic
rotation or a forced spin animation is not a flight-model gate.

## Slice 3: atmospheric disturbances

Implement Dryden linear gust filters and gust gradients, following the verified
NASA formulation cited below. Select and document the discrete realization and
its white-noise normalization before implementation; the initial choice is a
fixed-rate bilinear transform, first-order longitudinal and second-order lateral
and vertical filters. State contains their delay elements, noise counter and
seed. Use the fdlibm oracle for Gaussian generation and coefficients.

Advance stochastic input once per accepted 120 Hz tick, independently of RK probe
count and the four contact substeps. Prepare an immutable gust/gradient field for
that tick. On rejection commit nothing; pause consumes no noise. Handle the
near-zero-speed limit explicitly and validate the selected minimum convection
speed. In this branch replace the legacy sinusoidal turbulence term rather than
adding a second disturbance. Mean wind and the recorded weather controls keep
their existing units and meaning.

Add ridge lift as a deterministic, bounded function of upwind terrain gradients,
mean wind and AGL decay. Add thermals from a stable spatial/UTC/seed field with
finite radius, height envelope, smooth advection, capped updraft and compensating
sink. These are authored environmental estimates, not inferred live convective
weather. Both need resident terrain over their declared stencil and record every
sample identity. Missing data cannot quietly produce a different wind field on
replay. No IO or tile request occurs inside force evaluation.

Test zero intensity, axis covariance, RMS, autocorrelation and integrated PSD
bands at several speeds/AGLs after declared burn-in, with fixed seeds and
statistical confidence bounds agreed before the run. Test mirror slopes and flat
terrain, finite field support, continuity and reproducibility for ridge/thermal
flow. The same affine gust/gradient field feeds strips, body air data and any
force diagnostics, without counting rotational gusts twice.

## Shared contracts, recording and compatibility

Proposed shared types belong to Claude's `vfs-core` lane. After note approval,
Codex supplies an exact types patch for Claude to review and land before sim code:

- Optional `AircraftDefinition.flight_model: FlightModelDefinition` with its own
  schema/model identity, bounded ground/strip/wind groups, estimates and geometry.
- Optional `SimulationState.flight_model: FlightModelState` containing only
  installed memory: downwash/separation, turbulence delay elements/counter and any
  genuinely necessary contact memory. No hidden persistent globals or caches.
- Optional `SimulationSnapshot.flight_model: FlightModelFrame` for derived
  per-wheel contact/slip/brake and model diagnostics. Each wheel reports contact,
  resolved material, longitudinal slip ratio, lateral slip speed (m/s), brake mode
  (released/holding/sliding), and actual steering angle. These are derived frame
  values for sound and rendering, not extra authoritative state. Positive slip
  ratio means wheel peripheral speed exceeds longitudinal contact speed; use a
  declared low-speed denominator floor. `vfs-audio` can then select surface rumble
  and skid squeal from actual slip instead of a ground-speed proxy. Existing
  controls suffice for slice 1. Preserve `SensorFrame`, the old 25 packed words and `ForceResult`
  encoding; opt-in derivative plumbing handles new state separately.

All new optional fields use serde default and skip-if-None. Valid definitions,
memory and commands must match installation; reject partial/unknown groups and
nonfinite or unbounded data before publication. M3's systems memory continues to
advance exactly once after each accepted physical substep and supplies actual
engine, brake command and electrical behaviour; M7 must not duplicate it.

Use a new recording format v4 and physics model `vectorfs-native-m7-ground-v1`
for the first slice. Extend the identity when equations change; later strip and
wind releases get their own identities. Include exact optional memory, definition
digest and every contact-material/roughness/terrain dependency in the recording.
Keep v2 legacy and v3 M3 validators/evaluators intact. A saved definition's model
identity is authoritative: no header relabeling, silently upgraded equation or
reuse of an old model id. None commands still resolve through the M3 definition.

The opt-in factory will be `trainer_m7_ground()` (name subject to contract review),
cloned from the current systems trainer and given the explicit ground definition.
Claude can wire an explicit development selector after review. Neither existing
factory silently turns M7 on. No new dependency is proposed. Scalar fdlibm math,
fixed accumulation order, pinned coefficients and counter-based deterministic
noise are required on macOS and Windows. Windows bit agreement remains unproven
until a Windows runner executes the exact corpus; GitHub Actions is currently
blocked by account billing, so do not report a Windows pass from macOS results.

## Calibration and completion evidence

`tests/acceptance/support/reference-c172s.ts` (since M8 part 8, its Rust port
`reference_c172s` in `crates/vfs-sim/tests/acceptance.rs`, with the edition in
`acceptance.md` beside it) identifies its published POH edition,
conditions, primary rows and already-used `HELD_OUT` rows. Those latter rows are
regressions now, not fresh validation. Existing frozen traces/tolerances at
`c6db946` are immutable and continue to gate the legacy path independently.

For M7, first fit geometry/section polars, propulsion, drag, trim and contact to a
declared training subset, preserving published mass, atmosphere and procedure.
Freeze the parameter set before the independent held-out run. Before slice 4, Claude selects and
transcribes additional POH rows absent from both the primary and already-used
held-out sets, with page/figure, units and chart-reading uncertainty. Claude seals the
row list and tolerance policy before Codex sees model residuals. Existing
channel tolerances apply where comparable; new uncertainty bounds need review
before measurement, never widening after a miss. Separate aerodynamic fitting
from wheel/brake fitting and do not fit noise to performance rows.

Publish per-row prediction, residual and provenance, not only a pass count.
Report stale/unavailable terrain and truncated horizons explicitly. For new
contact and strip math, compare intermediate forces and constraints diagnostically
alongside trajectory gates so the first divergence is inspectable. Run the full
legacy compatibility corpus: 8,715 checkpoints / 252,735 words with sorted SHA-256
`821a53d70a89f3060b37c147b7a9cf08a54a5e808ed949fd1061c2a25a3a99e3`, unchanged
old JSON bytes/hashes and v2 replay, plus current v3 M3 replay.

Each slice gets focused tests, clippy/fmt and full verify, then Claude's independent
review before merge. Full verify, release CPU bench and GPU/cockpit captures take
the shared heavy-job lock. Measure a representative release flight on this M4:
120 Hz tick wall time p50/p95/p99, including ground/strip/wind groups separately,
and memory allocations. The hard ceiling is p99 below 6 ms (8.33 ms tick budget). Also report the
ground solver's own cost; the expectation is well below 0.5 ms per tick, with a
larger value triggering investigation even below the total ceiling. Do not
publish performance claims from a debug build with other agents building. End M7 only after independent held-out validation and the
mouse-flown taxi/pattern and stall/spin assessments, not at the first green test.

## References and limits

- The current repository's `aerodynamics.rs`, `dynamics.rs`, M3 design notes and
  M4 `pavement.rs`/`surface.rs` are authoritative for the audited baseline.
- [NASA: Verifying Implementation of the Dryden Turbulence Model and MIL-F-8785
  Gust Gradient](https://ntrs.nasa.gov/citations/20190000875), Madden, 2018:
  primary source for filter and spectrum verification; discrete details still
  need transcription and unit tests in slice 3.
- [JSBSim ground-reaction interface](https://jsbsim-team.github.io/jsbsim/classJSBSim_1_1FGGroundReactions.html)
  and [friction implementation](https://raw.githubusercontent.com/JSBSim-Team/jsbsim/master/src/models/FGAccelerations.cpp)
  are comparisons for constrained contact and separate surface properties. This
  proposal is an original solver; no external solver code or dependency is copied.
- Community implementation experience is thin for aircraft tyre contact. The
  [Cocos fixed-timestep field report](https://dev.to/imagebear/cocos-creator-2d-physics-on-ios-notes-on-fixed-timestep-promotion-and-ccd-4j52)
  reinforces keeping render cadence and pause handling out of physical integration;
  it supplies no aerodynamic coefficients or aircraft validation data.
