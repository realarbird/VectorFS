# M8: the autopilot follows a course and flies an approach

Status: built, 25 to 27 December 2026. Claude2 has read the window's part and said yes. The simulation's part waits for Antigravity. On Systems only: it's off on M7GroundWind and the strips. The plan was part B item 5 of the lead's brief of 24 December, approved by the lead
the same day with three additions (marked). The gates below were frozen before any code. "As run" has what they gave.

## The problem

- The needles now read real stations (`m8-radio-navigation.md`), and the autopilot can't follow
  them. It holds a heading, an altitude or a vertical speed, and an airspeed.
- The panel has buttons for AP, HDG, ALT, VS and SPD, and for up and down. **It has none for NAV or
  APR,** and none of the buttons works from the cockpit yet. Only the developer overlay sets them.

## Where it goes: the simulation is given a line to fly

| Way | For | Against |
| --- | --- | --- |
| **The app steers,** sending headings and vertical speeds through today's modes | No change to the simulation or to recordings' form | Every change of the command writes the whole input again (controls, weather and command), several times a second. The path depends on the frame rate. Each step of the heading kicks the ailerons for one tick, through the roll hold's rate term |
| **The simulation is given the line** and steers by its own sensors, each tick | One recorded input when it's engaged. The same path at any frame rate, live, replayed or headless | A new optional field in `AutopilotCommand`, so in recordings |

**I take the second.** A localizer's course, a VOR's radial and the way direct to a place are each a
line over the ground, some with a slope. So the simulation learns nothing of stations or receivers:

```rust
/// On AutopilotCommand, left out of the encoding when it's None.
pub guide: Option<Guide>,

pub struct Guide {
    /// A point on the line, radians, and the true course along it there, degrees.
    pub latitude: f64, pub longitude: f64, pub course: f64,
    pub slope: Option<Slope>,
}
pub struct Slope {
    /// Where it meets the ground, metres along the line from that point; its height over the sea, metres;
    /// and its angle, degrees.
    pub along: f64, pub elevation: f64, pub angle: f64,
}
```

- **Old recordings keep their bytes,** as `systemsFaults` did when it was added the same way. An older build
  refuses a recording that has a guide (how: "As built"), and no version changes.
- The line is the great circle through the point. The app takes it from the course the receiver
  already holds, on the runway as the app draws it.

## The rules

1. **Pressing NAV or APR arms it.** The aircraft goes on as it was, on the heading bug or wings level, until
   the needle comes inside 2 dots. Then the line is sent. Pressed with the needle inside already, at once.
2. **Following:** it closes at `atan(distance off / (20 s × ground speed))`, at most 45°, and banks
   1.4° for each degree the ground track is off that, at most 25°. The ground track is a sensor already,
   so a crosswind needs no term of its own.
3. **APR** takes only a localizer with its front course. It holds the altitude, or the vertical speed it had,
   until the aircraft reaches the slope from below, then flies the slope: ground speed ×
   tan(angle) down, and an eighth of the height it's off each second. From above it stays armed and
   doesn't dive for it.
4. **It lets go at 200 ft above the runway,** and the disconnect shows. It doesn't land or flare.
5. **When the receiver's flag comes up** the line is taken away within half a second: wings level,
   vertical speed held, the mode flashing. One exception: over a VOR, in its cone, the line stands for up to
   two minutes, as the pilot would hold the heading there. *(Lead)* It ends sooner if the needle comes back
   outside 2 dots, or NAV 1 is tuned to something else.
6. **Tuning, the OBS or a new direct-to** while following sends the new line, or arms again if its
   needle is outside 2 dots.
7. Everything that disconnects it today still does. Losing the radio alone doesn't.
8. **The back course isn't offered.** The FAA lists 219 of its 1,551 localizers as usable from behind. The
   needle leads the wrong way there, so a real autopilot has another button for it (BC).

## With the altitude hold's new law

*(25 December, from the lead's answers, before the new law's code was reviewed. It has been since: `m7-altitude-hold.md`.)*
- **What was wrong for an approach:** the pitch law of today aims at the angle of attack it had when it came on, so at any other airspeed the
  climb it holds is off by a constant. On a slope that would be a constant height off, since rule 3 only asks for a climb.
- **The new law** follows the climb's error with a time constant of 5 s, in the vertical speed mode too, so the error should go to nothing. **Measured,
  says the lead, on code not yet reviewed:** within 14 ft/min of the 500 ft/min asked for, up or down, with the airspeed held; and with the throttle left
  alone, within 5 ft/min in descents. An approach is a descent, so that's what it needs.
- **With SPD off it keeps to 10° angle of attack,** about 62 kt at full weight with the flaps up, and asks for less of a climb from 7° on. Descents
  aren't cut. In 16 climbs that the power couldn't give, no flight let go and none flew slower than 62.0 kt. Without that limit the law raised the
  nose until the autopilot let go near 54 kt. This plan leans on no such climb: NAV holds what's held already, and APR waits for the slope from below.
- **So an approach with SPD off and too little power sinks below the slope,** at about 62 kt with the autopilot still on, where today's law slows
  until it lets go. **What the player sees:** the airspeed settles near 62 kt, the glideslope's needle climbs away from the middle, and AP and
  APR stay lit, since the radio is good and nothing has disconnected. Nothing else warns of it, and rule 4's 200 ft
  then comes short of the runway. More power brings it back. That flight is flown and **reported only, with no gate:** from the slope at 90 kt, SPD off, the throttle pulled to idle at 1,000 ft, on both flight
  models: how far under the slope it is at 200 ft, its speed, and what's lit.
- **It keeps one angle,** in `Autopilot`, which checkpoints clone already. Changing between the vertical modes leaves it alone, so taking the slope
  doesn't kick.
