# Physics acceptance suite

*Moved here from `tests/acceptance/README.md` when the web build was removed (M8 part 8, docs/design/m8-web-retire.md). It was written for the TypeScript suite, which is at the `web-final` tag. `acceptance.rs`, beside this file, is its Rust port: the handbook rows and tolerances are ported one to one (`reference_c172s::poh`, `held_out` and `tolerance`), and each TypeScript file named below is a section of `acceptance.rs`, headed by that file's name. The reasons recorded here are the port's too.*

An independent check on the flight model (the web build's physics, ported to `vfs-sim`), written by a different agent from the one implementing it, so the implementer does not mark its own work.

Run the Rust port with `cargo test -p vfs-sim --test acceptance`.

## Reference

Performance targets come from the _Cessna Model 172S Information Manual_, Original Issue 8 July 1998, Revision 5, 19 July 2004. Each value is cited to its handbook figure or page in `support/reference-c172s.ts`. The reference condition is 2550 lb, standard atmosphere, a level dry hard runway, and no wind.

ISA values are from the U.S. Standard Atmosphere 1976 / ISO 2533. Normal gravity values are the WGS84 defining constants.

## Two kinds of test

**Performance regression** tests compare the model to published figures: climb, cruise, stall speeds, stall horn margin, take-off and landing distances, glide, and geometry.

**Model-behaviour** tests bound the model to physically expected ranges, because no independent published value was found. They do not claim validation. These are the phugoid, short period, dutch roll, RPM lag, stall angle of attack and nose drop, fuel inertia, and ground effect magnitude tests.

**Envelope regressions** in `envelope.test.ts` were initially selected as unseen handbook rows. Their high-altitude and cold-day errors were reviewed, then the engine was revised from a density-only power law to pressure/temperature induction with pumping loss. All of these rows are now regression/calibration evidence, not an independent validation set. Flight-test validation remains outstanding.

## Tolerances

Tolerances are fixed in `TOLERANCE` and were set before any result was seen. Do not widen one to make a test pass. A change needs a reason recorded here.

| Item                                 | Tolerance                                     |
| ------------------------------------ | --------------------------------------------- |
| Stall speed                          | ±3 KCAS                                       |
| Climb rate                           | ±10%                                          |
| Cruise RPM at the published TAS      | ±75 RPM                                       |
| Cruise fuel flow                     | ±10%                                          |
| Maximum level speed at full throttle | ±1 kt, added after seeing results (see below) |
| Take-off ground roll                 | ±10%                                          |
| Take-off over 50 ft                  | ±15%                                          |
| Landing ground roll                  | ±15%                                          |
| Glide ratio                          | ±15% (read from a chart)                      |

The ±1 kt full-throttle tolerance is the one tolerance set after results were seen. The first held-out run asked the trim solver for the exact handbook speed on 2700 RPM rows. Those rows are full throttle, so a model 0.3 to 0.5 kt short failed outright with no measure of the miss. The handbook rounds to 1 kt, so these rows now compare maximum level speed. All 2700 RPM rows use this check, not only the two that failed.

## Scenario notes

- The handbook's speed figures include speed fairings, which add about 2 kt (page iv).
- Stall speeds come from maximum trimmed lift, not a flown entry. The first version flew an entry and read the lowest speed, but a flaps-30 trace showed that method declared a stall at 9.7 degrees AoA and 0.9 g, which is not a 1 g stall. The tolerance did not change. The flown entry still checks the horn, break AoA, and nose drop.
- Take-off follows page 5-14: rotate at 51 KIAS, then fly 56 KIAS to 50 ft.
- Landing starts at the end of the flare, so the over-50-ft landing figure is not tested. The roll follows page 4-26: lower the nose wheel, then retract flaps, hold the wheel full back, and brake hard.
- The stall horn binds to `STALL_HORN_THRESHOLD` in `support/harness.ts`, because the model exposes a continuous `stall` sensor.

## Layout

`support/harness.ts` is the only file that imports the physics API. If that API changes, adapt it there and leave the scenarios alone. `support/pilot.ts` holds closed-loop test pilots: they fly the scenarios the way a pilot would, so they do not count as model behaviour.
