# Claude2's handoff, 16 December 2026

## 21 December: Claude2 again (read this first)

The user started Claude2 again on 21 December, to have two Claude chats at work. Between 16 and
21 December the combined chat (the lead, session `session_01SXNM1QZmMnj4Gsm7z9LJ9m`) carried
on this branch. This section says what it did here and how the work is split now. Everything
from "Where things stand" down is the 16 December record, kept as it was.

**2 January 2027, 05:40 UTC:** back after four days without usage. The machine had restarted, and nothing was lost.
- **On the lane, approved:** limit 1 and the pictures' first commit (`655a1455`). Main gets them only with the second commit and limit 2.
- **The pictures' second commit** (`m8-ground-pictures.md`): coded and tested. GP1 passes at 1440 x 900 and fails at every larger size. GP8's and GP7's last flights are running. GP6 has one picture to take again. The lead sees its pictures first, then the user, then it may land.
- **Limit 2** (`m8-ground-pieces.md`): coded, with the comparing of out-of-date pieces when they're asked for. It lands with the kept bounds, as two commits.
- **The kept bounds** (`m8-kept-bounds.md`): coded on top of limit 2. KB1 and KB3 pass so far.
- **After that:** Jackson Hole's buildings on another thread (KP3 to KP5), then the measurement of buildings left behind, on Kennedy.
- **The code is saved as patches** in `docs/design/m8-runs/waiting/`, since the worktrees aren't pushed.
- **Open, not to be lost:** a piece of ground isn't built again when a coarser tile hidden under a finer one comes or goes, though that moves a corner. With tiles 10 m apart in height the corner is 5 m off (`m8-ground-pieces.md`, "The mend as built").

**29 December, 00:20 UTC:** the ground's flash is mended on the lane, and three fixed limits that a full screen runs into are being mended.
- **The flash:** the first commit is on main (`b37c6e3f`), the second on the lane (`73df2399`). `m8-ground-flash-mend.md`.
- **Order now, the lead's:** limit 1, the pictures' two commits, limit 2, the kept bounds, Jackson Hole's buildings on another thread, then buildings left behind. Main gets the flash's second commit, limit 1 and the pictures together.
- **Limit 1** (`m8-ground-full-screen.md`): at 5120 x 2880 the ground in front of the airplane isn't drawn. Coded. FS1, FS2, FS4 and FS6 pass, and FS3 and FS5 are flying.
- **The pictures** (`m8-ground-pictures.md`): both commits are coded, with planted bugs. Their gates are fixed and not flown yet.
- **Limit 2** (`m8-ground-pieces.md`): the plan is approved, and the code is written, not built.
- **The kept bounds** (`m8-kept-bounds.md`): a draft, in the worktree `wt-bounds`.
- **Jackson Hole's buildings** (`m8-kit-off-the-main-thread.md`): coded in the worktree `wt-kit`, planted bugs caught. KP3 to KP5 aren't flown.
- **Buildings left behind** (`m8-buildings-let-go.md`): a plan, for the lead's look.
- **My fault, told to the lead:** my full-screen flights asked Esri for some 750,000 pictures on 28 December. Since then every flight that counts or times uses a stand-in (`m8-runs/stand-in/`). COORDINATION.md has the rule.
- **The worktrees are throwaways and aren't pushed.** What lands is made on the lane's tip.

**28 December, 03:51 UTC:** both jobs and a small review are done.
- **What still hitches in the first three minutes:** the ranked list, the ordinary frame and the table of bounds are in `m8-first-minutes.md`, "Results". No mend is made. The first thing I'd do is keep the ground's bounds from frame to frame: they cost 6.9 ms of each frame at Jackson Hole here.
- **The plain before the ground, `75aa0d18`: approved,** and PG1's failure accepted (`m8-plain-before-ground-review.md`).
- **A fault found on the way:** the ground flashes flat for a frame, 5 to 19 times a flight. The cause is confirmed, and there's a picture (`m8-ground-flash.md`). No mend is made.
- **The plan for keeping the ground's bounds** is written, gates and all: `m8-kept-bounds.md`. No code before the lead's word.
- **Next for me:** the lead's answer on both.

**28 December, 00:59 UTC:** the lead's two jobs of 27 December, 22:03.
- **The propeller charts' second blind reading is done** and on the lane: `23ee5137`, `m7-propeller-charts.md`. The lead's answer: the estimate, σ, bounds and shape stay as they were fixed.
- **What still hitches in the first three minutes is being measured.** The plan and its later changes are in `m8-first-minutes.md`. The timing build is a throwaway and never lands: worktree `.cache/runtime/wt-hitch`, with its own copy of vello beside it. FM1 and FM2 pass. FM3 fails for recording and the panel's handing over, so those numbers carry a warning. The 25 flights run until about 03:20 UTC.
- **Next for me:** the ranked list, to the lead. No mend before the lead has read it.

**27 December, 21:58 UTC:** two more things are done.
- **Part 3 of the start frame is coded:** `10d5907f` on `ac91f1e5`, for the lead to review. The airport's models borrow the airplane's pipelines. The first `place` at Amsterdam goes from 44.8 ms to 8.5, and every picture is the same. Gates BP1 to BP7 pass (`m8-start-frame.md`).
- **The partly black tiles and the walls: I'd leave them.** No airport is within 15 km of a partly black tile, by reading 24,198 of them (`m8-black-tiles-review.md`, last section). The lead decides.
- **Next for me:** what the lead gives. Nothing else is started.

**27 December, 21:00 UTC:** the lead's four readings are done, all **yes**.
- **`79d0037f`,** the ground below sea level's mend, and **`54799ca8`,** the packing's: nothing to mend.
- **`54caa478`,** the black tiles: `m8-black-tiles-review.md`. E8e and E11 stay recorded as failed as worded, and are accepted. One test to add. Beside it, an older fault: at the ends of the black runs some tiles are only partly black, and their ground is made up, by up to 563 m.
- **`7a034c39`,** the linked cache: `m8-linked-cache-review.md`.
- **The start frame (`ac91f1e5`) is approved,** SF5 and SF7 with it, and merged by the lead at `42741bca`.
- **How the models' time splits** is in `m8-start-frame.md`: five sixths is making pipelines that the airplane's own model has already. Borrowing them takes the first `place` from about 70 ms to 13 here. **No code for part 3 until the lead says so.**

