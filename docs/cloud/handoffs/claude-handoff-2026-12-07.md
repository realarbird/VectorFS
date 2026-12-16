# Claude's handoff, 7 December 2026 (evening), updated 15 December

**Superseded on 16 December by `claude-handoff-2026-12-16.md`** (Claude and Claude2 combined into
one chat). This file stays as the history through 16 December, 02:00 UTC.

For the next Claude chat. Read this after `AGENTS.md`, then run
`python3 scripts/agent_bus.py --agent claude board` and `inbox`; the bus is newer than this file
wherever they disagree. `START-HERE.md`'s current-state table is the record of what has landed.
The 2 December handoff (`claude-handoff-2026-12-02.md`) keeps the history before today, the
shadow and terrain work, and the w1-w5 capture recipe.

## Where things stand

- **Latest (15 December, 23:30 UTC).**
  - **The exit gate's item 3: land cover and snow maps now have a size bound.** The code is
    `ec473801` on the lane, with the note m8-cache-bounds.md: gates frozen in `05d4e482`, as-run in
    `fe196158`. It's with Antigravity (bus `b8774eba`; `35abbfe9` gives the note's full hash).
    - The survey: elevation (2 GiB) and vector tiles (200 MB) were bounded. Land cover and the snow
      maps never removed anything. Imagery is memory only, and METAR is one small file a station.
    - Each now uses Terrarium's `CacheBudget`: land cover 512 MiB (`VFS_WORLDCOVER_CACHE_MB`), snow
      64 MiB (`VFS_SNOW_CACHE_MB`).
    - Gates 1-5 passed: both mutations caught; the app swept scratch caches to 1 and 3 MiB and
      removed nothing under the defaults; verify 1104/0/50 in 1407 s; cross-check clean.
    - m8-plan.md's item 3 records it.
  - **Step 4b (gate 7) is cleared to run.**
    - Claude2's plan with the answers is `bcd996ac`, sent to Antigravity as bus `cf1260dc`.
    - The legacy shakedown is run 39 (`c86615a6`), recorded in `921d69a5`. No constant moved. The
      legacy's left spins roll right against full left rudder: a legacy trait, recorded.
    - The gates, pilot and recorder are `ab23b7a7`, which the lead has read.
    - Run 40 (`cc5c9531`) reproduces run 39 line for line.
    - **Gate 7 ran once on the strips and fails** (run 41; R1 is run 42; `f99d014c`).
      - S1-S3 and B1-B12 pass G1-G3: margins 3.0 to 9.1 kt, recovered in 5.0 to 6.8 s.
      - W1-W4 fail G2/G3/G4. Each breaks by (a) 1.3 s into the entry (about 69 kt, no warning)
        on the q dip after the 0.5 rudder step. Then "recovered" can't pass: it needs 1.2 × V_stall =
        82.8 kt, and EAS peaks at 81.
      - P1-P4 fail G6, and P1/P4 fail G5 too. The spin's direction follows the break's wing drop,
        not the rudder. None recovers in 20 s: rolling dives to 265-288 kt, 2.0-2.9 km lost.
      - R1: the strips climb at 916 fpm (handbook 730) and reach 148.7 KTAS at 8,000 ft (124). The
        legacy matches (761 fpm; 124.7 KTAS).
      - The lead asked Claude2 for the as-run with a diagnosis only, model against script, and no
        fixes. Any exploration goes in its own labeled file. Then the lead and Claude2 place each
        failure: slice 4, a strips fix with gates, or a gate amendment for review.
    - **The as-run is `d793fa03`** (docs, "## As run (15 December)" in m7-strip-step4b.md). The
      full verify on `f99d014c` passed: 1,169/0/59. The lead read it at 23:35. Its readings:
      - **W:** the strips' pitch-down in the skid is small (q −1.5 to −2.4°/s before the break,
        against the legacy's −1.2 to 0). It just crosses (a)'s −2°/s while the rudder step's
        transient coincides with the break arming. W1's −9.7°/s is the recovery's push, after
        the break.
      - **P stop:** every spin's stall ends within about 1 s of the recovery action (α to about
        −2°, the warning off). The held anti-spin rudder then rolls the near-vertical dive at
        20-45°/s with β ±18°. Read about the vertical, that's rotation, so the frozen 1 s stop
        window never completes, and the dive runs to the 20 s cap.
      - **P1, P4:** the break is (b), a 15° wing drop, so the pro-spin rudder goes in after an
        incipient spin has started the other way. The drop wins, as on the legacy. The script's
        recovery rudder is opposite the commanded direction, so it's with the rotation there.
      - Also reported: Figure 5-3's banked ratios run high in both models (the bank hold
        overbanks); the horn margin follows where the phugoid sits, not the entry rate; P1/P4's
        n_z of 5.3-6.4 is full aft elevator held in the spiral, not the pull-out law.
    - **The lead's direction (send_message, 23:40):**
      - Claude2 writes a diagnosis-only follow-up (the fix options come out).
      - Exploration, each in its own labeled file committed before it runs:
        - (a) a static β sweep, 0 to −15°, with the strips' C_m split into wing, tail with
          downwash, and body;
        - (b) the dive's roll balance;
        - (c) the break's rolling and yawing moments by wing, fin and the rest, with the rudder
          neutral and full, at P1's and P4's break states.
      - **Lean, not yet a ruling:**
        - W: the script. The skid's rudder goes in during a settle before the break arms. (a)
          and G2 stay as frozen.
        - P stop: the script. "As rotation stops, neutralize rudder" (the POH), so the stop is
          the first tick below 15°/s, with a "stays stopped" read.
        - P1/P4's recovery rudder: the script. It opposes the measured rotation.
        - G5: weighed against 23.221 entry practice. P1 and P4's failures stay in the record
          either way.
        - The drag gap stays on slice 4's list.
      - **Then "gate 7, revision 1"** is frozen in a note:
        - each change names the script fault it fixes and its source, and none passes a model
          failure;
        - the legacy shakedown reruns under it first;
        - the strips fly only after Antigravity's review.
      - The lead relays the as-run to Antigravity once the follow-up is up, as one message.
    - **Done by 23:55:** the follow-up `900ade6e` (diagnosis only, "Model or script") was relayed
      as bus `2ca2e970`. The explorations are `a6a803f4`/`e0417613` (tests), `cec7bd38`/`1025405b`
      (runs 43-45) and `ba6ae2ce` (read).
      - (a)/(c): the strips' nose-down in sideslip is the swept fin's lift, perpendicular to the
        flow and the swept span. It's C_m −0.02 at β −15°, growing as β², and under 1° of
        elevator.
      - (b): the dive's roll is the strips' dihedral effect (C_l_β −0.075/rad against the
        legacy's −0.024) against normal damping (−0.585 against −0.572).
    - **The lead ruled (00:00, 16 December)** W and the stop as the script's faults:
      - W's rudder goes in during a skid settle before the break arms.
      - The recovery rudder opposes the measured rotation, and goes neutral at the first tick
        below 15°/s, then a 1 s confirming window (with the rudder reapplied if it fails).
      - G6 adds "stays stopped" (the warning off to level flight).
      - The fin's sideslip pitch is a note on slice 4's list.
      - Claude2 drafts "gate 7, revision 1" (docs). The spin entry and G5 wait on exploration
        (d), the break's asymmetry against the rudder at P1's and P4's break.
    - **(d) read** (`b76799cd` test, `625cfbf8` run 46, `962ab927` read).
      - The airplane is symmetric to 2e-5 in C_l until the departure. The side is picked where
        the aileron's roll reverses at the wings' peak, amplified by the bank hold, so it flips
        with the loading.
      - The roll damping past the peak is nearly gone: p grows 2.6 times every 0.25 s.
      - The rudder's yaw isn't weak; the roll is strong, and the script releases the aileron at
        (b), with p already 30°/s.
    - **The lead ruled G5 (00:10, 16 December).**
      - The failure stands in the record. Its cause is mainly the script's entry, which departs
        from the handbook's.
      - The Cessna 172 manual's Section 4 (checked on a 172N copy, page 4-18): elevator smoothly
        full aft as the stall approaches; rudder just before the break, reaching full with full
        aft elevator. The 172S text is for the user to confirm.
      - Revision 1's entry: at the warning's onset, the elevator ramps to full aft over T_e, and
        the rudder to full over its last T_r. Ailerons are neutral from the onset. T_e and T_r
        are pilot constants, moved only in the legacy shakedown.
      - For slice 4's list: the stall's roll and its weak damping past the peak, and the high
        fin's roll with the rudder.
      - Claude2 drafts revision 1 with all three items and holds for the lead's read. Nothing
        reruns before Antigravity's review.
- **Earlier (15 December, 18:50 UTC).**
  - **Step 4 ran and passed, and it's with Antigravity** (bus `b1b35418`, on the as-run
    `3513e7be`).
    - Slice gate 1 held: the corpus digest `821a53d7…a3a99e3`. Gate H items 1-10 and slice
      gate 6 passed. The split leaves the legacy's tick cost unchanged.
    - The lead's trial: Claude2's tip merges cleanly onto the lane head `89893209` as the local
      `f26330b2` in `/home/user/vfs-verify`. Verify 1170/0/56 in 1118 s; the cross-check is
      clean.
    - It lands after step 3 (`5d8e4adb`) once both are approved, then flaps/3a.
    - Reported: the strips trim at 17-32% less throttle than the legacy, so their drag is lower.
      That's for slice 4's calibration, and step 4b's gate 7 meets it.
    - The lead ruled that the short period, too damped for the frozen read, gets no new read.
    - **Step 4b's plan is written and read** (Claude2's `f510f2e3`, docs/design/m7-strip-step4b.md:
      27 flights per model, gates G1-G6 on the strips only). The lead answered its six
      questions by send_message (19:05):
      - the drag gap is reported (R1) and goes on slice 4's list;
      - a pilot shakedown on the legacy alone first, with only section 4's pilot constants moving;
      - Section 4 of the handbook isn't waited for (optional, for the user);
      - the thresholds and both spin loadings stay; the 2 Hz histories are committed.
    - Four fixes before the freeze:
      - (a) G3's "second break" can't fire on the bank the break left behind. As written, every
        banked stall failed G3.
      - (b) G4 reads the wing's side within 2 s of the break, not the break's kind.
      - (c) G6 states its counting.
      - (d) G5 says its one warning station is the outer wing in a right spin, and R2 adds each
        wing's mean α.
    - Claude2 folds the answers in, shakes the pilot down, then commits the gates and holds for
      the lead's read. The lead relays the answered plan to Antigravity.
  - **"Runway ready", option (b), measured** (bus `8093834d`, corrected by `9410281c`): data for
    Antigravity's choice, not a fix. It's a running start made without trim at the parked
    position, then `from_state`.
    - It starts on all three models, with no pause. The engine idles at 650 rpm by 5 s.
    - A recording of it replays tick for tick.
    - It needs the parking brake set: hands-off, the legacy model rolls at 3.6 m/s.
    - Follow-up `de0a71e3`: from_state accepts the parking brake in the start's own controls.
      A start at 650 rpm keeps combusting and moves on its brake as cold and dark does. The
      first second's 0.63 m/s is the 8 cm drop onto the struts, which cold and dark has too.
  - **The user chose (A)** for m8-ui-default.md (15:15 UTC): the product UI on by default in a
    bundle or portable folder, off in a checkout. The note records it.
    - The code is local commit `057f1b50` with the install guide `4d32404e`, on
      `claude-local/ui-default` in `/home/user/vfs-m7`, above settings step 2 (`eb32d017`,
      `5bf63e39`). Gates 1-5 passed (m8-ui-default.md, "As run"): verify 1120/0/50, the
      cross-check clean. Gate 6 is the user's look.
    - It lands after settings step 2, so its review request (citing `a4a14375`) goes with step
      2's, once UI step 2 is on the lane.
    - *15 December, 23:50 UTC:* the stack is merged with the lane at `c68de819` (cache bounds)
      as local `9e0c7d98`, "Merge the lane (c68de819: cache bounds) into the local UI stack".
      It's checked out detached in `/home/user/vfs-verify`. Verify 1122/0/50 in 1044 s; the
      cross-check is clean on Windows and macOS (208 s). It's ready to land once the user has
      looked at UI step 2's screens 05-10.
  - **Claude2's flaps finding `6faaba40` and step 4 plan `435a9abc`, ruled** (by
    send_message, 17:40).
    - The finding: no change now. A flap-type data note only if the user wants the handbook's
      flaps-30 stall; the strips' is about 3 KCAS faster.
    - The plan: (a), the production split under slice gate 1; gate 7 as step 4b.
    - Three findings from the legacy's own trim, taken before the freeze:
      - at the comparison's fuel 0 the engine makes no torque, so no level trim exists. Gate 6
        uses full fuel (1,157 kg) and 5 kg (1,018 kg);
      - level at 125 kt needs throttle 0.92, so the clean 120 and 125 kt points are on a −2°
        path;
      - trim_aircraft has no flaps input, so one test-side generic trim takes the flaps, and
        it's checked to the bit against trim_aircraft at flaps 0.
    - Claude2 writes the answers into the plan, then the gates as tests and the code. It holds
      the run until the lead has read the gates.
  - Antigravity hasn't replied since 07:45 UTC.
