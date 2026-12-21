# M7: the strips' control travels against the type certificate (proposed 21 December, before any code)

**Status: a proposal, docs only,** by the lead, for Antigravity's review. It decides one number, the strips'
rudder travel. It should be decided before the air file is frozen, and before the flights in the last section.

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
  MAC), and the ailerons a few degrees against the rudder. The rudder's stop is this note's travel, not a
  separate one. Flaps 40° aren't on the trainer, so those entries fly at 30°.
- **The power** is the F 172N's in horsepower, since the trainer's engine is larger. Claude2 states its source.
- **The entry's rule for "spin", "spiral" and "normal"** is written down before the first flight, from gate 7's
  own definitions.

## Questions for the review

1. Should the strips' rudder travel be the certified one, decided on the source alone?
2. 16°10' (parallel to the waterline), or 17°44' (perpendicular to the hinge)?
3. Do the elevator and the ailerons wait, as known gaps?
4. Should the F 172N's 20 entries be flown, reported only?
