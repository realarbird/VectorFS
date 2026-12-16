# M7 slice 2, step 4b: gate 7's flights (plan, before code)

**Status: a plan, docs only (15 December).** The lead asked for it at 18:46 UTC. Its gates are
frozen here, before any code, as step 4's were. Nothing for step 4b runs until the lead has read
it. The lead answered at 18:57 UTC, and the answers and fixes are folded in ("Answers (15
December)", at the end).

The approved gate (m7-strip-aerodynamics.md, gate 7): "wings-level and banked stalls at each flap
setting, a wing drop, recovery with the stick forward, and spin entry and recovery in both
directions, with a declared mass, CG and control sequence. Recorded: yaw and roll rates and height
lost. Claude judges plausibility against reference behavior, Antigravity reviews it, and the user
flies it."

## In short

1. **Scripted flights on step 4's harness,** and the same scripts on the legacy model through
   `dynamics::advance`, side by side. They're 27 flights a model, 23 of them gated: wings-level
   and banked stalls at each flap setting, four skidded stalls for the wing drop, and spins both
   ways at two loadings.
2. **Six gated items,** mechanical, on the strips only. The legacy's flights are reported beside
   them.
3. **A plausibility write-up** after the run, against references listed here before it.
4. **The drag gap is read up front.** It doesn't fail gate 7. Gate 7 has no top speed or climb,
   and doesn't gain them as gates. They're reported once (R1), against the handbook's rows, and
   the gap goes on slice 4's calibration list.
5. **Test-only.** One new file, `strips/gate7.rs`, with ignored tests run once in release. No
   production change, and step 4's harness as it is.

## 1. The drag gap, read up front

**What step 4 showed** (m7-strip-step4.md, "As run"):
- The strips trim at less throttle than the legacy at every point in slice gate 6's table: 17%
  to 32% less at the gated clean points.
- At 90 kt it's 0.435 against 0.574. Level at 125 kt, full fuel, it's 0.678 against 0.921.
- Thrust comes from the legacy's own propeller in both, so the strips have less drag.

**Where it comes from, as far as committed runs show.** Step 2's legacy comparison (run 09) gives
CD at CL 0.3, flaps 0: 0.0248 under B against the legacy's 0.0373, a third less.
- Both carry the same body drag: the 0.19 m² drag area, 0.0118 over the wing's 16.17 m² (the
  profile's body element is the legacy's, m7-strip-profile.rs).
- So the surfaces' own drag is about half the legacy's: 0.0130 against 0.0255.
- The legacy's surfaces carry cd0 0.016 on the wing and 0.012 on the tail and fin, with a span
  efficiency of 0.82 (aircraft.rs, estimated). The strips carry the sections' profile drag from
  Report 824 and the lifting line's induced drag.
- That's arithmetic on run 09, not a decomposition. Slice 4 calibrates the profile drag and the
  body element's drag area (m7-calibration.md, "lift and its stall shape, profile drag), the body
  element's drag").

**How gate 7 reads it:**
1. **Top speed and climb aren't gate 7's.** The approved gate is stalls and spins.
   - The handbook's climb and cruise rows are slice 4's training rows (m7-calibration.md).
   - Gating an uncalibrated model against them would ask for a fit now, ahead of slice 4's
     protocol. Slice gate 6 says the same of the trims: "They agree with nothing yet; slice 4
     calibrates."
2. **They're reported once (R1),** so the gap has numbers against the handbook before step 4b
   ends:
   - the full-throttle climb at 74 kt at sea level, against 730 fpm (Figure 5-6, page 5-17, as
     ported);
   - the full-throttle level speed and its RPM at 8,000 ft, beside the row of 124 KTAS at 2,700
     RPM (Figure 5-8, page 5-20, as ported);
   - both models.
3. **Where it touches gate 7's own reads:**
   - **The stall entries.** The script ramps the elevator at idle, so no entry depends on the
     throttle. Less drag decelerates more slowly for the same ramp, and each entry's rate is
     recorded.
   - **Height lost.** Less drag accelerates a dive faster. Height lost is recorded and judged,
     but no gate bounds it.
   - **Never-exceed speed.** The one gated speed is the never-exceed speed in the spins'
     pull-outs (G6). If the strips exceed it there, that's a finding for the lead, not a
     reason to tune anything.
4. **It goes on slice 4's calibration list,** beside the trimmed CL_max from the flaps finding.

## 2. What step 4b builds

`crates/vfs-sim/src/strips/gate7.rs`, `#[cfg(test)]`:
- **A scripted pilot.** Phases and laws as in section 4, with every gain and threshold a named
  constant.
- **A recorder.** Each flight's events and summary, and its history at 2 Hz: t, EAS, α, β, φ, θ,
  p, q, r, the turn rate about the local vertical, n_z, altitude, the five commands and the
  warning.
- **The strips** fly through `Harness::tick` from `trim_strips`. **The legacy** flies through
  `dynamics::advance` from `trim_with` on its own derivatives, which is `trim_aircraft` at flaps
  0 (gate H item 9).
- **The gated test and the reported tests,** ignored, run once by hand in release. Each output is
  committed to `m7-strip-runs/` before it's read.

Nothing else changes. The harness stays airborne only, in still air, without systems.

## 3. The flights

**Common to all of them:**
- **Where:** gate H's environment. Sea level ISA, still air, the analytic terrain 10 km below, so
  no flight comes near the ground. The flights head north, at 120 Hz.
- **Airspeed** is equivalent airspeed, EAS = TAS √(ρ/ρ₀). The model has no instrument or
  position error, so EAS stands in for the handbook's KCAS.
- **Mass and CG, declared.** The trainer's only variable mass is its fuel (aircraft.rs: dry
  1,013 kg at the datum, fuel at [−0.12, 0, 0.15] m):

  | loading | fuel | mass | CG from the datum (x, z) |
  | --- | --- | --- | --- |
  | full | 144 kg | 1,157 kg (2,551 lb) | −0.0149 m, +0.0187 m |
  | light | 5 kg | 1,018 kg (2,244 lb) | −0.0006 m, +0.0007 m |

  - The full loading is the handbook's 2,550 lb, the weight of its stall-speed figure.
  - The trainer's CG has no fit to the handbook's arms (m7-calibration.md: no weight-and-balance
    envelope fit). So the comparison with Figure 5-3's "most rearward CG" isn't like for like.
  - The handbook's spin approval conditions (category, weight and CG) aren't in the repo. So
    nothing here claims the spins are flown within them.
- **The start:** trimmed level, wings level, at the start speed below, with the flight's flaps.
  The speed is 1.3 times the handbook's stall speed for the flight's flaps and bank (Figure 5-3,
  as ported), rounded up to 5 kt. All are within the flaps' limit, 85 kt.

  | start speed, kt | bank 0 | bank 30° | bank 45° |
  | --- | --- | --- | --- |
  | flaps 0 | 70 | 75 | 85 |
  | flaps 10 | 65 | 75 | 80 |
  | flaps 30 | 65 | 70 | 75 |

**The list** (each flown on both models):

| id | flight | flaps | bank | loading | count |
| --- | --- | --- | --- | --- | --- |
| S1-S3 | wings-level stall, power off | 0, 10, 30 | 0 | full | 3 |
| B1-B12 | banked stall, power off | 0, 10, 30 | 30° and 45°, left and right | full | 12 |
| W1-W4 | skidded stall (the wing drop): rudder held at +0.5, then −0.5 | 0, 30 | 0, held by aileron | full | 4 |
| P1-P4 | one-turn spin, left and right | 0 | 0 | full, light | 4 |
| P5-P8 | three-turn spin, left and right (reported only) | 0 | 0 | full, light | 4 |

That's 27 flights a model, of which P5 to P8 are reported only. With the harness at about 0.25 ms
a tick, they run in well under a minute.

## 4. The scripted pilot

These are the laws and values proposed. They're shaken down on the legacy alone first (answer 2).
Only these constants may move in the shakedown:
- the gains: the bank hold's 1.5 and 0.3, and the β hold's 3;
- the entry's ramp rate, 0.015 a second;
- the recovery elevator offsets: the stalls' −0.2 and the spins' −0.2;
- the pull-out's gain, 0.1, and its target, 2.5.