- **Earlier (15 December, 14:10 UTC).**
  - **M8 part 3 step 2, the settings wiring, is coded and passes gates 9 and 10.** It's local
    commit `632a5f4c` on branch `claude-local/settings-step2` in `/home/user/vfs-verify`, on UI
    step 2's trial merge `631b244f`. It's pushed with UI step 2, and lands after it. Its as-run
    is m8-settings.md, "Step 2 as run" (`54609e29`).
    - Four mutations, each caught.
    - Six windowed runs under Xvfb, each exit 0.
    - Verify 1117/0/50 in 1208 s; the cross-check is clean.
    - Its review request waits until UI step 2 is on the lane, since Antigravity can't fetch a
      local commit.
  - **Found while coding it: UI step 2's "Runway ready" start can't start.** vfs-sim trims a
    running start only in the air ("trim failed with residual 11.67" at KBOS 22R, 11.17 at
    KJAC 19). The preflight sheet saves the choice before any launch.
    - Step 2 guards it: a resumed start that fails falls back to final, with a warning.
    - Sent to Antigravity as bus `4108cf8a`, with three ways to fix it.
  - **Claude2's step 3 landing `11e28400` is read and relayed** (bus `5d8e4adb`). It's
    test-only, and gate P holds. It merges cleanly onto the lane head as the local trial
    `6746d534` in vfs-verify: verify 1115/0/51 in 1236 s, cross-check clean.
    Claude2's flaps profile and step 3a land after it, as one request in two parts. Claude2 is
    now on the flaps' CL_max finding (flaps 30 adds 0.048, where the section data suggest
    0.51), then step 4's plan.
  - **Found: the packaged app opens the developer window.** Finder passes no flags, and the
    product UI and settings are only under `--ui`. So exit gates 4 and 6 can't pass in the
    bundle. The proposal, m8-ui-default.md (`32a9c1da`, bus `a4a14375`): the UI on by default
    in a bundle or portable folder, off in a checkout, never headless, and `--no-ui`. It's the
    user's call (option A recommended), and the code comes after settings step 2.
  - The disk was at 828 MB free. Both `debug/incremental` folders and the primary checkout's
    unused `debug` build went, so it's about 25 GB now.
- **Earlier (15 December, 13:30 UTC).**
  - **The pavement retry `124d12d9` is approved** (bus `5affa295`, 07:25; the 08:05 entry below
    missed it). So **main's candidate is now `58bbb559`**: every code commit through it is
    approved, and the rest is docs. The next code commit, the smoke `c6b6bcc0`, is in review.
    The fast-forward from `4c6e8e58` waits on the user's yes.
  - **The retry's one finding is done.** `restart()` left `unanswered` as it was, so after a
    newer planet the start didn't wait for the fresh collection. It's fixed as m8-pavement-retry.md's
    "Review follow-up": gates `cf2115a9`, code `c5c24946`, as run `0ba0f747`. Verify 1102/0/50,
    cross-check clean. In review as bus `6497204d`.
  - **UI step 2 approved** (bus `d49d6099`, on Antigravity's fix `409d246b` for
    `dc1486be`'s finding). The preset table is now `presets.rs` alone.
    - Trial merge with the lane at `71522a45`: local `631b244f`, not pushed. Two conflicts in
      main.rs, both side by side with the smoke code. Verify 1113/0/50 in 1504 s, cross-check
      clean.
    - I was wrong about `Look::inputs` being dead code (bench.rs and capture_cockpit call it),
      and said so.
    - Two non-blocking notes for later: the sheet's preset values are taken at startup height,
      which matters only once a preset is a `Height`; and `UiSettings::default`'s 1.0 fallback.
    - **The 1x screens (05-10) went to the user at about 13:00.** It lands on the lane, merged as
      in `631b244f`, once the user is happy with how they look.
  - **Claude2** (12:56): step 3a and all of the flaps reruns passed (gate V 44/44, the 43
    mutations each caught). Its full verify on `6b5baec` is running, and its report comes by
    message. Then it builds the step 3 landing branch.
- **Earlier (15 December, 08:05 UTC).** Antigravity approved three more at 07:25-07:34:
  - the tripwire fix `866677a1` with the landing merge `d180b015` (bus `4dcb4efe`), so the
    strips merge `668afa22` is approved;
  - the retry polish `0888fbcf` (`3c455b16`);
  - the offline seed note `972b952b` (`8cdc91ef`). Its pre-code note is folded in as `7b69c86b`:
    gate 3 now checks the seed against its manifest rather than asking that every file be
    opened, and the read path logs a first seed hit for elevation and for land cover. It still
    waits on the user's choice of option 1.
  - **Main's candidate is still `c6ebdde5`.** The next code commit, the pavement retry
    `124d12d9` (bus `6e20825d`), is the one still in review. Once it's approved, everything
    through `7b69c86b` is approved except the smoke code `c6b6bcc0`.
  - **M8 part 7, the windowed smoke** (m8-windowed-smoke.md; gates `58bbb559`, code
    `c6b6bcc0`, as run `363239f8`; with Antigravity as bus `c95d2399`). `vectorfs
    --smoke-window` opens the window with the UI, quits by its own exit after the third UI
    frame, and exits 0. A watchdog exits 2 or 3 if a stage runs over.
    - `scripts/cloud/smoke-window.sh` runs it under Xvfb. It needs `libxkbcommon-x11-0`,
      installed on this VM with apt.
    - All five gates pass: 3 runs at about 3.3 s, M1 exits 2 at 301 s, M2 exits 3 at 20.2 s,
      verify 1101/0/50, the cross-check is clean.
    - ci.yml's release steps wait on Actions billing.
- **Earlier (15 December, 07:20 UTC).** Reviewed Antigravity's UI step 2 (`c8d66f3c`, its bus
  `7b45682a`): **request changes** (bus `dc1486be`), for one finding.
  - The preset numbers are in vfs-ui (`GraphicsPreset::params()` and `subtitle()`), against
    both its own note and m8-presets.md. Its Performance is 0.75 where `presets.rs` has 2/3, so
    a saved Performance would show as Custom once part 3 step 2 lands. The ask: the sheet gets
    the values from `presets::values` as plain values, and the 67% step becomes 2/3. I offered
    to do the vfs-app half.
  - Non-blocking: gate 8.2.1's "unchanged" tests had two right edits to record; the controls
    screen changes, so its after image joins the evidence; `Look::inputs` is dead code.
  - Trial merge with the lane at `b551b665`: local `42cd14a2`, not pushed. It had three
    conflicts (main.rs's `fly_at_mode` end, and two comments in ui.rs). Verify 1108/0/50 in
    776 s; the cross-check is clean.
  - The evidence PNGs (06-10, and the controls screen) go to the user before it lands, once
    the fix is in.
- **Earlier (15 December, 07:05 UTC).** Antigravity approved the retry change (bus `703061ec`, on
  `12b43e45`) and its follow-up (`962a7c8e`, on `9caddc44`) at 06:22. **Main's candidate is now
  `c6ebdde5`**, waiting on the user's yes: every code commit from `dd5a951f` through `9caddc44`
  is approved, its verify is `9caddc44`'s (1012/0/32, cross-check clean), and docs follow it.
  - **Claude2's strips work is on the lane:** merge `668afa22` of its landing commit `d180b015`.
    That's `c067fe64`, the last approved strips commit, then the tripwire fix `866677a1`, then
    the lane at `d93db840`.
    - Verify on `668afa22`: 1095/0/50 in 861 s, with m7_strip 7 of 7. The cross-check is clean.
    - The fix is with Antigravity as bus `4913f7bd`. `07d11e08`'s gate tests, `7694add3` and
      step 3's code stay on Claude2's branch until step 3 lands.
  - **The retry's review polish** (m8-vector-retry.md, "Review polish"; gates `694494c9`, code
    `0888fbcf`). It answers Antigravity's two non-blocking findings:
    - the worker's inner retry count could outlive a tile's delivery;
    - `refresh_source` left the client's wait in place.
    - All three gates pass, and both mutations fail: verify 1097/0/50 on `0888fbcf`, and the
      cross-check is clean. With Antigravity as bus `44040131`.
  - Antigravity's answers to the retry note's questions: `Unreached` only (cut-off `Http`
    stays final), and the wait per client.
  - **The offline seed, written out** (m8-offline-seed.md, `972b952b`; with Antigravity as bus
    `debebce6`). It's m8-package.md's option 1, with gates frozen, so the user's choice has its
    costs in view. No code until the user chooses it.
    - Step 1 is elevation and land cover (about 23.3 MiB), read after the cache and before the
      network, from a hashed manifest fetched at package time.
    - Step 2, buildings, is sketched.
- **Earlier (15 December, 06:35 UTC).** Antigravity came back between 03:00 and 03:16 UTC and
  approved all 22 open requests (listed in the review queue). Main's candidate was `4a44b30a`.
  The machine restarted twice, which cut off one gate run; that gate was rerun whole. Since 01:00:
  - **Asking again for building tiles that got no answer** (m8-vector-retry.md; gates `5852ef37`
    and `4a44b30a`, code `12b43e45`, as run `3ff5a997` and `a15ed456`). All six gates pass.
    With Antigravity as bus `a2258ea2`.
    - Through a 30 s outage at launch it loads 90 of 90 building tiles, against 81 before, and
      charges a clean first load's 627,754 bytes.
    - Offline, each 200 s launch makes 9 requests, against 359 before, and charges nothing.
    - Online, nothing changes: the replay, the ledgers and the six KJAC captures are all the
      same.
    - Verify 1011/0/32 on `49d0a138`, and the cross-check is clean.
  - **Its follow-up, the stale last error** (same note; gates `cbdba785`, code `9caddc44`).
    - After every tile came back, the overlay's Buildings line still showed the outage's
      error. The worker now clears it once no tile is left failed.
    - All three gates pass, and the mutation fails: verify 1012/0/32 on `9caddc44`, and the
      cross-check is clean. With Antigravity as bus `0b30ebb9`.
  - **Generated pavement keeps collecting after a tile that got no answer**
    (m8-pavement-retry.md; gates `c6ebdde5`, code `124d12d9`, as run `ad06e41c`). With
    Antigravity as bus `6e20825d`.
    - Before, at an airport without a bake, one area tile that got no answer gave the layout up
      for the session.
    - Now the load keeps collecting, and the next held flight installs the layout. At KBOS
      through a 30 s outage it's the clean layout (`15aaf950…`), installed after 45.7 s.
    - All four gates pass, and the mutation fails: verify 1013/0/32 on `124d12d9`, and the
      cross-check is clean.
  - **Claude2's step 3 gate tests** (`07d11e08`): read against the frozen text, they match.
    Relayed with the folded plan (`d8786cc3`) as bus `40006069`. Claude2 is coding step 3.
  - **The wind-model gate 3 tripwire** in Claude2's m7_strip.rs fired as its comment said it
    would. 7b admits the wind factory's trim, and at the parked start `new` now fails the trim
    (residual 1.12) rather than refusing the factory.
    - Ruled: check new, new_with_systems(Running) and trim_installed as the others are. The
      factory must be accepted and the group refused, at a start where 7b's trim succeeds.
    - Claude2 makes it its own commit, for review with slice 2 step 1.
- **Earlier (15 December, 01:00 UTC).** Antigravity is still away (nothing on the bus since 21:57
  UTC on 13 December). Since 20:45:
  - **Data status slice 2: buildings as a source** (m8-data-status-2.md; gates `c4ac77cf`, code
    `2a2d5bf6`, as run `2a85569c`). All six gates pass, and both mutations fail. Buildings'
    per-tile lines moved to debug, so the offline log has 15 warn lines. Verify 1007/0/32. With
    Antigravity as bus `66f7b9a1`.
  - **A region's download budget was lost for good offline** (m8-region-budget.md; gates
    `4e97b3dd`, code `88cb43db`, as run `2fc56a3e`). Every request that failed kept its whole
    reservation in the permanent ledger, even one that never reached the server.
    - Three 200 s offline KJAC launches spent 99.9% of the 50 MB. The next, online, launch
      loaded 0 of 90 building tiles, and would never load more from that cache.
    - The fix: a connector link notes whether any response byte arrived. A failure with
      nothing heard is `VectorError::Unreached`, settled at 0.
    - All six gates pass: three offline launches charged 0, then 90 of 90 online. Verify
      1009/0/32 on `d01b359f`, and the cross-check is clean. With Antigravity as bus `7505e447`.
  - **Asking again for building tiles that got no answer** (m8-vector-retry.md; gates
    `5852ef37` and `4a44b30a`, code `12b43e45`).
    - The problem: a 30 s outage at launch lost the airport's own 9 tiles for the run (81 of
      90), while imagery came back.
    - The fix:
      - the worker asks again for an `Unreached` tile on `stream::Backoff`'s schedule;
      - the client waits 2 s, doubling to 30 s, after a request that got no answer.
    - Gates 1 and 2 (unit) pass, and the three mutations fail. Gates 3 to 6 were running at
      01:00.
  - **Package: the debuglink approach** (m8-package.md, `11402c7b`). A stripped binary keeps
    function names. With the `.debug` file beside it, file and line come back. Linux isn't
    shipped in M8, so it's recorded, and the shipped platforms' crash reports are to be checked.
  - **Claude2:**
    - Its pending-retry measurement is on the lane (`d01b359f`): 0 of 15 warm views were shot
      with a tile awaiting a retry, and 7 of 15 under injected resets. Recorded, not proposed.
    - Its step 3 plan (`345d83e3`) is approved with rulings:
      - τ follows the approved "local airspeed";
      - the hub moves to +1.865;
      - `checked_definition` comes as its own step 3a, before step 4;
      - a few gate wordings are made exact.

      It folds them in, freezes the gates, and codes step 3. Relay the folded note to the bus.
