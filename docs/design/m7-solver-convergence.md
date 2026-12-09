# M7 solver convergence: the mains' sideways rows (finding caf6c1ec)

Claude2, 8 December 2026. A diagnosis and a proposal for the lead's and Antigravity's review.

Until 9 December nothing here changed a solve. Since then the proposal, (f), is implemented
in both bindings and the assembly, in every build, and changes every contact solve's bits; the
solver and every frozen tolerance (48 sweeps, 1e-6 m/s) are as they were. The capture, the
replica, the stats and the switch below are test-only. Every number from the trial is
exploration, run before the gates were written; the gates' own results come from one run of
the proposal, (f), after this note's review.

Revised 8 December 2026: [Real terrain under the gear](#real-terrain-under-the-gear), a
measurement of (c) on KJAC's surface, defined and committed before it ran, then run once.
(c)'s cost is small on the runway and the taxiways, but up to 113 mm within 10 m of an
apron's edge, which the definition counts as concerning, and up to 185 mm on the grass beside
the pavement, which step 6's review crosses; the review decides
([below](#what-the-review-has-to-decide)).

Revised again 8 December 2026, at the lead's decision: (c) doesn't go to a gated run yet.
[Candidate (f)](#candidate-f-one-plane-through-the-gear), one plane through the three wheels'
ground points, is defined and committed before its trial, and trialled as (c) was.

Revised 9 December 2026: [(f)'s trial](#the-run-of-f). In the gates' world (f) does what (c)
does, but the shimmy gate's parked kick fails as written, by one unit in the last place of the
kick itself. On KJAC (f)'s angle to the wheels' own normals is over its mark on the aprons and
the grass, at a subset of the places where (c)'s move is over its own.

Revised again 9 December 2026, at the lead's decision: [the proposal](#the-proposal) is now
(f), with its [gates](#gates) rewritten for it. It says what (f) reads (nothing new), what
reaches its degenerate plane and how the flight ends there, and puts the parked kick's check
to the review. (c)'s proposal and its data stay as the record
([(c), the first proposal](#c-the-first-proposal)).

Revised once more 9 December 2026: gate 9's two mutations that hadn't been tried under (f),
flown as exploration before any gated run ([item 8](#the-run-of-f)). Both fail, as gate 9
predicts.

Revised 9 December 2026, after the review (Antigravity's answers, relayed by the lead, bus
43a9b027), and before the gated run: (f) is implemented as [the proposal](#the-proposal)
defines it, and the review's decisions are written in where they apply
([What the review decided](#what-the-review-decided)): the parked kick's check restated
against the kick as applied, with gate 6 following it; the three assembly tests restated;
the degenerate plane as a crash approved, with two notes; KJAC a reported diagnostic. Gates
11 and 12's tests are written with the change. All of it is committed before the gated run.

Revised 9 December 2026: [the gated run](#the-gated-run), once, on 6ae4085. Every gate
passes, and the replay gate's circuit, ignored since caf6c1ec, passes under (f). Ten solves
leave 1e-12 m/s or more, all the two named mechanisms, the largest 2.92e-7 (a handover); it
reproduces the trial's (f) exactly.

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
| (c) | One plane for every tire's rows, with each tread point taken onto it | Binding and assembly | In the trial: all nine circuits fly (none today); with both mains inside their discs no residual is over 1e-15 m/s; every slice 1 gate's printed numbers agree with today's to the digits printed, but for the residuals and a few last digits. On KJAC its rows miss the wheels' heights by up to 185 mm by the aprons. | Proposed first; replaced by (f), and kept as the record. |
| (d) | A dependent-row rule in the residual: rows whose pivot is under `interior`'s 1e-9 act as one row | Solver | Not tried. | Changes what the frozen residual measures, so it's the user's decision. An alternative only. |
| (e) | A handover step: after each sweep, a tire on its disc's edge gives its sideways impulse to the other tire with the same sideways column | Solver, offline on the replica | The handover's systems (below) reach rounding by the fourth to sixteenth sweep instead of 2.9e-7 and 4.4e-7 at the 48th. | A change to the solver's algorithm, for a margin, not a failure: listed for review, not proposed with (c). |
| (f) | One plane through the three wheels' ground points for every tire's rows, with each tread point taken onto it | Binding and assembly | In the trial: as (c) in the gates' world, but for the parked kick's check, which fails through the prototype by a unit in the last place of the kick itself. On KJAC its rows keep the wheels' heights to 3 mm, its plane tilted from the wheels' own by up to 0.148 rad, at a subset of the places where (c)'s rows miss. | Proposed. |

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

- *both*: (c), as first proposed ([below](#c-the-first-proposal));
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

Revised 9 December 2026, at the lead's decision after (f)'s trial: candidate (f), one plane
through the gear, in both bindings (production's `live::bind` and the harness's `Taxi::bind`)
and the assembly, at every substep. (c), proposed first, is kept below as written
([(c), the first proposal](#c-the-first-proposal)), with its trial and its KJAC data. (f) is
the answer to what (c)'s KJAC run found.

1. **The gear's plane.** Each wheel's center `x_i = x_cg + R c_i` (the caster's swing included)
   and the canonical sample under it give its ground point `Q_i`, at the sample's ellipsoidal
   height. The rows' plane is the one through the three: its normal `n`, the unit cross product
   of `Q_left - Q_nose` and `Q_right - Q_nose`, pointed up; its point `G`, their mean; and the
   CG's height above it, `h_cg = n.(x_cg - G)`. Every wheel's tire rows use it: `up = n`, and
   the wheel center's height above it is `h_cg + n.(R c_i)`. Every wheel is sampled whatever its
   height or contact state, as defined in [The plane](#the-plane).
2. **Signed depth,** as in (c): each tread point is taken onto the plane along `n`,
   `p = r + n depth`, with `depth` negative for a wheel above it.
3. **The struts as they are,** as in (c): each on its own surface (the canonical sample under
   its wheel, its normal included, or its roughened surface on a field), which sets its depth,
   load, damper speed and so the friction discs' size. Without a field the struts' contacts
   become an assembly of their own, the same as today's.
4. **A degenerate plane ends the flight as a crash** ([below](#the-degenerate-plane)).
5. **Nothing else.** The solver, its 48 sweeps and 1e-6 m/s, the materials (sampled under each
   wheel as now), the integrator, the world and the recordings are unchanged.

With the mains' treads on one plane their sideways rows are one row to rounding, and the
mains' heights differ by `n.(R (c_left - c_right))` alone, free of the rounding of ECEF
coordinates. (c) was proposed for those two properties, and (f) keeps them. Each wheel's ground
point lies on the plane, so its rows keep its own height, to second order in the plane's tilt
from its own; (c) carries the CG's plane out to it instead.

### What it reads

Nothing new. Both bindings already sample the canonical terrain under every wheel's center in
each bind, before the contact band is checked, at the latitude and longitude of `x_cg + R c_i`
from `Assembly::from_gear`'s geometry. (f)'s ground points are those samples' heights at those
points: the same expression on the same geometry, so the same points, bit for bit. The binding
takes the three samples first, builds the plane from their heights, and then builds each
wheel's rows and strut from its own sample. That is three samples a bind, as today, each with
the four extra resolves of its normal, which the struts use as they do now. No height-only read
is needed. The trial read each point a second time, in a pass of its own before the binding's
(six samples a bind): a cost of the trial only.

So the recordings are unchanged. A v4 recording keeps one terrain reference per distinct tile,
patch and quality, at the first probe that got it, and one material and one edge reference per
distinct answer (`RecordingTerrain` in `engine.rs`, and `recording.rs`). (f) reads at the
struts' points and asks for no material or edge, so it adds no reference and no probe: the
lists hold what the same flight's lists hold today. In the trial the replay gate's taxi records
the same 1 terrain reference, 2 materials and 2 edges, with the same identities, their probes'
positions moved in their 13th digit by the flight's own micrometers. (c), by contrast, reads
once more, under the CG, a point no wheel reads; near a tile's edge that read can be a tile's
first probe, or the only probe of a tile no wheel touches.

### The degenerate plane

`|m|`, twice the area of the ground points' triangle, is 4.0 m^2 level, and at least that times
the cosine of the gear's tilt from the horizontal ([The plane](#the-plane)). It falls under
0.4 m^2, a tenth of level, only past about 84 degrees of bank or pitch. With no wheel inside
the contact band nothing reads the plane. With one inside, the plane isn't defined well enough
to slide on. The trial refused the substep with an error (`InvalidInput`), which ends the
engine's step (`SimulationEngine::step`) with an error and leaves the state as it was; the
definition's "fails the tick as a failed solve does" would pause it (`GroundSolveFailed`), and
resuming retries the same state. Either way a flight that reached the pose could leave it
only by a reset. No run of the trial reached it.

What reaches that pose first: nothing. The model has no contact for the airframe, only for the
three wheels, and the crash rule ends a flight when the CG comes within 0.4 m of the terrain's
ellipsoidal height. At 84 degrees of bank, pivoting on a main inside the band, the CG is 1.32 m
above that wheel's center, so 1.3 m or more above the ground while the low wingtip is 3.3 m or
more below it. At 84 degrees nose up, on the mains, the CG is 0.36 m above their centers, 0.66
m or more above the ground, while the tail is 3.1 m or more below it. A ground rollover past
about 84 degrees of bank, pivoting on a main, reaches the pose with the CG still above the
crash rule's 0.4 m, and so does a tail-sit past 84 degrees.

Proposed: such a substep ends the flight as crashed. The binding reports the degenerate plane
instead of building the rows, and the tick's substep loop ends as the crash rule ends it: the
state is marked crashed, the substeps already flown stand (if it is the tick's first, the tick
ends at the state it started from), and the engine pauses with its existing
`PauseReason::Crashed`. A reset is the way on, as after any crash. That is a production behavior
once contact mode is admitted, so it's for the review and the user.

Approved by the review as proposed (bus 43a9b027): twice the area under 0.4 m^2, or not a
number, with a wheel inside the band ends the flight as crashed; with no wheel in the band the
flight flies on. With two notes:

- (a) 0.4 m^2 is a tenth of the trainer's level gear triangle, about 4.0 m^2 (the nose 1.65 m
  ahead of the mains, the mains 2.44 m apart). For another aircraft the bound would be a tenth
  of its own level twice-area.
- (b) Past about 96 degrees (inverted) the twice-area can rise back over 0.4 m^2, the
  triangle's normal `m` turned down, against the CG's up, before the binding turns it up.
  Gate 11 stays as specified for slice 1, and this is noted.

As implemented, in both bindings: each wheel's strut and material are still bound inside the
band, its rows not, and the binding reports the plane degenerate
(`assembly::DEGENERATE_TWICE_AREA_M2`). The substep isn't solved: the tick's state goes back to
where it was before that substep's systems step, marked crashed, as the crash rule's check
after a substep marks it. The force the airframe feels without the tires (the masked
aerodynamics and the struts' support) is still read at the pose, so the engine's sensors read
it there after the crash, as they do with no mean force held; a frame observation there
reports no tire in contact, each wheel's material still found. The bare harness, which has no
crash rule (`Taxi::new` without the prototype), refuses such a substep with an error instead.

### Why the gear's plane, not the CG's

In the gates' world the two do the same: (f)'s trial did what (c)'s did, every circuit flying
and every residual over 1e-12 m/s one of the two mechanisms (c) leaves, in the same systems
([What (f)'s run found](#what-fs-run-found)). On real terrain they measure one disagreement,
the world's normals, central differences 16 m wide, against its heights under the gear, 2.0 to
2.4 m apart, and resolve it differently. (c) follows the normal under the CG, so by KJAC's
aprons its rows miss the wheels' heights by up to 185 mm. (f) follows the heights, so its rows
keep them to 3 mm, and the disagreement shows as the tilt of the plane the tires slide on, up
to 0.148 rad, at a subset of the places where (c) is over its own mark. The heights are where
the ground is, and the struts already stand on them. And:

- (f) reads nothing new ([above](#what-it-reads)); (c) reads one more sample a bind.
- (f) takes nothing from the world's normals for the rows; the struts keep them. The world's
  surface golden test pins the normal to 1e-8, so changing it is a frozen fixture change (the
  lead's note, m7-world-contact-surface.md), and (f) doesn't depend on whether it changes.

### What it costs physically

In the gates' world, little. A loaded tire's rows move at most 0.051 mm in the smooth circuit
and 0.029 mm in the suite (0.26 and 0.15 mm under (c)); on a bump the roughness field's height
dominates, 3.4 mm at most, as under (c) ([item 6](#the-run-of-f)). The rows tilt from the
wheels' own planes by under 2e-4 rad within 1.3 km of the origin. The struts' loads, their
points and so their moments don't change.

On real terrain the rows lie in the gear's plane, at the angle between `n` and the wheel's own
normal, from the plane its strut pushes along: up to that angle's sine of the tire's friction
acts along the strut's normal rather than across it. On KJAC's runway and taxiways the angle is
the geoid's slope, 2.9e-5 rad, at the median, and 2.4e-3 at most (at the runway's thresholds).
By the aprons it reaches 0.101 rad, on the grass 10 m out 0.148 and 30 m out 0.083, over the
0.04 rad the bumps revision accepted. Those come from the world, not the binding: by the aprons
and 10 m out, the pavement bake's blend, which the world note's A1 removes if it lands (the
user's call; on the lead's prototype the aprons' largest falls to 0.0135 rad,
[below](#what-the-world-sides-fix-would-leave)); 30 m out, the DEM's own relief, which stays,
since terrain across 2.4 m is not its 16 m average. The review decides whether the tilt is
acceptable ([below](#what-the-review-has-to-decide-under-f)).

### The tests (f) changes by design

The same three assembly tests as (c), restated in the words written for (c)
([The tests (c) changes by design](#the-tests-c-changes-by-design)), "its plane" being the
plane the wheel's rows are given: (f) changes the same rule, where a clear wheel's rows act, in
the same way. The three build their wheels' surfaces by hand, so the restatements don't depend
on which candidate makes the plane. They failed under (f) in the trial, as they must, and no
other assembly test did.

Restated so with (f)'s implementation, before the gated run, as the review approved (bus
43a9b027), each with a comment citing this section; no other assertion or tolerance changes.

### The parked kick's check, for review

The shimmy gate's parked kick (m7-taxi-steering.md;
`a_nosewheel_kicked_into_its_stops_or_parked_stays_bounded`, and its runs through the prototype
and production) checks "the angle never grows past the kick" as
`bound <= angle.abs().max(1.0)`: the largest angle in the first second against the nominal
kick, 5 degrees. The test applies the kick as `(settled + 5 degrees) - settled` and measures
the angle from `settled`, so the kick is 5 degrees only to within a unit in the last place. In
the trial (f) holds the kick exactly through both bindings, but through the prototype the kick
comes out at 5.000000000000001 degrees, and the check fails by that unit
([item 5](#the-run-of-f)). (c) passes only because its kick happens to round to exactly 5.0,
and as-is because the caster eases back by 6e-12 degrees. The check has no margin for the
kick's own rounding, so with either candidate which side of it a run falls on is fragile under
any change of bits. Under M7's rules a gate isn't loosened after it fails: the assertion is
unchanged, on the trial branch and until the review decides.

The question for the review, before the gated run: whether to restate the check. Recommended:
against the kick as applied, `bound <= k.start.abs().max(1.0)`, with `k.start` the kick the
test already measures and prints. That is the check's stated intent, and it's as tight as the
old check, with no tolerance. In the trial every run, as-is, (c) and (f), through both
bindings, is within it. The other option is the nominal angle with a stated tolerance, such as
1e-12 degrees. It's a slice 1 gate already on main, so the user sees the restatement too. Gate
6 follows whichever the review decides; either way the gates re-baseline under (f), as they
would have under (c).

The review's decision (bus 43a9b027): restated against the kick as applied,
`bound <= k.start.abs().max(1.0)`, with no tolerance. It is restated so with (f)'s
implementation, before the gated run, in the one function that the harness's, the
prototype's and production's runs of the parked kick share, and gate 6 follows it. The lead
puts the restatement to the user, a slice 1 gate on main being changed.

## (c), the first proposal

As proposed on 8 December 2026, before the KJAC measurement, and kept as written: it is what
(c)'s trial and the KJAC run measured. [The proposal](#the-proposal) replaced it on 9 December.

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

### The run

One run, on a91cc32 (the definition's commit), in release, in 7 s: 12,120 placements, none
dropped, at 24 headings, 872,640 wheel samples. KJAC's airport lists its runway once per
direction, so the runway's placements come once from each end; its 1,922.6 m isn't a
multiple of 5 m, so the two sets interleave and the runway is placed about every 2.5 m. That
is how the definition reads on this airport and is reported, not changed.

The stance, as the geometry check printed it: the CG 1.2969 m above the plane, pitched
-3.96 deg, rolled 0.009 deg, the caster at 0.19 deg; the wheel centers 0.2004 m (the nose)
and 0.2542 and 0.2545 m (the mains) above the plane; their offsets from the CG (forward,
right, down) (1.343, 0.000, 1.097), (-0.308, -1.220, 1.043) and (-0.308, 1.220, 1.042) m.

**The angle** between the CG's normal and each wheel's, in rad:

| Category | Placements | Nose: median, p99, max | Mains: median, p99, max | Over 0.04 rad |
| --- | --- | --- | --- | --- |
| Runway centerline | 770 | 2.115e-7, 2.120e-7, 7.148e-4 | 1.982e-7, 1.987e-7, 6.706e-4 | 0 |
| Runway edges | 1,540 | 2.115e-7, 2.120e-7, 7.148e-4 | 1.982e-7, 1.987e-7, 6.706e-4 | 0 |
| Taxiway centerlines | 921 | 2.115e-7, 3.370e-5, 5.062e-4 | 1.982e-7, 3.352e-5, 4.749e-4 | 0 |
| Aprons | 3,595 | 2.116e-7, 1.425e-2, 2.875e-2 | 1.983e-7, 1.335e-2, 2.695e-2 | 0 |
| Grass 10 m | 2,856 | 3.759e-4, 2.022e-2, 3.834e-2 | 3.507e-4, 1.899e-2, 3.605e-2 | 0 |
| Grass 30 m | 2,438 | 4.928e-4, 7.223e-3, 1.396e-2 | 4.624e-4, 6.773e-3, 1.311e-2 | 0 |

**The move `|d|`**, in mm:

| Category | Nose: median, p99, max | Mains: median, p99, max | Over 10 mm |
| --- | --- | --- | --- |
| Runway centerline | 0.02998, 0.03924, 4.075 | 0.02776, 0.03682, 3.824 | 0 |
| Runway edges | 0.02998, 0.03924, 4.075 | 0.02776, 0.03682, 3.824 | 0 |
| Taxiway centerlines | 0.02999, 0.03923, 0.1394 | 0.02777, 0.03681, 0.1307 | 0 |
| Aprons | 0.03186, 43.88, 113.3 | 0.02956, 41.09, 106.5 | 14,628 of 258,840 (5.7%) |
| Grass 10 m | 0.9876, 76.58, 184.9 | 0.9287, 71.71, 172.0 | 60,954 of 205,632 (30%) |
| Grass 30 m | 1.143, 45.13, 88.83 | 1.067, 42.33, 83.32 | 17,290 of 175,536 (9.9%) |

**Today's binding** at the same places: the angle between the mains' own normals (rad), and
`|d_left - d_right|` (mm), today's offset between the mains' planes, which (c) removes:

| Category | Mains' angle: median, p99, max | `\|d_left - d_right\|`: median, p99, max |
| --- | --- | --- |
| Runway centerline | 3.836e-7, 5.942e-5, 1.295e-3 | 0.05455, 0.07125, 4.562 |
| Runway edges | 3.836e-7, 5.941e-5, 1.295e-3 | 0.05455, 0.07125, 4.562 |
| Taxiway centerlines | 3.836e-7, 2.645e-4, 5.551e-4 | 0.05456, 0.07124, 0.2526 |
| Aprons | 3.839e-7, 2.549e-2, 5.061e-2 | 0.05494, 80.02, 193.1 |
| Grass 10 m | 6.532e-4, 3.661e-2, 6.649e-2 | 1.701, 116.3, 273.4 |
| Grass 30 m | 8.960e-4, 1.249e-2, 2.512e-2 | 1.966, 78.23, 162.0 |

**Where the largest are.** On the runway, at its ends: the largest angle 2.6 m inside the
north threshold, the largest move at the south threshold, today's largest at the north end.
On the taxiways, 7.5 m short of the line through the runway's north end, 66 to 91 m beside
it. On the aprons, the largest move at (-143.5, -890.5) (bake meters east and north of its
origin), the nose at heading 90, 1.2 m inside an apron's edge, 188.5 m beside the runway and
77 m along it from its south threshold; the largest angle at (16.5, -785.5), 2.5 m inside an
apron's edge, 304 m beside the runway. On grass 10 m, the largest move at (-157.7, -896.7),
the nose at heading 270, by the same apron; on grass 30 m at (144.0, -67.4), 183 m beside the
runway's middle. At every largest value the
CG's sample is `Patched` on the pavement and `Dem` on the grass, in tiles 14/3151/5982,
14/3152/5981 and 14/3152/5982.

**The other surfaces' largest** (angle rad, `|d|` mm). The runway alone, without the bake:
7.148e-4 and 4.075 on the runway's centerline and edges, the same as the world's; 1.362e-2
and 101.9 on the taxiways' placements; 1.837e-2 and 196.7 on the aprons'; 1.518e-2 and 82.90
on grass 10 m; 1.396e-2 and 88.83 on grass 30 m, the same as the world's. The DEM alone:
4.549e-3 and 30.34, 3.960e-3 and 22.61, 1.362e-2 and 101.9, 1.837e-2 and 196.7, 1.518e-2 and
82.90, and 1.607e-2 and 97.59, in the same order.

**The attribution**, as defined:

| Category | Angle: samples, DEM / runway / pavement | `\|d\|`: samples, DEM / runway / pavement |
| --- | --- | --- |
| Runway centerline | 555 at or above p99: 539 / 16 / 0 | 555 at or above p99: 486 / 69 / 0 |
| Runway edges | 1,109 at or above p99: 1,083 / 26 / 0 | 1,109 at or above p99: 934 / 175 / 0 |
| Taxiway centerlines | 664 at or above p99: 650 / 14 / 0 | 664 at or above p99: 663 / 1 / 0 |
| Aprons | 2,589 at or above p99: 91 / 0 / 2,498 | 14,628 over 10 mm: 1,913 / 1 / 12,714 |
| Grass 10 m | 2,057 at or above p99: 69 / 0 / 1,988 | 60,954 over 10 mm: 11,792 / 8 / 49,154 |
| Grass 30 m | 1,756 at or above p99: 1,756 / 0 / 0 | 17,290 over 10 mm: 17,290 / 0 / 0 |

On the runway and the taxiways the rule doesn't say what it was meant to. Their top 1% sit at
the floor (2.1e-7 rad, the ellipsoid's curvature over a wheel's 1.3 m; 0.039 mm, the geoid's
slope, below), and the rule gives them to the DEM because the DEM alone is rougher at the
same places, not because the DEM is what the world shows there. The rule was written for
values above the floor and is reported as it ran. Their largest values are the runway
patch's: the runway alone gives the same largest angle and move, at the runway's ends, where
the patch holds the surface flat beyond each threshold.

### What the run found

Taken apart after the run (`kjac::under_the_gear_diagnosis`, test-only, ignored): diagnosis,
not a second measurement, with the measurement's own code and nothing changed. At each case,
at the run's printed position (to 0.1 m): `d`; the slope of the CG's plane (its normal's, east
and north); the surface's own slope over 1 m; and the surface's rise from the CG's ground point
to the wheel's, from which `rise - slope.offset` predicts `d`:

| Case | `d` | CG's plane's slope | Surface's slope over 1 m | Predicted `d` | Heights 8 and 4 m west, 4 and 8 m east |
| --- | --- | --- | --- | --- | --- |
| Aprons, largest: nose, heading 90 | -114.5 mm | 0.0821, -0.0020 | 0.0020, 0.0057 | -107.5 mm | -1.298, -0.308, 0.008, 0.016 m |
| Grass 10 m, largest: nose, heading 270 | 184.2 mm | 0.0606, -0.0216 | -0.0029, -0.0147 | 196.2 mm | 0.762, 0.387, 0.707, 1.731 m |
| Grass 30 m, largest: nose, heading 270 | 89.0 mm | -0.0507, 0.0268 | -0.1145, 0.0237 | 85.7 mm | 0.545, 0.450, -0.330, -0.266 m |
| Runway centerline, midway: nose, heading 90 | 0.025 mm | 0.0020, 0.0057 | 0.0020, 0.0057 | 0.026 mm | -0.016, -0.008, 0.008, 0.016 m |
| Runway, the largest angle: nose, heading 15 | 2.4 mm | 0.0020, 0.0038 | 0.0020, 0.0057 | 2.4 mm | (north: 0.016 m at both 4 and 8 m) |

1. **No angle reaches 0.04 rad,** on the pavement or beside it: the largest is 0.02875 on the
   aprons and 0.03834 on grass 10 m. (c)'s largest angle to a wheel is 56 to 58% of today's
   largest mains' angle in each category beside or on the aprons, as the CG lies between the
   mains.
2. **The move is concerning on the aprons,** as defined: 14,628 apron samples over 10 mm,
   p99 44 mm at the nose, the largest 113 mm. All of them are within 10 m of an edge of their
   apron: binned by the CG's depth inside its paved feature (a lower bound on its distance
   from the grass), the samples over 10 mm are 6,514 of 10,944 under 2.5 m deep, 7,547 of
   17,712 at 2.5 to 5 m, 567 of 33,552 at 5 to 10 m, and none of the 196,632 deeper, whose
   largest move is 4.1 mm. On the runway and the taxiways (c)'s cost is small: at most
   7.1e-4 rad and 4.1 mm, at the runway's ends, 0.14 mm on the taxiways. Beside the pavement,
   30% of the grass-10-m samples and 10% of the grass-30-m samples move over 10 mm, up to
   185 mm. The definition said a mark there asks only whether a step 6 gate leaves the
   pavement, because step 6's KJAC taxi stays on it. That premise was wrong: the cockpit
   taxi review (m7-adapter-step6.md) takes the trainer onto the grass beside the pavement and
   back across the edge, its third item. So the grass marks matter to step 6 as much as the
   aprons'. The definition stays as committed; this is its error, reported.
3. **The cause is the canonical normal's reach, not the angle.** The world's normal is a
   central difference of heights 8 m either side (vfs-world's `surface_normal`), so it's the
   surface's slope over 16 m, not at the point. (c) takes a wheel's height above the plane
   through the CG's ground point along that normal, so wherever the 16 m slope differs from
   the slope across the 1.3 m to the wheel, the plane misses the wheel's ground by the
   difference times 1.3 m. The predicted column follows that to within 7% in all five cases.
   At the aprons' largest, the apron is flat (0.002), but 8 m west, inside the pavement's 10 m
   blend, the surface lies 1.30 m below it, and the 16 m difference reads 0.082. The angle
   between the CG's and the wheel's normals (0.024 rad there) misses it, because both
   normals average much the same 16 m.
4. **Do facets dominate?** There are no triangles in the contact surface. On the aprons and
   10 m beside the pavement, the pavement bake's blend dominates (12,714 of 14,628 and 49,154
   of 60,954 of the moves over 10 mm): a 10 m blend closing a height step of a meter or more
   is a crease within the normal's reach. At 30 m, the DEM's own relief takes all of them: its
   slope changes from one 6.9 m texel to the next (at grass 30 m's largest, the slope east
   is -0.11 at the point and -0.02 and +0.02 four to eight meters either side), and in that
   sense the DEM's facets, its texels, dominate there.
5. **Today's binding at the same places.** Its heights are each wheel's own, so it has no such
   move. Its directions are the same 16 m normals, though: at the aprons' largest, the CG's
   normal is 0.080 rad off the apron's slope and the nose's own normal is within 0.024 rad
   of the CG's, so today's nose rows lie at least 0.056 rad off the apron they roll on, beyond
   the 0.04 rad the bumps revision accepted. Today's mains' planes are up to 0.051 rad apart
   on the aprons, 0.066 rad on grass 10 m.
6. **Today's mains' offset on KJAC's pavement.** On the runway and the taxiways,
   `|d_left - d_right|` is the geoid's slope, about 3e-5 rad at KJAC, over the mains' 2.44 m:
   the world's normal leaves the geoid out (it differences heights above mean sea level),
   while its planes' points are ellipsoidal. Midway along the runway that predicts `d` to
   within 4% (the table's runway row). The offset is a sinusoid in the heading, at most 71 um, the same all
   along the runway (70.8 to 71.3 um every 100 m), and its pooled median, 0.05455 mm, sits
   where half the headings fall below it and half above. Lined up with the runway, 19.6 deg
   east of north, it's about 25 um (30.1 um at heading 15, 12.3 um at 30, printed by the
   diagnosis). That's today's offset between the mains' planes on KJAC's runway: about twice
   the 11.7 um that stalls the circuit's landing in the gates' world, so, scaled by the cause
   (`dh x roll`) and not flown, today's landing stall would be about twice as large there at
   the same roll rate. (c) removes the offset: its own move there is the geoid's slope over
   one wheel's 1.3 m, 0.03 mm.

### What the review has to decide

Written for (c) on 8 December, before (f). Since 9 December the proposal is (f), and what
stays for the review is listed [under (f)](#what-the-review-has-to-decide-under-f).

The aprons' edges are concerning as defined, and the grass beside the pavement as much (item
2), so, from the list written before the run:

- **Whether (c) stands as proposed:** its cost is small on the runway and the taxiways, and
  up to 113 mm within 10 m of an apron's edge and 185 mm 10 m beside the pavement, where
  today's own rows already lie more than 0.04 rad off the ground at the aprons' largest;
- **or whether the one plane should follow the gear:** the plane through the three wheels'
  canonical ground points. Each wheel's ground point lies on it, so its `d` is zero to its
  tilt's second order; its normal is the gear's own chord across 2.4 m, not a 16 m average;
  and the mains' rows are still one row. My reading is that it answers both this finding and
  item 6, but it's untried: a new candidate, needing its own trial and gates, and this
  measurement rerun on it, defined first. One plane for the mains alone, the nose on its own,
  is the other option listed; it leaves the nose's move but not the mains';
- **or whether the world's normal is the finding:** its 16 m reach and the pavement's 10 m
  blend put today's rows as far off the ground as (c)'s near an apron's edge, a finding for
  the surface whichever binding lands;
- **and whether this becomes a gate for step 6,** whose cockpit taxi review at KJAC taxis off
  the runway onto a taxiway and crosses onto the grass beside the pavement and back, where
  the moves are largest within 10 m of the edge.

## Candidate (f): one plane through the gear

Revision of 8 December 2026, at the lead's decision on the KJAC run: (c) doesn't go to a gated
run yet. (f) is trialled as (c) was, so the review chooses with both in hand. This section was
written, committed and pushed before any of (f)'s trial code ran, and everything (f) produces
before a gated run is exploration.

### The plane

At each substep, in both bindings, from the state the substep starts from (the pose `x_cg`,
`R` and the caster angle the binding is given):

1. **The three ground points.** For each wheel (nose, left main, right main), its center
   `x_i = x_cg + R c_i`, with `c_i` the center's body offset from the CG, the caster's swing
   included, as `Assembly::from_gear` takes it. The canonical sample under it, at `x_i`'s
   latitude and longitude, gives its ground point `Q_i = to_ecef(lat_i, lon_i, h_i)`, at the
   sample's ellipsoidal height. Every wheel is sampled whatever its height or contact state.
2. **The normal.** `m = (Q_left - Q_nose) x (Q_right - Q_nose)` and `n = m / |m|`, negated if
   `n.u < 0`, with `u` the ellipsoid's up at the CG. With the nose ahead and the mains behind,
   left and right, `m` points up in any pose the gear can stand in; the sign check only
   guards against a pose it can't.
3. **The point.** `G`, the mean of the three ground points, and the CG's height above the
   plane, `h_cg = n.(x_cg - G)`.
4. **Each wheel's rows, as in (c):** `up = n`, the center's height `h_cg + n.(R c_i)`, and the
   tread point taken onto the plane along `n` with the signed depth, `p = r + n depth`, so
   `depth` is negative for a wheel above the plane.
5. **The struts, as in (c):** each on its own surface (the canonical sample under its wheel, or
   the roughened one on a field), which sets its depth, load and damper speed, and so the
   discs' size. The materials are sampled under each wheel, as now.

Only the three samples' heights enter the rows; the world's normals don't. The struts keep
the canonical normals.

**Why it's one plane.** The mains' rows lie on one plane, so their sideways rows are one row,
the redundancy the sweeps handle, and their heights differ by `n.(R (c_left - c_right))` alone,
free of the rounding of ECEF coordinates: both as in (c).

**What it moves.** A wheel's ground point lies on the plane, so its height above the plane is
its height above its own ground point. Its rows' height moves from today's by
`(n - n_w).(x_i - Q_i)`, with `x_i - Q_i` along the ellipsoid's normal: second order in the
angle between the two planes. What (f) changes instead is the rows' direction. They lie in the
gear's plane, at the angle between `n` and the wheel's own canonical normal `n_w` (on a field,
its roughened normal) from the plane its strut pushes along. A nose over a crease tilts the
plane the mains slide on.

**Continuity.** The plane is a function of the three wheel centers (the pose and the caster
angle) and of the world's ellipsoidal heights under them, which are continuous. No contact
state, band or mode enters it, so it never switches as wheels touch down or lift off. It
moves with the nose's swing about its caster.

**On different ground.** Airborne, and in a hard landing whose wheels come down on different
terrain, the plane is the chord through the three ground points, whatever the wheels' heights;
a wheel's rows exist only inside the contact band, as now. With one main over a runway's edge
and one on the grass, the plane leans by their height difference over 2.44 m. In the gates'
world, `AnalyticTerrain`'s heights are constant on the ellipsoid, so (f)'s normal is the shell's
chord under the gear, not the origin's fixed normal the struts stand on. The two differ by the
angle the gear's distance from the origin subtends at the Earth's center: 2.9e-5 rad at the
circuit's landing, under 2e-4 rad within 1.3 km of the origin. Slice 1's numbers will move by
that tilt, which the trial measures.

**Degenerate geometry.** `|m|` is twice the area of the ground points' triangle. The ground
points lie under the centers along the ellipsoid's normals, so the triangle's area is at least
its horizontal projection, the centers' triangle's area (2.0 m^2: the nose 1.65 m ahead of the
mains, the mains 2.44 m apart) times the cosine of the angle between that triangle's normal and
the vertical. Level, `|m|` is 4.0 m^2. It degenerates only near 90 degrees of bank or pitch,
where no wheel can be inside the contact band without a wingtip or the tail meters below the
ground. If it happens anyway, the binding doesn't guess: with `|m|` under 0.4 m^2 (a tenth of
level, past about 84 degrees) and a wheel inside the band, it refuses the substep with an
error, which fails the tick as a failed solve does. With no wheel inside the band nothing reads
the plane, and the binding needn't build it; building it or not doesn't change its value.

**Cost.** No new terrain samples. Both bindings already sample every wheel's canonical surface
each substep, before the contact band is checked (`live::bind`, `Taxi::bind`). (f) needs the
three samples before it builds any wheel's rows, so the centers come first, from the geometry
`Assembly::from_gear` applies, then one cross product. (c) costs one more sample a substep,
under the CG. The trial takes the centers in a first `from_gear` pass and samples again, a cost
of the trial only.

### The trial of (f)

A new mode of the existing test-only switch, `gear` (`VFS_TRIAL_COMMON_PLANE=gear`, or the
thread's mode): (f) as above, in both bindings, with the struts apart from the rows as in (c).
Every number from it is exploration. The same measurements as (c)'s trial, each beside (c)'s
and today's:

1. the nine circuits through production (seeds 172, 0, 7, 1, 2, 3, 4 and 5 with roughness, and
   172 without) and the replay gate's taxi: which fly, the largest residual with both mains
   inside their discs, the largest mismatch, and the largest residual of any solve;
2. the stats sink over the whole vfs-sim suite: the solves in which two tires' sideways rows
   are alike and both end inside their discs, with their largest residual and mismatch, and
   every residual over 1e-12 m/s with its kind;
3. slice 1's printed numbers, a column for (f) beside the table's two;
4. the replay gate's taxi worst solve and the hard landings' worst residual;
5. the parked kicks (`trial_parked_kicks`, with (f) added);
6. how far the loaded wheels' rows move (`rows_moved`), the largest over the circuits and the
   suite;
7. the KJAC measurement, rerun on (f).

### KJAC under (f)

The same surface, stance, placements, headings and marks as
[Real terrain under the gear](#real-terrain-under-the-gear), the aircraft posed as there. For
each placement, heading and wheel:

- **the angle** between (f)'s normal `n_f` (through the three wheels' ground points) and the
  wheel's own canonical normal `n_w`: the tilt between its strut's load and its rows;
- **`d_f`**, the wheel's height above (f)'s plane less its height above its own: second order,
  reported to show it.

And for each placement and heading, **the mains' angle under (f)**: the larger of the two
mains' angles to `n_f`, the tilt of the plane the mains slide on from their own planes,
reported beside today's mains' angle and (c)'s largest mains' angle at the same place.

Reported per category, for the nose and the mains: the median, the 99th percentile (nearest
rank) and the largest, with where; the counts over the marks; and the two other surfaces'
largest. (c)'s angle and move are computed again in the same run and must match the first
run's to every printed digit; a mismatch is a finding.

**The attribution, revised for the floor.** The first run's rule gave the runway's and the
taxiways' floor values to the DEM because the DEM alone is rougher there. This time:

- a sample is attributed only if its value is at or above a floor, 1e-4 rad for an angle and
  1 mm for a move; below it, it's counted as at the floor. On the pavement the floors are the
  ellipsoid's curvature (2e-7 rad), and the geoid's slope (3e-5 rad, 0.04 mm), and 1e-4 rad
  and 1 mm are above both;
- an attributed sample goes to the topmost layer whose addition changed it by at least half
  the world's value: the pavement bake if `|world - runway alone|` is at least half the
  world's value; else the runway's patch, if `|runway alone - DEM alone|` is; else the DEM;
- the samples attributed are those over a mark or, in a category with none, those at or above
  its 99th percentile, of those over the floor;
- applied to (f)'s angle and `d_f`, and to (c)'s angle and move from the same run.

**What counts as concerning,** decided now: the same marks as for (c), on the pavement and on
the grass 10 and 30 m out, which step 6's review crosses. Any wheel's angle over 0.04 rad, or
any `|d_f|` over 10 mm. If (f) is concerning, the review has to decide whether its tilt is
acceptable, as the bumps revision accepted 0.04 rad, against (c)'s move and today's own tilt
at the same places; or whether the world's normal is the finding for both (the lead's, apart
from this note).

### The run of (f)

Run on 9 December 2026 with the trial code of 5d687a7; all of it is exploration. Three
pieces of test-only code were added after the first runs, each to report what those runs
couldn't: the parked kicks through the prototype's binding (item 5), a run of the two stopped
tests' remaining parts (item 2), and the KJAC run's comparison at the same places (item 7).
None changes what any trial mode computes.

**1. The circuits.** All nine circuits and the replay gate's taxi fly under (f), as under (c):

| Mode | Circuits through (of 9) | Largest residual, both mains inside | Largest mains' mismatch, both inside | Largest residual of any solve |
| --- | --- | --- | --- | --- |
| as-is | 0 | 2.1e-6 | 2.0e-6 | 2.1e-6 |
| (c) | 9 | 4.8e-16 | 1.7e-16 | 4.4e-7 (the handover) |
| (f) | 9 | 3.2e-15 | 1.7e-16 | 2.9e-11 (the handover) |

Under (f), 243 457 of the flights' 277 403 solves have both mains inside their discs. The
largest residual among them, 3.2e-15 m/s, is in the smooth circuit's landing roll at 27 m/s,
the speeds' rounding (that flight's largest under (c) is 3.2e-15 as well, with one main
outside its disc). Two of (f)'s solves leave more than 1e-12 m/s, 2.3e-11 (seed 172) and
2.9e-11 (seed 5), and both are the handover: a main on its disc's edge, and the handover's
step takes each to rounding (2.6e-18 and 0). Under (c) four solves did, all the handover:
4.4e-7 at seed 7, 2.0e-8 and 5.0e-12 at seed 172, and 5.8e-11 at seed 5. How large a
handover's residual is depends on how near its disc's edge the main ends, which the flight
sets; (f) and (c) touch down at the same moment, to the millisecond printed, in every circuit
but seed 3's, 8 ms apart there. The replay gate's taxi: worst 1.0e-16 m/s, as under (c).

**2. The suite.** The whole vfs-sim suite under (f) (`VFS_TRIAL_COMMON_PLANE=gear`), with the
stats sink. 120 tests pass and five fail. Three are the assembly tests of the clear-wheel
rule, which fail under (c) too and are restated [above](#the-tests-c-changes-by-design). The
other two are the shimmy gate through the prototype
(`the_shimmy_gates_pass_through_the_prototype`, and step 2's
`production_passes_the_steering_shimmy_and_energy_gates_as_the_prototype`), on the parked
kick (item 5). Each stops at that assertion, so what comes after it doesn't run in the
suite: the rest of the parked kicks and, in step 2's test, the energy gate through
production. Every other test makes the same number of solves under (f) as under (c) and
as-is:

| The suite but the two stopped tests (60 tests) | As-is | (c) | (f) |
| --- | --- | --- | --- |
| Solves | 4 073 886 | 4 073 886 | 4 073 886 |
| With two alike sideways rows both inside their discs | 4 057 274 | 4 055 681 | 4 055 681 |
| Of those, with a residual of 1e-12 m/s or more | 2 044 685 | 2 | 2 |
| Largest mismatch, both inside | 1.03e-6 m/s | 5.6e-16 m/s | 4.4e-16 m/s |
| Solves with a residual of 1e-12 m/s or more | 2 044 689 | 6 | 6 |
| Largest residual | 9.24e-7 m/s (the replay gate's taxi) | 2.92e-7 m/s (the static hold) | 2.92e-7 m/s (the static hold) |

The six under (f) are (c)'s six systems, each the same solve by index, with the same
mechanism: the handover in the static hold's run-up at 2.92e-7 (three solves, through the
prototype's and production's binding) and in a hold on a 2% grade at 8.6e-10; the slow phase
before a brake's limit in the energy gate, 1.05e-8 through the prototype where (c) leaves
1.32e-8, and 1.73e-11 in the harness where (c) leaves 1.76e-11.

The two stopped tests' remaining parts were flown in a trial test of their own,
`trial_kicks_and_energy_through_production`: every kick of the stops' and the parked gate
without its assertions, and the energy gate, each through the prototype and production. Both
are identical through production, tick for tick (48 000 and 28 800 live ticks). Of its
619 648 solves, two leave more than 1e-12 m/s, the energy gate's slow phase at 1.05e-8, once
through the prototype and once through production; the largest mismatch with both inside is
4.3e-17. So under (f), as under (c), every residual over 1e-12 in the suite is one of the two
mechanisms of [The residuals (c) leaves](#the-residuals-c-leaves), in the same systems.

**3. Slice 1's printed numbers.** A column for (f) in
[the table below](#slice-1s-gates-today-and-in-the-trial).

**4. The replay gate's taxi and the hard landings.** The taxi's worst solve is 1.0e-16 m/s
under (f), as under (c) (9.24e-7 as-is). The fourteen hard landings' worst residual is
5.5e-15 m/s under (f) (nose first, crabbed 40 degrees), 1.1e-14 under (c) and 7.8e-7 as-is;
their load factors, travels and lowest wheels print the same as as-is.

**5. The parked kicks.** Under (f) the caster doesn't move after a parked kick, through either
binding, as under (c). But through the prototype's binding (`live::bind`) the shimmy gate's
check "the angle never grows past the kick" fails on the +5 degree kick. `trial_parked_kicks`
now flies the harness's binding and then the prototype's, in every mode. The angles in full,
in degrees: the kick as applied; then the largest absolute angle in the first second, the
largest from 1 to 10 s, and the angle at 10 s:

| Binding, mode | Kick +5 deg | Kick -5 deg |
| --- | --- | --- |
| Harness, as-is | 5.0; 4.99999999999434, 4.999999997721498, 4.999999997689965 | -5.0; 4.999999999994511, 4.999999997747889, -4.999999997715248 |
| Harness, (c) | 5.0; 5.0, 5.0, 5.0 | -5.0; 5.0, 5.0, -5.0 |
| Harness, (f) | 5.0; 5.0, 5.0, 5.0 | -5.0; 5.0, 5.0, -5.0 |
| Prototype, as-is | 5.0; 4.999999999994383, 4.999999997720949, 4.999999997689264 | -5.0; 4.999999999994463, 4.999999997756317, -4.99999999772387 |
| Prototype, (c) | 5.0; 5.0, 5.0, 5.0 | -5.0; 5.0, 5.0, -5.0 |
| Prototype, (f) | 5.000000000000001; 5.000000000000001, 5.000000000000001, 5.000000000000001 | -4.999999999999999; 4.999999999999999, 4.999999999999999, -4.999999999999999 |

The 3 rad/s kicks hold their angle exactly from the first second on under (f) through both
bindings (0.6393965233782126 and 0.6578965786852873 degrees in the harness,
0.6393934090412868 and 0.6578998663044605 through the prototype), as under (c).

The kick is applied as `(settled + 5 degrees) - settled`, with `settled` the angle the caster
settled at over the 30 s before it, and in floating point that is 5 degrees only to within a
unit in the last place. Through the prototype's binding (f)'s caster settles at a slightly
different angle, and the +5 degree kick comes out at 5.000000000000001 (and the -5 at
4.999999999999999). The caster then holds it exactly, and the check, against the nominal 5,
fails by that one unit. Nothing moves: (f) holds the kick as (c) does. (c)'s pass with
equality is the same arithmetic landing exactly on 5. The check has no margin even for the
kick's own rounding, so with either candidate which side of it a run falls on is chance. That
is a finding for the review: gate 6 as written can fail on a rounding of the kick that is no
motion of the caster.

**6. How far the rows move.** Under (f) a wheel's rows sit on a plane through its own ground
point, so the planes' offset that moves (c)'s rows by up to 0.26 mm is gone. In the suite the
largest move is 0.029 mm (the take-off and landing tests; 0.15 mm under (c)), in the smooth
circuit 0.051 mm (0.26 mm), and in the taxi 0.008 mm (0.04 mm). In the rough circuits the
roughness field's bumps dominate, as under (c): 3.4 mm at most (seed 3), where (c)'s largest
is 3.2 mm (seed 0).

**7. KJAC.** The same placements and stance as the first run; none dropped. (c)'s angle and
move, computed again in the same run, match the first run's to every printed digit: 54 lines,
each category's medians, 99th percentiles, largest values and where, counts over the marks,
the other surfaces' largest, and today's mains' angle.

**(f)'s angle** between its normal and each wheel's own, in rad, with (c)'s largest from the
same run:

| Category | Placements | Nose: median, p99, max | Mains: median, p99, max | Over 0.04 rad | (c)'s largest |
| --- | --- | --- | --- | --- | --- |
| Runway centerline | 770 | 2.923e-5, 2.951e-5, 2.437e-3 | 2.923e-5, 2.951e-5, 2.442e-3 | 0 | 7.148e-4 |
| Runway edges | 1,540 | 2.923e-5, 2.951e-5, 2.437e-3 | 2.923e-5, 2.951e-5, 2.442e-3 | 0 | 7.148e-4 |
| Taxiway centerlines | 921 | 2.924e-5, 2.951e-5, 6.089e-4 | 2.924e-5, 2.951e-5, 5.777e-4 | 0 | 5.062e-4 |
| Aprons | 3,595 | 2.924e-5, 4.600e-2, 1.007e-1 | 2.924e-5, 4.571e-2, 9.954e-2 | 3,819 of 258,840 (1.5%) | 2.875e-2 |
| Grass 10 m | 2,856 | 1.077e-3, 6.421e-2, 1.450e-1 | 1.100e-3, 6.704e-2, 1.476e-1 | 17,526 of 205,632 (8.5%) | 3.834e-2 |
| Grass 30 m | 2,438 | 1.770e-3, 4.499e-2, 8.262e-2 | 1.800e-3, 4.503e-2, 8.302e-2 | 2,557 of 175,536 (1.5%) | 1.396e-2 |

**`|d_f|`**, in mm:

| Category | Nose: median, p99, max | Mains: median, p99, max | Over 10 mm |
| --- | --- | --- | --- |
| Runway centerline | 3.316e-5, 3.426e-5, 2.362e-3 | 4.209e-5, 4.326e-5, 2.952e-3 | 0 |
| Runway edges | 3.316e-5, 3.427e-5, 2.363e-3 | 4.209e-5, 4.327e-5, 2.952e-3 | 0 |
| Taxiway centerlines | 3.318e-5, 3.427e-5, 6.650e-4 | 4.213e-5, 4.327e-5, 8.032e-4 | 0 |
| Aprons | 3.319e-5, 1.925e-1, 7.471e-1 | 4.213e-5, 2.484e-1, 9.464e-1 | 0 |
| Grass 10 m | 4.465e-4, 6.806e-1, 1.827 | 5.589e-4, 8.863e-1, 2.100 | 0 |
| Grass 30 m | 2.100e-3, 5.748e-1, 2.462 | 2.687e-3, 7.321e-1, 2.710 | 0 |

**The mains' angle** (rad; median, p99, max): today's, between the mains' own normals; and
the larger of the two mains' angles to the plane their rows take, (c)'s and (f)'s:

| Category | Today | (c) | (f) |
| --- | --- | --- | --- |
| Runway centerline | 3.836e-7, 5.942e-5, 1.295e-3 | 1.984e-7, 5.925e-5, 6.706e-4 | 2.935e-5, 8.377e-5, 2.442e-3 |
| Runway edges | 3.836e-7, 5.941e-5, 1.295e-3 | 1.984e-7, 5.925e-5, 6.706e-4 | 2.935e-5, 8.377e-5, 2.442e-3 |
| Taxiway centerlines | 3.836e-7, 2.645e-4, 5.551e-4 | 1.984e-7, 2.602e-4, 4.749e-4 | 2.937e-5, 2.901e-4, 5.777e-4 |
| Aprons | 3.839e-7, 2.549e-2, 5.061e-2 | 1.984e-7, 1.472e-2, 2.695e-2 | 2.933e-5, 5.254e-2, 9.954e-2 |
| Grass 10 m | 6.532e-4, 3.661e-2, 6.649e-2 | 4.005e-4, 2.116e-2, 3.605e-2 | 1.148e-3, 7.145e-2, 1.476e-1 |
| Grass 30 m | 8.960e-4, 1.249e-2, 2.512e-2 | 5.476e-4, 7.430e-3, 1.311e-2 | 2.235e-3, 4.692e-2, 8.302e-2 |

**The attribution, revised** (samples attributed, DEM / runway / pavement; in brackets,
those under the floor and not attributed):

| Category | (f)'s angle | (f)'s `\|d_f\|` | (c)'s angle | (c)'s `\|d\|` |
| --- | --- | --- | --- | --- |
| Runway centerline | 490 at or above p99: 76 / 414 / 0 (65) | 0 at or above p99: 0 / 0 / 0 (555) | 438 at or above p99: 89 / 349 / 0 (117) | 288 at or above p99: 88 / 200 / 0 (267) |
| Runway edges | 980 at or above p99: 312 / 668 / 0 (129) | 0 at or above p99: 0 / 0 / 0 (1,109) | 876 at or above p99: 219 / 657 / 0 (233) | 576 at or above p99: 276 / 300 / 0 (533) |
| Taxiway centerlines | 504 at or above p99: 15 / 129 / 360 (160) | 0 at or above p99: 0 / 0 / 0 (664) | 459 at or above p99: 104 / 178 / 177 (205) | 0 at or above p99: 0 / 0 / 0 (664) |
| Aprons | 3,819 over 0.04 rad: 178 / 0 / 3,641 (0) | 0 at or above p99: 0 / 0 / 0 (2,589) | 2,589 at or above p99: 91 / 0 / 2,498 (0) | 14,628 over 10 mm: 1,543 / 0 / 13,085 (0) |
| Grass 10 m | 17,526 over 0.04 rad: 1,408 / 0 / 16,118 (0) | 875 at or above p99: 34 / 0 / 841 (1,182) | 2,057 at or above p99: 69 / 0 / 1,988 (0) | 60,954 over 10 mm: 9,064 / 11 / 51,879 (0) |
| Grass 30 m | 2,557 over 0.04 rad: 2,264 / 293 / 0 (0) | 643 at or above p99: 643 / 0 / 0 (1,113) | 1,756 at or above p99: 1,578 / 178 / 0 (0) | 17,290 over 10 mm: 15,179 / 2,111 / 0 (0) |

On the pavement (f)'s angle is 2.92e-5 rad at the median, everywhere: the geoid's slope,
which (f)'s ellipsoidal heights include and the world's normal leaves out (the definition's
floor). Its largest on the runway, 2.4e-3, is at the thresholds: the nose's 2.6 m inside the
north one, where (c)'s largest angle is, and the mains' at the south one, where (c)'s largest
move is. On the taxiways its largest, 6.1e-4, is at (381.7, 873.8), where today's largest
mains' angle and (c)'s largest move are. `|d_f|` is under 3 mm everywhere, second order, as
defined.

Where (f) is over its mark: on the aprons its largest, 0.101 rad, is at (-143.5, -890.5),
1.2 m inside an apron's edge, the placement of (c)'s largest move there (113 mm); on the
grass 10 m out, 0.148 rad (a main) at (-159.5, -901.4) and 0.145 (the nose) at
(-166.9, -918.2), by the same apron, within 25 m of (c)'s largest move (185 mm, at
(-157.7, -896.7)) and today's largest mains' angle (0.066, at (-161.2, -906.1)); on the grass
30 m out, 0.083 rad at (321.3, 440.0), 180 m beside the runway and 436 m along it from its
north threshold.

**The same places.** Added after the first run of (f), from the same samples: for each pose (a
placement and heading) where (f)'s angle is over its mark at any wheel, whether (c)'s move is
over its mark at any wheel there, and today's mains' angle there; and the reverse.

| Category | Poses with (f)'s angle over 0.04 rad | Of those, (c)'s move over 10 mm | (c)'s largest move there | Today's mains' angle there: median, largest | Poses with (c)'s move over 10 mm | Of those, (f)'s angle over 0.04 rad |
| --- | --- | --- | --- | --- | --- | --- |
| Aprons | 2,353 | 2,353 | 113 mm | 0.020, 0.049 | 6,633 | 2,353 |
| Grass 10 m | 8,888 | 8,888 | 185 mm | 0.018, 0.066 | 30,551 | 8,888 |
| Grass 30 m | 1,044 | 1,044 | 89 mm | 0.0054, 0.022 | 8,957 | 1,044 |

Every pose where (f) is concerning is one where (c) is, and (c) is concerning at 2.8 (aprons),
3.4 (grass 10 m) and 8.6 (grass 30 m) times as many.

With the floor, the attribution says what it was meant to. On the runway's centerline the
first run's rule gave (c)'s angle 539 of 555 samples to the DEM; the revised rule leaves 117
under the floor and gives 349 of the rest to the runway's patch and 89 to the DEM. Over the
marks, (f)'s angle goes where (c)'s move goes: to the pavement bake on the aprons (3,641 of
3,819) and the grass 10 m out (16,118 of 17,526), and to the DEM on the grass 30 m out
(2,264 of 2,557, the runway's patch 293).

**8. Gate 9's two untried mutations.** Added on 9 December, after the proposal's revision and
before any gated run, at the lead's request. This is exploration, as the trial ran (c)'s
variants, and [gate 9](#gates)'s text doesn't change. Two more modes of the switch (1244d45):
*gear-unsigned*, (f)'s plane with a clear tread keeping `p = r`, and *gear-ecef*, (f) with
each wheel's height taken as `n.(x_i - G)` from ECEF points. Each flew the nine circuits and
the taxi through production, with the stats sink, as in item 1:

| Mode | Circuits through (of 9) | Where the rest fail | Largest residual, both mains inside | Largest mains' mismatch, both inside | Largest residual of any solve |
| --- | --- | --- | --- | --- | --- |
| (f) | 9 | | 3.2e-15 | 1.7e-16 | 2.9e-11 (the handover) |
| gear-unsigned | 6 | 3 take-offs (seeds 7, 2, 5: 1.27e-6, 1.22e-6, 1.51e-6, at 33.5 to 33.8 s) | 1.5e-6 | 1.9e-6 | 1.5e-6 |
| gear-ecef | 9 | | 1.3e-10 | 1.2e-10 | 1.3e-10 |

Both fail as gate 9 predicts, each as (c)'s variant without the same part failed. Without the
signed depth the take-offs on bumps fail, at the seeds where as-is fails them: gate 1. The
taxi, which doesn't take off, flies (its mismatch 6.6e-17). With ECEF heights all nine
circuits fly, but the mismatch with both mains inside is 1.2e-10 m/s in the circuits and
3.5e-11 in the taxi, over gate 3's 1e-12: gate 3. Gate 9's third mutation, the signed depth
without the plane, is the trial's *signed only*, the same code for both candidates, which
fails all nine landings ([The trial](#the-trial)).

### What (f)'s run found

1. **In the gates' world (f) does what (c) does.** All nine circuits fly; with both mains
   inside, the mismatch and the residuals are rounding; every residual over 1e-12 m/s, in the
   flights and in the suite, is one of the two mechanisms (c) leaves, in the same systems.
   Slice 1's numbers are today's but for last digits, micrometers and the residuals, which
   fall to rounding. The rows move a fifth as far as under (c).
2. **Gate 6 fails as written, on rounding.** Through the prototype (f) holds the parked kick
   exactly, as (c) does, but the kick itself comes out one unit in the last place over 5
   degrees, and the check fails by that unit. The review decides the gate's statement with
   either candidate: (c) passes it as written only because its kick happens to round to
   exactly 5.
3. **On KJAC (f) is concerning, at places where (c) is.** By the marks decided before the run,
   (f)'s angle is over 0.04 rad on the aprons (to 0.101) and the grass beside the pavement (to
   0.148 at 10 m, 0.083 at 30 m), and `|d_f|` is under 3 mm everywhere. Every pose where (f)
   is over its mark is one where (c)'s move is over 10 mm; (c) is over its mark at 2.8 to 8.6
   times as many. On the runway and the taxiways (f)'s angle is the geoid's slope at the
   median and 2.4e-3 at most.
4. **(c) and (f) measure one disagreement.** Both compare the world's normals, central
   differences 16 m wide, with the world's heights under the gear, 2.0 to 2.4 m apart. (c)
   keeps the normal at the CG and carries its plane out to the wheels, so where the two
   disagree its rows miss the wheels' heights, by up to 185 mm. (f) takes its plane from the
   heights, so its rows keep the wheels' heights to 3 mm, and the disagreement shows as the
   angle between its plane and the wheels' own normals, up to 0.148 rad. The places are the
   same, and the layer is the same: the pavement bake's blend by the aprons and on the grass
   10 m out, the DEM 30 m out. That the world's normal and heights disagree is the world's
   finding, the lead's, apart from this note. For the rows, (c) follows the normal and (f)
   follows the heights.
5. **No run reached the degenerate case.** No binding refused a plane: a refusal fails its
   test or flight, and none did.
6. **Gate 9's mutations fail as predicted** ([item 8](#the-run-of-f), added after the
   revision): without the signed depth three take-offs fail, and with ECEF heights the
   mismatch is 1.2e-10 m/s.

The proposal is (f) since this revision ([The proposal](#the-proposal)), with its gates
rewritten for it ([Gates](#gates)). (c)'s proposal and data stay as the record.

### What the review has to decide under (f)

Of (c)'s list ([What the review has to decide](#what-the-review-has-to-decide)), the choice
between (c) and a plane that follows the gear is the proposal's now. What stays for the review:

- **Whether (f)'s tilt on KJAC is acceptable,** as the bumps revision accepted 0.04 rad. On the
  pavement it is the geoid's slope, and 2.4e-3 rad at most, at the runway's thresholds. By the
  aprons and on the grass beside the pavement it is over the mark, up to 0.101 and 0.148 rad,
  at places where today's own mains' planes lie up to 0.066 rad apart and (c)'s rows miss the
  ground by up to 185 mm. The question is the tilt on today's world; what the world side's fix
  would leave is context, [below the list](#what-the-world-sides-fix-would-leave).
- **The parked kick's check** ([above](#the-parked-kicks-check-for-review)), decided before
  the gated run.
- **The degenerate plane as a crash** ([above](#the-degenerate-plane)), a production behavior,
  with the user.
- **Whether KJAC becomes a gate for step 6,** as in (c)'s list.
- **The world's normal** stays the world's finding, the lead's, apart from this note; (f)
  doesn't depend on it.

#### What the review decided

Antigravity's answers, relayed by the lead on 9 December 2026 (bus 43a9b027), before the gated
run:

1. **KJAC** stays a reported diagnostic, not a pass/fail gate.
2. **The parked kick's check** is restated against the kick as applied,
   `bound <= k.start.abs().max(1.0)`, with no tolerance
   ([above](#the-parked-kicks-check-for-review)). The lead flags it to the user.
3. **The degenerate plane as a crash** is approved as gate 11 states it, with notes (a) and (b)
   ([The degenerate plane](#the-degenerate-plane)).
4. **(f) lands alone.** Gate 4 names every residual of 1e-12 m/s or more with its mechanism.
   Candidate (e) ([Candidates](#candidates)) is deferred unless a handover's residual passes
   5e-7 m/s.
5. **The test-only scaffolding stays** (the capture, the replica, `VFS_SOLVER_STATS`, the KJAC
   measurement and gate 9's mutation switch), provided builds outside the tests compile (f)
   unconditionally, with no runtime switch or environment check.
6. **Gate 9's mutations** were checked complete.

#### What the world side's fix would leave

The world side's numbers, not (f)'s gate data. The lead reran this note's KJAC measurement
(eb098af's `gear_plane_on_kjac`, in release) on a world with a prototype of the world note's A1
shoulder: beside the pavement the ground takes whichever lies nearer the pavement's plane,
today's 10 m blend or a shoulder that is level at the edge and reaches 5% by 8 m (95% of a 2 m
grid round the terminal side unchanged). The prototype isn't on any branch; its diff and
numbers are in the world note (m7-world-contact-surface.md, "The revised prototype: a 5%
shoulder", 57b30e4 on the lead's lane). Whether A1 lands is the user's call. The runway's and
the taxiways' rows match this note's to every digit. Today, then with the prototype:

| Category | (f)'s largest angle | (f) over 0.04 rad | (c)'s largest move | (c) over 10 mm |
| --- | --- | --- | --- | --- |
| Aprons | 0.101, then 0.0135 rad | 3,819, then 0 | 113, then 13 mm | 14,628, then 274 |
| Grass 10 m | 0.148, then 0.079 rad | 17,526, then 1,132 (1,054 still attributed to the pavement layer, 78 to the DEM) | 185, then 120 mm | 60,954, then 23,615 |
| Grass 30 m | 0.083, then 0.081 rad | 2,557, then 2,122, all the DEM | Not reported | 17,290, then 13,754 (the DEM 10,953; the shoulder now reaches 30 m out, so 2,226 go to the pavement layer) |

With the world's fix, (f)'s concern on KJAC is the grass only, mostly the DEM's own relief
30 m out. The review's question for (f) stays the tilt on today's world.

## Gates

Rewritten for (f) on 9 December 2026, before (f) exists outside the trial, and to be run once on
(f) as proposed, at the frozen 48 sweeps and 1e-6 m/s. The review approved them (bus 43a9b027)
with its decisions ([What the review decided](#what-the-review-decided)): gate 6 follows the
parked kick's restatement, and gate 11 stands as proposed. Nothing is adjusted after a result. The
trial's numbers above are exploration; these gates' results are the ones the review judges, and
the note's revision will report them beside the trial's. They are the gates written for (c)
(eb098af; never run), rewritten: gates 1 to 5, 7 and 8 are (c)'s, for (f); gate 6 follows the
review's decision on the parked kick; gate 9's mutations are (f)'s; gate 10 keeps its bound, for
(f)'s reasons; gates 11 and 12, for the degenerate plane and the reads, are new. One change was
made while drafting (c)'s, before any gated run: gate 3 first bounded the residual of the solves
it looks at as well as their mismatch, and the exploratory suite found the energy gate's slow
phase (1.3e-8 m/s with both mains inside, no mismatch), so gate 3 bounds the cause and gate 4
accounts for every residual.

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
   slow phase before a brake's limit): under (f), in four systems of the suite and in two of
   the circuits' solves. A solve over 1e-12 that is neither is a finding the review sees before
   anything lands. Neither mechanism fails (f).
5. **Slice 1's gates.** The whole vfs-sim suite passes with its thresholds unchanged. The only
   assertions that change are the three restated for (c), in the words written there, and the
   parked kick's check, if the review restates it before the run, in the words it decides.
   (The review restated it: gate 6.)
   Every slice 1 gate's printed numbers are listed beside its last run's, as in
   [the table below](#slice-1s-gates-today-and-in-the-trial), with (f)'s column replaced by
   the gated run's.
6. **The shimmy gate's parked kick,** as the review decides before the run
   ([The parked kick's check](#the-parked-kicks-check-for-review)): as written, or restated
   against the kick as applied. Its angles and the kick as applied are reported in full,
   through both bindings. If the review keeps it as written, the trial says it fails through
   the prototype by a unit in the last place of the kick. The gated run's result stands either
   way: a failure is a finding for the review, not a reason to restate the check after the run.
   The review restated it before the run (bus 43a9b027): `bound <= k.start.abs().max(1.0)`.
7. **Legacy untouched.** The golden corpus's 13 comparison tests pass with their sorted
   SHA-256 (821a53d7...a3a99e3) unchanged; `terrain.rs` has no diff; contact mode off flies
   the legacy path bit for bit (`production_flies_the_legacy_airborne_path_bit_for_bit`).
8. **Prototype and production agree.** The tests that hold the harness and production to the
   same bits pass, both bindings changed alike.
9. **Mutations.** Each of these, applied alone to (f), fails gate 1 or gate 3: the gear's plane
   without the signed depth, a clear tread keeping `p = r`; the signed depth without the one
   plane, each wheel's rows on its own canonical plane (the trial's *signed only*, the same
   code for (c) and (f), failed all nine landings); and heights from ECEF points,
   `n.(x_i - G)` for `h_cg + n.(R c_i)`. The first and the third weren't tried under (f). They
   become modes of the switch with the change and run only in the gated run, so if either
   passes gates 1 and 3, that is a finding. (c)'s plane under the CG isn't a mutation: it
   passes both in the trial.
10. **How far the rows move.** Over gate 1's flights and the suite, no loaded wheel's rows'
    point moves more than 11 mm from where today's binding puts it: the roughness field's
    largest height under the profile (m7-roughness-field.md bounds the height by 2.855 times
    the RMS, and the profile's largest RMS is 3.5 mm: 10.0 mm), plus 1 mm for the gear plane's
    tilt from the wheels' own planes within 2 km of the world's origin (at most 3.1e-4 rad,
    a fraction of a millimeter across a tire). The bound comes from the field's definition,
    not from the trial, whose largest is 3.4 mm.
11. **The degenerate plane ends the flight as crashed,** as proposed, unless the review decides
    otherwise before the run, in which case this gate is rewritten to its decision first. New
    tests, written with the change: the trainer posed at 85 degrees of bank, its low main's
    wheel inside the contact band and the CG over 0.4 m above the ground, through the harness
    and through production's engine. The tick ends with the state crashed and the engine
    paused with `PauseReason::Crashed`, not `GroundSolveFailed` or an error. Raised clear of
    the band at the same attitude, it flies the tick on. Approved as proposed (bus 43a9b027).
    The test: `taxi::tests::a_degenerate_gear_plane_ends_the_flight_as_crashed`.
12. **Nothing new read.** A test-only counting sampler over one bind at a pose with every wheel
    inside the band, and one with none, counts three terrain samples, at the wheels' centers'
    latitudes and longitudes, as today. The replay gate's taxi records the same terrain,
    material and edge identities as today's (1, 2 and 2). The tests:
    `taxi::tests::a_bind_samples_the_terrain_under_each_wheel_once` and
    `replay_gate::replay_gate_the_taxi_records_the_same_identities`.

### Slice 1's gates, today and in the trial

Each gate's numbers as its test prints them: as-is and with (c) from the exploratory suite
runs (`VFS_TRIAL_COMMON_PLANE`), and (f) from [the gated run](#the-gated-run) on 6ae4085,
whose column replaces the trial's. Every line the gated suite and the trial's suite of (f)
both printed is the same to every digit, so the column keeps the trial's words but for the
three rows the trial couldn't finish. "The same" means the same as as-is to every digit
printed. Every column passes every gate; the trial's (f) failed the parked kick through the
prototype ([item 5](#the-run-of-f)) under the check as written, which the review restated.

| Gate (note) | As-is | (c), in the trial | (f), the gated run |
| --- | --- | --- | --- |
| Static hold, 8 cases (m7-static-hold.md) | Drift 4.31e-6 to 2.26e-5 m, fastest 3.39e-7 to 6.40e-6 m/s, largest share of a limit 0.810; the hold's residuals at most 1.2e-16; the run-up's worst solve 2.92e-7 (the handover) | The same, but for some last digits (a drift 4.30e-6 for 4.31e-6, fastest 3.38e-7 to 6.39e-6 for 3.39e-7 to 6.40e-6, production's idle drift 8.50e-6 for 8.54e-6); the run-up's worst 2.92e-7, the same solve | The same, but for some last digits (drifts 8.66e-6 for 8.68e-6 and, through production, 8.53e-6 for 8.54e-6; fastest 3.38e-7 to 6.40e-6 for 3.39e-7 to 6.40e-6, and three others in their last digit); the hold's residuals at most 1.2e-16; the run-up's worst 2.92e-7, the same solve |
| Static hold, the infeasible case | Rolls 17.16 m ahead, 0.210 m across, at 4.71 m/s | The same | The same |
| Steering, 4 turns (m7-taxi-steering.md) | Radius 10.268083, 4.591628, 10.228330, 4.356753 m; nosewheel 9.1534, 19.8364, -9.1879, -20.8077 deg; residual at most 8.3e-11 | Radius 10.268076, 4.591623, 10.228324, 4.356743 m (5 to 10 um tighter); nosewheel within 8e-5 deg; residual at most 7.9e-17 | Radius 10.268064, 4.591618, 10.228312, 4.356745 m (8 to 19 um tighter); nosewheel within 1.2e-4 deg; residual at most 1.0e-16 |
| Shimmy, rolling kicks | First 0.5 s 4.306, 4.326, 4.386 deg, then 0.003, 0.018, 0.008; residual at most 3.0e-9 | The same; residual at most 1.7e-16 | The same; residual at most 1.6e-16 |
| Shimmy, stop kicks | Widest 29.812, 29.819, 29.836 deg; from 5 s within 0.0016, 0.0008, 0.0001 deg; residual at most 3.1e-8 | The same; residual at most 5.7e-16 | The same; residual at most 5.7e-16 |
| Shimmy, parked kicks | Passes; +5 deg: 4.99999999999434, then 4.999999997721498 | Passes with equality: 5.0, then 5.0 ([above](#the-trial)) | Passes, as restated: in the harness 5.0, then 5.0; through the prototype and production the kick applied as 5.000000000000001 and held at it ([gate 6](#the-gated-run)) |
| Energy, 28 cases (m7-ground-energy.md) | Contact work at most 0 of its allowance in every case; worst solve 2.07e-7 (the stall) | The same, the totals to 0.1 J; worst solve 1.32e-8 (the slow phase) | The same, the totals to 0.1 J; worst solve 1.05e-8 (the slow phase), through the prototype and through production |
| Substep halving (m7-substep-halving.md) | Stopping +4.19e-6, ground roll -1.21e-6; residual at most 1.7e-9 | The same (the stop 78.852783 m for 78.852784); residual at most 5.1e-17 | The same changes; the stop 78.852855 m for 78.852784 (71 um longer); residual at most 5.1e-17 |
| Bumps: shake and loads (m7-bumps-and-materials.md) | Vertical 0.050 to 1.026 m/s² RMS; 1 tick unloaded and 1 sliding at 30 kt on grass; residual at most 1.2e-7 | The same, two loads in their last newton; residual at most 1.1e-16 | The same, some loads in their last newton; residual at most 1.1e-16 |
| Bumps: rough-grass energy, crossing, parked | Work at most 0 of its allowance; every wheel onto grass at 34.200, 34.425, 34.408 s; parked drift 1.94e-4 m | The same, one load in its last newton | The same, some loads in their last newton and the totals to 0.1 J |
| Bumps: the unblended edge (production) | Every substep solves; residual 1.2e-7 to 1.8e-7 | The same; residual 5.0e-17 to 6.4e-17 | The same; residual 5.0e-17 to 7.9e-17 |
| Hard landings, 14 cases (m7-hard-landings.md) | Load factors 2.44 to 11.55, travels and lowest wheels as recorded; residual up to 7.8e-7 (nose first, crabbed 40 deg) | The same; residual at most 1.1e-14 | The same; residual at most 5.5e-15 |
| Touchdown frames (m7-frame-observations.md) | Slip ratios -1.004, -1.000, -1.000; loads 2236, 4578, 4541 N | The same; the frames' loads differ in their eighth digit (2236.29809 N for 2236.29811) | The same; the frames' loads differ in their ninth digit (2236.29813 N for 2236.29811) |
| Take-off and landing (m7-adapter-prototype.md) | Lift-off at 36.55 s after a 486 m roll; landing roll 247 m; residual 2.5e-9 and 1.7e-7 | The same; residual 1.1e-16 and 2.0e-16 | The same; residual 1.0e-16 and 2.0e-16 |
| Production as the prototype (m7-adapter-step2.md) | Identical through production, tick for tick | The same | Identical, in all twelve comparisons |
| The replay gate, taxi (m7-replay-gate.md) | Passes; worst solve 9.24e-7 (8% inside the limit) | Passes; worst solve 1.0e-16; the recorded query positions differ in their 13th digit | Passes; worst solve 1.0e-16; the recorded query positions differ in their 13th digit |
| The replay gate, circuit | Fails at take-off or landing (this finding) | Flies, in all nine flights | Flies, in all nine flights |

## The gated run

Run once on 9 December 2026, after the review (bus 43a9b027), on 6ae4085 with a clean tree:
(f) as implemented, with the review's revisions committed alongside it, at the frozen 48
sweeps and 1e-6 m/s. Nothing was adjusted after any result. **Every gate passes.** The runs,
in order:

- the whole vfs-sim suite with the stats sink (`VFS_SOLVER_STATS`);
- gate 1's flights (`replay_gate_common_plane_trial`, the switch at (f) with
  `VFS_TRIAL_MODES=gear`), with the sink;
- the replay gate's circuit (`replay_gate_circuit_round_trips_replays_and_resumes`, ignored
  since caf6c1ec and unchanged), alone;
- gate 9's three mutations, the same flights with the sink;
- the parked kicks in full (`trial_parked_kicks`);
- the KJAC figures (`gear_plane_on_kjac`, in release);
- the legacy corpus's bits (`VFS_GOLDEN_BITS_OUT`, through the suite build's golden-test
  binary);
- and a full `cargo xtask verify`.

The gated run reproduces the trial's (f) exactly. Every line of gate 1's flights matches the
trial's: touchdown to the millisecond, speeds and solve counts. For every test and flight that
both runs reached (56 test threads and 10 flights), the stats sink's summaries and its whole
largest systems are identical, file for file. Every line the two suites both printed is the
same. What differs is only what the trial couldn't reach: the two tests the parked kick
stopped, which now run to their end, and the new tests.

1. **The circuit flies: passes.** Through production, the nine circuits (seeds 172, 0, 7, 1,
   2, 3, 4 and 5 with roughness, 172 without) and the taxi fly their scripts to the end. Of
   277,403 solves, none fails and none leaves 1e-7 m/s. Each circuit's first wheel touches
   down after take-off at 61.79 to 61.87 s, at 27.05 to 27.10 m/s.
2. **The replay gate passes as written: passes.** In the suite:
   - the taxi's round trip and replay, and its resume;
   - the pauses and waits, and the failed tick;
   - the changed dependencies and the versions;
   - the lists, and the contract tests' positive case.

   The circuit's test, run once alone, passes its round trip, replay and resume (195 s).
   **Step 3's circuit passes under (f).**
3. **The stall is gone: passes.** Gate 3 looks at solves with two alike sideways rows whose
   tires both end inside their discs, and bounds their mismatch.
   - The suite: 5,518,549 solves outside the solver's own tests (5,517,485 through the two
     bindings; the rest are the assembly's, the integrator's and the predictor's own tests).
     Of these, 5,500,128 have such a pair, and their largest mismatch is 4.4e-16 m/s (the
     harness's hold on a grade).
   - Gate 1's flights: of 277,403 solves, 243,457 have such a pair, and their largest
     mismatch is 1.7e-16 m/s (circuit seed 172).
   - The solver's own unit tests build their systems by hand. They reach 1.9e-6 in the
     replica of today's failing system, which is kept as data. They aren't the bindings'
     solves.
4. **Every residual accounted for: passes.** Every bindings' solve converges at the frozen
   limit. Ten leave 1e-12 m/s or more, each one of the two mechanisms of
   [The residuals (c) leaves](#the-residuals-c-leaves), and each is the trial's own solve:

   | Where | Solve (the thread's count) | Residual, m/s | Mechanism |
   | --- | --- | --- | --- |
   | The static hold's run-up, through the prototype | 216334 | 2.917e-7 | The handover |
   | The same, in step 2's comparison through the prototype and then production | 360438, 504568 | 2.917e-7 | The handover |
   | The harness's hold on a 2% grade | 72229 | 8.611e-10 | The handover |
   | The energy gate through the prototype | 48804 | 1.046e-8 | The slow phase before a brake's limit |
   | The same, in step 2's comparison through the prototype and then production | 932286, 1049979 | 1.046e-8 | The slow phase |
   | The energy gate in the harness | 55125 | 1.734e-11 | The slow phase |
   | Circuit seed 172 | 19890 | 2.310e-11 | The handover |
   | Circuit seed 5 | 15274 | 2.920e-11 | The handover |

   In each handover a main ends on its disc's edge: the sink finds the alike pair but not
   both tires inside. In each slow phase every tire is inside its disc and the caster is on
   its stop. Step 2's comparison's largest system, solve 932286, is the energy gate's solve
   48804 bit for bit. Its second (1049979) is the same tick through production, which the
   comparison holds identical. The other eight are the trial's solves by index, their
   systems identical. The largest handover, 2.92e-7, is under the review's 5e-7, so (e)
   stays deferred (the review's answer 4).

   The solver's own tests are as designed: the replica's five failures at 1.99e-6, the
   unconverged and malformed systems' four failures, and the two stop systems at 1.72e-8 and
   3.96e-10.
5. **Slice 1's gates: pass.** The whole vfs-sim suite passes: 218 tests, none failing, 13
   ignored. They are 130 unit tests (the 13 ignored among them); acceptance, 12; the flight
   model contract, 2; golden, 13; lifecycle, 11; the systems contract, 3; and systems stages
   A, B and C, 20, 18 and 9. The only assertions changed are the review's, before the run: the
   three assembly tests and the parked kick's check. The printed numbers are in
   [the table above](#slice-1s-gates-today-and-in-the-trial).
6. **The parked kick: passes, as restated.** In degrees: the kick as applied; then the largest
   absolute angle in the first second, the largest from 1 to 10 s, and the angle at 10 s:

   | Binding | Kick +5 deg | Kick -5 deg | Kicked at +3 rad/s | Kicked at -3 rad/s |
   | --- | --- | --- | --- | --- |
   | Harness | 5.0; 5.0, 5.0, 5.0 | -5.0; 5.0, 5.0, -5.0 | 0.0; 0.6393965233782126, the same, the same | 0.0; 0.6578965786852873, the same, -0.6578965786852873 |
   | Prototype (`live::bind`) | 5.000000000000001; 5.000000000000001, the same, the same | -4.999999999999999; 4.999999999999999, the same, -4.999999999999999 | 0.0; 0.6393934090412868, the same, the same | 0.0; 0.6578998663044605, the same, -0.6578998663044605 |

   Production holds the prototype's bits, tick for tick (gate 8). Every first second is
   within `k.start.abs().max(1.0)`: the 5 degree kicks with equality, against the kick as
   applied, and the 3 rad/s kicks within 1 degree. These are the trial's angles.
7. **Legacy untouched: passes.** The 13 golden comparison tests pass. Their 8,715 checkpoints'
   sorted SHA-256 is the corpus's, `821a53d7...a3a99e3`. `terrain.rs` has no diff from main
   (4e1b2b7), and `production_flies_the_legacy_airborne_path_bit_for_bit` passes.
8. **Prototype and production agree: passes.** All twelve comparisons are identical, tick for
   tick: steering (33,600 live ticks), shimmy (28,800), shimmy into the stops (48,000),
   energy (28,800), grades (36,000), idle and no fuel (18,000), run-up and full power
   (18,000), take-off (5,505), landing (4,096), resume (6,000), the failed tick (1,202) and
   check 1 (7,200). The bumps gates' runs through production at seeds 0 and 172 pass too.
9. **Mutations: pass, each failing as predicted.** Each flew the nine circuits and the taxi
   through production, with the sink. Each result is the trial's:

   | Mutation | Circuits through (of 9) | Largest mismatch, both inside | Fails |
   | --- | --- | --- | --- |
   | Without the signed depth (*gear-unsigned*) | 6: the take-offs at seeds 7, 2 and 5 fail at 33.5 to 33.8 s (1.27e-6, 1.22e-6, 1.51e-6) | 1.9e-6 | Gate 1, and gate 3 |
   | The signed depth without the plane (*signed only*) | 0: every landing fails at 61.85 to 61.93 s (1.86e-6 to 2.12e-6) | 2.0e-6 | Gate 1, and gate 3 |
   | Heights from ECEF points (*gear-ecef*) | 9 | 1.2e-10 in the circuits, 3.5e-11 in the taxi | Gate 3 |
10. **How far the rows move: passes.** The largest move is 3.36 mm, in gate 1's flights
    (circuit seed 3, on its bumps), and 0.029 mm in the suite (the take-off and landing
    through production). The bound is 11 mm.
11. **The degenerate plane ends the flight as crashed: passes.** The trainer is banked 85
    degrees, right wing down. Its right main is 0.1 m inside the band, the CG 1.708 m above
    the plane, and the ground points' twice-area is 0.3509 m^2. The binding reports the plane
    degenerate. Through the prototype the tick flies no substep and ends crashed where it
    started. Through production's engine it does the same, and the engine is paused with
    `PauseReason::Crashed` after one tick. Raised to 0.6 m clear at the same attitude, with no
    wheel in the band and the CG 2.208 m up, the plane isn't degenerate: the tick flies its
    four substeps, and the flight is neither crashed nor paused.
12. **Nothing new read: passes.** One production bind reads three terrain samples, with every
    wheel inside the band and with none. They are taken at the wheels' centers' latitudes and
    longitudes, in the gear's order, bit for bit. The taxi's recording holds what it held
    before:
    - 1 terrain reference: `analytic-range-v1`, identity 2d116d5c..., `Patched`;
    - the materials asphalt (`a1...`) and dirt (`d1...`), both explicit;
    - the edge (`e1...`), from either side.

**KJAC, reported and not a gate** (the review's answer 1). Every figure the measurement
prints but one is the trial's ([the run of (f)](#the-run-of-f), item 7), to every digit:
- the 12,120 placements;
- (f)'s angles to each wheel's own normal (the aprons' largest 0.101 rad, the grass's 0.148
  and 0.083);
- the counts over 0.04 rad (3,819, 17,526 and 2,557);
- (c)'s figures and today's mains' angle.

The one that moves is `|d_f|`, the wheels' heights from (f)'s plane less their own. It moves
in its fourth digit, at the scale of hundredths of a nanometer. On the runway centerline the nose's p99 is
3.429e-5 mm where the trial had 3.426e-5. The figure is rounding, under 1e-8 m on the
pavement. It moves because the measurement's stance is the trainer parked for 15 s through
the harness's binding (`kjac::stance`), which is now (f), where the trial's KJAC run settled
it as-is. The stance prints the same to every digit shown. A diagnostic rerun after the gated
run, with the stance settled as-is (`VFS_TRIAL_COMMON_PLANE=as-is`), prints the trial's
output line for line.

**The full verify passes** (`cargo xtask verify`, on the same tree): the format check, the
scan, clippy with `-D warnings` over the workspace, and the workspace's tests, 828 passing in
73 result groups, none failing, 25 ignored.

**For the review, three choices in the implementation at a degenerate plane** (in
[The degenerate plane](#the-degenerate-plane), "As implemented"):

- The engine's sensors still read the force without the tires at that pose, after the
  crash.
- A frame observation there reports no tire in contact.
- The bare harness, which has no crash rule, refuses the substep with an error.

## What reruns and what moves

(f) changes where every loaded tire's rows act by up to millimeters, and their direction by the
gear plane's tilt, so every contact solve's bits move. Nothing outside the M7 contact moves.

- **Moves, and reruns at its frozen thresholds:** every slice 1 gate (the static hold, the
  taxi steering, the shimmy, the energy, the bumps and materials, the substep halving, the
  hard landings, the touchdown frames, the take-off and landing checks), the adapter
  prototype's and step 2's gates through production, and the replay gate. Their measured
  numbers are re-recorded in their notes beside the old ones; their thresholds don't change.
  Gate 5 lists them.
- **Restated, before the run, as written above:** the three assembly tests of the clear-wheel
  rule, and the parked kick's check, as the review restated it.
- **Step 3's taxi margin** (m7-adapter-step3.md, 79fc4be): 9.24e-7 m/s today; the trial
  gives 1.0e-16 under (f), as under (c).
- **The hard landings' stall** (m7-hard-landings.md, cbc7ea3): the fourteen touchdowns'
  residuals, up to 7.8e-7 today, are at most 5.5e-15 under (f) in the trial (1.1e-14 under
  (c)).
- **Step 4's gate 4** compares against the traces on the tree step 4 starts from
  (m7-adapter-step4.md, daef73e): if (f) lands first, its re-baselined traces are that
  reference, and this review is where their change is judged.
- **New, in production once contact mode is admitted:** a degenerate plane with a wheel in the
  band ends the flight as crashed (gate 11).
- **Doesn't move:** the solver (`solver.rs`: its sweeps, 48, its limit, 1e-6 m/s, and its
  algorithm), the integrator, the world (`AnalyticTerrain`, the golden corpus's bits, and the
  world's normals, which (f) doesn't read for the rows), legacy flight, the materials and their
  identities, recordings' formats and what their lists hold (gate 12), and the app's
  rendering: contact mode is admitted only in tests (step 2's guard), so nothing the app draws
  moves.
- **Test-only code that stays:** the capture, the replica-matching solver test
  (`the_mains_sideways_rows_stall_at_their_free_speeds_difference`, which keeps today's
  failing system as data and doesn't move), the stats sink (`VFS_SOLVER_STATS`, and
  `VFS_SOLVER_STATS_AT` for one solve by index), the diagnosis, `trial_parked_kicks` and the
  KJAC measurement. The trial's switch stays, test-only, as gate 9's mutation switch: (f)
  becomes the binding's only behavior, the variants revert one part each, and (c)'s plane
  stays a mode beside them, as the comparison the KJAC measurement and the parked kicks make.
