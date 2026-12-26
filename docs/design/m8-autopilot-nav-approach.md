# M8: the autopilot follows a course and flies an approach

Status: built, 25 December 2026, the let-go on 26 December, not yet reviewed. The plan was part B item 5 of the lead's brief of 24 December, approved by the lead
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

## Questions for the lead, and the answers

1. Is a new optional field on `AutopilotCommand` all right? *Yes, once steps 6 and 7 are on the lane.*
2. Should the seven existing buttons and two knobs be wired from the cockpit sooner, on their own? *Yes, as
   their own commit; it needs no change to the simulation. While the flight model may still refuse the
   autopilot (a cold start, a stopped flight), a refused press shows on the panel, not only in the log. Whether it
   refuses below 70 KIAS is the user's choice and still open, so it isn't built in.*
