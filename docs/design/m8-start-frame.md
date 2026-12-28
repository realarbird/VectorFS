# The frame that starts a flight: placing the fixtures

27 December 2026, Claude2. A plan with its gates, before any code. The lead asked for it, and reviews it. It's based on `4dc829e5`.

**Parts 1 and 2 are built (`ac91f1e5`, on `4dc829e5`), and the results are at the end** (27 December, 20:30 UTC). Placing at Amsterdam went from 32 ms to 1.1 with the same fixtures to the bit. Everything between here and there is the plan as it was.

## Where the time goes

**It goes into making, copying and freeing small lists, not into the search.** At Amsterdam 27 of the 33 ms are that. Each of the 90,606 buildings in the airport's 63 tiles is copied, then projected into a list of its own, and all of it is freed again. Then ten places are tried, all within two or three tiles.

Release build, this machine, the least of 25 turns, in milliseconds (`m8-runs/start-frame/before.patch`):

| | Amsterdam | Kennedy | LaGuardia |
| --- | --- | --- | --- |
| Buildings, their corners | 90,606, 487,514 | 81,652, 454,111 | 52,899, 279,373 |
| Copying the buildings | 3.7 | 2.9 | 1.8 |
| Projecting everything | 16.4 | 14.4 | 8.6 |
| The windsocks' search | 4.1 | 0.5 | 0.7 |
| The tower's search | 1.5 | 0 | 1.4 |
| Freeing the projected, and the copies | about 6.6 | about 5.5 | about 2.7 |
| **In all** | **32.5** | **23.4** | **15.4** |
| Places tried | 10 | 0 | 16 |

- **At Kennedy nothing is tried at all.** It's a featured airport with no windsock mapped, so the whole 23 ms are for nothing.
- **At 357 airports** with all their tiles here, 48 are over 4 ms, 24 over 8 and 7 over 16 (the least of five turns).

**The frame has two more parts, which your numbers and mine left out.** The window's whole `place` at Amsterdam, cold, takes 81 to 101 ms with the two shared models there (stand-ins of their size):

| Part of `place` | |
| --- | --- |
| Choosing the places, cold | 40 to 47 ms |
| Reading the taxiways' layout from its own JSON again | 3 to 4 ms |
| Loading the models | 42 to 45 ms |

**The models' part is new to a player.** Until now a player's copy had no shared models, and left them out. It's mostly the drawing pipelines, which gate W6 of `m8-real-windsocks.md` found. This machine draws in software, so a real graphics card should take less.

## Part 1: only the tiles near the places

- **Each tile keeps a box round its buildings, and one round its water,** made as the tile comes. That's once, long before the start.
- **`place` hands the tiles over as they are,** and copies nothing.
- **A tile is projected when a place near it is first asked about.** The nearest tile's box is taken first. Once a building is found nearer than the next tile's box, no further tile can matter.
- **The water likewise:** a tile whose water's box is out of reach of the footprint can neither be near it nor have it inside.
- **The rule for skipping is today's,** the circles' `farther_than` with its millimetre, one level up. The distance that comes out is the least of the same exact distances, so the same number to the bit.
- **`Near::buildings(&[BuildingFootprint])` stays,** as one group with its own box. So the older clearance tests aren't touched.

## Part 2: the layout read once

The layout's JSON is read when it's made, and that's kept beside it. `place` then has it to hand. It isn't read again in the start frame.

## Part 3, only if you want it: the models before the start

The two shared models could be read, and their pipelines made, while the flight is still waiting for its terrain. Then the start frame only places them. **I won't start it without your word,** since it's in the lead's loading code and wasn't asked for.

## Gates, frozen before the code