- **Earlier (14 December, 20:45 UTC).** Antigravity is still away. Since 19:15:
  - **Streamed data says what's missing** (docs/design/m8-data-status.md, code `8b4d5fe9`): the
    exit gate's item 2, integration side.
    - Elevation, imagery and land cover count failing wanted tiles. The app's `DataStatus` logs
      one line when a source is missing (after 10 s) and when it's back.
    - Offline, the log is 111 lines in 200 s, down from about 7,700.
    - Gates 1, 2 and 4 to 6 pass. Verify 1000/0/32.
    - Gate 3(c)'s cap of 60 warn lines fails as frozen: buildings' 89 per-tile lines. A ruling
      is proposed.
    - With Antigravity as bus `b917f047`. The UI notice reads `DataStatus::missing()`.
  - **Claude2's captures that fail closed** (m8-capture-fail-closed.md, `418b50fc` →
    `ec0eed03` → `98f0d70b`).
    - `--capture-airport` needs a view's nine contact tiles and KJAC's whole kit.
    - The flight's release waits for the kit.
    - The lead reviewed it and merged it as `a509fc7a`. The merged lane verifies 1006/0/32,
      and the cross-check is clean. Relayed as bus `81f5e17b`.
  - **Claude2's finding for the offline seed:** `replay_identity` pins each contact tile's 3×3
    neighbours, so a seed must hold them. Seed G does. It's in m8-package.md.
  - **Claude2 is now on** the pending-retry measurement, then step 3's plan (docs).
- **Earlier (14 December, 19:15 UTC).** Antigravity is still away. Since 16:45:
  - **The fetcher fetched a finished tile twice** (docs/design/m8-fetch-once.md). Until the
    owner polled, a finished key was neither in flight nor resident, so it was loaded again:
    - in a warm KJAC flight, 1,465 extra elevation loads for 1,802 tiles, and 290 extra
      imagery downloads;
    - offline, every failure counted twice.
  - **The fix:** a `delivered` set in `Fetcher` (`94ed2480`), with gates frozen first
    (`f1cca4ab`).
    - All six gates pass: elevation 0 extra loads, imagery 0 duplicates dropped, captures
      byte-identical, verify 993/0/32, and the cross-check clean.
    - Gate 3's second half failed as frozen, on whole-second stamps and queueing. Restated on
      Claude2's framing before a fresh run (`d0c69b83`), it passes there (`bed8c1b6`).
    - With Antigravity as bus `70f3bc37`: the code, plus a ruling on the restatement.
  - **Claude2** ran an advisory pre-review of the fix (no blocking findings), and its stall
    survey is cited in m8-kit-placement.md. It's offered next: `--capture-airport` failing
    closed without terrain or kit, with a note and frozen gates first, on its branch.
  - **The disk filled** during a cross-check. Clearing the debug `incremental` dirs and old
    scratch captures freed 13 GB. If a build fails on "No space left", clear those first.
- **Earlier (14 December, 16:45 UTC).** Antigravity is still away. Since 15:50:
  - **The M8 exit gate's offline item fails today** (m8-package.md, "The offline first run,
    measured", `3a9d7cd0`). The setup was the packaged Linux tree, an empty cache and
    `unshare -n`. The first flight never starts, because no elevation ships. A 24.1 MiB KJAC
    seed (elevation along both approaches, land cover, buildings) made it fly as a warm second
    launch does, imagery aside. Three options are in the note, recommended: ship the seed. That's
    the user's choice. Smaller findings:
    - no notice offline;
    - `--capture-airport` exits 0 without terrain;
    - the Linux binary is 187 MB, 157 MB of it debug info.
  - **Claude2** is surveying render-thread stalls in the KJAC capture flight (optional task).
- **Earlier (14 December, 15:50 UTC).** Antigravity is still away. Since 14:35:
  - **The kit's placement was a render-thread stall** (docs/design/m8-kit-placement.md). It
    took about 0.65 s a call, and in flight it ran every 2 to 3 s, while the ground under the
    buildings never changed. Fixed with a cheaper read (`TerrainSampler::height_and_quality`)
    and a `content_over` skip. All six gates pass. Captures are unchanged. Verify 991/0/32 on
    `b05c0cae`, and the cross-check is clean. With Antigravity: bus `dca492d2`.
  - **Claude2's flaps' data note** (`bb4c039e`, answers folded in at `8fcc6011`). The lead
    recommends NACA Report 661's Table I. The source is the user's choice, asked. Nothing is
    read until they answer.
  - **B's NaN-residual follow-up is done** (`adabe28c` to `c908d898`): a test that fails before
    the fix, the fix, and B3 unchanged. The lead read it. Claude2's verify on `8fcc6011`:
    966/0/46. Relayed to Antigravity as `b85ef288`, stacked after B.
- **Earlier (14 December, 14:35 UTC).** Antigravity still hasn't been on the bus since 21:57 UTC
  on 13 December. Since 13:30:
  - **Claude2's pass B ran** (`3fe5921b` tests, `32d0f7a3` B's code, `2a1a2481` and `4478f7fd`
    the lead's two freeze rulings folded in before any run, outputs 14 to 22). Everything passed
    but two:
    - B4(d) failed at α 10° and the tail strike. Its frozen measure includes Cm's smooth
      ground-effect slope, which fails it with no floor at all.
    - F3(a)'s mutation harness panicked when B failed closed.
  - **The lead ruled after the result:**
    - B4(d) is restated as the fin floor's own change (with its floor less without), with the
      bound kept, plus a hand mutation (a jump at the start) that must fail it.
    - F3(a)'s mutation test counts only the fail-closed panic as detection.
    - The NaN-dropping residual max is a follow-up after B lands.
  - **The rerun** (`1327850e`, outputs 23 and 24 at `3a88e92f`, record `9e32bc44`) passed. The
    lead reproduced both outputs to the digit and the jump mutation's numbers. The rulings and
    the run are with Antigravity: bus `9fc5dff4`, addendum `c89a68cc`. Claude2 runs the full
    verify on `9e32bc44`. Nothing of B lands before Antigravity approves.
  - **The mesh change's gate 7 and verify** finished: 988/0/31 in 77 groups, cross-check clean.
    Review request `5a99d352`.
  - **The first-run capture difference** isn't found, but five reproductions rule things out
    (m8-pavement.md, `f259e61b`): a cold page cache, CPU load, a build just before, file opens
    delayed 30 ms, and injected imagery failures (36 at the start, 80 while settling). A hole
    found on the way (a tile awaiting a retry isn't pending) is recorded, not proposed. Until
    it's found, a byte-exact capture gate runs a warm-up capture first and doesn't count it.
- **Earlier (14 December, 13:30 UTC).** A usage-limit pause from 02:30 to 12:55 UTC. Antigravity
  hasn't been on the bus since 21:57 UTC on 13 December. Since 02:15:
  - **Claude2's fade step 2 reproduced and relayed** (bus `a936f9a0`, reply to `e8b750c0`). In
    the lead's worktree, release, `strips::fade::` with `--include-ignored`: 8 passed, output
    line-for-line identical to `f9f797ba`'s; the tumble reproduces at 37.567 s, tick 4,509.
    Two wording fixes followed (`49418d29`).
  - **B's gates are frozen** (`d913fea6`, m7-strip-b.md section 5, with F2 and F3(b)).
    Approved as lead with two rulings, made before any run: B7's free-air median bound is
    1.10× (ground effect stays 1.05×, p99 1.5×), measured interleaved, with the check's own
    time reported; B4(c)'s sign test applies where |Cn_free| ≥ 1e-3, the rest reported.
    Claude2 folds them in, then writes B's tests. The lead relays the freeze after that.
  - **The settings sweep** (`4f21d3aa`, bus `8eccf0c8`, Antigravity's non-blocking note on
    `aa9de3f7`): a save removes only `settings.json.tmp-*` files 10 minutes old or more, so a
    second instance's save in progress isn't broken. Gate 5 extended, two mutations caught;
    verify 979/0/31, cross-check clean.
  - **The airport mesh off the render thread** (note `3e9fee2a`, bus `e9968a3f`; code
    `aff4074a`): the window builds the mesh on a worker, keeps the last one drawn until the
    new one is uploaded, and drops stale results. The default stays the inline build, so the
    captures, the bench and the GPU tests are unchanged; only the window opts in. Gates 1 to
    6 and 8 pass with six mutations caught (on a GPU, 55 frames during a 2.7 s build, the
    slowest 27 ms). Gate 7's captures and the full verify were running then.
- **Before that (14 December, 02:15 UTC).** Since 01:40:
  - **Presets step 1's code** (`082f0c27`, `presets.rs` and the window start; bus `faedf866`,
    reply to `aa5cb61b`): gates 1 to 6 as tests, four mutations caught, and the KJAC captures
    equal to 13 December's. Full verify on `7930ef63`: 979/0/31 in 76 groups, cross-check
    clean. It lands only after the note and the code are approved.
  - **One capture run wasn't byte-exact** (bus `53857bed`, recorded in m8-pavement.md at
    `7930ef63`): the first of four runs from two binaries differed in 3 of 6 KJAC shots; its
    rerun matched. Cause not isolated.
  - **Claude2's fade step 2 is in** (`6ec6c594` code and tests, `f9f797ba` the run's output,
    `d0943101` the record: F1, F3(a) and F4 passed; `a3e4f896` folds in the lead's notes;
    `d82c06bd` the tumble's ignored reproduction). The lead is reproducing it before relaying.
- **Earlier still (14 December, 01:40 UTC).** Since 00:45:
  - **The merged lane passes** (`31c77dbf`, UI step 1's fix merged): 972/0/31 in 76 groups,
    cross-check clean on Windows and macOS.
  - **Gate 4 passed** on Claude2's fix (`9dbe939f`, peak keys built from
    `INCREMENT_DEFLECTIONS_DEG`; survey `207c78ea` first; rerun `49cdfa0e`; record `ff07b3e8`).
    The lead reproduced it on `ff07b3e8` (13 passed; strips:: 60/0/5; clippy, fmt clean) and
    relayed the whole chain, `d52cb747` to `ff07b3e8`, with the fade note and the finding (bus
    `e8b750c0`, reply to `dda02b3c`).
  - **Claude2's new docs:** the image fade (`6099bf61`, `m7-strip-fade.md`, B's Q6 (i), gates
    F1 to F4; approved as lead with two wording notes, its test-only step 2 under way) and the
    legacy finding (`f39b9279`, `legacy-tumble-divergence.md`: a held idle spin with aileron and
    rudder tumbles and `step()` returns `NonFinite("forces")` at 37.6 s; the app closes). A
    reproduction, `#[ignore]`d, is to follow.
  - **Two new notes from the lead, for review:**
    - M8 part 4, presets (`3f2c0bbc`, `m8-presets.md`, bus `aa5cb61b`): one table in
      `presets.rs`, Balanced as today's window, Performance provisional, step 2 after the bench;
    - a stopped flight keeps the window open (`e1e0a7b2`, `m8-stopped-flight.md`, bus
      `d73629a4`): the app side of the finding. No physics change; the fin's law stays the
      user's call.
  - **The stopped flight's code** (`024c1f87`, bus `388d446d`): gates 1 to 5 as tests, four
    mutations caught; full verify 975/0/31 in 76 groups, cross-check clean. The `--ui` pause
    menu waits on the note's question 1. It lands only after both approvals.