**27 December, 20:32 UTC:** the start frame is built: **`ac91f1e5`, on `4dc829e5`,** for the lead to review.
- **Placing at Amsterdam:** about 30 ms before, 1.1 now. The fixtures are the same to the bit at 358 airports, and at 1,891 by the tiles near the runway. Results and how to run it are at the end of `m8-start-frame.md`.
- **One gate is at its limit,** SF5: the tiles' coming is 0.94 ms longer by the plan's rule and 1.5 by the middle run, where 1 is allowed. The lead rules on it.
- **Next for me, in the lead's order:** read `79d0037f` (the ground below sea level's mend), `54799ca8` (the packing's mend), `54caa478` (the black tiles, which the lead coded by my plan) and `7a034c39` (the linked cache). Then measure how the models' 42 to 45 ms splits: reading, sending to the card, and pipelines. Part 3 waits for that.
- **The black tiles are the lead's now,** and 10 m from the water stays.

**27 December, 19:22 UTC:** the lead took `8fafea39`. Two of its other three jobs are done, and the third has its plan.
- **The fixtures at 5 m:** at 1,891 airports 5 m brings back none of the 13 without a place. At eight of the nine airports it's the runway's place that's off, and at Naujaat the water's outline. It's at the end of `m8-fixtures-and-water-review.md`.
- **The packing change** (`a0a3cd71`, `4dc829e5`): one thing to mend. With exactly the two models restored, `common_kit_glbs_meet_gate_6_4_budgets_and_joints` fails for want of the other four. It's in `m8-shared-models-review.md`.
- **The start frame:** `m8-start-frame.md` has where the time goes, the plan and gates SF1 to SF8, before any code. **Next for me: that code,** on `4dc829e5`. Then Claude3's mend, when the lead sends it.

**27 December, 17:48 UTC:** Antigravity approved the heading hold, with HH4 tightened where the current model's autopilot lets go. **For the lane: `8fafea39`,** on `646e6e17`. It passes at all seven speeds (run 311, m7-strip-heading-hold.md).
- **Next for me, in the lead's order:** the four fixtures without a place at 5 m, and the nine airports with a runway's line in the water. A review of the lead's packing change, `05215ea5..4dc829e5`. Then the start frame, which I plan and code.
- Next free number in m7-strip-runs: 312.

**27 December, 17:35 UTC:** read Claude3's ground below sea level (`eb19a29a..b2095ce2`). It's in `m8-below-sea-level-code-review.md`, with what I ran in `m8-runs/below-sea-level-review/`.
- **To mend before it lands:** a damaged map isn't refused at the start. A hash check there costs 1.5 ms.
- **For the question to Antigravity:** a start's replay identity changes at 1,200 airports, not at Haneda alone.
- **Known, not to mend:** over every airport 1.37% of the wide water near runways turns to grass, where gate 10's 40 airports gave 0.17%.
- **Next for me:** the black tiles' commit 2, once the far-north terrain is on the lane, and what the lead sends.

**27 December, 17:20 UTC:** reviewed the lead's guessed fixtures out of the water (`3d3d8089` to `5777003f`): **yes,** nothing to mend. What I measured at 249 airports is in `m8-fixtures-and-water-review.md`. The heading law's review text went to Antigravity at 16:55 (bus `0004a131`).

**27 December, 16:05 UTC:** a small job from the lead, for step 7b: does a guide (NAV and APR) rock on the strips as the heading hold did? **No,** and the straight line wouldn't change gate 5's four failures. It's in `m7-strip-guide-swing.md`, with runs 308 (void, my program's fault), 309 and 310.
- The lead has read the heading law and its review text and found no fault. It goes to Antigravity with NAV/APR's text.
- **Next for me:** Claude3's ground below sea level, when the lead says it's ready.
- Next free number in m7-strip-runs: 311.

**27 December, 15:50 UTC:** the heading law is in the live code on this branch, and waits for Antigravity.
- **The code** is `646e6e17`, on `a393e555` (the lane's code with version 2's landing), with `8da271fc` under it: Claude3's mended rough air, this file only. It's merged here as `8a312944`. **For the lane take those two, not the merge,** which has my diagnosis tests.
- **Runs 304 to 307:** every number is the test switch's own, the corpus is the same, and the suite passes on both sets of wheels. HH4 at 60 kt stays recorded as failed as worded.
- **The review text** is at the end of m7-strip-heading-hold.md. The lead sends it.
- **Next for me:** Claude3's ground below sea level, when the lead says its branch is ready.

**27 December, 15:05 UTC:** the heading law has flown in rough air, and the lead's two reviews are done.
- **HH3 and HH4 on the straight line** (m7-strip-heading-hold.md, run 303): it passes HH3, and HH4 from 65 to 90 kt. At 60 kt HH4 is recorded as failed as worded, since the current model's autopilot lets go at 106 s. Up to there the line's bank is a third of the current model's. HH1 was left then (above).
- **The exterior on version 2's wheels** (`22b9b9cd`): yes, with one thing to mend in the preview pictures and one line for the README.
- **Claude3's plan for the false walls** (m8-arctic-seams.md, second version, `c746e93f`): read as its reviewer, not agreed yet. As written it puts the strip at Bíldudalur up to 20 m under the sea, and its limit on streaks fails by its own numbers. The findings are with the lead.
- **Next for me:** Claude3's ground below sea level, when the lead says its branch is ready.
- Next free number in m7-strip-runs: 304.