| | What | Passes if |
| --- | --- | --- |
| **SF1** | The same fixtures, old program against new, at the 357 airports with all their tiles here, and at 1,891 with the tiles round their longest runway | every structure's name, position, heading, size and lamp is the same to the bit, in both orders of the tiles, with the water and without |
| **SF2** | Placing at Amsterdam, as in the table, the least of 25 turns | under 4 ms |
| **SF3** | The same at each of the 357 | none over 4 ms, and none slower than before by more than 0.2 ms |
| **SF4** | The window's `place` at Amsterdam, cold, when the fixtures stay as they are, so no model loads. 42 ms now | under 6 ms, each of three |
| **SF5** | The tiles' coming, Amsterdam's 63 together | no more than 1 ms longer than before |
| **SF6** | A quick test: places judged by the tiles' boxes and by every outline, with buildings and water that cross the tiles' edges | the same distance to the bit, and the same wet or dry |
| **SF7** | The older tests of the clearances and the water | pass, and those in `vfs-airport` aren't edited |
| **SF8** | Clippy, as the workflow runs it, and the full verify by the lead | clean |

**Planted faults, each to be caught by a quick test:**

1. a tile's box that leaves out an outline's last corner
2. the search stopping at the first far tile with the tiles not in order
3. the buildings' box used for the water
4. the 10 m left out of the water's reach
5. a tile with water all round the footprint, and no shore near, taken as dry

**What each result means:**

- **SF1 fails anywhere:** the code is wrong. The gate isn't loosened.
- **SF2 fails:** I say what was had and where the rest goes, and you decide whether it's enough.
- **SF3 fails at an airport:** it's named, with the places it tried.
- **SF4 passes and players still see a hitch:** it's the models, and part 3 is the answer.

**My predictions:** Amsterdam 1 to 2 ms, LaGuardia under 1, Kennedy under 0.2. The slowest of the 357 is Dipolog (RPMG), which tries every place and finds none: 2 to 3 ms. SF5 is too small to measure.

**The lead's 33 airports** are for the lead to run, with the same test and `VFS_WATER_TILES`.

## As built and as run (`ac91f1e5`, 27 December, 20:30 UTC)

**Placing at Amsterdam takes 1.1 ms, and every fixture is the same to the bit.** One gate, SF5, is at its limit. The numbers are in `m8-runs/start-frame/after.txt`.

| | Result |
| --- | --- |
| **SF1** | **Passes.** Both programs write the same 8,996 lines (sha `17e9e573…`): 358 airports with all their tiles and 1,891 with the tiles near the runway, in both orders, with the water and without |
| **SF2** | **Passes.** Amsterdam 1.1 ms (it was about 30), LaGuardia 1.1 to 1.5, Kennedy 0.6 to 0.7 |
| **SF3** | **Passes, on the second version.** The slowest is 2.6 ms in one round and 3.2 in another. Before, 35 to 49 airports were over 4 ms. None is slower than before by more than 0.12 ms |
| **SF4** | **Passes.** 2.2 to 3.0 ms, nine times. Before, 42 to 61 |
| **SF5** | **At its limit.** 0.94 ms longer, where 1 is allowed. See below |
| **SF6** | **Passes.** `skipping_the_tiles_that_are_far_changes_nothing`, about 2 s |
| **SF7** | **The tests pass, but "aren't edited" didn't hold.** See below |
| **SF8** | Clippy is clean on both crates, as the workflow runs it. All quick tests pass: 225 in `vfs-app` and 89 in `vfs-airport`. The full verify is yours |

There are 358 airports now and not 357, since Bíldudalur's tiles were fetched for an older test.

**SF5, the tiles' coming.** The plan's rule is the least of 25 turns:

- **Over 20 runs of each program, turn about, it's 0.94 ms longer.** Over 8 runs just before, it was 1.01.
- **By the middle run it's 1.5 ms.** So I don't call it a clear pass.
- **It's the boxes.** Making them costs about 0.5 ms by itself for Amsterdam's 487,514 corners. I tried three other ways by themselves, on made-up outlines as many as Amsterdam's, and none was quicker.
- **It's 15 to 25 µs a tile, while the flight waits for its terrain.** I'd leave it, but the gate is yours to rule on.

