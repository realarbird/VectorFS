# M7 taxi bumps and material edges (slice 1)

Claude, 7 December 2026. Test-only, like the rest of M7. flight-model-m7.md ("Materials
and taxi bumps") asks that the roughness field, disabled for the analytic solver gates, be
tested separately for suspension response, energy and boundary continuity. It sets no
numbers for those, so the gates below are proposed here and were frozen before any run.
Antigravity reviews them with the code.

## The surface

`ground/taxi.rs`'s harness ([static hold](m7-static-hold.md)) on its level plane at 40 N
75 W, the trainer with full fuel, gains an optional ground: the authored roughness field
(`ground/roughness.rs`, [field](m7-roughness-field.md)) with a recorded seed, and
optionally grass. The field's chart is east and north metres from the plane's origin.

- The canonical sample stays the analytic plane's asphalt (friction 0.8) except where the
  ground is grass: there the sample is the world's grass (friction 0.42), and the profile's
  grass entry applies (rolling coefficient 0.04, roughness 3 mm RMS, against asphalt's
  0.018 and 1.5 mm).
- Grass is either everywhere or beyond a straight edge. A wheel's material, so its tyre
  friction and rolling resistance, is the one under its centre: they step as it crosses.
  The roughness amplitude doesn't step: it blends from asphalt's to grass's over the field's
  16 m width centred on the edge, with the blend's own gradient.
- At each wheel the roughened surface point is the plane's point under the wheel centre
  raised by the field's height, and its normal is the plane's tilted by the field's
  gradient along the chart's axes (exact on the level plane the runs use). The wheel's
  depth is measured along that normal.
- Revised after the first run (see [What it found](#what-it-found)): each strut stands on its
  roughened surface, which sets its depth, the direction of its load and the speed its
  damper sees; the tyres' rows (their slip directions and the point where slip is measured)
  stay on the plane under the field, which every tread shares.

Without a ground the harness is as before: every earlier result must reprint unchanged.

## The gates

**Suspension response.** Straight at 5, 15 and 30 kt under the steering gate's
proportional-integral throttle hold, pedals neutral, on rough asphalt and on rough grass:
10 s to settle, then 20 s measured. Every substep inside the 1e-6 m/s residual gate; no
strut past its travel at any tick's end; on asphalt no wheel's load ever reaches zero; and
at each speed the CG's vertical acceleration (RMS over the 20 s) on grass exceeds that on
asphalt, the same field at twice the amplitude. Reported: that acceleration, each strut's
load range, and on grass any ticks with a wheel unloaded.

**Energy.** The energy gate's bound ([energy](m7-ground-energy.md)) on rough grass: from a
straight 5, 15 and 30 kt, the engine cut, 5 s rolling free and 5 s on full brakes; no
substep's contact or brake work above 1e-6 of the step's energy (or 1e-6 J), every
substep solved.

**Boundary continuity.** The bound surface first: along lines crossing the edge at 90 and
at 30 degrees, every centimetre over 40 m centred on the edge, the roughened height may
change between neighbouring points by no more than the profile's 0.04 grade times their
spacing, and the normal may tilt from the plane's by no more than atan(0.04). Then the
aircraft: straight at 15 kt under the throttle hold, crossing from rough asphalt onto rough
grass at 90 and at 30 degrees to the edge: every substep solved, no tyre sliding, no wheel's
load reaching zero. Reported: when each wheel crosses, its friction limit stepping, the
throttle the hold settles at either side, and the vertical acceleration before, across and
after the blend.

**Parked.** The static hold on rough grass: full brakes at idle, 5 s to settle, then 60 s
held, with its gates (drift no more than 0.02 m, speed no more than 0.001 m/s, residual).
The field is positional, so a parked aircraft must find nothing in it that varies with
time.

The field's seed is 0x4d375f62756d7073 for every run.

## Results

Run after the revision below; no gate's number moved. The largest residual in any substep
of any run is 1.8e-7 m/s.

**Suspension response.** 10 s to settle from rest, then 20 s measured. No strut passed its
travel; on asphalt no wheel's load reached zero; grass shakes harder at every speed.

| Speed | Surface | Vertical RMS | Mean speed | Throttle | Nose load | Left main | Right main | Unloaded / sliding ticks | Residual |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 5 kt | asphalt | 0.050 m/s² | 2.788 m/s | 0.108 | 1 932-2 492 N | 4 051-5 191 N | 4 081-5 078 N | 0 / 0 | 4.5e-9 m/s |
| 5 kt | grass | 0.085 m/s² | 2.568 m/s | 0.270 | 1 845-2 950 N | 3 546-5 530 N | 3 607-5 296 N | 0 / 0 | 2.7e-8 m/s |
| 15 kt | asphalt | 0.241 m/s² | 7.997 m/s | 0.107 | 1 520-2 776 N | 3 813-5 415 N | 3 923-5 362 N | 0 / 0 | 1.4e-8 m/s |
| 15 kt | grass | 0.523 m/s² | 7.746 m/s | 0.246 | 1 193-3 353 N | 2 962-6 248 N | 3 225-5 924 N | 0 / 0 | 8.6e-8 m/s |
| 30 kt | asphalt | 0.476 m/s² | 15.499 m/s | 0.183 | 866-2 922 N | 3 388-6 325 N | 3 407-6 233 N | 0 / 0 | 2.6e-8 m/s |
| 30 kt | grass | 1.026 m/s² | 15.140 m/s | 0.375 | 0-4 167 N | 1 977-7 290 N | 2 042-7 448 N | 1 / 1 | 1.2e-7 m/s |

At 30 kt on grass the nosewheel leaves the ground for one tick of the 2 400 (allowed on
grass, reported). The mean speed at 5 kt on asphalt is 8% over the target: the throttle
hold is still settling from its start at full throttle.

**Energy on rough grass.** No substep did positive work (the largest share of the
allowance is zero throughout), every substep solved, and no tyre slid. Work in all over the
5 s, and the speed after it:

| From | Rolling free | Full brakes |
| --- | --- | --- |
| 5 kt | -44.5 J (0.64 m/s) | -3 014 J (0.00 m/s; the brakes holding 412 of 600 ticks) |
| 15 kt | -47.2 J (5.66 m/s) | -26 855 J (0.04 m/s; holding 51) |
| 30 kt | -53.9 J (13.07 m/s) | -84 676 J (6.71 m/s; holding none) |

Grass's rolling coefficient, 0.04, takes about 0.4 m/s each second off the rolling-free
runs, through the struts' loads (outside the measured work, as on asphalt).

**Boundary continuity, the surface.** Passes. Crossing at 90 degrees the largest height step
over a centimetre is 2.17e-4 m (the bound is 4e-4) and the largest grade 0.0219; at 30
degrees, 2.04e-4 m and 0.0206. The material changes once on each line.

**Boundary continuity, the aircraft.** Passes, judged from 20 s at the user's decision
(below). As first written the test failed, at the run's start and not at the edge.

| Crossing | Each wheel onto grass (nose, left, right) | Before (-30 to -8 m) | Across (-8 to 8 m) | After (8 to 40 m) |
| --- | --- | --- | --- | --- |
| 90 degrees | 34.200, 34.425, 34.408 s | 0.242 m/s², 7.725 m/s, throttle 0.124 | 0.368 m/s², 7.667 m/s, 0.147 | 0.477 m/s², 7.444 m/s, 0.309 |
| 30 degrees | 36.158, 36.683, 36.067 s | 0.240 m/s², 7.723 m/s, 0.125 | 0.378 m/s², 7.613 m/s, 0.174 | 0.488 m/s², 7.629 m/s, 0.279 |

Each tyre's static friction limit steps from asphalt's 0.8 to grass's 0.42 as its wheel
crosses. From 20 s (at speed, at least 14 s before the first wheel crosses) to 40 m past the edge, no
tick has a tyre sliding or a wheel unloaded, at either angle; the residual is at most 1.8e-7
m/s. The aircraft drifts 15.4 m (90 degrees) and 14.0 m (30 degrees) to the left over the
run, as in the [halving](m7-substep-halving.md) roll, with the pedals neutral.

The test, though, starts the run from rest, 250 m (90 degrees) or 125 m (30 degrees) short of
the edge, and asserts over all of it. Its first 33 ticks (0.27 s, under 0.42 m/s) have the
nosewheel unloaded, and 32 of them a tyre not yet holding: the harness sets the trainer down
from its fixed starting height with the nosewheel clear. The same 33 ticks occur on smooth
asphalt with no roughness at all. The gate as frozen reads "straight at 15 kt under the
throttle hold, crossing"; the test's assertion was wider than that. Narrowing it after this
result was not for the implementer to do, so the scope went to the user, who chose on
7 December 2026 to judge the gate from 20 s and report the start. The test now asserts no
sliding and no unloaded wheel from 20 s, that every wheel crosses after 20 s, and that the
first 20 s still solve (largest residual there 7.4e-9 m/s); it prints the start's ticks.
Antigravity reviews the scope with the rest.

**Parked on rough grass.** Passes: drift 1.94e-4 m over the 60 s, fastest 1.71e-4 m/s,
residual 1.9e-15 m/s, every impulse at most 0.174 of its limit.

## What it found

As first written, each tyre's rows lay in its own roughened plane, and every rough run, the
parked one included, refused a substep early on the residual gate (5e-6 to 1.3e-5 m/s). On
one plane the two mains' sideways rows are the same row: both wheels stand on one axle line,
so a sideways speed at one is the same at the other. On rough ground they became nearly but
not exactly the same, differing by the treads' height difference times the roll rate and by
the tilt between their planes.

The first failing system (parked on rough grass, the nosewheel just clear) was captured and
swept without the 48-sweep budget. The sweeps reach the exact minimum after about 500: the
left main pushes sideways with 3.29 N s and the right with -3.49 N s, at its friction
limit, sliding sideways at 1.3e-5 m/s. To remove a 1e-5 m/s mismatch the two mains squeeze
each other with about 1 600 N each way, close to all their friction. Keeping the plane's
normal and raising only the height still failed (1.1e-6 m/s), through the height difference
alone. A real tyre takes such a mismatch in its sidewall's few millimetres of lateral give;
a rigid tyre can't, so the squeeze is the model's, not the ground's, and an exact solve
would publish it.

The solver and its gates did not change. The binding did: each strut stands on its
roughened surface, so a bump lifts the wheel, its damper sees the bump's rate, and its load,
along the tilted normal, pushes back on a wheel climbing it. The tyres' rows stay on the
plane under the field, as the treads' common plane. The field is sub-grid roughness, not a
change to the macro-height (flight-model-m7.md), a few millimetres high (grass 3 mm RMS)
and at most 0.04 steep, so the rows' point lies within millimetres of the tread's and their
directions within 0.04 rad of the tilted plane's. The roughness field note says the live
caller normalizes the roughened normal before the assembly; the struts' assembly still
takes it so. Without a ground the struts' contacts are the tyres', and every earlier result
is unchanged. This is a model change made after the first run's failure; Antigravity
reviews it with the gates.

## Not covered

Dirt and concrete, a wheel locked while rolling (grass's 0.42 still out-grips these brakes,
which hold only as the aircraft all but stops), turns on rough ground, and the step-halving
gate on roughness.