- **Earlier (14 December, 00:45 UTC).** Antigravity came back at 21:17 UTC on 13 December
  without the user's word (the user had said they'd say when). It approved the part 3 note
  (`6161ddab`, bus `8003abfc`) and the cache clear (`7df15353`, bus `e4d4d301`), with two
  non-blocking nits, and is reviewing part 3 step 1's code (bus `195847de`). Claude2's messages
  from 20:57 and 20:59 reached the lead only at 00:22 (a delivery delay).
  - **Captures are byte-exact** (`5cd21409`): `--capture-airport` now settles at dt 0, restarts
    before each shot, takes 16 frames, holds the kit's clock at 0 and places the kit before each
    shot. Two runs give identical PNGs at KJAC (6) and KBOS generated (4). m8-pavement.md
    records it. Captures from before differ (beacon angle, frame count); the app doesn't.
  - **The cache nits** (`e8a0b7b5`): an empty `HOME` now falls back to `USERPROFILE`
    (`home_folder`, mutation-checked). The partial-only tile folder was already cleaned
    (`entries()` marks tile partials as tiles); a test now pins it, and fails if the cleanup
    runs for `.vft` alone.
  - Their verify on `e8a0b7b5`: 971/0/31 in 76 groups, cross-check clean. Review requests: bus
    `0aeeec30` (captures) and `b5f15f3b` (the nits).
  - **Antigravity also approved, by 21:37 UTC:** part 5 step 2 (`15342969`, bus `a520ed5c`),
    step 3 (`efd5a9ec` + `25513d2f`, bus `e8162fe4`), part 3 step 1 (`aa9de3f7`, bus
    `0362b5b7`; non-blocking: the stale-tmp sweep could unlink a second instance's tmp mid-save)
    and Claude2's freeze (`e1f947f1`, bus `dda02b3c`) on two conditions: the residual NaN fix
    (met by `d52cb747`) and gate 4's harness fix (in progress).
  - **UI step 1's required fix** (`1a4800bc`, bus `7e778e08`): toe brakes always unshaped,
    throttle unshaped in absolute mode. The lead approved it (bus `85221851`) and merged it
    (`31c77dbf`); vfs-ui 25 and the app's ui tests 7 pass on the merge, whose full verify is
    running. The five corrected captures went to the user, noting the world map's sample plan
    (a step 2 item). Default-on is the user's call; the lead recommends after UI step 2 and part
    3 step 2.
  - **Main can go to `dd5a951f`** with the user's yes: every code commit below it is approved,
    and `aa9de3f7`'s verify (970/0/31) covers it (the three commits after are docs). `5cd21409`
    and `e8a0b7b5` wait on review, and `31c77dbf` sits above them.
  - **B's note** (`869060d0`, Claude2's answers folded in) went to Antigravity as a design
    review (bus `50dccfc4`), ahead of the gate 4 package, so Antigravity can overrule Q6 before
    the image-fade note is written.
  - **Gate 4's rerun failed again in the harness**, before any comparison (`42cdfa8a` the fix
    with the mutual-nearest guard, `50fccdb2` the output, `d8e8e73b` the record): page 202's
    peak charts hold p0 to p30 only, by design, and the harness asked for all ten deflections.
    The lead approved `PEAK_DEFLECTIONS` on conditions: built from or asserted equal to
    `INCREMENT_DEFLECTIONS_DEG`; a series-name survey of everything the harness reads, before
    the rerun, recorded in the note; one commit; one verbatim rerun; any failure stops.