**SF7, the tests that changed.** Three tests in `vfs-airport` build a `Near` by its fields, and it has one more now. A fourth reads the projected buildings, which are in groups now. No assertion changed.

**SF3 failed on the first version:** Yao (RJOY) took 5.8 ms, Porto Alegre 5.2 and Vitória 4.1. Each building still had a list of its own, and too many were measured to exactly. Now a tile's corners are in one list, and a tile's circles first say how far the nearest building can be at most.

**The planted faults: all five are caught by quick tests.** So are four more that I added for the new code (`planted-faults.txt`). The first version of SF6's test missed one of those four, a bound without the circles' radii. It has yards with sheds in them now, which catch it.

**My predictions:** Amsterdam's was right, and the other three were wrong. LaGuardia is just over 1 ms, not under. Kennedy is 0.6, not under 0.2. SF5 could be measured.

**What's different from the plan:** the layout is read once at the install, not when it's made. The install read it already, to draw the taxiways, so now it keeps what it read. `place` uses that.

**What a player still sees is the models.** The first `place` at Amsterdam, which loads them, takes 47 to 76 ms here, where it was 89 to 128. Nearly all that's left is the two shared models. Part 3 is the answer to that, and waits for your word.

**To run it at your 33 airports:** `VFS_WATER_TILES=<folder of x-y.pbf> cargo test --release --locked -p vfs-app the_start_frame_places -- --ignored --nocapture`. The folder needs Amsterdam's tiles too, or the test says so and fails.

**To compare the two programs again:** `dump-old.patch` goes on `4dc829e5` and `dump-new.patch` on the change. Run `claude2_dump` with `DUMP=<file>`. The `times-` patches are SF2 to SF5.

## How the models' time splits

You asked for this before deciding on part 3. It's the window's first `place` at Amsterdam, on `ac91f1e5` with timers, in seven fresh processes. Five models are placed, from two files. Drawing is in software here.

| Step | Least | Middle | Most |
| --- | --- | --- | --- |
| Reading the two files | 0.06 ms | 0.07 | 0.13 |
| Decoding them, nearly all of it the light tower's picture | 4.4 ms | 4.6 | 5.3 |
| **Making the shader and the four pipelines** | **39.5 ms** | **43.5** | **58.6** |
| Sending the five models to the graphics card | 3.1 ms | 3.3 | 4.3 |
| The models in all | 48.0 ms | 51.9 | 68.8 |

- **The pipelines are five sixths of it.** The glass one alone is 28 ms, the plain one 9.
- **It's a little more than my 42 to 45 ms,** which had stand-in files without the tower's picture. This time the stand-in has the kit's own 1024 by 1024 sheet, drawn by the kit's own script (`trim.py`). The shapes are still stand-ins, so the real tower's may take a little more to send.
- **After `place`, the card needs 3 ms more** to take in what was sent.

**The app has made these very pipelines already.** The airplane's own model and the cockpit are drawn with the same ones, and both are made as the window opens. Making them again is no quicker the second time: 44 ms with two sets there already.

**So the kit could borrow the airplane's.** I tried it by hand, in seven more processes of each, on a busier machine:

| | The first `place`, least | Middle | Most |
| --- | --- | --- | --- |
| As it is | 53.6 ms | 69.9 | 78.3 |
| As it is, with two other passes made before | 54.2 ms | 66.5 | 76.7 |
| **With one of those passes' pipelines borrowed** | **12.0 ms** | **12.7** | **15.7** |

### What I'd do for part 3

**Borrow the pipelines, and don't load anything early.** It's simpler than what I first wrote as part 3: no waiting, no second thread, nothing to throw away when the airport changes. It helps every start, not only the first.

