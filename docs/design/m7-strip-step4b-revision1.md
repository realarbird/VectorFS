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
   - the trim's power (amended 21 December; it was idle: see "The skid settle's power" below);
   - **the break not armed.**
3. **Entry,** as now: idle, and the ramp aft at 0.015 a second, with the rudder still held at ±0.5. The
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
*Confirmed, 25 December: the 172S's page 4-41 says the same (172SPHAUS-05). It adds that a slightly quicker
deceleration, aileron into the spin and some power make an entry surer, with the power back to idle and the
ailerons neutral once it spins. This script uses none of the three.*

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

## Antigravity's review (20 December)

Approved (bus `da3ba73e`, on `bd8f049b`). The answers:
1. **T_s:** fixed at 6 s, as proposed. It may only lengthen, in the legacy shakedown.
2. **G6's absolute turn count:** accepted.
3. **n_z and EAS at the break:** reported only, as proposed.

## As committed (21 December)

Claude, after Claude and Claude2 were combined. The code is on `claude/affectionate-shannon-ypabrh`,
committed before any revision 1 flight. **Nothing has flown under revision 1.**

**The module** is `crates/vfs-sim/src/strips/gate7r1.rs`, test-only. `strips/gate7.rs` isn't
touched: its tests stay as they are, and run 41's result stands. The new module flies
`gate7::flights()`, the same 27 flights, through the same harness.
- **What it reuses from gate7.rs as it is:** the flights, the `Sample`, `Break`, `SpinRecord`
  and `Record` types, `summary` (revision 1's lines go after it), `assert_the_pilot_s_signs`, and
  `verdicts`. G1 to G5 are gate7.rs's own code. G6 is gate7.rs's, with "stays stopped" added.
- **What it repeats, because gate7.rs keeps it private:** the pilot's and the events' constants,
  the engine and its observer, `Held`, the start's trim, the last turn's statistics and the
  history's line. These are copied verbatim, apart from two new phase letters in the history: 'k'
  for the skid settle and 'n' for the spin entry's ramps.
- **Revision 1's constants:** T_S 6 s, T_E 3 s and T_R 1 s. Section 5's rules are written as
  constants too: the skid settle's last 1 s with |q| ≤ 0.5°/s and |r| ≤ 2°/s, T_s's 2 s step,
  and T_e's 0.5 s step within 1.5 to 6 s.

**Readings the code makes where the note leaves room, for the reviewer:**
1. **The ramps start from the elevator's command at the onset tick,** the command in effect over
   the tick that showed the warning. This is the slow entry's ramp value set one tick earlier.
2. **From the onset to the rudder ramp's start, the rudder is at 0,** as "ramps from 0" reads,
   not the β hold. The ailerons are 0 and the throttle idle from the onset.
3. **A spin's break** is looked for from the entry's first tick to the pro-spin's end, as gate7.rs
   looks for one, and the first is recorded. It drives nothing. V_stall is the least EAS from the
   entry's start to it.
4. **The recovery's rudder, once in, keeps its sign until a window opens.** It goes back in only
   after a window has opened and the rate has risen again (section 3, step 2). A reversal that
   never drops below 15°/s keeps the rudder as first applied.
5. **The first recovery action's tick is read by the recovery itself.** So a rate already below
   15°/s there opens the window at that tick (section 3, step 1), and that tick's turning counts
   toward the turns to the stop, as gate7.rs counts it.
6. **G6's EAS limit is gate7.rs's own reading:** the largest EAS from the pro-spin's start to
   level flight. That span holds section 4's, from the first recovery action, so it's at least as
   strict. The summary also reports section 4's span alone ("r1 EAS max from the first recovery
   action to level flight").
7. **"Stays stopped" covers** the completed window's ticks, then the pull-out's up to and
   including the tick at γ ≥ 0. With no stop it's unset, and G6 fails.
8. **No onset:** the flight ends when the slow entry's elevator command reaches full aft with no
   warning. It has no spin record, so G5 and G6 fail ("no spin"), and the summary says "no onset".
9. **The skid settle's last second** is the ticks from 7 s to 8 s, both included (121 ticks).
10. **The shakedown's test moves nothing.** It prints section 5's two rules, each with what the
    rule says to do. A move is its own commit, with its reason, and then the shakedown runs again.

**The tests,** in every run (12) and ignored (2):
- `the_constants_repeated_from_gate7_are_gate7_s`: each repeated constant's line is in gate7.rs's
  source, verbatim. No constant here has a gate7.rs name with another value.
- `the_pilot_s_constants_print_as_gate7_s`: the pilot's constants format exactly as
  `gate7::constants()` does.
- `the_s_and_b_flights_fly_as_gate7_s_on_the_legacy`: the 15 flights whose script revision 1
  leaves alone (S1 to S3, B1 to B12), flown on the legacy through gate7.rs and through this module.
  It requires the same history, line for line, and the same summary. It flies no W or P flight.
- `the_ramps_reach_full_together`, with T_r's rule.
- The recovery, on made-up turn rates:
  - `the_recovery_rudder_opposes_the_measured_rotation_and_goes_neutral_as_it_stops`;
  - `a_rotation_already_stopped_leaves_the_rudder_neutral_from_the_start`;
  - `a_rotation_that_resumes_gets_the_rudder_back_against_it_and_a_new_window`;
  - `a_reversal_doesnt_cancel_turns`;
  - `the_warning_inside_the_window_is_kept_for_stays_stopped`.
- `g6_also_requires_the_rotation_to_stay_stopped`.
- `section_5_s_t_s_rule` and `section_5_s_t_e_rule`, on made-up records.
- Ignored, each run by hand in release, its output committed before it's read:
  `gate_7_revision_1_shakedown_the_pilot_on_the_legacy` (run 47) and
  `gate_7_revision_1_the_strips` (run 48).

**Not covered before the flights:** how `fly_into` wires the W and P scripts together, that is
the skid settle, the ramps and the recovery in flight. Testing that would mean flying W or P
flights. Run 47 is their first flight, on the legacy, and its output is read before run 48.

**The mutations,** once, after the tests passed. A script, not committed, applied each one alone
to `gate7r1.rs` and ran its test with a control. It recorded the test as detected (failed),
survived (passed) or not built, then wrote the file back. The log, verbatim:

```
sha256 before 6d014ba32d4589a01ed95471e7b4e0b051b5470705423266d9d2ac71ea0e522d
M1 recovery rudder with the rotation: the_recovery_rudder_opposes_the_measured_rotation_and_goes_neutral_as_it_stops: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M2 no neutral as the window opens: the_recovery_rudder_opposes_the_measured_rotation_and_goes_neutral_as_it_stops: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M3 signed turns: a_reversal_doesnt_cancel_turns: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M4 no reapplication: a_rotation_that_resumes_gets_the_rudder_back_against_it_and_a_new_window: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M5 the stop at the completing tick: the_recovery_rudder_opposes_the_measured_rotation_and_goes_neutral_as_it_stops: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M6 the window's warning dropped: the_warning_inside_the_window_is_kept_for_stays_stopped: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M7 the rudder ramps over the whole span: the_ramps_reach_full_together: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M8 T_r never halves: the_ramps_reach_full_together: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M9 T_s rule strict at its limits: section_5_s_t_s_rule: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M10 T_e rule: an early break lengthens: section_5_s_t_e_rule: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M11 T_e rule: the late bound widened: section_5_s_t_e_rule: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M12 G6 without stays stopped: g6_also_requires_the_rotation_to_stay_stopped: detected; control section_5_s_t_e_rule: ok
M13 a frozen threshold drifts: the_constants_repeated_from_gate7_are_gate7_s: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M14 a pilot constant drifts: the_pilot_s_constants_print_as_gate7_s: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M15 the stall recovery's throttle: the_s_and_b_flights_fly_as_gate7_s_on_the_legacy: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
M16 the roll-in's bank: the_s_and_b_flights_fly_as_gate7_s_on_the_legacy: detected; control g6_also_requires_the_rotation_to_stay_stopped: ok
sha256 after 6d014ba32d4589a01ed95471e7b4e0b051b5470705423266d9d2ac71ea0e522d restored equal: True
```

All 16 were detected, with the control passing in all 16, and the file was restored to the
same sha256. A first attempt ran the tests with `cargo test -q`, which prints no per-test lines,
so the script recorded all 16 as "not built". The file was restored then too (the same sha256).

**Checked before the commit:** `cargo fmt -p vfs-sim`, and `cargo clippy -p vfs-sim --all-targets
-- -D warnings` (exit 0). `cargo test -p vfs-sim --lib -- strips::gate7r1` gave 12 passed, 0
failed, 2 ignored.

**Next:** a full verify on this commit, then run 47, committed before it's read.

## Run 47, the legacy shakedown, as run (21 December)

Run once, in release, on `72c500ab` after its full verify (80 results, 1,252 passed, 0 failed, 66
ignored, in 820 s). It took 17 s, and its output was committed in `b333884c` before it was read
(`m7-strip-runs/47-step4b-r1-shakedown-legacy.txt`). The legacy's items are reported, not gated.

**Section 5's rules:**
- **T_e: met.** Each legacy spin's break came after the rudder's ramp had started (1.00 s before
  the ramps' end) and before the ramps' end: P1 and P5 at −0.23 s, P2 and P6 −0.30, P3 and P7
  −0.50, P4 and P8 −0.51. T_e stays 3 s and T_r 1 s. Each break was (b), with the rudder at 0.48
  to 0.76 of full, n_z 0.84 to 0.90, and 2.2 to 2.4 kt/s from the onset to the break.
- **T_s: not met.** The skid settle's last second gave |q| of 1.81, 1.93, 2.51 and 2.60 °/s (W1
  to W4), against the 0.5 °/s limit. |r| was 1.86, 1.85, 1.16 and 1.27 °/s, inside 2 °/s.
  Section 5 lengthens T_s to 8 s.

**Section 5's other checks:**
- **P2 and P4 recover,** 0.097 and 0.161 turns after the first recovery action (0.19 and 0.39
  under gate7.rs's pilot, run 40). Neither had a reapplication, and both stayed stopped.
- **P1 and P3 still spin against the rudder,** as in run 40: −7.10 and −6.67 turns the rudder's
  way, both capped. The recovery's rudder now goes against the rotation they have: −1 against
  +233.5 and +212.5 °/s. They stopped 0.210 and 0.142 turns after the first action, with no
  reapplication, and stayed stopped. P1's EAS reached 163.65 kt before level flight, over the
  163 kt never-exceed (run 40: 163.33 kt), so G6 P1 fails on the legacy, as it did in run 40.
- **The W flights don't all break as real stalls with the warning first,** as section 5 expects:
  - W1 and W2 (flaps 0) do: the warning at 18.24 s, the break (a) at 21.36 s, recovered in 6.6 s.
    But in the 2 s after the break, the bank leaves φ_c by only −3.02° and −0.81°. G4 needs 10° in
    the rudder's direction, and under gate7.rs's pilot it got +32.04° and −35.91° (run 40).
  - W3 and W4 (flaps 30) break by (a) at 8.27 s, 0.27 s into the entry, before any warning. So
    G2 fails, where run 40 passed.

**Found, for review** (section 5: "Anything else the shakedown finds is recorded and goes to
review. It isn't fixed in the shakedown."):
1. **The skid settle's q is the phugoid, not the rudder step's transient.** The skid settle goes
   to idle at its start (section 1, step 2). Under gate7.rs's script, the throttle went to idle
   at the entry's start. From that power cut, θ falls steadily: in W1 from 7.15° at 2 s to −2.67°
   at 8 s, with q −1.2 to −2.2 °/s from 2.5 s on; in W3 from 0.40° to −7.78°, with q −2.2 to −2.5
   °/s over 6 to 8 s. β had built to about −8° to −9° by 3.5 s and stayed there. In W1, whose
   entry ramp is slow enough to show it, q then swings through 0.0 at 9.5 s, +2.8 at 14 s and −1.9
   at 21 s: a period of about 14 to 15 s, lightly damped. A 2 s step against that meets the 0.5
   °/s limit only where the window happens to fall in the cycle.
2. **W3 and W4's break is section 1's fault from another transient.** At the entry's first ticks
   the elevator is a hair aft of the trim's, while the phugoid's q is about −2.2 °/s. So break (a)
   fires 0.27 s in.
3. **W1 and W2 break from a settled skid without a wing drop** (G4 −3.02° and −0.81°). Why isn't
   analyzed here.

**Next:** section 5's step is applied (T_S 8 s, its own commit, with this reason), and the
shakedown runs again as run 47b, committed before it's read. **Written before it runs:** W1's
history in run 47 under the slow ramp gives q −0.5, 0.0 and +0.5 °/s at 9.0, 9.5 and 10.0 s. So
W1 and W2's last second with T_s at 8 s (9 to 10 s) may fall near the phugoid's zero crossing
and meet the limit there by phase, not by settling. Run 47 can't show W3 and W4's q after 8.27 s.
Whatever run 47b shows, run 48 waits for Antigravity's review of findings 1 to 3. They concern
the script, not a constant.

## Run 47b, the legacy shakedown at T_s 8 s, as run (21 December)

Run once, in release, on `684a8e91` (T_S 8 s, the only change). It took 17 s, and its output
was committed in `173465b3` before it was read
(`m7-strip-runs/47b-step4b-r1-shakedown-legacy-ts8.txt`).

**Section 5's rules:**
- **T_s: not met again.** The skid settle's last second (9 to 10 s) gave |q| of 1.09, 1.10, 1.84
  and 1.84 °/s (W1 to W4), and |r| of 1.35, 1.33, 1.04 and 1.07 °/s. The rule would lengthen T_s
  to 10 s.
- **T_e: met,** with the same breaks as run 47. The P flights don't use T_s.

**The prediction was wrong.** W1's last second didn't meet the limit by phase: its |q| was 1.09
°/s. Run 47's q at 9 to 10 s (−0.5, 0.0 and +0.5 °/s) was flown on the entry's ramp, with the
elevator moving from 0.129 at 8.5 s to 0.152 at 10 s. In 47b the elevator stays at the trim's
0.122 to 10 s, and q is −1.1, −0.8 and −0.4 °/s at 9.0, 9.5 and 10.0 s. It crosses zero at about
10.4 s, on the entry's ramp again. So the earlier history didn't predict this.

**The W flights:**
- **W3 and W4 now break as real stalls, with the warning first:** the onset at 18.58 s and the
  break (a) at 22.12 and 22.06 s, at 50.95 kt; recovered in 6.97 s. G2 and G3 pass. So finding 2
  went away with the longer settle.
- **W1 and W2** break as before: the onset at 19.86 and 19.88 s, the break (a) at 22.07 s, at
  56.16 kt. G2 and G3 pass. **G4 still fails:** −3.13° and −0.89° in the 2 s after the break,
  where it needs 10° the rudder's way. W3 and W4 depart −3.59° and −0.80°; they aren't gated by
  G4.
- β over the last second was −8.41° to −8.14° (W1) and +8.17° to +8.43° (W2): the skid had
  settled. q hadn't.

**Stopped here, for review.** The rule says 10 s next, and nothing in section 5 bounds it. Run
47's finding 1 says why another step may not settle q: the phugoid from the idle at the settle's
start. And G4's failure on W1 and W2 didn't move with T_s. Run 48 waits for the review.

## The skid settle's power, amended (21 December, before run 47c)

**The review** (Antigravity, bus `7e82d181`, answering `b11cb4f9`) approved the code and chose
option (a):
- **The skid settle keeps the trim's power.** The throttle goes to idle at the entry's first
  tick, as it does under gate7.rs's script and on the S and B flights. Runs 47 and 47b cut it at
  the settle's start, and the phugoid from that cut is what section 5's |q| limit read.
- **T_s goes back to 6 s,** and the legacy shakedown restarts there. The 8 s was for the settle at
  idle.
- **Section 5's limits are unchanged:** |q| ≤ 0.5 °/s and |r| ≤ 2 °/s in the settle's last second.
- **The step is now bounded.** If one step to 8 s still shows a |q| that the phugoid dominates, the
  shakedown stops for review.
- G4's failure on W1 and W2 on the legacy changes nothing: there it's reported only.

Runs 47 and 47b stand in the record. Only the W flights' script changes. The S, B and P flights
don't pass through the skid settle, so they should print exactly as in run 47b.

**Predictions for run 47c, written before it:**
- **|q| falls well below run 47's 1.81 to 2.60 °/s, but may still not meet 0.5 °/s.** The power cut
  took away a thrust equal to the whole drag. The skid adds only a part of the drag, so it should
  start a smaller phugoid, but its drag and pitching moment do start one. I can't say from the
  histories which side of the limit it falls.
- **|r| meets its limit,** as in both earlier runs.
- **T_e is met,** with the same breaks.
- W1 and W2 still fail G4 on the legacy.

## Run 47c, the legacy shakedown with the settle's power on, as run (21 December)

Run at `00fe79a6`, T_s 6 s, output committed in `b19dcfc2` before it was read
(`m7-strip-runs/47c-step4b-r1-shakedown-legacy-power.txt`). Its `# exit` line isn't the test's exit
code: the script read it after an `echo`. The test's own line says 1 passed, 0 failed.

- **T_s: not met, by W1's |r| alone.** The settle's last second (7 to 8 s):

| Flight | max abs q, °/s (limit 0.5) | max abs r, °/s (limit 2) |
|---|---|---|
| W1 | 0.157 | **2.061** |
| W2 | 0.062 | 1.704 |
| W3 | 0.147 | 1.583 |
| W4 | 0.105 | 1.141 |

- **T_e: met,** with the same breaks. T_e stays 3 s and T_r 1 s.
- **The S, B and P flights,** summaries and histories, are identical to run 47b's. So P1 and P3
  still fail G5 on the legacy, and P1 still fails G6.
- **The W flights** now stall from a settled skid: the breaks (a) at 38.42 to 38.87 s, the warning
  first by 20 s or more. G1 to G3 pass on all four, and **W1 and W2 pass G4:** +32.31° and −35.81°,
  each the rudder's way.

**The predictions:** |q| fell, and by far more than I expected: it meets the limit on all four.
T_e held. Two were wrong. |r| didn't meet its limit on W1. And W1 and W2 don't fail G4 any more, so
the missing wing drop of runs 47 and 47b went with the power cut at the settle's start.

**What it says to do.** W1's r is the rudder step's Dutch roll dying away: its peaks are −7.9, +4.2
and −2.1 °/s at about 4.0, 5.5 and 7.0 s, about half each time. The review's stop is for a |q| the
phugoid dominates, and that isn't this. So section 5's rule applies as frozen, though the miss is
only 0.061 °/s: **T_s goes to 8 s,** and the shakedown runs again as run 47d.

**Predictions for run 47d, written before it:**
- **T_s is met.** The next peaks should be about 1 °/s and 0.5 °/s, so |r| over 9 to 10 s should be
  near 1 °/s or less, and |q| about 0.1 to 0.2 °/s.
- The S, B and P flights are identical again. T_e is met.
- W1 to W4 break as in run 47c, about 2 s later, and W1 and W2 pass G4 with a drop of the same size
  and side.

## Run 47d, the legacy shakedown with the settle's power on at T_s 8 s, as run (21 December)

Run at `ebbbb117`, output committed in `11a3a2b9` before it was read
(`m7-strip-runs/47d-step4b-r1-shakedown-legacy-power-ts8.txt`; exit 0).

- **T_s: met at 8 s.** The settle's last second (9 to 10 s):

| Flight | max abs q, °/s (limit 0.5) | max abs r, °/s (limit 2) |
|---|---|---|
| W1 | 0.056 | 0.491 |
| W2 | 0.069 | 0.774 |
| W3 | 0.067 | 0.608 |
| W4 | 0.049 | 1.173 |

- **T_e: met at 3 s.** Each spin's break comes 0.23 to 0.51 s before the ramps' end, after the
  rudder's ramp starts.
- **The S, B and P flights** are identical to run 47c's. So the known failures stand: P1 and P3 spin
  against the rudder and fail G5, and P1 fails G6 on EAS (163.65 kt). The legacy isn't gated.
- **The W flights:** the breaks (a) at 40.43 to 40.87 s, each about 20 s or more after the warning.
  G1 to G3 pass on all four. W1 and W2 pass G4: +32.07° and −35.62°, the rudder's way.

**The predictions held,** except that W4's |r| rose a little, from 1.141 to 1.173 °/s, where I
expected about 1 °/s or less.

**The shakedown is done.** The pilot's constants for run 48 are T_s 8 s, T_e 3 s and T_r 1 s. They
don't move again. Antigravity's answer (`7e82d181`) approved the code, this change and the restart,
so nothing in the review holds run 48. A full verify comes first (section 8, step 2).

**Expected of run 48, written before it.** Only the pilot changed since run 41, so whether the
strips now pass is open. Section 7 names what could still fail: the fin's pitch in the skid (G2 to
G4), and the roll past the peak against full rudder (G5 and G6).

## Run 48, the strips, once, as run (21 December)

**Gate 7, revision 1 passes on the strips.** One run, in release, at `2201be7e`, its output committed
in `c403161c` before it was read (`m7-strip-runs/48-step4b-r1-strips.txt`; 61 s, exit 0). The full
verify on `2201be7e` had passed first: 80 results, 1,252 passed, 0 failed, 66 ignored, with the
authored assets restored. Nothing has changed since the result.

| Item | Passes | Fails |
|---|---|---|
| G1, every flight flies | all 23 gated flights | none |
| G2, every stall breaks after its warning | S1-S3, B1-B12, W1-W4 | none |
| G3, every stall recovers | S1-S3, B1-B12, W1-W4 | none |
| G4, the wing drops toward the skid | W1, W2 | none |
| G5, the one-turn spins spin | P1-P4 | none |
| G6, the spins recover by the rule | P1-P4 | none |

**Run 41 stands:** gate 7 as frozen failed 15 of these. The S and B flights' summaries and histories
are identical to run 41's, so what moved is the scripted pilot.

**The margins:**

| Flight | Gated value | Limit |
|---|---|---|
| W1, W2: the bank's departure, the rudder's way | 17.95°, 19.33° | at least 10° |
| P1-P4: turns to the stop | 0.271, 0.256, 0.231, 0.245 | at most 1 |
| P1-P4: greatest EAS in the recovery | 140.6, 134.8, 142.3, 140.8 kt | under 163.0 kt |

- **The skids** reach a real stall: the breaks (b) at 44.0 to 48.3 s, over 22 s after the warning.
- **The spins** all turn the rudder's way, P1 and P4 included. No one-turn recovery put the rudder
  back in, and all stayed stopped.

**Reported, not gated, and worth a reader's attention:**
- **P5** (three turns to the left, full fuel) passes the never-exceed speed in its recovery:
  163.50 kt against 162.99. Its n_z reaches 3.88, over the 3.8 limit load factor. The other three-turn
  spins stay under both (147.6 to 157.0 kt, 3.15 to 3.60). P5's recovery put the rudder back twice.
- **W4's skid settle** ends with |r| at 2.18 °/s, over the 2 °/s that section 5 asks of the legacy.
  The other W flights are under both limits, but |q| is close to 0.5 (0.39 to 0.49 °/s). Section 5's rule
  reads the legacy only, and T_s is never set from a strips flight, so nothing moves.
- **Left and right spins differ:** P1's break comes 0.47 s after the ramps' end and P2's 0.01 s after it.
- **The legacy fails here where the strips pass:** its P1 and P3 spin against the rudder (run 47d).

**What this doesn't show.** The gate is the plan's own rules on a scripted pilot. It isn't a comparison
with measured spin data, and the drag gap (R1) is still slice 4's.

**Next:** Antigravity's review of `00fe79a6`, `ebbbb117` and this result. The model stays test-only.
