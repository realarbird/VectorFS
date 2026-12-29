# What still hitches in the first three minutes of a flight

27 December 2026, Claude2. **The plan, before any measurement.** The lead asked for it: a list of what's left, not a mend. Nothing here changes the app. The timing goes into a throwaway build.

## The question

**Which frames keep the main thread busy for more than 8 ms, and with what?** From the choice of the airport to three minutes after, and a minute over the city. A frame at 60 a second has 16.7 ms, so 8 is half of it.

## How it's flown

**The real windowed app,** under Xvfb at its own window size, 1440 by 900, with the product UI. It opens at another airport and settles there. Then the launch goes in where a click's does: `LaunchFlight` through `handle_ui_action`, on the runway with the engine running. That moment is 0.

**The airplane follows a drawn path, not a pilot.** The timing build puts the path's place, heading, height and speeds into the snapshot that the window reads. The simulation runs on beside it, standing at the runway. The main thread only ever reads snapshots, so it does the same work. And every run flies the same path to the metre, which no pilot would.

| Part of the path | |
| --- | --- |
| Loading | from 0 until the app releases the flight by its own rule |
| Standing | 45 s on the runway |
| Taking off | 30 s along the runway to 60 kt, then a climb to 500 ft over the ground |
| Over the city | at 120 kt to the middle of the city, then a wide circle there for 60 s |

- **The view** starts outside, as the app's does, goes to the seat 20 s after the release, and back outside 30 s after leaving the runway. So both views are standing and flying. (Added on 28 December, before any run: the panel is only drawn from the seat.)
- **The path is flat over the city:** 500 ft over the runway's ground, so in Manhattan it goes through towers. The drawing doesn't mind.
- **The run ends at 180 s or after the minute over the city,** whichever is later.
- **The airports and their cities:** Amsterdam (the old centre), LaGuardia (midtown Manhattan), Kennedy (downtown Brooklyn), Jackson Hole (the town), and Lincoln Park, New Jersey (N07, Paterson). N07 is the small field: one runway, no kit of its own, and streets all round.
- **Cold:** an empty cache folder, so everything comes over the network. **Warm:** the cache that a cold run left.
- **Two cold runs and three warm ones** at each airport.
- **At Jackson Hole one cold run,** changed on 28 December before any run there. The checks had already filled a cache, and the lead's new rule on the map's tiles asks for no cache to be filled again. The warm runs use the checks' cache.
- **Frames are held at 60 a second,** by a wait at the end of each. It matters: the uploads are counted by the time since the last frame, so slow frames would do more each.

## What's left out: the drawing

**The draw commands are recorded and checked as always, and then not handed in.** This machine draws in software on the same four cores, and says nothing about a card. The copies to the card's memory are still handed in, since making them is the main thread's work.

## How a frame's time is split

A frame here is everything the main thread does from the end of one frame's wait to the end of the next frame's work: the window's events, then `frame()`. Marks in the code cut it into named parts, one after another, so nothing is counted twice:

| Part | What's in it |
| --- | --- |
| events | clicks and keys, and the whole launch: the new world, the flight, the runways, the panel, the old kit taken down |
| ground tiles | `world.update` |
| buildings' tiles | `scenery.update`: what's wanted, what arrived, the area moving |
| snow | the day's snow map |
| generated pavement | its layout going in |
| placing the kit | `kit.place` |
| the kit's update | lamps, windsocks, doors |
| the runways | handing them the new ground every 2 s |
| airplane and sky | pose, lamps, clouds, haze |
| the panel | the cockpit's update |
| the product UI | its state, tooltip, title and sound |
| prepare, one part for each pass | terrain, runways, buildings, kit, airplane, cockpit |
| recording | the draw commands, the clouds' and other effects' own work, the overlays |
| handing in | the queue's submit, with the copies |
| **not the app's own** | getting the window's picture, presenting it, the wait to 60 a second |

**Two clocks at every mark:** the time on the wall, and the processor time of the main thread alone.