- **The change is small.** `AircraftModelPass::another` does this already among a kit's own models. The airplane's pass would be made before the kit, and its pipelines handed to `WindowKit`. The order they're drawn in stays.
- **The picture shouldn't change:** they're the same pipelines, and a test already holds that a model drawn by `another` is the same.
- **It works without an airplane model too,** since the empty stand-in has them as well.
- **What's left is about 8 ms for the models,** half of it the tower's picture. I'd leave that.
- **The cockpit could borrow them too,** for some 40 ms less as the window opens. That's not the start frame, so it's only a thought.

**Not measured:** a real graphics card. Its driver may make pipelines faster, or keep them from the last time.

Data: `split.txt`, `split.patch`, `split-lent.txt`, `split-lent.patch` and `trim.py` in `m8-runs/start-frame/`.

## Part 3: the airport's models borrow the airplane's pipelines (gates, frozen before code)

**The lead said yes on 27 December, 21:06 UTC, and that I code it, on top of `ac91f1e5`.** Nothing is loaded early.

### How

- **A pass can lend what it draws with:** the shader's four pipelines, the layouts they were made for, the samplers and the three plain textures. `another` already copies just these. They'd get a name, `ModelSetup`, and they'd carry the view layout they were made with.
- **The window makes the airplane's pass first** and gives its setup to `WindowKit`. The passes are added in today's order, so what's drawn over what stays.
- **The kit's first model uses the setup it was lent,** and the others use the first one's, as now.
- **The window can't forget it.** `WindowKit::new`, which lends nothing, would be for tests alone. The app's own way to make one asks for the airplane's pass.

### Can the two differ?

**In one way only: the view layout.** I read `pipelines()` in `vfs-model/src/pass.rs`. The color and depth formats, the sample count (one) and the shader's text are constants there. The material and draw layouts are made in one place and lent with the pipelines. So the view layout is checked: a kit asked to draw with another renderer's makes its own.

### When is the airplane's pass made again?

**Never, while the window is open.** By reading the code at `7a034c39`:

| What happens | What the app does |
| --- | --- |
| Another airplane model brought in from the developer overlay | The same pass takes the new model. The pipelines stay |
| The window resized, or another drawing scale | New targets. No pass is made again |
| The surface lost or out of date | Set up again on the same card. No pass is made again |
| The app suspended and resumed | `resumed` opens the window only if there's none, so nothing is made twice |
| The card itself lost | The app doesn't handle that today, with or without this |
| **A shader edited while the app runs** (a developer's switch) | Each pass makes its own pipelines anew at the next look. A kit loaded after that starts from the lent ones and catches up at that look, as a kit loaded today starts from the built-in text |

The lent pipelines are counted by the graphics library, so they live as long as the kit has them, whatever becomes of the airplane's pass.

### Gates

| | What must hold |
| --- | --- |
| **BP1** | **The same pictures, to the byte.** In the window's way (`WindowKit`, with the airplane's pass beside it): Jackson Hole's kit, whose terminal, hangar and tower have glass, and Amsterdam's fixtures, by day and at night with their lights. Each is drawn borrowed and with its own. In the capture's way: `--capture-airport` at both, by the program before and the one after. Each picture must differ from the same one without the kit, or it shows nothing. |
| **BP2** | **With nothing lent, the kit makes its own** and has all its models. With no exterior model the app's stand-in lends, and the kit makes none. |
| **BP3** | **A setup from another renderer isn't used.** The kit makes its own, loads whole and draws without an error. |
| **BP4** | The kit still draws, and draws the same, after the pass that lent is gone. |
| **BP5** | **The count.** With a setup lent, the kit makes no pipelines: not at Jackson Hole as the window opens, nor at a flight's start elsewhere, nor back again. Without one it makes one set each time. |
| **BP6** | **The time.** The first `place` at Amsterdam with real pavement, nine fresh processes borrowed and nine not, in turn, with nothing else running. **It passes if the middle one borrowed is at most 20 ms, and the slowest borrowed is under the quickest not borrowed.** |
| **BP7** | vfs-model's and vfs-app's tests and clippy pass, and no test there now is edited. |

