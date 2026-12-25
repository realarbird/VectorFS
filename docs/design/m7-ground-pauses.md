# M7: why the ground's solve pauses a parked airplane, and T3's landing roll

By Claude2, 25 December 2026. **Status: G, "let a failing solve go on", is approved and coded on this branch. With 21 rounds its cost gate failed. With 8, by the lead's ruling, everything passes but one clause of the taxi gate. Antigravity has to ratify both (at the end). It isn't on main.** An answer to these pauses is one of the two conditions on step 7's last part (bus `4bcce13a`).

## What's known

- **Parked on the brakes in a light crosswind, the ground's solve can end `NotConverged`,** with the strips and without them: about 12 of 240 directions within 3 s without them (run 117). So players can meet it today on
  `--m7-ground --m7-wind`. The flight stops, and trying the tick again fails the same way.
- **T3's flight with its memory "at its targets" pauses in the landing roll,** at about 37 kt, on the revised profile.
- **m7-solver-convergence.md covered another cause and fixed it.** There the two main wheels' sideways rows lay on two planes, so the sweeps **stalled**: no number of them would have done. All rows now lie on one plane.
  That note also names two **slow** mechanisms that it left, neither of them a failure anywhere it flew:
  - **The handover.** One main skids on its friction limit while the other holds. The two share one sideways motion, and the sweeps hand it from one to the other a fraction at a time.
  - **A slow phase** of an airplane parked with a brake on and its nosewheel on its stop. What sets its rate wasn't traced.

## The questions

1. Do these pauses stall, or are they slow, or do they cycle?
2. Which wheels and rows are slow, and is it one of the two mechanisms above?
3. Do the parked airplane and T3's roll have one cause?
4. How often does a player meet it, and can they get out of it?

## The runs

**Each pause's failing solve is captured** as the solver received it. That hook exists, and it only records.

- **P1, parked:** run 117's own cases that paused at all: 48 directions at 3, 5, 7, 10 and 15 kt, cold and dark, 3 s, without the strips and with them. The strips' profile is now the revision, so theirs may differ from run 117.
- **P2, T3's roll:** the circuit resumed from its checkpoint with the memory at its targets, to its pause.
- **P3, how often:** the players' airplane on `--m7-ground --m7-wind`, no strips, 60 s on the parking brake. 48 directions; 0, 3, 5, 10, 15 and 25 kt; cold and dark, and running at idle; steady wind, and once more with gusts and turbulence. For each pause: does
  the next tick go through with the parking brake off?

**What's printed for each solve,** from the solver itself with more sweeps allowed (a test-only switch that exists), and from a copy of its sweeps in the test, which must give the solver's own residual to the bit at 48:

- **Its kind.** *Stall:* after 400 sweeps at least 0.9 of the residual at 48 is left. *Cycle:* not a stall, and the residual rises by over 1% anywhere from sweep 40 to 48. *Slow:* neither, and under 1e-6 m/s after 2,000. *Other:* anything else.
- **Its rate:** the residual's factor per sweep, from sweep 40 to 48.
- **Each wheel at the end,** after 20,000 sweeps: clear, *inside* its friction limit, or *on* it (to 1 part in 1e9). Each brake the same way against its own limit. Whether the nosewheel's stop acts.
- **The slow motion:** the change in the impulses from sweep 47 to 48, row by row, over its largest.
- **How alike the mains' sideways rows are,** and the difference in their free speeds.
- *Handover* is the word where one main is on its limit, the other is inside, and their sideways rows are alike to 1 in 1e6. *Held* is the word where every loaded tire is inside.

**Two possible answers, tried on the captured solves only.** Neither goes into the solver here:

- **I, the interior start:** the sweeps start from the exact answer with every row holding, when that answer is inside every limit. The solver already does it when the nosewheel's stop acts. Here it's tried without the stop.
- **H, the handover step:** candidate (e) of m7-solver-convergence.md. After each sweep, a main on its limit gives its sideways impulse to the other, as far as the other's limit allows.

## Predictions

1. None stalls and none cycles. All are slow.
2. **The parked ones are held,** at least 80% of them, not handovers: a 3 kt wind can't skid a braked airplane. Their rate is 0.90 to 0.97 a sweep.
3. **T3's is a handover.** So there are two causes, and both are slow sweeps.
4. I takes at least 90% of the held ones under 1e-12 m/s. H takes T3's there, and I doesn't.
5. In 60 s, 5 to 30% of the starts in 3 to 15 kt of steady wind pause, none in still air, and fewer at 25 kt than at 5.
6. With the brake off, at least 90% go on.

