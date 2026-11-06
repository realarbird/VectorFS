# Sound

`vfs-audio` makes every sound from the simulation's state. There are no recorded samples, so nothing has a licence to track and every sound follows the aircraft exactly.

## Path

- Each frame the app builds a `Cue` from the snapshot (`Cue::from_snapshot`) and hands it to the `Speaker`.
- The `Speaker` owns the default output device through cpal 0.18.2. The `Synth` runs inside the device callback, which only ever `try_lock`s the shared cue, so it never waits on the app.
- The `Synth` is plain code. Tests and `cargo run -p vfs-audio --example render -- out.wav` drive it offline.
- A missing or busy device is logged and the flight goes on silent. `--mute` opens no device.
- The cue is inactive while the flight is held, paused or waiting for terrain, and everything fades out over about 0.1 s.

## What is heard

| Sound | From | Notes |
| --- | --- | --- |
| Exhaust | rpm, combustion, manifold pressure | Four cylinders firing twice a revolution (`rpm / 30` Hz), order 1-3-2-4, into resonances at 95, 240 and 660 Hz. Fixed cylinder imbalance plus cycle-to-cycle spread give the idle its lope. A single magneto, a mixture near cut-off and fuel starvation add spread and misfires. |
| Compression | rpm without combustion | The same pulses, weak and unfired: cranking and windmilling. |
| Propeller | rpm, helical tip Mach, load | Harmonics of the blade-pass rate, the same `rpm / 30` Hz for two blades. They get richer as the tip nears Mach 1. A little broadband whoosh is modulated at the blade rate. |
| Starter | starter engaged, bus volts | Motor whine that sags on each compression stroke, plus gear grind. The solenoid clunks as it engages. |
| Turn coordinator | its circuit's power | The gyro spins up over about 14 s and down over about 45 s. It is heard inside only. |
| Avionics fan, aux fuel pump, flap motor | avionics bus, pump switch and bus, flap travel with the motor powered | Inside only, except a faint flap motor outside. |
| Stall horn | the flight model's stall factor, airspeed | A pneumatic reed. It needs airflow, so it is silent below about 12 m/s. |
| Wind | IAS, sideslip, flaps, stall | Noise scaled by dynamic pressure, brighter with speed and louder with sideslip. A leak whistle comes in with sideslip, and buffet rumble with stall and flaps. |
| Tyres | gear loads, ground speed | Rolling rumble and random bumps that come faster with speed. Each leg's touchdown thumps by sink rate, and squeals above about 10 m/s. |
| Clicks | the systems controls | Toggles, breakers, key detents and the fuel selector. The master contactor clunks as the battery comes on. |
| Crash | the crash flag | One crunch; then the engine and wind stop. |

## Listener

- **Cabin** (the left seat): the engine through the airframe, low-passed at about 950 Hz, with the panel, electrics, horn and clicks.
- **Exterior** (the chase camera): the propeller and exhaust direct and brighter, and none of the panel sounds.

Switching between them crossfades over 0.25 s.

## Levels

A full-power cabin mix sits near 0.25 RMS, idle near 0.04, and outside about 30 % louder. A tanh limiter keeps the output inside ±1. These are relative levels tuned by measurement, not calibrated sound pressure.

## Not yet

- No Doppler shift or distance attenuation outside; the chase camera is close and fixed.
- No surface-dependent tyre sound. The sim doesn't publish the surface under each wheel yet.
- No radio or intercom audio.
- Nobody has judged it by ear on this machine yet.
