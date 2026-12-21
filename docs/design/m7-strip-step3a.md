# M7 slice 2, step 3a: `strips::checked_definition` (plan and gate, before code)

Claude2, 15 December 2026. **A plan for the lead's review.** Docs only: no code, and no gate has
run. It plans step 3a, which m7-strip-step3.md's "Step 3a" section places after step 3 and
before step 4 (the lead, answer 1).

It builds on:
- m7-strip-step1.md, item 3's refusal list, as "Antigravity's review" amends it (sections 1 to
  5 and 7; where they differ, that section holds), and gate 5;
- m7-strip-step3.md's "Step 3a": the propwash's and the lag's bounds.

`strips::checked_memory` landed with step 3 (`lag.rs`), with its refusal test on the profile
(step 3's gate 5 item 7), so step 1's item 6 is done. This step is the definition only.

## The function

```rust
pub(crate) fn checked_definition(
    a: &AircraftDefinition,
    d: &StripAerodynamicsDefinition,
) -> Result<(), SimError>
```

- In a new module, `vfs-sim/src/strips/validation.rs`. It's `pub(crate)` and dead in production
  until admission (step 7), as the rest of the module is. Gate P's grep still holds: no
  production code names `strips::`.
- It reads the aircraft's `wing_area` and `prop_diameter` only.
- **Its error is `SimError::InvalidInput`, whose message is a `&'static str`.** So each check has
  its own fixed message, starting with its id below: `"strip definition P4: a panel is
  reversed"`. The message doesn't name the surface or the index; the test that edits the
  profile knows which.
- **It's a sequence of checks, one function each,** called in the order below with `?`. A
  later check may rely on an earlier one: the mirror comparison on finiteness, the strip edges
  on the panels, the lag distances on everything. Each check's mutation deletes its one call.
- `prepare` doesn't call it. It still refuses what it can't build, as now, and still refuses a
  strip that isn't aft of the wing (the lead: N3 is checked in both).
- **`prepare` is split in two:** `build`, which makes the prepared form with every lag distance
  as computed, and `prepare`, which is `build` followed by its refusal of a distance ≤ 0, with
  the same message as now. E1 and N3 call `build`. So a definition `checked_definition` accepts
  always prepares.

## The checks

The id is the message's prefix. "S" is a surface's span, l₁ + l₂ + …, in Antigravity's section
3's measure. R is `prop_diameter / 2`.

**The aircraft**
- **A1.** `wing_area` or `prop_diameter` isn't finite and > 0. (The aircraft's own validation
  requires both; this keeps the function's own divisions safe.)

**Finiteness** (Antigravity's section 2)
- **F1.** A number in the group isn't finite: any panel coordinate, chord or incidence; any
  control's span, chord fraction, deflection, angle or table entry; the body's drag area, drag
  point and K; the interference's half-width and factor; the warning's station and margin; any
  polar's Reynolds number and points; the propwash's hub and band; the lag's minimum airspeed.

**Surfaces** (sections 4 and item 3)
- **S1.** A surface id is empty, or two are the same.
- **S2.** No surface is a Wing.
- **S3.** A strip count is 0 or above 64.
- **S4.** A `mirror_of` names no surface, names itself, or names a surface that has its own
  `mirror_of` (a chain).
- **S5.** Two surfaces name the same one.

**Mirroring** (section 4)
- **M1.** Within a pair, a field differs that isn't on the list, or a listed field isn't
  negated. The list: `id`, `mirror_of`, every y coordinate (negated), and the ailerons'
  `deflection_per_command_rad` and `angle_per_command_rad` (negated). Everything else compares
  with f64 `==`: kind, `reflected_at_root`, the panel count, each panel's x and z, chords,
  incidences and `polar`, the strip count, the control count and order, and each control's
  kind, spans, chord fraction, both tables, and every other control's deflection and angle.

**Panels** (section 3)
- **P1.** A surface has no panels.
- **P2.** A root or tip chord is ≤ 0.
- **P3.** A panel's span l = hypot(Δy, Δz) of its leading edges is 0.
- **P4.** A panel is reversed: its (Δy, Δz) has a dot product ≤ 0 with the first panel's.
- **P5.** Panels aren't contiguous: a root leading edge, root chord or root incidence isn't the
  previous panel's tip value, by f64 `==`.
- **P6.** A panel break isn't on a strip edge: at each break s_k, q_k = (s_k × n) / S computed in
  that order, and refused unless |q_k − round(q_k)| ≤ 1e-9 and
  1 ≤ round(q_1) < round(q_2) < … ≤ n − 1.
- **P7.** A panel's `polar` names no polar.

**The wing's area** (section 3)
- **W1.** Σ (root chord + tip chord)/2 × |Δy| over every Wing panel differs from `wing_area` by
  more than 1e-6 m².

**Controls** (sections 1 and 5, and item 3)
- **C1.** A control on the wrong kind of surface: Flaps and Aileron on a Wing, Elevator and Trim
  on a HorizontalTail, Rudder on a Fin.
- **C2.** A control appears twice on one surface.
- **C3.** A span with start < 0, start ≥ end, or end > S × (1 + 1e-9).
- **C4.** A chord fraction outside (0, 0.5], or nonzero for Trim.
- **C5.** A deflection per command that's 0 or has |d| > π/2, or isn't positive for Flaps.
- **C6.** An angle per command that's 0 or of the other sign from the deflection.
- **C7.** A Trim with a `large_deflection` table.
- **C8.** Any other control's `large_deflection`: empty; δ not strictly increasing; no point
  equal to (0, 1); a first δ above −|d| (above 0 for the flaps) or a last δ below |d|; a factor
  outside (0, 1].
- **C9.** `cl_max_increment`: empty on the flaps, or not empty on any other control; δ not
  strictly increasing, or below 0; a first point that isn't (0, 0); a last δ below d; an
  increment outside [0, 2].

**Polars** (item 3 and section 7)
- **Q1.** Two polars have the same id.
- **Q2.** A Reynolds number ≤ 0.
- **Q3.** Fewer than 2 or more than 1024 points, or the four columns' lengths differ.
- **Q4.** α doesn't start at exactly `-PI` and end at exactly `PI`, compared to the bit.
- **Q5.** α isn't strictly increasing.
- **Q6.** A value outside |cl| ≤ 2.5, 0 < cd ≤ 2.1 or |cm| ≤ 0.75.
- **Q7.** cl, cd or cm differs between the two ends, by f64 `==`.

**The rest** (item 3)
- **R1.** The body's drag area outside [0, 2] m².
- **R2.** The body's |K| above 0.2.
- **R3.** The interference's half-width outside [0, 2] m.
- **R4.** The interference's factor outside (0, 1.5].
- **R5.** The warning's surface doesn't exist or isn't a Wing.
- **R6.** The warning's station outside [0, S], with S summed in panel order. That's exactly
  how far `prepare`'s search for the warning strip reaches, so unlike a control's span end it
  has no tolerance.
- **R7.** The warning's margin outside (0, 15°].

**Step 3's fields** (m7-strip-step3.md, "Step 3a"; finiteness is F1's)
- **N1.** The propwash's edge band outside (0, R/√2]. R/√2 is computed as `R / SQRT_2`.
- **N2.** The lag's minimum airspeed ≤ 0.
- **E1.** `build` refuses it. After the checks above, only `Polar::new`'s own needs remain:
  an upward zero-lift crossing, two nodes from −2° to 6°, and a positive lift slope over them.
  Item 3 doesn't list them; they're the evaluator's (step 2).
- **N3.** A tail or fin strip isn't aft of the wing: its dᵢ = (the wing strips' area-weighted
  mean reference point)ₓ − (its own reference point)ₓ ≤ 0, from `build`. `prepare` keeps its
  own refusal.