If 2 or 3 is wrong, the answer that goes with it is likely wrong too, and I'll say so rather than try others in the same run.

## As run: P1 and P2

Run once at `4df693a3`, the outputs committed unread (`m7-strip-runs/141-ground-pauses-parked.txt` and `142-ground-pause-t3-roll.txt`). **28 parked starts pause: 12 of 240 without the strips, as in run 117, and 16 of 240 with them.** T3's roll pauses
where it did, at tick 3008. Every one is slow. None stalls or cycles.

| What it was doing | Parked | T3 | Rate a sweep | Sweeps it would have needed, about |
| --- | --- | --- | --- | --- |
| **The slow phase:** every tire holds, one main's brake is on its limit, the nosewheel is on its stop | 19 | – | 0.926 to 0.928 | 55 to 78 |
| **The handover:** one main skids, the other holds | 6 | 1 | 0.938 to 0.988 | 50 to 104 |
| Both at once | 3 | – | 0.945 to 0.950 | 71 to 92 |

- **They're the two slow mechanisms that m7-solver-convergence.md left as margins,** and now they do fail. Its slow phase ran at 0.927 a sweep with one main's brake on and the nosewheel on its stop. So do these 19.
- **What sets that rate,** which wasn't traced then: the nosewheel's stop against the nose tire's sideways grip, with the held main giving way sideways and the braked one forward. The motion is the same in all 19, mirrored by side.
- **They miss by little:** 1.1e-6 to 1.1e-5 m/s left, against 1e-6. All 29 are under 1e-6 by about 104 sweeps, and at rounding, below 1e-14, by 2,000.
- **So there's nothing wrong with the systems.** Each has an answer, and the sweeps were on their way to it.

| Prediction | Result |
| --- | --- |
| 1. All slow | **Held** |
| 2. At least 80% of the parked ones held; rates 0.90 to 0.97 | **Failed:** 19 of 28, 68%. One rate is 0.988 |
| 3. T3's is a handover | **Held** |
| 4. I answers 90% of the held ones; H answers T3's, and I doesn't | **Failed for I:** it answers none. H and T3 held |

- **2:** I said a 3 kt wind can't skid a braked airplane. It does, while the airplane is still settling onto its wheels: at 3 kt one main's limit is 2.0 N s against the other's 8.5 to 17.
- **4:** I needs every row to hold, and in all 28 parked starts and T3's roll the exact answer with every row holding isn't inside every limit: a brake or a tire is on one. So it has no start to give.
- **H takes the six handovers and T3's to rounding (3e-17 and under 7e-17), does nothing for the slow phase, and isn't enough for the three with both.** So neither answer is one for the pauses, as I said I'd say. Two rules, one for each mechanism, would be needed.

## P4, a trial of a third answer: let a failing solve go on

**Fixed here before it's run, but after reading P1 and P2, and while P3 was still running unread.** It isn't blind to the 29 solves above.

**G, going on:** a solve that misses 1e-6 m/s after its 48 sweeps goes on for whole rounds of 48 until it meets it, up to 84 rounds in all, and fails as today if it doesn't.

- **A solve that passes today isn't touched,** to the bit, because G starts only where today's flight stops. So no flight that finishes today changes.
- **The 1e-6 isn't loosened,** and a stall still fails: the replica of m7-solver-convergence.md's stall is in the test, with G on.
- **It does raise the 48 for a failing solve.** That number is the lead's and the reviewer's to change, not mine. The trial is test-only.
- **Why 84 rounds, 4,032 sweeps:** a residual of 1e-3 m/s still gets there at 0.9983 a sweep. At step 6's 55 µs a tick for four ordinary solves, that's about 1.2 ms for one. With discs that bisect it could be 20 times that, so the cost needs its own gate.

**What's flown,** each to its end or its first pause, with G on:

- P1's 480 starts, and P3's 1,152: 60 s each.
- T3's circuit with its memory at its targets, whole, with its own assertions (`t3(Course::Circuit)`).
- For each: the pauses, how many solves went on, and by how many rounds.

**P3 and P4 are flown together.** P3's own run was stopped at 6 of its 24 groups, unread, because it wouldn't have finished in its 40 minutes. The two fly the same starts, alike to the bit until a solve fails. So each start flies once with G on, and
only those in which a solve failed fly P3's flight too, to its first pause. P3's code, starts and predictions are as fixed.

