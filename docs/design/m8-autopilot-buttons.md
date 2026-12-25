# M8: the autopilot's buttons work from the cockpit

Status: a plan with its gates frozen, 25 December 2026. The lead asked for it as its own commit after part B's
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
| The altitude knob | The next 100 ft a click, 20 with Shift, 0 to 20,000 ft. With ALT on, the aircraft goes there |
| The heading knob | Moves the bug 1° a click, half a degree with Shift |

- **HDG, ALT, VS and SPD can be chosen with the autopilot off.** The display shows them in amber, and AP then
  takes them. Switching off leaves them, in amber, so what AP would do next is always on the display.
- **"ROL" and "PIT" become "---".** They name modes the autopilot hasn't got: today nothing holds that axis.
- **The altitude** is by the day's pressure, as the simulation has it, and not by the altimeter's knob.
- The bug's heading is true in the simulation and drawn magnetic, as in part B.

## A press that's refused, and a disconnect

- The simulation refuses or drops the autopilot for its own reasons: no power, on the ground, too slow, stalled,
  banked steeply, a failed instrument, or the pilot's hand on the yoke. **The app doesn't copy those rules.** It
  looks at whether the autopilot is on half a second after the press.
- If it isn't, or whenever it goes off, by whatever cause, **"AP OFF" flashes on the display for 5 s.**
- The pointer's label says why, as far as the app can tell: the flight has stopped, no power, or on the ground.
  Otherwise it lists what's left. Without power the display is dark and only the label says it.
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

1. **ALT:** the altitude it's at, as I believe most real ones do, or the one on the display. Default: the one it's at.
   The display starts at 3,280 ft, which is under the ground at Jackson Hole.
2. **AP with nothing chosen:** holds heading and vertical speed, or only levels the wings. Default: the first. The
   simulation has no wings-level mode.
3. **The modes staying after a disconnect.** Default: they stay, in amber.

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

**Planted bugs, each caught by the gate named:** UP and DN swapped (2); the yoke's button toggling (2); ALT flying to the
display's altitude (3); a knob sending the window's whole command (5); a refused press shown as on (4); no refusal during
a replay (6); AP taking an axis with a mode chosen already (2).