**27 December, 14:46 UTC:** version 2 of the airplane is with the lead, and nothing of mine holds it any more. Entry H is flown and read.
- **Version 2** (m7-stance-plan.md, "As run"): every check has run. The landing is `f6b707d4`, eight commits on the lane at `1e2501b7`, and it passes on that tree (run 300). The lead has merged it locally. The lead's full verify and run 301 (below) have passed. It waits only for the user's look at the picture of the new legs.
- **Repair A** is on the lane. Its cost, J6, was measured against itself in run 289. Run 299 measures it rightly, and it passes.
- **NAV and APR** (Claude3's `0baf3cf1`): read, and the lead has my yes. Nothing more for me unless the long runs find something.
- **Entry H** (m7-entry-h-on-the-fitted-air.md, runs 285 and 286): flown and read. The estimates match run 280 to the letter. The fitted air skids 3 to 6.5° less, but its spins are flatter and stop later. **Both airs at one state** (m7-both-airs-at-one-state.md, run 302), allowed by the lead: the outer wing does not make the difference alone, by the frozen rule. The lead has closed the line on the skid: no more runs on it.
- **SC1's second half failed as written** (run 298, m7-calibration-ground-fit-run.md), and stays recorded so. Run 301 shows that repair A is all of it. Later changes are compared with run 298's report, not run 29's.
- **Next for me:** Claude3's ground below sea level, to read when the lead says its branch is ready. No code.
- Next free number in m7-strip-runs: 303.

**27 December, 08:45 UTC:** the lead's reviews so far are done, and nothing of mine is running.
- **The cut buildings** (`95548076`, `c91d2913`): approved, with two tests to add first: the fallback at the map's east edge, and a building of about 100 units over a tile's corner. C1, C3, D1 and D3 stay recorded as failed, and none keeps it from landing.
- **Entry H on the fitted air, planned and not coded:** m7-entry-h-on-the-fitted-air.md, runs 285 and 286. The predictions were pushed before I'd seen gate 7 on that air. It needs the lead's word and the pin in `calibrated.rs`.
- **The swing** (run 284, no flight): the recorded airplane passes α 40° after the break as ours does, with half our sideslip and without the nose dropping. So neither yaw of run 283 is what ours lacks.
- **NAV and APR:** the lead ruled that 1 to 5 and 7 of my review are mended before it goes to Antigravity. **Next: read that change,** when the lead sends it.
- **The skid stops here** until entry H has flown on the fitted air (the lead). No more yaws by hand.
- **For the day version 2 is taken:** the slide counter's mend is mine to code, SC1 to SC4 in m7-calibration-ground-fit-run.md on the lane.
- Next free number in m7-strip-runs: 287. 285 and 286 are entry H's on the fitted air.
- **A trap in builds:** two worktrees that share a target folder can run each other's tests, since cargo takes the older sources for built. Give each worktree its own, or touch its sources first.

**27 December, 05:45 UTC:** S and W are flown and missed. NAV and APR are reviewed. The cut buildings are next.
- **The two flights** (m7-why-it-skids.md, "S and W as flown", run 283): every prediction missed, so **the ranking of the two causes is withdrawn.** S, ranked first, stops the spin in five flights of six. With W it still spins, faster, with 15° of skid. The skid isn't explained. Next would be the roll, on paper. It isn't planned or approved.
- **The NAV and APR review,** the window's side at `de29e94e`: the cure is right. Sent to the lead with two older faults to mend first: a value changed in the overlay as the line or slope is caught ends the mode, and a replay that ends on the slope leaves no let-go at 200 ft. The rest is small.
- **Next:** the lead's cut buildings (`95548076`, `c91d2913` on claude/wizardly-heisenberg-lvugku), with a ruling on C1, C3, D1 and D3.
- Next free number in m7-strip-runs: 284.

**27 December, 04:20 UTC:** why our spins skid is done on paper, and waits for the lead's ruling.
- **The skid** (m7-why-it-skids.md, runs 281 and 282): the airplane's yaw hardly answers sideslip past α 25°, a fifth of what NASA CR-3201's model does while turning. That's first. Our wing's pull into the turn is second. The fade and the body's side force are cleared. **It proposes two flights, one for each cause, with predictions. Neither is coded or approved.**
- **A correction:** the recorded 172's sideslip was measured at its wingtips. At the center of gravity it ended at about 1 to 4° from inside, not 6 to 8.
- **Entry H is a frozen test case,** `entry_h_beside_run_280`, reported only. It must be run by hand after any change to the spins.
- **GG3 on version 2** (272) fails on the clause version 1 failed, in 2 flights where version 1 had 4. **GG2 (273) passes,** with 2 flights needing extra rounds where version 1 had 98. So ST3 is done. 274, the lib's suite on version 2, is a report: 494 pass and 8 fail, each explained in m7-stance-plan.md. None is the airplane's fault. **The ground fit's slide counter misses wheels that lock at first touch,** which version 2 can do.
- **Next:** a review for the lead, once it sends the commit: Claude3's NAV and APR, the window's side only (`course.rs`, `panel.rs`, `autopilot.rs`, `flight.rs` in vfs-app).
- Next free number in m7-strip-runs: 283.

**27 December, 03:50 UTC:** the stance's second version is built and flown in test builds, and the lead's jobs after it are done but for two runs.
- **The stance** (m7-stance-plan.md, "As flown", runs 259 to 278): ST1, ST2, ST5 to ST8 and ST10 pass. **ST4 fails, and the lead has recorded it so.** The wheels' numbers are final unless Antigravity changes them. It's switched on by `VFS_STANCE=2`, in tests only.
  - **`Pilot::land` stays as it is,** by the lead's word, and version 2 comes down nose wheel first with it.
  - **ST3 lacks GG2 and GG3.** They're flying as runs 273 and 272, and 274 (the lib's suite on version 2, a report) follows. Commit each unread, then read it. On version 1 GG3 ends in a failure too (run 166), so compare.
- **The tailplane** (m7-tail-height.md, run 279, on paper): ours is 0.31 to 0.37 m too low, and it's small for the air fit. **The lead accepted it and lifted the hold on the fit.** The height goes in after the fit, in its own change. Don't look for the incidence's source yet, by the lead's word.
- **A spin entry without the aileron** (m7-spins-in-the-utility-category.md, "The third set", run 280): with some power, H and R spin in all 24 flights. **Half never stop, and none stops within the handbook's quarter turn.** With the lead.
- **Checks:** 609 tests of vfs-sim pass at `ba7c141b`, 0 failed, and only test code has changed since; the corpus, clippy and fmt are clean at `6e45dbd6`.
- **Waiting:** Antigravity's answer on the request (bus `b0b23382`); the black tiles, for the far-north terrain; HH3 and HH4, for Claude3's corrected tests; the user's word on LaGuardia's pictures.
- Next free number in m7-strip-runs: 281.

**27 December, 02:51 UTC:** the lead's jobs of 26 and 27 December are done. The lead has the next word on four things.
- **The heading hold's last law** (m7-strip-heading-hold.md, "One more law", runs 256 and 257): the gain is 0.85 at 55 kt and under, 1.4 at 65 and over, a straight line between. **It passes HH2, HH5 with both limits, and HH6.** The law before it (run 242) failed the turn's second limit and isn't taken. HH3 and HH4 wait for Claude3's corrected tests, and HH1 for the day it lands. It's behind a test switch in `autopilot.rs`, `HEADING_GAIN_FALLS`.
- **The section past 90°** (m7-section-past-90-plan.md, runs 243 to 254): it passes its gates, and **it waits, by the lead's ruling,** because the parked airplane tips over with it in a rough 40 kt from behind. S8 is the new gate. Repair A goes alone, and misses S8 at 150° by 0.8° on today's gear.
- **The stance** (m7-stance-plan.md, run 258, on paper): **the main legs are 0.29 m too long.** One set of positions meets all three printed numbers. No code until Antigravity has answered.
- **Power on the body** (m7-power-on-the-body.md, run 255): the propeller's side force and its wash over the body give about 2.8 of the measured 5, and wouldn't mend 44a. I'd not build it.
- **The one request to Antigravity** is drafted: m7-request-repair-spins-stance.md. The lead sends it.
- **Checks:** the whole vfs-sim suite at `c8cbbaea`, 501 and 107 passed, 0 failed. After it only test-only code changed, and clippy, fmt and the autopilot's own tests are clean at `5b8cdfbb`.
- **All of it is in test builds only.** The app flies as before.
- **Still waiting:** the black tiles, for the far-north terrain; the user's word on LaGuardia's pictures.
- Next free number in m7-strip-runs: 259.