**Predictions:**

1. No parked start pauses.
2. T3's circuit passes.
3. At least 99% of the solves that go on finish in their second round, and none takes more than 10.
4. The stall still fails.

**If 1 or 2 fails, G isn't the answer either,** and the captured solve that stopped it is the next thing to read. If they hold, G is a proposal for review, with its gates to be written before any code outside a test.

## As run: P3, a minute parked

Run once at `a49cf857`, its output committed unread (`m7-strip-runs/144-ground-pauses-how-often.txt`). The players' airplane, no strips, 1,152 starts of 60 s.

**64 pause, 5.6%.** Of the 48 directions in each:

| Wind | Steady: cold and dark, at idle | With gusts and turbulence: cold and dark, at idle |
| --- | --- | --- |
| 0 kt | 0, 0 | 4, 0 |
| 3 kt | 2, 1 | 5, 3 |
| 5 kt | 4, 4 | 6, 4 |
| 10 kt | 4, 4 | 2, 1 |
| 15 kt | 3, 2 | 1, 2 |
| 25 kt | 2, 1 | 7, 2 |

- **Most come at once:** 51 of the 64 in the first 3 s, while the airplane settles onto its wheels, and 60 in the first 10 s.
- **A player gets out by letting the parking brake off.** Trying the tick again fails in all 64. With the brake off it goes through in all 64.
- **They're the same two mechanisms:** 51 are the slow phase, 12 the handover, and 1 is both. All are slow, and none stalls or cycles.

| Prediction | Result |
| --- | --- |
| 5. 5 to 30% pause in steady 3 to 15 kt, none in still air, fewer at 25 kt than at 5 | **Held:** 24 of 384, 6.3%; none; 3 against 8. In gusts 25 kt is about as bad as 5, with 9 against 10 |
| 6. With the brake off, at least 90% go on | **Held:** all 64 |

## As run: P4, a failing solve goes on

Runs 144 (P3's starts), 145 (T3's circuit) and 146 (P1's starts). **I read part of 146 while it was still running, before it was committed.** Its code and predictions were frozen by then, and nothing was changed after it.

- **No start pauses:** none of P3's 1,152, which is 8.3 million ticks, or 19 hours of parking. None of P1's 480.
- **T3's circuit passes,** with all of its own assertions.
- **96 solves went on,** counting once the 11 that P1 and P3 share. The most left at the end is 9.8e-7 m/s.

| Rounds of 48 | 2 | 3 | 4 | More |
| --- | --- | --- | --- | --- |
| Solves | 89 | 6 | 1 | 0 |

| Prediction | Result |
| --- | --- |
| 1. No parked start pauses | **Held** |
| 2. T3's circuit passes | **Held** |
| 3. At least 99% finish in round 2, and none takes more than 10 | **Failed in its first half,** 93%. None takes more than 4 |
| 4. The stall still fails | **Held** |

1 and 2 are the ones that decide, and they held. **So G is the proposal.**

## The proposal: G

**A contact solve that misses 1e-6 m/s after its 48 sweeps goes on for whole rounds of 48 until it meets it, up to 21 rounds in all, 1,008 sweeps. If it doesn't, the flight pauses as today.** (Now 8 rounds, 384 sweeps, by the lead's ruling and for Antigravity to ratify: see the end.)

- **21 and not the trial's 84, for its cost.** A sweep takes about 0.29 µs (step 6's 55 µs for four solves). A solve that goes all the way would take 0.3 ms, or about 6 ms if every sweep had to bisect every disc, by the 20 times guessed above. That's
  still inside a tick, 8.3 ms, and 84 rounds wouldn't be. No solve in the trial took more than 4 rounds, so all of those flights come out the same to the bit.
- **No flight that finishes today changes.** G begins only where today's flight stops. So every recording made so far replays as it did.
- **A new recording on an older build** pauses at the first solve that went on, as that build does today. It can't go on wrongly without saying so.
- **Considered and not proposed:**
  - *96 sweeps for every solve* changes every flight's bits, and 7 of the 96 would still have failed.
  - *A looser limit* would let the stalls through as well.
  - *I and H,* above: neither answers all of the pauses.

### Gates, fixed before its code

