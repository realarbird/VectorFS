# M3 Stage C: vacuum, pitot-static and recorded faults

`trainer_with_systems()` now installs revision 3: Stage B's circuits and actuators plus an
engine-driven vacuum supply and pitot-static lines with a heated pitot. The legacy `trainer()`
still has no extension; its definition, v2 bytes, flight state and frozen traces are unchanged.
Earlier installations without vacuum or pitot-static groups remain supported and report `None`.

All new parameters are **Estimated** in the definition's provenance. They are authored trainer
behaviour, not manufacturer instrument calibration.

## Vacuum

Suction is the regulated pump's output: `rated_suction × clamp(rpm / full_rpm, 0, 1)`, capped
at `maximum_suction`. The trainer rates 5 inHg at 1700 RPM, capped at 6.5 inHg. Memory lags the
target with a 1 s rise and a 5 s decay, advanced once per accepted substep from the base state's
faults. A failed pump targets zero.

- `VacuumFrame.gyro_supply_valid` holds above 2.5 inHg.
- `low_vacuum` lights below 3.8 inHg and `high_vacuum` above 6.0 inHg. At the 650 RPM idle the pump
  makes about 1.9 inHg, so the low-vacuum lamp lights at idle, as on many trainers.

## Pitot-static lines

Line pressures are absolute and lag their targets with a 0.3 s response, advanced once per
accepted substep. Frames and guidance read them; they never advance them.

- **Pitot:** ambient plus the compressible ideal impact pressure of the air the aircraft flies
  through, wind included. A blocked inlet with its drain open vents to ambient, so indicated
  airspeed falls to zero. With the drain blocked too, the line holds its trapped pressure exactly
  and reads like an altimeter.
- **Static:** ambient. A blocked port holds its pressure exactly. The alternate source reads
  ambient minus 50 Pa, so the altimeter reads a few metres high.
- **Indicated values:** airspeed from the standard-sea-level calibration `sensors::read_sensors`
  uses, pressure altitude from the ISA inverse, and vertical speed from the static line's own
  ODE derivative converted by the hydrostatic gradient. The derivative needs no stored history,
  so resumed memory and the accepted contact substeps within a tick give the same answer.
- Airspeed is invalid with the pitot inlet blocked or the static source lost. Altitude and
  vertical speed are invalid with the static source lost.

## Pitot heat

The heater element's temperature lags ambient plus `heater_delta × (bus / nominal)²` while its
load has power: a 20 s rise and a 60 s cooling. There is no icing model, and no blockage clears by
itself. Blockages are explicit faults only.

## Indicated guidance

The published `SensorFrame` keeps its legacy meaning. With these groups installed, an engaged
autopilot is fed a copy whose airspeed, altitude and vertical speed come from the lines, and
whose validity falls with the vacuum supply or a lost pitot or static source. The autopilot
disconnects at the accepted boundary when guidance becomes invalid, like a power loss, and
restoring it does not re-engage.

## Faults during a flight

`SimulationEngine::queue_faults` takes a full replacement `SystemsFaults` for the next accepted
tick. The latest request before that tick wins, and asking for the faults already in effect
cancels a pending change. Pauses, terrain waits and failed ticks consume nothing. The tick that
applies a change records it in that tick's `InputEvent.systems_faults`, so a v3 replay applies it
on the same tick. Absent, the field keeps the exact encoding of recordings without flight-time
faults. Editing `SimulationState` faults directly is refused.

Validation rejects a vacuum or pitot-static fault on an aircraft without that group, alternate
static without the lines, inconsistent vacuum thresholds, a non-positive line or heater time, a
heater without a pitot-heat load, and a fault event without an accepted tick after it.

## Verification

`systems_stage_c` covers steady-flight readings against the sensors, vacuum spin-up from cold and
the decay timing to the lamp and the autopilot disconnect, both pitot blockages, the static
blockage and alternate source, heater power through its breaker, recorded fault replay, pending
faults across a pause, refused direct edits, and refused faults, commands and definitions an
aircraft lacks. Stage A and B suites still pass, and the frozen legacy capture is unchanged.