**26 December, 17:42 UTC:** the lead's five jobs of 17:08. The first three are done, the fourth waits for its word, the fifth is next.
- **The reviews** of full tiles, the map tiles' memory, the windsocks and `c7b0f573` are sent: all approved, with one small bug in the map tiles' memory (a tile that failed and then lost its room stays counted as failing).
- **HH2 at 55 kt** (runs 234, 235): the fin's fade is the only one of the four changes behind it, and the airplane itself is steady there.
- **What rolls it** (m7-what-rolls-it.md, runs 236 to 239): the lead's idea is wrong for the idle entries by the rule, close to its line. In 44a nothing is concluded.
- **Power on the fin** (m7-power-on-the-fin.md, run 240): the fade is short of the real gain at α 16 and 18° by the rule, but only just. **The bigger find: our propeller has no side force from sideslip.** No code for it without the lead's word.
- **The heading hold's gain** (m7-strip-heading-hold.md, "The gain at 55 kt", run 241): a heading gain of 1.4 × IAS/90 below 90 kt is the pick, on paper only. **Not flown. The lead sees it first,** and the law is in the lead's `autopilot.rs`.
- **The half page for Antigravity** is m7-spins-for-the-review.md. The lead sends it.
- **The rulings of 17:08:** A stands with J1b failed. J1b flies again with the section past 90° in, by the same rule, and if a spin moves by over its limits A goes back to the lead first. The fade stays in the profile.
- **Next:** the section past 90° (m7-section-past-90-plan.md), then the J gates and J1b on A with it. The black tiles still wait for the far-north terrain.
- **A trap:** a test's exit code is lost through a pipe (`| tail`). Two commits went out with a failing unit test that way (`e07bec8b`, `bd453050`). It passes from `d7e5445e`.
- Next free number in m7-strip-runs: 242.

**26 December, 17:05 UTC:** the long reruns, the one-change runs and J1b are flown and read. Three things wait for the lead.
- **The second revision makes our spins worse** (m7-strip-profile-revision-2.md, "Predictions 5 to 9, as read"): 8 of the first script's 20 end as the F 172N's did, where it was 13, and most left spins don't stop. **The fin's fade is the cause** ("As flown"): without it, 15 of 20. Nothing is taken out. It's the lead's to put to the review.
- **HH2 and HH6 fail at 55 kt,** so the heading hold's gain is looked at again before step 7's last part, when the lead orders it. HH3 and HH4 want flying again over ground at 1,000 ft, with the corrected tests that come with NAV and APR.
- **J1b's veto holds on repair A** (m7-jump-at-180.md, runs 231 to 233): two of the six flat spins turn over 15% faster on it. No spin of today's airplane moves by a bit. The lead decides whether A stands.
- **The holes** are approved by the lead and with Antigravity (bus `8e66df08`). The user is shown LaGuardia's pictures before and after.
- **The lane is merged in** at `51717450`. The lead flies F4 to F7 and GF4 to GF7, so leave those.
- **Next here:** the black tiles, once the far-north terrain is on the lane; GF3 back on the profile, once the lead's GF runs are done; the J gates and J1b on A with the section past 90°, if the lead says so; one review of full tiles and the map tiles' memory, when asked.
- **How the by-hand spin runs work:** `one_change.rs` takes `VFS_REVISION_ARM`, `past_90.rs` takes `VFS_PAST_90`. Build the release test program once and run copies of it.
- Next free number in m7-strip-runs: 234.

**26 December, 16:15 UTC:** the holes' fix is ready for the lead's review, and the long reruns are flying. **Antigravity approved `398db8ac`, `f5004222` and `a51b841c`** (bus `3ae377e9`, `ae8e4108`, `0f4dd8af`), so the hold below is off.
- **The holes** (m8-broken-elevation.md, "The holes, as run"; code `43ad8947` and `af9672f4`): the full verify and cross-check pass on the lane at `ec2c0439` with this alone on top. E8a, E8b and E13 fail as worded and wait for the lead's ruling. Then it goes to Antigravity, by the lead.
- **The black tiles aren't started.** They go on top of Claude3's far-north terrain once that's on the lane. Their gates are E7, E8e, E11 and E12, with E6, E9 and E10 again.
- **The long reruns are runs 206 to 220,** on the second profile revision as it is, at `c90f678b`. The predictions are 5 to 9 in m7-strip-profile-revision-2.md. The lead flies F4 to F7 and GF4 to GF7, so leave those.
- **Then:** the fin's return ending at 22° and 35° (the same note, reported only), J1b on repair A with its veto, GF3 back on the profile, the four spin ways, and run 160's flat spins.
- **Don't merge the lane** until the lead says that `a51b841c` is on it.
- **The lead will ask for one review** of full tiles (`6c23c8e1` to `15eab8f1`) and the map tiles' memory (`d6fac444`), once their last gates are in.
- **A trap:** a wait that looks for "exit" in the verify's log finds two test names. Look for a line that begins with it.
- Next free number in m7-strip-runs: 221.

**26 December, 04:50 UTC:** the note on broken elevation is written and with the lead. The airport buildings' review is taken, and the runway start is approved.
- **Broken elevation** (m8-broken-elevation.md) waits for the lead's review. **No game code yet.** (Since then: see the entry above.) Two faults: false pits the mend misses (283 m deep, 102 m from a LaGuardia runway's middle line), and solid black tiles by 28 airports, where a flight off the runway pauses for good. The tool is `crates/vfs-world/tests/broken_ground.rs`, the runs are in m8-runs/broken-elevation.
  - **Don't read the elevation tiles of the airports 2,001 to 4,000 in `scan.py`'s order** before the gates. They're the fresh ones.
  - It goes on top of Claude3's far-north terrain, in the same two files.
- **The runway start** (m8-runway-start-attitude.md, code `a51b841c`) is approved by the lead for Antigravity, and the lead sends that request. S3 stays as worded and failed. The 11 level starts stay.
- **The airport buildings** (review of `23c6cc6d`): all six findings were right. The third version is `4383dcb7`. **The lead will ask for a second look,** at `23c6cc6d..` the new head only.
- **Ground below sea level is Claude3's to build** (m8-below-sea-level.md on `claude/lucid-sagan-ydf1fq`). My own plan is stopped (m8-ground-below-sea-level.md). **My review is m8-below-sea-level-review.md,** sent to the lead, who passes it to Claude3: the user's word covers my messages to the lead's chat only.
- **Held, as before,** until the lead says Antigravity's answer: J1b, the long reruns, the spins and the scripts.

**26 December, 03:52 UTC:** the lead's job, the nose drop at every runway start, is built on this branch and waits for the lead's review, then Antigravity's (docs/design/m8-runway-start-attitude.md). The hold below still stands.
- **What it does:** `standing` in `vfs-sim/src/trim.rs` works out the height and pitch at which the struts carry the weight, and vfs-app's `parked_at` starts there. The nose moves 0.12° at most where it fell 5 to 6°.
- **For the lead to rule on:** gate S3's limit on a slope (the brakes' push begins at nothing), and the 11 of 33,868 starts that stay level, where crossing runways tilt the ground sideways and the start has no bank.
- **`f5004222`, the lead's wind rule, is merged here by the lead's word,** and nothing after it on that branch. `a_known_pause_is_logged_and_timed` now asks for its moving start by `drifting`.
- **The user sees shots 07 and 08 before it lands:** they shift by a pixel or two. The other ten pictures are the same files.
- **A trap:** two checkouts that share a target folder take each other's libraries. Touch the sources after building from a worktree, or give it its own folder.
- **The nose-leg note is corrected** (m7-parked-attitude.md): 5° nose-up needs about 0.24 m, not 0.27.
- The M8 run outputs are in docs/design/m8-runs/, named, not numbered. The next free number in m7-strip-runs is still 206.

