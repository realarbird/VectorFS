# M7 instantaneous contact assembly

This is a test-only follow-up to the foundation/profile approved at `79f3d03`,
based on main `57b2d4f`. It assembles the kinematics for the existing coupled
solver and instantaneous body/rotor mass. Production M7 admission remains
refused. It does not integrate a trajectory, choose modes/coefficients or
advance any accepted state. No frozen fixture, tolerance or estimate changes.

## Coordinates and geometry

The ten generalized rates are ECEF translation, body angular velocity relative
to ECEF, three relative forward-positive wheel spins, and one optional relative
caster rate. A future live caller must convert the state's inertial body angular
rate by subtracting the body-resolved Earth rate, and convert it back after the
instantaneous solve. Predictor frame/gyroscopic/transport terms remain work for
the integrator; this module only describes frozen geometry during an impulse.

Each wheel supplies its centre relative to the instantaneous CG, positive-spin
axis, radius, and optionally its surface: a unit normal and the centre's height
over the surface plane along it. The caster supplies the
resolved wheel index, pivot, positive-steering axis and a positive stop lever.
The stop lever changes the row units and must be accounted for in
the caller's impulse limits/targets, rather than changing physical torque.

For an authored aircraft, `Assembly::from_gear` builds geometry and mass together
from the same three gear records. It checks unique IDs and resolves the steering
profile by gear ID. Each neutral wheel centre is the authored gear position
relative to the current CG. The pivot sits one trail distance forward of the
neutral centre. Right steering rotates the axle and wheel centre about body down.
The stop row uses the trail as its lever. The caller supplies a surface (normal
and centre height) or an airborne result for each identified wheel at its
articulated centre. A
surface error rejects the assembly. Choosing the contact band and calculating
suspension support still belong to the aircraft predictor.

In body coordinates, let `a` be the unit spin axis, `n` the unit surface normal,
`R` the radius and `c` the wheel centre. Then:

```text
g = |n - a*(a.n)|
d = -R*(n - a*(a.n))/g
f = (a x n)/g
right = f x n
r = c + d
depth = R*g - height
p = r + max(0, depth)*n
```

`d` is the lowest point of the tilted circular tread, not an arbitrary sphere
point: `|d|=R`, `a.d=0`, and its normal support radius is `-d.n=R*g`. `depth`
is how far that point lies under the surface: the strut's compression, since
the wheels are fixed in the airframe and the struts are compliant. `p` is where
the tread meets the surface (7 December, below). The tyre
frame is tangent to the sampled surface. At zero camber, positive spin about
negative wheel-right produces tread velocity `-R*f`. A wheel lying flat on the
surface has no unique tangent direction and is rejected with a typed error
when contact geometry is requested.

The approved mass primitive has no wheel/caster rotor cross-inertia term. A
caster installation therefore requires its axis perpendicular to the selected
wheel's spin axis; unsupported configurations fail closed. `Assembly::mass`
builds the matching mass with the same normalized axes and requires the caster
geometry/inertia options to agree. This is still the approved instantaneous
fixed-axis model, not a completed articulated inertia/transport predictor.

## Rows and impulses

For either tangent direction `t`, with ECEF rotation `Q`, the tyre row is:

```text
translation:       Q*t
body angular:      p x t
own wheel spin:    t . (a x d)
caster, if bound:  t . (s x (p - pivot))
```

The rows measure the airframe's velocity at `p`, where the real tread stands
on the surface, and the wheel's own spin at its full radius; the strut's
telescoping speed is left out. Until 7 December they used `r`, the lowest point
under the surface. Then a rolled airframe's two mains sit at different depths,
and any roll rate moves them across the surface relative to each other by the
depths' difference times the rate. No impulse can remove that: their lateral
rows are the same but for it, so the residual of block Gauss-Seidel stalls at
the mismatch. In the taxi harness it was about 1e-6 m/s under a throttle step
and failed the frozen gate; a turn's roll transient makes it larger. At `p`,
every tread on one plane slips in that plane alone and the mains' lateral rows
coincide, a redundancy the sweeps handle. A strut's force along the normal has
the same moment at `p` as at `r`, and their normal speeds are equal, so the
struts' support is unchanged. A clear wheel (negative depth) keeps `p = r`, so
the rows are continuous at touchdown.

The forward row measures ground-relative forward velocity minus tread speed;
the side row is positive towards wheel-right. The published overspeed-positive
slip ratio will use the opposite sign from the forward row. Every wheel also
has a brake row `R*relative_wheel_rate`. The optional stop row is
`stop_lever*relative_caster_rate`, matching the existing solver's m/s units.
Brake and mechanical-stop rows have no direct body-wrench entries: the opposite
body reaction already comes through the coupled inverse mass.

The solver receives `J*v` and `A=J*M^-1*J'`. Its row impulses map back as `J'*p`;
`Assembly::apply` applies their coupled mass response and checks finite energy.
The instantaneous kinetic-energy change is
`p.(J*v) + 0.5*p.A*p`, as reported by the existing solver. Tyre/brake cross
terms and full rotor/body energy are retained. No heap allocation, hidden
memory, terrain IO, random phase or accepted-state write occurs in assembly.

## Outside the contact band

An absent surface produces no tyre rows or contact frame, while the wheel brake
and mechanical caster stop remain usable. Nonzero tyre impulses without a
surface are rejected. This permits airborne braking without a terrain query or
a fabricated tangent frame, including at a 90-degree bank. The caller must set
the corresponding tyre limits to zero. Missing required terrain **inside** the
contact band must fail/pause in the evaluator; it must not be converted to an
absent-contact fallback. Normal compliance, contact admission and immutable
terrain/material/replay identity checks are not implemented here.

## Validation and remaining work

The new checks compare each row with independent finite rotations of marked
tread points, including body/caster motion, camber, nonidentity attitude,
different wheel radii and reordered gear. Other checks cover virtual work and
the physical contact wrench, coupled three-wheel solve/work identity, airborne
brake and caster-stop reactions, unavailable surfaces and malformed geometry.
The source and structured test/legacy evidence accompany the exact review
request. These algebraic tests are not the static-hold, 5 kt steering, shimmy,
braking, replay, performance or cockpit gates.

The test-only 480 Hz integrator consumes the resulting mass and geometry.
Checks on the authored trainer rotate the gear order through all three slots.
Other fixtures distinguish left and right wheel inertias, radii and surface
availability, and compare the steered centre and axle with an independent finite
rotation. Gyroscopic, rotating-frame and steered-axle transport prediction is
in `ground/predict.rs` (7 December). The struts' support is `ground/support.rs`,
and a test-only taxi harness (`ground/taxi.rs`) binds the trainer on an
analytic plane for the static-hold gates ([static hold](m7-static-hold.md)).
Live surface binding, dependency recording, v4 replay and the remaining
physical and performance gates remain open.
[Contact integration](m7-contact-integrator.md)
