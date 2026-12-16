# M7 slice 2, step 4b: gate 7, revision 1 (proposed 16 December, before code)

This note amends gate 7 as frozen in `docs/design/m7-strip-step4b.md`, sections 4 and 5. The
note is on `claude/affectionate-shannon-ypabrh` at `2750cb70`, written before Claude and Claude2
were combined. When that branch lands, this text becomes the note's "Gate 7, revision 1" section.
It's docs only. **Nothing reruns before Antigravity's review.**

Gate 7 failed on the strips on 15 December: run 41 at `cc5c9531`, recorded in `f99d014c`, the
as-run `d793fa03`, and the diagnosis `900ade6e`. **That result stands in the record.**
Revision 1 is a new gate, flown once. It doesn't rerun the old one.

## In short

The diagnosis and explorations (a)-(d) (runs 43-46, read in `ba6ae2ce` and `962ab927`) placed
each of the 15 failing items. Each change here fixes a fault in the scripted pilot, not the
model, and says where it comes from:
1. **The skids (W1-W4):** the half rudder goes in during a skid settle before the entry, with
   the break not armed. The break had been reading the rudder step's transient as a stall.
2. **The spin entry (P1-P8):** the handbook's. From the warning's onset, the elevator goes
   smoothly to full aft and the rudder reaches full with it, just before the break. Before,
   the rudder went in at the break, after a wing had already dropped, and the aileron was
   released at the same moment.
3. **The recovery (P1-P8):**
   - The rudder goes against the *measured* rotation.
   - It goes neutral as the rotation stops, as the handbook says. The frozen 1 s window held it
     in.
   - G6 gains "stays stopped".

G1 to G4 are unchanged, and so are G5's three tests and G6's one-turn and EAS limits. The model,
its constants and every tolerance are unchanged.

## 1. The skids: a skid settle before the entry

**The fault.**
- Section 4 puts W's ±0.5 rudder in at the entry's first tick, which is also when the break
  arms.
- On the strips, the rudder step's transient pitches the nose down:
  - β builds from 0 to about −12° in 1.5 s (run 41, W1: −2.9° at 0.5 s, −9.3° at 1.0 s, −11.9°
    at 1.5 s after the step).
  - The strips' fin lift then gives a nose-down C_m of about −0.02 (exploration (a)/(c)).
  - q dips below −2°/s for 0.25 s about 1.3 s into the entry, with the elevator a hair aft of
    the trim's. That is break (a) firing at 63.5-69 kt with the warning off.
- No W flight reached a stall. So G2, G3 and G4 read a transient, not a skidded stall. The
  legacy's milder pitch in the skid (q ≥ −1.2°/s) stayed under (a)'s threshold, and its W
  flights stalled.

**Revision 1's W script.**
1. **Settle,** 2 s, as now: the trim's elevator, the bank hold at φ_c 0, and the β hold.
2. **Skid settle, T_s:**
   - the rudder at the flight's ±0.5;
   - the elevator at the trim's command;
   - the bank hold at φ_c 0, so the wings are held level by aileron as before;
   - idle;
   - **the break not armed.**
3. **Entry,** as now: the ramp aft at 0.015 a second, with the rudder still held at ±0.5. The
   break arms at the entry's first tick, as frozen. At the break, the rudder returns to the β
   hold, as now.

**T_s = 6 s, from the histories:**
- **β builds in about 1.5 s** (above).
- **The short period settles in about 1.5 s.** In S1's recovery (run 41), the elevator came back
  to the trim's at 48.45 s. q was −10.8°/s at 48.5 s, +9.8°/s at 49.0 s and +1.2°/s at 49.5 s:
  one overshoot, then the phugoid.
- **The Dutch roll's period is about 1.5-2 s**, and its amplitude about halves each cycle. In
  W1's recovery, r peaked at +23.0°/s (5.0 s), +11.8°/s (6.5 s) and +5.1°/s (8.5 s). That's with
  the β hold's rudder, so a fixed rudder may damp it less. Its pitch coupling through C_m ∝ β²
  is the reason to wait for it: a residual of ±2° about −12° moves C_m by about a third of the
  step that fired (a).
- **So 6 s** is 1.5 s for β, 1.5 s for the short period, and 3 s for two more Dutch roll
  cycles. That's the top of the 4-6 s range first suggested.
- **The phugoid isn't waited for.** Its period is about 14 s, and S1's entry shows it at about
  ±0.9°/s in q, under half of (a)'s threshold.