Everything else in this section, the events and the gates stay as written. Each change is recorded
with its reason.

- **Throttle:**
  - idle from the entry's start (the handbook's stall speeds are power off);
  - full at a stall's recovery;
  - idle throughout a spin and its recovery.
- **Flaps:** fixed for each flight.
- **Elevator, by phase:**
  - **Settle,** 2 s: the trim's command.
  - **Roll-in,** banked flights only, 6 s: the trim's command, while the bank comes in.
  - **Entry:** a ramp aft from the trim's command at 0.015 a second, to full aft (1.0), then held.
    - Slice gate 6's elevators put this near 1 kt/s for both models: from 70 to 55 kt clean, the
      strips move 0.24 and the legacy 0.22.
    - Each entry's deceleration is recorded.
  - **Recovery, stalls:** at the break, the trim's command less 0.2 (stick forward) for 1 s, then
    the trim's command.
  - **Recovery, spins:** see the spin script below.
- **Aileron:** a bank hold, a = clamp(1.5 (φ_c − φ) − 0.3 p, −1, 1), with φ in radians and p in
  rad/s.
  - φ_c is 0, or the flight's bank. It ramps over the 6 s roll-in.
  - At the break, φ_c goes to 0 (wings level).
  - The aileron is neutral during a spin and its recovery.
- **Rudder:**
  - A β hold, rudder = clamp(3 β, −1, 1), β in radians, with its sign set so the fin's force
    reduces β. The test asserts that sign on the legacy's derivatives before any flight.
  - W1 to W4 hold the stated rudder through the entry, then return to the β hold at the break.
  - A spin's rudder is set by its script.
- **The spin script** (P1 to P8), from S1's entry at flaps 0:
  1. **Pro-spin,** at the break: full rudder in the spin's direction, full aft elevator,
     ailerons neutral, idle.
     - P1 to P4 hold it for one turn or 3 s, whichever is longer. That's 14 CFR 23.221(a)'s
       one-turn spin.
     - P5 to P8 hold it for three turns.
     - A turn is 360° of rotation about the local vertical, the integral of ω's vertical
       component.
     - If the turns aren't reached in 15 s, the pro-spin ends there and the flight records it.
  2. **Recovery,** the first recovery action: rudder full opposite, elevator −0.2 (forward of
     neutral), ailerons neutral, idle.
  3. **When the rotation stops:** rudder to neutral, then the pull-out.
     - The rotation has stopped at the first tick of a 1 s window in which the turn rate about
       the local vertical stays below 15°/s (fix c). The rudder goes to neutral at the window's
       end, when the stop is known.
     - The pull-out is e = clamp(e_trim + 0.1 (2.5 − n_z), −1, 1) until the flight path is level
       (γ ≥ 0), then the trim's command.

**Events, the same for both models:**
- **The warning's onset:** the first tick at which the warning is above 0. For the strips that's
  their warning; for the legacy, its `stall`.