| | Gate | Passes if |
| --- | --- | --- |
| GG1 | Nothing that passes today moves | The corpus, every ground and strips gate, and every recording in the suite are unchanged to the bit, and no solve in them goes on |
| GG2 | Parked, on new starts | No pause and no solve over 10 rounds in 20 s, with the strips and without: 48 directions at 3.75° between the trial's; 4, 7, 12 and 20 kt; steady and with gusts; cold and dark; light and full fuel. 1,536 starts |
| GG3 | Ordinary taxiing | T1's taxi in wind from 16 directions at 5, 10, 15 and 20 kt, steady and with gusts, with the strips and without: 256 flights. No pause, no solve over 10 rounds, and in no flight does more than 1 tick in 1,000 have a solve that goes on |
| GG4 | Landing rolls | On the wheels at 50 kt, crosswind of 0, 5, 10 and 15 kt from each side; no brake, half, full, and one side only; rolled to a stop, with the strips and without. As GG3 |
| GG5 | A stall still stops the flight | The stall's replica fails with every round used, with the same reason and its residual |
| GG6 | The cost | A made-up solve that uses all 21 rounds and bisects its discs in every sweep takes under 8.3 ms on the cloud machine. The worst tick of GG2 to GG4 is reported beside the same tick's with 48 sweeps. **The lead's addition, 25 December, before any code:** no tick in GG2 to GG4 adds more than 21 rounds in all, since a tick can hold up to 56 solves (4 substeps, up to 7 friction passes, up to 2 solves each) |
| GG7 | It's really tested | Each of these must be caught: one round only; 1e-5 for the limit; going on by one sweep more after a solve that passes; no cap on the rounds |

**Reported beside them:** the same flights as today's, with how many pause, and each solve that went on by its mechanism.

### Predictions

1. GG1, GG2, GG5 and GG7 pass. In GG2, 3 to 9% of the starts have a solve that goes on, and at least 85% of those solves end in round 2.
2. **GG3 passes with under 1 tick in 10,000 over all of its flights.** Most are in the last seconds, as the airplane stops on its brakes.
3. **GG4 is the likeliest to fail,** with one brake only in a crosswind. There one main skids while the other holds for seconds on end, and that's the handover.
4. GG6: the made-up solve takes 2 to 7 ms. The worst tick in the flights is under 0.2 ms longer than with 48 sweeps.

If GG4 fails on how often and not on a pause, G still ends the freezes, and the handover needs H as well. That goes back to review and isn't added here.

### Questions for the review

1. **Is G the answer you want?** It raises the 48 for a solve that fails, and only for that. The number is yours and the lead's.
2. **Does it need a new revision of the ground model?** I'd say no: no flight that finishes today differs, and an older build stops rather than differs.
3. **Does it answer your condition on step 7's last part,** once its gates pass?

## As coded

25 December, 15:35 UTC. Approved whole as `9e7a890e` (`d0536b38`). **Everything here was written before GG2, GG3, GG4 or GG6 had flown.**

- **One loop in `ground/solver.rs`** takes rounds of 48 sweeps until the solve meets 1e-6 m/s or has used 21. The sweeps, the check and the numbers aren't changed.
- **GG5, GG7 and GG6's made-up solve** are in `ground/solver/pauses.rs`. The rest are in `strips/gate_gg.rs`. GG5 and GG7 run in the suite. The others are by hand, one run each.
- **GG7's solves are real ones:** a slow phase and a handover of P4's, each needing a second round, a parked one that passes, and the stall. All four mutations are caught.
- **The trial's own flights** (P1, P2 and P3) now ask for one round, so that they still show what the pauses were.

**GG1, read before the others flew:** the older model's 8,715 recorded states keep their bits, and `vfs-sim`'s 585 tests pass.

- **But its last clause fails as worded.** "No solve in them goes on" isn't so in one gate, M3, which parks 192 starts for a second each and counts the ground's pauses without failing for them. **Two of its starts paused before G (5 kt from 90° and 105°), and now they go on.** With one round it still counts 2.
- So nothing that passed has moved. The clause should have said "in no flight that finished". I leave it as it is and ask the lead how to read it.
- **What it can't see:** the tests in `tests/` use the ordinary build, which doesn't log rounds. For those I rest on the argument: a solve that goes on would have paused the flight before G, and those tests fail on a pause or compare bits.

**The runs:** 165 is GG2, 166 is GG3, 167 is GG4, 168 is GG6's made-up solve, and 169 is T3. In GG4 "to a stop" is 3 s under 0.05 m/s, or 180 s, since the engine's idle may keep an unbraked airplane rolling. The pilot holds the heading and the wings, with the throttle closed and full flaps.