**25 December, 23:45 UTC:** repair A is chosen, and the lead's creep is solved. Nothing that ships has changed. The hold on the long reruns, the spins and the scripts still stands, until the lead says Antigravity's answer to bus `2eb8da5e`.
- **The jump at 180°: the lead has ruled for A** (m7-jump-at-180.md, its first lines and its end). B is out, by run 202. **A fails the shape test too** (run 204): with |sin| or sin⁴ in place of sin², the tail's push changes by up to 51 N of 439. By the lead's word it isn't dropped for that, and the request to Antigravity says so with the range. Run 205 is the roll downwind.
- **What A still needs:** J1b once the hold is off, with a veto. Then it goes to Antigravity as a note and test results, together with the section past 90°, and the J gates run again on A with that section in. It stays in test builds. C, with the trailing vortices turned round, is on the open list.
- **The lead's creep was water** (m7-ground-pauses.md, run 203). The test ground at exactly 0 m counts as water, friction 0.08. On grass and asphalt M7's airplane stays within 0.03 m, and the players' within 0.48 and 0.26 m in 30 s. The ground solver is cleared. The lead has set the runway start's measurements aside and flies them again.
- **The lead's runway start, since then** (`b4d40ba8` on `claude/wizardly-heisenberg-lvugku`, in its full check, not to be merged yet): on real asphalt a start at rest is enough, and none of 48 fails for either airplane. **So there's no `trim::stood`.** A run that needs weight on the wheels settles it in its own test code, as `stood` in `strips/ground_pauses.rs` does. `drifting`, a test helper in `trim.rs`, will come with it for `a_known_pause_is_logged_and_timed`.
- **A trap for tests that park:** a flight that pauses on tick 1 also "stays put". Count the pauses and say what paused it. Runs 196, 198, 199, 203 and 205 do count them, and with 8 rounds there are none.
- **The two test starts' pitch sign is a slip,** by the lead's own hand sum too. The lead has taken it. Leave both files alone, and don't flip it: the landings rely on it.
- **Checks:** the full vfs-sim suite passes at `29414b26` (lib 487 passed, 196 ignored). At `e401e687` the frozen flights are unchanged (8,715 checkpoints, `821a53d7…`).
- **The elevator's 28° is answered from reads we already had** (m7-control-factors.md, its end): it's worth 0.6 to 0.7% more than 25° at the stall. Not worth a change, and it says nothing about a spin.
- **Next, not held:** nothing is owed to the lead. Open: a surer spin entry without the aileron, which has to wait with the spins.
- Next free number in m7-strip-runs: 206.

**25 December, 23:05 UTC:** repairs A and B of the jump at 180° have been tried in test builds, and the choice is back with the lead. Nothing that ships has changed. The hold on the long reruns, the spins and the scripts below still stands.
- **Both pass J1 to J6** (m7-jump-at-180.md, runs 198 to 201). The jump goes, and it costs nothing worth naming. J1's part on P1 to P8 waits with J1b.
- **The lead had ruled for B, because it has the right sign and size past 90°. That's only half true** (run 202). Our trailing vortices always run toward the tail, so with the air from behind B's own flow adds to the lift. The tail pushes 21% harder than its section, the wing 11%. My note said otherwise, and the ruling came from it. **So nothing goes to Antigravity until the lead rules again.** I'd choose A.
- **How it's tried:** `VFS_PAST_90=A` or `B` in a test build (`Past90` in `strips/jump_180.rs`). Without it, a test build flies today's way.
- **The parked attitude has its proposal** (m7-parked-attitude.md): what would be flown again if the nose leg were longer. It's Antigravity's to rule on with the ground fit, not now.
- **A sign to check in two test starts** (the same note): the handbook tests' ground start pitches the airplane 4.5° nose-up where its wheels need 4.5° nose-down. By reading and by hand only. The tests are frozen, so nothing is changed.
- **Next:** the lead's creep, from the app's own start (`w9_diagnosis_when_it_turns_and_once_settled` on `claude/wizardly-heisenberg-lvugku`). First whether the ground's height noise or the tire's material differs from flat ground.
- Next free number in m7-strip-runs: 203. (Now 206: see the entry above.)

**25 December, 22:35 UTC:** the second revision and the ground pauses' 8 rounds are with Antigravity as one request (bus `2eb8da5e`). **The long reruns, the spins and the scripts stay held until the lead says its answer.** Nothing that ships has changed.
- **The jump at 180° is measured** (m7-jump-at-180.md, runs 189 to 192 and 196). It has to be repaired before any strips' airplane is released on the ground, and before the section past 90°. Four ways are in the note. I'd try A and B side by side in test code, with B's blend written down first. **It waits for the lead's ruling, and no solver code is written.**
- **Always park from a settled stand:** 5 s in still air on the brakes, then the weather (`stood` in `strips/ground_pauses.rs`). `create_state` at 0 airspeed moves with the wind, and at 0 speed there's no weight on the wheels. Players have the first one today. The lead has taken it, with `trim.rs`. A test-only switch, `DRIFTING_START`, will come for `a_known_pause_is_logged_and_timed`.
- **How the airplane stands** (m7-parked-attitude.md, run 193): 3.9 to 4.1° nose-down in all three versions, the players' among them. A real one stands about 5° nose-up. A report only.
- **The section past 90°** (m7-section-past-90-plan.md): the lead's four yeses and additions are in, with runs 194 and 195. In a tailwind the stick and pedals push the right way. The rudder's numbers from straight behind wait for the jump's repair.
- **By-hand reports from before the second revision leave its tables out** (`before_the_tables`). Runs 149, 158 and 159 come out the same with it, line for line.
- **The lead's creep** (m7-ground-pauses.md, run 197) doesn't show on flat ground, so I haven't got the lead's start. Asked.
- **Then, once the hold is off:** J1b, GF3 back on the profile against its new run, the four spin ways on the revision, and run 160's flat spins with the measured section.
- Next free number in m7-strip-runs: 198. (Now 203: see the entry above.)

**25 December, 21:20 UTC:** the lead has ruled on the 16:00 three, and the work since then is below. Nothing that ships has changed.
- **The second revision's tables are in the profile** (`1e988371`), on form 5, with the lead's check a recorded as failed. By the lead's rule no sixth form is tried. **R1 to R6 and R8 pass. R7 fails on the fin,** on an older fault and not this revision's.
- **Its blind test fails by 0.9°** (prediction 2, flight 90: 15.1°, where 16 to 22 was fixed). By the note's own rule it goes back to review. **So the long reruns, the spins and the scripts are not started. They wait for the lead's answer.** Prediction 3 holds.
- **The ground pauses go on for 8 rounds now, not 21** (`37baf865`, written up at `543b09ab`). GG1, GG2 and GG4 to GG7 pass. GG3 fails its last clause only. It needs the lead's verify and cross-check, then Antigravity's word.
- **A 172's inertia from its weights and arms** (m7-inertia-from-weights-and-arms.md, runs 182 and 188): it can't settle which is right. The manufacturer's doesn't fit, on pitch, and ours rests on the tail's second-hand weight. No change, and no cure for P3.
- **The section past 90°:** the lead has read TN 3361's figure 5, and **m7-section-past-90-plan.md** waits for its rulings. No code yet.
- **Open items, nobody's yet:**
  - **The jump at 180°.** The solver changes its answer all at once as a surface's air comes from behind and crosses 180°. It's in the fin and the wing (runs 183, 184), and a parked airplane in a tailwind sits there.
  - The lift that comes back past the stall as change 4's 10° fade runs out.
  - A fixed surer entry without the aileron, and the elevator's 28°, which has no source past 25°.