- **The break,** the first of:
  - (a) the nose drops: q below −2°/s for 0.25 s, with the elevator aft of the trim's;
  - (b) a wing drops: |φ − φ_c| above 15° with the warning on;
  - (c) the elevator at full aft for 3 s.

  The break records which one it was. (a) and (c) can't fire while the elevator is at or forward
  of the trim's command (fix a).
  - That covers the first break too, not only the second: at the entry's first tick the
    elevator is at the trim's, so (a) and (c) can't fire until the ramp has moved it aft. It's
    harmless, and it stays (the lead's note, 19:00 UTC).
  - The break is armed from the entry's start. The settle and the roll-in don't arm it.
  - (a) and (c) read the elevator command in effect over the tick just flown.
- **A second break,** after the first (fix a):
  - (a) and (c) as above, so never while the recovery holds the elevator at or forward of the
    trim's;
  - (b) only once it has re-armed: the warning has gone off at least once since the first break.
    So the bank a banked stall's break leaves behind, with φ_c gone to 0, can't fire it.
  - In a stall's recovery the elevator is never aft of the trim's, so there a second break can
    only be (b): the warning goes off, comes back on, and the bank is then more than 15° from
    φ_c.
- **V_stall:** the least EAS from the entry's start to the break, as Figure 5-3's speeds are a
  minimum.
- **Recovered:** once all of these hold:
  - the warning at 0;
  - |φ| below 10°;
  - EAS above 1.2 V_stall;
  - γ ≥ 0.
- **Height lost:** the altitude at the break less the least altitude before "recovered". For
  spins, it runs from the pro-spin's start.

## 5. Gate 7, frozen

On the strips, P5 to P8 excepted:

1. **G1, every flight flies.** Its script runs to its end with no harness error: no strips
   failure (a solve that doesn't converge fails closed under B), no non-finite force and no
   refusal.
2. **G2, every stall breaks, after its warning.** S, B and W each reach a break, and the warning's
   onset comes before it, at a higher EAS. The margin is recorded against the handbook's 5 to 10
   kt. That margin is slice 4's to check, not this gate's.
3. **G3, every stall recovers.** S, B and W each reach "recovered" within 15 s of the break, with
   no second break, as section 4 defines it, before it.
4. **G4, the wing drops toward the skid** (fix b). In W1 and W2 (flaps 0), the bank's largest
   departure from φ_c in the 2 s after the break is on the rudder's side, and at least 10°: right
   rudder, right wing down, and the mirror.
   - The bank hold fights the drop, so a nose drop (a) can fire a moment before the wing passes
     15°. So G4 reads the side, not the break's kind.
   - The kind is recorded.
   - In W3 and W4 (flaps 30), the departure and its side are recorded, not gated.
5. **G5, the one-turn spins spin.** P1 to P4:
   - each rotates in the rudder's direction;
   - each completes its turn within the 15 s;
   - the warning is on from 1 s after the pro-spin's start to its end, so the wing stays stalled.
     A spiral dive with the wing flying isn't a spin.
   - The warning is one station, the left wing at 1.5 m (fix d). In a right spin that's the outer
     wing. It stays as it is: the real airplane's vane is there too, and it's the stricter read for
     right spins.
6. **G6, the spins recover by the rule.** P1 to P4:
   - The rotation stops within one turn of the first recovery action. That's 14 CFR 23.221(a),
     in its 2016 text: "in not more than one additional turn after initiation of the first
     control action for recovery".
   - The turns count from the first recovery action to the tick at which the rotation stopped:
     the first tick of the 1 s window below 15°/s (fix c).
   - EAS stays below the trainer's never-exceed speed, `v_speeds.never_exceed` (83.85 m/s, 163
     kt), through the pull-out to level flight. That's the same rule's "applicable airspeed
     limit".

The trainer's definition has no limit load factor, so n_z is recorded and not gated. The
pull-out holds 2.5 g, and any overshoot is recorded.

## 6. Reported, not gated

- **R1, the drag gap,** both models, by trims alone: no new physics, and no flights.
  - **Climb:** at 74 kt, sea level, the path angle at which the trim's throttle reaches 1, by
    bisection to 0.01°. The rate of climb is V sin γ, against 730 fpm.
  - **Top speed:** at 8,000 ft, level, the speed at which the trim's throttle reaches 1, by
    bisection to 0.1 kt, with its RPM. It's set beside the row of 124 KTAS at 2,700 RPM.
- **R2, each flight's summary:**
  - V_warning, V_stall, and their difference;
  - the break's kind, and the entry's deceleration in kt/s;
  - α's largest value;
  - p, q and r's extrema;
  - height lost, the largest n_z and the largest EAS;
  - the time to recover;
  - for spins: the turns, the steady turn rate, α and the descent rate in the last turn, and the
    turns to recover;
  - for spins, each wing's mean α over its strips in the last pro-spin turn: the plain mean of
    the strips' α_e, from an evaluation at each recorded sample with its own scratch, so a G5
    failure can be read (fix d). The legacy has no strips, so its column is empty.
- **R3, the three-turn spins** (P5 to P8), the same records. 14 CFR 23.221(c)'s one and a half
  additional turns for the acrobatic category is a reference only.
- **R4, the legacy's flights,** the same records. A legacy flight that fails is recorded with its
  error. (The legacy tumbles at idle with the aileron with the spin, legacy-tumble-divergence.md.
  These spins keep the aileron neutral.)
- **R5, the histories** at 2 Hz, in compact fixed-width lines, about 6,500 for 54 flights. They're
  one file per flight group if a file would pass about 1 MB (answer 5).

## 7. The plausibility write-up

Written after the run, in the as-run, against these references, fixed now:
1. **Figure 5-3's stall speeds** by bank and flaps (as ported): V_stall against each, and the
   banked speeds' ratios to the wings-level ones against 1/√cos φ.
2. **The horn,** 5 to 10 kt above the stall (page 4-30, as ported).
3. **The flaps finding's prediction,** written before this run. The strips' trimmed CL_max (1.4405,
   1.4854 and 1.5540) gives 1 g stall speeds at 1,157 kg of about 55, 54 and 53 kt EAS at flaps
   0, 10 and 30, against the handbook's 53, 50 and 48.
   - So the strips should stall about 2, 4 and 5 kt faster than the handbook.
   - A dynamic entry at 1 kt/s, and this loading's CG, move that a little.
4. **14 CFR 23.221,** 2016 edition: the one-turn rule and the airspeed limit as quoted in G6.
5. **The legacy's same flights,** side by side.
6. **The textbook's qualitative behavior:**
   - the nose drops at a wings-level stall;
   - a skidded stall drops the wing on the rudder's side;
   - a spin autorotates with its inner wing more deeply stalled, and stops with opposite rudder
     and the stick forward.
7. **The handbook's own stall and spin text** (Section 4), if the user supplies its pages before
   the run (question 3). The repo holds only the ported numbers.

Antigravity reviews the write-up. The user flies the strips at step 7, through the app.

## 8. The order

1. This plan, read by the lead, with the answers below folded in.
2. **The pilot's shakedown on the legacy alone,** its output committed. The strips don't fly in
   it. Only section 4's named constants may move, each change recorded with its reason. If the
   legacy can't spin with neutral ailerons, or tumbles, that's recorded and the spin script stays
   as it is.
3. **The gates as tests, with the pilot and the recorder,** in one commit before any strips
   flight. Here the pilot is part of the gate, so there's no separate code commit. Then a hold
   until the lead has read it.
4. **The one run:** gate 7 and R1 to R5, each output committed before it's read, then a full
   verify.
5. **The as-run** with the plausibility write-up.
6. Antigravity's review.

If the handbook's Section 4 pages arrive before the run, they're quoted into this note in their
own commit before it runs (answer 3).

## Questions for the lead

1. **The drag gap:** reported (R1) and on slice 4's list, as proposed? Or a loose gated bound on
   climb or top speed? I'd keep it reported, for the reason in section 1.
2. **The pilot's gains:** shake them down on the legacy alone, then freeze them before the strips
   fly? Or freeze section 4's values untried?
   - The risk in freezing untried is a gate failing on the pilot rather than the model.
   - A shakedown on the legacy can't be shaped by the strips' results.
3. **The handbook's Section 4:** ask the user for its stall and spin pages, quoted into this note
   before the run? Or judge without them?
4. **The thresholds:**
   - G3's 15 s, and the break's 15° bank and −2°/s pitch rate;
   - the 15°/s for "stopped";
   - the 0.5 rudder for the skid.
   - Each is a choice, not a source, and should be fixed before any flight.
5. **The histories at 2 Hz** in the committed run file, about 6,500 lines? Or summaries only,
   with the histories in scratch? The write-up reads them, so I'd commit them.
6. **The spins at both loadings,** as proposed? The handbook's spin conditions aren't in the
   repo, and the trainer can't reach a lighter mass than 1,013 kg.

## Answers (15 December)

The lead answered at 18:57 UTC.

1. **The drag gap:** reported as R1 and put on slice 4's list, as proposed. There's no gated bound
   on climb or top speed.
2. **The pilot:** shaken down on the legacy alone first. Only section 4's named constants may
   move: the gains, the ramp rate, the recovery elevator offsets, and the pull-out's gain and
   target. The events, the thresholds and the gates may not. Each change is recorded with its
   reason. If the legacy can't spin with neutral ailerons, or tumbles, that's recorded, and the
   spin script isn't reshaped.
3. **The handbook's Section 4:** not waited for. The lead will ask the user for it, as optional.
   If pages arrive before the run, they're quoted into this note in their own commit before it
   runs.
4. **The thresholds:** kept as proposed (15 s, 15°, −2°/s, 15°/s, rudder 0.5), with the fixes
   below.
5. **The histories:** committed, in compact fixed-width lines, with one file per flight group if
   a file would pass about 1 MB.
6. **The spins at both loadings:** yes.

The fixes, folded into sections 4 to 6:

- **a. The second break** wasn't defined, and as written it would fail every banked stall: at a
  45° break φ_c goes to 0 while φ is still near 45° with the warning on. Now (b) re-arms only once
  the warning has gone off after the first break, and (a) and (c) can't fire while the elevator is
  at or forward of the trim's (section 4, events).
- **b. G4** reads the side, not the kind: the bank's largest departure from φ_c in the 2 s after
  the break is on the rudder's side and at least 10°. The kind is recorded (section 5).
- **c. G6's counting:** the rotation stops at the first tick of the 1 s window below 15°/s, and
  the turns count from the first recovery action to that tick (sections 4 and 5).
- **d. G5's warning** is one station, the left wing at 1.5 m, so in a right spin it's the outer
  wing. It stays, and the gate says so. R2 adds each wing's mean α over its strips in the last
  pro-spin turn (sections 5 and 6).

## The shakedown (15 December)

The pilot flew all 27 flights on the legacy alone, with section 4's constants as written, in
run 39 (`m7-strip-runs/39-step4b-shakedown-1-legacy.txt`, committed before it was read). The
strips didn't fly. Before any flight, the test asserted on the legacy's derivatives at S1's trim
that aft elevator pitches the nose up, right aileron rolls right, a sideslip from the right yaws
the nose right, and the β hold's rudder yaws the same way.

**No constant moved.** Nothing in the run fails, or comes near failing, a gate on the pilot's
account. What each part of the pilot did:

- **The stalls** (S, B and W), all 19:
  - Each breaks after its warning, 5.2 to 10.4 kt above V_stall. S1, S2 and every B break by a
    wing drop (b); S3 and every W by a nose drop (a).
  - Each recovers 5.9 to 7.5 s after the break, with no second break before it.
  - W1 and W2's banks depart +32.0° and −35.9° in the 2 s after the break, on the rudder's side.
    W3 and W4's depart +22.1° and −30.0°, the same way.
  - Height lost is 55 to 127 m, and EAS peaks at 88 to 123 kt in the recovery's dive.
- **The ramp,** 0.015 a second, decelerates the entries at 0.36 to 0.57 kt/s, not the "near 1
  kt/s" section 4 estimated. The phugoid holds the speed in steps: S1 loses 5.5 kt in its first
  6.5 s, holds 64 kt for 4 s, loses 8.6 kt in 10 s, then holds 55 kt for 8 s. Kept: no gate
  reads the rate, each flight records it, and a faster ramp would make the entry more dynamic,
  not the stall better measured.
- **The stall recovery,** −0.2 for 1 s, pitches the nose down hard (B3 to −33°), and the trim's
  elevator at full throttle then zooms in the phugoid: S1 reaches +42° pitch and its warning is
  back on by 48.5 s, 8.5 s after "recovered". That's after the gated window, so it's kept.
- **The right spins** (P2, P4, P6, P8) spin the rudder's way and stop 0.17 to 0.41 turns after
  the first recovery action.
  - P2 and P4 make their turn in 5.7 and 5.4 s, with the warning held. Their pull-outs peak at
    151.1 and 135.7 kt EAS, below 163 kt.
  - The pull-out settles near 3 g, not 2.5: at the dive's speed the proportional law's
    equilibrium sits below the trim's elevator. n_z peaks at 2.9 to 3.7.
  - The legacy's spin is slow: P6 makes 2.77 turns in the 15 s cap, at 75°/s in its last turn.
- **The left spins** (P1, P3, P5, P7) rotate right, against the rudder. That's the legacy, not
  a constant:
  - The legacy's wings-level break drops the right wing: at 33.5 s in P1, φ is +16° and p
    +39°/s when the pro-spin's full left rudder goes in.
  - With full aft elevator and neutral ailerons, the right roll's autorotation wins: p about
    +195°/s, r about +77°/s, α about 20° and a turn rate of +172°/s. That's a rolling dive to
    163.3 kt EAS, not a spin to the left, and the 15 s cap ends it at −7.2 turns.
  - As the lead ruled, it's recorded and the spin script stays. No gain in section 4 acts on it:
    the pro-spin's inputs are full deflections.
  - What it means for the strips: if their break also drops a wing before the pro-spin's rudder
    goes in, a spin against that wing reads the same way in G5. The script applies the rudder
    at the break, as frozen, so G5 reads whether the strips' rudder can overcome that wing.

**Gate 7's items on the legacy,** reported, not gated: G1 to G4 pass for every flight. G5 fails
P1 and P3 (they rotate against the rudder), and G6 fails P1 (EAS reaches 163.3 kt). P2 and P4
pass G5 and G6.

**The pilot's code** is in the gates commit, `ab23b7a`. Run 39's header names the uncommitted
file's SHA-256. Run 40 (`40-step4b-shakedown-at-gates-commit-legacy.txt`) reruns the
shakedown's test at `ab23b7a` and compares its output with run 39's inside the recorded command:
the constants line and all 3,457 lines from "signs:" to the last history line are identical
(the lead's note, 22:56 UTC). Run 40 is the same test at the same commit as R4, so it stands as
R4's output, and the one run is gate 7 and R1.

## As run (15 December)

**Gate 7 failed.** It ran once, in release, at `cc5c953` (run 41,
`m7-strip-runs/41-step4b-gate-7-strips-release.txt`). R1 ran after it (run 42,
`42-step4b-r1-drag-gap-release.txt`). Both outputs were committed in `f99d014` before they were
read. Run 40 stands as R4 (above). R2, R3 and R5 are run 41's summaries and histories.

- The crates at `cc5c953` and `f99d014` are byte-identical to `ab23b7a`'s, whose full verify
  passed (80 test binaries, 1,169 passed, 0 failed, 59 ignored). The full verify on `f99d014`
  passed the same way, at 23:26 UTC.
- No gate, pilot constant or input has changed since the result.

| item | passes | fails |
| --- | --- | --- |
| G1, every flight flies | all 23 gated flights | none |
| G2, every stall breaks after its warning | S1–S3, B1–B12 | W1–W4 |
| G3, every stall recovers | S1–S3, B1–B12, W4 | W1–W3 |
| G4, the wing drops toward the skid | none | W1, W2 |
| G5, the one-turn spins spin | P2, P3 | P1, P4 |
| G6, the spins recover by the rule | none | P1–P4 |

That's 15 failing items. Each has one of three readings below. None is a solver failure: every
flight flew its script to the end.

### The skids (W1 to W4) never reach a stall

The nose-drop break (a) fires on the skid's own pitch, 1.3 to 1.5 s into the entry:
- The half rudder skids the strips to |β| 9° to 13° and yaws them at 12 to 13°/s. In the same
  second the nose pitches down with the elevator just aft of the trim's (W3: −0.144 against
  −0.167). The per-tick check saw q below −2°/s for 0.25 s; the 2 Hz record shows −1.5 to
  −2.4°/s. That's (a)'s condition.
- It fires at 3.32 to 3.52 s, at 63.5 to 69.0 kt EAS, with α 2.6° to 6.6° and the warning off. So
  V_stall is the break's own speed: 14.8 to 14.9 kt above S1's (W1, W2) and 11.6 to 11.7 kt above
  S3's (W3, W4).
- **G2** fails because no warning came before the break. W1, W3 and W4 have no onset at all.
  W2's comes 14.5 s after the break, at 48.3 kt, in the recovery's zoom.
- **G3** fails in W1 to W3 because "recovered" needs EAS above 1.2 × V_stall, and V_stall is that
  high break speed. W1 and W2 need 82.8 and 82.6 kt and peak at 81.0 and 81.2. W3 needs 76.31
  and peaks at 76.30. W4 needs 76.24, reaches 76.46, and recovers 4.64 s after the break.
- **G4** fails in W1 and W2. The bank departs +5.0° and −5.8°, on the rudder's side but under
  10°. W3 and W4 depart +5.3° and −6.2° (recorded, not gated). These departures follow a false
  break, so they say nothing about a stalled wing.
- **The legacy** (run 40) skids to |β| 13° too, and its nose drops a little, but q stays at
  −1.2°/s or above in the entry's first 2 s. So it reaches a real stall: (a) at 48 to 54 kt,
  the warning on 7.4 to 10.4 kt before, and the wing drops 22° to 36° toward the rudder.
- **What's left open:** whether the strips drop the wing toward the skid at a skidded stall. No W
  flight got there. The record shows the strips' nose-down pitch in the skid, but not its cause.

### The spins with the break's wing (P2, P3) stop, but the stop isn't read

- **G5 passes.** One turn takes 4.59 s (P2) and 4.72 s (P3), with the warning held. The inner
  wing is stalled more deeply: in the last turn P2's right wing averages α 32.9° and its left
  14.7°; P3's left 29.2° and its right 13.2°. The last turn runs at +81.0 and −76.7°/s, α 25.0°
  and 22.4°, descending at 21.5 and 22.1 m/s.
- **The spin stops within about a second of the recovery action.**
  - P2: the turn rate falls from +133°/s 0.46 s after the action to +12°/s 0.96 s after it. α
    goes from 26° to −3.7°, and the warning goes off.
  - P3: −158°/s to −26°/s at 0.76 s, then −4°/s. α goes to −2.2°.
  - Integrated from the 2 Hz record, that's about 0.25 to 0.3 turns. That's an estimate, not the
    gate's count.
- **Then the held anti-spin rudder rolls the airplane the other way** in the near-vertical dive:
  - β settles at ±18.4°, θ at −80° to −89°, and p at 20 to 45°/s against the spin's direction.
  - It's roll, not yaw: from 5 s after the action to the cap, r stays within 5°/s and α at
    −1.8° to −2.3°.
  - Read about the vertical, as frozen, that roll is a rotation above 15°/s. So the 1 s window
    never completes, the rudder is never neutralized, and the elevator stays at −0.2.
  - The 20 s cap ends the dive at 278.3 and 265.1 kt EAS, past the 163 kt never-exceed speed.
    **G6** fails on both.
- **The legacy's P2 and P4** stop 0.19 and 0.39 turns after the action and pull out. With the
  same rudder held, its rotation stays under 15°/s for the 1 s window, so the stop is read and
  the rudder goes neutral.

### The spins against the break's wing (P1, P4) roll the other way

- **The wing drop.** The wings-level break (b) drops the right wing at full fuel and the left at
  light fuel. The pro-spin's rudder goes in at the break, as frozen: P1's left rudder against a
  right wing, and P4's right rudder against a left wing.
- **The drop wins.** With full aft elevator and neutral ailerons, the result is a rolling spiral
  dive, as in the legacy's P1 and P3:
  - P1 makes −4.689 turns in the 15 s cap, at +112.6°/s in the last turn. P4 makes −4.255, at
    −102.2°/s.
  - α holds 18° to 20°, with the inner wing deeper (P1: right 23.5°, left 12.5°).
  - The descent reaches 47 m/s and EAS 138 to 141 kt.
- **G5** fails on direction. The warning is held throughout.
- **G6** fails the same way as in P2 and P3:
  - Within about half a second of the recovery action, α falls from 19.6° to −1.2° (P1) and
    from 18.6° to 0.1° (P4), and the warning goes off.
  - The recovery's rudder is the pro-spin rudder reversed, which here is with the rotation. Held
    in the dive, it keeps a roll of mostly 20 to 45°/s the same way.
  - The dive runs on to the 20 s cap at 288.5 and 274.8 kt. (The legacy's P1 and P3, with the
    same rudder, stop.)
- **The legacy** drops the right wing at both loadings. So its P1 and P3 fail G5 the same way,
  and its P2 and P4 pass. In both models, a spin the script commands against the break's wing
  drop is lost to the drop. The strips differ only in which wing drops at light fuel.

### The three-turn spins (R3)

- **P6 and P7** (with the break's wing) make three turns in 8.66 and 8.76 s. The spin quickens:
  the first turn takes about 4.6 s, the next two about 4.1 s.
  - Last turn: +192.0 and −186.8°/s, α 28.3° and 28.9°, descending at 44.7 and 42.2 m/s.
  - Inner wings 37.9° and 38.9°, outer wings 15.7° and 16.0°.
  - They stop and then roll on the held rudder, the same way as P2 and P3, to 279.3 and 265.1 kt.
- **P5 and P8** run to the cap as P1 and P4 do, with the same records.
- 14 CFR 23.221(c)'s one and a half additional turns isn't read, since no recovery was counted.
- The legacy's P6 makes 2.77 turns in the cap at 74.7°/s in its last turn. Its P8 makes three in
  11.8 s at 118.9°/s.

### The stalls that passed (S, B), side by side

Flaps in degrees, bank in degrees (negative is left). V_stall is the lowest EAS before the break,
in kt; "margin" is V_warning − V_stall.

| flight | flaps, bank | V_stall strips / legacy | margin strips / legacy | entry kt/s strips / legacy | recovery s strips / legacy | height lost m strips / legacy |
| --- | --- | --- | --- | --- | --- | --- |
| S1 | 0, 0 | 54.02 / 53.65 | 9.11 / 10.18 | 0.32 / 0.52 | 5.92 / 6.48 | 48.8 / 64.5 |
| S2 | 10, 0 | 52.95 / 51.96 | 8.54 / 8.24 | 0.19 / 0.45 | 5.03 / 5.93 | 34.7 / 54.7 |
| S3 | 30, 0 | 51.94 / 48.11 | 7.49 / 7.46 | 0.20 / 0.54 | 5.54 / 6.81 | 42.0 / 66.0 |
| B1 | 0, −30 | 60.20 / 58.22 | 4.68 / 9.49 | 0.33 / 0.53 | 5.94 / 6.77 | 56.4 / 81.7 |
| B2 | 0, +30 | 60.29 / 58.21 | 3.58 / 9.25 | 0.32 / 0.52 | 5.91 / 6.73 | 54.9 / 81.8 |
| B3 | 0, −45 | 67.60 / 64.97 | 3.10 / 5.18 | 0.35 / 0.48 | 6.80 / 7.53 | 84.5 / 127.3 |
| B4 | 0, +45 | 67.75 / 65.12 | 6.13 / 5.18 | 0.34 / 0.47 | 6.77 / 7.49 | 83.5 / 125.7 |
| B5 | 10, −30 | 58.89 / 56.60 | 5.16 / 8.53 | 0.37 / 0.52 | 6.44 / 6.96 | 61.4 / 92.4 |
| B6 | 10, +30 | 58.95 / 56.69 | 4.17 / 8.22 | 0.36 / 0.50 | 6.42 / 6.91 | 60.9 / 91.3 |
| B7 | 10, −45 | 66.06 / 63.72 | 2.14 / 5.43 | 0.29 / 0.41 | 6.39 / 7.05 | 77.4 / 111.8 |
| B8 | 10, +45 | 66.20 / 63.94 | 3.13 / 5.31 | 0.29 / 0.40 | 6.36 / 7.02 | 76.6 / 110.4 |
| B9 | 30, −30 | 57.12 / 53.94 | 6.14 / 9.09 | 0.23 / 0.46 | 5.72 / 6.78 | 56.7 / 87.9 |
| B10 | 30, +30 | 57.18 / 54.02 | 5.24 / 8.92 | 0.22 / 0.44 | 5.70 / 6.75 | 56.4 / 86.9 |
| B11 | 30, −45 | 64.24 / 60.66 | 3.13 / 6.89 | 0.14 / 0.38 | 5.66 / 6.91 | 76.0 / 110.1 |
| B12 | 30, +45 | 64.40 / 60.80 | 3.37 / 6.82 | 0.13 / 0.36 | 5.64 / 6.88 | 75.8 / 109.7 |

- Every strips S and B stall breaks by the wing (b). The legacy's do too, except S3, which breaks
  by the nose (a).
- The recoveries' EAS peaks are 83.4 to 116.5 kt (legacy 87.8 to 123.5), and n_z peaks are 1.55
  to 1.84 (legacy 1.62 to 1.83).

### The plausibility write-up

Against section 7's references, in its order.

**1. Figure 5-3, wings level.**
- The strips stall at 54.0, 53.0 and 51.9 kt EAS at flaps 0, 10 and 30, against the handbook's
  53, 50 and 48. That's +1.0, +3.0 and +3.9 kt.
- The flaps finding predicted about 55, 54 and 53 (+2, +4, +5). The strips come in about 1 kt
  under the prediction at each setting.
- The entry is what moves them. The S flights break at n_z 0.93 to 0.97 (the 2 s mean before the
  break, from the 2 Hz record), since the entry descends as it slows. Scaled by √n_z to 1 g,
  they're about 56.0, 54.2 and 52.7 kt: within about 1 kt of the prediction. That correction is
  rough, since the 2 s mean and the lowest EAS aren't the same instant.
- The entries are slower than section 4's "near 1 kt/s": 0.19 to 0.32 kt/s on the strips.
- The legacy stalls at 53.7, 52.0 and 48.1 kt.

**2. Figure 5-3, banked.** The handbook's banked speeds are its wings-level ones times 1/√cos φ,
rounded, so reading the ratios against 1/√cos φ is the same comparison.

| flaps | 30°: strips | 30°: legacy | 45°: strips | 45°: legacy |
| --- | --- | --- | --- | --- |
| 0 | 1.114, 1.116 | 1.085, 1.085 | 1.251, 1.254 | 1.211, 1.214 |
| 10 | 1.112, 1.113 | 1.089, 1.091 | 1.248, 1.250 | 1.226, 1.231 |
| 30 | 1.100, 1.101 | 1.121, 1.123 | 1.237, 1.240 | 1.261, 1.264 |
| 1/√cos φ | 1.0746 | | 1.1892 | |

- Both models are above 1/√cos φ_c because the bank hold doesn't hold φ_c in the slow entry.
  - In the last 2 s before the break, the bank averages 38° to 42° on the strips and 36° to 40°
    on the legacy in the 30° flights, and 52° to 56° and 51° to 53° in the 45° ones.
  - The hold is proportional (K_PHI 1.5, K_P 0.3). Its aileron against the overbank, 0.30 to
    0.45 at the break, isn't enough as the speed falls.
- So the load factor at the break is the bank's, not φ_c's. The strips' n_z averages 1.21 to 1.26
  (30°) and 1.53 to 1.65 (45°) there.
- That's the pilot's law, not the airframe. The strips' banked ratios lie between 1/√cos φ_c and
  √(n_z / n_z,level) at the break: 1.100 to 1.116 against 1.126 to 1.162 at 30°, and 1.237 to
  1.254 against 1.268 to 1.324 at 45°.
- Figure 5-3's banked rows aren't a fair test of these flights as flown.

**3. The horn, 5 to 10 kt above the stall.**
- Strips S1 to S3: 9.1, 8.5 and 7.5 kt, inside the range.
- Strips B1 to B12: 2.1 to 6.1 kt, with 8 of the 12 under 5.
- The legacy: 7.5 to 10.2 kt (S), 5.2 to 9.5 kt (B).
- **Against the entry's rate,** the margin doesn't follow it:
  - B11 and B12, the slowest entries (0.14 and 0.13 kt/s), have 3.1 and 3.4 kt. B9 and B10, at
    0.23 and 0.22 kt/s, have 6.1 and 5.2.
  - The left and right flights of a pair, at rates within 0.02 kt/s, differ by up to 3.0 kt (B3
    and B4).
  - The onset comes early: 34 to 44 s before the break in S, and 22 to 32 s in B. The EAS doesn't
    fall steadily over that span; B3's is higher at the break (71.8 kt) than at the onset (70.7).
    So the margin reads where in the entry's phugoid the vane first reads, more than the rate.
- **The onsets' phases:** none came before the entry. Every S, B and P onset came in the entry
  (phase e). W1, W3 and W4 have none, and W2's came in the recovery, after the break.
- The margin is slice 4's to check, as G2 says.

**4. 14 CFR 23.221 (2016).**
- No strips spin met the one-turn rule by the gate's count. In all four one-turn spins the
  stall ended within about a second of the recovery action (in P2 and P3, about a quarter turn
  by the 2 Hz record), but the stop as frozen was never read (above).
- All four one-turn spins passed the airspeed limit, in dives the script never pulled out of.

**5. The legacy, side by side.** It's in the table above and in the readings. In short:
- The legacy stalls 0.4 to 3.8 kt slower than the strips.
- It decelerates faster in the entry (the drag gap, item 8 below) and loses more height in the
  recovery.
- It reaches a real skidded stall, where the strips don't.
- It stops every spin within 0.41 turns, P1 and P3 included, and pulls out below 163 kt except
  in P1 and P5 (163.3 kt).

**6. The textbook's qualitative behavior.**
- **The nose drops at a wings-level stall.** The strips' wings-level stalls break by the wing
  first. In S1 the bank goes from +4° to +17° in 0.5 s, while q is still −0.5 to −0.8°/s. In the
  legacy, S3 breaks by the nose and S1 and S2 by the wing.
- **A skidded stall drops the wing on the rudder's side.** Not reached on the strips (the W
  reading above). The legacy does it.
- **A spin autorotates with its inner wing more deeply stalled.** Yes, in every strips spin,
  P1 and P4 included: inner 21.7° to 38.9°, outer 12.1° to 16.0°.
- **A spin stops with opposite rudder and the stick forward.** Yes: the stall ends within about
  a second, where the rudder was opposite the rotation (P2, P3, P6, P7). In P1 and P4 the
  script's "opposite" rudder was opposite the commanded direction, so it was with the rotation
  and the textbook's recovery wasn't flown. The stick forward ended the stall there too, within
  about half a second. In every one, the rudder held afterward rolls the dive on (the readings
  above).

**7. The handbook's Section 4 text** wasn't supplied, so it isn't read.

**8. The drag gap (R1, run 42).**

| | climb at 74 KCAS, sea level | top speed at 8,000 ft |
| --- | --- | --- |
| strips | γ 7.02°, 916 fpm, 2,467 RPM | 132.1 KCAS, 148.7 KTAS at 2,896 RPM |
| legacy | γ 5.83°, 761 fpm, 2,467 RPM | 110.7 KCAS, 124.7 KTAS at 2,694 RPM |
| handbook | 730 fpm | 124 KTAS at 2,700 RPM |

- The strips climb 25% faster than the handbook's row and the legacy 4% faster. Both are at full
  throttle and the same RPM, since the propeller is the legacy's.
- At 8,000 ft the strips are 24.7 kt faster than the row, and the propeller turns 196 RPM past
  2,700. That's the drag gap section 1 read up front.
- It touches gate 7's reads as section 1 said it would:
  - The strips' entries decelerate at 0.13 to 0.37 kt/s, against the legacy's 0.36 to 0.57.
  - The spins' dives reached 265 to 289 kt in the 20 s cap. The legacy pulled out, so its 136 to
    163 kt isn't a comparison.
- It goes on slice 4's list, beside the trimmed CL_max, as planned.

**n_z against +3.8** (14 CFR 23.337(a), 2016, the normal category's limit maneuvering load
factor; a reference only, not a gate).
- The strips' stalls peak at 1.33 to 1.84.
- **P2, P3, P6 and P7** peak at 3.06 to 3.28, at the end of the 20 s dive at 265 to 279 kt with
  the elevator held at −0.2. That's the airframe's lift at that elevator's α and that dynamic
  pressure, under +3.8.
- **P1 and P4 (and P5, P8)** peak at 5.33 and 6.39, over +3.8. That's the pilot's script, not the
  pull-out law, which no strips spin reached.
  - Through the last seconds of the capped pro-spin, the full aft elevator is held while the
    spiral dive passes 138 kt. The 2 Hz record shows n_z climbing to 4.8 and 5.4.
  - The peaks fall in the half second spanning the first recovery action, as the elevator and
    rudder reverse. The 2 Hz record doesn't resolve them further.
- **The legacy's** highest are P3's 4.43 and P1's 3.98, near or over +3.8. Those flights did pull
  out. The 2 Hz record shows its n_z above 3.5 from the last seconds of the pro-spin through the
  pull-out and the level phase, at 115 to 154 kt. The shakedown read why the pull-out law
  settles near 3 g at the dive's speed. Its other spins peak at 2.87 to 3.67.

### Model or script

Where each failure comes from, as the records show it. This is diagnosis only; where each one
goes is for the lead and the user.

1. **The skids** (G2, G3 and G4 in W1 to W4).
   - **The model.** Both models pitch down in the skid, with the same half-rudder step and the
     same sideslip. From the entry's start at 2.0 s to 3.0 s, W1's θ falls 0.63° on the strips
     and 0.83° on the legacy, and n_z falls to 0.95 in each.
   - The strips' pitch-down starts later and runs steeper: q is −0.2 and −1.7°/s at 2.5 and
     3.0 s, against the legacy's −0.9 and −1.2. The per-tick check saw the strips' q pass
     −2°/s for 0.25 s before the break at 3.32 s. The legacy's turns back (−0.6°/s at 3.5 s).
   - Across W1 to W4 the 2 Hz record shows −1.5 to −2.4°/s on the strips before the break, and
     −1.2 to 0.0 on the legacy.
   - **The script.** (a) reads q below −2°/s for 0.25 s, with the elevator aft of the trim's, as
     a break. The strips' pitch-down just crosses that line, with the elevator 0.007 to 0.015
     aft of the trim's and the warning off. "Recovered" is then measured against that break's
     speed.
   - The mechanism of the strips' pitch-down in sideslip isn't read from the histories. The
     exploration below reads it.
2. **The stop** (G6 in P1 to P4).
   - **The model.** In all four, the wing unstalls within about a second of the recovery
     action. Then the strips hold a steady roll in the dive with the full rudder held. From 5 s
     after the action to the cap, p is 24 to 46°/s, r within 5°/s, β ±17.5° to 18.8° and α
     −1.8° to −2.3°. The legacy, with the same rudder, stays under 15°/s.
   - p b/2V holds at 0.030 to 0.034 while EAS rises from 158 to 289 kt (P1 to P4, P6, P7): a
     steady roll at a fixed helix angle. At that rate the roll changes the tips' α by only about
     ±1.9°. With α at −2°, no strip should be near its stall, so the roll damping should be the
     unstalled wing's, which is stabilizing, and the roll is held by the sideslip's and the
     rudder's rolling moment. That's a reading of the histories; the exploration below reads
     the moments directly.
   - **The script.** The stop reads the rotation about the vertical, and the anti-spin rudder
     stays in until the stop. In a near-vertical dive, roll is rotation about the vertical.
3. **The direction** (G5 in P1 and P4).
   - **The model.** The wings-level break drops a wing. On the strips it's the right wing at full
     fuel and the left at light fuel. On the legacy it's the right wing at both.
   - **The script.** The pro-spin rudder goes in at the break, when the wing has already passed
     15°, with neutral ailerons and full aft elevator. In both models the drop's roll wins.
4. **The banked ratios** (Figure 5-3, not gated). The script: the bank hold's overbank (item 2
   of the write-up).
