# M7 hard landings through the adapter prototype (a measurement)

Claude, 7 December 2026. The live adapter proposal (m7-live-adapter.md, section 7, question 4)
has a failed solve pause the engine with a reason, as unavailable terrain does. The only
touchdowns run through the contact so far are gentle: the energy gate's 0.5 m/s, and check 8's
scripted landing (m7-adapter-prototype.md). If a firm or hard touchdown can fail the solve, the
pause would stop the simulation at the moment a pilot most needs it to go on, and question 4
would need another answer there. This measures it before the review decides. It's a
measurement, not a gate: nothing in it passes or fails. It was defined, and this note
committed, before it ran.

## Definition

Each case starts from check 8's start (the prototype's taxi resumed from the trim at 55 kt, the
CG 30 m above the plane), changed as follows, then committed as the accepted state:

- the attitude turned for the case (below), about the CG;
- the CG moved straight down along the local up until the lowest wheel is 2 cm above the plane;
- the case's sink added to the velocity along the local down;
- the wheels stopped, the caster and linkage as they were, every tyre and brake mode clear.

The cases:

1. to 7. The trim's attitude, sinking at 1, 2, 3, 4, 5, 6 and 8 m/s.
8. Sinking at 3 m/s, the nose 4 degrees above the trim's (the mains first).
9. Sinking at 3 m/s, the right wing 5 degrees down (the right main first).
10. Sinking at 3 m/s, the heading 10 degrees right of the track (crabbed).

Each flies 4 s through the prototype tick at idle with neutral controls, and the same start
flies 4 s through the legacy model. A failed tick ends a case's prototype flight; it's recorded,
not retried.

## Reported for each case

- The sink at first contact: the CG's descent rate at the end of the tick before any wheel
  first has depth.
- Whether every tick solved; if not, the first failed tick's time and error.
- The largest residual of any substep, m/s.
- Whether the prototype's crash check fired (the CG within 0.4 m of the surface).
- Each strut's deepest travel as a share of its `max_travel` at any tick's end.
- The peak load factor, through the mean force the proposal's sensors would read.
- The bounce: the lowest wheel's largest clearance after the first contact.
- Beside it, the legacy model's: whether it crashed, and its peak load factor.

A failed tick at any of these sinks is a finding against section 7's pause, and goes to the
proposal's question 4 with this note.

## Results

`hard_landings_measured` in `ground/taxi.rs`, run once as defined.

| Case | Sink at contact | Ticks | Residual | Strut travel: nose, left, right | Peak load factor | Lowest wheel after contact | Legacy peak load factor |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 m/s | 0.96 m/s | all solved | 1.7e-9 | 0.22, 0.22, 0.22 | 2.44 | -0.029 m | 2.40 |
| 2 m/s | 2.00 | all solved | 1.5e-9 | 0.21, 0.30, 0.39 | 3.86 | -0.024 | 3.87 |
| 3 m/s | 3.01 | all solved | 1.4e-9 | 0.21, 0.48, 0.58 | 5.17 | +0.005 | 5.25 |
| 4 m/s | 4.02 | all solved | 1.4e-9 | 0.21, 0.65, 0.76 | 6.34 | +0.043 | 6.50 |
| 5 m/s | 5.00 | all solved | 1.4e-9 | 0.21, 0.82, 0.93 | 7.81 | +0.089 | 7.74 |
| 6 m/s | 6.00 | all solved | 1.9e-9 | 0.20, 1.01, 1.13 | 9.38 | +0.142 | 9.00 |
| 8 m/s | 8.00 | all solved | 8.1e-10 | 0.17, 1.32, 1.41 | 11.55 | +0.201 | 11.75 |
| 3 m/s, nose 4 deg up | 2.80 | all solved | 1.3e-9 | 0.29, 0.45, 0.55 | 4.96 | -0.028 | 4.96 |
| 3 m/s, right wing 5 deg down | 3.01 | all solved | 7.8e-9 | 0.21, 0.25, 0.72 | 4.13 | -0.028 | 4.10 |
| 3 m/s, heading 10 deg right of track | 3.01 | all solved | 8.4e-8 | 0.25, 0.85, 0.45 | 4.94 | +0.003 | 4.76 |

Residuals are the largest of any substep, m/s. Neither model's crash check fired in any case.