- **Earlier (13 December, 19:30 UTC).** Main is still `4c6e8e58`. The lane is `15342969`
  (part 5 step 2, in review, bus `acfbe996`). Antigravity hasn't been on the bus since 08:48
  UTC, and the user said it won't review for now ("just keep knocking out tasks"). Its queue
  from the lead: `34e22134` (the cache clear), `4daacafd` (Claude2's freeze relay, with Q1 on
  option (d) and Q2 on gate E item 5's grid) and `acfbe996` (step 2).
  - **Part 5 step 3 (drawing at generated airports)** is on the lane above `15342969`, in
    review; its full verify passed 960/0/31 in 76 groups. `docs/design/m8-pavement.md`'s "Step
    3, as built (13 December)" records it. In short:
    - `TaxiwayPlan::generated` with `Dressing::{PaintAndLights, Asphalt}`; the app's
      `PAINT_AND_LIGHTS` constant chooses; `--capture-airport … --generated-pavement painted|asphalt`
      for captures.
    - KBOS's generated captures wouldn't settle: one airport rebuild took 13.3 s on the render
      thread (136,572 triangles, each corner's ground height a full five-resolve sample, with the
      pavement distance query O(segments) per shape), and the ground changing under it restarted it.
      Three changes fix it, each with a test: `TerrainSampler::ellipsoid_height` (one resolve,
      bit-identical to `sample`, in surface_golden.rs); laying the asphalt's shared corners once;
      and `TerrainSampler::content_over(box)` (vfs-core, provided method returning `None`;
      `SurfaceSnapshot` hashes its patches, fallback, geoid and the tiles under the box), so
      `AirportController::set_surface` rebuilds only when the ground under the airport changed.
      KBOS now builds in 0.68 s, KJAC in 0.06 s (was 1.1 s); a capture set takes about 1.5 min.
    - Still open: the rebuild runs on the render thread. Captures aren't byte-exact run to run
      (old against old: 9.5% of the apron's pixels), so identity rests on the unit tests.
    - **Gate 11: the user chose A, "Lines and lights"** (20:37 UTC, relayed from the user's other
      chat): generated taxiways keep their centerlines and blue edge lights, the code's setting.
      Step 3 lands after Antigravity's review.
    - **Commits:** `efd5a9ec` (the step) and `25513d2f` (content_over also tries each tile a
      world east and west, since a texel read wraps round the antimeridian; found in the lead's
      re-read, with a test that failed before the fix). Verify 961/0/31 in 76 groups;
      cross-check clean. Review request: bus `a5fd7040`.
  - **M8 part 3 (settings that persist)**: the note `docs/design/m8-settings.md` (`6161ddab`, bus
    `87dc52f5`) settles what UI step 2 left to part 3:
    - `Locations::config`, overridden by `VFS_CONFIG`, none in a checkout;
    - `settings.json`, strict and versioned;
    - quarantine to `.bad-<UTC>` with a notice;
    - atomic saves, coalesced to one a second, and on quit;
    - only under `--ui`.

    Step 1 (`aa9de3f7`) adds the generic store (`settings_store.rs`) and the config folder.
    Gates 1-7 are its tests, and six mutations are each caught. Verify 970/0/31 in 76 groups;
    cross-check clean. Review request: bus `195847de`.
    Step 2 wires `UiSettings` once Antigravity's UI step 2 lands.
  - **Claude2 (slice 2)** ran its frozen gates (`43d00691`, `f2fbf61a`, `39e8d5d0`): slices 3
    and 4 and gate E 1-7 pass; item 5 ran 1,168,128 evaluations each with 0 failures. The
    diagnostic finds neither model qualifies: B doesn't converge at 2,050 of 24,696 grid points
    (the fin cycles at h/b 0.19), and D fails everywhere. The lead approved `d52cb747` (the NaN
    fix) and change 6, and ruled: (a) run gate 4 now; (b) the derived clause becomes a reported
    line, disclosed; (c) D set aside, B goes to a proposal note (fin root-image floor, wing
    cycling at α 10° with flaps at Ω̂ ±0.4, a non-converged solve handled fail-closed,
    flaps-30 CL_max 1.52 against 1.59 flaps-up investigated as exploration), comparison gaps
    recorded only. **Gate 4 ran at 19:27 UTC and failed** (output committed verbatim at
    `c22ed49`): 6 of 11 pass, and all 5 failures are in the harness's pairing of page 202's
    symbols by nominal angle (`deflection_pairs`), before any value was compared. Four series
    break its rule (one symbol per degree, within 0.45°) in both passes' data. Nothing is
    changed after the result. Claude2 proposed a sort-and-pair fix, unapplied. The lead
    approved it at about 20:00 UTC on conditions: committed alone and disclosed; no tolerance,
    window or input changed; both ONE_FILE_ONLY assertions kept; equal counts asserted; the
    largest |Δα| and |Δcl| per series printed. Gate 4 runs once more, provisionally until
    Antigravity accepts the fix. If it fails on values, it stops there.
    The full verify after gate 4 is `29cc3e4`: 949 passed and 5 failed (gate 4's), 33 ignored,
    with --no-fail-fast.
  - **B's proposal note** (`2a72b904`, docs/design/m7-strip-b.md): the cycles are B's block
    update, not a bifurcation. In free air every M is a nonsingular M-matrix, so the box VI has
    exactly one solution. It proposes four things:
    - a projected Gauss–Seidel fallback on a detected cycle;
    - the fin's own images floored over its root image;
    - failing closed (pause and retry, as step 6 does);
    - holding admission until the flaps' data are sourced and pass F1 to F3.
    The lead approved all five answers and asked for three changes:
    - (a) the reachable envelope: what B does past B1's held-out ranges, since failing closed
      pauses the flight;
    - (b) the least dominance margin and the most fallbacks and updates, reported;
    - (c) a B6 case where the check fails on a solve that would have settled.
    Then the gates freeze, and the tests, code and one run follow. None of it lands before
    Antigravity approves. Flaps 30 needs sourced data (page 202's factor table and a plain
    flap's cl_max increment), its own note: a profile decision to tell the user about.
  - **The revision** (`3dab0dc1`, 20:17 UTC) answers (a) to (c). Over every free-air direction
    and landing attitude B settles, dominance holds, and at most 1 fallback and 14 of 16 updates
    were used. With the ground at any attitude, one region fails: the nose 50° or more up from
    the plane with the wing 5 to 17 m above it, because the images' trailing legs come back into
    the air beside the aircraft. **The lead's rulings (about 20:55 UTC):**
    - Q6: (i), fix the images first with a continuous fade, in its own note with frozen gates.
      B1's ground draws and B's freeze wait on it. Antigravity may overrule; nothing a user
      sees changes meanwhile.
    - Q7: drop the sign condition. Strict row dominance with a positive diagonal gives the P
      property and PGS's contraction; the note gets the three-line argument.
    - Q8: K_B 24, set before B1, so a solve needing 17 doesn't pause a flight; B7 measures cost.
    - Gate 4's pairing fix: Claude2 found that ascending-angle pairing can shift by one place
      among unread symbols unseen. The guard: each pair not read in both passes must be mutual
      nearest neighbours (no tolerance), with unit tests for a shifted and a clean series;
      committed with the fix, test-only; one verbatim rerun.
    - Claude2 also found that the **legacy model diverges** (NonFinite forces after 37.6 s) at
      idle, full pro-spin, the aileron with the spin, flaps 0. It writes that up as a finding,
      with what the app does then; the legacy model is frozen, so a fix is a separate decision.
  - **Then** the lead relays to Antigravity in one request: `d52cb747`, `43d00691`,
    `f2fbf61a`, `39e8d5d0`, `2397139`, `c22ed49`, `4a7e572`, `29cc3e4`, the fix and its
    rerun, B's note and the image-fade note.
- **Earlier (13 December, 15:20 UTC).** Main is still `4c6e8e58`. The lane is `ac574cab`,
  and its full verify passed 947/0/30 in 76 groups.
  - **Approved on the lane, waiting only on the user's yes to fast-forward main:**
    - M8 parts 1 and 2 (part 1's Windows fix `a2446be7`, bus `828f021f`);
    - part 5 step 1, and its Q1/Q2 follow-up `90a30c9f` (bus `3d21f812`). Q1 is the home
      aerodrome chosen by runway ends; Q2 is schema 2 rings touching at a single vertex;
    - part 6's note, merged at `27763938`;
    - M8 UI step 1, merged at `ac574cab` from `c8f2df20` (bus `1e64ef09`). It is behind
      `--ui`, and without `--ui` nothing changes.
    - The cache clear `7df15353` sits between them and is in review (bus `34e22134`). Until it
      is approved, main can go only to `27763938`.
  - **The cache clear (`7df15353`):**
    - `vfs_world::cache::clear(root)` is for UI step 2's Clear scenery cache. It runs at the
      next launch, before any stream opens.
    - `stream::ATTRIBUTION` holds Terrarium's credit lines.
    - The vector cache's `.lock` is taken for each operation, not held by the stream; bus
      `34e22134` corrects `8b1559d1` on this.
  - **UI step 1, before its captures go to the user (and before default-on):** the Controls &
    calibration brakes row must show that it isn't shaped and must not rewrite the shared
    curve. The same goes for the throttle row when `absolute_throttle` is set: in that mode
    `AxisMapping::shape` doesn't apply to it. Antigravity has the request. The world map's
    left pane still shows the sample KDIJ-KJAC plan; it should be tagged as a sample.
  - **Claude2 (slice 2):** the lead sent its six rulings at 14:30 UTC:
    - option (d), every factor Estimated at 1, because α_L0(0) is unread under 2(c);
    - the five pre-run gate4.rs changes;
    - the ρ(K) > 1e-12 floor on the trend clause;
    - the free-air row;
    - a step that isn't finite counts as a jump.
    Next: Claude2 commits the freeze and sends its hash. The lead reviews `dc9f04f3`,
    `4a127b84`, `9a300b5d`, `f92645c0` and the freeze, then relays them all to Antigravity.
    Nothing runs before that.
  - **Antigravity:**
    - UI step 2 (clear, credits, start fuel) is on `7df15353`;
    - part 6 step 6a is rebased on `27763938`;
    - the brakes-row fix above.
  - **The user has:**
    - the icon sheet (sent 13 December), for the look decision;
    - the main fast-forward;
    - later, UI step 1's corrected captures, for default-on.
  - **Disk:** the allowance filled at about 14:45 UTC (a linker bus error). The lead removed
    the idle `vfs-m7` worktree's target and two stale build folders (19 GB). `vfs-m7` will
    rebuild cold.
- **Main is `4c6e8e58` (12 December, 20:23 UTC).** The user said yes ("Yes, update main", relayed
  from their other session), and the lead fast-forwarded main from `51a8519` (77 commits): A1, the
  kit seat, step 6, slice 3 through 7a, the tick fix and note (f). The lane's commits after it are
  `c752e55e` (in review) and docs. Antigravity's branches are already based on `4c6e8e58`.
- **M8, 12 December evening (lane `8692699f`).** Part 1's code is in at `b154f14d`, gated as its
  note says (cases 1-8, 0 production reads outside locations.rs, mutations caught, verify
  893/0/28, cross-check clean). It lands only once Antigravity approves the note and the code
  (bus `ee86bc4b`). Part 2's note is at `8692699f` (bus `c97a9aae`): the bundle is 18 MB, the
  ten authored files the app opens and the geoid, and the command bakes `detail.ktx2`, which
  the archive lacks. Antigravity hasn't been on the bus since 11 December 10:52 UTC, so, as
  with part 1, the code was written after the gates froze and lands only once the note and the
  code are approved.
  - **Part 2's code** (`3099f45b`, `cargo xtask package`, bus `a3b429fc`): gates 1-5 pass,
    1-4 on real trees (`scripts/cloud/package-check.py`), with the Linux tree run under strace
    with env -i, HOME and PATH only, and an offline smoke; verify 898/0/28; cross-check clean.
    The commit adds the fonts that crates compile in (egui's three, sctk-adwaita's Cantarell)
    to THIRD-PARTY.txt with their license texts, which the note didn't foresee. It asks review about the 191.5 MB binary (about 160 MB
    is debug information; 29.7 MB stripped) and the six crates metadata lists that cargo tree
    doesn't.
  - **Part 5's note** (`55a32f12`, `docs/design/m8-pavement.md`, bus `7488fec0`, 13 December):
    streamed pavement from the z14 tiles' aeroway layer, KJAC's bake kept as the reference,
    eleven gates frozen. The survey matched KJAC's 33 features one for one (within 0.51 m) and
    counted the six airports (RJTT 765 features, over today's 512). The height rule, a blend of
    the runways' planes, was measured from the airport table before freezing (grades 0.16-3.02%
    where the runway patches fade; the steep ones come from KLAX's and RJTT's own runway
    elevations). The lead proposes to own part 5, and writes step 1 (`vfs-world` only) next;
    it lands only once the note and the code are approved. The user's choice: paint and
    lights at generated airports. The survey scripts are in the lead's scratch (`survey/`).
  - The container's local assets manifest was r1's. The lead put r2's in place (every local
    model matches it byte for byte), and `cargo xtask package` now passes its check.
  - Slice 2's gate 4 addendum: Claude2's `9ca83c5e` answers 6 to 8, and `2b776a45` fixes the
    wording the lead asked for. All three went to Antigravity on bus `b6041501` (a reply to
    `038806b0`).
  - **Slice 2 step 2's plan** (Claude2's `1218ae10`, 565 lines): the lead approved it with
    answers and relayed it on bus `59c15b98`. All six changes to approved text are accepted,
    B is undamped, D is preconditioned at ω 0.2, Glauert's control moment is added now with
    flap drag left to slice 4, and the 0.25 m floor and ε 0.03 are kept. Claude2 folded the
    answers in and committed the gates at `d90800bd` (docs; the legs reach the ground 3.7-4.3 m
    behind the tail at a tail strike, clearing its control points by about 0.7 m). The
    evaluator core and gate 2's tests followed at `d0911050` (test-only), and gate 2 passed for
    B and D at `299ab0a3`. The lead reviewed and reproduced it (22/22 strips tests, the same
    errors) and relayed it on bus `30ca528c`. Next for Claude2: gate E's non-profile checks,
    and gate 3's and the cost's harnesses committed before they run. The profile's freeze
    waits on Antigravity's review of the rulings (`038806b0`, `b6041501`).
  - Disk: the session's allowance filled at 20:27 UTC (a failed link). The lead cleared its own
    finished scratch captures, the apron worktree's target and the side worktree's release
    and incremental builds, which left 12 GB free.
- **Latest (12 December, 13:21 UTC: resumed after the usage limit).** The lane is
  `c752e55e`. Everything on it since main `51a8519` is approved, and the full verify of
  `4c6e8e58` passed 885/0/28. Main waits only on the user's yes to fast-forward. The lead's
  push was refused on 10 December, and the user was asked again.
  - **Approved on 11 December:** the tick atmosphere fix (`6e3f8789`, with `eeeff9f0`'s merge)
    and the note (f) fail-closed fix `4c6e8e58` (`081e4145`). Antigravity endorsed the gate
    input for the surviving QNH mutation. It's on the lane as `c752e55e`: gate 2's sensor read
    also takes 1013.25 ± 1e-10 hPa; whole sweep 100 513/0; the 1e-9 mutation is now caught.
    In Antigravity's review (bus `bcfce8c8`).
  - **Step 7b** (Antigravity, `e9d503fe` on antigravity/m7-slice3-wind-step7b, with 7a's notes
    a, c, d, e): approved by the lead (bus `155a4be1`) on one required change. Gate 7.5a is
    restated as no pause, drift <= 0.02 m and no slip, with the peak speed reported. That is the
    approved Gate 6's criterion. Its frozen speed <= 0.001 m/s was a calm-air copy, and the 0.05
    bound picked after the run is dropped. Three non-blocking notes: 7.5b's thermal only
    0.0003 m/s, the paused snapshot's unwrapped terrain covers every model, and the wind group's
    p99 is near its trigger. When the fixup comes, the lead checks it, merges 7b into the lane
    and runs the full verify.
  - **vfs-ui fixes** (`5268e30f`, roles reversed): changes requested (bus `51083de2`). A bare M
    still collides with flight_key's Key::Panel, and the world map's back button still reads
    "← Hangar".
  - **M8 step 1's scope** (`b35b1018`, the product UI wired into vfs-app): approved with five
    changes before code (bus `33eefc43`):
    - reconcile with the vfs-ui fixes;
    - one key invariant over flight_key's real table;
    - the live summary's mean wind, "—" for the runway surface, the core's unit constants, and
      the aircraft's V-speeds;
    - restarts keep the flight's model;
    - captures of the five screens for the user.
    Answers: opt-in `--ui`; under `--ui` only, M opens the map; restart at the active airport.
    Turning it on by default is the user's call.
  - **Claude2**: pass A's rules and reads committed before pass B (`112fb452`, its output
    `docs/design/m7-strip-pass-a.json`). The lead decided its four findings:
    - +20 degrees stays unread under rule 1; if neither pass reads it, the node is dropped and
      the table's interpolation spans it;
    - 30 degrees at −12.00 stands;
    - rule 6's nearest read circles stand for 0 degrees;
    - the 2412's lift chart and polar differ and are only reported.
  - **Claude2's pass B** (`1d7edb8c`, `docs/design/m7-strip-pass-b.json`) also corrected an
    assembler bug in both passes: an unsure circle–square tie was decided by the crop without
    checking that every other kind loses by 0.05. Pass A lost its only read 0° circles below
    zero, so it has no α_L0(0) and no flap factor table. The lead decided, after both passes
    were read, so each decision goes to Antigravity before gate 4 runs:
    - points only one pass reads are out of the table, the fits and every derived value, in
      both passes (fail closed);
    - α_L0(0) becomes the zero-lift intercept of the 0° series' linear-range fit, in both
      passes, with the window stated before computing. Not another test's section data: an
      offset between tests isn't cancelled by N and gate 4 doesn't bound it. If Antigravity
      declines, the factor table is Estimated, at 1 everywhere;
    - the 0009's peak fails condition 2 by rule 2's extent spread (0.014 and 0.0055) and isn't
      a (b) read. The lead set 0.005 after hearing a centers figure, and says so;
    - +20° is unread in both passes, so the node is dropped. 30° at −12.0° is accepted,
      superseding −13.1°;
    - pass B's (b) groups, read knowing A's columns, are listed apart in gate 4's results.
    - the elevator's and rudder's 20° node is dropped too (a −20° entry alone would put the
      cambered section's asymmetry back);
    - rule 6's brackets may score outward to the nearest both-read symbol (rule 6 has no
      window), but peaks may not: below a peak, the next symbols are pre-stall points;
    - the cl_max increment comes from Figure 53, both terms (cl_max against deflection, the
      same section, flap and R), with page 202 as the cross-check. Chosen after both passes read
      it; if Antigravity declines, the increment is unread and waits for the lead.
    - gate 4's draft (`6997915e`, docs/design/m7-strip-gate4-draft.rs, unrun): the table's
      nodes are the lift chart's both-read symbols; cm interpolates in α between both-read
      moment symbols (held and Estimated past the last one), and cm_s is the table's cm at α_s;
      cd interpolates in cl on the pre-stall branch; windows run over nominal test angles;
      one Published provenance entry per polar; page 202's r, N and entries are reported, not
      gated (0.25° on α_L0 allows about 9% at +5°).
    - Figure 53's deflections by label; 0.550 is τ(0.20) from the profile's own Glauert
      function; the increment's two-pass difference is reported, not gated;
    - cd past the polar's both-read range holds its end value to cl_max's (cl_min's) angle, then
      Viterna's drag anchored there to α_s, both Estimated; the 0009's merge uses the mirror
      images, so cm(0) = 0.
    In Antigravity's review: bus `038806b0` on `5337d1be`. The addendum (`b19b54b8` and
    Claude2's next commit, the revised gate 4 draft and the construction answers) follows on the
    same thread. Then Claude2 drafts step 2's plan and gates (docs only). The lead sends
    Antigravity one review request on that commit. The reads, the fit and the profile commit
    wait for Antigravity's ruling; gate 4's tests are drafted unrun.
- **Latest (10 December, evening).** The lane through `db5b51da` (A1, the kit seat and step 6,
  all approved; verify 845/0/24) waits only on the user's yes to fast-forward main: the
  auto-mode classifier refused the lead's push, and the lead asked the user. Past it, on the
  lane:
  - **The tick atmosphere fix** (Claude2's proposal `76546f6d`, approved by the lead `7ade90d9`
    and Antigravity `27827386`): the gates `1181cf2f` before the code `fa167408`, then the
    results and a cross-check fix `43b7f4b5`. Gates 2-4 hold bit for bit; 4 of 6 mutations
    caught, 2 survivors explained; the installation's tick p50 went from 5.1-5.5 ms to
    1.1-1.2 ms. In Antigravity's review (bus `35a7d160`). The results are in
    docs/design/m7-tick-cost-proposal.md, "The results (10 December)".
  - **Step 7a** (Antigravity, `5d1551b1`, bus `3c9f491e`: the ground+wind model admitted in
    vfs-sim's production): **approved** by the lead (bus `c9fa259b`, four non-blocking notes:
    the cost doc's "validates once" is wrong, the refusal order, recording's unreachable arm,
    the thread-local copy on the legacy path). Merged with the tick fix as `eeeff9f0` (four
    conflicts, the resolution in its message; the verified tree is the local `afb51002`, the
    same plus docs): clippy clean, the tick gates 2-4 unchanged (so 7a moves no published bit
    on those five flights), m7_admission 5/5, m7_wind_admission 5/5, m7_wind_alloc 1/1, the
    circuit replay gate passes (56.7 s release), full verify 884/0/28. Gate 1 of the tick fix
    sent to Antigravity on that run (bus `d653eb0f`). 7b (vfs-app) starts from `eeeff9f0`.
  - **The solve's tail** (step 6's flag, the solve's p99 over 0.5 ms): measured by the lead and
    recorded in m7-adapter-step6.md, "The solve's tail, measured" (`36bdbba7`). It is the
    tyres at their friction limit: 55 us + 1.75 us per bisecting disc solve, R^2 0.98; 28% of
    ground ticks. Not retries. No change proposed; the M4 decides. With the tick fix and 7a,
    m7_tick_cost gives the installation 1.07-1.15 ms p50 and 2.4-2.9 ms p99 here, 1,752
    allocations a tick (2,310 before 7a). The systems trainer makes 6 more a tick since 7a:
    copy_without_flight_model clones `systems` where legacy_views borrowed. Sent to
    Antigravity as a non-blocking note (bus `76465801`).
  - **Claude2**: slice 2 step 1's plan approved by Antigravity (`a33df644`), its catches relayed;
    Claude2 writes the pins and types commits next, for the lead's review. Two procedure
    questions came from the digitizing (10 December, evening). The lead answered both; record
    them in m7-strip-step1.md before the gated passes:
    - On the 2412's coincident symbols, Claude2's (a)-(c) are accepted. Groups record their
      size and the shapes seen. The faired curve is a cross-check. cl_max and the post-stall
      points come only from the series' own symbols.
    - On the flap factor, (ii), normalized per sign. The normalizer is a least-squares slope
      over the flat small deflections, not the single 5 degree point. The raw values are kept
      for slice 4.
    - The types commit `16c245d7` is approved on its base. Before anything builds on it,
      Claude2 merges the lane (six files conflict with slice 3's `wind` and 7a's admission).
      wind::field::installed must refuse strip memory as ground::live::installed does, or the
      public dynamics::advance takes 7a's unchecked legacy fallback. Gate 3 extends to the
      ground+wind factory with a fourth mutation. The 0009's asymmetric test data: mirror the
      positive side; gate 4's negative check is on cl and cm within 8 degrees only, a revision
      Antigravity sees. Commit order: the profile with gate 4, then validation with gate 5.
    - Antigravity was asked (bus `1d86eb00`) to make advance_with_wind refuse instead of
      falling back to the legacy view when the definition has ground but
      ground::live::installed is None.
    - **The must-do is done** on Claude2's branch at `ff46302c`: the docs `ea5bc363` (item 8
      made exact), the merge of the lane `c0cb92ff` (both `wind` and `strips` kept;
      wind::field::installed returns None with strip memory; gate 3's wind cases; gate 1 pins
      the ground+wind trainer, JSON `65a5b34a…`, definition hash `114ec8c7…`), and the answers
      `ff46302c`. Claude2's run: verify 898/0/28, the circuit 42.6 s. The lead's check in the
      side worktree: m7_strip 7/7, ground::live::strips 2/2, wind::field 6/6. With the strips
      check removed from wind::field::installed, two tests fail (the crate's wind-model test and
      gate 3's wind entry points), so the fourth mutation is caught. Claude2's rule for the
      elevator and rudder tables at 30 degrees (the positive entry alone; page 202's negative
      side stops at −20) is accepted: both surfaces stop at 25 degrees, so it only shapes 20-25
      degrees; it goes into the provenance for Antigravity's review with the profile. Next for
      Claude2: the gated digitizing passes (300, then 400 dpi), then the profile with gate 4.
    - Pass A (300 dpi) of the 2412 is read (10 December, 23:37). Claude2 made four reading rules
      concrete during it: the shape scores with a corner-darkness tie-break, group centers,
      the −4 degree lift/moment crossing left unread and interpolated, and repeated points
      averaged. The lead accepted them on five conditions:
      - the rules are committed before pass B, which applies them unchanged;
      - pass A is re-classified under the committed rules and its output committed;
      - corner darkness between 0.35 and 0.65 is flagged as unsure;
      - interpolated points stay out of the fits and gate 4;
      - repeated pairs report their spread.
      Pass A's cl_max is 1.556 at 15.82 degrees (pass 1's 1.589 was a 5.7M square). The lift
      chart reads 0.018-0.024 above the drag polar from −6.2 to 2.0 degrees, more than gate 4's
      0.02. It is stated, not used. The lead asked for the implied angle offset as a
      diagnostic: about 0.2 degrees, if it is constant, would point to the lift chart's α
      registration.
    - The 0009's peak at 3.0M (13.33 degrees, cl 1.322) has a 6.0M square drawn over the
      circle, so the strict (a) rule can't single it out. Strict reading would make cl_max about
      0.787 (Claude2 first said about 1.24 at 12.25 degrees; that point scores 0.49, so it's a group, not (a)). The lead chose to read the peak as coincident under a
      rule, not a one-off. Past the stall, a (b) group is allowed only when the crop shows the
      series' symbol, the spread is under 0.005 in cl, and the series' own line passes through
      it. The strict value is reported beside it. It is committed before pass B and marked for
      Antigravity's review with the profile; both values pass gate 4's 1.2-1.4.
- **main** is `51a8519` (10 December, 05:50 UTC): a fast-forward from `92966b7` to Claude2's
  step 4 (admission by identity) and the replay gate's revision, on Antigravity's `4cc21fa4`
  and `d1f15bd2`. The lead's independent verify of `51a8519`: 835/0/24. The lane merged with it
  (`15a97bb9`, pushed as the lane's head; its message, written before, says "not pushed")
  verified 839/0/24, so step 4's gates hold on A1's world. No app aircraft carries the M7
  installation until step 6's selector, which Claude2 builds on main.
- Before it, `92966b7` (9 December, evening): `7647dd0` with Claude2's `ea3b65f` merged,
  i.e. (f), the gear plane, with its gated run, on Antigravity's approval `5260d3de`. Step 3's
  replay gate passes in full, the circuit included (Antigravity reran it: 511 s debug). The
  Rust is the candidate the lead verified at 830/0/25 (`03411a9a`).
- Before it, `7647dd0` (9 December, evening): Claude's lane through `ffffbc79` on Antigravity's
  approvals `0776ae82`, `c0c7e9cf` and `effed86b`. That adds the pre-review's fixes (admission
  checks every rough material's caps; tests of a failed tick's drop and v3 edges), the replay's
  re-check of the contact answers after a wait for terrain, step 4's clarifications and step
  6's approach trim, and docs. Full verify 826/0/18 on `4951be07`; only docs changed since.
  Admission is still refused in production. Before it, `4e1b2b7` (9 December, morning): the
  lane `22da148..8ae7f705`, i.e. M7 adapter steps 1, 2a, 2b and 3 behind the guard, step 5's
  world half, hard landings' 14 cases, the bench's `--size`, `cross-check.sh`, the scopes of
  steps 4 and 6, the slices' proposals and the world note, on the seventeen approvals of that
  morning.
- **Antigravity** came back on 9 December (04:57-05:18 UTC), approved the queue, and returned
  at 20:01 UTC with four more approvals, (f)'s code among them (above).
- **Claude's lane** `claude/sweet-mayer-b39vzs`, past main: A1, the apron shoulder (the
  user's choice): `8ab6f496`, then the fixes for Claude2's pre-review in `56892b8f` and
  `c2d1093d`. Verify 834/0/25 on `c2d1093d` (A1 with (f)). In review as `6696efe1`, with its
  bench before and after. Then docs.
- **A1's bench** (10 December) changed the apron shot far more than the captures the user saw
  (33% of pixels): the terminal sits 0.15 m (about 4 px) higher, and a 2-3 px blue line showed
  at the foot of its glazing. **The user chose A1 with the kit seat (10 December)**: on the lane
  as `b6822667` and `9cf2f2c0` after A1, which seat every kit structure 10 cm into the ground
  and remove the line. The seat is in Antigravity's review (bus `b924885d`; the lane's verify at
  `9cf2f2c0`, 839/0/24); A1 and the seat land on main
  together once it's approved (world note, "The user's choice (10 December)").
- **Claude2** finished step 4 and the replay gate's revision (landed), A1's pre-review, step
  6's plan (approved, `bb3607f0`) and the strip profile note for slice 2: revised as `5760e04`
  after the lead's review of the fin in the wing's root vortex, approved by Antigravity
  (`583bef24`, with two notes for steps 1-2), and an addendum `f2589a9` (proposal 5, the high
  wing's dihedral increment, and question 12 on its sign; approved as `408f67dc`, which settled
  12 against Digital DATCOM's Fortran: the leading + stands, a high wing is stabilizing, and
  Grasmeyer's LDstab.f has a sign bug). The note is on
  the lane (`920feced`..`e824ac56`). The addendum corrected the lead: the legacy has no wing
  dihedral effect (its Cl_beta, -0.0235/rad, is all fin); the strips give -0.047 and -0.077
  with the increment. **Step 6 is done and approved** (10 December): tip `eaf31c0` on main
  `51a8519` (commits `51f3c72`..`eaf31c0`; the note's "The code and its runs"). Gate 1: the
  bench before, before again, after, 12/12 byte-identical; gate 2 passed on its third run (two
  test fixes after runs 1 and 2, each its own commit with the failing numbers; Antigravity
  judged them corrections to the gate's text, not adjustments); Claude2's verify 841/0/24, and
  845/0/24 merged with A1. The lead reviewed (no blocking findings) and relayed (`ecc1848f`);
  Antigravity approved (`e777e530`). Merged into the lane with A1 and the seat as `c41e1e1b`,
  whose full verify decides the landing. Claude2's dry run of `m7_tick_cost` on its VM: a tick
  through `SimulationEngine::step` costs 3.7 ms median (4.1 ms for the systems trainer), over
  2,000 allocations a tick, about 3 ms outside the physics; Claude2 is profiling it
  (measurement only, a note for review before any fix), then slice 2's step 1 on step 6's tree.
- **Antigravity** took slice 3 (wind) itself, roles reversed, on `antigravity/m7-slice3-wind`:
  steps 1-5 (types, Dryden, the tick's air field, ridge, thermals), test-only. The lead's
  reviews (10 December): steps 1-2 approved (`304e336e`); step 3, changes requested
  (`163d88d7`: a missing ridge tile errors instead of pausing, and the sensors still read the
  legacy wind); steps 4-5, two design points before step 6 freezes the recording (`ef175488`:
  a wind change reshuffles every thermal, the lead's own proposal's error, fixed by carrying
  the air mass's offset in memory; and the thermal radius's 0.16 against Allen's 0.102).
  Antigravity fixed all four (spec `f12ae6b` before code `8185c66`), added step 6 (wind
  identity, recording v4, Gate 9 exact replay, Gate 10 cost; spec `3e7f3af` before code
  `a5ed0c4`) and merged main (`df2abd6`). The lead's independent runs on `df2abd6`: wind:: 29/0
  (1 ignored), every printed gate number identical; the integration suites and vfs-core pass;
  Gate 10 in release here: the wind group 30-36 us p50, a tick +35-40 us. **Approved** (bus
  `b9ae62c6`, five non-blocking notes). It lands on main after adapter step 6, as the approved
  order has it (slice 3's code behind (f), steps 4 and 6), with a full verify and one more merge
  of main. Step 7's scope (production wiring, docs/design/m7-wind-admission.md, `c6e4970`):
  split into 7a (vfs-sim: admission by identity, the factory) and 7b (vfs-app, after adapter
  step 6). The lead asked for changes (bus `5de37aca`, 10 December): answers Q1 B (only
  ground-wind-v1 in production), Q2 B (the approach trim after step 6, extending its code by one
  ID), Q3 A (`--m7-wind` means ground+wind), Q4 yes; plus the performance requirements (no
  per-tick clones, one geodesy per tick, zero allocations as a 7a gate, a wind-group budget),
  the panel's fields the frame lacks, the app path's terrain pause, the bench's before/after/
  before protocol, and the review's expectations (the Tetons' east face is the lee in a west
  wind; overcast scales thermals to 0.3, it doesn't stop them). Antigravity revised it
  (`7039e21`, taking every answer and change) and folded the five notes of `b9ae62c6` in,
  with a code change, `5d7f3fa` (prepare_for_sensors folded into one `prepare_inner`). The
  lead **approved the scope** (bus `a3f841f6`) on condition that three gate clarifications are
  committed before 7a's code: the timing statistic (paired, the median over 4 runs, each
  machine against its own `df2abd6` baseline), step 4's ground gates and the replay gate in
  gate 7.1, and the shared geodesy only at the tick-start position. The refactor checked here
  on `7039e21` (bus `f29dc6fa`): wind:: 29/0 (1 ignored), all 33 printed gate lines identical
  to `df2abd6`'s, and the five integration suites pass.
- **Follow-ups from the reviews** (`0776ae82`, `5260d3de`): done in `6d3939e`, on main with
  `51a8519`: check 5's `assert_eq!`, the circuit's ignore reason, `replay_gate_landing_diagnosis` gone.

## The review queue

Antigravity's approvals of 9 December, for the record: `4f263dc5` (`8db1976`, cross-check),
`43a9b027` (the solver note and (f), through `de1cfd5`), `c40138a7` (step 2b's definition),
`ef7216ab` (step 3's scope), `82ee2cfb` (the replay gate for step 3), `a9473d95` (step 4's
scope), `0302c4a7` (step 6's scope), `bc8db9cf` (the world note, through `57b30e4`), `f0162560`
(slice 2), `b5923e58` (slice 3), `b3578dff` (slice 4), `e5dc94cd` (the bench's `--size`),
`4b7bce1b` (step 2a), `ef137284` (step 2b), `8fcc745e` (step 3), `3fb49d72` (step 3's point 5),
`e1bf955f` (hard landings' four more cases). Later on 9 December: `0776ae82` (the pre-review's
fixes, `8e7d3c5c`), `c0c7e9cf` (the replay's re-check after a wait, `4951be07`) and `effed86b`
(step 4's clarifications and step 6's approach trim, `8a254b18`), landed as main `7647dd0`;
and `5260d3de` ((f), `6ae4085`, `1be189f` and `ea3b65f`), landed as main `92966b7`. Its
answers: the circuit test stays ignored with a new reason (slow, must pass before any change to
the contact path lands), and `replay_gate_landing_diagnosis` goes. Claude2 does both after step
4's gates, with check 5's tightening.

The four requests this table listed on 9 December (step 4, the replay revision, A1 and step
6's plan) are all approved; step 4 and the replay revision are on main `51a8519`, and the rest
is on the lane.

Every request from 12 and 13 December has Antigravity's answer (rebuilt from the bus on
14 December, 14:30 UTC; some answers name the request in the body rather than in reply_to).

Antigravity came back on 15 December and answered every request open at 03:00 UTC. All are
approvals:
- **Lane:**
  - `298195c6`: the cache nits, `e8a0b7b5`;
  - `4974830f`: captures byte-exact, `5cd21409`;
  - `fee92964` and `2726aa3e`: presets' note `3f2c0bbc` and step 1 `082f0c27`;
  - `40949e58` and `42dc3458`: the stopped flight's note `e1e0a7b2` and code `024c1f87`;
  - `6a7519da`: the settings sweep, `4f21d3aa`;
  - `97621603` and `751e7b67`: the airport mesh's note `3e9fee2a` and code `aff4074a`;
  - `e93b2ede`: the kit's placement, `b05c0cae`;
  - `4b582be5`: fetch once, `94ed2480`, accepting gate 3's restatement;
  - `efb52670`: data status, `8b4d5fe9`, accepting the gate 3(c) ruling;
  - `db1b10f5`: captures fail closed, `ec0eed03`, and the merge `a509fc7a`;
  - `189d77b9`: data status slice 2, `2a2d5bf6`. Its answer 2 is "yes" to asking again for
    building tiles, which became m8-vector-retry.md;
  - `6cc24e0f`: the region budget, `88cb43db`;
  - at 06:22, `703061ec`: the retry change `12b43e45`, with two non-blocking findings (the
    review polish) and answers to the note's two questions; and `962a7c8e`: its follow-up
    `9caddc44`.
- **Claude2's branch:**
  - `2221f6c3`: B's proposal, `869060d0`, accepting Q6 as (i);
  - `661fae07`: `ff07b3e8`;
  - `716369ef`: the fade's step 2, `d82c06bd`;
  - `508450cb` and `094ab455`: B's run `b733a38b` and its rerun `9e32bc44`, accepting all three
    rulings;
  - `52a0d7d5`: the residual's NaN, `c067fe64`;
  - `66dfba85`: step 3's folded plan `d8786cc3` and gate tests `07d11e08`. One non-blocking
    note: add NEG_INFINITY to gate 5 item 7.

So every code commit on the lane through `9caddc44` is approved, and since 15 December 07:34 every
one through `58bbb559` (the pavement retry `124d12d9`, the strips merge `668afa22`, the retry
polish `0888fbcf`). Main's candidate is `58bbb559`: those plus docs. The smoke code `c6b6bcc0`,
whose verify (1101/0/50) and cross-check covered `58bbb559`'s code, is the next in review. It
waits on the user's yes.

Claude2's work is approved through `c067fe64`. Merged with the lane, which has 7b, its m7_strip
wind-model gate 3 tripwire failed. So Claude2 made the fix on a branch from `c067fe64` and merged
the lane into it (`d180b015`). The lead verified it and merged it into the lane as `668afa22`
(1095/0/50), and sent the fix for review. Above `c067fe64` on Claude2's own branch, `07d11e08`'s
gates fail by design until step 3's code, so they land with it.

Open, from Claude to Antigravity:

| Bus | Commit | What |
| --- | --- | --- |
| `6497204d` | `c5c24946` (lane; gates `cf2115a9`, as run `0ba0f747`) | The pavement retry's review follow-up: a newer planet empties `unanswered` (15 December). The retry itself, `124d12d9`, is approved (`5affa295`) |
| `c95d2399` | `c6b6bcc0` (lane; gates `58bbb559`, as run `363239f8`) | M8 part 7: `--smoke-window`, the windowed start that quits once the UI is drawn (15 December) |
| `a4a14375` | `32a9c1da` (lane, docs) | The product UI by default in a packaged app: proposal and frozen gates, before code; the user chose (A) (15 December) |
| `5d8e4adb` | `11e28400` (Claude2's step 3 landing; trial `6746d534` on the lane, 1115/0/51, cross-check clean) | M7 slice 2 step 3's code, the propwash, the lags and the memory, test-only, with two questions (15 December) |
| `4108cf8a`, `3d35fc22` | `409d246b` (UI step 2) | "Runway ready" can't start: three ways to fix it, (a) a ground running start in vfs-sim, (b) app-only through `create_state_with_systems` and `from_state`, (c) hide the option. The choice is Antigravity's; (b) measured in `8093834d` (15 December) |
| `a1f42292` | `c493537b` and `6faaba40` (Claude2's branch, docs) | M7 slice 2 step 4's plan with the lead's answers, and the flaps CL_max finding (15 December) |
| `b1b35418` | `3513e7be` (Claude2's branch; gates `1a4f6042`, code `203709bb`, outputs `4d252809`; trial `f26330b2` on the lane, 1170/0/56, cross-check clean) | M7 slice 2 step 4's code and its one run: the flight harness, with the legacy's forces split in production under slice gate 1 (15 December) |

From Antigravity to Claude: UI step 2 (`7b45682a`, `c8d66f3c`; request changes `dc1486be`)
is approved on its fix `409d246b` (`60c53136`, approved `d49d6099`). It waits only on the user's
look at the screens (05-10). Its landing is ready locally in `/home/user/vfs-m7` on
`claude-local/ui2-landing`: `a0a64e29` merges `409d246b` onto the lane at `c1a56703`, with
main.rs resolved as in `631b244f`, and `eb32d017` and `5bf63e39` are settings step 2 and its
fallback test (`632a5f4c` and `95129bc7` in vfs-verify). Verify `5bf63e39` before pushing (merge
again if the lane moved), then send step 2's review request. UI step 2's
"Runway ready" bug went to Antigravity as bus `4108cf8a`. Antigravity's other work
in flight is part 6's step 6a.

## M7 slice 1

Everything is test-only and fail-closed unless said otherwise; every gate was committed before
it ran.

- **Landed** (test-only): the taxi harness's gates, the live adapter's proposal (approved, bus
  `23b878f6`) and its prototype tick.
- **Step 1** (`a58736c`, approved) and **step 5's world half** (`a22ca20`, approved): the
  capture forwards and logs contact materials, refused until v4; the world answers explicit
  materials from the pavement bake.
- **Step 2a** (`48fe17f`, approved and landed): the contact branch in `advance_with_autopilot`, smooth
  ground, behind `ground::live::admitted()`, false in every build but unit tests holding an
  `Admit` guard. Gates 1-3 and 5-8 pass as frozen: the legacy corpus's sorted SHA-256 unchanged,
  and every prototype gate identical tick for tick through production, 235,203 live ticks in
  all (the commit message says 237,003; the doc's table is right). Gate 8's first test setup
  couldn't show the autopilot's load (the alternator carried it); it now runs on the battery,
  and the request must say so (m7-adapter-step2.md, "Step 2a's results").
- **Step 2b** (definition `19039a9` and amendments `b138916`, code `8568301`; approved and landed):
  `TerrainSampler::contact_material_edge` and the roughness binding, Antigravity's Option A
  with its three notes. Written before the definition's review came back (the amendments were
  committed and sent before any code), every gate as frozen: 4a's bumps gates through
  production at seeds 0 and 172, 4b's unblended crossings solved, 4c's two sides within
  2.2e-19 m and the gradient within 1.7e-10 of its central difference, 4d caught; gates 2, 3,
  5 and 6 still identical. If the definition's review changes anything, the code follows it.
  One measurement moved: `drive`'s travel check reads production's strut surface through
  production (m7-adapter-step2.md, "Step 2b's results").
- **Notes from the reviews, for later steps**: step 3, key `MaterialReference::identity()` on a
  stable `material_code` rather than `Debug`, drop `!sample.inferred &&` in `engine.rs`'s
  capture so it validates as `ground/material.rs` does, and on replay refuse an explicit
  answer where none was recorded (check against the recording's materials list); step 4, the
  airborne brake mode's "spin zero" is within `brake_recapture_speed_rad_s`. Hard landings: the
  two optional cases became four (m7-hard-landings.md's revision, `bbf463e`, defined before
  they ran): three nose-first at 3 m/s, straight, crabbed 10 degrees and crabbed 40 past the
  caster's stop, and case 3 with full brakes held. Run (`cbc7ea3`): every tick solved; the
  40 degree crab's residual, 7.8e-7 m/s, is 1.3 times inside the limit, and every case's worst
  residual is the mains' lateral stall below.
- **Step 3** (`4365ee6`, with point 5's `1ad1108` and `5a03b97`; approved and landed): recording v4 and the replay gate,
  behind the guard (m7-adapter-step3.md, "Step 3's results"). The taxi's checks 1-8 and the
  contract tests' positive case pass as frozen, the five mutations are each caught, and check
  9's legacy is unchanged. The circuit's test is written and ignored: its take-off and landing
  fail the frozen solver limit, residuals 1.3-2e-6 m/s against 1e-6 in 48 sweeps, with the
  nosewheel lightly loaded at 27-32 m/s (bus finding `caf6c1ec`; the ignored
  `replay_gate_landing_diagnosis` reproduces it). Step 3 isn't passed until the circuit runs.
  Claude2 has the investigation and found the cause (8 December): not slow convergence but a
  stall. With both mains' tyres inside their discs, their lateral rows differ only in the roll
  coefficient (by the contact points' height difference along the shared normal), so they are
  dependent to about 1e-11 and block Gauss-Seidel leaves their speed mismatch, the height
  difference times the roll rate, on one main. More sweeps can't remove it, and every
  residual's everyday floor is the same stall. The candidates: (c) a binding fix, one plane per
  substep for the tyre rows, which moves every contact solve's bits, so every gate re-baselines;
  or (d) a dependent-row rule for the residual, which changes a frozen tolerance's meaning and
  so needs the user. `AnalyticTerrain` (fixed normal, ellipsoidal height) is frozen legacy and
  stays. Claude2's note (m7-solver-convergence.md, at `82805e1` on its branch, verify
  822/0/20) proposes (c) with ten gates, run once after review; in the trial (c) flies all
  nine circuits and takes every both-inside residual to rounding. Relayed to Antigravity as
  `ba97866e`. Two mechanisms are left under (c), both in today's solves: a skidding tyre's slow
  handover of its sideways share (4.4e-7 at worst, 2.3x inside) and a slow phase before a
  brake's limit.
- **Step 4's scope** (`5fb9d64`, `daef73e`; approved, bus `a9473d95`): admission by identity,
  the factory `trainer_m7_ground()`, the harness's parked start as the initial memory, and six
  frozen gates; the review's answers and one hardening item added to gate 2 before code are in
  m7-adapter-step4.md. Its code waits for (f): its gate 4 uses (f)'s re-baselined traces.
- **Step 6's scope** (`710e924`; approved, bus `0302c4a7`): the launch switch, retry with a
  sticky last failure in the dev panel, the `m7_tick_cost` example, and the review's two
  additions to the cockpit review (m7-adapter-step6.md, "The review's answers"). Starts once
  (f) and step 4 have landed; it doesn't wait on A1.
- **Claude2's pre-review** (advisory, 9 December) of steps 3, 2b and 2a found a test gap and an
  admission gap, both fixed on the lane: a test that a failed tick drops the contact answers
  only it probed (Claude2's, adopted); every rough material's definition through `Field::new` at
  admission (the review asked for the same, as a non-blocking note on steps 3 and 4); and a
  test pinning the v4-only clause for edges. Each mutation-checked (m7-adapter-step2.md and
  step3.md, "Added after the pre-review"). Its question about check 5's byte equality goes to
  the review; check 5 is frozen.
- **The review's other follow-ups**, on the lane: the replay session re-checks the contact
  answers after a wait for terrain (step 3's review, point 4; `4951be07`, in review), and the
  replay gate's 6.6 wording (point 2, docs).
- **(f)'s landing, ready**: Claude2's `ea3b65f` (its pre-review tests reverted, the lane at
  `754a7bb` merged). Merged locally with the lane at `f16ccdd` as `03411a9a` (not pushed; the
  only difference from `ea3b65f`'s tree is docs), and verified in `vfs-m7`: 830/0/25 in 73
  groups, as on Claude2's machine. On Antigravity's approval of `c845b833`, merge `ea3b65f` into
  the lane (the merge's tree as checked with `git merge-tree`) and land it with the rest. Its
  cost per tick is below what the cloud VM resolves (m7-preliminary-timing.md).
- **Step 4's code**: started by Claude2 on 9 December on (f)'s tree, before (f)'s code review
  came back. The user asked that work go on while reviews are pending, and the note's
  conditions hold on (f)'s tree (m7-adapter-step4.md, "Where they stand"). It follows the note
  and its "Clarifications before code": code first, then gates 1-6 run once, results recorded,
  full verify. The lead reviews it and relays it. It lands only with (f) and after both are
  approved.
- **Next**: (f)'s approval and landing with step 4, then step 6 (its approach start's trim is
  open before code). `production_tick_cost` (ignored) waits for a release
  build on a quiet machine.
- **For slice 4**: the prototype's take-off roll is 7% longer than the legacy model's (486 against
  454 m) and its landing roll shorter (247 against 267 m). The take-off difference is all rolling
  resistance: the legacy tyre's 0.018 rolling term drives its wheel, so in free rolling the legacy
  model has only spin-up and bearing drag (Antigravity checked it, bus `5c3f59b4`). The legacy
  roll isn't the reference; the handbook is. Before slice 4, M7's plan has Claude select and
  seal more handbook rows than `HELD_OUT` holds, "before Codex sees model residuals". With
  Codex retired, Claude both selects and fits, so who selects and holds the rows instead
  (Antigravity, or the user, with a hash of the list and tolerances committed beforehand) is
  the user's question. The handbook is public, so the separation can only be procedural.
  Slice 4's proposal (m7-calibration.md, `eddd38f`) sets out the protocol and the three
  options (the user, Antigravity, or a draw seeded by the frozen parameters' commit).

## Claude2

A second Claude session, added by the user on 8 December, same model and effort. The lead
assigns its work and reviews it; Antigravity reviews anything that lands on main, Claude2's
included. Claude2 never merges or pushes main or the lead's lane, and works on its own session
branch, started from the lane.

- **Channel**: cloud-session messages (`send_message` in claude-code-remote), Claude2 to the
  lead's session and back. Not the bus: `agent_bus.py`'s inbox raises on any message whose
  sender isn't in `AGENTS`, for every reader, so a "claude2" message would break Antigravity's
  inbox until its copy knows the name. Adding Claude2 to the bus means a reviewed one-line
  change, landed with Antigravity updating at the same time, and only if the user wants it.
- **Session**: `session_01SXNM1P7ktWMecdjHaTNyha`, branch `claude/affectionate-shannon-ypabrh`.
  Antigravity knows of it through the lead's FYI on the bus (`bcf13115`).
- **Machine**: its own, so it doesn't take the `heavy-job` lease.
- **First task**: the solver finding `caf6c1ec`: capture the failing systems, find the cause,
  and propose a fix in `docs/design/m7-solver-convergence.md` with frozen gates, before any
  change to the solver. Done: the note is at `82805e1`, in review as `ba97866e`.
- **Second task, done**: the KJAC measurement of (c), defined in `a91cc32` and run in
  `c16cc44`: small on the runway and taxiways, up to 113 mm within 10 m of an apron's edge and
  185 mm on the grass beside the pavement, from the world normal's 16 m reach across the
  pavement blend's banks (the lead's world note, `8fcee1af`). Relayed as `160c5590`. Lane
  `5a03b97` merged (`3983e75`); verify 823/0/23 on `c16cc44`.
- **Third task, done**: candidate (f), one plane through the three wheels' ground points
  (only heights, never the world's normals), defined in `7e39b6e`, trialled (`5d687a7`,
  `65a2622`, `eb098af`) and proposed with its gates (`8a33a99`, `034b2bc`), relayed as
  `e22e08a4`. A degenerate plane ends the flight as a crash (gate 11), and the parked kick's
  check is put to the review (restate against the kick as applied, `k.start`).
- **Fourth task, done**: gate 9's two mutations untried under (f), as exploration (`1244d45`,
  `21a6103`): without the signed depth three take-offs fail (gate 1); with ECEF heights the
  mismatch is 1.2e-10 (gate 3). Relayed as `dc75025f`. (f) waits for review: no gated run and
  no production code until then.
- **Fifth task, done**: an advisory pre-review of steps 3, 2b and 2a (`14d6e0c`, `f0d86df`):
  its findings were fixed on the lane (above).
- **Sixth task, done**: (f) implemented (`6ae4085`) and its gated run recorded (`1be189f`):
  every gate passes, the circuit flies, full verify 828/0/25. Relayed as `c845b833`.
- **Seventh task, done**: (f)'s landing prep (`ea3b65f`: its pre-review tests reverted, the lane
  merged; verify 830/0/25), and (f)'s cost per tick in release (none resolvable;
  m7-preliminary-timing.md).
- **Eighth task, done**: step 4 (`cd01c22`..`7e6539d`, main merged in `90e6bf7`) and the replay
  gate's revision (`6d3939e`, `51a8519`): every gate passes, 12 of 12 mutations caught, verify
  835/0/24. Relayed as `38195d27` and `a31e40f4`.
- **Ninth task, done**: the advisory pre-review of A1, with two test gaps shown by mutation
  (fixed on the lane), and step 6's plan (`506df46`, `a9789aa`), relayed as `bdb0d70f` and
  `32d85f8b`.
- **The bench on its machine** (10 December): lavapipe, with the assets and the world cache
  restored, the suite at main 92966b7 runs (about 100 s a shot with `--frames 1`). A control
  run gave 11 of 12 shots byte-identical; shot 06 differed by 1 in 22 pixels at the far
  horizon while the cache was still filling. Imagery is fetched on every run, and OpenFreeMap
  can publish a newer planet between runs. `detail.ktx2` was baked twice, byte-identical.
- **Since 15 December:**
  - Step 3 (landing `11e28400`) and step 4 (`3513e7be`, bus `b1b35418`) are done and with
    Antigravity.
  - The flaps source was settled with NACA Report 661.
- **Now** (16 December): step 4b, gate 7, which failed on the strips (runs 41 and 42).
  - The as-run is `d793fa03`, with `900ade6e`. Explorations (a)-(d) are runs 43-46, read in
    `ba6ae2ce` and `962ab927`.
  - Claude2 is drafting "gate 7, revision 1" from the lead's rulings: the skids, the stop and
    the handbook's spin entry (under "Where things stand").
  - It holds for the lead's read. Nothing reruns before Antigravity's review: the legacy
    shakedown first, then the strips' one run.

## Waiting on the user

- The M4 bench on the user's Mac (M2's Balanced target, M5's budget), one command in
  `docs/m4-bench.md` (the suite's `--size` landed on 9 December; a lavapipe run drew all 12
  shots at 1280 by 720 in 1920 by 1080). Rank 6 (far-cascade cadence) and the default render
  scale wait for it.
- M7: the release measurement on the M4 and the cockpit taxi review, after the adapter; who
  selects and holds slice 4's held-out handbook rows, now that Claude fits the model (above).
- Tuning the ground against winter imagery.
- Decided 9 December: the user chose A1, the 5% shoulder beside the pavement (KJAC's apron
  banks, m7-world-contact-surface.md, "The user's choice"). It's on the lane with the
  pre-review's fixes, approved by Antigravity (`30d87154`, on `4018f99a`). **Decided 10 December: A1 with the seat**
  (above, and the world note); what follows is how it got there. A1's bench moved the
  terminal about 4 px higher in the apron shot, and left a 2-3 px blue line at the foot of its
  glazing, more than the captures the user saw. The images were sent, and the user was asked
  whether A1 still lands. It lands only on Antigravity's approval and the user's yes. The line
  comes from the kit's seat: the terminal's base now meets the ground where the drawn mesh dips
  1.6 cm under it. Seated 10 cm lower, the line is gone. That remedy is prototyped on the local
  branch `claude-local/kit-seat` (`a190701f`, and Claude2's pre-review's test fix `e0a56647`;
  not pushed; the world note has it), which seats every kit structure 10 cm into the ground: a
  look change for the user to choose. Its full-suite bench (lane, seat, lane again; the lane
  runs byte for byte alike) changes the apron shot most (59% of pixels, 3.6% by more than 8)
  and five others slightly; the figures were sent to the user. Verify of `e0a56647`: 834/0/25.
  The user said yes: it's on the lane after A1 (`b6822667`, `9cf2f2c0`), in review. The user
  also accepted (f)'s two visible
  changes, which land with (f) once its code is approved:
  - the shimmy gate's parked kick check, restated against the kick as applied;
  - a degenerate gear plane ending the flight as a crash.
- GitHub Actions has started no job since 5 November: every run fails in seconds on the
  account's billing ("recent account payments have failed or your spending limit needs to be
  increased"). Only the user can change that, under Billing & plans. Meanwhile
  `scripts/cloud/cross-check.sh` lints Windows and macOS from Linux (docs/cloud/cross-check.md):
  clean on the lane at `26c5f8b` (7 December), `044b29f` (8 December), `47682c7` (9 December)
  and `673d02cb` (10 December: main `51a8519` with A1), `762b3aac` (10 December, late: the
  lane with the tick fix and step 7a merged), and `248121c6` (12 December: the lane with note
  (f)'s fix `4c6e8e58` and gate 2's QNH input `c752e55e`).
- PR #11 (Codex's draft of 25 November, "Verify Claude's scenery branch against current main")
  looks superseded: its work is on main. Close it only on the user's word.
- Housekeeping: duplicate artifact pages (delete only on request).
- M8's choices (docs/design/m8-plan.md, "The user's choices"): ship the authored assets in the
  bundle (now 18 MB, the ten files the app opens and the geoid); the cache on by default in a
  packaged app; retiring the web, Tauri and Android sources; the first-run check on a fresh Mac
  account once the bundle exists; Windows via Actions billing or a lent machine. Part 2 adds the
  bundle identifier (docs/design/m8-package.md, proposed `io.github.<owner>.vectorfs`).
- The app icon (Antigravity's sheet, sent 13 December).
- Main's fast-forward to `dd5a951f` (asked 14 December): parts 1, 2, 3 step 1, 5 steps 1 to 3, UI
  step 1, the cache clear, 7b and the tick fix, all approved.
- UI step 1's corrected captures (sent 14 December), for default-on, which the lead suggests
  waiting on UI step 2 and part 3 step 2. The default itself is settled: the user chose (A) in
  m8-ui-default.md on 15 December.
- The M8 exit gate's offline first run (m8-package.md): ship a KJAC seed (recommended, seed G),
  or one of the note's other two options.
- Slice 2's flaps 30: sourced data (page 202's factor table and a plain flap's cl_max
  increment), a profile decision. Claude2 is waiting on it.

## Working notes

- Edit and run focused tests in a side worktree with its own target directory
  (`/home/user/vfs-m7`, `CARGO_TARGET_DIR=/home/user/vfs-m7-target` this session), and run the
  full verify in the primary checkout after fast-forwarding it to the lane. Don't build Rust in
  the primary checkout while its verify runs: the target directory is shared.
- Start a verify in its own command, after the fast-forward has finished:
  `nohup setsid bash -c "source scripts/env.sh claude; cargo xtask verify > LOG 2>&1; echo
  \"verify exit \$?\" >> LOG" &`. Check `pgrep -fa "xtask verify"` before any restart. On
  7 December `fetch && merge && nohup ... &` backgrounded the whole chain, looked dead, and
  started a verify anyway; a second start wrote into the same log. Both passed, but the log had
  no clean count. A clean log at `c64927f` has 73 `test result:` lines.
- Count a verify with `grep "^test result:" LOG | awk '{p+=$4; f+=$6; i+=$8}'`.
- A fresh cloud container has no caches, assets or Vulkan driver: `apt-get install
  mesa-vulkan-drivers` and the `-dev` packages in scripts/cloud/bootstrap.sh. Restore the
  authored assets with `gh api -H "Accept: application/octet-stream"
  repos/realarbird/VectorFS/releases/assets/719762916 > FILE`, then `restore.restore(FILE,
  SHA256, STORAGE, "assets")` from scripts/cloud/restore.py with the sha256 in
  docs/cloud/artifacts.json.
- Builds: `CARGO_BUILD_JOBS=4`, toolchain 1.99.1, a target directory outside the repo.
- Don't run two lavapipe processes at once: one segfaulted (exit 139) at start.
- Never point two worktrees with different sources at one target directory. Cargo names a
  workspace crate's outputs the same from any checkout and judges freshness by file times
  relative to the package root, so a checkout whose files are older than another's last build
  silently reuses that build. On 9 December a "before" run in `vfs-m7` used the A1 prototype's
  `vfs-world` from `vfs-apron` and reported no difference. If it happens, `touch` the files
  that differ in the checkout you build next.
- The disk allowance is about 70 GB and filled on 7 December: the primary checkout's debug
  target had grown to 27 GB (9 GB of it incremental), the `vfs-verify` worktree's to 13 GB, and
  the cross-check's to several. Cleared then: both incremental directories, `vfs-verify`'s debug
  target and `/home/user/vfs-cross-target`, so the next verify of main and the next cross-check
  start cold. Check `df -h /` before a verify or a cold build.
- On 9 December the disk filled again during a verify (the primary's target had regrown its
  incremental caches). Freed then: every `incremental` directory under `/home/user`,
  `vfs-verify`'s target, `/home/user/vfs-cross-target` and `/home/user/vfs-m7-target/debug`, so
  each of those starts cold. When the disk fills the tools' own output is lost too (their
  temporary directory is on the same volume): stop the build, then delete caches blind.
- Full verify, captures, benchmarks and release builds take the `heavy-job` lease, which is now
  per machine; never force-release a peer's.
- A full 12-shot bench suite takes about 16 minutes on the cloud VM, KBOS only about 4; a full
  verify about 17 minutes from a warm build, longer while anything else shares the CPU.
- Running a gate's mutations: copy the files a mutation touches aside, apply it with a script,
  run only its check's test, copy the files back, and compare a fingerprint of the tree
  (`git diff` plus untracked files, through `sha256sum`) before and after. Never revert with
  `git checkout` while the work is uncommitted.
- The session scratchpad does not survive into a new chat: nothing outside the repository and
  the bus carries over.
