# M3 engine and systems contract proposal

Status: proposed to Claude, 2026-11-04, against main `3d90055`.
Claude owns and lands `vfs-core`; Codex implements `vfs-sim` after agreement.
This document proposes interfaces and acceptance criteria, not implemented behavior.

## Compatibility boundary

The existing default is the running aircraft. Missing systems fields must preserve
that behavior, every existing binary64 operation, and the existing serialized shape.
Cold-and-dark is an explicit initial condition, never `Default`.

Add these optional fields with
`#[serde(default, skip_serializing_if = "Option::is_none")]`:

| Existing type | Proposed field | Meaning of `None` |
| --- | --- | --- |
| `Controls` | `systems: Option<SystemsControls>` | Running system commands; retain existing flight axes |
| `SimulationState` | `systems: Option<SystemsState>` | Existing integrated state, without dynamic system memory |
| `AircraftDefinition` | `systems: Option<SystemsDefinition>` | Existing M1 aircraft definition and propulsion |
| `SimulationSnapshot` | `systems: Option<SystemsFrame>` | Legacy snapshot without new telemetry |

`SystemsControls` and its nested command structs remain `Copy`; `Controls` stays
`Copy`. Definitions, persistent system state, and frames may contain bounded vectors.
`SensorFrame` and `ForceResult` gain no fields: golden tests compare their complete
serialized key sets. Existing `PackedState = [f64; 25]` and its ordering stay intact.

The legacy `trainer()`, trim, `SimulationEngine::new`, and `from_state` preserve
missing fields. A separate `trainer_with_systems()` and
`SimulationEngine::new_with_systems(..., SystemsInitialCondition)` enable the
interactive model with a **running** default. The app opts into this model when
Claude wires the controls. Both initial conditions use the same definition and
systems model. Cold-and-dark does not alter aerodynamic coefficients.

For explicitly initialized systems, nominal running propulsion must also use the
existing torque and fuel-flow expressions without rearrangement. Auxiliary
telemetry cannot feed rounding changes back into an otherwise nominal flight.
Systems change forces only through an actual changed command or fault: ignition,
mixture, starvation, starter, carb heat, parking brake, or powered-actuator loss.
Persistent temperatures, charge and pressures evolve at accepted steps.

An explicit systems command without a supported definition is rejected before
mutation. A definition without state is allowed only at construction, where the
new constructor creates running state; importing a partially initialized systems
recording is rejected. This avoids switching aircraft definitions mid-recording.

## Commands and interaction bindings

Proposed command nesting (names below are Rust fields; serde uses camelCase):

```rust
pub struct SystemsControls {
    pub engine: EngineControls,
    pub fuel: FuelControls,
    pub electrical: ElectricalControls,
    pub lights: LightingControls,
    pub alternate_static: bool,
    pub parking_brake: bool,
}
pub struct EngineControls {
    pub mixture: f64,
    pub magnetos: MagnetoPosition,
    pub carb_heat: f64,
}
pub enum MagnetoPosition { Off, Right, Left, Both, Start }
pub struct FuelControls {
    pub selector: u8,
    pub shutoff: bool,
    pub auxiliary_pump: bool,
}
pub struct ElectricalControls {
    pub master_battery: bool,
    pub master_alternator: bool,
    pub avionics_master: bool,
    pub pitot_heat: bool,
    pub breakers_closed: u64,
}
pub struct LightingControls {
    pub switches_on: u64,
    pub dimmers: [f64; 4],
}
```

These are schema sketches, not another set of sim-owned shared types. Float
commands reject NaN/infinity and clamp finite normalized inputs to `[0, 1]`, as
existing control validation does. Unknown enum values, selector slots and set bits
outside the definition are errors. Per-aircraft validation checks supported
selectors, circuits, light slots and induction features.