5. **n_z over +3.8** (not gated). The script: full aft elevator held through the capped spiral
   past 138 kt.
6. **The drag gap** (R1, not gated). The model: slice 4's calibration list.

## Exploration after the as-run (15 December)

**Exploration, not a gate.** Nothing here changes gate 7's verdict, its events or its pilot. The
lead asked for (a), (b) and the break against the rudder after reading runs 41 and 42. (c)
followed from (a)'s result, so the break against the rudder (the lead's "(c)") is (d) here. Each
is an ignored test in `strips/explore7.rs`, committed before it ran (`a6a803f`, then `e041761`
for (c) and `b76799c` for (d)), run once in release, and its output committed before it was read
(`cec7bd3`, `1025405`, `625cfbf`):
- `m7-strip-runs/43-step4b-exploration-a-pitch-in-sideslip-release.txt`;
- `44-step4b-exploration-b-roll-in-the-dive-release.txt`;
- `45-step4b-exploration-c-fin-in-sideslip-release.txt`;
- `46-step4b-exploration-d-break-against-the-rudder-release.txt`.

(a) to (c) are static evaluations. (d) also flies S1's entry again, and 2 s on from the break.

### (a) and (c): the skids' pitch-down is the strips' fin

At W1's trim, each model at its own trim, β is swept from 0 to −15° with nothing else changed.
The strips' tail reads the trim's lagged downwash. C_m is about the CG, nose up positive.

