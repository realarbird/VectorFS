# M7 ground energy with the engine off (slice 1)

Claude, 7 December 2026. Test-only, like the rest of M7. This is the fourth of slice 1's
ground gates (flight-model-m7.md, "Ground acceptance before tuning"): with the engine off,
contact and brake work is never positive past 1e-6 of the step's energy (or 1e-6 J,
whichever is larger), checked for touchdown, free rolling, locked-wheel braking,
differential brakes and steering at 0, 5, 15 and 30 kt. The bound was frozen in the design
before any of this ran, and no input was changed after a result. Antigravity reviews it.

## The measurement

`ground/taxi.rs`'s harness ([static hold](m7-static-hold.md)), level asphalt at 40 N 75 W,
the trainer with full fuel. For each speed it is brought straight to that speed under the
proportional-integral throttle hold of the steering gate (at 0 kt it stands 25 s with the
throttle closed), then the engine is cut: throttle closed and the shaft stopped. From that
same state each case runs 5 s:

- rolling free: pedals and brakes neutral;
- full brakes, both mains;
- the left brake alone (differential);
- full right pedal, then full right pedal with the right brake (steering);
- touchdown: the aircraft lifted 5 cm, sinking at 0.5 m/s, its wheels stopped;
- touchdown on full brakes, for locked-wheel braking. The trainer's brakes can't lock a
  rolling wheel on asphalt (each main's brake holds at most about 1 070 N at the tread,
  under a third of the 3 600 N or so its tyre grips with), so the only locked wheels this
  surface offers are wheels that meet the ground stopped, with the brakes on them while the
  tyres skid.

Each substep's contact and brake work, from the solver's diagnostics, is compared with
1e-6 of the aircraft's translational kinetic energy at the start of its tick (a lower bound
on the step's energy) or 1e-6 J. The solver itself refuses a substep that does more, so a
case passes only if every substep also runs through.

## Results

No substep of any case did positive work: the largest share of the allowance any substep
took is zero throughout, and every substep solved. The work in all over each case's 5 s,
J, and the speed after it, m/s:

| Case | 0 kt | 5 kt | 15 kt | 30 kt |
| --- | --- | --- | --- | --- |
| Rolling free | 0 | -9.1 (1.75) | -9.5 (6.84) | -10.3 (14.21) |
| Full brakes | 0 | -3 575 (0.00) | -31 428 (0.41) | -89 107 (7.84) |
| Left brake | 0 | -3 096 (0.02) | -21 337 (3.72) | -50 237 (11.06) |
| Full right pedal | -1.0 | -13.3 (1.72) | -34.8 (6.82) | -103.4 (14.12) |
| Right pedal and brake | -1.3 | -3 015 (0.02) | -20 281 (3.86) | -49 450 (11.07) |
| Touchdown | 0 | -94.0 (1.68) | -768.7 (6.67) | -2 995 (13.89) |
| Touchdown on full brakes | -0.1 | -3 484 (0.00) | -30 847 (0.25) | -89 497 (7.52) |

At 0 kt the aircraft is at rest and the contact holds it doing next to nothing; with the
pedal, the linkage turns the nosewheel against its holding tyre, whose impulses take about
1 J. Rolling free, the contact's impulses do about -2 J a second: what slows the aircraft
is the tyres' rolling resistance and the bearings' drag, torques opposing the wheels' spin
that the struts supply as loads (`ground/support.rs`, outside this measure), and the
airframe's drag. The brakes hold their wheels only once the aircraft has all but stopped
(at 5 kt, 385 of the 600 ticks with both brakes, 74 with the left alone); while it rolls
they slip within their kinetic limit, and a tyre slides only for 4 and 2 ticks in the 5 kt
differential cases. On touchdown the tyres skid for 4 to 8 ticks while the wheels spin up,
and with full brakes on they spin up the same way, against the brakes: at 15 and 30 kt no
brake holds at all.

## What it found

The first run failed, not on work but on convergence: braked on its left main at 5 kt, the
trainer slews left until its nosewheel castors onto its left stop, and there the solver
twice failed the 1e-6 m/s residual gate, refusing the tick. Each failing system was
captured and is now a solver test; both were the stop's:

1. the stop row and the nose tyre's lateral row are nearly parallel, and solved in turn they
   converged too slowly (2.1e-5 m/s after 48 sweeps);
2. as the aircraft stopped, with every tyre holding and the caster locked on its stop, the
   rows were singular and the sweeps contracted only 0.93 each (6.4e-6 m/s after 48).

Neither the residual gate nor the sweep budget moved. The solver now solves the stop with its wheel and starts a stop's solve
from its exact interior minimum, and the stop no longer reflects the caster, which had kept
a caster held on its stop chattering. Solves without an active stop are unchanged bit for
bit. The changes and their reasoning are in the integrator's
[stop revision](m7-contact-integrator.md#caster-stop-revision-claude-7-december-2026).

## Not covered

Grass, gravel and the other materials, roughness, and a wheel locked while rolling (which
needs a surface the brakes can out-grip). The work measured is the contact's and the
brakes' impulses, as the gate asks; the struts' loads and the airframe's aerodynamics act
on the coasting aircraft too but are outside it.