That's 43 checks. Not refused, as item 3 doesn't list them: a polar no panel uses (its table
is still checked), `reflected_at_root` against the kind, and the body's drag point beyond
finiteness.

## Gate V (step 1's gate 5)

Called gate V here, and `strips/gate_v.rs`, because step 3's gate 5 has the name and the file.

1. **The control.** `checked_definition(trainer_m7_ground(), the profile)` is `Ok`. It's gate 4's
   first clause, `gate_4_the_profile_is_accepted`, moved here as "The order" says.
2. **One refusal test per check**, 43 tests, named by id (`gate_v_p4_reversed_panel`).
   - Each edits the trainer's profile, or for A1 the aircraft, and asserts the exact
     `Err(SimError::InvalidInput(message))` of its own check, so a refusal by another check fails
     it.
   - A check with several clauses has one case per clause in its test, each asserted the same
     way: for example P5 has three (the leading edge, the chord, the incidence), Q6 has one per
     bound, and M1 has one per field group and listed field in section 4. F1 has one case per
     field named in its line, as NaN, and +∞ and −∞ on the fin's root chord.
   - R6 has a case one ulp past S, which only the exact rule refuses. E1 has two cases, each
     an added polar no panel uses that passes Q1 to Q7: one with only its two ends (no crossing,
     no nodes in the window), and one whose lift falls from −2° to 6°.
   - **Edits keep every other check passing.** M1 runs before the panel and control checks, so an
     edit to one of a pair is caught as a mirror difference. Every test that edits a surface's
     geometry or controls edits a pair through a helper that edits the left surface and rebuilds
     its mirror by the section 4 rules. The fin has no mirror and is edited directly. For
     example, N3 moves the fin's x forward 10 m, and separately both half-tails'; moving x
     changes no span or area.
