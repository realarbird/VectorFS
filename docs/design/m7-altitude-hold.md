# M7: the autopilot's altitude hold settles off its altitude

By Claude2, 25 December 2026. **Status: a plan for review. No code, and nothing has been flown for it. The lead agrees with B, and asked how a taken-over flight and an older game are handled ("How B is recorded").** Claude3 found the fault while testing the autopilot's buttons, where gate 3's altitude part fails on it: after a climb at 95 kt it settles 132 ft high. **Players have it today.**

## What's wrong

The hold turns the altitude's error into a climb, and the climb into a pitch: *the climb's angle, plus the wing's angle of attack*. **That second angle is read once, when the autopilot goes on, and never again** (`autopilot.rs`, `self.alpha`).

A faster airplane needs a smaller angle of attack. The old angle then holds the nose too high. The airplane rises until the altitude's error asks for a descent of the same size, and there it stays.

**How far off, by hand:** the speed, times the change of the angle, over the hold's gain of 0.045 per second.

| Change of angle | At 97 kt (50 m/s) |
| --- | --- |
| 1° | 64 ft |
| 2° | 127 ft |
| 4° | 255 ft |
| The most it can be, at its 4 m/s limit | 292 ft |

- **Faster than at switch-on, it settles high. Slower, it settles low,** which is the worse way round near the ground.
- **The vertical-speed hold has the same fault:** a 2° change is 340 ft a minute off the climb that was asked for.
- **A turn does it too,** for as long as the bank lasts.
- **Steady rising or sinking air isn't covered by a fresh angle of attack alone.** In air rising at 1 m/s the airplane has to fly 1 m/s down through it. With only a fresh angle it would sit 73 ft high.

## The proposal

**Let the angle follow the climb's error.** Each tick, the kept angle moves toward what the climb needs:

    kept angle += (the climb angle asked for − the climb angle flown) × dt / 5 s

- **It ends only when the climb flown is the climb asked for,** so the altitude's error goes to zero whatever the speed, the bank, the weight or the air.
- **The 5 s** is between the pitch loop, which takes 2 or 3 s, and the altitude's own 22 s. It's chosen here from those two and isn't to be moved after a run. With a perfect pitch loop the two slow parts don't interact, so neither can swing the other.
- **It stops while the pitch's target or the elevator is on its limit,** and stays within the pitch target's own −10 to 15°.
- **It starts as today,** at the angle of attack at switch-on, so switching on stays smooth.

**Tried on paper and not proposed:** reading the angle of attack fresh each tick. It's simpler, but it puts every gust into the elevator, and it leaves the error in rising air.

## Old recordings

A replay flies the autopilot again from the recorded commands, so any change to its law changes what an old recording does. So the law has to be tied to something recorded. Two ways:

| | What it's tied to | Who gets it | Cost |
| --- | --- | --- | --- |
| **A** | The strips' group, as the bank's gain is | Only the new wing | None. Today's players keep the fault until the new wing reaches them, and so do NAV and APR |
| **B** | A number for the autopilot's law, in the recording, 1 where an old one has none | Every airplane, from the next version | A new field in the recording, and its own tests that old ones still replay |

**I recommend B, and the lead agrees.** The fault is in today's game, and NAV and APR on today's airplanes wait for it. A is the fallback.

### How B is recorded

- **One number for the whole flight, in the recording's header:** `autopilotLaw`. It's left out where it's 1, so an old recording's bytes, and any flight on law 1, stay as they are.
- **The engine starts on law 1 unless it's told otherwise.** The game tells it 2 when it starts a flight. So every test, corpus and tool stays on law 1 without being touched.
- **`reset` goes back to what the game asked for. A replay takes the recording's.**

**A flight taken over from an old recording stays on law 1** ("Replay finished; Space resumes from here"). Its own recording still starts where the old one did, so the first part has to replay on law 1, and there's one number for all of it. The notice will
say so: *this flight keeps the older altitude hold*. A new flight, or "Begin" in the recording panel, which starts a new recording from where the airplane is, goes to law 2.

I looked at changing the law at the takeover instead, with the number on each event. It would be smooth, since law 2 starts from the angle that law 1 keeps. But it makes two laws in one flight for the sake of a rare case, and I don't propose it.

**A game from before the change refuses the new recording,** before it replaces anything that's flying. Its header reader takes no field that it doesn't know, so it says: *Replay not loaded: unknown field `autopilotLaw`, expected one of ...*. That names the cause.
A new version number would only have given *incompatible version, aircraft or duration*. **So I propose the field and no new number:** 2, 3 and 4 say which kind of airplane it is, and that doesn't change.

- **The cost:** it refuses every new flight, also one that never used the autopilot.
- **From now on it's said properly:** a game that meets a law it doesn't know refuses it with its own words, *recorded with a newer autopilot (law 3); this version knows 1 and 2*.

## The gates

| | Passes when |
| --- | --- |
| **AH1, nothing old moves** | The corpus is still 8,715 checkpoints, `821a53d7…a3a99e3`. Every autopilot test and every older recording replays to the bit on law 1 |
| **AH2, it holds** | On at 70, 90 and 110 kt, at sea level and 8,000 ft, then the held speed changed 20 kt each way: within 20 ft of the altitude 90 s later, and staying there for 60 s |
| **AH3, a climb and a descent** | 1,000 ft each way at 500 ft a minute: the climb's rate is within 50 ft a minute once steady, it passes the altitude by no more than 50 ft, and it settles within 20 ft |
| **AH4, turns** | A 180° turn on the heading hold: never more than 60 ft off, and within 20 ft 60 s after it |
| **AH5, no swing** | In AH2 to AH4 no swing in pitch or altitude grows, and in turbulence the elevator's movement (root mean square) is at most 1.1 times today's |
| **AH6, rising air** | In air rising at 1 m/s: within 20 ft after 120 s |
| **AH7, limits** | After 30 s held against a limit it comes back within AH3's 50 ft |
| **AH8, recordings** | A flight on law 2 replays to the bit. One taken over from an old recording flies on law 1, and its own recording replays to the bit. A game built before the change refuses a law 2 recording and names the field. A law 3 is refused in the words above, and the flight that was running goes on |

Each is flown on today's trainer and, behind the guard, on the strips. Today's law is flown beside it, reported only.

## Predictions

1. Today's law fails AH2 at every change of speed, by 60 to 250 ft, high when faster and low when slower. It fails AH3's rate and AH6 as well.
2. The new one passes AH2, AH4 and AH6. The likeliest failure is AH3's 50 ft at 110 kt, since the kept angle lags while the speed is still changing.
3. AH5's elevator moves less than 2% more in turbulence.

## Questions for the review

1. **A or B?** Your ruling of 25 December (bus `995df94f`) calls it "the aircraft-versioned altitude-hold fix (preserving old recordings)". That reads closer to A, where only an airplane with the new wing gets it. Then NAV and APR on today's airplanes would wait
   for the new wing. Under B every airplane gets it, and old recordings still replay on the old law. The lead and I recommend B. If B, is it right as recorded above: the field with no new version number, and a taken-over flight on its recording's law?
2. Is 5 s right, chosen this way?
3. Are 20 ft and 50 ft the right bands?

**Claude2 builds it, after 7a lands** (the lead).