- **A guide comes only with the new law.** A recording's header names its law (`autopilotLaw`). One that has a guide and law 1 is refused.
  That's one more case for gate 3. A flight taken over from an old recording stays on law 1, so there NAV and APR don't arm, and the panel
  says why.
- **No code** until that law is on the lane and the lead says so. *It was at `5aefc989`, and they did.*

**The 20 seconds** come from a point aircraft: five cases at 70 to 120 kt, joining at 30° and 45° from 1 to
2 NM off, in winds to 20 kt. It never went past the course, and settled within 0.25 dots in 86 to 192 s. 15
and 30 seconds did as well. At 40 the 120 kt case was still 0.18 dots off in its last minute. That model has
no aircraft in it but a bank with a lag, so it says nothing about the wings. The gates below decide.

## Where the code goes

| File | What |
| --- | --- |
| `vfs-core/src/types.rs` | `Guide`, `Slope`, the optional field |
| `vfs-sim/src/guide.rs`, new | The line's geometry and the two laws, giving a bank and a vertical speed |
| `vfs-sim/src/autopilot.rs` | A branch each, only with a guide. Without one, today's code untouched |
| `vfs-sim/src/validation.rs` | What a guide may hold |
| `vfs-app/src/panel.rs` | Arming, capture, flags, taking the line from the receiver |
| `vfs-avionics/src/radio_stack.rs` | NAV, APR and GS on the display, armed and following |

## Choices for the user, with the default taken

1. **The buttons.** The cockpit has no NAV or APR. Default: two more in the row, in the same style, which is
   a change to the cockpit model and Antigravity's to draw. Until then, only the overlay has them.
2. **Whether it may fly to the ground.** Default: no, it lets go at 200 ft.

## Gates (frozen before code)

1. **Nothing changes without a guide.** Every frozen trace, the replay corpus and the bytes of every existing
   recording are the same. *(Lead)* An old recording with an autopilot command in it decodes and encodes again to
   the same bytes.
2. **Recordings.** A flight with NAV, APR, a retune and a flag in it encodes and decodes to the same bytes,
   replays bit for bit twice, and resumes from a checkpoint in the middle of the slope to the same end.
   No more than 20 inputs are recorded for it.
3. **Refused, with no tick taken:** a number that isn't finite, a latitude or longitude out of range, a
   course outside 0 to 360, a slope outside 1° to 10°, an elevation outside −1,000 to 20,000 m.
4. **Joining a localizer:** 20 of the FAA's, at 90 and 120 kt, from both sides, at 30° and 45°, 12 NM out,
   in still air and in 20 kt across. Past the course by no more than 0.5 dots, and inside 0.25 dots from 5 NM
   in to 1 NM, the bank changing sign no more than four times in the last three minutes.
5. **The approach:** the same 20, coupled to 200 ft. Within 0.5 dots of both needles from 1,000 ft in still
   air, 1 dot in 20 kt across with the live wind's gusts, and the airspeed hold within 5 kt.
6. **From above the slope** it never exceeds 1,500 ft a minute down and stays armed.
7. **A VOR** followed in, over it and out 20 NM: inside 0.5 dots outside the cone, bank under 10° in it.
8. **Direct to a place 60 NM off** in 20 kt across: within 0.1 NM of the great circle after the first 5 NM.
9. **Flags:** the breaker pulled, the station out of range and the master off, each at the worst moment of a
   turn: the line gone within half a second, the bank under 30° after, the mode flashing.
10. **Any frame rate:** the same flight with the app at 20, 60 and 144 frames a second takes the same path,
    if its inputs fall on the same ticks.
11. **Both flight models:** gates 4 to 9 on the legacy trainer and on the M7 one that's released by then, its
    strips included. *(Lead)* If the strips fail one that the legacy trainer passes, NAV and APR stay off for the
    strips and it's reported. No gain is tuned to pass.
12. **Cost:** a tick with a guide at most 2 µs more, release build, this container.
13. **The full verify and the cross-check.**

**Planted bugs, each caught by the gate named:** the course's sign reversed (4); heading used for ground track
(4, in wind); the slope's height from the threshold, not from where it meets the ground (5); the slope taken from
above (6); the line kept after its flag (9); the line dropped in the cone (7); a rhumb line for a great
circle (8); the guide left out of the checkpoint (2); the field written when it's empty (1).

## As built

*(25 December. Where the rules above are silent, this is what I took. The gates' text isn't changed.)*

**The simulation**
- "Wings level" is the heading hold on the heading of that moment. With both holds off, the autopilot today leaves the ailerons alone, so the wings
  wouldn't come level.
- When the line goes, the vertical speed is held only if a slope was being flown. Otherwise ALT or VS stays as it is.
- An older build refuses a recording that has a guide, but not as the plan says. It ignores the unknown field, and the body's digest then doesn't
  match.
- A guide is dropped whenever the autopilot is off, so switching it on again doesn't go back to an old line.
- The slope's height allows for the Earth's curve, as the needle does: 22 m at 9 NM.

**NAV and APR**
- Pressed with AP off, they arm and wait for it.
- Pressed again, they're off.
- While following, HDG ends NAV or APR. On the slope, ALT or VS turns APR into NAV.
- The slope is taken only once the needle has shown it above since APR was pressed, or since the line changed.
- Either needle's flag on the slope takes the whole line away.
- From behind, a localizer gives no line to NAV either.
- A lost mode flashes for five seconds, and then it's off. It doesn't arm again by itself.
- Over a VOR, in the cone, turning the OBS sends the new line at once, since there's no needle to wait for. The two minutes are counted in the
  simulation's ticks.
