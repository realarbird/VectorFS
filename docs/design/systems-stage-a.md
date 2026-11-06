# M3 Stage A: engine start and run

This describes the landed Stage A boundary. The current trainer adds the circuits
and actuators documented in [Stage B](systems-stage-b.md), plus the instrument supplies
in [Stage C](systems-stage-c.md).

The opt-in `aircraft::trainer_with_systems()` installs model
`vectorfs-native-m3-systems-v2`, installation revision 3. The unchanged `trainer()` has no
systems extension. Its definition hash, running physics, raw sensor contract,
recording v2 encoding and old fixtures remain the compatibility reference.
All new installation parameters are authored engineering estimates, with
`Estimated` provenance. This is not a manufacturer-calibrated starting procedure.

`SimulationEngine::new()` and `trim::create_state()` default to Running with an
installed definition. `new_with_systems()` and `create_state_with_systems()` take
`SystemsInitialCondition`. Running preserves the flight pose, shaft RPM and fuel,
initializes warmed thermal memory and uses the definition's running commands.
ColdAndDark preserves the requested pose/fuel but stops the shaft, closes fuel,
grounds the mags, closes the throttle, disconnects masters, and initializes ambient
temperatures/zero pressure. It does not perform a running airborne trim.
`from_state()` and `reset()` require the complete compatible memory; neither
silently initializes or discards extension fields on resume.

## Coupling

The legacy RK4 packed state is still 25 numbers. Total fuel and shaft RPM are
integrated only there. Each accepted contact substep resolves electrical sources
and starter engagement before its RK evaluations. Every probe receives a copied
tank distribution derived from the original substep total and its stage total.
Accepted burn is allocated once, proportionally over selected usable fuel.
An attempted overdraw stops at the selected quantity; fuel in an unselected tank
cannot feed the engine. The last tank is always total minus the first N-1 tanks.

External memory is strictly rejected if any tank, including the derived last one,
is nonfinite, negative or above capacity. No negative tolerance is allowed.
At generated initialization or an integrated exhaustion/capacity boundary, a
residual of a few floating-point ulps can make the derived quantity slightly invalid. Allocation reconciles the
explicit distribution by that residual while preserving the integrated total;
this is not applied to externally supplied memory.

Slow pressure, heat, oil, battery charge and combustion catch memory advance only
after the substep is accepted. Their effect may have one substep of delay.
No memory advances in RK probes, snapshots, paused/terrain-blocked/crashed ticks,
or on a failed engine step. Frame queries are pure derived readings. Inputs are
validated before publication. Finite normalized commands clamp to [0,1], matching
the legacy flight controls; nonfinite values and unsupported commands reject.
Initial fault inputs are replayed from memory;
changing faults during a capture is rejected and requires reset/a new capture.

## Engine and fuel

The original nominal torque and fuel expressions are evaluated without algebraic
changes. Above the configured idle range, reference mixture, both healthy mags,
available fuel and no starter return their exact original result. Other mixture settings interpolate the
finite authored curve. A single healthy selected magneto applies its configured
power factor. START uses the configured starting magneto; ignition does not need
the battery. The app must release the held START command to BOTH.

Combustion requires mixture above cutoff, ignition, selected fuel and feed pressure.
A healthy powered starter cranks through a DC motor winding/back-EMF model. Catch
requires configured RPM and continuous dwell. A sufficiently fast windmilling
engine can also catch without engaging the starter. Sustained running needs the
configured sustain RPM; releasing START below that threshold cannot force a run.
There is no arbitrary starter timeout. The starter disengages above its configured
engagement limit. Its reaction torque reaches the same shaft/body coupling as
the engine.