| β | strips C_m | wing | tail | fin | body | legacy C_m | legacy fin |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 0.0000 | +0.0120 | −0.0133 | +0.0011 | +0.0002 | 0.0000 | +0.0009 |
| −5 | −0.0024 | +0.0119 | −0.0127 | −0.0018 | +0.0002 | +0.0011 | +0.0018 |
| −10 | −0.0094 | +0.0116 | −0.0109 | −0.0103 | +0.0002 | +0.0044 | +0.0045 |
| −15 | −0.0205 | +0.0111 | −0.0080 | −0.0238 | +0.0002 | +0.0099 | +0.0091 |

- **The strips pitch nose-down in sideslip, and the fin does it.** At −15°, the fin moves C_m by
  −0.0249. The tail moves it +0.0053 the other way, since its up-load falls from 68.5 to 44.0 N.
  The wing moves it −0.0009, and the body element and the rest don't move it.
- **The wing does lose lift in sideslip,** 3.0% at −10° and 6.6% at −15° (about cos²β), where the
  legacy's doesn't. But that barely moves the pitching moment.
- **The downwash isn't it.** With this evaluation's own (instant) downwash in place of the
  trim's lagged one, the tail's downwash falls only from 2.100 to 2.033 m/s at −15°. That makes
  the total −0.0242 instead of −0.0205: a little more nose-down, not less.