| Interaction channel | Command and semantics | Running | Cold-and-dark |
| --- | --- | --- | --- |
| `engine.mixture` | `engine.mixture`, 0 = idle cut-off, 1 = full rich | 1 | 0 |
| `engine.magnetos` | `engine.magnetos`; exact off/right/left/both/start order | Both | Off |
| `fuel.selector` | `fuel.selector`; definition binds label to stable slot | Both slot | Both slot |
| `fuel.shutoff` | `fuel.shutoff`; **true closes the fuel valve** | false | true |
| `fuel.aux_pump` | `fuel.auxiliary_pump`; switch demand, not proof of pressure | false | false |
| `elec.master_bat` | `electrical.master_battery` | true | false |
| `elec.master_alt` | `electrical.master_alternator` | true | false |
| `elec.avionics_master` | `electrical.avionics_master` | true | false |
| `elec.breaker.*` | Corresponding `breakers_closed` bit; **true = closed/pushed in** | all installed closed | all installed closed |
| `elec.pitot_heat` | `electrical.pitot_heat` | false | false |
| `pitot_static.alt_static` | `alternate_static` | false | false |
| `brakes.parking` | `parking_brake`; applies both existing main-wheel brakes | false | true |
| `lights.beacon/landing/taxi/nav/strobe` | Definition-assigned `switches_on` bits | false | false |
| `lights.panel_dimmer` | `dimmers[0]` | 0 | 0 |
| `lights.glareshield_dimmer` | `dimmers[1]` | 0 | 0 |
| `lights.radio_dimmer` | `dimmers[2]` | 0.75 | 0.75 |
| `lights.pedestal_dimmer` | `dimmers[3]` | 0 | 0 |
| Future carb-heat channel | `engine.carb_heat`; definition must support it | 0 | 0 |

Cold-and-dark means the engine is stopped, the electrical sources are disconnected,
and the thermal state starts at ambient temperature. The battery remains charged
and the existing fuel load is retained. A nonzero stored radio-dimmer setting does
not power a radio. Running initialization preserves the supplied flight pose,
shaft RPM, fuel and flight controls, with warmed system temperatures and healthy
sources. `SystemsInitialCondition` is `Running` (default) or `ColdAndDark`.

START is a held command: it engages the starter contactor and configured starting
magneto. The interaction layer sends Both on release, focus loss or cancelled drag.
The sim does not turn a missing release into an arbitrary timer. The live frame
reports starter engagement and combustion independently of key position.

The TOML interaction map currently contains mixture 0, ignition Off, shutoff true
and masters false. Those are asset authoring defaults, not the running sim preset.
The cockpit's pose and tooltip values must come from resolved sim commands.
The existing `AvionicsState` mixture 0.82 and electrical flags become mirrors;
there must be only one authority for combustion, fuel and electrical state.

## Data-driven aircraft definition

`SystemsDefinition` has `schema_version`, `model_id`, bounded ID-rich definitions,
running commands, starting parameters and `BTreeMap<String, Provenance>`.
The first implementation supports one naturally aspirated fixed-pitch piston
engine; reject unsupported engine counts/types rather than silently approximating
another aircraft. IDs and physical parameters belong to data, not GLB node names.
No generic string-to-float property store is needed in the 120 Hz loop.

Proposed definition groups:

| Group | Required data |
| --- | --- |
| Piston | Induction kind (fuel injected or carbureted); reference mixture, cut-off/lean/peak-rich curve points; single-mag power factors; starting magneto; starter torque, free speed, minimum voltage, engage/catch/stop RPM; idle torque; manifold idle/full-open pressure ratios and lag |
| Thermal/oil | EGT and CHT target curves, heat/cooling rates versus power and airflow, oil thermal mass/lag, oil-pressure RPM/temperature relation and relief limit; warm preset and warning thresholds |
| Fuel | Up to 8 tanks with stable IDs, usable capacities in kg, initial fractions; up to 8 selector slots with label and tank mask; gravity/engine/aux pump characteristics, feed-pressure threshold and line lag |
| Electrical | Nominal battery voltage, capacity in coulombs, internal resistance, charge acceptance; alternator regulated voltage, max amps, cut-in/out RPM, field and contactor loads; up to 64 circuit slots |
| Circuit | Stable ID and bit slot, main/avionics bus, breaker rating/trip/reset parameters, optional parent breaker, and physical consumer role; cycles/unknown parents rejected |
| Loads | Stable ID, circuit slot, switch or dimmer binding and watts; consumers include starter, alternator field, fuel pump, pitot heat, lights, flaps, turn coordinator, warning panel, avionics/radio/transponder and AP |
| Vacuum | Pump curve versus shaft RPM, rise/fall lag, regulated suction and warning bounds, engine-driven gyro consumer IDs |
| Pitot/static | Line lags, alternate-static pressure offset, heater watts/warm-up, warning/validity thresholds |

All dimensions are SI: kg, m, s, K, Pa, V, A, W, coulombs and N m, except shaft RPM
and normalized controls. Frame field names carry units. UI converts to inHg,
Fahrenheit/Celsius, psi, gallons and amp-hours. Curve inputs must be finite,
ordered and bounded; capacities/times/resistances must be positive. Definitions
must fit the aircraft's existing total usable fuel capacity.

M3 keeps the current aggregate fuel mass/CG/inertia computation for parity;
individual tank quantities affect feed availability. Asymmetric tank mass/CG is a
separate physics-model revision, not silently inserted into the old mass build-up.
The current trainer is described as fuel injected by its existing avionics. Its
profile should explicitly choose fuel injection; carb-heat input is unsupported
there. A carbureted definition may enable a heating/power penalty with provenance.
Do not invent a carb-heat control on the existing cockpit.

Every installed breaker channel in today's map is bound by ID:
`alt_field`, `warn_annun`, `fuel_pump`, `beacon_strobe`, `ldg_light`, `nav_lights`,
`inst_lights`, `pitot_heat`, `flaps`, `turn_coord`, `avionics`, `nav_com1`, `xpdr`,
`autopilot`. Beacon and strobe share their circuit; landing and taxi can share
`ldg_light`; the four dimmers feed defined instrument-light loads. The definition
makes these decisions inspectable. Breaker masks use assigned slots, never map
iteration order. Initial parameters are authored engineering estimates, labeled
Estimated unless backed by a specific published source.

## Persistent state and read-only outputs

`SystemsState` contains every item needed to resume the next tick:

- Engine combustion/start phase, manifold pressure (Pa), EGT/CHT/oil temperature
  (K), oil pressure (Pa) and start/cool-down timers where used. `SimulationState.rpm`
  remains the sole integrated shaft speed.
- Per-tank distribution. `SimulationState.fuel` remains the sole total mass:
  store masses for the first N-1 tanks and derive the last from the total, so
  replay cannot contain two conflicting total-fuel values. Allocate the accepted
  integrated fuel decrement to selected available tanks; never debit at an RK
  probe. Empty selected tanks can starve an engine even with fuel elsewhere.
- Battery charge (C), bus voltage (V), breaker trip/thermal state in stable slot
  order, previous breaker commands for reset-edge handling, pump line pressure
  (Pa), vacuum suction (Pa), heater temperature (K), trapped pitot/static line
  pressures (Pa) and previous static pressure for VSI if modeled.
- Explicit deterministic failure inputs: alternator, battery, starter, fuel-pump,
  left/right magneto and vacuum failures; pitot inlet/drain and static blockages;
  per-circuit faults. They are part of initial state/replay, not random render-time
  events. A change during flight must be a recorded tick event.

`SystemsFrame` is an immutable, derived payload in `SimulationSnapshot.systems`:

| Output group | Fields |
| --- | --- |
| Resolved commands | `controls: SystemsControls`, so None commands still have an inspectable running value |
| Engine | RPM (copied from shaft state), manifold pressure Pa, EGT/CHT/oil temperature K, oil pressure Pa, actual fuel flow kg/s, combustion and starter-engaged booleans |
| Fuel | Tank IDs/quantities kg, total kg from `state.fuel`, selected feed pressure Pa and starvation state |
| Electrical | Main and avionics bus volts, alternator amps, load amps, battery amps (**positive charging**), charge C; commanded-closed, tripped and actually powered circuit masks |
| Lighting | Actually powered switch mask and four effective dimmer values; a selected switch can be dark on a dead bus |
| Vacuum | Suction differential Pa and gyro-supply validity |
| Pitot/static | Measured pitot and static pressure Pa, indicated IAS m/s, pressure altitude m, VSI m/s, airspeed/altitude/VSI validity and heater-powered state |
| Annunciators | Low fuel per tank, low oil pressure, high oil temperature, low/high vacuum, low volts/alternator offline, fuel starvation, starter active and stall condition |

Annunciator **conditions** are distinct from lamp power and the UI's dim/bright/test
selection. A dead warning circuit does not erase an oil-pressure fault. Lamp test
lights powered lamps; it does not invent oil pressure, charge or fuel. New telemetry
is not written back into the raw `SensorFrame`. AP guidance may consume an indicated
copy when systems are enabled, with explicit invalidity/power disconnect handling.
Presentation takes actual supply/indication values from `SystemsFrame` and retains
needle/capsule/gyro display lags in `vfs-avionics`.

## Tick and coupling rules

The existing derivative and accepted-step path remains the legacy path when all
three extensions are absent. `None` is resolved as today's running controls,
never cold. Paused, terrain-blocked, crashed and failed ticks advance no system
charge, temperatures, timers or tank quantities. Snapshot reads mutate nothing.

For the systems path, validate a candidate before publishing anything. Determine
switches, fault gates and electrical availability from the start of the accepted
tick; evaluate RPM/throttle-dependent engine contributions at each RK stage using
read-only system state. Keep RK stage order, shaft/thrust/reaction moments and
contact subdivision intact. Advance the slower thermal/electrical/vacuum/line
states once per accepted substep, with deterministic math and stable slot order.
A documented one-substep coupling delay is acceptable; render frame time is not.
A new systems integration/model ID covers this splitting scheme.

Mixture cut-off, grounded mags, closed shutoff, unavailable selected fuel, or failed
feed suppress combustion and actual burn. A single selected magneto produces a
configured power drop; magnetos are independent of the battery bus. Starter torque
requires key Start, a healthy contactor and voltage under starter load. Fuel pump
ON with an open breaker supplies no electric pump pressure; gravity feed or the
engine-driven pump may still suffice as defined by the aircraft. The alternator
needs shaft speed and an energized field path. Battery charge integrates signed
current and stays bounded. Load current is evaluated against voltage, including
starter voltage sag. No bus can power itself through its own load calculation.

Parking applies `max(pedal, parking demand)` to each existing main-wheel brake;
false takes the exact old path. A dead flaps circuit holds actual flap actuator
position while preserving the requested handle position. A dead autopilot circuit
disconnects guidance before its update; a dead turn-coordinator circuit is reported
to avionics. A master switch alone cannot stop magneto ignition.

Pitot/static blockages retain the appropriate pressure memories. Alternate static
selects configured cabin pressure; it must not clear a blocked pitot line. Pitot
heat draws load only through a live circuit. The current Weather contract has no
icing exposure input: M3 must not claim automatic cloud icing detection. Explicit
blockage faults and heater behavior are testable without inventing weather data.

## Recording and validation

Keep v2 bytes, M1 physics-model ID, old aircraft hashes and the old loader for
recordings whose definitions, initial state and every event lack extensions.
The optional serde omissions are essential to this guarantee, not just cosmetics.