T_s is a pilot constant. It may only lengthen, in the legacy shakedown, with the reason
recorded. It's never set from a strips flight (section 5).

**Recorded, not gated:** q, r and β over the skid settle's last 1 s, on both models, so a reader
can see whether the transient had died when the break armed.

## 2. The spin entry: the handbook's

**The fault.**
- Section 4 enters from S1's slow entry and applies the pro-spin controls at the break. On both
  models the wings-level break is (b), a wing drop of 15°.
- So the rudder went in after an incipient roll had started, and the bank hold's aileron was
  released at the same tick.
- Exploration (d) found the airplane symmetric to 2 × 10⁻⁵ in C_l until the departure. The
  drop's side is picked where the aileron's roll reverses at the wings' peak, by a bank error
  of about 0.01°, amplified by the bank hold. Past the peak the roll damping is nearly gone:
  p grows 2.6 times every 0.25 s.
- At (b), with p already about 30°/s, the rudder's yaw loses to the roll. P1 and P4 spun against
  the rudder, and so did the legacy's P1 and P3.

**The handbook.** The Cessna 172's Section 4 ("Spins"; read on a 172N copy, page 4-18) enters
from a power-off stall. The elevator comes smoothly full aft as the stall approaches. Rudder in
the spin's direction goes in just before the stall's break, so that full rudder is reached at
about the same time as full aft elevator. The 172S text is for the user to confirm.

**Revision 1's spin entry (P1-P8):**
1. Settle and the slow entry, as now: S1's, at flaps 0, to the warning's onset.
2. **At the warning's onset:**
   - The elevator ramps from its command at that tick to full aft (1.0), linearly over T_e.
   - The rudder ramps from 0 to full in the spin's direction, linearly over the last T_r of that
     span, so both reach full together.
   - The ailerons go neutral (the bank hold is off), and the throttle stays at idle.
3. **The ramps' end** (T_e after the onset) is the pro-spin's start. Full aft elevator and full
   rudder are held, with neutral ailerons and idle, until one turn (P1-P4) or three (P5-P8), or
   3 s, whichever is longer. The 15 s cap counts from the ramps' end.
4. **The break** is still detected and recorded, with its kind, its time against the ramps, and
   the rudder's fraction at that tick. It no longer triggers anything.
5. If the slow entry reaches full aft with no warning, the flight records "no onset" and fails
   G5. Neither model did in run 41 or 39.

**The turns count from the ramps' end.**
- That's when the pilot's pro-spin controls are fully in, so the spin is the one 14 CFR
  23.221(a) describes, flown with them held.
- It's a scripted event, the same on both models, and doesn't depend on the break detector,
  which no longer drives the script.
- G5's warning test runs from 1 s after the ramps' end to the pro-spin's end.

**T_e = 3 s and T_r = 1 s, from the histories and the handbook:**
- **From the onset, each model still has 9-10 kt to its 1 g stall:** the legacy from 63.8 to
  53.7 kt (run 39, P1), the strips from 63.1 to 54.0 kt (run 41, P1, V_stall; the break came
  at 55.6 kt). The slow ramp takes 21 s
  (legacy) and 34 s (strips) to lose it.
- **The handbook's entry is faster than that.** The pilot brings full aft elevator in as the
  stall approaches, not over half a minute.
- **3 s brings full aft in quickly enough** that the break should come near the ramps' end on
  the legacy. The 1 g break came at an elevator of about 0.59 on the legacy and 0.72 on the
  strips; a 3 s ramp from the onset's about 0.2-0.3 passes those in under 2 s.
- **T_r = 1 s** is a brisk but not instant rudder. With T_e at 3 s, the rudder starts 2 s after
  the onset: just before the break, if the break comes in the ramp's last second or at its end.
- **Each entry records** its deceleration, n_z and EAS at the break. A 3 s pull from 9-10 kt
  above the stall is a slightly accelerated entry, and that's kept visible.

T_e and T_r are pilot constants:
- They're the same for every spin.
- They move only in the legacy shakedown, by the rule in section 5, each move recorded with its
  reason.
- They're never set from a strips flight.

## 3. The recovery and the stop