3. **Mutation-checked once each:** each check's call deleted from `checked_definition`, its test
   run, the test seen to fail, the file restored and compared equal. The control (1) is run with
   each mutation too: deleting a check never makes the profile refused.
4. **Gate P:** the scratch grep, no production code names `strips::`.

The gate runs once, on the code's tree. If a test fails because its edit trips another check, a
fault in the test, not the code, that's reported before any change, and the change goes to the
lead before the rerun.

## The commits

1. This plan.
2. Gate V as tests, over `checked_definition` returning `Ok(())`, a stub with no behavior, before
   the code. Every refusal test fails on it by design; nothing is run but a build.
3. The code: `validation.rs` and `prepare`'s split into `build`. Then the gate's one run,
   the mutations, fmt and clippy `-D warnings` on `vfs-sim`, and a full `cargo xtask verify`.
   The results go into this note's "As run", and the step to the lead and Antigravity.

## Questions

1. **A1:** keep it, or leave the aircraft's numbers to the aircraft's validation?
2. **The exact-message assertion:** the plan asserts each check's own message, which makes each
   test fail closed on a misrouted refusal. Item 3 asks only for a refusal. Agreed?

## As committed (15 December)

- **Gate V** (commit 2) is `a50d321`, built and never run.
- **The code** (commit 3) is `06d1b0f`, on top of the flaps' profile commit `a186c91`.
  - `validation.rs` holds the 43 checks above, one function each, in the order above, each
    with the message gate V asserts.
  - `prepare` is split as planned. `build` keeps every lag distance as computed. `prepare` is
    `build` followed by the same refusal of a distance ≤ 0 or NaN, with the same message.
    Nothing in `build` refuses after the distances, so `prepare` accepts and refuses what it did
    before. `panel_span` is `pub(crate)`, for the spans' sums.
  - fmt and clippy `-D warnings` on `vfs-sim` are clean.
- **By reading only,** gate V's cases were checked against the flaps' new tables:
  - C8's cases edit the rudder's table, which is unchanged.
  - C9's premises hold on Report 661's increment: from (0, 0), ending at 30°, six points, none
    above 2.
- **Gate V hasn't run.** It runs once after the lead answers the questions above. If a check is
  dropped or changed, gate V and the code are restated in a disclosed commit first. The
  mutations (item 3) follow it, each also running the control, with the file compared equal
  after.

## As run (15 December)

**The lead's answers** (15 December, 12:29 UTC), before anything ran:
- **A1:** kept.
- **Exact-message assertions:** agreed, on one condition: E1 returns its own static message,
  "strip definition E1: …", and doesn't pass `build`'s error through. `06d1b0f` does that.
- **E1, R6 exact with the one-ulp-past-S case:** agreed. Control span ends keep their 10⁻⁹.
- So gate V runs its one run, then the 43 mutations with their controls.