For systems-enabled captures use a new recording version (proposed v3) and physics
model ID (proposed `vectorfs-native-m3-systems-v1`). Hash the full definition with
its systems data; record complete initial system state and all system commands
through tick-indexed events. Include fault changes if supported. Reject a v2/M1
header carrying a systems definition, state or event: it must not smuggle new
behavior under an old compatibility claim. Bound collections and validate all
fields and cross-references before replacing a running engine.

Do not silently upgrade an old aircraft digest or accept mismatches by dropping
system fields. The legacy trainer factory remains available for old recordings.
Renderer interpolation, input polling and detached panels never own independent
system state. CSV additions name units and do not change the old sensor channels.

## Delivery and checks

1. Claude agrees or revises the schema and lands additive core types plus necessary
   struct-literal updates. Codex then implements sim definitions/validation and
   cold/running initialization against that exact commit.
2. Implement propulsion gates/starter/mixture and read-only thermal outputs, then
   fuel/electrical/vacuum/pitot-static coupling. Preserve original nominal
   propulsion expressions rather than refitting the frozen power curve.
3. Extend recording/version validation and independent replay coverage. Claude
   wires cockpit interaction, switches and gauges to the authoritative frame.
4. Run focused sim gates, then full verify under `heavy-job`. No fixture rewrite,
   frozen tolerance change, Codespace rerun or main push by Codex.

Required behavioral evidence:

- Before/after default trajectories: compare every original packed-state channel,
  time, sensors and unchanged recording bytes/hashes bit for bit. Existing analytic,
  world, parity and acceptance gates keep their frozen tolerances.
- Explicit running systems versus the legacy nominal trajectory: original force,
  fuel-flow and packed-state bits agree until a physically consequential command
  or fault changes. System telemetry must not perturb a nominal shaft/mass path.
- Cold start requires appropriate mixture, selector/shutoff, ignition and starter
  power. Cut-off, Off and fuel starvation stop combustion; releasing Start leaves
  a running engine. One-mag drop and lean/peak/rich temperature trends are bounded.
- Dead battery, starter sag, alternator cut-in, recharge and load shedding conserve
  charge; opening each installed breaker removes its defined consumer. A loaded
  engine still runs with master off. Breaker resets do not bypass persistent faults.
- Left/right/both consumption, wrong-empty-tank starvation, shutoff and pump supply
  conserve total mass and never produce negative tank quantities.
- Parking holds on the existing ground model; pedal release cannot release a set
  parking brake. Powered flap and autopilot failure behavior is explicit.
- Vacuum decays after shutdown; pitot/static pressure memories and alternate-static
  recovery follow the selected failure. Healthy systems preserve legacy readings.
- Pause/terrain wait/snapshot calls do not advance systems. Reset and v3 replay
  restore every persistent field. Malformed IDs, counts, floats, incompatible
  headers and system state reject atomically. Two replay runs match system-state
  and original flight-state bits, including checkpoints during cranking.

## References and provenance

This is an authored engineering model, not a manufacturer-calibrated trainer.
The FAA's [Aircraft Systems chapter](https://www.faa.gov/regulationspolicies/handbooksmanuals/aviation/phak/chapter-7-aircraft-systems)
and [Flight Instruments chapter](https://www.faa.gov/regulationspolicies/handbooksmanuals/aviation/phak/chapter-8-flight-instruments)
are the behavioral references for separate ignition/electrical supply and
pressure/vacuum instrument sources. JSBSim's published
[piston-engine implementation](https://github.com/JSBSim-Team/jsbsim/blob/master/src/models/propulsion/FGPiston.cpp)
is a cross-check of the separation between startup, manifold pressure and thermal
outputs. No JSBSim code or calibrated parameters are copied.

The DEV article [Design Notes for a Deterministic C++ Simulation Framework](https://dev.to/mendolatech/design-notes-for-a-deterministic-c-simulation-framework-56fo)
by [Mendola.Tech](https://dev.to/mendolatech) supports fixed tick inputs, stable
iteration, complete replay state and first-divergence diagnostics. It is community
architecture context, not an aircraft-model authority.
