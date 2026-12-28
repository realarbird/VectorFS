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