Shutoff and OFF selector gate combustion immediately. Feed pressure approaches
the strongest available gravity, shaft-driven or powered auxiliary-pump source.
The authored auxiliary pressure is nominal at battery voltage and scales linearly
with actual bus voltage; the alternator's field threshold does not gate the pump.
Unavailable selected tanks cannot sustain line pressure or actual fuel burn.
The trainer is injected: nonzero carb heat is rejected. A supported carbureted
definition can author its heat/power penalty. Below 650 RPM the trainer applies an estimated 39 N m combustion torque floor,
sized from the original static prop load plus shaft friction. This sustains a
closed-throttle ground idle; mixture, ignition and feed still gate combustion.
The original reference expressions are unchanged above this idle range, including
normal cruise and windmilling glides.

Manifold pressure, EGT, CHT, oil temperature and oil pressure are deterministic
lagged memory with explicit SI units. The estimated oil pump curve reaches rated
pressure by 1000 RPM and remains relief-limited; warm idle stays above the low-oil
warning while zero shaft speed targets zero pressure. A non-combusting shaft below
catch RPM relaxes manifold pressure to ambient field pressure. EGT rises with the square root of
the power fraction above ambient, from about 800 °F at a closed-throttle idle to about 1300 °F at
full power full rich, about 100 °F higher leaned to best power; airspeed cools the heads and oil
but not the exhaust probe. This equation requires systems physics model v2;
v1 systems recordings and explicitly v1 saved definitions are refused, with
`RecordingSystemsModelChanged` naming the EGT change on replay. These are estimates for panel
consumption, not replacement raw `SensorFrame` channels. Annunciator conditions
are reported independently of lamp power.

## Main bus

Battery open voltage interpolates discharged-to-nominal with charge. Internal
resistance produces voltage sag. The starter uses winding resistance and back EMF;
other installed Stage A load ratings are resistive watts at nominal voltage.
A bounded monotone Kirchhoff current solve finds actual bus voltage. A requested
starter that cannot meet its loaded minimum voltage fails closed. No load creates
its own bus voltage.

The alternator needs a healthy requested field, cut-in RPM, and an energized
battery/previously running alternator field. Cut-out hysteresis is persistent.
An online alternator can maintain its field after battery disconnect; an empty
dead bus cannot self-excite from the mere presence of a requested field load.
Regulator voltage/current limits and battery charge acceptance bound the supply.
Battery current is positive charging; efficiency is applied to charge accumulation.
Discharge/charge limits include the amount of charge/headroom left in the accepted
substep, avoiding negative charge or energy appearing at an empty battery.

Stage A installs starter, alternator field and auxiliary-pump loads. It accepts
additional bounded constant main-bus loads. Breakers, other consumer kinds,
avionics bus, lights, flap/AP supply, parking, vacuum and pitot/static are later
stages. Installing/requesting unsupported behavior is rejected, and their frame
groups remain `None`. Stage B will install the cockpit's actual breaker/load map.
Avionics-master commands are retained for that stage but have no modeled bus yet.

## Recording and verification

Systems captures use recording format v3 and physics model `vectorfs-native-m3-systems-v2`; legacy captures remain
v2 and the original M1 model ID. The complete installation, initial memory,
resolved/optional commands and tick input events participate in existing exact-bit
encoding and digests. Definitions/state/commands cannot be smuggled under v2.
Version/model, digest, bounds and all events validate before replacing a live engine.

The square-root EGT power law supersedes the original linear thermal model
`vectorfs-native-m3-systems-v1`. That older systems model is rejected, including
saved definitions, rather than replayed with different temperatures under the same
identity. Model identity describes the equations; installation revision describes
the aircraft parameters. A future change to accepted-state evolution must either
retain a compatible evaluator or change the physics model identity again.

`systems_stage_a` independently exercises cold/running creation, start prerequisites,
magneto drops/faults, mixture/EGT, shutdown, tank selection/exhaustion/conservation,
pump starvation, bus sag/current balance/charge, paused/blocked/failed ticks,
malformed replacement, and v3 replay from a cranking checkpoint. It compares every
packed flight word and raw sensor byte at 1,200 nominal ticks against the legacy
installation. Full legacy checkpoint evidence uses `VFS_GOLDEN_BITS_OUT`; no frozen
fixture or tolerance is changed.