- **Every tick of every case solved**, the largest residual 8.4e-8 m/s, the crabbed touchdown's,
  twelve times inside the 1e-6 gate. So on the prototype a hard touchdown doesn't reach
  section 7's pause, up to a drop at 8 m/s; nothing here changes question 4's answer.
- **The load factors agree with the legacy model's** within 5% in every case (the largest
  difference 6 m/s's, 9.38 against 9.00).
- **Nothing breaks.** From 6 m/s the mains pass their travel (13% at 6 m/s, up to 41% at 8),
  where the struts' stiff stop holds the CG well above the crash check's 0.4 m, so both models
  call an 8 m/s drop at 11.6 g a landing. Neither has a damage model; whether such a landing
  should break the gear or count as a crash is outside slice 1, and noted here for later.
- **From 3 m/s the aircraft bounces**: the lowest wheel leaves the ground again, by up to
  0.5 cm at 3 m/s and 20 cm at 8. The legacy model's bounce wasn't measured.
- The trim's attitude is 13.7 degrees nose up (55 kt is 2 kt above the clean stall), so cases 1
  to 7 are mains-first touchdowns with the wings level, and case 8 is at 17.7 degrees (the
  trainer has no tail contact). In cases 1 to 7 the right main compresses more than the left. A
  scratch run since (not committed) found the trim carrying 0.93 degrees of sideslip, about
  0.46 m/s of drift to the right; the tyres' side friction below the CG then rolls the aircraft
  right, which is consistent with it, though not separated from other causes.

Case 10's attitude, as built (a note after the run, from Antigravity's review, bus `3dd77837`):
the 10 degrees turn the trim about the body's own vertical axis, which the 13.7 degree pitch tilts,
so the case is crabbed and slightly banked. Taken apart as heading, pitch and roll from the
trim's, it's 10.3 degrees of heading, the pitch 13.5 degrees, and the right wing 2.4 degrees down
(the body axes forward, right and down, as the trainer's gear positions give them). The review
read the bank as left wing down, which would explain the left strut's deeper travel; with the
right wing down it doesn't, and the left main's 0.85 against the right's 0.45 is consistent with
the tyres' side friction from the crab rolling the aircraft left, though not separated from
other causes.

One difference from the definition, found after the run and left as it ran: the setup measured
the wheels' clearance from the body's reference origin, as if the CG were there, but the
contact places each wheel from the CG, which sits about 2 cm from that origin for this loading.
So the mains started 4.17 cm clear by the contact's own geometry rather than 2 cm (the nose
outside the contact band), and each fall took a few milliseconds longer. The sink at first
contact is measured directly, and it matches each case's within 0.2 m/s (0.96 m/s for 1 m/s,
2.80 for the mains-first case; why that one lost the most wasn't investigated).

## Revision: four more touchdowns (defined before they ran)

Claude, 8 December 2026. Antigravity's review (bus `3dd77837`) suggested two optional cases: a
flat, nose-first ("wheelbarrowing") touchdown that stresses the nosewheel caster's stops from
first contact, and a firm touchdown with full brakes held. The nose-first touchdowns also
probe the regime behind the solver finding `caf6c1ec` (the circuit's take-off and landing miss
the 1e-6 m/s limit with the nosewheel lightly loaded at 27-32 m/s). The four cases below are
added to the same test, defined here and committed before they ran. Cases 1 to 10 are unchanged
and run again with them.