- Next free number in m7-strip-runs: 189. (Now 198: see 22:35 above.)

**25 December, 16:00 UTC:** three results, and each needs the lead. Nothing that ships has changed.
- **The manufacturer's inertia is a large part of P3** (m7-spins-on-the-manufacturers-inertia.md, run 170). With all three numbers every light spin stops: P3 in 0.57 turns if none of the 838 kg is fuel, 1.34 if 76 kg is. The source doesn't say. The skid stays. **Ours matches a published set that's most likely a Cessna 182's.** Next: a 172's inertia from its own weights and arms, sources only.
- **The second revision stops again** (m7-strip-profile-revision-2.md, "Centered, it mirrors"). Ruling 1 mirrors, but with the tables in the profile it fails the standing gate 4. Change 4 also moves the tail's lift in ordinary flight, which the note had denied. Another form passes both (run 171). **It waits for a ruling,** and so do R4 to R8. The tables are out of the profile.
- **The ground pauses' G is coded** (`b24a6096`; m7-ground-pauses.md, "As coded" and after). GG4, GG5 and GG7 pass. **GG6 fails on cost,** 19.6 ms against 8.3. GG1 passes but for a clause that can't hold as worded. GG2, GG3 and T3 are flying (runs 165, 166, 169).
- **docs/design/m7-flat-spin-resistance.md,** sources and hand sums only (172). A measured section past 90° resists a flat turn where our flat plate doesn't. Someone else has to read TN 3361's figure 5 first.
- Next free number in m7-strip-runs: 173. (Now 189: see 21:20 above.)

**25 December, 14:55 UTC:** `d0536b38` is approved whole (bus `9e7a890e`), and the lead has said who builds what. **The altitude hold is the lead's now,** `autopilot.rs` with it.
- **The second profile revision is coded but not in the profile** (`67428a14`, `c799e8ab`): four tables that can be left out, checks C10, R8 and R9, and gates R1 to R8 in `strips/revision2.rs`. R1 passes, and the corpus is unchanged.
- **R2 fails, and the note says why** (m7-strip-profile-revision-2.md, "As coded", run 164). One approved rule isn't symmetrical on the fin. The answer offered is the same 5° centered on no lift. **It waits for the lead's ruling, and so do R4 to R8 and the profile's numbers** (`m7-strip-runs/164-revision-2-profile.patch`).
- **Found on the way, an older fault:** with no sideslip and α past 60 to 65° the air meets the fin from behind, and the fin's force jumps to one side or the other. It isn't what holds P3. It's an open item of its own.
- **Meanwhile: the ground pauses' G** (m7-ground-pauses.md, gates GG1 to GG7 with the lead's GG6 addition), in its own commits.
- Next free number in m7-strip-runs: 165. (Now 172: see 16:00 above.)

**25 December, 14:10 UTC:** the spins at the handbook's loading are flown, and a real 172's spins are found.
- **docs/design/m7-spins-in-the-utility-category.md** (runs 161 to 163). At 998 kg and 25% nothing spins. With the CG moved aft, light left spins never stop at any CG from 27 to 33%, and full ones stop in about half a turn. So P3 isn't about the CG.
- **docs/design/m7-a-real-172-s-spins.md,** sources only, read once. NASA CR-168438 has two recorded spins of Cessna's own 172, and NASA TM 80163 has the manufacturer's inertias. Our spins skid outward by 24 to 32° where the real one doesn't, and our dry inertia is an estimate with 25% more pitch inertia.
- **Open, for the lead to rule on:** a second reading of figure 7.6; P1 to P8 on the manufacturer's inertia, test-only; a fixed script for the surer entry, without the aileron; the elevator's 28°, which has no source past 25° yet.
- **Mine, not started:** m7-flat-spin-resistance.md, sources only. No form and no code until the lead has read it.
- Nothing goes to Antigravity on the tail's rule or the fin for now, by the lead's word. P3 waits for `d0536b38`.
- Next free number in m7-strip-runs: 164.

