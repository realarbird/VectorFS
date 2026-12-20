# M7 slice 2: the ground images' fade by the legs' angle

**Status: approved by the lead (14 December, 01:02 UTC), with two notes folded in below; for
Antigravity's review.** Nothing here is admitted. The code and gates F1, F3(a) and F4 follow
in step 2 of the order.
- It answers B's question 6 with choice (i): fix the images first (the lead, 13 December,
  20:53 UTC, taken as lead; Antigravity can overrule it). m7-strip-b.md, section 3, "The answer,
  (i)", lists the lead's four gates. This note writes them down in full, before any code.
- B1's ground draws and the freeze of B's gates wait on this note.
- F2 and F3(b) are committed as tests with B's gates, before B's code (m7-strip-b.md,
  section 6). They haven't run.
- **F2 and F3(b) ran once with B's gates** (14 December, 13:34 UTC; m7-strip-b.md, section 7):
  - Both pass, and F2's mutation fails it. F1, F3(a) and F4 pass again under B as proposed,
    and so do their mutations, except F3(a)'s.
  - F3(a)'s mutation test failed by panicking. With the fade off, B as proposed fails closed
    in the second cell, and `evaluate` panics before the test can assert. The mutation is
    detected, but the harness needed the lead's ruling (B's note, section 7).
  - Under the ruling, the test counts failing closed as detection. It ran once more and
    passed (14 December, 14:14 UTC). `f3a` is unchanged.
- Every number below comes from exploration: test-only runs in the same throwaway worktree as
  B's, never committed, and listed at the end ("The exploration, disclosed"). No gate ran.

## 1. Why

- **The trailing legs are fixed to the body.** They run along body −x (step 2, item 6). With
  the nose up near the ground, they head down into the plane. Their images are reflected, so
  the images' legs come up out of the plane, behind the aircraft and toward it.
- **Where that breaks B** (m7-strip-b.md, section 3, "The envelope"):
  - With the nose 50° or more above the plane, at h/b 0.5 to 1.5, the check fails in up to
    every draw of a cell, and 5% to 32% of the solves fail. Below 50° nothing failed there.
  - The cause is put as geometry: the exploration didn't trace the influences one by one.
- **New since B's note** (the fade's exploration, at K_B 24):
  - It starts lower in one place. Inverted, at h/b 0.3, with the legs 35° into the plane, the
    check failed in 2 of 300 draws.
  - Over 40,000 draws at any orientation, with h/b uniform in [0.1, 2], it never failed below
    40°. In 10° bins from 40° up, the check failed in 7, 30, 63, 135 and 78 draws, and the
    solve in 0, 0, 1, 3 and 1.

## 2. The proposal

**The legs' angle.** Let n̂ be the plane's upward unit normal in body axes, and aft the legs'
direction, body −x. The real legs head into the plane at the angle ψ, with

  sin ψ = −n̂ · aft, so ψ = asin(clamp(−n̂ · aft, −1, 1)),

computed with vfs-core's fdlibm `asin`. ψ is positive when the legs head into the plane, which
is the nose above it. On a level flight path with the wings level, ψ = α.

**The fade.** The images' weight becomes w(h) · v(ψ), where w(h) is the height fade as it is
and

  v(ψ) = 1 at and below ψ₀,
  v(ψ) = 0 at and above ψ₁,
  v(ψ) = 1 − smoothstep(ψ₀, ψ₁, ψ) between, with ψ₀ = 25° and ψ₁ = 40°.

- v is C¹ in ψ, as w is in h.
- The code writes the three branches out, so v is exactly 1 and exactly 0 outside the band
  by construction, not through smoothstep's clamp (the lead's note 2).
- Where w · v is 0, the images aren't built, as now where w is 0. The result there is free
  air's, to the bit.
- It applies to every image the evaluator builds: each surface's own, the wing's at the tail
  and at the fin, and the fin's own in its own plane under B's proposal 2. They all share the
  one plane and the one legs' direction, so they share ψ.

**Why 25° and 40°.**
- **25° is above every landing attitude.** On the gear the tail strikes at 15.1° with the
  struts extended (step 2, item 6). B's landing draws reach 20° of pitch. So v is exactly 1
  wherever the aircraft lands, flares or rolls, and nothing there changes (gate F4).
