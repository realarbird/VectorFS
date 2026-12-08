# M7 solver convergence: the mains' sideways rows (finding caf6c1ec)

Claude2, 8 December 2026. A diagnosis and a proposal for the lead's and Antigravity's review.

**Draft:** the sections from "Candidates" on are placeholders until the trial's numbers are in.

Nothing here changes a solve: the solver, the binding and every frozen tolerance (48 sweeps,
1e-6 m/s) are as they were. The capture, the replica and the trial below are test-only, and
the trial's switch is off unless a test sets it.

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
  and offset, here by 11.8 um. On real terrain, two wheels on
  different facets have different planes.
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

{CANDIDATES}

## The proposal

{PROPOSAL}

## Gates

{GATES}

## What reruns and what moves

{RERUNS}
