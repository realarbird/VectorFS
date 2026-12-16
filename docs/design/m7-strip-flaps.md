# M7 slice 2: the flaps' data

**Status: the user chose Report 661, Table I (15 December). Passes A and B are recorded, and
D1 passed. The lead read the 5° row's two hard glyphs as a second reader and agrees, so D1
stands. D2 passed, and the profile commit is in: the flaps' tables are Report 661's, with gate
4's tests and the pins restated, and nothing has run on it yet.** The lead's review (14
December, 14:36 UTC) is folded in, marked "(the lead)", and listed at the end. Nothing here is
admitted.
- **Why it exists.** B's note, section 4, found that flaps 30 is a question of data, not of B.
  The lead's answer 4 put B's admission behind this note:
  - the flaps' data must be sourced, and must pass F1 to F3 (section 4 below);
  - it's a profile decision, so the lead takes it to the user;
  - the reading rule in section 3 is new, so it goes to Antigravity.
- **It doesn't touch B.** None of B's code or gates changes. F1 to F3 run under B as admitted,
  so they run after B lands.
- **What was seen before this note** is disclosed in section 6.

## 1. What's open

The frozen profile (`docs/design/m7-strip-profile.rs`) holds two things for the flaps that B's
section 4 called open:
- **The large-deflection factor table.** It's option (d)'s: 1 at every deflection, Estimated.
  Page 202's factors are unread, because ruling 2(c)'s α_L0(0) fit found no symbol in its
  window read in both passes (m7-strip-step1.md, "The held reads"). The profile's own
  provenance says (d) overstates 30° of flap by about a third.
- **The cl_max increment.** It's Figure 53's: Report 824's NACA 65₃-618, an 18% laminar
  section with a 0.20c plain flap at R = 6 × 10⁶, scaled by τ(0.26) / τ(0.20). The 2412 is
  12% thick and isn't a laminar section.

Under (d), B's exploration gave a CL_max with flaps 30 of 1.519, below flaps 0's 1.589, and
the warning at α 1.17°. No factor reached the legacy's 1.878, because the increment bounds it.

## 2. The proposed source: NACA Report 661

**The report.** Abbott, I. H., and Greenberg, H., "Tests in the Variable-Density Wind Tunnel of
the N.A.C.A. 23012 Airfoil with Plain and Split Flaps", NACA Report No. 661, 1939. It's public
domain, on the NASA Technical Reports Server as 19930091736.
- **The test:** the NACA 23012 with a 0.20c plain flap, in the variable-density tunnel, at an
  effective Reynolds number of about 8 × 10⁶ (turbulence factor 2.64).
  - The plain flap ran from 60° up to 75° down, with the model tested upright and inverted.
  - Maximum lift was also taken at about 3.8 × 10⁶.
- **What it prints:** Table I gives, for each deflection, the section's cl_max and its α_L0.
  - The α_L0 comes "from linear lift curve approximating experimental lift curve" (its
    footnote 8).
  - Figure 10 plots the cl_max increment against the deflection.

**Why it fits:**
- **α_L0(0) and every α_L0(δ) come from one test.** So the test's own offset cancels in
  s(δ) = α_L0(0) − α_L0(δ). Ruling 2 ruled out option (b), a reference from another test,
  because a second test's offset would sit in every shift.
- **Every α_L0 is a linear fit,** α_L0(0) included. That's what ruling 2(c) asked of page 202's
  α_L0(0).
- **The numbers are printed.** There are no symbols to identify, no faired lines crossing
  them, and no window to choose.
- **The same flap chord, 0.20c,** as page 202 and Figure 53. So the frozen method's
  τ(0.20) = 0.550 stands, and so does the profile's scaling by τ(0.26) / τ(0.20).
- **20° is printed.** Page 202's 20° node was unread in both passes and dropped.
- **It's 12% thick,** like the 2412, where the 65₃-618 is 18%.
- **Both signs are printed,** so it could also give N₋ and the negative entries. That would
  cover the ailerons', elevator's and rudder's tables, which are means of the two signs.
  - **They stay at option (d) (the lead).** The 23012 is cambered and the tails' sections
    aren't, so carrying its negative rows over is a further assumption nothing asks for now.
    If slice 4 wants them, that's its own note.

**Its limits:**
- **The 23012 isn't the 2412.** Its camber is further forward (the 230 mean line). The flap
  model is a shift and an increment applied to the 2412's own polar, so only s(δ) and
  Δcl_max(δ) carry over. That they carry over from the 23012 to the 2412 is an assumption, the
  same kind page 202's 65₃-618 needed.
- **Its increments may be low.** The report says its maximum-lift increments are "somewhat
  lower than those obtained in some other wind tunnels", and that its cl_max values "may be
  somewhat conservative" (p. 373). On p. 374 it finds them "appreciably lower" than the 7- by
  10-foot tunnel's (its reference 5, Report 554).
  - **Taken as printed (the lead).** The report's own words, "may be somewhat conservative"
    (p. 373), go into the provenance.
  - Report 554 isn't read as a cross-check. It's wing data at a lower Reynolds number, and
    correcting it would be a new method chosen after seeing.
