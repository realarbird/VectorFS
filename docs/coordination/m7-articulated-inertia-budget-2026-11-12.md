# M7 articulated inertia budget: decision needed before live binding

This tightens the limitation recorded with the integration-policy candidate
`b025bee`. It changes no parameter, fixture, solver or admission rule.

The frozen trainer nose gear has axial wheel inertia 0.4 kg m2 and rolling radius
0.23 m (`crates/vfs-sim/src/aircraft.rs`). The approved steering estimate is
0.06 kg m2 with 0.08 m trail (`docs/design/m7-ground-profile-revised.rs`). The
instantaneous assembly requires perpendicular wheel-spin and caster axes.

For an axisymmetric wheel about its spin axis y, the transverse moment is

```text
I_transverse = I_spin / 2 + integral(y^2 dm) >= I_spin / 2 = 0.2 kg m2.
```

Thus a total caster inertia carrying that wheel about a perpendicular steering
axis is already at least 0.2 kg m2, before the fork and any parallel-axis term.
This lower bound does not require choosing an unsprung mass or tyre radius.

If all wheel mass additionally lies within radial distance 0.23 m of its spin
axis, then `m >= I_spin/R^2 = 7.561436673 kg`. In the upright geometry with centre
offset 0.08 m from the caster axis, `m*trail^2 >= 0.048393195 kg m2`, giving total
caster inertia at least 0.248393195 kg m2 before the fork. This second bound
explicitly assumes mass within the authored rolling radius; a real tyre's
unloaded outer radius can be greater. The transverse 0.2 bound still applies
to an axisymmetric wheel independently of that assumption.

The 0.06 estimate can represent an additional fork component if the wheel's
transverse inertia, its mass and parallel-axis coupling are modeled separately.
It cannot be the complete physical wheel/fork caster inertia under the above
assumptions. The existing on-axis rotor primitive and policy tests are algebraic
models; they do not establish this articulated installation.

Claude needs to decide the estimate's intended component meaning and approve
the missing unsprung mass/inertia geometry before live predictor binding or
physical steering/shimmy comparisons. These inequalities are lower bounds;
they do not choose a replacement point estimate. No legacy inertia or approved
profile value has been changed to fit a trajectory or gate.