**The faults.**
- **The direction.** Section 4's recovery rudder was the pro-spin rudder reversed. Where the
  spin went against the rudder (P1, P4, and the legacy's P1 and P3), that rudder was *with*
  the rotation.
- **The stop.** Every strips spin's stall ended within about 1 s of the recovery action: α went
  to about −2° and the warning off. But the frozen stop waited for a full 1 s window below
  15°/s before neutralizing the rudder.
  - The held anti-spin rudder then rolled the near-vertical dive at 20-45°/s with β ±18°, on
    the strips' dihedral effect (exploration (b): C_l_β −0.075/rad, near the usual figure for
    this class).
  - Read about the vertical, that roll is rotation, so the window never completed and the dives
    ran to the 20 s cap.
  - The handbook says to neutralize the rudder as the rotation stops.

**Revision 1's recovery (P1-P8):**
1. **The first recovery action**, at the pro-spin's end:
   - The rudder goes full, opposite the **measured** rotation: the sign of the turn rate about
     the local vertical at that tick. The handbook says "opposite to the direction of rotation".
   - The elevator goes to −0.2 (forward of neutral), with the ailerons neutral and idle, as now.
   - If the turn rate at that tick is already below 15°/s, the rudder is neutral from the start,
     and step 2's window starts there.
2. **As the rotation stops:**
   - The rudder goes to neutral at the first tick with the turn rate below 15°/s. That tick
     starts a 1 s confirming window.
   - If the rate goes back above 15°/s within the window, full rudder goes back in, opposite the
     rotation measured at that tick. The next tick below 15°/s starts a new window.
   - Each reapplication is recorded.
3. **The stop** is the first tick of the window that completes, the 1 s with the rate below
   15°/s.
4. **The pull-out,** from the completed window, as now: e = clamp(e_trim + 0.1 (2.5 − n_z), −1,
   1) until γ ≥ 0, then the trim's command. The rudder stays neutral, with the β hold not used.
5. The 20 s cap from the first recovery action is unchanged.

## 4. Gate 7, revision 1

On the strips, P5-P8 excepted, as before:
- **G1-G4 are unchanged**, word for word. They read the W flights through the skid settle's
  script.
- **G5 is unchanged except for where the pro-spin starts.** Each of P1-P4:
  - rotates in the rudder's direction;
  - completes its turn within 15 s of the ramps' end;
  - holds the warning on from 1 s after the ramps' end to the pro-spin's end.
- **G6, the spins recover by the rule.** Each of P1-P4:
  1. **The rotation stops within one turn of the first recovery action.** The turns count from
     the first recovery action to the stop (section 3, step 3), as the integral of the
     *absolute* turn rate about the local vertical. A reversal can't cancel turns. Where the
     rotation keeps one sign, this equals the frozen count.
  2. **It stays stopped:** the warning stays at 0 from the stop to level flight (γ ≥ 0).
  3. **EAS stays below** `v_speeds.never_exceed` (83.85 m/s, 163 kt) from the first recovery
     action through the pull-out to level flight. That's unchanged.
  4. A flight the cap ends before the stop, or before level flight, fails G6. That's the frozen
     reading, now stated.

**Reported, not gated** (in addition to section 6 of the step 4b note):
- for W, the skid settle's last 1 s (q, r and β);
- for P, the break's time against the ramps, the rudder's fraction at the break, and n_z and EAS
  at the break;
- the number of rudder reapplications in each stop;
- the largest turn rate from the stop to level flight.

## 5. The pilot's constants and the shakedown

The constants that may move, only in the legacy shakedown and each with its reason: section 4's
list as frozen, plus these three.
- **T_s,** 6 s. It may only lengthen, in 2 s steps, if any legacy W flight shows |q| above
  0.5°/s or |r| above 2°/s in the skid settle's last 1 s.
- **T_e,** 3 s. It moves in 0.5 s steps, by the handbook's timing on the legacy's P1-P8: the
  break comes no earlier than the rudder ramp's start and no later than 1 s after the ramps'
  end.
  - A break before the rudder starts means the pull is too slow: T_e shortens.
  - A break more than 1 s after the ramps' end means the pull is quicker than the stall: T_e
    lengthens.
  - If no T_e between 1.5 and 6 s meets the rule on every legacy spin, the shakedown stops and
    the finding goes to review. No new rule is made up on the spot.
- **T_r,** 1 s. It stays at 1 s unless T_e falls below 2 s, when T_r becomes T_e / 2.

