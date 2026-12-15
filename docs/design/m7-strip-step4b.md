# M7 slice 2, step 4b: gate 7's flights (plan, before code)

**Status: a plan, docs only (15 December).** The lead asked for it at 18:46 UTC. Its gates are
frozen here, before any code, as step 4's were. Nothing for step 4b runs until the lead has read
it.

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

These are the laws and values proposed. Question 2 asks whether to shake them down on the legacy
first.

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
     - The rotation has stopped once the turn rate about the local vertical stays below 15°/s
       for 1 s.
     - The pull-out is e = clamp(e_trim + 0.1 (2.5 − n_z), −1, 1) until the flight path is level
       (γ ≥ 0), then the trim's command.

**Events, the same for both models:**
- **The warning's onset:** the first tick at which the warning is above 0. For the strips that's
  their warning; for the legacy, its `stall`.
- **The break,** the first of:
  - (a) the nose drops: q below −2°/s for 0.25 s, with the elevator aft of the trim's;
  - (b) a wing drops: |φ − φ_c| above 15° with the warning on;
  - (c) the elevator at full aft for 3 s.

  The break records which one it was.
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
   no second break before it.
4. **G4, the wing drops toward the skid.** In W1 and W2 (flaps 0), the break is (b), a wing drop,
   on the rudder's side: right rudder, right wing down, and the mirror. In W3 and W4 (flaps 30),
   the kind and the side are recorded.
5. **G5, the one-turn spins spin.** P1 to P4:
   - each rotates in the rudder's direction;
   - each completes its turn within the 15 s;
   - the warning is on from 1 s after the pro-spin's start to its end, so the wing stays stalled.
     A spiral dive with the wing flying isn't a spin.
6. **G6, the spins recover by the rule.** P1 to P4:
   - The rotation stops within one turn of the first recovery action. That's 14 CFR 23.221(a),
     in its 2016 text: "in not more than one additional turn after initiation of the first
     control action for recovery".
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
    turns to recover.
- **R3, the three-turn spins** (P5 to P8), the same records. 14 CFR 23.221(c)'s one and a half
  additional turns for the acrobatic category is a reference only.
- **R4, the legacy's flights,** the same records. A legacy flight that fails is recorded with its
  error. (The legacy tumbles at idle with the aileron with the spin, legacy-tumble-divergence.md.
  These spins keep the aileron neutral.)
- **R5, the histories** at 2 Hz, in the run file. That's about 6,500 lines for 54 flights.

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

1. This plan, read by the lead.
2. If the lead agrees (question 2), the pilot's shakedown on the legacy alone, its output
   committed. The strips don't fly in it.
3. **The gates as tests, with the pilot and the recorder,** in one commit before any strips
   flight. Here the pilot is part of the gate, so there's no separate code commit.
4. **The one run:** gate 7 and R1 to R5, each output committed before it's read, then a full
   verify.
5. **The as-run** with the plausibility write-up.
6. Antigravity's review.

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