**Gate V,** once, on `c1d4ba8` (my branch, with step 3's landing merged in):
`cargo test -p vfs-sim --lib -- strips::gate_v --test-threads=1`. 44 passed, 0 failed, exit 0:
the profile accepted, and each of the 43 checks' cases refused with that check's own message.
It ran 44 tests in name order: `gate_v_1_the_profile_is_accepted`,
then one per check, A1, C1 to C9, E1, F1, M1, N1 to N3, P1 to P7, Q1 to Q7, R1 to R7, S1 to S5
and W1. Its output went to a scratch log, read before this note, not committed.

**Gate P,** by search: no `strips::` path outside `crates/vfs-sim/src/strips/`. The only other
`checked_definition` is `systems::validation`'s, an unrelated function. It holds.

**The mutations** (item 3), once, after gate V's run, in a scratch worktree at `c1d4ba8`, by a
script that isn't committed. For each of `checked_definition`'s 43 calls in turn:
- It deleted the call's line (`    x?;`). For N3, the tail call, it put `let _ = &built; Ok(())`
  in its place.
- It ran `cargo test -p vfs-sim --lib -- --exact` with that check's gate V test and the control,
  `gate_v_1_the_profile_is_accepted`.
- It recorded the check's test as detected (failed), survived (passed) or not built, and the
  control's result, then moved on to the next call.

At the end it wrote the original file back and compared it.

**The result:** all 43 detected, and the control ok in all 43. "restored equal: True".
`validation.rs`'s sha256 was `98b5ac4f…5d38` before the run and after it. The worktree's
`git status` was clean after it. The log, verbatim:

```
a1 gate_v_a1_the_aircraft: detected; control ok
f1 gate_v_f1_a_number_isnt_finite: detected; control ok
s1 gate_v_s1_surface_ids: detected; control ok
s2 gate_v_s2_no_wing: detected; control ok
s3 gate_v_s3_strip_counts: detected; control ok
s4 gate_v_s4_mirror_names: detected; control ok
s5 gate_v_s5_two_name_one: detected; control ok
m1 gate_v_m1_a_pair_differs: detected; control ok
p1 gate_v_p1_no_panels: detected; control ok
p2 gate_v_p2_chords: detected; control ok
p3 gate_v_p3_no_span: detected; control ok
p4 gate_v_p4_reversed_panel: detected; control ok
p5 gate_v_p5_not_contiguous: detected; control ok
p6 gate_v_p6_strip_edges: detected; control ok
p7 gate_v_p7_unknown_polar: detected; control ok
w1 gate_v_w1_the_wings_area: detected; control ok
c1 gate_v_c1_placement: detected; control ok
c2 gate_v_c2_a_control_twice: detected; control ok
c3 gate_v_c3_spans: detected; control ok
c4 gate_v_c4_chord_fractions: detected; control ok
c5 gate_v_c5_deflections: detected; control ok
c6 gate_v_c6_angles: detected; control ok
c7 gate_v_c7_a_trims_table: detected; control ok
c8 gate_v_c8_large_deflection_tables: detected; control ok
c9 gate_v_c9_cl_max_increment_tables: detected; control ok
q1 gate_v_q1_repeated_polar_id: detected; control ok
q2 gate_v_q2_reynolds_number: detected; control ok
q3 gate_v_q3_lengths: detected; control ok
q4 gate_v_q4_ends: detected; control ok
q5 gate_v_q5_angles_increasing: detected; control ok
q6 gate_v_q6_values: detected; control ok
q7 gate_v_q7_ends_differ: detected; control ok
r1 gate_v_r1_drag_area: detected; control ok
r2 gate_v_r2_wing_height_term: detected; control ok
r3 gate_v_r3_fuselage_half_width: detected; control ok
r4 gate_v_r4_fin_sideslip_factor: detected; control ok
r5 gate_v_r5_warning_surface: detected; control ok
r6 gate_v_r6_warning_station: detected; control ok
r7 gate_v_r7_warning_margin: detected; control ok
n1 gate_v_n1_edge_band: detected; control ok
n2 gate_v_n2_minimum_airspeed: detected; control ok
e1 gate_v_e1_the_evaluator_cant_prepare_it: detected; control ok
n3 gate_v_n3_strips_aft_of_the_wing: detected; control ok
restored equal: True
```

**The full verify:** `cargo xtask verify` (the fmt check, clippy `-D warnings` on the
workspace's targets, and the workspace's tests) ran once on `6b5baec`, the commit that records
the runs above. It exited 0: 1160 passed, 0 failed and 51 ignored, in 12 minutes. It's the
flaps' reruns' verify too.
