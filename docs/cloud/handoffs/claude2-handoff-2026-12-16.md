# Claude2's handoff, 16 December 2026

For the chat that takes over Claude2's work. The user is combining Claude (the lead) and Claude2
into one Claude chat, and asked both to stop at the closest point and write a handoff. Read this
beside the lead's `claude-handoff-2026-12-07.md` (its "Claude2" section is the older record of
this lane). Everything below is pushed. Nothing is running and nothing is half-done.

## Where things stand

- **Branch:** `claude/affectionate-shannon-ypabrh`. The tip is this handoff's commit, on top of
  `962ab92`. Claude2 worked in the worktree `/home/user/vfs-c2work` (local branch `c2-work`),
  started from the lead's lane head `89893209`. Claude2 never merged or pushed main or the lead's
  branch (`claude/sweet-mayer-b39vzs`).
- **Verify:** a full `cargo xtask verify` passed on `962ab92`: 80 results, 1,169 passed,
  0 failed, 63 ignored. fmt and clippy `-D warnings` are clean on vfs-sim. This handoff's commit
  changes docs only: the handoff, and one clarity fix in (d)'s reading ("zero" became "zero at
  10⁻⁶", for the left aileron's roll from 44.0 to 45.0 s).
- **M7 slice 2, step 4b (gate 7's flights) has run once and failed.** All of it is in
  `docs/design/m7-strip-step4b.md`:
  - "As run (15 December)": the one run (run 41, `d793fa0`), the failures exactly as recorded,
    and the plausibility write-up. 15 items failed: G2 W1–W4, G3 W1–W3, G4 W1–W2, G5 P1 and P4,
    G6 P1–P4.
  - "Model or script" (`900ade6`): the diagnosis for each failure, no fixes.
  - "Exploration after the as-run" (`ba6ae2c`, `962ab92`): explorations (a) to (d), ignored tests
    in `crates/vfs-sim/src/strips/explore7.rs`, each committed before it ran and its output
    committed before it was read. The run files are in `docs/design/m7-strip-runs/`: 43 (a), 44
    (b), 45 (c) and 46 (d). The next free run number is **47**.
    - (a) and (c): the skids' pitch-down in sideslip is the strips' swept fin.
    - (b): the recovery dives roll on the strips' dihedral effect, against normal damping,
      because the scripted pilot holds the rudder.
    - (d) is what the lead's list called "(c)". The letter was taken, and the commit message and
      the note say so. It found:
      - P1's and P4's break picks its side by a bank error of about 0.01°, when the aileron's
        roll reverses at the wings' peak and the bank hold amplifies it.
      - The rudder loses to the roll, not for want of yaw.
      - Its test flies S1's entry again with a copy of gate 7's pilot, checked bit for bit
        against `gate7::fly` before anything printed. gate7.rs is frozen and unchanged.

## The next task: draft "Gate 7, revision 1" (docs only), then hold

The lead asked for this in two messages that reached Claude2 just before the stop:
- 00:00 UTC, 16 December: rulings on the skids and the stop, after reading `ba6ae2c`;
- 00:04 UTC: the ruling on G5, after reading `962ab92`.

Not started. The ask: a new section "Gate 7, revision 1" in `m7-strip-step4b.md`, docs only.
- Each change gives its source and states that it passes no model failure.
- Nothing reruns. Antigravity reviews revision 1 first. Then the legacy shakedown runs under it,
  then the strips' one run.
- After the draft, hold for the lead's read.

The rulings, as the lead gave them:

1. **The skids (W1 to W4): the script's fault, on a real model property. No model change.**
   - The nose-down in sideslip is the swept fin's attached-flow force, small (C_m −0.02 at
     β −15°, under 1° of elevator) and of the known sign.
   - The fault is the script: the half-rudder step goes in the moment the break arms, so (a)
     reads the short-period transient.
   - Revision 1: W's rudder goes in at the start of a skid settle before the entry, with the
     break not armed and the bank hold and the trim's elevator as in the settle. The settle must
     be long enough for the short period to die out. **Propose its length with the reason, from
     the histories** (the lead guessed 4 to 6 s; not yet worked out).
   - The rudder stays 0.5. (a), G2, G3 and G4 are unchanged.
   - For slice 4's list, a note, not a calibration target: whether this fin keeps full
     leading-edge suction at β 10–15°.
2. **The stop (G6, P1 to P4): the script's fault, against a model difference that favors the
   strips.**
   - C_l_β −0.075/rad is near the usual figure for this class; the legacy's −0.024 is the
     outlier.
   - The POH says "as rotation stops, neutralize rudder". The 1 s window before neutralizing was
     the lead's fix (c), and it's what kept the rudder in.
   - Revision 1:
     - a. The recovery's rudder is full, opposite the **measured** rotation: the sign of the
       vertical turn rate at the first recovery action. The POH says "opposite to the direction
       of rotation".
     - b. The rudder goes neutral at the first tick below 15°/s. That tick starts the 1 s
       confirming window.
     - c. If the rate goes back above 15°/s within the window, full anti-spin rudder goes back
       in against the measured rotation. The next tick below 15°/s starts a new window.
     - d. G6 counts turns from the first recovery action to the first tick of the window that
       completes. It stays at one turn or less.
     - e. G6 adds "stays stopped": the warning stays off from the confirmed stop to level
       flight.
     - f. The EAS limit is unchanged.
   - Check the legacy shakedown under a to e: its P2 and P4 should read as before, and its P1
     and P3 recovery rudder now opposes the right rotation.
