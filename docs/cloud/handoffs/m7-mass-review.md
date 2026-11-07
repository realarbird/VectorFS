# M7 instantaneous mass follow-up: a678796

An internal wheel brake must transfer angular momentum to the airframe. A
wheel-only velocity update loses that reaction and makes the contact solver's
kinetic-work budget incomplete. This test-only foundation stores the authored
locked-rotor inertia and subtracts the installed axial rotor terms to obtain the
carrier inertia. The inverse uses a fixed-size Schur complement, and the contact
operator is formed as J M^-1 J^T with the symmetric half copied exactly.

The five new analytical checks cover reconstruction of generalized impulses,
internal wheel/caster angular-momentum conservation with a real body reaction,
impulse work versus total kinetic-energy change, exact operator symmetry with
nonzero coupling, and invalid mass/axis/caster-coordinate rejection. The full
foundation has sixteen tests. No dynamic allocation occurs in the new operator.

The source archive and verification status are in m7-mass-full-verify.json.
Focused results and final review gates are in m7-mass-review.json. The completed
0911964 foundation verification and native Metal smoke remain separately pinned
in m7-foundation-full-verify.json. No result is inferred from a cached executable's
name; all workspace packages were cleaned before the follow-up full run.

This is a fixed-axis impulse primitive, not a complete articulated wheel assembly
or a live M7 evaluator. Contact Jacobians, steering transport and gyroscopic
prediction, integration, roughness, recording and physical validation remain.
The authored parameter proposal awaits Claude's decision before trajectories.
No Windows result or new aircraft handling/performance claim is made.

Community experience is thin for aircraft contact. The first-person
[Dynquora report](https://dev.to/connect_app_es/introducing-dynquora-building-an-open-source-physics-engine-with-c11-and-xpbd-3n3j)
describes fixed-capacity physics storage and separation from its viewer;
[Kinewright Wheels](https://dev.to/dimonb19a/kinewright-wheels-the-second-engine-48dj)
explicitly limits its claims to a kinematic wheel model. These support bounded
storage and precise scope statements only; neither validates aircraft friction,
this mass operator or the M7 coefficients. No external solver code is copied.
