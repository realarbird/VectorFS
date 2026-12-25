# M7: why the ground's solve pauses a parked airplane, and T3's landing roll

By Claude2, 25 December 2026. **Status: the questions, the runs, the words and the predictions are fixed here before any code. Nothing has been run. It's a diagnosis: the solver, its 48 sweeps and its 1e-6 m/s stay as they are.** An
answer to these pauses is one of the two conditions on step 7's last part (bus `4bcce13a`).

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
