# A recording that saves must load

The lead, 25 December 2026. **Status: coded, its gates pass, and it waits for review** with slice 2's step 6 (m7-strip-step6.md), as its own commit. The gates were committed before the code. The
fault is older than the strips and has nothing to do with them.

## The finding

A recording stores one input event for each tick on which a control, the weather or the autopilot changed. An event is about 998 bytes and 55 values. Two limits meet it:

| | Limit | Reached after |
| --- | --- | --- |
| Saving and loading: the body's size | 64 MiB | about 67,000 events, 9.3 minutes of a control that never stops moving |
| Loading alone: the body's values | 2,000,000 | about 37,000 events, **5.1 minutes** |

**So a flight with 5 to 9 such minutes saves without complaint and can't be loaded.** Measured with synthetic events, before any change: 37,000 load; 38,000, 50,000 and 66,000 save and are then refused ("binary
structure exceeds limits"); 68,000 aren't recorded at all ("body size or checksum mismatch").

Only the developer panel saves and loads recordings today. A flight with still controls adds no events, so it can be far longer.

## The fix, without a change to the format

1. **The limit on values rises to 4,000,000.** Events take 18.2 bytes a value (19.8 without systems), so 64 MiB holds at most 3.7 million, and the size is always what ends a flight. Loading the longest one can take
   twice the memory it could before.
2. **Making a recording counts its values too,** against the same limit. No recording can reach it today; it's there so that a field added later can't bring the difference back.
3. **An oversized body says so.** Today it's reported as "body size or checksum mismatch". A wrong digest keeps that message, which older gates check.

No existing recording's bytes, digests or replay change.

## Gates

1. **L1.** A recording of 67,000 events is made, saved and loaded, and comes back equal. One of 68,000 isn't made, and the error is "oversized body".
2. **L2.** The check that making and validating use takes exactly the limits and refuses one byte or one value more. The reader takes and refuses the same number of values.
3. **L3.** The recordings pinned by step 6's T7 are the bytes they were, and the full verify passes.

**The bugs to plant,** each alone: the reader's limit back at 2,000,000; the check without the values; the check without the size.

## Not fixed here

Nine minutes is short for a player's flight, though no player can save one yet. Storing only the fields that changed would make an event about 40 bytes, and an hour of moving controls about 17 MB. That's a new
version of the format, and it belongs with whatever first lets a player save a flight.

## As run

25 December 2026, at `460ba099`. L1 to L3 pass, and each of the three planted bugs is caught (`m7-strip-runs/91-step6-planted-bugs.txt`). The full verify is 80 results, 1,374 passed, 0 failed.

L1's two recordings take about 5 seconds to make, save and load in release, so it runs in the suite.