## As run: GG4 passes, and GG6 fails

Runs 167 and 168, at `b24a6096`, committed unread. GG2, GG3 and T3 are still flying.

- **GG4 passes.** 70 landing rolls, 503,669 ticks: no pause, and three solves go on, each for one more round. All three are the slow phase, with the nosewheel on its stop. **I'd picked it as the likeliest to fail,** for a handover with one brake in a crosswind. There's none.
- **GG6 fails.** The made-up solve takes **15.1 ms, and 19.6 ms with the nosewheel on its stop,** where 8.3 is allowed. I'd predicted 2 to 7. It bisects three or four discs for each wheel in a sweep, and my "20 times" was a guess.
- **The worst real tick, in GG4,** takes 1.5 ms, against 1.0 ms up to the point where it stops today. I'd said under 0.2 ms longer. Other work was running on the machine, so that one's loose.

**No number moves for this by my hand.** What the lead could choose:

| | What it does | Against it |
| --- | --- | --- |
| **8 rounds in all, 384 sweeps** | By the same measure 7.5 ms, inside a tick. No solve in the trial's 1,632 starts took more than 4 rounds. A flight whose solves all end within 8 comes out the same to the bit, so GG2 to GG4 wouldn't need flying again if none goes past 8 | It's a new number for an approved one, chosen after the result |
| 21 rounds, and the gate counts only solves that could be real | Nothing changes | The gate was fixed as it is, and it failed |
| A quicker way to bisect a disc | Leaves the 21 | It changes the bits of every solve, so of every recording |

**I'd take 8.** What a player would notice of the difference is small either way: a solve that uses every round then pauses the flight, so its 20 ms comes once, just before the pause.

## The lead's rulings, and GG3 fails on how often

**The lead, 25 December, 16:03 UTC:**
- **GG6 failed at 21 rounds and stays recorded as failed.**
- **8 rounds in all: yes, and Antigravity has to ratify it before it lands.** First GG2, GG3 and T3 finish at 21, and no solve in GG2 to GG4 or T3 may go past 8. Then 8 is coded, GG6 is measured again and not scaled, and GG5 and GG7 are run again.
- The lead's addition to GG6 becomes "no tick adds more than 8 rounds in all".
- **GG1's clause now reads "no solve goes on in a flight that finished before G".** It was reworded after the result. M3's two starts were pauses, which is what G is for.

**GG3, run 166 at `b24a6096`, committed unread: it fails, on its last clause only.**
- **No pause in 256 flights,** 1,843,456 ticks, and no crash.
- 2,114 solves go on, and **every one ends in round 2.** The worst tick adds 4 rounds in all, and takes 2.9 ms against 1.4.
- **Four flights have more than 1 tick in 1,000 with such a solve:** 16, 30, 165 and 332 of 7,201. All four are in 20 kt of wind, from 45°, 67.5° and 90°, one without the strips and three with.
- All 2,114 are the slow phase, held, with a wheel on its stop.
- **My prediction 2 was wrong:** 3 ticks in 10,000 over all the flights, where I'd said under 1, and I'd said it would pass.

**What the clause was for:** to show that going on stays rare. In a strong crosswind it isn't, up to 1 tick in 22. It costs an extra round or two each time, and the flight goes on where today it stops. **Whether that's acceptable is the lead's.** I'm not rewording it.

**GG2, run 165, passes.** 1,536 parked starts and 3,686,400 ticks: no pause and no crash. 98 starts (6.4%) have a solve that goes on, 108 solves in all, and 102 of those (94%) end in round 2. The longest takes 6. The worst tick adds 7 rounds, and takes 4.1 ms against 2.0. Prediction 1 held for it.

**T3, run 169, passes,** with all of its own assertions.

## 8 rounds in all

25 December, 20:45 UTC. GG2 to GG4 and T3 have all flown at 21, and **no solve took more than 6 rounds and no tick added more than 7.** So the lead's condition is met, and those flights come out the same to the bit with 8.

- **The number:** 8 rounds, 384 sweeps, in place of 21. GG7 now also catches the old cap.
- **What it gives up:** a solve that needs 9 to 21 rounds pauses the flight, as it does today. In the trial's and the gates' flights there's none.
- **GG6 is measured again, alone on the machine. My prediction:** 7.2 to 7.9 ms with the nosewheel on its stop, so it passes, by little.