- **40° is below every failure seen with full images,** except the one inverted cell at 35°
  above. There the fade's weight is 0.26, and in the exploration that cell then passed.
- Both are Estimated, as the height fade's 1.5 and 2 spans are. They become definition fields
  with those (step 2, item 8).

**What it gives up.** Past 40° there's no ground effect. A nose that far up within 2 spans of
the ground is a tailslide or a pull to the vertical near it. Legs fixed to the body are wrong
there anyway: a real wake follows the flow and spreads along the ground. So this is a stated
limit, not a claim of accuracy.

**Not chosen: legs parallel to the plane in ground effect.** That's item 6's fallback, the
classical arrangement. It changes every evaluation over the ground, the landing attitudes
included, so it fails gate F4 and is a larger profile change.

**The code,** test-only like the rest of the evaluator: a settings field
`leg_fade: Option<(f64, f64)>`, in radians.
- `Some((25°, 40°))` in every formulation's settings, B's and D's.
- `None` only as gate F4's reference and in the mutations. With `None`, the code takes the
  current path.
- In `images`, v multiplies w before the test for 0.

## 3. The gates

Written down before any code. Every draw is from SplitMix64, as `tick_identity.rs` implements
it, with seed 0x5EED_FADE, in the order the gates are listed. The exploration's seeds
(0x5EED_E0E3 to 0x5EED_E0E5) and B1's (0x5EED_B001) aren't used.

**The planes.** A plane at bank φ with the legs at ψ has the upward normal
(sin θ cos φ, −sin φ, −cos θ cos φ), with sin θ = sin ψ / cos φ, and the legacy wing point h
above it, as the scan has it. A draw counts only with every bound segment clear of the plane.
- **These aren't 3-2-1 Euler angles** (the lead's note 1). Euler's normal would be (sin θ,
  −sin φ cos θ, −cos φ cos θ). The scan's is unit length, and θ is the scan's own angle, not
  Euler pitch.
- **A plane at (φ, ψ) exists only when |sin ψ| ≤ |cos φ|.** F2's banks, within ±30°, keep
  that up to ψ₁ + 10⁻⁷ (and up to ψ = 60°).

**The flows,** where a gate draws them: the six numbers (V, ω b/2) uniform on the unit sphere
in six dimensions, scaled to 40 m/s, as in B1. The elevator, aileron, rudder and trim are
uniform in [−1, 1], and the flaps in [0, 1]. Sea level.

**The coefficients:** the force over q S and the moment over q S b, with q at 40 m/s and sea
level.

### F1. The fade is continuous in the legs' angle

- v(ψ₀) = 1 and v(ψ₁) = 0, exactly. At every whole degree from −90° to 90°, v is exactly 1 at
  and below 25°, and exactly 0 at and above 40°.
- At 10,001 evenly spaced angles over [ψ₀ − 1°, ψ₁ + 1°], v never increases. Between
  neighbors Δ apart it changes by at most 1.5 Δ / (ψ₁ − ψ₀) + 10⁻¹⁵, smoothstep's largest
  slope.
- **The sign.** With the plane pitched θ nose-up against the body (bank 0, so n̂ =
  (sin θ, 0, −cos θ)), the computed ψ is θ within 10⁻¹² rad, for θ at every whole degree from
  −89° to 89°.
- **Mutations,** each of which must fail F1: ψ with its sign flipped; and v as a step at ψ₀.

### F2. The forces are continuous at its edges

- **The points:** 400 draws, each a flow, a bank uniform in [−30°, 30°], and h/b 0.5 for the
  even-numbered draws and 1 for the odd.
- **At each edge,** ψ₀ and ψ₁, every point is evaluated at the edge ± 10⁻⁷ rad.
- **Passes when** every evaluation settles, and the largest change in any of the six
  coefficients across an edge is at most 10⁻⁶.