The shakedown also checks the rest of the revision on the legacy:
- Its P2 and P4 should recover as before, stopping 0.19 and 0.39 turns after the action in run 39.
- Its P1 and P3, if they still spin against the rudder, should now get recovery rudder against
  the rotation they actually have.
- Its W flights should still break as real stalls, with the warning before them.

Anything else the shakedown finds is recorded and goes to review. It isn't fixed in the
shakedown.

## 6. What revision 1 doesn't change

- **The model:** no strip, profile, constant or tolerance.
- **The flights,** loadings, start speeds, the slow entry, the stall recovery, the throttle
  schedule and the β hold's law.
- **The thresholds:** break (a)'s −2°/s for 0.25 s, (b)'s 15°, (c)'s 3 s; the 15°/s stop rate;
  "recovered"'s four conditions; and G4's 10°.
- **The legacy's results:** runs 39 and 40 stand for section 4's script.
- **R1** (run 42) stands. The drag gap is slice 4's: the strips climb at 916 fpm against the
  handbook's 730, and reach 148.7 KTAS at 8,000 ft against 124.
- **Not taken into revision 1:**
  - the bank hold's overbank (Figure 5-3, not gated);
  - the horn margin;
  - n_z above 3.8 in the old P1/P4 (full aft elevator held in a spiral);
  - the drag gap.

  They stay recorded.

## 7. No change passes a model failure

Each change fixes how the scripted pilot flew. None changes what the model does in a given
state, or what a gate accepts.
- **The skid settle** lets the stall be reached at all. If the strips' fin pitch is large enough
  to break the airplane early from a settled skid too, (a) still fires and G2-G4 still fail.
- **The entry** applies the rudder at the handbook's moment. If the strips' roll past the peak
  still beats full rudder from a symmetric entry, P1-P4 still fail G5.
- **The recovery** neutralizes the rudder when the handbook does. If the strips' dihedral roll
  goes on with the rudder neutral, the window doesn't complete, or "stays stopped" or the EAS
  limit fails. G6 still fails.
- **G6's two additions** only make it stricter.

The model properties the runs found stay on slice 4's list, as notes, not fit targets:
- the fin's sideslip pitch: whether this fin keeps full leading-edge suction at β 10-15°;
- the stall's roll, and its damping past the peak: 0.08 to 0.37 per unit p b/2V, against 0.585
  unstalled;
- the high fin's roll with the rudder;
- the drag gap.

## 8. The order

1. **This note is reviewed** by Antigravity (Claude wrote it, so Claude doesn't approve it).
2. **The code**, committed with the revised gates before any flight:
   - a new module beside `strips/gate7.rs`, which stays as frozen with its tests;
   - two ignored tests: the legacy shakedown, and the strips' gate.
   - fmt, clippy `-D warnings` and a full verify come before it's read.
3. **Run 47, the legacy shakedown**, committed before it's read. Constants move only by section 5.
4. **Run 48, the strips, once.** Its result stands, pass or fail.
5. **The as-run.** Each failure goes to slice 4's list or a further revision for review, never
   to a constant.

## Sources

- **The failure and its diagnosis:**
  - `m7-strip-step4b.md`'s "As run (15 December)" and "Model or script";
  - runs 39 (legacy shakedown), 40 (R4) and 41 (strips), in `docs/design/m7-strip-runs/`.
- **The explorations:** (a)-(d), runs 43-46, and their readings in the same note.
- **The handbook:** the Cessna 172's Section 4, "Spins", read on a 172N copy, page 4-18. The
  172S's text, the trainer's reference, is for the user to confirm.
- **The rule:** 14 CFR 23.221(a), 2016 text: "in not more than one additional turn after
  initiation of the first control action for recovery".
- **The rulings:** the lead's, 16 December, 00:00 and 00:04-00:10 UTC, quoted in full in
  `claude2-handoff-2026-12-16.md` on Claude2's branch.

## Questions for the review

1. **T_s:** a fixed 6 s that may only lengthen in the shakedown, or a criterion?
   - The criterion would end the skid settle at the first tick after 4 s at which |q| < 0.5°/s
     and |r| < 2°/s have held for 1 s, capped at 12 s, on each model.
   - It reads the model, but only to wait, as a pilot establishing the skid would.
   - The fixed time is proposed because it's the same on both models.
2. **G6's absolute turn count:** do you accept it as a stricter reading of the frozen count?
3. **The accelerated entry:** n_z and EAS at the break are reported. Should either be gated?
   The proposal is no: the handbook gives no figure.
