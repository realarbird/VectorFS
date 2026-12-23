# M7 slice 2, step 6: the strips' identity, recordings, replay and cost

The lead, 23 December 2026. **Status: a plan for review, before any code.** The code waits for this review and for step 5's (bus `856d9716`), which it
builds on. Everything stays behind step 5's guard, and nothing is admitted. Admission, the factory and the app's switch are step 7.

It covers m7-strip-aerodynamics.md's order, step 6, and its gates 5 (the replay) and 8 (the cost).

## What step 5 left

- `Recording::new` and `Recording::validate` refuse any aircraft with the strip group.
- The two model IDs are marked test-only.
- The definition is prepared in every public call, with no cache.

## 1. The identity

**One released ID: `vectorfs-native-m7-ground-wind-strips-v1`, at revision 1.** Its aircraft carries all three groups.
- The strips without the wind group, `vectorfs-native-m7-ground-strips-v1`, stay test-only for good, as the wind alone is. Steps 4 and 5's gates need them, and
  nobody would fly them.
- **What v1 fixes** is the code: the evaluator, its settings, the memory's update and the tick's order. It can still change up to step 7's admission. After
  that, a change that moves one bit of a flight takes a v2.
- **The data isn't in the ID.** Slice 4's air file and the profile's revision change the definition, and the recording's aircraft digest covers that.
- **Trim keeps refusing it.** `trim_installed` trims on the legacy wing, which the strips must never do. The strips' own trimmed start is step 7's.

## 2. Recordings

- **The version stays 4.** The body already has room for the strips' memory (step 1), and the header's model ID keeps the kinds apart. No byte of an existing
  recording changes.
- `Recording::new` takes the ID from the aircraft's groups, by the one function that admission uses (`ground::live::model_id_of`).
- `Recording::validate` takes a strip recording when the header has its groups' ID, the aircraft passes admission, and the initial state carries the memories of
  exactly those groups.
- With the guard off, every refusal is today's, with today's error.

## 3. The cost: a finding, and one change

**Step 5 measured the wrong aircraft.** Its report flew the strips without the wind group. The one that would be released checks its definition nine times a tick
and not three, because the engine asks both `installed` functions, and with wind it asks them more often. A check also prepares the whole
definition, to see that it can, and throws the result away.

Measured on the cloud VM in release, 1,200 ticks each, calm, µs (`m7-strip-runs/60-step6-cost-probe.txt`, two runs, which agree to 1%):

| | In the air | On the runway |
| --- | --- | --- |
| Ground and wind, without the strips: the median tick | 479 | 989 |
| **Ground, wind and strips: the median tick** | **1,308** | **2,296** |
| Of it, preparing the definition: 12 times (9 checks, 3 uses), 44 each | **526** | **530** |
| Of it, the strips' evaluations and targets, 7 | 163 | 720 |

- **So 40% of an airborne tick prepares a wing that hasn't changed.**
- **It also settles what step 5 couldn't trace.** An evaluation costs the same in a tick as alone: 24 µs in the air and 104 on the runway, against step 3's 23 and 108.
  The rest of step 5's "47 µs an evaluation" is the forces without the airframe, which the strips' tick works out seven times.

**The change: keep the last prepared definition.** One entry on each thread, in `strips/live.rs`:
- **The key** is everything the checks and `prepare` read: the strip definition, the wing's area and the propeller's diameter, compared bit by bit.
- **The value** is the prepared definition. It's kept only when every check passed.
- **On a match** the checks and the preparing are skipped. Otherwise both run as now, and a pass replaces the entry.
- **Results still depend on the arguments alone,** since the same bits give the same answer. The guard is asked first, as now, so an entry admits nothing.

The engine's aircraft is a public field that anyone can change between ticks. That's why the key is compared each time and nothing is kept in the engine.

## The gates, frozen now

**The aircraft** is the released combination, with the factory's whole wind profile (turbulence, ridge and thermals), unless a flight says otherwise. "Identical" is every
bit of the state, all three memories and the snapshot's flight model frame, at every tick.

**The flights:**

| | What it flies | Why |
| --- | --- | --- |
| A | The replay gate's taxi, in its own world | Three materials, two edges, a chart held past its midline |
| B | One flight: a take-off, a climb out of contact mode, and a landing straight ahead to a stop | Contact mode left and entered, the ground effect's fade |
| C | The wind gate's flight A, with its three ridge tiles | Turbulence, ridge lift and thermals across the span |
| D | A stall at idle, held until a wing drops, then a spin held for two turns | Strips past the stall, and the memory far from its targets |
| E | S6's 45° dive into the ground | A wreck keeps the memory it had |