**As run, at `37baf865`:**
- **GG6 passes at 8** (run 174, committed unread): 5.2 ms without a stop and **7.0 ms with the nosewheel on its stop,** where 8.3 is allowed. That's a little under the 7.2 to 7.9 I'd said.
- **GG5 and GG7 pass,** with the old cap caught as a fifth mutation.
- **GG1 passes, as the lead reworded it after the result:** `vfs-sim`'s own suite has 480 passed and none failed, and the corpus is unchanged at 8,715 checkpoints, `821a53d7…a3a99e3`.
- **No tick in GG2 to GG4 adds more than 7 rounds,** so the lead's tighter clause holds too.
- **GG3 stays recorded as failed on its last clause.** The lead accepts it, and it's Antigravity's to decide (25 December, 20:37 UTC).

## Does a parked airplane creep? (run 197, the lead's question, written before its code)

**What the lead saw** (25 December, 22:25 UTC, on the 48-sweep solver): the players' airplane, cold and dark, facing 40.1°, settled for 5 s in still air and then in 25 kt from 135°. It doesn't hold. It moves 0.64 m and turns 3.1° over 13 s, then pauses at tick 1,615. The same wind at idle holds to 0.09°.

**Why it matters:** a creep doesn't pause the flight, and no gate here looks for one.

**Three causes are possible:**

- *The solve's shortfall.* A solve may stop with up to 1e-6 m/s left. Were it all one way at every substep, that's 0.01 mm in 13 s. **So a solve that passes can't make 0.64 m,** and going on for more rounds can't cure it.
- *A real skid.* The wind's push on the airplane is more than the tires can hold, or it's enough to unload one of them. Then it should move at any number of sweeps.
- *A tire let go by mistake.* A tire that's held is put on its lower, sliding friction once the solve gives it over 1e-6 m/s. A solve that's stopped short could leave just over that, on a tire that was holding. Then more rounds would cure it.

**The run:** that start on 48 sweeps, on 8 rounds and on 84, for 60 s. For each: how far it moves and turns, its largest speed, when it stops, the solves that go on, and any pause.

And what each wheel does once a second: its load, its sideways and lengthways impulse as a share of its friction limit, and its speed over the ground. Then the 48 directions at 25 kt with 8 rounds, settled the same way: how far each has moved and turned after 60 s.

**Predictions:**

1. On 48 sweeps it repeats the lead's: 0.64 m, 3.1°, and the pause at tick 1,615. If it doesn't, I haven't got the lead's start and the rest isn't read.
2. **With 8 rounds it doesn't pause, and it still creeps, by the same 0.64 m to 1 cm at that tick.** With 84 it's the same as with 8 to the bit.
3. At least one main is on its friction limit while it creeps. So it's a skid, and not the solver.
4. At least 40 of the 48 directions stay within 2 cm and 0.5°.

### Run 197, as read

**Answered since by run 203, below: the ground under the lead's start was water.**

At `9d8ec75b`, committed unread as `7432c539`. **Prediction 1 fails, so by the rule above the lead's creep isn't answered.** I haven't got the lead's start.

- **On our test's flat ground that start doesn't creep.** In 60 s it never gets more than 25 mm from where it stood, it turns 0.003°, and it doesn't pause. In every row printed all three tires are held, at 0.0000 mm/s. No solve goes on, so 1, 8 and 84 rounds print the same.
- **What could differ:** the ground under it (the app's runway isn't a flat test range), the fuel, or how the start is made. I've asked the lead.
- **Prediction 4 holds:** facing north, all 48 directions stay within 19 mm and 0.01° for a minute, and none pauses.

**Something else shows, which isn't a creep.** With the wind from 95° off the nose, the airplane rocks on its held tires for the whole minute and doesn't settle. Its CG moves at up to 36 mm/s and stays within about 12 mm. From the other directions the rocking has died out, or nearly, by 60 s; from 90 and 270° it's down to 1 to 2 mm/s. I've sampled it once a second only, and haven't looked for its cause.

## The lead's creep, from the lead's own start (run 203, written before its code)

**What differs from run 197, found by reading the lead's branch** (`d063e26e`): the ground's material. The lead's test makes its ground at exactly 0 m, with no runway on it. The world takes bare ground at 0 m or below for **water**, with a friction of 0.08 (`surface.rs`, `sample`). Above 0 m it's grass, 0.42. Run 197's flat range is asphalt, 0.8.

