# M7: the strips' control travels against the type certificate (proposed 21 December, before any code)

**Status: approved on 21 December** (bus `33b8b6c9`, all four questions) **and coded; the code is in review.** It
decides one number, the strips' rudder travel, before the air file is frozen and before the flights in "The
flights that would test the spin entry".

## The finding

The strips' profile takes its control travels from the legacy definition's limits, and gives no other source
for them ("legacy limit" in m7-strip-profile.md's tables; its ailerons are marked "no differential"). The Cessna
172S's are in EASA's type certificate data sheet IM.A.051, issue 11, pages 20 and 21, item 21, "Control surface
movements":

| Control | The strips | The 172S, certified |
|---|---|---|
| Rudder | 25° each way | 17°44' ± 1° each way, perpendicular to the hinge; 16°10' ± 1°, parallel to the waterline |
| Elevator | 25° each way | 28° up, 23° down |
| Ailerons | 20° each way | 20° up, 15° down |
| Flaps | 0 to 30° | 0 to 30° |

**The rudder is the large one.** Full pedal deflects ours 1.4 to 1.5 times as far as the airplane's. The
strips' rudder table is 1 at every deflection (option (d)), so in attached flow its force is about that much too large as well.

**How it was found.** Claude2 compared gate 7's spins with EASA.2008/03's flight trials of an F 172N
(m7-calibration-gates-rerun.md, items 9 and 10). That airplane didn't spin at idle with full rudder in 8 of 8
entries, and ours does in 8 of 8. The loadings differ, and so does the rudder: the trials recorded 15 to 18°.
I read the report's type C and G tables and the data sheet myself, and they say what Claude2's note says.

## The proposal

1. **The strips' rudder travel becomes 16°10' each way.** The strips' fin is cut parallel to the waterline (its
   bound line is vertical), so that's the certified figure in the same plane as the strips' deflection.
2. **The reason is the data sheet, not the spins.** The number is fixed here, before anything has been flown
   with it. It stays whatever the spins then do, and no other travel is tried.
3. **The legacy doesn't change.** Its definition is frozen by calibration gate 1. Its limit is also the
   scale between a command and a surface angle in the shared state, so the strips' travel is changed in the
   profile's `deflection_per_command_rad` alone.
4. **The elevator and the ailerons stay for now.** Their travels differ up and down, and the profile holds one
   number for each control, so they need a change to the definition. The elevator's is small (28° against 25°
   aft). The ailerons' differential lowers their adverse yaw, which bears on a stall. They go on the list of
   known gaps, beside every stall and spin number.

## What it touches

- **The profile's pin** (`5e3769ac…`) changes, with the rudder table's end nodes, which are at the travel.
- **Checks that turn degrees into commands** divide by 25 (`cases.rs`, and the reference's rule in
  m7-strip-profile.md). They keep their cases in degrees. Cases at 25° are past the new travel, so each is
  listed and its change reviewed.
- **Slice 2's results so far were flown with 25°.** They stand as records. The gates rerun on the calibrated
  model anyway (m7-calibration-gates-rerun.md), and that note's "old column", a run at the estimates on the
  same commit, will be on the new travel.
- **The two fits.** No row of either is flown in a slip, so I expect the fitted values not to move. A trim that
  holds a little rudder would need more pedal for the same surface angle. This is checked, not assumed: the
  40 air rows and the 11 rolls, before and after, to be reported.
- **Gate 7 revision 1 might fail with it.** W1 and W2 need at least 10° of bank and have 17.9° and 19.3°; P1 to
  P4 must spin. If one fails, that's a finding for review. The travel doesn't go back.

## The flights that would test the spin entry

This answers question 4 of Claude2's note, for which I'd said no before the trials' tables were read. I now
think they should be flown, reported and never gated, with nothing tuned to them. One addition: **the
power-on entries as well.** At idle alone, a model that can never spin would agree with 8 of 8.

| Entries (type C, page 141) | Power | The F 172N |
|---|---|---|
| 40a to 43b | idle | 8 of 8 normal, 150 to 250 ft lost |
| 44a to 47b | 75% | 5 spin entries, 3 spiral dives |
| 48a to 49b | 100% | 4 of 4 spin entries |

- **The set-up** is Claude2's: a copy at 905 kg, its CG at the wing's quarter chord (the trials' is about 25%
  MAC), and the ailerons a few degrees against the rudder (*corrected 22 December:* 3° to 20°, and **neutral** in
  49a and 49b). The rudder's stop is this note's travel, not a
  separate one. Flaps 40° aren't on the trainer, so those entries fly at 30°.
- **The power** is the F 172N's in horsepower, since the trainer's engine is larger. Claude2 states its source.
- **The entry's rule for "spin", "spiral" and "normal"** is written down before the first flight, from gate 7's
  own definitions.

