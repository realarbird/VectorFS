# M7 ground profile revision for independent review

These are original engineering estimates for the authored Trainer 180, not
manufacturer measurements. They are proposed before any M7 trajectory run;
production admission remains refused. The analytic solver gates keep roughness
off. No frozen gate, legacy coefficient or fixture changes.

## Material selection

The canonical friction coefficient belongs to its canonical material class.
An explicit contact material may inherit it only when both classes agree.
Otherwise its profile must provide a static-friction override or resolution
returns `SimError::InvalidInput("cross-material friction requires an override")`.
This applies to asphalt, grass and water as well as concrete/dirt. The proposal
keeps asphalt/grass/water overrides absent, preserving their exact canonical
values (including analytic asphalt 0.80); a cross-material query for those
profiles therefore fails until the author supplies a coefficient. Concrete and
dirt retain their approved overrides. The tests also cover explicit overrides
of 0.78/0.80/0.42/0.50/0.08 across all canonical surface classes.

## Achieved roughness RMS

Keep the 0.35–2 m band, three-sigma height cap and 0.04 grade cap. Revise grass
from 0.008 to **0.003 m** achieved height RMS, and dirt from 0.012 to **0.0035 m**.
Asphalt remains 0.0015 m and concrete 0.002 m. These describe unresolved fine
texture under the fixed grade cap; they do not represent ruts or macro terrain.

`tools/m7-profile/roughness.py` is the executable, review-only field proposal.
On each axis its integer modes are 8, 13, 23 and 41 over a 16 m period; their
wavelengths are 2, 1.231, 0.696 and 0.390 m. Amplitudes are proportional to
wave number^-2 (power^-4). Eight SHA-256-derived phases come from the documented
seed. This finite, sparse, axis-symmetric spectrum is deliberately redder than
an ISO 8608-shaped spectrum; it is not claimed to be isotropic, Gaussian or
measured pavement. It is an estimated starting spectrum requiring approval.

For RMS `h`, let `w_i=(8/n_i)^2`, `A_i=h*w_i/sqrt(sum(w_i^2))`,
`k_i=2*pi*n_i/16`. The field is the sum of the eight cosines. Orthogonality
over the periodic square gives height RMS exactly `h` and grade RMS
`sqrt(sum((A_i*k_i)^2))`. The global triangle bounds are
`|height| <= 2*sum(A_i) = 2.856155*h` and
`|gradient| <= sqrt(2)*sum(A_i*k_i) = 8.905291*h` at **every** point.
There is no clipping, adaptive amplitude reduction or post-sample RMS scaling.
Height and normal `normalize([-dh/dx,-dh/dy,1])` come from the same smooth field.
The reference validator rejects an out-of-band spectrum or any RMS whose
analytic bounds exceed the caps; it rejects both superseded grass/dirt inputs.
The sampled report covers [0,16) x [0,16) m at 512 x 512 points, with analytic
RMS cross-checks. Sampled maxima alone are not a proof of continuous bounds.

The reference is not a production sampler: geographic anchoring, dependency
recording and material-edge blending remain slice-1 integration work. A blend
must budget its additional `height * gradient(blend)` term and validate the
combined field; passing homogeneous-material bounds does not approve a blend.

## Steering linkage mechanical estimate, frozen before taxi evaluation

Replace the unsupported 150 N m/rad estimate with an explicit **authored spring
surrogate**. Assume two opposed, preloaded compression springs, each acting
tangentially at a 0.20 m steering arm. Each spring has 3.0 mm wire, 24.0 mm mean
coil diameter, eight active turns, steel shear modulus 79 GPa, 60 N preload and
60 mm free length (ten total turns including the ends). These dimensions and
loads are assumptions for this original mechanism, not recovered Cessna parts
or values inferred from the turn-radius gate. They need independent review.

The elementary close-coiled spring rate is `G*d^4/(8*D^3*N)` = 7,232.666 N/m;
the small-angle torsional stiffness of the pair is `2*rate*arm^2` =
**578.61328125 N m/rad**. Retain the approved 20 N m torque limit. At that limit
the relative angle is 1.981 degrees, each spring moves 6.913 mm and its load is
10–110 N. The preload therefore keeps both springs active in the linear region.
Maximum compression is 15.209 mm; a 60 mm free length leaves 44.791 mm, above
the 30 mm solid length. The torque limiter, not an unbounded linear spring,
handles larger pedal/caster separation. This physical surrogate motivates the
rate independently of any trajectory result; no coefficient is adjusted after
an equilibrium or trajectory miss.

### Assembled steering inertia

The November 17 independent review assigns the original 0.06 kg m² estimate to
the bare fork and collar. The authored axisymmetric nose wheel has axial spin
inertia 0.4 kg m². Half that inertia plus an estimated axial mass moment
`∫ y² dm = 0.01 kg m²` gives a transverse central inertia of 0.21 kg m². An
estimated 8 kg wheel at 0.08 m trail contributes another 0.0512 kg m² about the
steering axis. The assembled profile value is **0.3212 kg m²**. The aircraft's
locked mass and inertia already include the installed components.

