# M8: the autopilot's buttons work from the cockpit

Status: built and approved, 25 December 2026, with one gate failing for a cause in the simulation ("As run", at the end). The lead asked for it as its own commit after part B's
(`m8-autopilot-nav-approach.md`, question 2). **Nothing in the simulation changes.**

## The problem

The panel draws seven autopilot buttons, two knobs and a disconnect button on the yoke. None does anything. Only
the developer overlay works the autopilot.

## What each does

| Control | Press or turn |
| --- | --- |
| AP | On or off. **Switched on, an axis with no mode chosen holds what the aircraft is doing:** its heading, or its vertical speed to the nearest 100 ft a minute |
| The yoke's button | Off, never on |
| HDG | Flies to the heading bug, or gives roll back to the pilot |
| ALT | Holds the altitude it's at, or gives pitch back |
| VS | Holds the vertical speed it has, to the nearest 100 ft a minute, or gives pitch back |
| SPD | Holds the airspeed it has with the throttle, or gives the throttle back |
| UP, DN | The next 100 ft a minute, to 900 either way, while VS is on |
| The altitude knob | The next 100 ft a click, 20 with Shift, −1,000 to 20,000 ft. With ALT on, the aircraft goes there |
| The heading knob | Moves the bug 1° a click, half a degree with Shift |

- **HDG, ALT, VS and SPD can be chosen with the autopilot off.** The display shows them in amber, and AP then
  takes them. Switching off leaves them, in amber, so what AP would do next is always on the display.
- **"ROL" and "PIT" become "---".** They name modes the autopilot hasn't got: today nothing holds that axis.
- **SPD** shows between the mode and the number, where the display is empty today.
- **The altitude** is by the day's pressure, as the simulation has it, and not by the altimeter's knob.
- The bug's heading is true in the simulation and drawn magnetic, as in part B.

## A press that's refused, and a disconnect

- **Below 70 KIAS it doesn't switch on,** by the user's word of 25 December, passed on by the lead. That's the one rule
  the app adds, for the button and the overlay alike. An autopilot that's on stays on when the airspeed falls below that. The
  figure is the 172R/S's minimum on a flight school's card for the KAP 140 (below). The simulation's own limit,
  50 KIAS, is as it was.
- The simulation refuses or drops the autopilot for its own reasons: no power, on the ground, too slow, stalled,
  banked steeply, a failed instrument, or the pilot's hand on the yoke. **The app doesn't copy those rules.** It
  looks at whether the autopilot is on half a second after the press.
- If it isn't, or whenever it goes off, by whatever cause, **"AP OFF" flashes on the display for 5 s.**
- The pointer's label says why, as far as the app can tell: the flight has stopped, no power, on the
  ground, or under 70 kt. Otherwise it lists what's left. Without power the display is dark and only the label says it.
- **There's no warning tone.** A real one has a tone. It would be a new sound, so it's an open item.

## Where a press is worked out

**On the simulation's thread, between ticks, from the engine's own command and sensors.** The window sends "HDG
pressed", not a whole command. The window's copy is a few ticks old: if the pilot had just overridden the
autopilot, a whole command sent for the next click of a knob would switch it on again.

**During a replay every autopilot command is refused.** Today one from the overlay changes the replay.

| File | What |
| --- | --- |
| `vfs-app/src/autopilot.rs`, new | The controls by the map, what each press makes of the command, the refusal, the label |
| `vfs-app/src/flight.rs` | One more command, and the refusal during a replay |
| `vfs-app/src/panel.rs`, `cockpit.rs`, `main.rs` | The mouse to it, the two knobs turning, one line that sends |
| `vfs-avionics/src/state.rs`, `radio_stack.rs` | "AP OFF", the modes in amber |

## Choices for the user, with the default taken

1. **ALT:** the altitude it's at, as the real one does, or the one on the display. Default: the one it's at.
   The display starts at 3,280 ft, which is under the ground at Jackson Hole.
2. **AP with nothing chosen:** holds heading and vertical speed, or only levels the wings. Default: the first. The real
   one keeps the vertical speed it has and levels the wings, and the simulation has no wings-level mode.
3. **The modes staying after a disconnect.** Default: they stay, in amber.

**The source for the real one** is "KAP 140 Dual Axis Autopilot Quick Reference Card", revision 2006.2, from
iflywestwind.com. For the Cessna 172R/S it gives at least 70 KIAS, at most 140, 80 on an approach and at most 10° of
flap. The manual itself, the 172's Supplement 15, I found only as garbled text from a scan. It has the same
four figures, but not which limit each belongs to. The 140 KIAS and the flap limit aren't built: nobody has
asked for them.

## Gates (frozen before code)

1. **No press, no change.** No file of `vfs-sim` or `vfs-core` differs. The autopilot's display with nothing chosen
   is today's to the bit.
2. **Every control.** Each node of the map's `autopilot` domain, ten of them, does what the table says, pressed,
   turned and dragged. None is left over.