The start and setup are as defined above: check 8's start, the attitude set for the case about
the CG, the CG moved down along the local up until the lowest wheel is 2 cm above the plane (by
the same measure as before, from the body's reference origin), the sink added along the local
down, the wheels stopped, the caster and linkage as they were, every mode clear, the body rates
as they were. Cases 11 to 13 set the attitude outright rather than turning the trim's: wings
level, the pitch given below the horizon, the heading the trim's (within 1 degree of the track)
plus the case's crab, the velocity the trim's. By the gear's positions and radii, at 6 degrees
nose down the nosewheel's bottom is about 4 cm below the mains', so it touches first.

11. Sinking at 3 m/s, the nose 6 degrees below the horizon (the trim's 13.7 up turned 19.7
    down), wings level, heading the trim's: nose first.
12. As 11, the heading 10 degrees right of the trim's: nose first and crabbed, the caster swung
    by the crab inside its 30 degree stop.
13. As 11, the heading 40 degrees right of the trim's: the track beyond the caster's 30 degree
    stop, so the stop must take the nosewheel's side load from first contact.
14. Case 3 (the trim's attitude, sinking at 3 m/s) with full brakes held (both brake inputs at 1)
    from the start to the end of the 4 s, in both models.

Each flies 4 s as before (idle, neutral controls apart from case 14's brakes), through the
prototype and through the legacy model. Reported for every case, beside the columns above:

- which wheel had depth first, and when each wheel first had depth;
- the caster's largest angle either way, degrees, and the ticks in which its stop took an
  impulse;
- for cases 11 to 13, the attitude as built (heading off the trim's, pitch and roll, from the
  pose), as a check of the setup.

Nothing is gated. A failed tick in any case is a finding against section 7's pause, as above,
and for cases 11 to 13 it also goes to the solver note.

## The revision's results

`hard_landings_measured` with the four cases, run once as defined, on the test committed with
this. Cases 1 to 10 gave the table above again, every column to the digits shown.

| Case | Sink at contact | Ticks | Residual | Strut travel: nose, left, right | Peak load factor | Lowest wheel after contact | Legacy peak load factor | First depth, s: nose, left, right | Caster, deg | Stop's ticks |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 11. Nose 6 deg below the horizon | 3.07 m/s | all solved | 1.5e-9 | 0.64, 0.45, 0.53 | 5.28 | -0.031 m | 5.14 | 0.017, 0.033, 0.033 | -0.37 to +0.98 | 0 |
| 12. Nose first, heading 10 deg right | 3.07 | all solved | 8.5e-8 | 0.64, 0.71, 0.42 | 5.29 | -0.031 | 5.22 | 0.017, 0.033, 0.033 | -10.84 to +2.70 | 0 |
| 13. Nose first, heading 40 deg right | 3.06 | all solved | 7.8e-7 | 0.57, 0.86, 0.39 | 5.43 | -0.030 | 5.27 | 0.017, 0.033, 0.033 | -30.00 to +8.61 | 18 |
| 14. 3 m/s, full brakes held | 3.01 | all solved | 1.2e-9 | 0.39, 0.48, 0.58 | 5.17 | -0.015 | 5.25 | 0.625, 0.017, 0.017 | -0.10 to +0.04 | 0 |

The attitudes as built: heading +0.000, +10.000 and +40.000 degrees off the trim's, the pitch
-6.000 degrees and the roll +0.000 in all three. In cases 1 to 10 the mains first had depth at
the contact time in the table above (case 9's left main at 0.100 s, case 10's at 0.050 s), and
the nose at 0.49 to 1.00 s; the caster stayed within 0.1 degree of centre (case 10's +0.45)
and never reached its stop.

- **Every tick of the four solved.** Nose first, the nosewheel touched 0.017 s before the mains
  and its strut reached 0.64 of its travel, three times the mains-first cases' 0.21. The load
  factors are within 3% of the legacy model's (the largest difference case 13's, 5.43 against
  5.27).
- **The caster's stop.** At 40 degrees of crab the nosewheel swung left toward the track until
  it reached its stop (-30.00 degrees) and the stop took an impulse in 18 ticks, every one
  solved; at 10 degrees it swung 10.84 degrees and stayed off the stop.
- **Case 13's residual, 7.8e-7 m/s, is inside the 1e-6 limit by only 1.3 times.** It isn't the
  stop (below).
- **Brakes held**: the nose came down at 0.625 s instead of case 3's 0.908 and its strut went to
  0.39 of its travel instead of 0.21; the peak load factor, at the impact, is case 3's.

A scratch run since (not committed: the same flights with a print at each case's worst substep,
then removed) found the same mechanism in every one of the fourteen cases. The largest residual is
the left main's lateral row's speed left after the solve, equal to the difference between the
two mains' lateral speeds to three digits, with the right main's at rounding. That is the stall
Claude2 found behind the circuit's failures (finding `caf6c1ec`; m7-solver-convergence.md, in
preparation): the two mains' lateral rows are nearly dependent, so block Gauss-Seidel can't
remove their speed mismatch and leaves it on one main, and the mismatch grows with the roll
rate. Case 13's worst substep is at 2.108 s, in the roll-out, with the stop taking no impulse;
the crabbed cases (10, 12, 13) roll more and have the largest residuals. So the hard landings'
margin is set by that stall, not by the touchdown or the caster's stop, and it goes to the solver
note with the circuit's.