- **Under B as admitted** (m7-strip-b.md: K_B 24, the fallback, the fin's floor), because
  F2 judges B's forces and the frozen B has no fallback. So F2 is committed and run with B's
  gates.
- **The exploration** saw 1.6 × 10⁻⁸ at 25° and 2.4 × 10⁻¹⁴ at 40°. Over δ from 10⁻³ to
  10⁻⁹ rad, the change was linear in δ at 25°, where the plane's tilt moves the images, and
  quadratic at 40°, where v and its slope both reach 0.
- **Mutation,** which must fail F2: v as a step at ψ₀. In the exploration, a step jumped by
  0.038 however small δ was.

### F3. The scan's failing cells pass

- **The cells:** every cell of the exploration's scan (m7-strip-b.md, section 3) where a draw
  failed, as (bank, pitch θ, h/b):
  - bank 0: (50°, 0.5), (60°, 0.5), (70°, 0.5), (80°, 0.5), (80°, 1), (90°, 0.5), (90°, 1)
    and (90°, 1.5);
  - bank 30°: (80°, 0.5) and (90°, 0.5);
  - bank 180°: (−90°, 0.5), (−90°, 1), (−90°, 1.5) and (−60°, 0.5);
  - and, from the fade's exploration, bank 180° (−35°, 0.3), the one cell inside the band.
  - Each has the scan's plane, (sin θ cos φ, −sin φ, −cos θ cos φ) with the wing point at h/b,
    and 300 flows, as the scan drew them.
- **(a) Past the fade, on the fade's own commit.** In every cell but the last, ψ is 50° or
  more. Each evaluation, under B and under D at ω 0.1 as they stand, equals free air's at the
  same flow and controls, to the bit: the force, the moment, the warning and every strip's
  record.
- **(b) With B's run, under B as admitted.**
  - In every cell, the check passes for all three systems, and every solve settles with
    ρ ≤ 10⁻⁶ and finite values.
  - The same over the whole of the fade's scan grid: banks 0°, 30°, 60°, 90°, 135° and 180°,
    h/b 0.1, 0.2, 0.3, 0.5, 1, 1.5 and 1.9, and 21 pitches (−90°, −60°, −50° to −25° every 5°,
    0°, 15° to 50° every 5°, and 60° to 90° every 10°), 300 flows in each cell that's clear
    of the plane.
  - B1's ground draws then cover every other orientation, over the faded images.
- **Mutation,** which must fail F3(a): the fade off (`None`).
- **The exploration,** at K_B 24 with the fade: every cell of that grid passed, and all 21,600
  evaluations past 40° equaled free air's to the bit. Without the fade, the cells above failed
  as listed.

### F4. The slice's landing attitudes are bit-identical

Bit-identical, not within a bound. In every input below ψ is at most 20°, below ψ₀, where v is
exactly 1 and w · 1 is w exactly.

- **The inputs:**
  - the diagnostic's ground slice: 1,275 points, each from the three starts;
  - slice gate 4's cases with a height, which slice gate 3 and the cost harness use too: α 4°
    and 0°, at h/b 0.1, 0.2 and 0.5;
  - the ground checks of item 6 (pitch 0);
  - 2,000 landing draws: pitch uniform in [−10°, 20°], bank in [−30°, 30°], h/b in [0.1, 0.3],
    with a flow each. A draw through the plane is drawn again, so all 2,000 count.
- **Under** B with K_B 16 as it stands, and D at ω 0.05, 0.1 and 0.2. With B's run, the
  landing draws run once more under B as admitted.
- **Passes when** every coefficient, the warning, every strip's record and every solve's report
  equal those with `leg_fade: None`, to the bit.
- **Mutation,** which must fail F4: ψ₀ at 10°, which the slice's 15.06° passes.
- **Nothing gated so far changes.** No gated input has a plane with ψ above 15.1°: the slice
  reaches 15.06°, slice gate 4's ground cases 4°, and item 6's checks 0°.

## 4. The order

1. This note. The lead reviews it, and Antigravity when back.
2. F1, F3(a) and F4 are committed as tests, with the fade's code, test-only, before they run.
   Then one run, its output committed before it's read.
3. B's gates freeze, with F2 and F3(b) among them and B1's ground draws over the faded images.
   Then B's tests, code and run, as m7-strip-b.md has them.
4. None of it lands until Antigravity approves. If Antigravity changes a gate after the run,
   the change is disclosed and that gate runs again.

## The lead's review (14 December, 01:02 UTC)

Approved as lead, with no gate changes. Two notes, folded in above:
1. The scan's planes aren't 3-2-1 Euler angles. Say so, so θ isn't read as Euler pitch, and say
   when a plane at (φ, ψ) exists ("The planes", section 3).
2. Write v with explicit branches, so F1's and F4's "exactly" holds by construction ("The
   fade", section 2).

Step 2 of the order goes ahead: the fade's code and F1, F3(a) and F4 as tests, committed
before the one run. Antigravity reviews this note in the same relay as gate 4's chain, and
nothing lands before its approval.

## Step 2: the code and F1, F3(a) and F4 (14 December)

Committed together, test-only, before any of them runs. The run follows, with its output
committed before it's read.

**The code,** in `strips/evaluate.rs`:
- `LEG_FADE`, (25°, 40°) in radians. `Settings::bounded()` and `Settings::damped(ω)` both
  carry `leg_fade: Some(LEG_FADE)`.
- `legs_angle(n̂)` gives ψ = asin(clamp(−n̂ · aft, −1, 1)) with fdlibm's `asin`.
- `legs_weight(ψ, band)` gives v, with three branches: 1 at and below ψ₀, 0 at and above ψ₁,
  and 1 − smoothstep between.
- In `images`, v multiplies the height's w before the test for 0. With `None`, the code
  takes the path it took before.
- One visibility change: the diagnostic's `STARTS` becomes `pub(crate)`, so F4 can use the
  diagnostic's own three starts.

**The tests,** in `strips/fade.rs`, with each gate's mutations as tests that must fail it:
- F1, `fade_f1_is_continuous_in_the_legs_angle`. Its mutations are
  `fade_f1_fails_with_the_angle_s_sign_flipped` and `fade_f1_fails_with_a_step_at_psi_0`. F1
  takes the angle and the weight as functions, so a mutation can stand in for either.
- F3(a), `fade_f3a_the_scan_s_failing_cells_past_the_fade_are_free_air_s`. Its mutation is
  `fade_f3a_fails_with_the_fade_off`.
- F4, `fade_f4_the_slice_s_landing_attitudes_are_bit_identical`. Its mutation is
  `fade_f4_fails_with_psi_0_at_10_degrees`.
- One more, not a gate: `fade_every_formulation_carries_the_band` pins `LEG_FADE` and checks
  that the four formulations' settings carry it. It's kept out of the gates so the gates'
  mutations fail on the evaluations, not on that pin.
- F1 runs with the other tests. F3(a), F4 and their mutations take about 16,800 and 47,000
  evaluations under B and D. They're `#[ignore]`d and run by hand in release, as the
  diagnostic and gate E's item 5 were.

**How the tests read the note, disclosed before the run.** None of this changes a gate.
- **The seed.** Section 3 says the draws are made "in the order the gates are listed". Each
  gate's test starts its own SplitMix64 at 0x5EED_FADE, and draws in the order its own text
  lists. F2 and F3(b) run later, with B's gates. One stream through F2 to F4 would make F4's
  landing draws depend on F2's 400 draws and on F3(b)'s grid. F3(b)'s draws for the 15 cells
  will start at the seed as well, so its first 14 cells get the flows F3(a) drew.
- **A flow** is drawn in the note's order. First come six normals, by Box and Muller with
  fdlibm's `log` and `cos`, normalized and scaled to 40 m/s: the first three give V and the
  last three ω b/2. Then the elevator, aileron, rudder and trim, uniform in [−1, 1], and the
  flaps, uniform in [0, 1].
- **Clear of the plane** means every bound segment end strictly above it.
- **F3(a)** runs at the profile's counts (16, 8 and 8), as the scan did. It checks first that
  each of its 14 cells is clear of the plane with ψ at or above ψ₁, and fails if one isn't.
  It compares what the note names: the force, the moment, the warning and every field of every
  strip's record.
- **F4** compares every field of every strip's record and every solve's report: the residuals,
  iterations, factorizations, active count and status. Equal force and moment bits give equal
  coefficients. Each side has its own scratch, so they see the same sequence of inputs. Its
  inputs:
  - the diagnostic's slice, all 1,275 points including its free-air ones, with
    `diagnostic::input`, from the three starts, at (16, 8, 8);
  - slice gate 4's six ground cases, through `cases::input`, at its three counts;
  - item 6's ground inputs as `checks::ground` builds them, on the profile as prepared
    there: h 2, 2.5 and 4 b and 0.1 b, and ±10⁻⁹ b about 1.5 b and 2 b, all at bank 0; and
    ±10⁻⁹ b about the floor's start, at bank 60°;
  - the 2,000 landing draws, at (16, 8, 8). Each draw is θ, the bank and h/b, drawn again
    until clear, and then its flow.
  - Every input runs under `formulations()`: B with K_B 16, and D at ω 0.05, 0.1 and 0.2. Each
    is compared with itself under `leg_fade: None`.

**The run: passed.** It ran once on `6ec6c59` at 01:09 UTC, 14 December, in release, with the
ignored gates and their mutations. Its output is
`docs/design/m7-strip-runs/13-fade-gates-release.txt`, committed verbatim at `f9f797b` before
it was read. All 8 tests passed in 97 s.
- **F1:** v doesn't rise over the 10,001 angles, and its largest change between neighbors
  reaches the slope bound, within the 10⁻¹⁵ allowed, at smoothstep's steepest point. ψ is θ
  within 1.8 × 10⁻¹⁵ rad from −89° to 89°. Both mutations fail it:
  - with the sign flipped, ψ is off by up to 3.1 rad;
  - the step jumps once, by 5,882 times the bound.
- **F3(a):** all 14 cells are clear of the plane with ψ from 58.5° to 90°. Each has 300 flows
  under B and D at ω 0.1, 8,400 comparisons with free air in all, and none differ. With the
  fade off, all 600 differ in every cell.
- **F4:** 23,412 comparisons, none different:
  - the diagnostic's slice, 15,300;
  - slice gate 4's ground cases, 24 at each of its three counts;
  - item 6's ground inputs, 40;
  - the landing draws, 8,000. The largest ψ was 19.77°. To get 2,000 clear of the plane, 1,009
    draws were drawn again: at h/b 0.1, a 30° bank puts a wingtip through the plane.
- **F4's mutation,** ψ₀ at 10°, fails it on the inputs that reach past 10°: 4,320 of the
  slice's comparisons differ, and 1,952 of the landing draws'. Slice gate 4's cases (ψ up to
  4°) and item 6's (ψ 0) still match, as they should.
- **Next,** as the order has it: B's gates freeze, with F2 and F3(b) among them. Nothing lands
  before Antigravity approves.

## The exploration, disclosed

- **Where it ran:** the throwaway worktree of B's exploration, detached at `4a7e572`, with
  B's switches. Nothing from it is committed, and its outputs stay in scratch.
- **What was added there,** test-only:
  - in `evaluate.rs`, a thread-local switch that multiplies the images' weight by v(ψ) before
    the test for 0;
  - in `strips/explore.rs`, three runs, all under B as now proposed (K_B 24, the fallback at
    most 4 runs of 50 sweeps, the fin's own floor), with the fade over [25°, 40°]:
    - `explore_fade_scan` (seed 0x5EED_E0E3): the scan grid of F3(b), with and without the
      fade, and each evaluation past 40° against free air's;
    - `explore_fade_any_ground` (seed 0x5EED_E0E4): 40,000 draws with h/b uniform in
      [0.1, 2] and the plane's normal uniform, with and without the fade, by 10° of ψ;
    - `explore_fade_edges` (seed 0x5EED_E0E5): 400 flows at banks in [−30°, 30°] and h/b 0.5
      or 1, across ψ₀, ψ₁ and a step at 32.5°, with δ 10⁻³, 10⁻⁵, 10⁻⁷ and 10⁻⁹ rad.
- **Run** with `cargo test --release -p vfs-sim --lib -- --exact --ignored
  strips::explore::<name> --nocapture`.
- **The band was chosen** from the attitudes (25°, above the landing attitudes) and from B's
  scan (40°, below its failures) before these runs. The runs checked it, and it wasn't moved.