3. **In flight,** on the released trainer: AP alone in a climb and a turn's end keeps its heading within 2° and its
   vertical speed within 100 ft a minute, a minute later. ALT keeps within 50 ft; five clicks up, it's within 50 ft of
   the new altitude in 3 minutes. The bug 90° round, it's within 2° in 2 minutes. SPD keeps within 5 kt.
4. **Refused:** on the ground, with the breaker out, with the master off, and after the flight has stopped. The simulation
   has it off, "AP OFF" flashes within a second and stops 5 s later, and the label gives the reason.
5. **A drop in flight** flashes too. A knob turned in any of the 20 ticks round the drop never switches it on again.
6. **Replay:** a flight with every control used replays bit for bit, and presses during the replay don't
   change it. Each press is one recorded input at most.
7. **The full verify and the cross-check.**
8. **Under 70 KIAS** (added with the user's word, before its code): AP is refused by the button and by the overlay, nothing of the
   autopilot's command changes, it flashes, and the label says so. At 70 it comes on. One that's on stays on as the
   airspeed falls through 70.

**Planted bugs, each caught by the gate named:** UP and DN swapped (2); the yoke's button toggling (2); ALT flying to the
display's altitude (3); a knob sending the window's whole command (5); a refused press shown as on (4); no refusal during
a replay (6); AP taking an axis with a mode chosen already (2); the 70 kt left out for the overlay, or dropping one
that's on (8).

## As run

25 December, in the lead's container size, on the lane at `dd1c41ac` with part B.

| Gate | Result |
| --- | --- |
| 1 | Pass. No file of `vfs-sim` or `vfs-core` differs. With nothing chosen the display is today's to the bit. |
| 2 | Pass, ten of ten: pressed, turned by the wheel and dragged. |
| 3 | **Fails for ALT alone:** 76 ft off a minute after a climb, and 107 ft after five clicks, against 50. The rest passes: AP alone 0.00° and 15 ft a minute off; ALT with SPD on 5 ft off, and 5 ft after five clicks; the bug 90° round 0.01° off; the airspeed 0.0 kt off. |
| 4 | Pass: on the ground, the breaker out, the master off, the flight stopped, each with its own reason. |
| 5 | Pass for seven controls, each used on every tick from ten before the drop to thirty after. |
| 6 | Pass: twelve presses, at most one input each. The replay ends on the same bits, meddled with or not. |
| 7 | Pass, on `0985fca8`: the full verify exits 0 with 1,501 tests passed, none failed, 140 ignored. The cross-check is clean for Windows and macOS. |
| 8 | Pass: refused at 68 KIAS and on at 72, by the button and by the overlay, and still on as it slows through 65. |

**Why ALT alone fails, and it isn't the buttons.** The simulation's altitude hold aims the nose by the vertical speed it wants
and **the angle of attack at the moment it was switched on**, which it never updates. When the airspeed changes, the
angle of attack does too, and the aircraft settles off by a steady amount: 132 ft high after a climb at 95 kt levels off to
113 kt, and 134 ft low after the throttle comes back 12%. The overlay's autopilot does the same. With SPD on, the airspeed
stays and so does the altitude.

**The gate stays as frozen, and so does the hold,** by the lead's word of 25 December. Players fly the hold today and recordings
are replayed through it, so a fix has to be tied to the aircraft and needs its own note, after the strips' step 7a. The test is
in the code as frozen, marked as failing. NAV and APR wait for that fix.

**The review's ruling,** Antigravity's, 25 December (bus `995df94f`, as the lead passed it on): the buttons land with this as a
known fault, which the overlay already has. The gate stays frozen and marked as failing until the altitude hold is fixed.

**After the lead's reading,** 25 December: the altitude knob goes down to −1,000 ft, as the overlay does and the simulation takes.
It stopped at 0, so where the field lies under the sea, as at Death Valley, a click up from what ALT had taken jumped to 0.
The cockpit's map still gives the knob 0 to 20,000 ft, so below the sea it isn't drawn turning.

**The 70 knots refusal,** by the same ruling: the app's stands alone, for every aircraft. The plan of the strips' step 7 had the
same one in the simulation too, for aircraft with the strips only.

**Planted bugs,** twelve of twelve caught:

| Bug | Gate |
| --- | --- |
| UP and DN swapped | 2 |
| The yoke's button switches it on as well as off | 2 |
| ALT flies to the altitude on the display | 2, 3 |
| AP takes an axis that has a mode chosen | 2 |
| A knob does nothing when dragged | 2 |
| A refused press shows as on | 4 |
| A disconnect doesn't flash | 4, 5 |
| A knob sends the command as it stood ten ticks ago | 5 |
| The buttons work during a replay | 6 |
| The overlay gets round the 70 kt | 8 |
| An autopilot that's on is dropped below 70 kt | 8 |
| The limit set at 67 kt | 8 |
