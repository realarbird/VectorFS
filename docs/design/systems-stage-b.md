# M3 Stage B: power distribution and actuators

This describes the landed Stage B boundary. The current trainer adds the vacuum, pitot-static
and recorded faults documented in [Stage C](systems-stage-c.md).

`trainer_with_systems()` now installs revision 2 of the existing systems model.
The complete definition and persistent breaker memory participate in v3 capture
hashing and exact-bit encoding. The legacy `trainer()` still has no extension:
its definition, v2 bytes, 25-word flight state and original force/actuator/AP
expressions are unchanged. Earlier Stage A installations with no circuits or
actuator loads remain supported; an absent motor/AP model retains that earlier
flight path. Vacuum, pitot/static line memory and flight-time failure events wait
for Stage C. Unknown later groups and commands still reject before mutation.

All new circuit/load, thermal-trip and illumination parameters are **Estimated**
in the definition's provenance. These are authored trainer behavior, not
manufacturer electrical calibration or an aircraft procedure reference.

## Installation

Circuit slots bind by stable ID, independently of interaction-map ordering:

| Slot | ID | Bus | Parent | Rating A |
| --- | --- | --- | --- | --- |
| 0 | alt_field | main | — | 5 |
| 1 | warn_annun | main | — | 5 |
| 2 | fuel_pump | main | — | 5 |
| 3 | beacon_strobe | main | — | 10 |
| 4 | ldg_light | main | — | 15 |
| 5 | nav_lights | main | — | 5 |
| 6 | inst_lights | main | — | 5 |
| 7 | pitot_heat | main | — | 15 |
| 8 | flaps | main | — | 15 |
| 9 | turn_coord | main | — | 5 |
| 10 | avionics | avionics | — | 15 |
| 11 | nav_com1 | avionics | 10 | 10 |
| 12 | xpdr | avionics | 10 | 5 |
| 13 | autopilot | avionics | 10 | 5 |

Light switch slots are beacon 0, landing 1, taxi 2, nav 3 and strobe 4.
Dimmer indices remain panel 0, glareshield 1, radio 2 and pedestal 3. The
landing/taxi loads share slot 4; beacon/strobe share slot 3; the four dimmers share
slot 6. The definition contains each consumer's nominal watts. Starter and field
currents retain their physical Stage A definitions and are counted once each.

Running starts with all installed breakers closed, avionics master on, lights off
and the radio dimmer at 0.75. Cold-and-dark retains the charged battery and breaker
commands, switches off sources, avionics and lights, and engages the parking brake.
A remembered dimmer value cannot power a lamp on a disconnected circuit.

## Supply and protection

The Stage A monotone resistive DC solve now includes every installed load and
short. Consumer demand is evaluated in stable load-slot order; source limits,
loaded starter cutoff, excitation and SOC/headroom limits retain their original
rules. A contactor/parent path remains fixed during a solve. Avionics loads are
resistive during a brownout; their supply-valid flags require the configured
minimum voltage. This avoids a voltage-threshold load switching loop inside KCL.
The avionics master or its feed breaker removes the whole dependent branch.

Every child current also flows through every parent. A circuit short is a shunt
whose nominal current is ten times that circuit's breaker rating. It draws real
source current before a trip; it cannot bypass an open/tripped upstream breaker.
All shorts remain explicit initial-state faults in B. The recorded event API for
changing them during a flight belongs to C.

For each accepted substep of duration `h`, breaker heat becomes
`old_heat * exp(-h / cooling_time) + max(I² - rating², 0) * h`, capped at the
configured trip integral. Reaching that integral latches the trip. The trainer's
trip integral is `2 * rating²` A²s, cooling time 10 s and reset threshold 0.25 of
the integral. These estimates model thermal protection, without claiming a
manufacturer time-current curve. Cooling continues while an open/tripped circuit
carries no current. A new CLOSED edge resets only after cooling below the threshold
and removal of the local short. Holding CLOSED or cycling a master never resets a
trip. An uncleared overload can trip a reset breaker again.

Trip effects begin at the accepted boundary and the next substep/tick. Breaker
heat, trip latches and previous commands live in `ElectricalSystemState.circuits`.
They advance neither in RK probes nor frame reads, pauses, blocked/crashed ticks,
or a failed candidate step. Definition validation rejects cycles, unknown parents,
main circuits beneath an avionics parent, ambiguous consumer mappings, inconsistent
buses, invalid masks and malformed/missing/out-of-order breaker memory.

## Physical output and flight coupling

`ElectricalFrame` reports the actual main/avionics voltage, KCL currents, and
commanded/tripped/powered masks. `powered_loads` uses load slots. Motor/AP flags
report supply availability at rest or standby, independently of whether a motor
is currently moving or AP is engaged. The turn-coordinator and warning lamp power
are explicit. Warning *conditions* remain independent of lamp circuit power.
`LightingFrame` contains only supplied switched lights; each effective dimmer is
its requested setting times the bus-to-nominal voltage fraction, capped at one.
Rendering and display lag remain outside the sim.

The flap motor draws its rated load times the requested actuator-rate fraction
while the existing integrated flap angle moves toward
`Controls.flaps * limits.flaps`. As the original actuator law approaches the
selected angle, this current tapers toward zero; a tiny asymptotic angle residual
cannot keep drawing the full motor rating forever. Its rate uses the original actuator
expression at nominal-or-higher voltage, scales below nominal, and is exactly
zero without supply. Requested handle position stays in Controls, actual angle
stays in `SimulationState.surfaces[3]`; neither is stored or integrated twice.

An installed AP consumes standby or active watts according to its accepted tick
command. Supply is checked under the requested active load **before** updating
the guidance controller. A dead circuit, open avionics feed/master or brownout
forces disconnect and resets controller memory. A breaker tripping during the
tick disconnects AP at that accepted boundary. The input event records the command
used for the tick; replay executes the same trip/disconnect transition. Restoring
power does not re-engage AP. The direct `dynamics::advance()` / `systems::frame()`
helpers have no AP controller and use standby demand; `SimulationEngine` supplies
its actual AP context through internal variants.

Parking applies `max(pedal, 1)` to each main wheel, using the existing contact and
wheel/brake expressions. It does not brake the nose wheel, need electric power,
or rewrite either pedal command. With parking released the exact old contact path
remains in use.

## Verification

`systems_stage_b` tests the installed map, main/avionics isolation, actual lamps and
dimmers, field/pump/heat/turn/warning branches, physical starvation on pump breaker
loss, flap hold/resume, AP loss/brownout and accepted-tick trip replay, parking
versus both existing pedals, overload/short trips, parent current, hot and faulted
reset rejection, cooling/edge behavior, KCL and bounded SOC, atomic invalid inputs,
no mutation on reads/pauses/failures, and exact v3 memory/flight replay.
Stage A's nominal 1,200-tick packed-state/raw-sensor comparison remains intact.
Full frozen legacy evidence is emitted with `VFS_GOLDEN_BITS_OUT`; tolerances and
fixtures are never rewritten.