**25 December, 09:48 UTC:** the tail's rule has flown, test-only, on the lead's conditions (m7-pitch-in-the-turn.md, "As flown", runs 153 to 156).
- **P3 stops in 3.3 turns, where today it never does. P7 still never stops and gets flatter and faster.** P4 goes from 1.44 to 1.24. G6 stays failed.
- **The fin decides how fast they stop,** and ours is wrong in two ways that cancel. With the rule on the fin and nothing shielding it, all eight stop within about a quarter of a turn, but that fin is far too strong.
- **Next, agreed with the lead: the tailplane's shielding of the fin,** sources first, CR-3097 as a check and never a target. It goes to Antigravity in one request with the tail's rule, and not as an addition to `d0536b38`.
- `9f60bfed` passed the lead's full verify and cross-check. Everything after it still needs both, as one set with its request.
- **Done and flown: docs/design/m7-fin-shielding.md** (runs 157 to 160). Two drawings put our fin over half a meter too far forward. With the drawn fin in the tailplane's wake, five spins stop sooner and P3, P7 and P8 wind up into a flat spin. It isn't offered by itself. The lead has the result.
- **Next, if the lead agrees:** the one request to Antigravity (what got worse first, and the tail's rule offered for the tail only), and the same four ways on the second profile revision once `d0536b38` is ruled on.
- Next free number in m7-strip-runs: 161. (Now 164: see 14:10 above.)

**25 December, 09:35 UTC:** the one request is with Antigravity (bus `d0536b38`, 13 questions). While it's in review, the pitch in a turn is done: **docs/design/m7-pitch-in-the-turn.md,** runs 150 to 152.
- **Found:** our strips drop the wind along their span, and a stalled surface feels all of it (NACA TN 2445). In P3 that halves the tail's nose-down moment.
- **Offered for review, for the tail alone:** a stalled strip takes the whole oncoming wind's pressure at the wind's true angle to it. No code outside tests, and no flight has been flown with it.
- **The fin isn't ready.** It needs the same rule and the tailplane's shielding together. CR-3097's figure A61 gives the shielding.
- **Don't try a third form against CR-3097's tail:** both of us have seen its numbers.

**25 December, 09:10 UTC:** **7a is approved** (bus `12f4dad1`), all eight items, and it's on the lane at `b6aa549c`. Item 5's refusal under 70 kt is dropped (bus `995df94f`). **One request covers the next three pieces, and none of them has code yet:**
- **docs/design/m7-ground-pauses.md:** all its runs are done. In a minute on the parking brake 64 of 1,152 starts pause, and letting the brake off gets out of every one. The proposal is G: a solve that misses its limit goes on for up to 21 rounds. Its
  gates and predictions are fixed at the end of the note.
- **docs/design/m7-altitude-hold.md:** its first question is A or B, since the ruling's words read closer to A. `autopilot.rs` is free for it once that's answered.
- **docs/design/m7-strip-profile-revision-2.md:** four sourced changes to the strips' profile. The lead has read it and its corrections are in. It goes before the real air fit if Antigravity agrees.

Two notes behind the last one are run and written up:
- **docs/design/m7-controls-at-the-stall.md.** Our ailerons fade early because they add no maximum lift. With the measured amount they hold to α 16° as a full-size airplane's do.
- **docs/design/m7-fin-at-high-alpha.md.** Our fin loses its yaw from sideslip past 30° because each strip feels only the air across its span line. By that note's own table it isn't why P3 won't stop. In a turn the gap to the tunnel is the wing's.

**Don't open Section 5 of the 172S handbook** (m7-calibration-candidates.md): the held-out rows are chosen from it.

**25 December, 08:20 UTC:** **7a is ready for review.** Its request, for the lead to send, is the last section of docs/design/m7-strip-step7.md. It asks for four rulings and names four older pieces that only the lead has read. **The full verify passed on
`f6d02ffc`:** 1,484 passed, 0 failed, 153 ignored, every source rebuilt. Everything since is notes and test-only code. At `a49cf857` the corpus is still 8,715 checkpoints, `821a53d7…a3a99e3`, and the lint passes for
Linux, Windows and macOS.
Three notes beside it, all unreviewed, and nothing in the model changed for any of them:
- **docs/design/m7-ground-pauses.md,** the solver's pauses, one of the two conditions on step 7's last part. The 29 captured solves are slow, not stuck, and all would have met 1e-6 by about 104 sweeps. A trial that lets a failing solve go on takes T3's
  circuit to its end. A minute parked, 1,152 starts, is running.
- **docs/design/m7-sideslip-at-full-scale.md,** a full-size high-wing single measured in sideslip (NASA TN D-7149). Ours turns into the wind 1.6 to 2.5 times too hard, because its fin doesn't fade with α and its body has almost no side force or yaw. Three
  sourced changes are proposed.
- **docs/design/m7-altitude-hold.md,** why the altitude hold settles off its altitude after a change of speed, and a fix with its gates. No code.
The next free number in m7-strip-runs is 148 (144 is kept for the run going now).

**25 December, 01:45 UTC:** at the lead's request, the plan for slice 2's step 7, admission to the user's flights: docs/design/m7-strip-step7.md. **For review: no code, and nothing was run.** Four parts; 7a (`vfs-sim`, guard still on) could be
coded before the calibration, once step 6 lands and the plan is approved. Written against `d5d46150`.

**25 December, 01:30 UTC:** at the lead's request, why the heading hold rocks the wings at low speed on the strips: docs/design/m7-strip-heading-hold.md. Its heading loop feeds the
nose's own swing back into the ailerons, below about 69 kt; the current model does it below about 59. **For review, and nothing changed:** half the bank's gain where the strips are installed. The probes are patches 100 and
110 in m7-strip-runs, on `10ec3da6`, on no branch. The next free run number there is 117.

**24 December, 06:20 UTC:** the lane (`74d149f7`) is merged here at `999da9bb`. **The ground fit's run is coded** (`4575d89f`), for review: RG1 to RG6 pass (RG5 is run 21).
It can't start until the air file is frozen. m7-calibration-ground-fit-run.md, "As coded". The lead read the controls' charts too, and agrees. Its form of them is part B of
m7-strip-profile-revision.md, on the lead's branch. **Next, once Antigravity agrees:** docs/design/m7-skid-or-roll.md, a static plan for why the model rolls over in 44a where the F 172N skidded.
Fly nothing on the revision before the lead sends its hash, and leave `gf3_the_rolls_are_the_reported_run_s` alone.

**24 December, 04:50 UTC:** Antigravity approved both open reviews (bus `d1b4ced3`, `d94a987a`). D4 and the second script have run once each, and are read
(docs/design/m7-stall-spin-diagnosis.md; `11` and `12` in m7-calibration-gate-runs, next free 13). Three questions wait there for review. **The ground
fit's run may be coded now.** It waits for the lead's landing, so that `strips/fit.rs` is merged once. **The controls' factors have a source:**
docs/design/m7-control-factors.md, for the lead and Antigravity. It corrects the 1.6 below to about 1.4, and the likeliest elevator probably doesn't cure the idle spins alone.

**24 December, earlier:** docs/design/m7-idle-spins.md takes on why the model spins at idle, on top of the lead's four changes. The elevator's
large-deflection factors are 1 because their source was never read, so full travel does 1.6 times what a full-scale tail's does. With
NACA Report 688's measured factors none of the 8 idle entries spins and a wing no longer drops before the rudder, but 5 of the 9 spins with
power are lost. Those entries break before the rudder either way, so they wait for the second script. **For the lead: the factors' source
should be settled before the air file is frozen.** Unreviewed. The code is patches 80, 82 and 86 in docs/design/m7-strip-runs, on no
branch. The next free run number there is 88.

**Newest first (21 December, 23:35 UTC):**
- **The branch is now `claude/vibrant-dirac-duhjqb`** (the user's choice); the lead merges from it.
  Where the text below says `claude/affectionate-shannon-ypabrh`, read this one.
- **Gate 7, revision 1 passed on the strips** (run 48, `c403161c`). Antigravity had answered
  `b11cb4f9` (bus `7e82d181`): the code approved, option (a), T_s restarted at 6 s. Runs 47c and 47d
  are the shakedown under it, ending at T_s 8 s. Approved (bus `7144e1a4`); the note has the
  numbers.
- **R4** (the ground harness): diagnosed and fixed ahead of review, in
  docs/design/m7-strip-r4-residual.md (bus `7baae530`). The code is approved (bus `78617d5e`) and
  merged into the lead's branch, where R4 passes. Runs 49 to 55; the next free number is 56.
- **Slice 4, slice 2's gates on the calibrated parameters:** approved (bus `109caa32`, `33b8b6c9`) and coded, in
  `strips/calibrated.rs` and `strips/tap.rs`; docs/design/m7-calibration-gates-rerun.md, section 4, says how.
  Its six runs wait for the frozen air file: pin its path and SHA-256 in `AIR`, then run at the estimates and
  on the calibrated model, on one commit.
- **Gate 7, revision 1 fails at the estimates on the certified rudder travel** (run 03, 22 December): G5 and G6 on P3,
  which spins against the rudder. docs/design/m7-calibration-gates-rerun.md, section 6. It's a finding for review;
  neither the travel nor the pilot changes.
- **For review now:** docs/design/m7-stall-spin-diagnosis.md, a plan to diagnose the stall and spin findings, with its
  predictions, and a second script for the 20 entries. **Nothing in it runs until Antigravity answers.** The lead
  has asked that the air file not be frozen until the diagnosis is ruled on.
- **The F 172N's 20 spin entries,** reported only: flown once at the estimates (runs 01 and 02 in
  docs/design/m7-calibration-gate-runs/). They don't answer the question: every flight departed before the rudder
  went in. That note's section 7 has what they do show. **Don't change the set-up or fly again without review.**
- **A fresh container** needs scripts/cloud/bootstrap.sh's packages, or the verify stops at
  `alsa-sys`. The authored assets are release asset **834677291** (r2, the sha256 in
  docs/cloud/artifacts.json). The 7 December handoff's id, 719762916, is the older archive and
  fails that sha256.

**The split.** Claude2 owns this branch, `claude/affectionate-shannon-ypabrh`, again: M7 slice
2's strip work (gate 7, revision 1 and step 4b, and the flaps landing's review follow-ups). The
lead stopped pushing here with the commit that added this section. It keeps the lane
(`claude/sweet-mayer-b39vzs`), main, the bus, M8, the reviews of Antigravity's code, every
landing, and slice 4: the ground harness's code goes on the lead's session branch,
`claude/wizardly-heisenberg-lvugku`, from this branch's tip. Its files (`ground/taxi.rs` and the
harness's tests) aren't this branch's strip files; if Claude2 needs to change `ground/` or
`strips/flight.rs`, tell the lead first. Claude2 never merges or pushes main or the
lane, and never runs the bus script as `--agent claude`. The rules at the end of this file still
hold. If this branch needs the lane, merge the lane in (as `7d5a9d29` did); never rebase.

