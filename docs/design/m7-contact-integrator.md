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
are no cached impulses or previous-iterate warm starts. Up to two solves per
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
requires zero caster angle/rate and an assembly without that coordinate.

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
the omitted wheel-centre translation at full and zero fuel. The predictor
still needs the body-rotation and transport terms, followed by the physical
steering and shimmy checks. [Inertia buildup](m7-profile-revision.md#assembled-steering-inertia)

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