**Planted bugs, and what should catch each:** the lent setup ignored (BP5); the view layout not checked (BP3); no kit without a setup (BP2); the airplane's pass given the kit's place in the order, so that glass is drawn the other way round (BP1, if anything does).

**Predictions:** all pass. BP6 is about 12 ms against 60. The last planted bug is the one that may slip through, since the order is set in the window's own code, which no test opens.

**Not measured:** a real graphics card.

### Part 3 as run, 27 December

**The first `place` at Amsterdam takes 8.5 ms, where it took 44.8, and every picture is the same to the byte.** The code is `10d5907f`, on `ac91f1e5`. All gates pass.

| | Result |
| --- | --- |
| **BP1** | **Passed.** 96 pictures in the window's way, seven structures at Jackson Hole and five at Amsterdam, from four sides, by day and at night, with the airplane in view. The glass alone covers 149,895 pixels by day and 84,751 at night. Borrowed, not borrowed and the program before are all the same. Eight of the night ones show no kit, so they count for nothing. In the capture's way, 12 of 12 are the same: Jackson Hole's three views and three of Amsterdam's windsocks. |
| **BP2** | **Passed,** the stand-in for a missing exterior model too. |
| **BP3** | **Passed,** for a second renderer on the same graphics instance and for one on its own. |
| **BP4** | **Passed.** The pass that lent is dropped before the kit loads, and the pictures are the same. |
| **BP5** | **Passed.** None made with a setup lent, at Jackson Hole and elsewhere, twice over. One set each time without. |
| **BP6** | **Passed.** See below. |
| **BP7** | **Passed.** vfs-model 47 passed and vfs-app 227, none failed. Clippy is clean on both. No test that was there is edited. |

**The time,** nine fresh processes of each in turn, on a quiet machine, drawn in software:

| | Least | Middle | Most |
| --- | --- | --- | --- |
| The first `place` at Amsterdam, not borrowed | 44.0 ms | 44.8 | 47.4 |
| **The same, borrowed** | **8.2 ms** | **8.5** | **8.8** |
| Jackson Hole's kit as the window opens, not borrowed | 75.3 ms | 76.3 | 100.9 |
| **The same, borrowed** | **39.1 ms** | **39.6** | **40.3** |

**One thing went another way than the plan.** Checking the view layout alone isn't enough. The graphics library numbers layouts within one graphics instance, so the first ones of two instances are equal. A setup from another instance would have passed for the kit's own. So a setup remembers the instance too, and the test has both cases.

**Planted bugs:**

| Bug | Caught by |
| --- | --- |
| The lent setup ignored | BP5, and BP4's count |
| No check at all; the layout alone; the instance alone | BP3, each of the three |
| No kit without a setup | BP2, and 11 older tests |
| A set made for each model | BP5 |
| The window lends nothing | It doesn't compile: `WindowKit::new` is there for tests alone |

**Not planted:** the airplane drawn ahead of the kit. As I said, no test opens the window, so nothing would catch it. By reading: the kit's place is still taken before the airplane's pass is added, as it was.

**My predictions:** all right but for the times, which were 12 against 60 and came out quicker both ways.

**Left out:** the cockpit still makes its own set as the window opens, some 40 ms here. It could borrow in the same way.

Data: `lend-frames.txt`, `lend-times.txt`, `lend-time.patch`, `lend-planted.py` and `.txt` in `m8-runs/start-frame/`. The pictures are drawn by `real_kits_look_the_same_with_the_airplanes_pipelines`, by hand with `VFS_ASSETS_OUT`. The two shared models were stand-ins, the light tower with the kit's real picture. Jackson Hole's are the real ones.

**Landed, 28 December:** all three parts, on the lane as `85f2409d`. Cross-check and full verify clean on `b6d72211`: 90 results, 1,729 passed, 0 failed, 289 ignored.
