# M7 static hold (slice 1)

Claude, 7 December 2026. Test-only, like the rest of M7: production admission is
still refused. This covers the first of slice 1's ground gates
(flight-model-m7.md, "Ground acceptance before tuning"): a braked trainer holds
still at idle, run-up and full power where the wrench is feasible, and slides
where it isn't. Antigravity reviews it.

## The harness

`ground/taxi.rs` puts the trainer and the authored profile
(`m7-ground-profile-revised.rs`) on an analytic plane at 40 N 75 W and steps it
through the 480 Hz integrator. Each substep binds the surface under each wheel
within 0.5 m of its tread, resolves the material, builds the assembly and mass
at the caster's angle, evaluates the struts (`ground/support.rs`), takes the
airframe's aerodynamic and propulsive wrench from the legacy evaluator (on a
copy whose wheels can't reach the ground, so none of its contact enters),
predicts, and hands the integrator the tyre and brake limits: the strut's load
times the substep, the material's friction, and the pedals' brake torque over
the wheel radius. After each tick it advances the engine, fuel and control
surfaces from the legacy derivatives. It is not the live adapter: no dependency
recording, no replay.

The systems-less trainer has no idle stop. With the throttle closed its engine
makes no torque and stops, so a tenth of full throttle (about 690 rpm) stands
in for idle. Run-up is 0.6 (about 1 810 rpm); full power settles at 2 344 rpm,
as the design's static audit has it (2 344.175 rpm).

## The gates

Full brakes from rest: 5 s at idle, the throttle run up over 5 s, 5 s to settle,
then 60 s held. Every substep of the hold must solve inside the frozen 1e-6 m/s
residual with the mains' tyres and brakes stuck and every impulse inside its
declared limit (tyre within its static disc, brake within 1.4 times its
torque). Over the hold the CG may drift no more than 0.02 m across the plane and
move no faster than 0.001 m/s.

| Case | Drift | Fastest | Residual | Largest share of a limit |
| --- | --- | --- | --- | --- |
| Level, idle, full fuel | 8.7e-6 m | 3.4e-7 m/s | 1e-17 m/s | 0.09 |
| Level, no fuel (engine stops) | 2.2e-5 m | 6.4e-6 m/s | 2e-17 m/s | 0.02 |
| Level, run-up, half fuel, heading 1.2 rad | 1.0e-5 m | 1.2e-6 m/s | 8e-17 m/s | 0.49 |
| Level, full power, heading 4 rad | 1.5e-5 m | 1.4e-6 m/s | 1e-16 m/s | 0.81 |
| Facing up 2%, full power | 7.4e-6 m | 1.2e-6 m/s | 1e-16 m/s | 0.69 |
| Facing down 5%, run-up | 4.3e-6 m | 1.1e-6 m/s | 1e-16 m/s | 0.72 |
| Across 5%, run-up | 6.4e-6 m | 1.1e-6 m/s | 1e-16 m/s | 0.64 |
| Across 2%, no fuel | 2.3e-5 m | 6.4e-6 m/s | 2e-17 m/s | 0.06 |

Infeasible: facing down 5% at full power, thrust and the grade ask about
2 250 N of brakes that hold 2 147 N at most. The brakes let go during the
run-up; over the 5 s checked after it the aircraft rolls 17 m forwards, reaching
4.7 m/s (1.2% of the distance sideways, from the propeller's yaw), its brakes
slipping within their kinetic limit and its tyres rolling, not skidding.

Seven mutations of the new code are each caught: the rows at the lowest point
(angular part, whole point, the caster swing), a clear wheel's point raised,
the depth's sign, the struts' depth off by 1 mm, and the downwash unfaded.

## Two findings

**The tyre rows were kinematically inconsistent.** At first every throttle
above idle failed the residual gate within a fraction of a second, at
1.0e-6 to 1.1e-6 m/s, and the creeping tyre then dropped out of stick. The
exact interior minimum showed why: two opposite lateral impulses of about
17 000 N s on the mains, a direction that moves the airframe almost not at all.
The rows measured slip at each wheel's lowest point, which in this model lies
under the surface by the strut's compression. With the airframe rolled, the
mains sit at different depths and a roll rate moves them across the surface
relative to each other by the depths' difference times the rate. No impulse can
remove that, so the sweeps stalled at it (about 1.06e-6 m/s here; a turn's roll
transient makes it far larger). The rows now measure slip where the tread meets
the surface ([assembly](m7-contact-assembly.md)), and the same runs converge to
1e-11 m/s or better. The solver is unchanged: an exact interior start was tried
and dropped, since consistent rows alone converge.

**The legacy tail's downwash rocks a parked aircraft.** With the rows fixed, the
idle hold still rocked on its struts at about 1.1 Hz, never damping, at up to
1.4e-2 m/s; at run-up 9e-2 m/s, and at full power it walked 4 m. An energy
audit found the airframe's aerodynamics feeding it about 0.7 W. The legacy
evaluator takes the tail's downwash as 0.38 of the freestream's angle of attack
at any airspeed. At rest that angle is the direction of the aircraft's slight
rocking motion, so it swings between near 0 and near 180 degrees each time the
motion reverses, and the propwash carries the swing to the tail: about 40 N and
120 N m, in phase with the motion. M7's ground branch now uses `evaluate_forces_faded_downwash`, the same evaluator
with the downwash faded in from rest by smoothstep to 2 m/s (a wing's downwash
grows with its lift, which vanishes at rest). At and above 2 m/s, which covers
the 5, 15 and 30 kt gates, it is the legacy evaluator exactly, and the legacy
path is unchanged to the bit. Slice 2's strip aerodynamics, with its own
propwash and downwash lag, replaces it.

## Remaining slice 1 gates

The 5 kt steering and shimmy gates pass ([steering and shimmy](m7-taxi-steering.md)), and
so does energy with the engine off at 0/5/15/30 kt ([energy](m7-ground-energy.md)), after a
revision of the caster's stop that leaves the solves here unchanged, and halving the
contact substep moves stopping distance and ground-roll time by a few millionths
([substep halving](m7-substep-halving.md)). Bumps and a material edge pass too, parked on
rough grass included ([bumps and material edges](m7-bumps-and-materials.md)), and KJAC's
queries agree with their sources' materials ([KJAC materials](m7-kjac-materials.md)).
Still to come: replay and the cockpit taxi review.