- **The precision is the table's:** α_L0 to 0.1° and cl_max to 0.01.
  - At 5°, rounding of ±0.05° on each angle can put up to 0.1° on a shift of about 2.75°,
    about 4%. At 10° it's about 2%.
  - The frozen normalizer uses +5° and +10° together, by least squares, as it would for
    page 202.
- **The peak types** (Table I's A to D) differ between deflections. Table I's cl_max is the
  report's own reading of each peak, taken as printed.

## 3. Reading it: a rule for a printed table (for Antigravity)

The charts' rules (m7-strip-step1.md, "The rules") identify symbols and don't apply to printed
digits. The proposed rule:
- **Two transcriptions.** Pass A works from the page rendered at 300 dpi and pass B from it at
  400 dpi, as the charts' passes did. Each is typed from its own crops without the other in
  view, and each is committed before the other is made.
- **What's read:** the plain flap's rows, upright, at 0°, 5°, 10°, 15°, 20° and 30°, the
  flaps' range, in the cl_max and α_L0 columns. That's 12 values, and nothing below 0° (the
  lead).
- **A value counts only if both passes give the same digits** (fail closed). Any disagreement
  goes to the lead before anything is frozen. There's no third read.
- **Recorded:** `docs/design/m7-strip-flaps-reads.json`, with each value's row, column and
  both passes' digits.
- **The hand computation (the lead, for D2).** From pass A, before any code runs, the reads
  file also gets:
  - the six-entry table, (0, 1) and the entries at 5°, 10°, 15°, 20° and 30°;
  - the five increments, scaled.

  Each is worked by hand from the frozen method, with its steps shown, and committed with pass
  A.
- **Figure 10** plots the same increments. It isn't read, since that would need the chart
  rules for a second copy of the same numbers.

**From the reads, by the frozen method** (m7-strip-step1.md, "The large-deflection factor,
normalized"), with nothing new:
- s(δ) = α_L0(0) − α_L0(δ), and r(δ) = s(δ) / (0.550 δ);
- N₊, the least-squares slope through the origin over +5° and +10°;
- the table: (0, 1), then min(1, r(δ) / N₊) at 5°, 10°, 15°, 20° and 30°. Each capped entry
  is listed;
- the cl_max increment: cl_max(δ) − cl_max(0), scaled by τ(0.26) / τ(0.20), as now.

## 4. The gates, frozen before any code

**On the data** (before the profile changes):
- **D1.** Both passes agree on all 12 values (section 3).
- **D2 (the lead's change).** The code's table and increments, computed from the reads,
  match the hand computation in the reads file to 10⁻¹² in every entry.
  - As first drafted, D2 ran the same code on two transcriptions that D1 had already made
    identical, so it checked only determinism.
  - The hand computation, made from pass A before any code, checks the code against something
    independent.

**On the profile** (F1 to F3, from B's section 4):
- **F1.** CL_max(flaps 0) < CL_max(flaps 10) < CL_max(flaps 30).
- **F2.** The warning's 1 g speed with flaps 30 is below flaps 0's.
- **F3.** 0 < ΔCL at α 0 for flaps 10 < ΔCL at α 0 for flaps 30.

**How F1 to F3 are measured,** stated now:
- On the legacy comparison's harness (m7-strip-step2.md, "The legacy comparison"), under B as
  admitted, at the profile's counts (16, 8 and 8), at V 40 m/s, sea level, zero thrust and
  fuel 0.
- CL_max is the sweep's largest from −6° to 20° every 1°, refined every 0.1° within 1° of it.
- The warning's onset is the least α on a 0.01° grid where the warning is above 0. Its speed
  is 1 g's at that α with the dry mass.
- ΔCL at α 0 is CL(flaps δ) − CL(flaps 0) at α 0.
- The flaps' settings are the harness's: 0, 10 and 30.
- F1 to F3 are orderings any flap must show, not matches to the legacy, so no bound on the
  legacy's numbers is set.

**What else reruns** when the profile changes:
- the profile's pin, which moves with the file. The change is disclosed with the new pin.
- gate 4's tests on the control tables. Their committed expectation is that the factors are
  unread; they're restated for a table read from Report 661, before they run.
- the slice gates and gate E (B5's list), once, under B as admitted.

## 5. The order

1. **The lead and the user** decide the source. Antigravity reviews section 3's rule.
2. **Pass A, then pass B,** each committed before the other is made, pass A with the hand
   computation. Then D1 and D2.
   - Once the user has chosen the source, the passes may be done before Antigravity's review,
     under the rule as written (the lead).
   - If Antigravity then changes the rule, both passes are redone from scratch.
3. **The profile commit:** the flaps' factor table and cl_max increment from the reads, both
   Published, with Report 661 as their source, and the pin and gate 4's restated tests with
   them. Committed before anything runs on it.
   - The provenance carries section 6's disclosure, that the 30° row was glanced at before the
     source was proposed (the lead), and the report's "may be somewhat conservative".
4. **After B lands:** F1 to F3, and the reruns in section 4, once each, with each output
   committed before it's read.

## 6. Seen before this note, disclosed

- **The search.** Report 661 and Report 554 were found by a web search for NACA 23012 flap
  reports. Report 661 was downloaded, and its text layer read, to find what it tests and where
  Table I is. Report 554 wasn't downloaded.
- **Table I was seen.** Its page was rendered at 150 dpi to confirm it holds the cl_max and
  α_L0 columns, and the image was looked at whole. So the values weren't read blind.
  - A glance, not a read under any rule: at 30°, α_L0 is printed about 11° below 0°'s,
    against Glauert's 0.550 × 30° = 16.5°, so a raw factor near 2/3. cl_max is printed about
    0.45 above 0°'s.
  - Under B's section 4 table, a factor of 2/3 at 30° gave a CL_max with flaps 30 of 1.636,
    and a warning speed below flaps 0's. So the glance suggests F1 and F2 could pass. It's
    disclosed because the source was proposed after it.
  - Nothing was computed from the page beyond that.
- **Nothing in the profile or the code changed,** and no gate ran.

## Alternatives

- **Keep option (d).** It's Estimated, and under B it fails F1: CL_max with flaps 30 is below
  flaps 0's (B's section 4).
- **Page 202 with another window or rule.** It would be chosen after the held reads, and
  would have to be disclosed as such (m7-strip-step1.md, "The held reads").
- **Report 554** (Wenzinger, 1936): ordinary and split flaps on the Clark Y, the 23012 and the
  23021, in the 7- by 10-foot tunnel. It gives wing data at lower Reynolds numbers, which
  would need corrections, rather than section data. It could be a cross-check on the
  increment.
- **DATCOM's plain-flap method:** its text isn't available here (m7-strip-step1.md), as
  before.

## Questions for the lead, answered (14 December, 14:36 UTC)

1. **The source:** the lead recommends Report 661's Table I, for section 2's reasons. The
   choice is the user's, and the lead is taking it to them. Nothing is read until they answer.
   The glance at 30° stays disclosed, here and in the profile's provenance.
2. **The other controls** stay at option (d). Only the 12 values are read, and nothing below
   0°.
3. **The increment** is taken as printed, with "may be somewhat conservative" in the
   provenance. There's no cross-check from Report 554.
4. **D2** checks the code against a hand computation from pass A, made before any code, to
   10⁻¹² (section 4).
5. **The order** is section 5's. The rule goes to Antigravity when it returns, and the passes
   may come first, under the rule as written, once the user has chosen.

## The user's answer and pass A (15 December)

- **The source.** The user chose Report 661, Table I ("Use NACA 661", 00:01 UTC, relayed by
  another session). Under answer 5, the passes run before Antigravity reviews section 3's rule,
  under the rule as written.
- **Pass A** is in `docs/design/m7-strip-flaps-reads.json`. It holds the 12 reads, how the rows
  were identified, the crops, the hand computation for D2, and what was seen first.
  - **The scan is 1-bit at 300 ppi.** So pass B's 400 dpi render is a resampling of the same
    pixels. The two passes are independent in their renders, crops and reading, but not in
    their data.
  - **Two glyphs were hard,** both in the 5° row. For each, the read rests on a comparison
    with the page's own digits, and both rivals are recorded.
    - c_l_max's last digit, read 3 over 8, by a margin of 0.05 in an overlap score: a close
      call.
    - α_l0's digit before the point, read 3 over 2, by a margin of 0.17. Before that score was
      computed, the reader had noticed that −3.6 makes the 5° shift half the 10° one. That's
      disclosed in the file.
  - **The hand computation** gives the factor table (0, 1), (5°, 1), (10°, 1), (15°, 1, capped
    from 79/72), (20°, 31/32) and (30°, 37/48). It also gives the five increments, 0.09 to 0.45,
    each scaled by τ(0.26) / τ(0.20) = 1.1274332737525952.
- **Pass B's method,** written down before it's made, is in the file. It uses the 12 cells
  alone, without their labels, in a shuffled order. Both passes are by the same reader, so pass
  A is in the reader's memory during pass B. That limit is disclosed for the lead.

## Pass B and D1 (15 December)

- **Pass B** was made after pass A was pushed (1740f2d), by the written method. The 12 cells
  were cropped alone from the 400 dpi render and shown in a seeded shuffle. All 12 were typed
  and saved before they were mapped back.
- **D1 passed.** Both passes give the same digits for all 12 values.
- **Its limits,** recorded in the reads file:
  - both passes read the same 1-bit pixels;
  - both are by the same reader;
  - for the 5° row's two hard glyphs, both used the same overlap aid. Pass B's margins there
    were 0.09 (3 over 8) and 0.125 (3 over 2).

  So agreement on those two glyphs is weaker evidence than elsewhere. The lead may want a
  second reader to look at them before the profile changes.
- **Next, after the lead's review:** D2, then the profile commit (section 5).

## The second reader (15 December)

The lead read the 5° row's two hard glyphs from their own copy of the report (the same
SHA-256), by eye at the scan's pixels against same-column references: c_l_max 1.83 (the 3's
open left side, against the row's own 8) and α_l0 −3.6 (a closed lower counter, as the
inverted row's 3 below it has). The inverted rows' α_l0 mirror the upright ones, and the 5°
inverted row reads 3.6 cleanly, as corroboration.

Its limits, as the lead states them: the rival pairs were known from the reads file before
looking, the reader is of the same model family as passes A and B's, and nothing was scored. So
it's two readers agreeing, not two independent instruments. It's the reads file's third entry,
`second_reader`, beside A and B.

The lead: D1 stands, and the profile change can go ahead on 1.83 and −3.6.

## D2, as committed (15 December)

- **The code** is `report_661_flaps()` in `docs/design/m7-strip-profile.rs`, with the 12 reads
  as `REPORT_661_PLAIN_FLAP`. It's the frozen method of section 3, and the profile commit's
  tables will be its output, so D2 checks the code the profile uses.
- **Nothing calls it yet but D2**, so the profile's definition, and its pin, are unchanged by
  this commit.
- **The test** is `strips/gate_d2.rs`. It checks that:
  - each of the 12 values in the reads file has both passes' digits, equal to the code's
    constant;
  - the code's six-entry table and six increments match the hand computation's to 1e-12 in
    every entry, deflection and value alike.
- It runs once, on this commit.

**As run** on `2132610` (`cargo test -p vfs-sim --lib -- strips::gate_d2 --nocapture`): passed.
The 12 constants equal both passes' digits. The largest difference from the hand computation is
2.2 × 10⁻¹⁶, in the 20° factor (0.96875000000000022 against 31/32). Every deflection is equal
to the printed digits. The output, verbatim:

```
factor table: code (0.00000000000000000, 1.00000000000000000), hand (0.00000000000000000, 1.00000000000000000)
factor table: code (0.08726646259971647, 1.00000000000000000), hand (0.08726646259971647, 1.00000000000000000)
factor table: code (0.17453292519943295, 1.00000000000000000), hand (0.17453292519943295, 1.00000000000000000)
factor table: code (0.26179938779914941, 1.00000000000000000), hand (0.26179938779914941, 1.00000000000000000)
factor table: code (0.34906585039886590, 0.96875000000000022), hand (0.34906585039886590, 0.96875000000000000)
factor table: code (0.52359877559829882, 0.77083333333333348), hand (0.52359877559829882, 0.77083333333333337)
cl_max increment: code (0.00000000000000000, 0.00000000000000000), hand (0.00000000000000000, 0.00000000000000000)
cl_max increment: code (0.08726646259971647, 0.10146899463773365), hand (0.08726646259971647, 0.10146899463773357)
cl_max increment: code (0.17453292519943295, 0.20293798927546705), hand (0.17453292519943295, 0.20293798927546713)
cl_max increment: code (0.26179938779914941, 0.31568131665072668), hand (0.26179938779914941, 0.31568131665072668)
cl_max increment: code (0.34906585039886590, 0.41715031128846009), hand (0.34906585039886590, 0.41715031128846020)
cl_max increment: code (0.52359877559829882, 0.50734497318866778), hand (0.52359877559829882, 0.50734497318866789)
test strips::gate_d2::d2_the_codes_table_and_increments_match_the_hand_computation ... ok
```

- **Next: the profile commit** (section 5), committed before anything runs on it.

## The profile commit, as committed (15 December)

This commit changes the profile and restates what checks it, before any of it runs.

- **The profile** (`docs/design/m7-strip-profile.rs`):
  - The flaps' large-deflection factor table and cl_max increment are now `report_661_flaps()`'s,
    the function D2 checked. Figure 53's constants and the function that scaled them are gone.
  - The ailerons', elevator's and rudder's tables stay option (d)'s, 1 at every deflection.
    Report 661's negative rows aren't carried over (section 2, the lead).
  - The flaps' provenance is Published. Its source is Report 661's Table I. Its method gives the
    frozen method, the factor table's values, D1, the second reader and D2. It also says that the
    carry-over from the 23012 to the 2412 is an assumption, and quotes the report's "may be
    somewhat conservative" (p. 373). It discloses section 6's look at the page and glance at the
    30° row. The other controls' provenance stays Estimated. Their method no longer says option
    (d) overstates 30° of flap, since the flaps no longer use it.
- **Gate 4's restated tests** (`strips/gate4.rs`):
  - `gate_4_the_control_tables_are_report_661_s_and_option_d_s` replaces
    `gate_4_the_control_tables_are_option_d_s`. The flaps' two tables must equal
    `report_661_flaps()`'s to the bit. The factor table must start at (0, 1), end at the flaps'
    range, have a node at each of Table I's six deflections and no other, and every factor must
    be in (0, 1]. The increment must start at (0, 0), at the same nodes. Each entry is Table I's
    c_l_max(δ) − c_l_max(0) times τ(the surface's chord fraction) / 0.550, to 10⁻¹². That
    checks the profile's flap chord fraction against the surface's. Both wings must carry the
    flaps. The other controls' checks are unchanged.
  - `gate_4_provenance_covers_every_value`: the flaps' entries must be Published and the other
    controls' Estimated.
  - Figure 53's checks in the pairing still gate both passes' reads, which the profile no longer
    uses. The unused `node` helper is removed.
- **The profile's pin** moves, from `e5f4b2eb…` to `5e3769ac…`. The new digest came from a test
  that computes it and isn't committed.
- **Gate W item 1's step-2 digest** moves too. Its 87 cases include flaps 30°.
  - From `ae20f2bc…` to `0e62fcb6…`.
  - Computed in a scratch worktree at `07d11e08`, the commit that added gate W, whose `Instant`
    mode is step 2's code. The new profile file was copied in and item 1 run there. It printed
    `0e62fcb6…` at both thrusts, and failed only on the old pin.
  - As a check, the same worktree with its own profile file still printed `ae20f2bc…` at both
    thrusts.
- **Checked before the commit:** cargo fmt, and cargo clippy -D warnings on vfs-sim's targets.
  No test of the profile ran.

**What runs next** (section 5, item 4): gate 4's restated tests, the pin, gate W item 1, F1 to
F3, the slice gates and gate E, once each, each output committed before it's read. The plan put
them after B lands. Gate 4, the pin and gate W item 1 don't depend on B's code. So whether they
run now or with the rest is for the lead. Other tests that evaluate the profile with the flaps
down may move: `comparison.rs`, `checks.rs`, `gate_b.rs`, `gate3.rs` and `gate_w.rs` name the
flaps. So the full verify on this commit reruns them, and waits with the rest.

## F1 to F3's test, as committed (15 December)

`strips::profile_runs::flaps_f1_to_f3_the_profile_s_flaps_order_as_flaps_must`, committed before
it runs. It runs the legacy comparison's harness (`comparison::compare`) on the profile at 16, 8
and 8, and reads B's column only, by the names that harness already reports:
- **F1:** "CL_max, flaps 0", "… 10" and "… 30" must strictly increase.
- **F2:** "warning onset 1 g speed, flaps 30, m/s" must be below "… flaps 0, m/s".
- **F3:** "ΔCL at α 0 for flaps 10" must be above 0 and below "… flaps 30".

Each value must be finite. It prints the seven values before it judges them. It isn't ignored:
the harness took 8 s in debug on the profile (run 09), so after its one run it stays in the
suite. Checked before the commit: cargo fmt, and cargo clippy -D warnings on vfs-sim's targets.
It hasn't run.

**The reruns' order,** each once, on this commit, each output committed before it's read, in
`m7-strip-runs/` from 28: gate 4 (all of `strips::gate4::`, the pin among them), gate W item 1,
F1 to F3, then the slice gates and gate E (B5's list, in release). Then a full verify.

## The reruns, as run (15 December)

Each ran once on `84f4a47`, each output committed in `746dc90` before any was read.

| Run | What | Result |
| --- | --- | --- |
| 28 | gate 4, all 13 of `strips::gate4::`, the pin among them (debug) | 13 passed, 23 s |
| 29 | gate W item 1 | passed: `0e62fcb6…` at thrust 0, the digest the profile commit restated, 1 s |
| 30 | F1 to F3 (debug) | passed, 9 s |
| 31 | slice gates 3 and 4, and gate E's four profile tests (B5's list, release) | 6 passed, 799 s |

**F1 to F3's values,** under B at 16, 8 and 8:

| | flaps 0 | flaps 10 | flaps 30 |
| --- | --- | --- | --- |
| CL_max | 1.588811 | 1.601140 | 1.637257 |
| ΔCL at α 0 | | 0.180661 | 0.429085 |
| the warning's 1 g speed, m/s | 29.135382 | | 28.657083 |

- **F1** holds: CL_max rises by 0.012 at flaps 10 and by 0.048 at flaps 30. That is far less
  than Report 661's section increments, 0.20 and 0.51 after the chord-fraction scaling. Why
  isn't analyzed here. Reported only: section 4 sets no bound on the size.
- **F2** holds: 28.66 m/s at flaps 30 against 29.14 at flaps 0, 0.48 m/s lower.
- **F3** holds: 0 < 0.181 < 0.429.

**What moved against the last run** (run 17, on option (d)'s tables), reported, not gated:
- Gate E's flaps sign, B: ΔCZ −3.036 × 10⁻² (was −3.065 × 10⁻²). D at ω 0.2: −2.962 × 10⁻²
  (was −2.984 × 10⁻²). Same sign as the legacy's −3.469 × 10⁻² in both.
- Slice gate 3's residuals moved at rounding level in three of its six lines. Its cases include
  flaps 0.5 of their range.
  - B at 12, 6 and 6: CZ 4.44 × 10⁻¹⁶ (was 3.33 × 10⁻¹⁶), Cm 6.94 × 10⁻¹⁷ (was 1.94 × 10⁻¹⁶).
  - D at 12, 6 and 6: CY 2.08 × 10⁻¹⁷ (was 3.42 × 10⁻¹⁷), Cl 4.81 × 10⁻¹⁷ (was 7.10 × 10⁻¹⁷).
  - B at 16, 8 and 8: CY 1.39 × 10⁻¹⁷ (was 2.00 × 10⁻¹⁷).
- Slice gate 4's lines are run 17's. Its cases include the α sweeps at flaps 10 and 30, which
  passed. Its printed lines are only the counts and the past-stall worst cases, which are at
  flaps 0.
- Every other line of the two runs is the same, apart from the times. That was checked by a
  line-by-line comparison of runs 17 and 31.

**The full verify:** `cargo xtask verify` (the fmt check, clippy `-D warnings` on the
workspace's targets, and the workspace's tests) ran once on `6b5baec`, the commit that records
the runs above. It exited 0: 1160 passed, 0 failed and 51 ignored, in 12 minutes.

**Next:** once step 3 has landed, the flaps profile and step 3a go to the lead as their own
landing.

## Finding: why the flaps raise CL_max so little (15 December)

The lead asked (14:30 UTC). Under B, CL_max goes from 1.589 at flaps 0 to 1.637 at flaps 30,
+0.048. Report 661's section data, scaled, suggest +0.51 on a flapped section. The handbook's
stall speeds differ by far more than the warning speeds' 1.017. This is exploration: no gate
changes and no fix. It ends with a proposal for the lead to rule on.

**How it was measured.** A scratch harness, not committed, in a scratch worktree at `86d8946`.
- The legacy comparison's setup: B at 16, 8 and 8, V 40 m/s, sea level, zero thrust, fuel 0,
  the legacy's CG, elevator 0.
- α from −6° to 20° every 0.1°, at flaps 0, 10 and 30.
- Each wing strip's α_e, its stall angle, its cl and its limit, read from the evaluator's own
  records.
- "Trimmed" means the elevator command that zeroes Cm about the same CG, found by bisection in
  [−1, 1] at each α. Its CL_max is the largest CL over the trimmed sweep.

### How CL_max is defined in the code

- **The comparison's CL_max** (`comparison.rs`, F1's measure) is the aircraft's CL curve's
  peak. It isn't the first strip's stall. The curve's sweep runs every 1°, refined every 0.1°
  within 1° of the best.
  - That CL is every surface's, the tail's included, at elevator 0 and untrimmed.
- **A strip's limit** (`section.rs`, `section` and `attached`): the 2412's table peaks at cl
  1.556 at 15.82°. With flaps, the limit is cl_max + Δ at α_max + Δ/a0.
  - Δ is the flaps' increment times the strip's share.
  - a0 is the table's lift slope, 5.253 per radian.
  - The flap's own angle, τ(0.26) × factor × δ, adds to the strip's α_e.

| | flaps 10 | flaps 30 |
| --- | --- | --- |
| the flap's angle in α_e | 6.20° | 14.33° |
| Δ, a fully flapped strip | 0.203 | 0.507 |
| its stall angle's rise, Δ/a0 | 2.21° | 5.53° |
| so it stalls before an unflapped strip, in the angle it sees from geometry and wash, by | 3.99° | 8.80° |

### Strip by strip

| at the aircraft's CL peak | flaps 0 | flaps 10 | flaps 30 |
| --- | --- | --- | --- |
| CL_max and its α | 1.5888 at 16.6° | 1.6011 at 14.3° | 1.6373 at 12.3° |
| the wing's share of it | 1.4570 | 1.5103 | 1.5852 |
| the tail's share | 0.1321 | 0.0911 | 0.0524 |
| the first strip past its stall angle | strip 1, α 16.3° | strip 1, α 13.5° | strip 1, α 10.5° |

The strips' regions are numbered from the root on each side, 0.344 m each.
- Strip 0 runs from y 0 to 0.34. It's unflapped and inside the fuselage's half width, 0.5 m.
- Strip 1 runs from 0.34 to 0.69. It's 20% flapped, since the flaps start at 0.62.
- Strips 2 to 7 run from 0.69 to 2.75 and are flapped.
- Strips 8 to 15 run from 2.75 to 5.5. They're outboard and unflapped, the ailerons' side.

Σ cl c len / S, both wings, at each CL peak:

| region | flaps 0, α 16.6° | flaps 30, α 12.3° | change |
| --- | --- | --- | --- |
| root, strip 0 | 0.1041 | 0.0942 | −0.0099 |
| flap's inboard edge, strip 1 | 0.1033 | 0.0873 | −0.0160 |
| flapped, strips 2 to 7 | 0.6247 | 0.8137 | +0.1890 |
| outboard, strips 8 to 15 | 0.6725 | 0.6288 | −0.0437 |

The sums leave out each strip's drag and the tilt of its lift into the wind axes. So they add
to +0.119 where the wing's share of CL moved by +0.128.

1. **The flapped strips deliver.** At flaps 30's peak, strips 2 to 7 are at 94.1% to 99.8% of
   their raised limit, 2.063. Strip 4 is the warning's strip and is just past its stall angle,
   at 95.9%. Their gain, +0.189, is 92% of the most they could add: Δ times their area over S,
   0.507 × 0.406 = 0.206.
2. **The flap's edges stall the unflapped strips beside them first.** Strip 1, the flap's
   inboard edge, is the first past its stall angle at every setting. At flaps 30 that happens
   at α 10.5°, 1.8° before the peak, and strip 0 is past its stall by the peak.
   - At flaps 30's peak, strip 0's α_e is 17.16°. The angle it sees from geometry (α +
     incidence) is 14.3°. Strip 9, outboard and unflapped, sits at 13.69°.
   - Strip 8 is just outboard of the flap's outer edge at 2.75 m. It's at 15.95°, past its
     15.82°.
   - These look like the trailing vortices the flap's two edges shed, raising the angle on
     their unflapped sides.
3. **The outboard wing never reaches its limit.** The peak comes at α 12.3°, where strips 9 to
   15 are at 62% to 95% of their limit. At flaps 0's peak, at 16.6°, they're at 74% to 98%.
   Outboard, the wing loses 0.044.
4. **The tail, at elevator 0, gives back 0.080.** At high α the untrimmed tail lifts upward. At
   flaps 0 it gives 0.1321 at 16.6° and 0.0827 at 12.3°.
   - So 0.049 of the loss is the peak's lower α.
   - The other 0.030 is the flapped wing's stronger downwash at the same α: the tail gives
     0.0524 at 12.3° with flaps 30.

Together, the wing gains +0.128 and the tail gives back −0.080, so the aircraft's untrimmed
CL_max rises +0.048. The flapped strips do what Report 661's numbers let them do. The untrimmed
CL_max hides most of their gain, in the tail at elevator 0 and in the unloaded outboard wing.

### Trimmed, and the handbook

**The handbook's stall speeds:** 53, 50 and 48 KCAS at flaps up, 10 and 30, bank 0. They're
Figure 5-3, page 5-12: power off, most rearward CG.
- I read them from the repo's port, `crates/vfs-sim/tests/acceptance.rs`, module `poh`. That
  port is itself ported from `tests/acceptance/support/reference-c172s.ts`. I didn't read the
  handbook itself.
- At one weight CL goes as 1/V². So the CL ratios are (53/50)² = 1.124 and (53/48)² = 1.219.

**Like for like needs a trimmed CL_max.** The handbook's speeds are flown, with the elevator
holding the attitude. The comparison's number is untrimmed.
- These are at the comparison's CG, the legacy's at fuel 0, 1013 kg.
- The handbook's are at the most rearward CG and 2550 lb. The ratios aren't corrected for that.

| CL_max | flaps 0 | flaps 10 | flaps 30 | 10 over 0 | 30 over 0 |
| --- | --- | --- | --- | --- | --- |
| the strips, untrimmed (the comparison's) | 1.5888 | 1.6011 | 1.6373 | 1.008 | 1.030 |
| the strips, trimmed | 1.4405 | 1.4854 | 1.5540 | 1.031 | 1.079 |
| the legacy, untrimmed | 1.6065 | 1.7046 | 1.8778 | 1.061 | 1.169 |
| the legacy, trimmed | 1.4594 | 1.5790 | 1.8019 | 1.082 | 1.235 |
| the handbook, from its stall speeds | | | | 1.124 | 1.219 |

- **In stall speeds,** start from the handbook's 53 KCAS flaps up. The strips, trimmed, give
  52.2 KCAS at flaps 10 and 51.0 at flaps 30, where the handbook has 50 and 48. The legacy,
  trimmed, gives 51.0 and 47.7.
- **Trimming more than doubles the strips' gain** at flaps 30, from 3.0% to 7.9%. The
  difference is the tail: untrimmed, it sits at elevator 0 (item 4); trimmed, the elevator sets
  its load. Even so, the ratio is well short of 1.219.
- **The warning isn't the problem.** Its onset's 1 g speed over the CL peak's is 1.157, 1.167
  and 1.155 at flaps 0, 10 and 30, on the 0.1° grid, so it tracks the peak.
  - The handbook's horn sounds 5 to 10 kt above the stall (page 4-30, as ported). At 53 KCAS
    that's 1.09 to 1.19.
  - The warning speeds hardly move because the peak hardly moves.

### Two sensitivities (exploration, measured once each, not proposals)

- **A: the flap's angle times N₊ = 48/55, the data's own small-deflection effectiveness.**
  - The frozen method applies Glauert's τ(0.26) at small deflections and takes the factor
    relative to N₊.
  - So at 30° the strips' α_L0 shift is 14.33°. Report 661's 11.1°, scaled by τ(0.26)/τ(0.20)
    alone, is 12.51°.
  - A larger angle stalls the flapped strips at a lower α.
- **B: the flaps from the root,** span start 0. This takes the inboard edge out of the wing but
  also adds flapped area, 0.541 of S where the profile has 0.419. Through the fuselage it isn't
  physical; it's only a bound on the edge's effect.

| trimmed, 30 over 0 | ratio |
| --- | --- |
| the profile | 1.079 |
| A | 1.077 |
| B | 1.107 |
| A and B | 1.123 |

The untrimmed ratios are 1.034 for A, 1.024 for B and 1.054 for both. Neither the frozen
normalizer nor the inboard edge explains the gap to 1.219.

### What's left: the section's increment and the flapped area

- **The ceiling.** Report 661's plain flap gives Δcl_max 0.45 at 30°, scaled to 0.507 for the
  0.26 chord. The flapped area is 0.419 of S. Even delivered whole, Δ × S_wf / S is 0.212,
  about 15% of the trimmed flaps-up CL_max, 1.44. The handbook's ratio needs 22%.
- **The report's own caveat.** It says its increments "may be somewhat conservative" (p. 373),
  as the provenance records.
- **The flap type is an assumption.** The profile models a plain flap. The handbook's aircraft
  is commonly described as having single-slotted flaps, which gain more than a plain flap. I
  haven't found its flap type in a source in the repo, so this needs a source before anything
  relies on it.

### Proposal, for the lead to rule on

1. **No change now** to the profile or the gates. F1 to F3 hold. The gap is to the handbook,
   not to a gate.
2. **Wherever the handbook's stall speeds become a target,** for example slice 4's handling
   checks, measure a trimmed CL_max, not the comparison's untrimmed peak. At elevator 0 the
   tail hides about half of the flaps' gain in the untrimmed number.
3. **If the handbook's flaps-30 stall speed is wanted, the lever is the section data.**
   - That would take a data note, as this note was:
     - first a source for the trainer's flap type;
     - then a sourced Δcl_max for that type, a slotted-flap test if that's what it is;
     - read under the same rules (two passes, D1, D2), with its gates frozen first.
   - Not tuning the increment to the handbook's ratio, which would be a fit chosen after seeing.
   - The other choice is to accept the gap: Report 661 was the user's choice, and its "may be
     somewhat conservative" is disclosed.
   - I'd write the note. As it stands, the strips' flaps-30 stall is about 3 KCAS faster than
     the handbook's, where the legacy is within 0.3 KCAS.
   - Since Report 661 was their choice, this goes to the user too.
4. **The flap's inboard edge** at 0.62 m, with an unflapped strip over the fuselage, makes the
   root strips stall first. B bounds its effect as small, and B adds area too. No change is
   proposed.

The scratch harness can be committed as an ignored, reported test if the lead wants this
reproducible. It isn't committed now.

### The lead's ruling (15 December, 17:40 UTC)

1. No change now. F1 to F3 hold.
2. A trimmed CL_max goes on slice 4's calibration list when that note is written.
3. No flap-type data note unless the user asks for one. The lead puts the 3 KCAS gap to the
   user.
4. The flap's inboard edge stays where it is.
5. The scratch harness is committed as an ignored, reported test, with this note's landing.

### The user's answer (16 December)

Leave the flaps-30 stall as it is, about 3 KCAS faster than the handbook's: no flap-type data
note. The gap stays disclosed here, and slice 4's trimmed CL_max (ruling 2) still goes on its
calibration list.

### The harness, as committed

`crates/vfs-sim/src/strips/flaps_finding.rs` holds two ignored tests, run by hand in release:
- `flaps_finding_strip_by_strip`: the legacy's and the strips' CL_max, untrimmed and trimmed;
  the shares at each setting's peak α; and, at each setting, the regions and the strips at the
  CL peak and at the first strip past its stall angle.
- `flaps_finding_sensitivities`: the profile, A, B, and A and B, untrimmed and trimmed.

It's the scratch harness tidied: the same sweep, the same bisection and the same reads. Flaps
0's peak α is taken from its sweep, not written in as 16.6°. Before committing, I ran it once
at `86d8946`, the scratch's tree, beside the scratch. Every number printed matched the
scratch's, line for line; only labels and the order of lines differ.