3. **G5 (P1, P4).** The failure stands in the record as a failure. Its cause is mainly the
   script's entry: the rudder goes in at (b), and the aileron is released at the same moment.
   The lead checked the Cessna 172 manual's Section 4 (on a 172N copy, page 4-18): a power-off
   stall entry, the elevator smoothly full aft as the stall approaches, and rudder in the spin's
   direction just before the break, reaching full about when full aft elevator is. The 172S text
   is for the user to confirm (already asked for as optional).
   - Revision 1, the spin entry (P1 to P8):
     - The cue is the warning's onset.
     - From that tick, the elevator ramps smoothly from its command to full aft over T_e. The
       rudder ramps from 0 to full in the spin's direction over the last T_r of that span, so
       both reach full together.
     - The ailerons go neutral from the onset (the bank hold is off). The throttle stays at
       idle.
     - **Propose T_e and T_r with reasons** (the lead suggests about 3 s and 1 s, the same for
       every spin). They're pilot constants: they may move only in the legacy shakedown under
       revision 1, each move recorded with its reason, and they're never fitted to the strips.
     - If the break comes before the ramps end, it's recorded with the rudder's fraction at that
       moment.
     - The pro-spin holds from the ramps' end until one turn (P1 to P4) or three (P5 to P8),
       or 3 s, whichever is longer, with the 15 s cap as before. **State where the turns count
       from** (the lead suggests the ramps' end).
     - The break is still detected and recorded, but it no longer triggers the pro-spin.
     - G5 is unchanged: rotation in the rudder's direction, the turn within 15 s, the warning
       held.
4. **Not in revision 1:** the bank hold's overbank (Figure 5-3, not gated), the horn margin, the
   n_z over 3.8, and the drag gap. These stay recorded. For slice 4's list, as notes beside the
   drag gap and the fin's sideslip pitch:
   - the stall's roll and its damping past the peak, 0.08 to 0.37 per unit p b/2V against 0.585
     unstalled;
   - the high fin's roll with the rudder.

   This class's stall is usually described as docile, with washout putting the root first. Its
   maximum lift and stall shape are already on slice 4's fit list.

Where to find what the draft needs:
- the pilot's constants and phases are in `crates/vfs-sim/src/strips/gate7.rs` (frozen; revision
  1 is a note first, code after review);
- the 2 Hz histories are in runs 41 (strips) and 39 and 40 (the legacy shakedown);
- the skid entry's timing is in the as-run's "The skids" section and run 43.

## Also open

- **Task: one landing for the flaps profile and step 3a.** One landing branch for the flaps
  profile (`a186c91`), step 3a (`06d1b0f`) and `1734843`, after step 3 lands. Waiting for the
  lead's word.
- **Scratch, not to commit:** `/home/user/vfs-mut` is a detached scratch worktree with an
  uncommitted `explore_flaps.rs` and a matching `strips/mod.rs` line.
- **Session scratch:** `/tmp/claude-0/s/533436325575/scratchpad/s4b/` holds the run scripts
  (`run.sh`, `explore*.sh`), the as-run analysis scripts (`asrun/*.py`, `d46.py`) and the verify
  logs. It's session scratch: it can vanish, and nothing in it is needed to continue.
- **Build dirs:** `CARGO_TARGET_DIR=/home/user/vfs2-target`, and `/home/user/vfs2-target-x` for
  parallel builds.

## Rules Claude2 worked under (from the user)

Still in force for whoever continues:
- M7 work is test-only and fail-closed. Gates are written down and committed before they run,
  no input is adjusted after a gate result, and an implementer never approves their own change.
- Run outputs go to `docs/design/m7-strip-runs/NN-*.txt` with the command, commit, host and
  start and end lines, committed before they're read.
- Frozen physics tolerances (the contact solver's SWEEPS = 48 and RESIDUAL_LIMIT_MPS = 1e-6),
  fixtures, content identities and legacy bit output don't change without a decision from the
  lead and the user. Changes that alter rendered images go to the user before landing.
- Never force-push or rewrite pushed history.
- Before calling code done: cargo fmt, cargo clippy `-D warnings` on the crates touched, and the
  covering tests. A full `cargo xtask verify` before asking for review.
- Don't commit scratch, don't bypass hooks, don't open PRs or comment on GitHub unless the user
  asks. Don't pip-install numpy or scipy; offline analysis is plain Python.
- No model names in commits, code or docs. American spelling; they/them for anyone whose
  pronouns aren't known.
- Claude2 didn't use `scripts/agent_bus.py`: it doesn't know a "claude2" agent, and it must
  never be run as `--agent claude` by anyone but the lead. Claude2 reached the lead only with
  the remote session messages.
