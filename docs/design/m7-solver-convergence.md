# M7 solver convergence: the mains' sideways rows (finding caf6c1ec)

Claude2, 8 December 2026. A diagnosis and a proposal for the lead's and Antigravity's review.

Nothing here changes a solve: the solver, the binding and every frozen tolerance (48 sweeps,
1e-6 m/s) are as they were. The capture, the replica and the trial below are test-only, and
the trial's switch is off unless a test sets it. Every number from the trial is exploration,
run before the gates were written; the gates' own results come from one run of (c) as
proposed, after this note's review.

Revised 8 December 2026: [Real terrain under the gear](#real-terrain-under-the-gear), a
measurement of (c) on KJAC's surface, defined and committed before it ran.

## The finding

Through the engine, the replay gate's circuit (m7-replay-gate.md, step 3) can't take off or
land: a contact solve ends `NotConverged` and the engine pauses. `replay_gate_landing_diagnosis`
flies the circuit at three seeds with roughness and one without:

| Case | Where | Tick, substep | Speed | Residual (m/s) |
| --- | --- | --- | --- | --- |
| rough, seed 172 | landing, nose coming down | 7430, 1 | 26.6 m/s | 1.9939e-6 |
| rough, seed 0 | landing | 7431, 3 | 26.6 m/s | 1.9645e-6 |
| rough, seed 7 | take-off, nose up | 4019, 2 | 32.1 m/s | 1.2642e-6 |
| smooth, seed 172 | landing | 7422, 3 | 26.6 m/s | 1.9872e-6 |

The taxi at 10 kt solves every substep.

## The systems

A test-only hook (`solver::capture`, `cfg(test)`) records each solve exactly as
`solve_with_stop` received it (the matrix A, the free speeds, the limits, any stop, the
energy) and what it returned. The integrator adds its mode pass, its static bits, the rows'
Jacobian, the free prediction and each strut's depth. The diagnosis writes each case's
failing tick and every solve whose residual reached 1e-7 m/s. A plain-Python replica of the
sweeps (`local`, `local_with_stop`, `disc`, `interior`, the residual and the workspace's
`hypot`) reproduces all twenty captured solves bit for bit, residuals and impulses, the
failures included. A solver test,
`the_mains_sideways_rows_stall_at_their_free_speeds_difference`, keeps the seed 172 system
and reruns it through the real solve at 2, 48 and 400 sweeps (a test-only `SWEEP_BUDGET`).

Seven systems in all: the four failures and the three solves of the four flights that
passed with a residual over 1e-7 (all at take-off). In every one:

- The nose is clear (tire limit 0), no brake is commanded, and only the two mains' tire rows
  can act. Both mains end inside their friction discs, so both sideways rows act as
  equalities. Every failure is a free solve (no stop) on the first mode pass.
- The mains' sideways rows (4 and 7) share their linear part bit for bit and differ only in
  their angular part, by a vector `dh` long along the plane's forward axis. Their correlation
  in the effective-mass metric is 1 - 1e-11 at the landings and 1 - 2e-9 to 1 - 7e-9 at
  take-off.
- The active 4 by 4 block (both mains' forward and sideways rows) has eigenvalues
  1.8e-14 (landing) or 3e-12 to 1.3e-11 (take-off), 3.5e-3, 0.113 and 0.115 kg^-1; the
  smallest one's eigenvector is (row 7 - row 4)/sqrt 2 to four digits.
- The free speeds' component along that eigenvector, `e.v`, needs an impulse of `e.v/lambda`
  to remove: 3e4 to 8e7 N s, against discs of 0.16 to 16.5 N s.

| System | Mains' disc use | 1 - correlation | dh (m) | Roll rate (rad/s) | dh x roll | abs(v4 - v7) | Residual at 2, 48, 400 sweeps |
| --- | --- | --- | --- | --- | --- | --- | --- |
| seed 172, landing | 0.58, 0.02 | 1.0e-11 | 1.18e-5 | 0.164 | 1.921e-6 | 1.921e-6 | 1.993917, 1.993917, 1.993917e-6 |
| seed 0, landing | 1.00, 0.94 | 1.0e-11 | 1.18e-5 | 0.153 | 1.799e-6 | 1.799e-6 | 1.964461, 1.964461, 1.964461e-6 |
| seed 7, take-off | 0.10, 0.45 | 7.3e-9 | 3.33e-4 | -0.0036 | -1.210e-6 | 1.210e-6 | 1.264212, 1.264211, 1.264204e-6 |
| smooth 172, landing | 0.82, 0.02 | 1.0e-11 | 1.18e-5 | 0.159 | 1.879e-6 | 1.879e-6 | 1.987224, 1.987224, 1.987224e-6 |
| seed 0, take-off | 0.10, 0.26 | 1.6e-9 | 1.55e-4 | 0.0031 | 4.75e-7 | 4.75e-7 | 4.731960, 4.731959, 4.731954e-7 |
| seed 0, take-off | 0.86, 0.94 | 2.8e-9 | 2.07e-4 | -0.0033 | -6.93e-7 | 6.93e-7 | 8.778416e-7, 8.778414e-7, 1.3e-17 |
| seed 172, take-off | 0.34, 0.90 | 2.0e-9 | 1.74e-4 | 0.0004 | 7.33e-8 | 7.33e-8 | 1.496713, 1.496713, 1.496711e-7 |

"Roll rate" is the airframe's rate about the plane's forward axis; `dh x roll` reproduces
`v4 - v7` to the digits shown. The residual is `sqrt 2 |e.v|` to three digits in all seven.

## The cause

**It isn't slow convergence; the sweeps stall.** Each system reaches its final residual on
the second sweep and holds it to eight digits through 400. In a sweep each main zeroes its
own sideways speed, but the two rows are the same to 1e-11, so whichever main is solved
second puts the difference `v4 - v7` back on the first. The impulses drift along the
near-null direction by about `residual / a44`, 1e-3 N s a sweep, so the stall ends only if
that drift reaches a disc's edge: the one system above that converges by 400 sweeps had both
mains at 86% and 94% of their discs.

**The difference is a height difference times the roll rate.** The assembly measures each
tire's rows at `p`, where its tread meets its surface: the lowest point `r` raised along the
normal by the strut's depth, or `r` itself when the wheel is clear (m7-contact-assembly.md).
That was chosen so that every tread on one plane slips in that plane alone and the mains'
sideways rows coincide; the bumps revision kept the rows on the plane under the field for the
same reason (m7-bumps-and-materials.md). Two cases break the premise:

- *The planes aren't one plane.* Each wheel's rows lie on the canonical surface sampled under
  that wheel. In the gate's world, `AnalyticTerrain::sample` returns the origin's normal
  everywhere but an ellipsoidal height at each point, so the mains' two planes are parallel
  and offset by the shell's curvature. The circuit lands 184.5 m north and 36.5 m west of the
  origin, heading 1.8 degrees left of north, where the curvature puts the mains' planes
  11.7 um apart; the rows give 11.8 um. `AnalyticTerrain` is the frozen test world of the
  golden corpus, the lifecycle replays and the app's tests, so this is a property the binding
  has to tolerate, as it has to tolerate real terrain, where two wheels on different facets
  have different planes.
- *A loaded tread above its plane keeps `p = r`.* With roughness, a strut stands on its
  roughened surface and can carry load while its tread is above the canonical plane. Its rows
  then act at the tread, the other main's on the plane. At seed 7's take-off the right main
  touches a bump 0.33 mm proud of the plane, and the near misses are the same at 0.15-0.21 mm.

Then the treads' heights along the shared normal differ by `dh`, the sideways rows differ by
`dh` times the roll axis, and a roll rate moves the treads across the ground relative to each
other at `dh` times the rate. A rigid tire can't allow it, and no impulse of the size the
discs allow removes it.

**Why touchdown and lift-off.** While either main slides sideways it sits on its disc's edge,
which isn't an equality, and the sweeps converge. In seed 0's landing the mains slid at
-0.109, -0.080, -0.052 and -0.025 m/s through four substeps, each converging to 1e-18; the
failing substep is the one in which both came inside their discs. At landing the nose comes
down at 0.32 rad/s and the airframe rolls at 0.15-0.16 rad/s; at lift-off the nose is up and
one main meets a bump. The taxi rolls slowly and its treads stay on the plane.

**The everyday floor is the same stall.** Most residuals in every flight are 1e-9 to 1e-8:
the same mismatch, smaller. That leaves the passing gates less margin than they appear to
have. The replay gate's taxi passes with 9.24e-7 m/s, from a mismatch of 9.51e-7: 8% inside
the limit. The lead's hard landings (m7-hard-landings.md, cbc7ea3) find the same stall in
all fourteen touchdowns, nose first included, and crab rolls the airframe enough to take a
nose-first touchdown crabbed 40 degrees to 7.8e-7 m/s on a flat plane.

## What can't fix it

The speeds' component along the near-null eigenvector `e` is `e.v + lambda e.x`, and any
impulses the discs allow change it by at most `lambda |x|`, 3e-13 to 4e-11 m/s here. With both
mains inside their discs a further per-wheel minimization zeroes each main's speeds, so it
moves one of them by at least `|e.v| / |e|_1`, about `|e.v| / sqrt 2`, half the stall,
whatever the impulses. For the four failures that floor is 0.98, 0.997, 0.63 and 0.994e-6 m/s:
even a perfectly symmetric split would pass three of them by under 2%. No start, order,
relaxation or number of sweeps gives them margin. On the replica:

| Candidate | Result on the seven systems |
| --- | --- |
| 400 sweeps | Unchanged but for the one system already near its discs' edges. |
| Each of the six block orders | The two landings and the take-off with the mains far from their edges fail in every order; seed 0's landing (mains at 100% and 94%) and two near misses converge in some. |
| Relaxation 0.5, 0.8, 1.2, 1.5 | 0.5 lowers each residual by a third and fails three; 1.2 converges seed 0's landing and fails three. |
| The stop's interior start, applied to free solves | Outside a disc in five (the mains' load exceeds the first main's disc); the same residual in the other two. |

**The exact minimum is a squeeze.** The problem as posed does have a solution: one main on its
disc's edge, sliding sideways at exactly the mismatch. Exact rational KKT solves give it for
all seven, the second main on its edge each time. It moves the sideways load between the
mains by up to the whole disc: at seed 172's landing the stall leaves 9.04 and 0.07 N s and
the exact minimum -2.73 and +11.84 N s, an internal squeeze of about 5.7 kN for one substep,
to stop a slip of 2 um/s. The bumps revision met the same squeeze and rejected it as the
model's, not the ground's (m7-bumps-and-materials.md). Solving the mains as one block would
find it; it would also publish it.

## Candidates

| | Candidate | Where | Result | Verdict |
| --- | --- | --- | --- | --- |
| (a) | More sweeps, another block order, relaxation, the interior start | Solver, offline on the replica | See [What can't fix it](#what-cant-fix-it): no variant gives the failures margin, because the floor is half the stall. | Rejected. |
| (b) | Solve the mains as one block, exactly | Solver, offline (rational KKT) | Converges by publishing the squeeze: up to 5.7 kN for a substep, to stop a slip of microns a second. | Rejected, as the bumps revision rejected it. |
| (c) | One plane for every tire's rows, with each tread point taken onto it | Binding and assembly | In the trial: all nine circuits fly (none today); with both mains inside their discs no residual is over 1e-15 m/s; every slice 1 gate's printed numbers agree with today's to the digits printed, but for the residuals and a few last digits. | Proposed. |
| (d) | A dependent-row rule in the residual: rows whose pivot is under `interior`'s 1e-9 act as one row | Solver | Not tried. | Changes what the frozen residual measures, so it's the user's decision. An alternative only. |
| (e) | A handover step: after each sweep, a tire on its disc's edge gives its sideways impulse to the other tire with the same sideways column | Solver, offline on the replica | The handover's systems (below) reach rounding by the fourth to sixteenth sweep instead of 2.9e-7 and 4.4e-7 at the 48th. | A change to the solver's algorithm, for a margin, not a failure: listed for review, not proposed with (c). |

Fixing the world isn't a candidate. `AnalyticTerrain` (crates/vfs-sim/src/terrain.rs), with its
constant ellipsoidal height and the origin's fixed normal, is the world the golden corpus (the
13 comparison tests and their sorted SHA-256), the lifecycle replays, the systems stage tests,
acceptance and the app's tests run on, and its bits are frozen legacy output. Its
inconsistency is a property of the frozen test world that the binding must tolerate, as it
must tolerate real terrain's height differences from wheel to wheel. The take-off failure
doesn't involve the world anyway: it comes from the binding on a bump.

## The trial

Everything in this section is exploration, run before the gates below were written; none of
it is a gate result. A test-only mode (`assembly::trial`, off unless a test sets it on its
thread, or `VFS_TRIAL_COMMON_PLANE` names one for a whole run) puts (c) into both bindings,
production's (`live::bind`) and the harness's (`Taxi::bind`), or one of its variants:

- *both*: (c) as proposed below;
- *plane only*: the one plane, but a clear tread keeps `p = r`;
- *signed only*: the signed depth, but each wheel's rows on its own canonical plane;
- *ECEF heights*: (c) with each wheel's height taken as `n.(x_wheel - P)` from ECEF points,
  as the trial first flew it.

A test-only stats sink (`VFS_SOLVER_STATS`) summarizes every solve on each test thread: the
residuals by decade, the five largest with their kind, the solve with the largest whole (and,
with `VFS_SOLVER_STATS_AT`, the solve with a given index), and for each solve in which two
tires' sideways rows are alike (correlation over 1 - 1e-6) and both end inside their discs,
the residual and the two rows' free-speed difference (the mismatch).

**The circuit.** `replay_gate_common_plane_trial` flies the replay gate's circuit through
production at seeds 172, 0, 7, 1, 2, 3, 4 and 5 with roughness and 172 without, and its taxi,
in every mode. Seeds 1 to 5 hadn't been flown before.

| Mode | Circuits through (of 9) | Where the rest fail | Largest residual, both mains inside | Largest mains' mismatch, both inside | Largest residual of any solve |
| --- | --- | --- | --- | --- | --- |
| as-is | 0 | 3 take-offs (seeds 7, 2, 5: 1.21-1.51e-6), 6 landings (1.86-2.12e-6) | 2.1e-6 | 2.0e-6 | 2.1e-6 |
| both | 9 | | under 1e-15 | 1.7e-16 | 4.4e-7 (the handover, below) |
| plane only | 6 | the 3 take-offs | 1.5e-6 | 1.9e-6 | 1.5e-6 |
| signed only | 0 | all 9 landings, seeds 2, 5 and 7 now past take-off | 2.1e-6 | 2.0e-6 | 2.1e-6 |
| ECEF heights | 9 | | 1.1e-10 | 1.0e-10 | 4.4e-7 |

With (c), 243 457 of the flights' 277 390 solves have both mains inside their discs, and
not one of them leaves a residual over 1e-15 m/s. Each half alone fails: the one plane
fixes the landings and leaves the take-offs on bumps, and the signed depth the reverse, as
the cause predicts. Taking the heights from ECEF points leaves a floor of 1e-11 to 1e-10 m/s,
the mismatch again: ECEF coordinates of 6.4e6 m carry about 1e-9 m of rounding into each
height, and that times the roll rate is the floor. Measured from the CG's height, the
wheels' heights differ by short body offsets alone and the floor is rounding.

The replay gate's taxi: worst residual 9.24e-7 m/s as-is, 1.0e-16 with (c).

**The suite.** The whole vfs-sim suite ran twice more with the sink on, as-is and with (c)
for the whole run. As-is all 124 tests pass. With (c) 121 pass, and the three that fail are
the assembly tests of the clear-wheel rule, restated [below](#the-tests-c-changes-by-design).
Each test made the same number of solves both ways: 5 500 095 outside the solver's own unit
tests, which build their systems by hand and don't change.

| | As-is | (c) |
| --- | --- | --- |
| Solves with two alike sideways rows both inside their discs | 5 483 275 | 5 481 682 |
| Of those, with a residual of 1e-12 m/s or more | 2 675 345 | 4 |
| Largest mismatch, both inside | 1.03e-6 m/s | 5.6e-16 m/s |
| Solves with a residual of 1e-12 m/s or more | 2 675 349 | 8 |
| Largest residual | 9.24e-7 m/s (the replay gate's taxi) | 2.92e-7 m/s (the static hold) |

The eight under (c) are four systems, three of them solved again by production's copies of
the prototype's gates. Each is one of the two mechanisms in
[The residuals (c) leaves](#the-residuals-c-leaves): the static hold's 2.92e-7 and a hold on a
2% grade at 8.6e-10 are the handover; the energy gate's 1.32e-8 and 1.8e-11 are a slow phase
before a brake reaches its limit.

The two runs' printed output, test by test, gives every slice 1 gate's measured numbers as-is
and with (c); they're tabulated in [Slice 1's gates](#slice-1s-gates-today-and-in-the-trial).
Every number agrees to the digits printed but the residuals, which fall to rounding, and a
handful in their last digit.

**How far the rows move.** For each wheel whose strut is compressed, the trial measured the
distance from where today's binding puts its rows' point to where (c) puts it. The largest
is 3.2 mm, at seed 0's circuit: a strut on a bump with its tread 3.2 mm above the canonical
plane, which (c) takes onto the plane. The planes' offset alone moves a point at most
0.26 mm (the nose, near the take-off 817 m south of the origin), and 0.04 mm in the taxi. In
the suite the largest is 0.15 mm (the take-off and landing tests). The bumps revision already
put the rows on the plane under the field, accepting that "the rows' point lies within
millimetres of the tread's"; (c) holds every loaded wheel to that.

**The parked kick.** In an early exploratory suite run with ECEF heights, the shimmy gate's
parked kick failed its check that "the angle never grows past the kick" (`taxi.rs`,
`a_nosewheel_kicked_into_its_stops_or_parked_stays_bounded`), from three tests. The check is
`envelope(1 s, 10 s) <= envelope(0, 1 s) <= max(abs(kick), 1 degree)`, on the caster's largest
angle off center in each window. `trial_parked_kicks` prints the angles in full, in degrees,
in each mode (the largest absolute angle in the first second, the largest from 1 to 10 s, the
angle at 10 s):

| Mode | Kick +5 deg | Kick -5 deg |
| --- | --- | --- |
| as-is | 4.99999999999434, 4.999999997721498, 4.999999997689965 | 4.999999999994511, 4.999999997747889, -4.999999997715248 |
| both, plane only | 5.0, 5.0, 5.0 | 5.0, 5.0, -5.0 |
| signed only | as-is, to every digit | as-is, to every digit |
| ECEF heights | 5.000000000001276, 5.000000000000571, 5.000000000000504 | 5.000000000001063, 5.00000000000073, -5.00000000000068 |

| Mode | Kick +3 rad/s | Kick -3 rad/s |
| --- | --- | --- |
| as-is | 0.6393965936342498, 0.6393965933157753, 0.6393965933098913 | 0.6578966520854305, 0.6578966517524281, -0.6578966517465544 |
| both, plane only | 0.6393965009917718, three times | 0.6578965581544585, three times |
| signed only | as-is, to every digit | as-is, to every digit |
| ECEF heights | 0.6393965168049687, 0.63939651680485, 0.6393965168048453 | 0.6578965773314467, 0.6578965773313183, -0.6578965773313081 |

The parked tire holds the caster, so the exact answer to a 5 degree kick is 5 degrees for
good, which is the check's bound: the check has no margin, and which side of it a run falls
on is the sign of a rounding-level motion. As-is the caster creeps in by 2.3e-9 degree over
10 s, and passes. With ECEF heights it creeps out by 1.3e-12 degree in the first second, and
fails. With (c) it doesn't move: the check passes with equality, in the trial and in the
suite. The 3 rad/s kicks turn the caster about 0.65 degree, a third inside their 1 degree
bound in every mode, and with (c) hold that angle exactly from the first second on: the
check's first half passes with equality there too.

That is a finding for the review, not a change in this note: (c) passes the gate as written.
If the gated run should put the angle above the kick by any amount, gate 6 fails and the
review decides. A two-sided criterion (the angle held within a stated tolerance of the kick,
which would also catch a forced recentering, which the design rules out) is one possible
restatement, for the review to weigh on its own merits.

## The residuals (c) leaves

With the stall gone, every residual over 1e-12 m/s left in the suite and in the trial's
flights comes from one of two mechanisms. Both are in today's solves, and neither involves
the mismatch. Each system named here was replayed on the replica bit for bit.

**The handover.** With (c) the largest residual in the circuit's flights is 4.4e-7 m/s, at
seed 7's roll-out, 2.3 times inside the limit, with one main on its disc's edge. Seed 7's
solve:

- The nose is clear; both mains brake at their brake limit (1.597 N s) and the right main's
  tire is on its disc's edge (1.592 N s): its brake asks 0.3% more than its tire can hold,
  so it skids, barely. The left main is at 62% of its disc.
- The mains' sideways rows are the same row (as (c) makes them), so how the sideways impulse
  is split between the mains changes no speed. Only the right main's disc cares: every unit of
  sideways impulse it carries is forward impulse it can't. The exact solution gives it none.
- The first sweep leaves the right main 0.061 N s of it, and each sweep hands a fixed
  fraction of what's left to the left main: 0.954 of it stays, sweep after sweep. The
  residual falls with it: 9.0e-6 after 2 sweeps, 2.4e-6 after 16, 4.4e-7 after 48, 3.6e-10
  after 200. It's convergence, not a stall, but slow: the closer the fraction is to 1, the
  less 48 sweeps take off.

The trial's other solves over 1e-12 have the same mechanism: seed 172's 2.0e-8 (the left
main braked on its disc's edge, 0.85 a sweep), seed 5's 5.8e-11 (the right main sliding on
its disc's edge, unbraked, 0.84 a sweep) and seed 172's 5.0e-12 at touchdown
(`VFS_SOLVER_STATS_AT=15179`: the right main sliding on its disc's edge, 0.78 a sweep). The
handover step takes all three to rounding. In the other
six flights and the taxi no solve leaves more than 4e-15.

This mechanism doesn't come from (c). It needs only two tires with the same sideways column
and one of them skidding on its disc's edge, which today's binding also has wherever the
mains share a plane. Today's static hold has it: its largest residual, 2.92e-7 as-is, is one
solve of the run-up (solve 360438 of the hold's thread, and production's copy of it). The
right main's brake at its 2.236111 N s limit asks 0.04% more than its tire's disc of
2.235240 N s, and the left main is at half its disc; the residual is 1.2e-3 after 2 sweeps,
5.3e-6 after 16, 2.9e-7 after 48 (0.91 a sweep) and 4.6e-13 after 200. As-is the mains'
sideways columns there differ by 2.6e-9 relative, with (c) by 2.5e-16; the residual is
2.9173e-7 as-is and 2.9180e-7 with (c). A hold on a 2% grade shows it too, with (c), at
8.6e-10 (the brake 0.3% over the disc, 0.79 a sweep).

The sweeps' budget and limit stay as they are, so the handover is a margin, not a failure,
wherever its starting share times its fraction's 46th power stays small. Nothing here
bounds that in general. Seed 7's solve, scanned over its right main's brake limit from
1.000001 to 1.1 times the tire's disc, leaves at most 5.93e-7 m/s after 48 sweeps, at 1.0029
times (seed 7's own is 1.0033): 1.7 times inside the limit. Below about 1.001 and above about
1.015 it ends at rounding. That is one system's family, not a bound; another system with a
larger first share could leave more.

**A candidate for it, offline only.** Because the two rows are the same, moving sideways
impulse from one main to the other changes no speed. After each sweep, if one of two tires
whose sideways columns of `A` agree to rounding is on its disc's edge, its sideways impulse
goes to the other, as far as that one's disc allows. On the replica, seed 7's solve then
ends at 2.5e-17 by its fourth sweep, and the static hold's (with (c)) at 5.5e-17 by its
sixteenth. As-is the static hold's columns differ by 2.6e-9, beyond rounding: the step needs
a looser test for "the same column" there and leaves 3.5e-10. That is a change to the
solver's algorithm (not its budget or limit), so it's listed here for review as candidate
(e), with its own gates if it's taken up, and not proposed with (c).

**A slow phase before a brake's limit.** The energy gate's largest residual with (c) is
1.32e-8 m/s, 76 times inside the limit: the aircraft parked with one main's brake on, the
caster on its stop, every tire inside its disc. The sweeps converge at 0.927 a sweep while
the braked main's brake impulse is inside its interval; it reaches its limit at sweep 37, and
from there they converge at 0.51 a sweep. Forty-eight sweeps leave 1.32e-8; sixty leave
4e-12. The same solve as-is (`VFS_SOLVER_STATS_AT=48804`) does the same, at the same two
rates to four digits, its brake reaching its limit at sweep 38, and returns 2.06e-8; then it
stops at 2.7e-10, the mismatch, where with (c) it goes on to rounding. With the rates the
same to four digits either way, the slow phase belongs to the system, not to where (c) puts
its rows. Which combination of rows sets the 0.927 wasn't traced: the three tires' rows and
the stop all act on the parked airframe's in-plane motion, a nearly dependent set, which is
the likely reason. The harness's run of the same gate has the mirror image, the other main
braked, at the same two rates: 1.8e-11.

Neither mechanism is a failure at the frozen budget anywhere the suite or the trial flies,
and the gates below name both rather than hide them.

## The proposal

Candidate (c), in both bindings (production's `live::bind` and the harness's `Taxi::bind`)
and the assembly, at every substep:

1. **One plane.** The canonical terrain is sampled once, under the CG (its latitude and
   longitude): its unit normal `n` and its point `P`. Every wheel's tire rows use that plane:
   `up = n`, and the wheel center's height above it is the CG's height `n.(x_cg - P)` plus
   `n.(R c)`, with `c` the center's body offset from the CG and `R` the attitude. Each wheel's
   height is the CG's plus a short offset, so the mains' heights differ by
   `n.(R (c_left - c_right))` alone, free of the rounding of 6.4e6 m ECEF coordinates. It's the
   canonical surface without the roughness field, which the bumps revision already chose for
   the rows ("the plane under the field, as the treads' common plane"), now sampled once rather
   than under each wheel.
2. **Signed depth.** Each tread point is taken onto the plane along `n`:
   `p = r + n depth`, with `depth` negative for a wheel above it. Today a clear wheel keeps
   `p = r` (m7-contact-assembly.md). `p` stays continuous through touchdown, since it
   is continuous in `depth`.
3. **The struts as they are.** Each strut stands on its own surface, the canonical sample
   under its wheel or its roughened surface on a field, which sets its depth, load, damper
   speed and so the friction discs' size. Without a field the struts' contacts become an
   assembly of their own, the same as today's, rather than the rows'.
4. **Nothing else.** The solver, its 48 sweeps and 1e-6 m/s, the materials (sampled under
   each wheel as now), the integrator and the world are unchanged.

With the mains' treads on one plane, `p_left - p_right` is the projection onto the plane of
the centers' offset, which lies along the spin axis, so it's parallel to the sideways
direction and the two sideways rows are the same row to rounding: the redundancy that
m7-contact-assembly.md built the rows for, and that the sweeps handle.

**Why the CG.** Every substep has one, whatever is in contact, so the plane doesn't switch
as wheels touch down or lift off, and it lies within the gear's footprint (the mains 0.25 m
behind it, the nose 1.4 m ahead). A point chosen by contact (the mains' midpoint, a
load-weighted center) would make the plane depend on the contact state.

**What it costs physically.** A loaded tire's friction acts up to a few millimeters from
where it acts today: lower, when its strut stands on a bump with the tread above the plane
(the trial's largest, 3.2 mm), or by the planes' offset (0.26 mm at most in the gates'
world). Its moment about the CG changes by the force times that distance, under 0.25% of the
friction's own moment, whose lever is the CG's height above the ground, about 1.3 m. The
struts' loads, their points and so their moments don't change. On real terrain a wheel
where the terrain's normal differs from the CG's slips in the CG's plane, so its friction
leaves its own plane by the angle between the two, as on the bumps, where the bumps revision
accepted 0.04 rad: measured on KJAC [below](#real-terrain-under-the-gear). And
a skidding pair whose rows are now the same row hands its sideways load over slowly (below).

### The tests (c) changes by design

(c) changes one stated rule: where a clear wheel's rows act. Today they act at its lowest
point `r`; under (c) at `r` taken onto the plane, `p = r + n depth`. The new rule is what puts
every tread's point on the one plane, the premise that makes the mains' sideways rows one row
(the cause above), and it keeps `p` continuous through touchdown. Three assembly tests state
the old rule. They failed under (c) in the exploratory runs, as they must, and nothing else
did. Each is restated here, before (c)'s gated run, to the new rule; each new assertion is
checked at the same tolerance and pins the same quantity as tightly as the old one, so none
is weaker:

1. `tilted_tread_uses_one_circular_geometry_and_tangent_frame` asserts "a clear wheel's tread is
   its lowest point": `depth < 0` and `surface_point_body == point_body`. Restated: "a clear
   wheel's tread point is taken onto its plane": `depth < 0`, and
   `surface_point_body == point_body + up_body * depth` exactly, and its height above the
   plane is 0 to 1e-14. The old assertion pinned the point exactly; so does the new one, at its
   new place. The test's other assertions (the circular geometry, the tangent frame, the spin
   entries) are unchanged.
2. `jacobian_transpose_is_virtual_work_and_the_physical_contact_wrench` builds the contact
   wrench's moment as `point_body x f`. Restated: `surface_point_body x f`, the point the rows
   act at, to the same 1e-14. Under today's rule the two points are the same for this test's
   clear wheels, so the restated test passes today as well. It is the general statement: today's
   test would be wrong for a compressed tread, where the rows already act at `p`.
3. `every_row_matches_finite_motion_of_the_marked_tread_point` follows the lowest point `r`,
   carried by the wheel's spin, the caster and the body, and checks each row's speed against
   its finite motion to 2e-9. Restated: the marked point is `p`, carried by the caster and the
   body, plus the tread's displacement by the wheel's spin at `r`: what the rows measure, as
   m7-contact-assembly.md defines them ("the wheel's own spin at its full radius"). For a clear
   wheel under today's rule `p = r`, and the restated motion is the old one; the tolerance and
   the three rows a wheel are unchanged.

No other test states the clear-wheel rule. `compressed_treads_slip_where_they_meet_the_surface`
covers loaded treads, which (c) doesn't change, and passes under (c) unchanged.

## Real terrain under the gear

Revision of 8 December 2026, at the lead's request: written, committed and pushed before it
ran, and run once.

Every gate below flies `AnalyticTerrain`, whose normal is the origin's everywhere, so none of
them measures what (c) costs where the terrain under the CG and under a wheel differ, which
step 6's KJAC taxi review will meet. This section measures it on KJAC's surface, beside what
today's binding does at the same places. It's a measurement, not a gate: nothing here passes
or fails (c) unless the review makes it a gate. The code is test-only and ignored, run by hand
in release: `kjac::under_the_gear_on_kjac`, and its geometry check on the harness's world,
`kjac::under_the_gear_geometry_on_the_harness_world`.

### The surface

KJAC's world surface as the material gate (kjac.rs) builds it, as the app does: the surface
golden test's fixture DEM tiles, the runway's patch and the pavement bake. A canonical sample
there (vfs-world's `SurfaceSnapshot::sample`) takes:

- its height bilinear in the DEM's texels at zoom 14, about 6.9 m at KJAC's latitude;
- blended to the runway's patch: flat across, linear along from one threshold's elevation to
  the other's, at full weight to 10 m beside the runway and 45 m beyond its ends, and fading
  over 120 m more;
- blended to the pavement's plane: the runway's grade along its axis, held flat beyond its
  ends, at full weight on every paved feature, and fading over 10 m beside it;
- its normal from central differences of those heights 8 m either side, east and north.

So the contact surface has no triangles: the DEM's triangles are the render mesh's, not what a
wheel samples. Its normal is continuous, a difference over 16 m, more than two texels, so a
texel's edge bends it but can't step it. The surface's creases are the blends' edges and the
pavement plane's two lines across the airport at the runway's ends. To say which of these the
measurement finds, every placement is measured on two more surfaces: the runway's patch
without the pavement bake (`surface(false)`, the material gate's other surface), and the DEM
alone.

### The stance

The trainer, with the factory aircraft's gear (crates/vfs-sim/src/aircraft.rs) and 144 kg of
fuel, standing after 15 s braked at idle on the harness's level plane (`Taxi::new` at heading
0: the static hold's run-up before its throttle ramps). From it come the CG's height above the
canonical plane under it and each wheel center's offset from the CG along the plane's forward,
right and down, the centers as the binding takes them (`Assembly::from_gear`, the caster as it
settled). The geometry check prints the stance: the CG 1.2969 m above the plane, pitched
-3.96 deg; the wheel centers 0.200 m (the nose) and 0.254 m (the mains) above it.

On KJAC the stance is carried to each placement and heading: the CG's canonical plane is
sampled under the placement (`n`, `P`); the CG stands on the ellipsoid's normal through the
placement, at the stance's height above that plane; the frame turns to the heading within the
plane; and each wheel center stands at its offset. Every wheel is loaded in the stance, so
every wheel counts as a loaded wheel. The geometry check runs the same code on the harness's
sloped plane, where every angle must be zero and every move under a micrometer.

### The placements

In the pavement bake's local meters, every 5 m (the material gate's spacing on its taxiways
and aprons; its runway's 25 m tightened to 5):

- **runway centerline:** from threshold to threshold;
- **runway edges:** 1 m inside each edge (the material gate's line), from threshold to
  threshold;
- **taxiway centerlines:** along each corridor's centerline, off the runway (the material
  gate's test);
- **aprons:** a 5 m grid over each polygon, more than 1 m inside it (the material gate's);
- **grass 10 m and grass 30 m:** along lines 10 and 30 m outside every paved edge (the runway's
  sides, each corridor's sides, each polygon's edges), kept where the nearest paved edge, the
  runway's or any feature's, is within 0.5 m of 10 or 30 m, and one to a square meter.

At each, 24 headings, every 15 degrees from true north. A placement where any of the three
surfaces gives any sample held fallback data (quality `Stale`) is dropped and counted.

### The numbers

For each placement, heading and wheel, with `n_w` and `P_w` the canonical sample under the
wheel's center, as today's binding takes it:

- **the angle** between `n` and `n_w`: how far (c) turns the wheel's rows out of its own
  plane;
- **`d`**, `(h_cg + n.(R c)) - n_w.(x_c - P_w)`: the wheel center's height above the CG's
  plane, as (c) takes it, less its height above its own plane, as today's binding takes it.
  It's what (c) moves the wheel's rows by along the normal, before any roughness.

And for each placement and heading, today's binding at the same place:

- **the mains' angle**, between their own normals `n_left` and `n_right`: today the mains'
  rows lie on planes this far apart, where (c) puts them on one;
- **`|d_left - d_right|`:** what (c) changes in the mains' heights relative to each other.

### Reported

For each category, for the nose and for the mains together:

- the median, the 99th percentile (nearest rank) and the largest of the angle and of `|d|`;
  the largest with where it is: local meters, heading, wheel, its distance from the nearest
  paved edge, its place along and across the runway, and the CG's sample's quality and tile;
- how many samples are over the marks below;
- the same three numbers for the mains' angle and for `|d_left - d_right|`;
- the largest angle and `|d|` on each of the two other surfaces;
- the attribution. Each sample over a mark (or, where none is, each at or above the
  category's 99th percentile, all wheels together) goes to the DEM's own relief where the DEM
  alone gives at least half the world's value at the same placement, heading and wheel; else
  to the runway's patch, where the runway's surface gives at least half; else to the
  pavement bake. A layer with more than half of them dominates.

### What counts as concerning

Decided before the run:

1. **On pavement** (the runway's centerline and edges, the taxiways, the aprons): any wheel's
   angle over 0.04 rad, the steepest tilt the bumps revision accepted for the rows
   (m7-bumps-and-materials.md), or any `|d|` over 10 mm, the roughness field's largest height
   under the profile, which gate 10 allows for the bumps.
2. **Beside the pavement** (grass 10 m and 30 m): the same marks, reported the same way. Step
   6's KJAC taxi stays on the pavement, so a mark there asks the review whether a gate leaves
   it, not whether (c) holds on it.
3. Today's mains' angle isn't marked: it's what (c) is compared with.

If anything is concerning, the review has to decide:

- whether (c) stands there as proposed, its angle and move accepted as the bumps revision
  accepted the field's;
- or whether the one plane should follow the gear rather than the CG: the plane through the
  three wheels' canonical points, each sampled under its wheel whatever is in contact, so that
  it doesn't switch either; or one plane for the mains alone, the nose on its own, since only
  the mains' rows stall. Either is a new candidate, with its own trial and gates, as (c) had;
- or whether what's found belongs to the world (a blend too short for the height it closes),
  a finding for the surface rather than the binding;
- and whether this measurement becomes a gate for step 6.

## Gates

Written before (c) exists outside the trial, and run once on (c) as written, at the frozen
48 sweeps and 1e-6 m/s. Nothing is adjusted after a result. The trial's numbers above are
exploration; these gates' results are the ones the review judges, and the note's revision
will report them beside the trial's. One change was made while drafting, before any gated
run: gate 3 first bounded the residual of the solves it looks at as well as their mismatch,
and the exploratory suite found the energy gate's slow phase (1.3e-8 m/s with both mains
inside, no mismatch), so gate 3 bounds the cause and gate 4 accounts for every residual.

1. **The circuit flies.** Through production, the replay gate's circuit with roughness at
   seeds 172 (the gate's), 0, 7, 1, 2, 3, 4 and 5, and without roughness at 172, each flies
   its script to the end with every contact solve converged. (Today all nine fail.)
2. **The replay gate passes as written.** All six of m7-replay-gate.md's checks, the circuit
   included, with its revisions, unchanged.
3. **The stall is gone.** In every contact solve the bindings build, in the whole vfs-sim
   suite and in gate 1's flights, in which two tires' sideways rows are alike (correlation
   over 1 - 1e-6) and both end inside their discs, the two rows' free-speed difference (the
   mismatch) is at most 1e-12 m/s. The cause predicts rounding, about 1e-16; 1e-12 is four
   orders above that and two below the ECEF-height variant's floor, so a regression to either
   failure shows. (Today: up to 2.0e-6 in the circuit, 1.03e-6 in the suite.) The solver's
   own unit tests build their systems by hand, today's failing system among them, and aren't
   the bindings' solves.
4. **Every residual accounted for.** Every contact solve converges at the frozen limit. The
   largest residual of each flight and test is reported beside its last run's, with its kind.
   Every bindings' solve with a residual of 1e-12 m/s or more is named, with its mechanism.
   The trial found two mechanisms over 1e-12, both in today's solves (the handover and the
   slow phase before a brake's limit), and four such systems in the suite. A solve over
   1e-12 that is neither is a finding the review sees before anything lands. Neither
   mechanism fails (c).
5. **Slice 1's gates.** The whole vfs-sim suite passes with its thresholds unchanged. The only
   assertions that change are the three restated above, in the words written there. Every
   slice 1 gate's printed numbers are listed beside its last run's, as in
   [the table below](#slice-1s-gates-today-and-in-the-trial), with the trial's column
   replaced by the gated run's.
6. **The shimmy gate's parked kick** passes as written ("the angle never grows past the
   kick"), and its angles are reported in full. In the trial (c) holds the kick exactly and
   passes with equality; if the gated run puts the angle above the kick by any amount, the
   gate fails, and that is a finding for the review, not a reason to restate it.
7. **Legacy untouched.** The golden corpus's 13 comparison tests pass with their sorted
   SHA-256 (821a53d7...a3a99e3) unchanged; `terrain.rs` has no diff; contact mode off flies
   the legacy path bit for bit (`production_flies_the_legacy_airborne_path_bit_for_bit`).
8. **Prototype and production agree.** The tests that hold the harness and production to the
   same bits pass, both bindings changed alike.
9. **Mutations.** Each of these, applied alone to (c), fails gate 1 or gate 3: the one plane
   without the signed depth (the trial: 3 take-offs fail); the signed depth without the one
   plane (all 9 landings fail); heights from ECEF points (gate 3's mismatch at 1e-10).
10. **How far the rows move.** Over gate 1's flights and the suite, no loaded wheel's rows'
    point moves more than 11 mm from where today's binding puts it: the roughness field's
    largest height under the profile (m7-roughness-field.md bounds the height by 2.855 times
    the RMS, and the profile's largest RMS is 3.5 mm: 10.0 mm), plus 1 mm for the planes'
    offset within 2 km of the world's origin. The bound comes from the field's definition, not
    from the trial, whose largest is 3.2 mm.

### Slice 1's gates, today and in the trial

Each gate's numbers as its test prints them, from the two exploratory suite runs on this
tree: as-is, and with (c) (`VFS_TRIAL_COMMON_PLANE`). The gated run replaces the right-hand
column. "The same" means the same to every digit printed. Both runs pass every gate.

| Gate (note) | As-is | (c), in the trial |
| --- | --- | --- |
| Static hold, 8 cases (m7-static-hold.md) | Drift 4.31e-6 to 2.26e-5 m, fastest 3.39e-7 to 6.40e-6 m/s, largest share of a limit 0.810; the hold's residuals at most 1.2e-16; the run-up's worst solve 2.92e-7 (the handover) | The same, but for some last digits (a drift 4.30e-6 for 4.31e-6, fastest 3.38e-7 to 6.39e-6 for 3.39e-7 to 6.40e-6, production's idle drift 8.50e-6 for 8.54e-6); the run-up's worst 2.92e-7, the same solve |
| Static hold, the infeasible case | Rolls 17.16 m ahead, 0.210 m across, at 4.71 m/s | The same |
| Steering, 4 turns (m7-taxi-steering.md) | Radius 10.268083, 4.591628, 10.228330, 4.356753 m; nosewheel 9.1534, 19.8364, -9.1879, -20.8077 deg; residual at most 8.3e-11 | Radius 10.268076, 4.591623, 10.228324, 4.356743 m (5 to 10 um tighter); nosewheel within 8e-5 deg; residual at most 7.9e-17 |
| Shimmy, rolling kicks | First 0.5 s 4.306, 4.326, 4.386 deg, then 0.003, 0.018, 0.008; residual at most 3.0e-9 | The same; residual at most 1.7e-16 |
| Shimmy, stop kicks | Widest 29.812, 29.819, 29.836 deg; from 5 s within 0.0016, 0.0008, 0.0001 deg; residual at most 3.1e-8 | The same; residual at most 5.7e-16 |
| Shimmy, parked kicks | Passes; +5 deg: 4.99999999999434, then 4.999999997721498 | Passes with equality: 5.0, then 5.0 ([above](#the-trial)) |
| Energy, 28 cases (m7-ground-energy.md) | Contact work at most 0 of its allowance in every case; worst solve 2.07e-7 (the stall) | The same, the totals to 0.1 J; worst solve 1.32e-8 (the slow phase) |
| Substep halving (m7-substep-halving.md) | Stopping +4.19e-6, ground roll -1.21e-6; residual at most 1.7e-9 | The same (the stop 78.852783 m for 78.852784); residual at most 5.1e-17 |
| Bumps: shake and loads (m7-bumps-and-materials.md) | Vertical 0.050 to 1.026 m/s² RMS; 1 tick unloaded and 1 sliding at 30 kt on grass; residual at most 1.2e-7 | The same, two loads in their last newton; residual at most 1.1e-16 |
| Bumps: rough-grass energy, crossing, parked | Work at most 0 of its allowance; every wheel onto grass at 34.200, 34.425, 34.408 s; parked drift 1.94e-4 m | The same, one load in its last newton |
| Bumps: the unblended edge (production) | Every substep solves; residual 1.2e-7 to 1.8e-7 | The same; residual 5.0e-17 to 6.4e-17 |
| Hard landings, 14 cases (m7-hard-landings.md) | Load factors 2.44 to 11.55, travels and lowest wheels as recorded; residual up to 7.8e-7 (nose first, crabbed 40 deg) | The same; residual at most 1.1e-14 |
| Touchdown frames (m7-frame-observations.md) | Slip ratios -1.004, -1.000, -1.000; loads 2236, 4578, 4541 N | The same; the frames' loads differ in their seventh digit (2236.29811 N for 2236.29809) |
| Take-off and landing (m7-adapter-prototype.md) | Lift-off at 36.55 s after a 486 m roll; landing roll 247 m; residual 2.5e-9 and 1.7e-7 | The same; residual 1.1e-16 and 2.0e-16 |
| Production as the prototype (m7-adapter-step2.md) | Identical through production, tick for tick | The same |
| The replay gate, taxi (m7-replay-gate.md) | Passes; worst solve 9.24e-7 (8% inside the limit) | Passes; worst solve 1.0e-16; the recorded query positions differ in their 13th digit |
| The replay gate, circuit | Fails at take-off or landing (this finding) | Flies, in all nine flights |

## What reruns and what moves

(c) changes where every loaded tire's rows act by up to millimeters, so every contact solve's
bits move. Nothing outside the M7 contact moves.

- **Moves, and reruns at its frozen thresholds:** every slice 1 gate (the static hold, the
  taxi steering, the shimmy, the energy, the bumps and materials, the substep halving, the
  hard landings, the touchdown frames, the take-off and landing checks), the adapter
  prototype's and step 2's gates through production, and the replay gate. Their measured
  numbers are re-recorded in their notes beside the old ones; their thresholds don't change.
  Gate 5 lists them.
- **Restated, before the run, as written above:** the three assembly tests of the clear-wheel
  rule.
- **Step 3's taxi margin** (m7-adapter-step3.md, 79fc4be): 9.24e-7 m/s today; the trial
  gives 1.0e-16.
- **The hard landings' stall** (m7-hard-landings.md, cbc7ea3): the fourteen touchdowns'
  residuals, up to 7.8e-7 today, are at most 1.1e-14 in the trial.
- **Step 4's gate 4** compares against the traces on the tree step 4 starts from
  (m7-adapter-step4.md, daef73e): if (c) lands first, its re-baselined traces are that
  reference, and this review is where their change is judged.
- **Doesn't move:** the solver (`solver.rs`: its sweeps, 48, its limit, 1e-6 m/s, and its
  algorithm), the integrator, the world (`AnalyticTerrain` and the golden corpus's bits),
  legacy flight, the materials and their identities, recordings' formats, and the
  app's rendering: contact mode is admitted only in tests (step 2's guard), so nothing the
  app draws moves.
- **Test-only code that stays:** the capture, the replica-matching solver test
  (`the_mains_sideways_rows_stall_at_their_free_speeds_difference`, which keeps today's
  failing system as data and doesn't move), the stats sink (`VFS_SOLVER_STATS`, and
  `VFS_SOLVER_STATS_AT` for one solve by index), the diagnosis and `trial_parked_kicks`. The
  trial's switch stays, test-only, as gate 9's mutation switch: (c) becomes the binding's
  only behavior, and the variants revert one half each.