- **The legacy pitches nose-up in sideslip,** +0.0099 at −15°, almost all of it its fin's
  (+0.0082), from the fin's drag acting above the CG.
- **With the skid's rudder (+0.5)** the step itself is nose-up at β 0: +0.0040 on the strips and
  +0.0028 on the legacy. As β builds, the strips go to −0.0003 at −10° and −0.0053 at −12.5°
  (−0.0079 with the instant downwash). The legacy stays at +0.0004 to +0.0016. So between the
  step and β −12.5°, the strips' C_m falls by 0.009 to 0.012, and the legacy's by 0.001.

**Within the fin** (run 45, rudder 0, β −15°):
- The fin's strips are swept 29.4° aft: the span axis is (−0.491, 0, −0.871).
- Their lift is perpendicular to the local flow and to that span axis. In sideslip it isn't only
  sideways: at −15° it's +159 N forward and 90 N up, beside its 1,092 N side force. That forward
  part is the lift's tilt with the flow from the side, and the sweep turns some of it upward:
  L_z = −tan 29.4° × L_x.
- Of the fin's C_m of −0.0238, the forward force above the CG gives −0.0064, and the up-force at
  the tail's 3.7 to 4.4 m arm gives −0.0175. The fin's drag gives back a little.
- The legacy builds its fin's force in body axes: the side force along y, the drag along −x. So
  it has neither the forward nor the upward part.