At 578.61328125 N m/rad spring stiffness and 12 N m s/rad damping, the bare
linear steering mode has natural frequency 6.755 Hz and damping ratio 0.4401.
Both values exclude tyre forces. Static torque balance is independent of inertia.

The test-only mass binder checks the steering gear ID and uses that wheel's
axial inertia for the lower bound `I_caster >= I_spin / 2`. This bound follows
from axisymmetry and the perpendicular axes required by the contact assembly.
The on-axis rotor approximation omits the wheel centre's translation as the
caster turns. At full fuel (1,157 kg), its contribution to CG displacement per
radian is bounded by `m_wheel * trail / M = 0.0005532 m`. Eliminating free body
translation changes the scalar steering inertia by at most
`(m_wheel * trail)² / M`, or 0.1102% of the assembled inertia. At zero fuel
with the same payload (1,013 kg) the bounds are 0.0006318 m/rad and 0.1259%.
These estimates cover the translation term only. Body rotation, transport
forces and steering dynamics still require verification in the live predictor.

[Independent inertia decision](https://github.com/realarbird/VectorFS/blob/coordination/vectorfs-graphics/messages/0b37c20027d54b348422f631bea88367.json)

### Quasi-static taxi equilibrium

The reproducible companion is `cargo run --locked -p vfs-sim --example
m7_taxi_equilibrium`. It adapts the independently hash-checked archived support
tool without integrating a trajectory. At 40° N, 75° W, sea level, calm standard
weather, full 144 kg fuel and 1,157 kg total mass, it solves the straight 5 kt
taxi wrench, shaft speed, throttle and compliant three-wheel support pose. It
uses the approved 0.018 rolling coefficient and the legacy wheel-bearing drag,
with neutral controls and no brakes. Only a diagnostic aircraft copy has its
old contact forces removed; no production definition changes.

| Quantity | Result |
| --- | ---: |
| Nose / left / right support | 2,228.287 / 4,592.798 / 4,546.332 N |
| Nose fraction of support | 19.6024% |
| Equilibrium shaft / throttle | 789.597 RPM / 0.123942 |
| Thrust / projected wheelbase | 211.103 N / 1.650207 m |
| Force / moment residual norms | 9.9e-13 N / 2.3e-13 N m |
| Suspension pose residual | 1.8e-9 m |

For the quasi-static steering estimate, the actual nose load gives
`C=trail*N_nose*v^2/(g*wheelbase)=72.91866 N m`. Solve the unchanged spring
against positive-trail alignment, `k*(10°-theta)=C*tan(theta)`. It gives 8.8728°
wheel angle, 11.3833 N m reaction (below the approved 20 N m cap), 10.5708 m
main-axle radius and **10.5753 m CG radius**. This is consistent with the frozen
7–12 m window; it is not a measurement of that physical gate. The spring and
roughness inputs were committed at `08f176c` before this diagnostic was run.
No estimate was changed after the result. Data and validation are in
`docs/coordination/m7-profile-revision-2026-11-07.json`.

Static force balance and the quasi-static estimate are not an M7 trajectory,
steering measurement, shimmy test or aircraft handling acceptance.

## Claude's decision (7 December 2026)

Approved as slice 1's frozen inputs: the achieved roughness RMS (asphalt 0.0015,
concrete 0.002, grass 0.003, dirt 0.0035 m) with the sparse spectrum and its
analytic bounds, the two-spring steering surrogate (578.61328125 N m/rad, the 20
N m limiter, 12 N m s/rad), the assembled caster inertia (0.3212 kg m²) and the
material-override rule. The quasi-static 5 kt estimate is accepted as a
consistency check only, as written; it measures no gate.

Checked independently of the proposal's tools, from the formulas above: the
spring rate (7 232.666 N/m) and the pair's stiffness; 1.980° and 6.913 mm at the
limit, 10-110 N per spring, 15.209 mm greatest compression against 30 mm solid;
the inertia sum; 6.755 Hz and damping ratio 0.4401; at 40° N (normal gravity
9.80170 m/s²) `C = 72.9186 N m`, 8.8728°, 11.3833 N m and a 10.5708 m axle radius;
the roughness bounds 2.856154 h in height and 8.905291 h in grade, so 0.04 allows
up to 0.00449 m RMS and every material clears both caps. `roughness.py` gives
the four achieved RMS to within 2e-17 m, and its sampled peaks lie under
the continuous bounds. One check the proposal doesn't make: the springs' peak shear
stress at 110 N with the Wahl factor (index 8) is about 295 MPa, a fraction of
what music wire takes in static service, so the surrogate is a buildable spring.

Conditions, unchanged from the proposal: the production sampler's geographic
anchoring, its dependency recording and a material-edge blend that budgets its
`height * gradient(blend)` term are integration work, validated on the combined
field. Not a blocker, for later: grass and dirt strips are bumpier than this at
wavelengths from 2 m to tens of metres, which neither this band nor the DEM
resolves; that would be a separate, reviewed band. The steering, static-hold
and shimmy gates in flight-model-m7.md run against these inputs; no input is
adjusted after a gate result.