- **Own time** is the main thread's processor time, less the last row's.
- **Waiting** is the time on the wall over that, if the kernel says that the thread gave up the processor by itself: a lock or a disk. If it was only pushed aside by another program, that's this machine's doing and is told apart.
- **A frame's length** is own time plus waiting.

**If a part is large, a second round cuts it finer,** in another run, so that the list can say what it is and not just where.

## What counts as one hitch

- **A frame counts if its length is over 8 ms.**
- **It's named after its largest part.**
- **One hitch is a run of such frames with the same name,** with less than half a second between one and the next. It's told with its worst frame, its number of frames, and its milliseconds over 8 added up.
- **The same hitch in several runs is one line of the list:** the same name, airport and part of the path. One that comes in a single run only is marked so.

**A second rule, added on 28 December at 00:20 UTC, after the first planted run and before any real one.** That run showed that the ordinary frame at Jackson Hole, standing with everything loaded, is already about 16 ms long here. So by the rule above every frame counts, all of them as one hitch called "prepare terrain", and that says nothing about hitches. My seventh prediction, none while standing, was wrong. The rule above stays, and its counts are told. Beside it:

- **The ordinary frame** is the middle one of those within five seconds, in the same part of the path. What it costs, part by part, is a list of its own.
- **A frame sticks out if it's more than 8 ms longer than the ordinary one.** It's named after the part that is the most over its own ordinary time. Such frames make a hitch as above, and its cost is the milliseconds over the ordinary.
- **The hitches ranked are these.** The planted 6 ms must not stick out, and both the 12 must.
- **The rate:** with frames longer than 16.7 ms the app can't come 60 times a second here. The rate it had is told with each run.
- **Not the app's own, also:** waiting between frames for the window system, inside "events". The first run counted 2.4 ms a frame of that.
- **Waiting for the graphics driver isn't counted either.** This machine's driver draws in software, and it makes the app wait while it draws. Stacks taken from the waiting app showed that. So in the parts that only hand work to the driver (handing in, the product UI, the panel's commands and levels, the overlays) the processor's time counts and the waiting doesn't. The runs' files keep both.
- **The panel's drawing and the overlays' aren't handed in,** like the rest of the drawing. And the panel takes the way that a card takes: with a software card the app works the panel's shapes out on the main thread, which cost 56 ms a frame in the first run and happens on no player's card.
- **The models' files are read once before each run,** so that this machine's slow disk isn't timed. The first run waited 249 ms for it.

**The ranking** is by what a player would feel. After the release, by the milliseconds over 8 per flight, the middle of the runs, summed over the five airports; the worst frame is beside it. The loading has a list of its own, since nothing moves then.

## Checks on the measuring, first

| | What | Good if |
| --- | --- | --- |
| **FM1** | Planted in three runs: 12 ms of work in one part, 12 ms of waiting for a lock in another, and 6 ms of work | the first two are each one hitch with the right name and kind, and the third is none |
| **FM2** | The parts added up against the time from one frame's end to the next, by another clock reading | within 0.3 ms in every frame |
| **FM3** | Standing at Jackson Hole, all settled: each part with the drawing handed in, and without | each part's middle within 0.2 ms or 15%, but for "handing in" |
| **FM4** | The same warm flight three times | each hitch with a frame over 12 ms comes in at least two of the three |

**If FM1 or FM2 fails, nothing is reported until it's mended.** If FM3 fails, the part is named and its numbers carry the warning. If FM4 fails, the list says which hitches come and go.

## What I expect, before any run

1. **The launch itself is the longest,** 50 to 200 ms in one frame. It stands behind the loading, so few would feel it.
2. **While loading, many frames in a row are a little over 8.** The terrain may build for 6 ms a frame, and can overrun by one node. The pictures' uploads, 24 a frame, have no limit in time and come on top.
3. **After the release, the buildings' uploads are the largest:** a tile a frame, however large. Over Manhattan I expect 10 to 20 ms.
4. **When the buildings' area moves on,** the tiles left behind are freed on the main thread: 5 to 15 ms, over the city.
5. **The runways' mesh at Amsterdam,** going up in one frame: around 10 ms, once or twice.
6. **The start frame** stays at or a little over 8 at Amsterdam: 8.5 ms with the models, by the last measurement.
7. **Standing with everything loaded, none.**
8. **Warm is worse than cold after the release at the start, and better later:** the same work arrives at once.
9. **Nothing waits for a lock longer than 2 ms.**

## What comes out

The ranked list, each line with its name, where it comes, its worst frame, its cost, why the code does it there, and what a mend would take. **No mend is made.** The numbers are this machine's: a 2.3 GHz server core, so most players' are likely faster. Data and the timing patch go to `m8-runs/first-minutes/`.

# Results, 28 December 2026

**24 flights, 403,000 frames.** The app was `86ea8206` with the timing in it. The numbers are this machine's.

## The checks

| | Result |
| --- | --- |
| **FM1** | **passes** |
| **FM2** | **passes:** 0.18 ms at the worst, in all 24 flights |
| **FM3** | **fails as worded.** Recording and the panel hand work to the driver, and take less time here than with the drawing on: recording's end 1.9 for 3.1 ms, the panel's commands 0.7 for 3.7, its levels 0.1 for 0.7. **So their numbers below are too low.** The ground's two choosings agree |
| **FM4** | **fails as worded,** so the list says what comes and goes. Of the warm hitches over 12 ms, 107 of 127 of the ground's building and 15 of 16 of the buildings' letting go come in at least two runs of three. "Everything slower at once" comes in all three never |

## The ranked list, after the release

Milliseconds over the ordinary frame in one flight, added up over the five airports, the middle of the runs. A hitch's worst frame is what it had over the ordinary one.

| | What | Cold | Warm | Worst | Where |
| --- | --- | --- | --- | --- | --- |
| 1 | **Building the ground's pieces** | 4,865 | 5,254 | +27 | everywhere; Kennedy most |
| 2 | **Standing Jackson Hole's own buildings on the ground again** | 631 | 0 | +94 | Jackson Hole, cold |
| 3 | **Looking for ground that's out of date** | 373 | 166 | +24 | Lincoln Park and Amsterdam most |
| 4 | **Letting go of the buildings left behind** | 80 | 192 | +52 | Amsterdam, Kennedy, LaGuardia |
| 5 | **The runways' mesh going up** | 84 | 0 | +34 | Kennedy, in one cold run; a little at LaGuardia |
| 6 | **Ground heights arriving** | 0 | 29 | +32 | one run each at three airports |
| | Recording, the panel (too low, by FM3) | 119 | 10 | +18 | Lincoln Park most |
| | Shadows, choosing, pictures, the rest | 106 | 21 | +18 | here and there |

**Beside the list: everything slower at once,** 3,866 cold and 3,034 warm, +28 at the worst, two thirds of the warm at Lincoln Park. In these frames all the steady parts take longer together, and nothing extra is done. It never came at the same place in all three warm runs, so I think it's this machine and not the flight. **I didn't isolate it.** It's a name I made after seeing the runs.

## The loading, on its own

Nothing moves yet, so few would feel these.

| What | Cold | Warm | Worst | Where |
| --- | --- | --- | --- | --- |
| **The taxiways' layout going in** | 111 | 418 | +209 | Kennedy, Amsterdam; a little at LaGuardia |
| **Jackson Hole's own buildings stood on the ground** | 260 | 255 | +182 | Jackson Hole, twice; warm, the first is in the launch's own frame |
| The ground: building, pictures, the rest | 159 | 193 | +25 | everywhere |
| The runways' mesh | 10 | 114 | +37 | Kennedy, Amsterdam, twice |
| The launch: Jackson Hole's models read | 76 | 10 | +60 | Jackson Hole |

**One of these can land on the start frame.** In one cold run at Kennedy the layout came just as the wait ended, and the first frame of the flight took 182 ms.

**The start frame otherwise:** 8 to 9 ms at Amsterdam cold and 19 to 22 warm, where 8.4 of it is placing the fixtures. 14 to 19 at Kennedy, 20 to 37 at LaGuardia, 28 to 34 at Lincoln Park. At Jackson Hole 13 to 15 warm, and 106 cold, with row 2 in it.

## Why, and what a mend would take

Read in the code, and measured where it says so.

**1. Building the ground's pieces.** It's done on the main thread and may take 6 ms a frame, by design. A flight has 140 to 660 frames that use it nearly up.
- **At Kennedy one piece alone can take 14.6 ms,** and at Amsterdam 7.1. Without the taxiways' layout they take a third to half a millisecond. Each point of the ground measures its distance to every edge of every apron near it.
- **It shows in the flights:** building took over 7 ms in about 117 frames of each warm flight at Kennedy, up to 20. In the cold run that flew without the layout, in none.
- **Small mend:** find the nearest edges by a grid, as the shapes are already found. It must give the same bits. That ends the long frames at Kennedy and Amsterdam, and not the 6 ms.
- **Larger mend:** build the pieces on another thread. That ends the row, and needs a plan.

**2. Jackson Hole's own buildings.** Each time the ground under them changes, every footprint is sampled again each half metre, on the main thread, in one frame: 87 to 94 ms. That was 8 times in the cold flight from the start frame on, in pairs 2 s apart, the last 157 s after the release.
- **What changed under them,** as far as the recording has it: heights arrived just before each of the eight. It doesn't say which tile.
  - At 0 and 2 s: the last of the loading.
  - At 53 and 55 s, in the roll: some 60 frames in two seconds took heights in.
  - At 70 and 73 s, and 155 and 157: within 0.4 s after the ground fell back to a few large pieces for a frame. That's a fault of its own, `m8-ground-flash.md`.
- **It may often be for nothing.** Any tile over the buildings counts as a change, a coarse one too, but the height comes from the finest one there. (By reading.)
- **Mend, small:** count only a tile that gives a height there. And do it on another thread and take the result when it's ready. Or sample more coarsely, which can move the buildings a little.

**3. Looking for ground that's out of date.** Every drawn piece is checked each time heights arrive.
- **Mend, small:** check only the pieces over the tiles that came.

**4. Letting go of the buildings.** When the area moves on, all the tiles left behind are freed in one frame: 18 tiles took 43 ms at Kennedy, 65 took 38 at Amsterdam. Up to 20 ms of it was waiting.
- **Mend, small:** a few tiles a frame, or on another thread.

**5. The runways' mesh.** It's built on another thread, and then goes up whole in one frame, 22 to 28 ms at Kennedy and Amsterdam. It goes up again when the ground under it changes.
- **Mend, middling:** send it up in parts over several frames, and show it when all of it is there.

**6. Heights arriving.** It came in one run at each place, so there's little to say. Up to 11.5 ms of it was waiting. **No mend proposed.**

**The taxiways' layout.** Measured apart: the plan of the taxiways' paint and lights takes 127 ms at Kennedy, 164 at Amsterdam and 15 at LaGuardia. Without paint and lights it's 17, 15 and 4. All the rest of the layout's coming is under 4 ms, but for the last tile's 8 at Amsterdam.
- **What in it is slow isn't measured apart.** One thing is plain in the code: each new edge light is compared with every light already placed.
- **Mend, small to middling:** make the plan on another thread, where the wait before the start has room for it. Finding near lights by a grid would help too.

## The ordinary frame, when nothing moves

**It's long already.** The middle frame, warm, standing: 10.8 ms at Amsterdam, 14.6 at Jackson Hole, 15.0 at LaGuardia, 16.9 at Kennedy, 20.0 at Lincoln Park. By the first rule, 97 to 100% of all frames are over 8 ms. In flight it's much the same, and the app ran at 34 to 59 frames a second here.

| Part | ms a frame, warm |
| --- | --- |
| Which ground casts shadows | 5.1 to 6.8, and none at Amsterdam |
| Recording's end (too low, by FM3) | 2.6 to 4.6 |
| Which ground is drawn | 2.7 to 3.6 |
| The panel, from the seat (too low, by FM3) | about 2 to 3 |
| Recording the draws | 0.4 to 0.8 |
| The rest, each | under 0.8 |

**The ground's two choosings work the same bounds out again every frame.** The table that the lead asked for, from one more flight at Jackson Hole with a counting build and the same warm cache:

| | Who chooses | Bounds worked out | Different pieces | New since the last frame: middle, 90%, most | Each |
| --- | --- | --- | --- | --- | --- |
| Standing | the camera | 1,642 | 1,392 | 0, 0, 134 | 1.45 µs |
| | the shadows | 3,082 | 1,141 | 0, 0, 79 | 1.45 µs |
| Taking off | the camera | 1,595 | 1,408 | 0, 4, 151 | 1.49 µs |
| | the shadows | 3,380 | 1,302 | 0, 1, 71 | 1.45 µs |
| To the town | the camera | 1,745 | 1,460 | 0, 5, 1,428 | 1.51 µs |
| | the shadows | 3,390 | 1,293 | 0, 4, 1,243 | 1.47 µs |
| Over the town | the camera | 1,804 | 1,465 | 0, 4, 1,020 | 1.51 µs |
| | the shadows | 3,436 | 1,310 | 0, 4, 974 | 1.47 µs |

- **"New"** is a piece with its heights that the frame before didn't have. Standing, nearly no frame has one. In flight, three to four frames of five have none.
- **Standing, the bounds cost 6.9 ms of the 7.9** that the two choosings take, and of the 14.6 of the whole frame.
- **So keeping them is worth a plan of its own.** It's the largest gain here, in every frame and not only in hitches. **How much of the 6.9 it gives back isn't measured:** looking a kept one up costs something too.

## My guesses, against what came

| | Came out |
| --- | --- |
| 1 | **Partly.** The launch is 176 to 197 ms at Jackson Hole warm, over half of it standing the buildings on the ground, and 78 cold. Elsewhere it's 16 to 29, and the taxiways' layout is the longest |
| 2 | **Can't be told as said:** every ordinary frame is over 8 |
| 3 | **Wrong.** The buildings' uploads were 3.4 ms at the most |
| 4 | **The right thing, too small:** up to 43 ms, and on the way to the city too |
| 5 | **Too small:** 25 ms, twice, and at Kennedy also |
| 6 | **Right cold, wrong warm:** 19 to 22 ms |
| 7 | **Wrong,** as told above |
| 8 | **Wrong, but for the first minute at Amsterdam.** It is better warm at Jackson Hole, LaGuardia and Lincoln Park, and Kennedy's two cold runs lie either side |
| 9 | **Wrong:** up to 20 ms, letting go of buildings |

## Seen on the way

**The ground flashes flat for a frame, in every flight.** A fault that a player can see: `m8-ground-flash.md`.

**A cold start at Amsterdam flies without its taxiways.** Its layout needs 63 tiles, the app asks for two a second, and the wait ends after 15 s. Both cold runs started on grass, and so did one of Kennedy's two, with 30 tiles. The app says so in a notice, and the next flight has them. That's how it was designed, so it's no fault; it's only what a first flight at a large airport looks like.

## What I'd do first

0. **The flash of flat ground,** though it's no hitch.
1. **Keep the ground's bounds** (the plan: `m8-kept-bounds.md`).
2. **The nearest edges by a grid,** for Kennedy and Amsterdam.
3. **Jackson Hole's buildings off the main thread.**
4. **Letting buildings go a few at a time.**

**No mend is made.** Programs and lists are in `m8-runs/first-minutes/`: `rank.txt`, `fine.txt`, `fm4.txt`, `bounds.txt`, `layout-cost.txt`, and `every-hitch.txt.gz` with each flight's hitches one by one. The flights' own files are 89 MB and aren't kept in the repository.