**If that's it, the airplane wasn't creeping on a runway. It was sliding on water.** The lead's gates W2, W9, and V2 to V4 park on the same ground.

**The run:** the start in `w9_diagnosis_when_it_turns_and_once_settled`: 43.6° N, 110.7° W, facing 0.7 rad, full fuel, 5 s in still air and then the wind. It's flown for 30 s on five grounds:

1. The app's ground at 0 m, as the lead's.
2. The app's ground at 1 m, and at 2,000 m.
3. The flat range as water, 0.08.
4. The flat range as grass, 0.42.
5. The flat range as asphalt, 0.78.

- **Part 1:** 25 kt from 135°, cold and dark, on M7's ground, with 1 round and with 8. What each wheel does is printed once a second.
- **Part 2:** W2's 48 starts (5, 10 and 25 kt from eight directions, idle and cold and dark) on each ground, for M7's airplane and for the players'. How many break W2's limits, 0.5 m and 1°, how many pause, and the largest of each. It isn't W2 itself: these stand for 5 s first, where the lead's stand for 3.

**Predictions:**

1. The app's ground at 0 m says water, 0.08. At 1 m and at 2,000 m it says grass, 0.42.
2. On it, with 1 round, the lead's row comes out again: 0.638 m, 3.114°, and the pause at tick 1,615. **If it doesn't, I still haven't got the lead's start, and part 1 isn't read further.**
3. The flat range as water slides too, by 0.2 to 2 m before a pause or in 30 s. So it's the friction, and not noise in the ground's height.
4. With 8 rounds it slides the same way and doesn't pause.
5. On grass and asphalt, whichever ground it is, M7's airplane stays within 5 cm and 0.5° in all 48.
6. **The players' airplane still moves on asphalt,** because the old friction gives way under any steady push, but fewer than 17 of its 48 break the limits.

### Run 203, as read: it was water

At `98ddb627`. My own time limit cut the first try off after part 1. The whole run came later, and its part 1 is the same.

| 25 kt from 135°, cold and dark, M7's ground | 1 round | 8 rounds |
| --- | --- | --- |
| The app's ground at 0 m: **water, 0.08** | **0.638 m, 3.114°, paused at tick 1,615** | 0.864 m, 3.882°, no pause |
| The flat range as water | 0.655 m, 3.177°, paused at tick 1,719 | 0.864 m, 3.886°, no pause |
| The app's ground at 1 m, and at 2,000 m: grass | 0.025 and 0.021 m, 0.003 and 0.002° | The same |
| The flat range as grass, and as asphalt | 0.025 and 0.026 m, 0.003° | The same |

**The lead's row comes out to the last digit, so this is the lead's start. It never crept: it slid on water, and its pause at tick 1,615 was on water too.** The ground solver is cleared of it. With 1 round and with 8 the slide is the same until the pause. The mains sit at 97 to 100% of what they can hold and slide, and the nose wheel holds.

**W2's 48 starts on each ground,** settled for 5 s first, 30 s each. How many pass 0.5 m or 1°, and the largest of each:

| | M7's airplane | The players' airplane |
| --- | --- | --- |
| Water, either ground | 1 of 48: the lead's row. 0.864 m, 3.9° | **15 of 48.** 2.527 m, 2.1° |
| Grass, 1 m and flat | None. 0.025 m, 0.011° | None. 0.476 m, 0.180° |
| Grass at 2,000 m | None. 0.021 m, 0.009° | None. 0.392 m, 0.145° |
| Asphalt | None. 0.026 m, 0.011° | None. **0.258 m**, 0.155° |

- **Predictions 1 to 5 hold.** Nothing pauses with 8 rounds, on any ground.
- **Prediction 6 holds, and better than I'd said:** on asphalt none of the players' 48 passes the limits. **The old friction still creeps,** by up to 0.26 m in 30 s where M7's ground stays within 0.03 m.
- **The players' 15 on water are the lead's own 15 W2 failures,** the same starts, within 1 mm (`m8-runs/runway-start-3s-v2.txt` on the lead's branch). On grass and asphalt none of them fails. The lead is flying those gates again on a real runway.

**A question for the world's rule, not looked at further:** bare ground at 0 m or below is water to the tires wherever nothing paves it. Dry land below sea level exists, and some airports stand on it. Off the runway and its strip, an airplane there would roll on 0.08. By reading only.