- A line left over at a replay's end is taken away, since no receiver stands behind it.
- On a flight with the older altitude hold, or during a replay, a press is refused and the overlay says why.
- The GPS's way is drawn through both ends on the Earth's own shape. The needle's is on a sphere, and at 60 NM the two agree to 0.000 NM, at 600 NM to
  0.044 and at 1,500 to 0.279.

**On the display:** NAV or APR in HDG's place and GS in ALT's, green while flown. A small amber NAV ARM, APR ARM or GS ARM stands under what
flies until then. A lost mode flashes amber.

**What the tests chose:**
- The 20 localizers: of the FAA's 1,368 that have a glideslope and lead straight to a runway, by airport and runway, the first and every 68th or 69th after it.
- "The live wind's gusts": the METAR rule's turbulence for 20 kt gusting 28.
- Joining is flown 1,000 ft over the runway in the app's tests. At 2,000 ft the aircraft would be more than 7° up from the antenna by 1 NM, where no localizer
  is heard. The simulation's own tests have no receiver, and fly it at 2,000 ft.

## Added on 26 December: the let-go outlives the slope

*(Written before its code. The approach with too little power showed the gap, and the lead ruled on it.)*

**The rule, the lead's:** once APR has captured the slope, the autopilot lets go at 200 ft over the runway whether or not the line is still there, until the pilot presses a mode, takes over, or has climbed back over 1,000 ft above the runway. VS by itself
stays as it is.

**Where:** in the window, which is what takes the line away. It asks for the autopilot off, as the yoke's button does. With the line there, the simulation lets go by itself as before. So the simulation, its recordings and its old replays don't change.

**What I took where the rule is silent:**
- "A mode" is HDG, ALT, VS, NAV or APR. SPD and the buttons that move the climb or the knobs aren't, so after those it still lets go.
- "Climbed back" is from under 1,000 ft to over it. A slope lost higher up keeps its let-go until then.
- The autopilot switched off, by whatever cause, ends it. Switched on again, it isn't on an approach.