- With the skid's rudder, the fin's side force crosses zero near β −8°, and the nose-down part
  grows past it: −0.0073 at −12.5°.

**So the skids' first reading is the model's.** The strips' swept fin, with its lift
perpendicular to the flow and the swept span axis, pitches the nose down in sideslip, roughly
as β². That's enough, against the entry's 0.015-a-second ramp, to take q past −2°/s 1.3 s into
the skid. The wing, the tail's α in sideslip and the downwash aren't it. Whether that force is
right in size for this airplane's fin isn't read here.

### (b): the dives roll on the dihedral effect, against normal damping

P2's recovery dive at 70.0 s, rebuilt level at sea level with TAS = EAS (270.7 kt), α −2.03°,
β +18.36°, the rudder −1 and the elevator −0.2. The windmilling RPM wasn't bracketed, so the
trim's 1,659 RPM stands; that touches only the propwash. C_l and C_n are per q S b, right roll and
nose right positive.

- **The rebuilt state is the strips' equilibrium.** At the recorded rates, C_l is −0.0009, C_n
  +0.0000 and C_m +0.0003. The full rudder holds β where the yaw balances, and the roll balances
  at p b/2V −0.030.
- **The damping is normal.** C_l against p b/2V, from −0.055 to +0.010, has a slope of −0.585
  on the strips and −0.572 on the legacy. Both are stabilizing, and nearly the same. With α at
  −2°, nothing is near a stall. It's not an autorotation.
- **What drives the roll is the dihedral effect.** At p 0, with β +18.36° and the full rudder:

  | | C_l | wing | tail | fin | body element |
  | --- | --- | --- | --- | --- | --- |
  | strips | −0.0187 | −0.0079 | +0.0001 | −0.0019 | −0.0091 |
  | legacy | −0.0009 | +0.0000 | 0 | −0.0009 | 0 |

  - The strips' roll balances that moment at p b/2V = −0.0187 / 0.585 = −0.032. That's the
    histories' 0.030 to 0.034.
  - The legacy's would balance at −0.0015, about 2°/s at this speed, under the stop's 15°/s.
- **With the rudder neutral,** C_l_β is about −0.075 per rad on the strips: the wing −0.025, the
  body element's wing-height term −0.028, the fin −0.022. On the legacy it's −0.024, all the
  fin's: its wings have no rolling moment from sideslip. C_n_β is about +0.11 per rad in both,
  and the full rudder's C_n at β 0 is −0.037 (strips) and −0.033 (legacy), so both hold a
  similar β under full rudder.

**So the stop's reading is the script's, on a model difference.** Held full anti-spin rudder in
the dive keeps β near 18°. The strips' dihedral effect turns that into a steady roll against
normal damping. The legacy has no wing dihedral effect, so the same rudder barely rolls it. The
roll is what a held rudder does to an airplane with a dihedral effect. The legacy's lack of one
is why its stop was read.

### (d): the break picks its side by a hundredth of a degree, and the rudder loses to the roll

P1's and P4's break, the strips only. P2 and P3 share these entries and breaks.
- gate7.rs is frozen and its engine is private, so the test flies S1's entry again with a copy
  of gate 7's pilot.
- Before printing anything, it checked the copy against `gate7::fly`. The break is gate 7's
  bit for bit: P1 at 47.4500 s and 55.62 kt, P4 at 50.5250 s and 52.81 kt, both (b). Flown on
  under the pro-spin's commands, the copy matches the record's φ, p and r at the four 2 Hz lines
  in the 2 s after the break.
- C_l and C_n are per q S b, about the CG, right roll and nose right positive. A wing is the
  strips on its side of the body's x-z plane.