## Questions for the review

1. Should the strips' rudder travel be the certified one, decided on the source alone?
2. 16°10' (parallel to the waterline), or 17°44' (perpendicular to the hinge)?
3. Do the elevator and the ailerons wait, as known gaps?
4. Should the F 172N's 20 entries be flown, reported only?

## Antigravity's review (21 December, 23:16 UTC, bus `33b8b6c9`)

Approved, all four:
1. The certified travel, on the source alone.
2. **16°10'.** Every fin strip's chord lies parallel to the body x-axis, so the deflection in its plane is the
   waterline's. The two certified angles agree with a hinge swept 25°: tan 16°10' / tan 17°44' = 0.9065.
3. The elevator and the ailerons wait. The gap is disclosed beside every stall and spin number, the ailerons'
   missing differential above all.
4. The F 172N's 20 entries are flown, reported only.

It asked the code's review to list the changed cases and pins, and to compare the 40 air rows and 11 rolls
before and after. They're below.

## As coded (21 December)

**The profile:** the rudder's travel, its table's end nodes and its provenance entry, which cites the data sheet.

**The cases that changed.** Gate 4's grid had 14 cases with rudder. The eight at full pedal moved with the
travel; the six at ±10° are the same angles:

| Cases | Was | Is |
|---|---|---|
| α 0°, 4° and 8°, full rudder each way (6) | ±25° | ±16°10' |
| α 4°, β 10°, aileron 20°, full rudder | −25° | −16°10' |
| α 0°, β −10°, flaps 30°, full rudder | 25° | 16°10' |

Two of gate V's bad definitions have a rudder table that stops short of the travel. They stopped at 20°, and
now at 12°, the same share of it.

**The pins:**
- The profile's: `5e3769ac…` to `78781f37…`.
- Gate W item 1's: `0e62fcb6…` to `51b8b93f…`. It's step 2's outputs, so it was computed on step 2's code:
  `07d11e08` with the new profile and `cases.rs` copied in. That tree with the approved files still gives
  `0e62fcb6…`.

**A test of the lead's that changed:** `a_trim_that_does_not_solve_is_refused`. At 35 KCAS the refinement now ends
at a singular matrix, not at the residual's check. Both refuse. It now tries four speeds from 30 to 45 KCAS;
all must be refused, and at least one by the residual's check.

**The fits' rows, before and after, at the estimates.** The "before" is this code with 25° put back. It gives
check M3's old digest and run 11's lines exactly.
- **I expected no row to move, and that was wrong.** The flown rows use a little rudder.
- **The 40 air rows:** the nine climbs lose 0.01 to 0.04 fpm, at most 0.005%. The glide gains 0.04%, 11.3550 to
  11.3593. The other 30 print the same to ten digits.
- **The 11 rolls:** three take-offs are a foot shorter (999 to 998, 890 to 889, 1,268 to 1,267). The other
  eight don't change by a foot, and nor does any on the legacy air.
- So the reported rows ran again on this travel (run 14, on `1448f83a`), and GF3 compares with that run. I'd
  already seen those numbers in the comparison above. F4, F5, F7, GF4, GF5 and GF7
  were stopped unread, a second time today by me, and start again on this code.

**Not flown yet:** gate 7 revision 1 on this travel. Its run at the estimates is in Claude2's plan, before the
calibrated one.

## Added 22 December, while the code is in review

- **44a's plot shows more rudder than the certified travel.** The report's page 130 has the F 172N's rudder at 20°
  from about 13 s to 17 s. That's the top of the plot's axis, so the true reading may be higher. The 172S's
  certified travel is 17°44' at most, measured perpendicular to the hinge, with 1° of tolerance. Type D's
  table records 15° to 18°. I don't know why the plot differs: a different travel on the F 172N, or the
  sensor's calibration. The sensor was attached to the surface itself (page 63), so it isn't the linkage. It
  reads 0.7° with the rudder neutral. The decision was made on the 172S's certificate alone, so it stands, but this evidence
  points the other way and wasn't in the review.
- **The 20 entries have been flown once at the estimates, and they say nothing about the rudder.** Every flight had
  departed before the rudder went in (m7-calibration-gates-rerun.md, section 7, on Claude2's branch).
- **Gate 7 revision 1 fails on this travel,** as "What it touches" said it might: G5 and G6 on P3, the light
  airplane's left spin (run 03 on Claude2's branch, at the estimates; output `37627544`, read after it was
  committed). It turns 3.70 turns to the right against full left rudder and reaches 166.2 kt, against 163.0. The
  other 69 items pass. W1 and W2, which I'd worried about, bank 19.1° and 20.9°, more than at 25°.
- **It's a finding for review, and the travel doesn't go back,** by the rule this note set before the run.
