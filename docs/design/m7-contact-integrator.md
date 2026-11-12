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
material friction limits and commanded dynamic brake impulses. It must exclude
the old tangential tyre/brake force and include smooth normal support, bearing,
gravity, aerodynamic/propulsive, rotating-frame, gyroscopic and articulated
transport terms. This policy is NOT that aircraft predictor. No predictor pose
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

The instantaneous mass remains the previously reviewed on-axis rotor model.
This candidate does not provide the offset fork/wheel translational coupling
Claude identified in 28ffe695. A live articulated predictor needs explicit
unsprung mass/geometry and the parallel-axis contribution, or an independently
justified error bound. With trail 0.08 m and total caster inertia 0.06 kg m2,
`m * trail^2 < 0.06` alone requires offset mass below 9.375 kg, before its own
inertia. No such mass estimate is authored. None is invented here, and no
profile coefficient is changed. This remains a blocker for aircraft integration
and the physical steering/shimmy gates, not a passed handling result.

Checks cover constrained-pose rest with a fully balanced synthetic wrench,
brake overload without freezing, low-speed recapture, persistent lateral slip,
release/contact loss, airborne brake/body reactions, both caster stops,
constant-rate translation/rotation/wheel pose, late terrain rejection and exact
retry. The wrench check now includes a nonidentity attitude. The illustrative
rest fixture balances the external moment at the circular tread point, including
its radius; it is not a trainer static-hold fixture. Existing frozen physical
fixtures, solver tests and tolerances are unchanged. Full aircraft predictor,
geographic/material binding, linkage, v4 replay, pure frame observations and the
frozen physical/native performance gates remain separate integration work.