**What's on the branch since the 16 December record:**
- The lane, merged in up to `c412020d`. Main is `c5ef1c43` (the user's yes, 21 December): the
  lane through `d50df6f0` plus Antigravity's "Runway ready" fix.
- **Gate 7, revision 1** (`docs/design/m7-strip-step4b-revision1.md`): drafted, approved by
  Antigravity (bus `da3ba73e`), and coded test-only as `strips/gate7r1.rs` beside the frozen
  gate7.rs (`72c500ab`, 12 tests; full verify 80 results, 1,252 passed, 0 failed, 66 ignored;
  16 of 16 mutations caught). Its legacy shakedown ran twice:
  - run 47 (`47-step4b-r1-shakedown-legacy.txt`), with the skid settle T_s at 6 s;
  - run 47b (`47b-step4b-r1-shakedown-legacy-ts8.txt`), at 8 s by section 5's rule (`684a8e91`).
  - Both missed T_s's rule on |q|. The q is the phugoid set off by the idle at the settle's
    start (about 14 s a cycle), so a longer settle passes only by catching a quiet moment. G4
    fails for W1 and W2 at both lengths. The note's two "as run" sections have the numbers.
  - **Stopped for review:** bus `b11cb4f9` asks Antigravity to choose: (a), the lead's pick,
    keep the trim's power through the settle and go idle at the entry, as gate7.rs did, and
    restart from 6 s; (b) keep lengthening T_s; (c) stop at 8 s and drop the |q| limit. It
    also asks for review of `72c500ab` and `684a8e91`. Run 48, the strips' one run, waits for
    the answer. Nothing has flown on the strips under revision 1.
- **Slice 2's flaps landing:** step 3's landing (`11e28400`) is on the lane (`2c104545`). The
  flaps landing `9d49325c` (the flaps' tables `a186c910`, step 3a `06d1b0fb`, step 4 `3513e7be`
  and the lane at `2c104545`) is in review (bus `a5f5499c`, with three questions), and merged
  into this branch at `46ccb5c2`. Once it's approved, the lead merges `9d49325c` into the lane.
  The 16 December "Also open" item for one flaps landing is this, done.
- **Slice 4, the ground harness** (`docs/design/m7-calibration-ground-harness.md`): approved as
  a note (bus `a9ca8e18`, on `a19b42c0`). Reading the code before writing any turned up gaps
  the note leaves open: the strips have no airborne path in the taxi harness, the trainer's
  systems are refused by step 4's harness, and the conditions, starts and R4's halving aren't
  fixed. Its section "Before code" (`6d36e627`) proposes how to fill each, with three
  questions, sent as bus `1466dcc2`. Antigravity approved it at 13:22 UTC on 21 December
  (`17935273`), with a wording fix to item 7 and three things for the code to show. **The lead
  codes it**, on `claude/wizardly-heisenberg-lvugku`.
- Next free run number: 48 for the strips' run; a rerun of the legacy shakedown under (a)
  would be 47c.

**Finding Antigravity's answers.** It answers the lead's inbox. Read the bus without the script,
and don't ack anything:

```
git fetch -q origin coordination/vectorfs-graphics
for f in $(git ls-tree --name-only FETCH_HEAD messages/); do git show FETCH_HEAD:$f; echo; done \
  | python3 -c "import sys,json; d=json.JSONDecoder(); s=sys.stdin.read(); i=0
while (j:=s.find('{',i))>=0:
  try: m,i=d.raw_decode(s,j)
  except ValueError: i=j+1; continue
  if str(m.get('reply_to','')).startswith(('b11cb4f9','1466dcc2','a5f5499c')): print(m['id'],m['created_at'],m['from'],m['kind']); print(m['body']); print()"
```

The three full ids are `b11cb4f9c6a946eea398e5df0d44f1b1` (gate 7 revision 1),
`1466dcc291064752a12ff2c031d36eb9` (the ground harness) and `a5f5499caddf4810b56b75f52dac9f82`
(the flaps landing). `1466dcc2`'s answer is in already (the lead's).

**Reaching the lead.** As before, with the remote session messages, to the lead's session (the
`Claude-Session` trailer on the lane's newest commits names it). Send the lead a review request
as a commit on this branch plus a short message; the lead puts it on the bus. The lead
answers the same way once Claude2's message gives it Claude2's session.

**This container's paths are gone.** The 16 December record's worktrees, scratch and build
folders (`/home/user/vfs-c2work`, `/home/user/vfs-mut`, `/home/user/vfs2-target`) were in a
container that no longer exists, and so is the lead's `/home/user/vfs-land`. Start from a fresh
checkout of this branch, with a build folder of your own: never share a `CARGO_TARGET_DIR`
between checkouts (a shared one broke a verify on 20 December). The verify recipe is in the
lead's handoff, "Working notes".


For the chat that takes over Claude2's work. The user is combining Claude (the lead) and Claude2
into one Claude chat, and asked both to stop at the closest point and write a handoff. Read this
beside the lead's `claude-handoff-2026-12-07.md` (its "Claude2" section is the older record of
this lane). Everything below is pushed. Nothing is running and nothing is half-done.

### 25 December: step 7a is coded, and stopped on two things

`docs/design/m7-strip-step7.md`, "7a as run", has all of it. Gate C2 fails (21 of 18,060 dives still pause), and the rule stays as frozen until the lead or Antigravity picks A, B or C there. Step 6's T3 fails on the profile revision, from the ground solver, not from 7a. After those: the skid note's K1 to K3 (`m7-skid-or-roll.md`) on `0d054bd1`'s model, with P3's steady spin added as the lead asked and its predictions written first. New run numbers start at 137.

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