**Gates, before the code. On Systems and M7GroundWind:**
1. The approach with the throttle closed at 1,000 ft: the autopilot is off within 1 ft of 200 ft over the runway, and not before. AP OFF flashes.
2. NAV 1 tuned away at 600 ft on the slope: the same.
3. After such a loss each of HDG, ALT, VS, NAV and APR ends it: descending by VS, the autopilot is still on at 150 ft. SPD or a click of the climb doesn't: it's off at 200 ft.
4. Climbed back over 1,000 ft and down again: still on at 150 ft. Climbed to 900 ft and down again: off at 200 ft.
5. The autopilot off and on again after the loss: still on at 150 ft.
6. VS by itself, and NAV on the localizer: still on at 150 ft, as today.
7. **Recordings** *(the lead's)*: an old one replays to the same bits, and so does a new one with a let-go in it.
8. An approach with its line still there is as before: the window sends nothing at 200 ft.

**Planted bug, the lead's:** the let-go lost with the line (1, 2). **Mine:** a mode's press not noticed (3); the climb back not noticed (4); SPD taken for a mode (3).

**Prediction:** gate 1 lets go at 200 ft about 3 s after the line is lost at 246 ft, near 65 kt and 1.65 NM short.

## Added on 26 December: gate 5's gusts, with a seed for each flight

*(Written before the run. The lead asked for it, for whoever reviews this. It's reported and doesn't change gate 5's result.)*

**Why:** all of gate 5's flights have the same seed, 172, so each meets the same gust at the same second. A pass then rests on one stretch of gusts.

**What's flown:** the 40 gusty flights on the trainer again, everything the same but the seed. Each has its own, a 32-bit FNV-1a hash of its runway and speed ("KROW 21 at 90 kt").
A small seed wouldn't do: the trainer's air only takes its phase from it, at 0.0000137 radians for each unit, so seeds of 1 to 40 would all be the same air.

**Prediction:** none of the 40 is over 5 kt. The trainer's gusts are sines, the main one 14.6 s long, and a flight is judged for a minute or more. So each already meets the gust at every phase, whatever its seed. I expect the worst between 3.8 and 4.5 kt (4.03 with the one seed),
the middle flight within 0.2 kt of today's 3.64 at 90 kt and 3.39 at 120, and none more than 0.6 kt from itself with seed 172. The needles stay as they were, within 0.05 dots.

## Added on 27 December: what's sent is judged once it shows

**The fault,** found by the lead reading the code. The window takes its snapshot of the flight, sends the presses it already had, and only then looks at NAV and APR. So a line asked for in one frame is sent in the next, after that
frame's snapshot. `SETTLE_TICKS`, two ticks, took it as there by then. Under 60 frames a second, or in one uneven frame, the look finds no line, takes that for the pilot's choice, and drops the mode:
- **NAV** joins and lets go again.
- **APR** is worse. As it takes the slope it turns into NAV with the slope flown: a flag on the glideslope is no longer noticed, and the let-go that outlives the slope is gone.

The tests didn't see it, since their frame sent a press straight after its look.

**The cure:**
- **What was last sent is remembered.** Until the simulation shows it (the same line, or none after a line is taken away), its command isn't judged and nothing new is asked. The let-go at 200 ft doesn't wait for that.
- **One that never shows** was refused, or the pilot has chosen something else in the meantime. After a second the command is judged as it stands. The second is counted by the simulation's time or the window's, whichever is shorter, so neither a flight held
  still nor one long frame uses it up.
- **A slope is only taken on the line the simulation is on.** Otherwise HDG, pressed in the frame that catches the slope, would be undone by the slope sent a frame later.

**While the window isn't drawn,** minimized for instance, nobody looks. The simulation flies on by the line it has, and on a slope still lets go at 200 ft. But no flag is noticed, no line or slope is taken, and the let-go after a lost slope doesn't come.
At the first frame drawn again it looks as ever, and does what's due then. One thing has to be put right for that: "reaches the slope from below" was remembered from however long ago, so after a gap the slope was taken from far above. Now it's only taken
within half a dot over it, which is some seconds' flight. Higher than that, it has to come from below again, as rule 3 says. A window that's only covered may not be drawn either, which is up to the system.

**Gate 14, frozen before the code.** The tests' own frame now goes in the window's order: snapshot, the last frame's presses, the look. It's flown at 1, 2, 3, 4, 6 and 12 ticks a frame, and at one tick every other frame, each with what's sent taking effect at once and one tick late. On Systems:

| | Passes if |
| --- | --- |
| NAV joins | One line is sent, and it's still on it 20 s later, with never a flash |
| APR takes the slope, at this pace throughout and only from the frame that catches it | Two lines are sent, and 20 s later it's still on the slope as APR |
| A flag on the slope, 0 to 3 frames after it's caught and at 600 ft | The line is gone within half a second or two frames, whichever is longer |
| The let-go after that loss | Off within two frames and two ticks of going through 200 ft |
| HDG on the line, in each of the 3 frames after NAV's line is asked for, and in each from 3 before to 3 after the slope is caught | The line is gone for good, with the autopilot on: none 2 s later, nor in the 10 s after |
| With APR on just under the slope, nobody looks for 20 s | It's armed and off the slope for the next 10 s. *(This said 60 s until it was first flown: by then the glideslope isn't heard any more, so there was nothing to take.)* |
| The same for 2 s | It takes the slope |
| A flight held still for 10 s of frames after NAV's line is sent | It joins once the flight goes on |

**Planted bugs:** today's two ticks, the slope taken on any line, and the slope taken from any height over it. Every other gate is flown in the window's order too. 5, 7 and 8 on Systems and gate 4's 320 flights are flown again. The trainer's and the strips' stand, since they don't pass through the window.

## Added on 27 December, after two readings of that fix

*(The lead and Claude2 read it at `de29e94e`. Claude2 tried six faults there. Everything here was written before its code.)*

| | What happens at `de29e94e` | The mend |
| --- | --- | --- |
| 1 | The overlay sends its whole copy of the command, and holds that still while it's edited. Drag the airspeed as a line is caught, and the copy's "heading hold on" is taken for HDG just pressed. NAV loses its line, and APR turns into NAV with ALT held, with no flash | An edit is sent as the copy before it and after it, and only what differs is taken |
| 2 | After a replay that ends on the slope, the line is taken away and nothing lets go at 200 ft | The line the replay left gives the let-go its slope |
| 3 | If drawing stops just after the frame that asks for the slope, the request waits in the panel. 20 s later it takes the slope from 1.57 dots over it | What a look asks for is sent in the same frame, right after it |
| 4 | HDG or VS chosen just before the look that finds the flag, or a frame after, doesn't end the let-go: the autopilot still switches off at 200 ft | NAV and APR are told of the pilot's choice as it's made, by button or in the overlay. They no longer read it off the simulation's command, frames later |
| 5 | After HDG, chosen just after a line or a slope is asked for, the display says NAV or APR for up to a second more, and for as long as the flight is held. NAV pressed then switches it off where it should arm it | The same |
| 6 | The second that an unanswered request is given is 2 s at 240 frames a second and 8 s at 960, since each frame adds the shorter of its own two clocks | The shorter of the two sums |

**So the let-go's own rule gets simpler.** It ends when the pilot chooses a mode, by being told so. It compared the command's modes with the ones it had left before.

**The window's frame is now:** the snapshot, the look, then everything asked for is sent. The look gives what's to be sent, and the tests' frame goes by the same code, so neither can have another order.

**Gate 14, its new rows, frozen before the code.** The first rows stay as they are, in the new order. All of them are flown with what's sent taking effect at once, a tick late, and now also a frame and a tick late, since the flight's thread can fall behind.

| | Passes if |
| --- | --- |
| **1.** The airspeed dragged in the overlay from half a second before NAV's line or the slope is asked for to half a second after, and one edit 0, 1 and 2 frames after that frame | As "NAV joins" and "APR takes the slope", with the airspeed the overlay shows |
| **2.** A replay ends on the slope at 600 ft | APR shows, the line is gone within half a second or two frames, and the autopilot is off within two frames and two ticks of going through 200 ft |
| **3.** Nobody looks for 20 s from just before the frame that catches the slope, or from 1 or 2 frames earlier | Armed, and off the slope for the next 10 s |
| The same from 1, 2 and 3 frames later | On the slope as APR for the next 20 s, taken no more than half a dot over it |
| **4.** The needles flagged at 600 ft. HDG pressed in the frames from 1 before to 2 after the look that finds that, VS in the frame before and in that one, or HDG chosen in the overlay in either | No line a second later, and the autopilot is still on at 150 ft |
| **5.** HDG in all the rows above that have it | Also: from the next look on, a mode is on the display only while the simulation has a line |
| HDG as NAV's line is asked for, with the flight held still for 5 s | The same |
| HDG a frame after NAV's line is asked for, and NAV again 1, 2 and 3 frames later | NAV shows from the next look on, and is on its line within a second, two frames, two ticks and the lateness, and stays there |
| **6.** NAV pressed on, off and on again, at 480 and 960 frames a second too | As the last row |
| *Guards, which pass before and after:* HDG chosen in the overlay on the line, and VS on the slope | HDG as by its button. VS: off the slope, still on NAV's line |

**On `de29e94e` every row but the guards and "armed" fails,** at one or more of the paces. "Armed" passes there, since only the frame that asks is at fault.

**Planted bugs, one for each mend:** the whole copy taken (1); no slope from the replay's line (2); sent before the look (3); not told unless there's a line (4); told only once the last request has shown (5); each frame's shorter clock (6). The three from before are flown again.

**Known, and left:** HDG pressed in the very frame that NAV's first line is asked for loses to the line. HDG or VS
pressed in the one frame between a replay's end and the first look after it doesn't end the let-go that the replay's slope gives. A recording that ends during a let-go, after the flag and before 200 ft, has no line left to take a slope from, so nothing lets go;
it was so before. *(HDG pressed soon after a flag was on this list too. Claude2 showed that it's ordinary use, and row 7 below mends it.)*

**What no quick test guards,** from Claude2's planted bugs. By its reading none of these reaches a player as a fault:
- The vertical mode set to off in the overlay on the slope counts as leaving the slope.
- Heading hold unticked in the overlay counts as HDG.
- APR pressed again remembers having been under the slope.
- The let-go waits until the last request has shown, at most a second late.

**Only the slow gate 14 catches** a request made before the last one showed being taken as shown by an older command: HDG, then NAV 1 to 3 frames later. So it's flown at every rate again whenever `course.rs` changes.

**Then,** on the final commit: gate 14 at every rate, gates 5, 7 and 8 on Systems, gate 4's 320 flights, the full verify and the cross-checks.

### As run on `1e591f27`, 27 December

**Gate 14 passes:** all 51 parts, 1,077 flights, none fails. That's every row above and the first ones, at 20 to 240 frames a second, with what's sent taking effect at once, a tick late, and a frame and a tick late. NAV pressed three times is flown at 480 and 960 too.

| | At most | Allowed |
| --- | --- | --- |
| Frames off the line or the slope once it's taken | 0 | 0 |
| The airspeed, against what the overlay shows | 0 kt off | 0.000001 |
| The slope when it's taken after a gap | 0.014 dots over it | 0.5 |
| The line gone after a flag | 26 ticks, 0.22 s | 60 |
| Going on under 200 ft before it switches off | 22 ticks, 0.18 s, at 20 frames a second | 26 |
| NAV again after HDG, to its line | 134 ticks, 1.12 s | 159 |

The same rows on `de29e94e`: 28 of the 41 parts flown there fail. *(This said 50 parts and 1,056 flights at first. My count went by the parts' names and missed one that has digits in it. Its result had passed too.)*

**Planted bugs:** three of the ten are flown and caught so far. The code they're planted in changes below, so all are flown again on the last commit.

**A mistake of mine on the way:** I first reported this gate green at 30 frames a second when every slope row had stopped in a panic without a result. The rows looked for the request in the panel, where nothing waits in the new order. Each part's result is now read by its name, and a part without one counts as failed.

## Added on 27 December, after Claude2's reading of `1e591f27`

*(Claude2 flew that commit's six mends and found them as they should be. It also found two faults, and the lead ruled on them. Written before the code.)*

| | What happens at `1e591f27` | The mend |
| --- | --- | --- |
| 7 | Once the needles flag, heading hold comes on by itself, but for 5 s the display blinks APR or NAV where HDG would be. HDG pressed to take over then switches it off, and nothing holds the roll. VS does the same to the pitch, and so does ALT if it was on, as NAV leaves it | While a mode flashes as lost, HDG, ALT and VS choose their mode and never switch it off |
| 8 | On the slope with APR, the needle switched to the GPS and back. The line comes back with the slope armed, and the first slope's let-go still runs. ALT and then VS don't end it, so the autopilot switches off at 200 ft on the way down | A vertical mode chosen on a line ends an older slope's let-go too |

**The rule for the flash,** for each axis by itself. A press on HDG, ALT or VS then means "I have it", and it never leaves an axis with nothing holding it:
- **HDG** ends the flash, so the display shows HDG from the next look on. **ALT and VS** leave it on, since it's shown where HDG would be.
- **VS** takes the rate it would take on any other press. **ALT** takes the altitude it would too, but if it's on already it keeps the one it's flying to: a climb to that shouldn't stop halfway.
- **Once chosen, or once the flash is over,** the axis's buttons toggle as they always have. So a second press in the flash switches off.
- **HDG and then VS in one flash leaves both on.** Taking over that way is what a pilot would do, and VS doesn't show that it was lost.
- **The overlay's switches** say on or off outright, so off there stays off, in the flash too.
- **With the autopilot off** nothing is flying, and the three arm and disarm as they always do then. The simulation decides that as the press arrives, since the autopilot may go off just before.

A NAV or APR that's refused flashes as well, and the rule holds there too.

**An edit in the overlay has one way to the flight,** which the window and the tests both go by, and which can't be sent without NAV and APR being told, or it being said that there are none to tell. The tests told them by themselves, so nothing would have noticed the window's own line missing.

**Gate 14, its rows for these, frozen before the code,** at the same paces:

| | Passes if |
| --- | --- |
| **7.** The needles flagged on the slope at 600 ft. HDG pressed a frame after the look that finds that, 1 s after, 3 s after, and before the last frame that flashes | HDG is held from half a second later on. From the next look on, a mode is on the display only while the simulation has a line. The autopilot is on at 150 ft |
| VS at the same four | VS is held from half a second later on, within 60 ft/min of the climb the airplane had, though the climb button had just asked for 900 down. The mode still flashes then, but for the last of the four. The autopilot is on at 150 ft |
| Each of them in the first frame after the flash | It's off half a second later |
| HDG, and VS a frame later, 1 s after | Both are held half a second later |
| HDG, ALT or VS twice, 1 s after and a frame later | It's off half a second later |
| The needle flagged on NAV's line, with ALT held and climbing to 500 ft higher. ALT a frame after the look that finds that, and 3 s after | ALT is held for the next 5 s, to the altitude it was flying to |
| The same with the pilot's own VS, 300 ft/min up, and VS pressed | VS is held for the next 5 s |
| Each in the first frame after the flash | It's off half a second later |
| The same line, and HDG 1 s after | HDG is held for the next 5 s |
| *Guards, which should pass before and after:* heading hold unticked in the overlay 1 s after | It's off half a second later |
| The autopilot switched off 1 s after, and then each button pressed twice | Each press toggles |
| **8.** On the slope at 800 ft, the needle to the GPS, 10 s at 200 ft/min down, and back. ALT once the line is back, VS 2 s later, and down at 700 ft/min | The autopilot is on at 150 ft |
| *A guard:* the same without ALT and VS, down by the climb button alone | The autopilot is off within two frames and two ticks of 200 ft |

**A gap in the gate itself,** which a planted bug of Claude2's went through: nothing failed when the slope was taken on any line. Two rows and a test for it, which should pass before and after:

| | Passes if |
| --- | --- |
| **9.** NAV on an ILS's line at 900 ft with ALT held, flown level through the glideslope from below | No slope is ever sent, NAV is on the display throughout, and the airplane stays within 20 ft of its altitude |
| The same on a GPS leg along that line, with the ILS still tuned | The same |
| *A test of the press by itself:* a slope sent when the simulation is on no line, on another one, or off | The command stays as it was. On its own line it's taken |

**Which of these guards what:** the two rows guard the window, which must not ask for a slope on NAV. Only the test of the press by itself guards the simulation: with a slope taken on any line there, both rows still pass. All three stay.

A localizer without a glideslope has no slope to send, and neither has a VOR or the GPS: the slope is made from the localizer's own antenna and the needle that's heard.

Both rows and the test pass on `1e591f27`, as they should.

**A row for a mode that's refused,** which the lead asked for after Claude2's second reading, frozen before it was flown. The rule was trusted there by reading only:

| | Passes if |
| --- | --- |
| **10.** NAV, and APR, pressed on a flight that takes no lines, with HDG held. HDG a frame after, and 3 s after | HDG is held for the next 5 s, and nothing flashes from the next look on |
| HDG in the first frame after the flash | It's off half a second later |

**On `1e591f27`, at 30 frames a second and what's sent a tick late,** 17 of these 25 parts fail:
- **Row 7:** all eight of HDG and VS in the slope's flash, all five of HDG, ALT and VS in NAV's, HDG and VS twice (off and on again), and HDG then VS. ALT wasn't in the lead's ruling at first, since Claude2 had flown it after a slope only, where it isn't on.
- **Row 8,** ALT and VS after another line.
- **Eight pass there too:** the four after the flash, ALT twice, and the three guards.

**Planted bugs:** the press toggles in the flash as before (7); HDG doesn't end the flash (7); HDG ends it for VS too (7); the rule goes on after the flash (7); ALT takes the altitude it's passing (7); the rule holds with the autopilot off too (7's guard); a vertical mode on a line leaves the let-go (8); the slope taken as NAV (9); the simulation takes a slope on any line (9's test); an edit isn't told to NAV and APR (1 and 4).

### As run on `900253f4`, 27 December

**Gate 14 passes at every rate:** all 84 parts, 1,770 flights, none fails. That includes row 10. On `0baf3cf1`, whose `course.rs` differs by a comment only, the 78 parts without row 10 had passed as well, 1,644 flights.

**Planted bugs,** each by itself on `0baf3cf1`:

| Planted | Parts flown | Failed |
| --- | --- | --- |
| An overlay edit sends the whole command instead of what changed | 8 | 4 |
| After a replay the slope isn't taken up again | 1 | 1 |
| What's asked goes out before the pilot's own presses | 6 | 1 |
| A press with no line flown isn't noted | 8 | 3 |
| No press is ever noted | 9 | 8 |
| A press is noted only once the display shows the mode | 14 | 8 |
| The wait for an answer runs on the simulation's clock alone | 4 | 4 |
| An answer is waited for two ticks, however late it comes | 19 | 19 |
| The simulation takes a slope on any line | 7 | 0, and the press's own test fails |
| The slope is taken from any height below it | 3 | 3 |
| A press in the flash toggles, as before | 17 | 16 |
| HDG doesn't end the flash | 8 | 3 |
| HDG ends it for VS too | 1 | 1 |
| The rule goes on after the flash | 4 | 4 |
| ALT takes the altitude being passed | 5 | 2 |
| The rule holds with the autopilot off | 1 | 1 |
| A slope from an earlier line is left behind | 1 | 1 |
| An overlay edit isn't told to NAV and APR | 3 | 1 |
| NAV takes a slope | 2 | 1 |
| A refused mode's flash doesn't have the rule | 6 | 4 |

**The full verify stopped once, at a test of the airport's own:** `gate_2_a_step_never_waits_for_a_build` wants each step under 5 ms, and one took 16. It had started in the seconds before my script paused the long flights beside it. By itself its slowest step is 0.07 ms, three times of three. The verify then ran again with the flights paused from the start.

## As run, 25 to 27 December

**In short:** on Systems, the model the app flies today, NAV and APR pass every gate. They're offered there only. Gate 5 fails on the wind model and on the strips in gusts, by the airspeed alone, so by gate 11 and the lead's word they're off on both.

**In this order:** the simulation's part (`8c62b5c5`), the app's (`9384671a`), the let-go (`615557a8`), the gusts with a seed each (`f269ca26`), the lane's `51717450` merged, and the hold tests' ground (`a21a678d`). The clouds and the far-north terrain aren't under them, nor under NAV and APR's own line, which ends at `c00e0102`. They're under `900253f4`, the merge that the last runs were flown on. The simulation, the window's course and buttons, and their tests are the same files in both. "Trainer" is the simulation's own flights
on the legacy model. "Systems" and "M7GroundWind" are the app's two, flown through its receivers and buttons. "Strips" is the model not in the app yet, flown by the simulation's tests only.

**Which commit the numbers are from.** Systems: the final commit, `900253f4`, for gates 2, 4 to 10 and 13. The trainer's, the strips' and M7GroundWind's many-flight runs are older, on builds whose steering is `8c62b5c5`'s to the letter, which hasn't changed since. They were flown before `51717450` was merged, so before the strips' second
revision. Whoever wants NAV and APR on M7GroundWind or the strips flies them again. Those flights don't pass through the window's code, or in M7GroundWind's case are off there.

| Gate | Result |
| --- | --- |
| 1 | Pass. The frozen traces, the replay tests and the old recordings' bytes are as they were. |
| 2 | Pass on Systems and M7GroundWind: 7 inputs of 20 allowed. On the trainer and the strips it also resumes from the middle of the slope to the same end. |
| 3 | Pass. 14 bad numbers, and a guide on the older altitude hold, are refused with no tick taken. |
| 4 | Trainer: **pass,** 320 flights, none fails. 0.002 dots past the course at most of 0.5, and 0.002 off it of 0.25. **Systems: pass,** 320 flights on `900253f4`, none fails. 0.002 dots past the course at most, and 0.002 off it, with one change of bank at most of 4. M7GroundWind and the strips weren't flown, since NAV and APR are off there. |
| 5 | **Pass on Systems,** through the app's own receivers and buttons: 80 flights, none fails. 0.007 dots off the course and 0.214 off the slope, of 1 in gusts, 4.03 kt off the airspeed of 5, and it lets go within 0.3 ft of 200. The trainer gives the same. **Fails on M7GroundWind (23 of 80) and the strips (4 of 80),** below. |
| 6 | Pass on Systems and M7GroundWind. It stays armed, and comes down at 1,015 ft/min at most of 1,500. |
| 7 | Pass. Eight VORs, 32 flights on Systems and M7GroundWind: 0.021 dots off at most of 0.5, and 0.012° of bank in the cone of 10. |
| 8 | Pass. Trainer and strips 0.029 NM off at most of 0.1, 3 flights each. Systems and M7GroundWind 0.000 to three places, 6 flights. |
| 9 | Pass on Systems and M7GroundWind. The line is gone in 0.017 to 0.033 s of half a second, and the bank stays under 27.9° of 30. |
| 10 | Pass. Inputs on the same ticks give the same path to the bit at 20, 60 and 144 frames a second. On each rate's own ticks the paths come 0.32 m and 0.02 m apart at most, which isn't judged. |
| 11 | **NAV and APR aren't offered on the strips or on M7GroundWind.** A press is refused with "not on this flight model yet". A test holds that. |
| 12 | Pass: 0.57 µs a tick of 2, three runs on a quiet machine. |
| 13 | Pass on `900253f4`: 1,655 tests, none fails, 251 ignored. Windows and macOS cross-checks clean |

Each of the 1,541 localizers' lines also agrees with its own needle.

### Gate 5: where it fails

80 flights a model: 20 localizers, 90 and 120 kt, in still air and in 20 kt across gusting 28. The airspeed may be 5 kt off, the needles half a dot in still air and one dot in gusts.

| | Still air, 40 | Gusts, 40 | Course, dots | Slope, dots | Airspeed, kt off |
| --- | --- | --- | --- | --- | --- |
| Trainer | 0 fail | 0 fail | 0.007 | 0.214 | 4.03 |
| M7GroundWind | 0 fail | **23 fail** | 0.024 | 0.414 | **7.09** |
| Strips | 0 fail | **4 fail** | 0.029 | 0.316 | **5.82** |

**M7GroundWind.** The lead set the rule before the numbers: NAV and APR stay on if at least 20 of the 23 are over 5 kt with no guide too, since the miss is then the airspeed hold's. **19 are, so they're off.**
- **At 120 kt all 20 fail.** 19 of them are 5.21 to 5.30 kt off, and 5.02 to 5.64 with no guide. KROW 21 is 7.09, and 4.41 without.
- **At 90 kt three of 20 fail:** KCVN 04 5.69 (4.06 without), KROW 21 5.42 (4.17), KSLC 16R 5.69 (4.06).

**The strips,** the four that fail. Without a guide none of the 40 is over 5 kt.

| | With the guide, kt off | Without |
| --- | --- | --- |
| KCVN 04 at 90 kt | 5.21 | 3.72 |
| KROW 21 at 90 kt | 5.05 | 3.85 |
| KROW 21 at 120 kt | 5.82 | 4.97 |
| KSLC 16R at 90 kt | 5.22 | 3.72 |

An earlier run failed all 40 on the strips, by up to 13.01 kt. My tests had the ground 1,000 m under the sea, and the newer wind goes by the height over the ground, so they flew in the gusts of high altitude. The table is over ground at the runway's height.

**Why KROW 21 is the worst:** one seed gives every flight the same gusts at the same second. At 160 s all 20 at 120 kt are 7.1 to 8.3 kt slow, but only KROW is already under 1,000 ft, where the gate reads. At 225 s all 20 at 90 kt are 5.4 to 6.0 kt fast, and only the three high airports are under it.

**Open: the guide adds to the miss.** It's so on every model, the players' too (the trainer's row is their flight model), and nothing is tuned for it:

| With the guide less without, kt | 90 kt | 120 kt |
| --- | --- | --- |
| Trainer, each flight's worst | 0.4 to 1.6 | 0.4 to 1.3 |
| Strips, each flight's worst | 0.7 to 1.5 | 0.5 to 0.9 |
| M7GroundWind, all at 160 s | 2.0 to 2.6 | 0.6 to 0.9 |
| M7GroundWind, all at 225 s | 1.3 to 2.0 | 0.5 to 0.8 |

The flight with no guide holds the heading and comes down by the vertical speed hold at the slope's angle. On M7GroundWind it's behind the other by about 10 s, so its worst moment is another gust. Read at the guided flight's own worst second, only 1 of the 23 is over 5 kt without a guide.

### The same gusts with a seed for each flight

The 40 gusty flights on the trainer, committed as printed before I read them (`m8-runs/nav-approach/seeds.txt`). **None is over 5 kt.** The worst is 3.97, where one seed for all gives 4.03.

The prediction held for the airspeed: the middle flight is 3.71 at 90 kt and 3.33 at 120, against 3.64 and 3.39, and none moved by more than 0.42 kt. **It was wrong for the needles:** the slope moved by up to 0.10 dots, where I'd said 0.05. The worst is 0.20 dots of 1.

**For the gate's next revision:** a seed for each flight, hashed from its runway and speed as here. On the trainer it makes no difference. On the newer wind it would, since there one gust at one second decides which flights fail.

### The let-go

All eight gates pass on Systems and M7GroundWind. With the throttle closed at 1,000 ft, the same on both:

| Over the runway | From the slope | Short of where it meets the ground | Airspeed | Lit |
| --- | --- | --- | --- | --- |
| 1,000 ft, throttle closed | on it | 3.11 NM | 90.0 kt | AP, APR, GS |
| 691 ft | | | 58.6 kt, the slowest | AP, APR, GS |
| 246 ft, the signal lost | 298 ft under | 1.70 NM | 62.7 kt | AP. APR flashes, GS is out |
| 200 ft, 2.8 s later | 329 ft under | 1.65 NM | 65.8 kt | AP OFF flashes |

I'd predicted about 3 s, 65 kt and 1.65 NM. **The plan had it wrong before that:** it said AP and APR would stay lit until 200 ft. The airplane sinks out of the glideslope's signal first, and before the let-go the autopilot flew on toward the ground with only AP lit.

### Planted bugs

With none, every test passes. The nine planned are each caught by the gate named for them, and the let-go's four:

| Planted | Caught by the let-go's gates |
| --- | --- |
| The let-go lost with the line | 1, 2, 3, 4 and 7 |
| A mode's press not noticed | 3 |
| The climb back not noticed | 4 |
| SPD taken for a mode | 3 |

### One change in how the flights start, made after a failure

The first run stopped at KCVN, KROW and KSLC, 1,700 to 1,900 m up: the trainer can't fly level at 120 kt there, so the test had no start. Flights now begin at the fastest speed in steps of 5 that it can hold, 115 there, with the autopilot still asked for 120. The gate's limits weren't touched.

## The hold tests' ground, corrected on 26 December

Three frozen tests of the altitude and heading holds fly in turbulence, and their ground lay 10 km down. The newer wind's gusts go by the height over the ground, so I put it 1,000 ft down (`a21a678d`), as the lead asked. The tests' words and limits
aren't touched. Both rows are from the strips' second revision:

| | Ground 10 km down | 1,000 ft down |
| --- | --- | --- |
| **AH5,** the elevator's movement, of 1.1 times law 1's | Fails: 1.14 to 1.18 on the trainer, 1.28 to 1.50 on the strips | **Fails:** the trainer the same, since its older gusts don't go by height, and 1.21 to 1.45 on the strips |
| AH5, from tick to tick | 0.98 to 1.04 on the trainer, 0.26 to 0.50 on the strips | The trainer the same, 0.40 to 0.53 on the strips |
| **HH3,** the bank in moderate and severe turbulence | Passes | **Passes** |
| **HH4** at 60 kt in light turbulence | Passes: 0.48° of 1.28 | **Can't be judged:** 1.56° on the strips, and the current model's autopilot lets go at 106 s |
| HH4 at 65 to 90 kt | Passes: 0.33 to 0.38° of 0.38 to 0.47 | Passes: 1.05 to 1.31° of 1.10 to 1.61 |

- **HH4 stays worded as it is,** recorded as failed at 60 kt. Words I'd propose, for Antigravity to decide: "…no more than the current model's plus 0.05°. At a speed where the current model's autopilot lets go, the strips' stays on."
- **"The current model" in HH4 isn't what players fly.** It's M7GroundWind on the older altitude law. Players fly Systems on the newer one.

**The players' airplane at the same speeds,** on the simulation's trainer, 2,000 ft over the ground, ten minutes with ALT on, four seeds:

| Light turbulence | SPD off | SPD on |
| --- | --- | --- |
| 60 kt | Stays on, all four | **Lets go on two of four,** at 28 and 61 s, near 14° of angle of attack and 58 kt |
| 62, 65 and 70 kt | Stays on | Stays on, at most 23 ft low |

- **That's an open item for players:** at 60 kt with ALT and SPD on, light turbulence can make the autopilot let go. The older altitude law does the same on the same two seeds, so the newer one didn't bring it. With SPD off, the hold's guard by angle of attack stops the climb before that; with SPD on there's no guard.
- **The flight that lets go at 400 s on M7GroundWind** (`m7-altitude-hold.md`: 90 kt, 20 kt of wind gusting 28, SPD off) **holds on the players' airplane.** All ten minutes, three seeds, at 1,000 and 2,000 ft: at most 3 ft low, 8 ft high, and 87.8 kt at the slowest.

## Questions for the lead, and the answers

1. Is a new optional field on `AutopilotCommand` all right? *Yes, once steps 6 and 7 are on the lane.*
2. Should the seven existing buttons and two knobs be wired from the cockpit sooner, on their own? *Yes, as
   their own commit; it needs no change to the simulation. While the flight model may still refuse the
   autopilot (a cold start, a stopped flight), a refused press shows on the panel, not only in the log. Whether it
   refuses below 70 KIAS is the user's choice and still open, so it isn't built in.*