1. **T1, round trip.** Each recording is version 4 with the released ID. Its bytes decode to an equal recording and encode to the same bytes.
2. **T2, replay.** Each replays twice, in two fresh engines, identical to its source.
3. **T3, resume.** B between its two contact phases, C at its middle, and D once in the stall and once in the spin. A fresh engine reset to that state runs identical to
   the flight that wasn't stopped, and its own recording passes T1 and T2. **A lost memory must show:** from the same checkpoints, a resume with the strips' memory at zero, and one
   with it at its targets there, must each come out different.
4. **T4, waiting consumes nothing.** 120 calls of `step` while paused, and 120 of `advance` with the terrain unavailable, in flight C. State, memories,
   tick and input counts stay identical, and the replay then finishes identical.
5. **T5, a failed solve leaves no trace.** While recording B, a failure is planted at each of step 5's places. After each, the flight resumes, and the recording equals, byte for
   byte, the one from the flight that never failed.
6. **T6, a changed aircraft or memory is refused,** before anything in the target engine is replaced, its snapshot identical after:
   - one ulp added to any one number of the strip definition, each in turn, or one ID or name changed;
   - the memory missing, one entry short, or not finite, with the body's digest worked out again;
   - the header's ID changed to each other M7 ID and the systems trainer's, and its version to 1, 2, 3 and 5.

   One ulp on one entry of the *initial memory*, with the digest worked out again, is a valid recording. It must replay to a different state, which shows that
   the memory is read.
7. **T7, the guard off.** Every strip recording is refused with step 1's errors. The ground's and the wind's own recordings are the bytes they were, by hashes
   taken at the commit before the code.
8. **T8, the kept definition changes nothing.**
   - Flights A to E are identical with the entry cleared before every tick.
   - After a change of one ulp to any one number of the key, or of a zero's sign, the next call checks and prepares again. The test takes its numbers from the definition's JSON, so
     that a field added later is covered.
   - Two aircraft flown in turns on one thread are each identical to being flown alone.
   - A definition that fails a check fails it again on the next call.
9. **T9, once per aircraft.** A counter, test-only: over 1,200 ticks of B, in the air and on the runway, the definition is prepared once.
10. **T10, legacy.** The corpus (8,715 checkpoints, sorted SHA-256 `821a53d7…a3a99e3`), the v2, v3 and v4 replays, step 5's gates and the full verify.

**The cost is reported, with one limit on the VM:** the released combination's p99 stays under 6 ms in the air and on the runway. That's the plan's ceiling, and it isn't close.
**The user's M4 can't measure it yet.** `m7_tick_cost` flies the factory's aircraft, and the strips have no factory until step 7. So the M4 run belongs to step 7, before the app's
switch is offered.

### Predictions

- T1 to T10 pass with no change to step 5's code but the kept definition.
- The median tick falls to about 800 µs in the air and 1,780 on the runway, from 1,308 and 2,296. A comparison costs under 2 µs.
- After that the largest single part on the runway is the strips' evaluation in ground effect, 720 µs. I don't propose to change it.

### The bugs to plant

Each alone, against T1 to T9:
- the memory left out of a resume;
- the memory taken after the first tick and not before it;
- the ID taken from the header and not from the groups;
- `validate` not asking for the strips' memory;
- a refusal that comes after the reset;
- a failed tick leaving its input event;
- the key leaving out the wing's area, the propeller's diameter, the polars or a control's table;
- the key compared by value and not by bits, so that −0 matches 0;
- a failed check kept as a pass;
- the kept definition used with the guard off.

## Not in step 6

- Admission, the factory, the trimmed start, the app's switch and its messages, and the M4 run (step 7).
- The profile's revision (m7-strip-profile-changes.md) and slice 4's air file. They change data only.
- The rare dive that pauses where it should crash (step 5's question 6).

## Questions for the review

1. **One released ID,** for the three groups together, with the strips without wind staying test-only?
2. **The kept definition:** one entry a thread, compared bit by bit at every call? The other way is to hold it in the engine and trust that nobody changes the aircraft. That saves the
   comparison, and the field would have to stop being public.
3. **The M4 measurement in step 7,** once there's a factory to fly?
4. **The flights:** is anything missing that a strip recording could get wrong?