**Why the dropping wing flips with the loading.** The loading doesn't turn any asymmetry around.
The side is set by which side of level a bank error of about 0.01° is on when the aileron's roll
reverses.
- **Until the departure, the airplane is symmetric to 2 × 10⁻⁵ in C_l.** Both wings' α_e agree to
  the print's 0.01°, to 45.25 s at full fuel and 48.5 s at light fuel. With the aileron and
  rudder surfaces set neutral, C_l is +0.000003 to +0.000019 at full fuel (42.5 to 45.0 s) and
  +0.000001 to +0.000007 at light fuel (45.75 to 48.25 s): to the right at both loadings.
- **The propeller carries no seed.** Its and the gyroscopic terms' C_l rounds to 0 at 10⁻⁶. Their
  C_n is at most 0.000015 in size at both loadings, and the β hold's rudder balances it.
- **The aileron's roll reverses at the wings' peak.** The bank hold keeps φ within 0.02° of level,
  with aileron of order 10⁻⁴. As the wings reach α_e 15.3° to 15.6°, the aileron's roll changes
  sign: the wing whose aileron goes down loses lift, and the other gains it.
  - Full fuel: the left aileron's roll is −0.000019 at 42.5 s, zero at 10⁻⁶ from 44.0 to 45.0 s, and
    reversed from 45.25 s (+0.000012, then +0.0002 at 46.0 s).
  - Light fuel: normal to 46.25 s, below this run's resolution from 46.5 to 47.75 s, reversed
    from 48.0 s.
- **The reversed bank hold rolls the airplane the way the bank error already points.**
  - Full fuel: φ is still +0.007° to +0.012° at the reversal, so the hold's left aileron rolls it
    right.
  - Light fuel: the reversal comes about 3 s later. By then φ has drifted through level, from
    +0.006° at 45.75 s to −0.003° at 47.5 s, so the hold's right aileron rolls it left. The drift
    itself is below what this run resolves.
- **The wings carry it from there.** At the peak, the roll damping is about gone. With the
  surfaces neutral, C_l has the roll's own sign, +0.24 to +0.34 times p b/2V at full fuel from
  45.75 to 47.0 s (β's part included). p grows about 2.6 times every 0.25 s, from
  0.05°/s at 45.5 s to 14.8°/s at 47.0 s.
- **Model or script:**
  - The reversal and the lost damping are the model's.
  - The amplifier at the moment of choice is the script's bank hold, which keeps working the
    aileron through the reversal.
  - The side itself comes down to residuals of 10⁻⁵ in C_l. Anything that moves them could flip
    either loading.

**Whether the rudder loses because its yaw is weak or the roll is strong: the roll.** At the
break, with ṗ and ṙ from I⁻¹M (the inertial coupling there is under 0.2°/s² in roll and yaw):

| at the break | P1 C_l | P1 C_n | P1 ṗ, ṙ °/s² | P4 C_l | P4 C_n | P4 ṗ, ṙ °/s² |
| --- | --- | --- | --- | --- | --- | --- |
| as flown (the holds' aileron and rudder) | +0.00450 | +0.01541 | +12.82, +23.84 | −0.00073 | −0.01557 | −4.42, −26.97 |
| rudder neutral | +0.00495 | +0.01252 | +13.79, +19.45 | −0.00116 | −0.01264 | −5.65, −21.95 |
| full pro-spin rudder | +0.00856 | −0.01005 | +21.82, −14.80 | −0.00466 | +0.00994 | −15.76, +16.62 |
| the pro-spin's surfaces: elevator full aft, aileron neutral, rudder full | +0.02692 | −0.01890 | +69.43, −27.13 | −0.02589 | +0.01854 | −91.71, +29.04 |
| the same, rudder neutral | +0.02331 | +0.00367 | +61.40, +7.11 | −0.02239 | −0.00403 | −81.61, −9.53 |

- **The rudder's yaw isn't weak.**
  - Full pro-spin rudder moves the fin's C_n by 0.0226 at both breaks. With the pro-spin's other
    surfaces, it turns the yaw acceleration from +7 to −27°/s² (P1) and from −10 to +29°/s² (P4).
  - With the aileron neutral, the wings' own net yaw is under 0.0002.
  - Flown on with the full rudder, r stays at +8.4 to +11.4°/s for 0.8 s in P1, where without it
    r reaches +24.8°/s. P4 mirrors it over 0.73 s: −6.7 to −11.0°/s against −21.7°/s.
- **The roll is strong.**
  - The down-going wing is past its stall. With the aileron neutral, its α_e is 19.5° against the
    other's 14.0° (P1), and 19.9° against 13.8° (P4).
  - The wings' C_l is then +0.027 (P1) and −0.026 (P4): ṗ of +69 and −92°/s². The light airplane
    has less roll inertia: I_xx 1,274 against 1,950 kg m².
  - Most of that ṗ comes with the switch to the pro-spin's commands. Until the break, the bank
    hold's aileron (−0.47 in P1, +0.47 in P4) works again on the rising wing, which has unstalled
    (α_e 12.3° in P1). It's worth 0.018 (P1) and 0.021 (P4) in C_l. At the break the script
    neutralizes it, and ṗ goes from about +14 to +61 to +69°/s² (P1).
  - The full rudder adds to the roll, because the fin is above the roll axis: the fin's C_l moves
    by +0.0036 (P1) and −0.0035 (P4), with the drop.
  - The roll damping is weak. At the break, rudder neutral, C_l falls with p b/2V by only 0.08 to
    0.10 per unit up to half the break's rate, 0.26 to 0.27 from there to the break's rate, and
    0.33 to 0.37 beyond. (b)'s dive had 0.585. Flown on, p peaks about 1 s after the break, at
    49°/s with the rudder and 59 to 61°/s without it.
  - Until the break, the bank hold's aileron also yawed the airplane the drop's way: C_n +0.009
    (P1) and −0.009 (P4), from the down aileron on the stalled wing.
- **What the rudder can't hold is what the roll brings.**
  - Within 0.8 s of the break the bank is past 49° (P1 +51.9° at 48.25 s, P4 −49.0° at 51.25 s).
    The airplane slips toward the low wing: P1's β is +16.2° at 48.25 s and +28.5° at 49.0 s.
  - Somewhere between β 10° and 16°, the fin's own weathercock yaw outweighs the full rudder.
    P1's fin C_n goes −0.0095, −0.0020, +0.0058 and +0.0167 at 47.75, 48.0, 48.25 and 48.75 s,
    against full left rudder. Then r grows, to +24.0°/s at 49.25 s. P4 mirrors it.
  - β builds faster with the rudder in than without it: +26.0° against +16.1° at 48.75 s (P1),
    −27.1° against −18.6° at 51.75 s (P4). With r held down, more of the roll and the bank goes
    into sideslip (β̇ ≈ p sin α − r cos α + (g/V) cos θ sin φ).
- **The turn gate 7 counts comes from the elevator.**
  - By 49.0 s P1's bank is 87.6°. Its turn about the vertical, +32.5°/s, is mostly the full-aft
    elevator's pitch rate (run 41's record: q +34.7°/s), not yaw.
  - P4 at 52.0 s: φ −82.1°, turn −27.4°/s, q +30.2°/s.
  - With the rudder neutral, the same flights turn the same way, faster: P1 +53.0 against
    +39.1°/s at 49.25 s, P4 −48.1 against −34.5°/s at 52.25 s.
- **P2 and P3 agree.** They fly these entries and breaks with the rudder the drop's way, and spin
  that way (run 41). In both pairs, the drop decides the direction, not the rudder.

**So the rudder loses to the roll, not for want of yaw.**
- The rudder's yaw at the break reverses ṙ and holds r for about 0.8 s.
- The stall's roll takes the bank to about 50° in that time. Two things add to it: the script's
  release of the bank hold's aileron at the break, and the high fin's roll with the rudder.
- The sideslip toward the low wing then outweighs the full rudder at the fin. The full-aft
  elevator, in a bank near 90°, turns the airplane the drop's way.
- Model or script:
  - The script decides when the rudder goes in: at (b), with φ 15° and p 30°/s already.
  - The script also releases the aileron at that moment.
  - The size of the stall's roll, the weak damping and the fin's adverse roll are the model's.
    Whether they're right in size for this airplane isn't read here.
