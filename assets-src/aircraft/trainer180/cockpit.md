# Trainer 180 Cockpit Inventory & Interaction-Map Specification

## 1. Scope & Architectural Rules

This document specifies every interactive control, steam gauge, avionics unit, annunciator, and cabin mechanism in the **Trainer 180** (`N180VF`), along with the node-keyed TOML interaction-map schema (`interaction_map.toml`) consumed by `vfs-bake`, `vfs-render`, `vfs-input`, `vfs-avionics`, and `vfs-sim`.

### 1.1 Powerplant & Airframe Baseline (Lead Decisions)

- **Class:** Four-seat, high-wing, fixed tricycle-gear, 180 hp piston trainer.
- **Engine & Induction:** Horizontally opposed 4-cylinder, **fuel-injected**, air-cooled, normally aspirated engine driving a 1.93 m (`76 in`) fixed-pitch two-blade metal propeller (`2 700 RPM` redline).
  - Priming and vapor suppression use an **electric auxiliary fuel pump** (`fuel.aux_pump: bool`) paired with the vernier **mixture** control (`engine.mixture`). There is **no manual primer** and **no carburetor heat**.
  - Induction icing protection uses an **automatic spring-loaded alternate induction air door** downstream of the air filter; opening illuminates/trips the magnetic `ALT AIR` panel indicator (`telemetry.alt_air_open: bool`).
  - Pitot-static icing/blockage backup includes electric `elec.pitot_heat: bool` and a manual push-pull **alternate static source valve** (`pitot_static.alt_static: bool`) vented inside the unpressurized cabin.
- **Fuel System:** Two integral metal wing tanks feeding a **3-position pedestal rotary selector** (`fuel.selector`: `"left"`, `"both"`, `"right"`) and a **separate push-pull firewall fuel shutoff valve** (`fuel.shutoff: bool`, `true` = open/pushed in, `false` = shut off/pulled out).
  - **M1 vs M3 fuel mass boundary:** M1 parity strictly retains `TRAINER.fuelCapacity = 144.0 kg`. The per-tank `28.0 US gal` breakdown (`26.5 US gal` / `72.121 kg` usable + `1.5 US gal` / `4.082 kg` unusable per wing = `144.242 kg` total usable) is an explicit **M3 aircraft-definition refinement** and never enters M1 parity traces.

### 1.2 Coordinate System & Cockpit Spatial Zones

All cockpit coordinates and local hinge/translation axes are authored in **VectorFS Model / glTF 2.0 space** (`assets-src/blender/CONVENTIONS.md`):

- **`+X`**: Forward toward propeller spinner (`0.0 m` near wing quarter-chord datum)
- **`+Y`**: Up toward cabin roof
- **`+Z`**: Right toward starboard wingtip (`z < 0` is pilot/left side; `z > 0` is copilot/right side)
- **Pivot rule:** Every interactive glTF node carries identity rest rotation `[0, 0, 0, 1]` and rest scale `[1, 1, 1]`, with its origin placed directly on the physical rotation hinge or translation rail.

| Cockpit Zone | Model Bounds `x` (m) | Model Bounds `y` (m) | Model Bounds `z` (m) | Notes |
| --- | --- | --- | --- | --- |
| Pilot design eye point | `+0.02` | `+0.56` | `-0.27` | Default `F1` cockpit camera origin |
| Glareshield & wet compass | `+0.82 .. +1.02` | `+0.50 .. +0.60` | `-0.53 .. +0.53` | Matte charcoal eyebrow, compass on center post |
| Main instrument panel (pilot) | `+0.96 .. +0.97` | `+0.15 .. +0.49` | `-0.52 .. +0.01` | Six-pack, clock/OAT, annunciators, engine gauges, tach, CDI 1 |
| Center avionics stack | `+0.95 .. +0.97` | `+0.14 .. +0.48` | `+0.02 .. +0.20` | Audio panel, NAV/COM/GPS, Mode C/S transponder, 2-axis AP head |
| Copilot panel & glovebox | `+0.96 .. +0.97` | `+0.15 .. +0.49` | `+0.21 .. +0.52` | ELT remote switch, air vents, placards |
| Lower subpanel & breaker row | `+0.94 .. +0.97` | `+0.03 .. +0.14` | `-0.50 .. +0.48` | Ignition key, master/avionics/light rockers, dimmers, breakers, throttle, mixture, flaps, cabin heat/air |
| Center floor pedestal | `+0.55 .. +0.92` | `-0.29 .. +0.02` | `-0.08 .. +0.08` | Elevator trim wheel, firewall fuel shutoff, 3-pos fuel tank selector |
| Dual yokes & rudder/brake pedals | `+0.68 .. +1.18` | `-0.28 .. +0.34` | `-0.39 .. +0.39` | Mechanically linked left (`z = -0.27`) and right (`z = +0.27`) stations |
| Cabin doors, windows & overhead | `-0.82 .. +0.65` | `-0.25 .. +1.02` | `-0.56 .. +0.56` | Door latches, hinged side windows, acrylic sunvisors, wing-root vents |

### 1.3 Units & Strict Sim/Visual Separation

1. **No physics hidden in animation values:** Every interactive node declares an explicit `domain`:
   - `"controls"` — existing M1 `vfs_core::types::Controls` channels (`[-1.0, 1.0]` or `[0.0, 1.0]`), untouched during M1 parity.
   - `"autopilot"` — existing M1 `vfs_core::types::AutopilotCommand` channels (`heading` in `deg` `[0.0, 360.0)` matching `src/simulation/autopilot.ts`, `altitude` in `m`, `vertical_speed` in `m/s`, `airspeed` in `m/s`).
   - `"sim_system"` — M3 `vfs-sim` aircraft systems (`engine.*`, `fuel.*`, `elec.*`, `lights.*`, `pitot_static.*`).
   - `"avionics"` — `vfs-avionics` instrument settings, radio tuning, OBS, and transponder state (`inst.*`, `nav.*`, `avionics.*`).
   - `"visual_only"` — pure cabin presentation (`cabin.*`: visors, doors, side windows, fresh-air vents, friction collar) that never enters `vfs-sim`.
2. **Strict SI boundary:** Every physical quantity crossing into or out of `vfs-sim` uses **SI units (`K`, `Pa`, `kg`, `kg/s`, `m`, `m/s`, `rad`, `rad/s`, `s`, `V`, `A`)**, normalized dimensionless scalars (`[-1.0, 1.0]` or `[0.0, 1.0]`), `bool`, or lowercase string enums. The single preserved exception is **barometric altimeter setting in `hPa`** (`inst.altimeter_qnh_hpa`, matching `Weather::qnh`). Conversion to `KIAS`, `ft`, `fpm`, `inHg`, `°F`/`°C`, `psi`, `US gal`, or `GPH` happens exclusively inside `vfs-avionics` dial renderers and `vfs-ui` tooltips.

---

## 2. Complete Interactive Control Inventory

### 2.1 Primary Flight Controls, Trim & Brakes

Actual aerodynamic surface angles live in `SimulationState::surfaces = [elevator, aileron, rudder, flaps]` in **radians**, scaled by `AircraftDefinition::limits` (`25°, 20°, 25°, 30°` = `0.436332, 0.349066, 0.436332, 0.523599 rad`), with elevator trim range `±8°` (`±0.139626 rad`) and nosewheel steering `0.75 * state.surfaces[2]`.

The M0 exterior node `yoke` (`[0.72, 0.30, -0.27]`, roll around `+X`) is preserved as the roll child of `yoke_column_left` so existing `JointName` consumers continue to work while M3 adds fore-aft pitch travel and mechanically linked copilot controls.

| glTF Node Name | Position `[x, y, z]` (m) | Motion Type | Axis (Model) | Physical Travel | Detents / Return | Domain & Target Channel | Type & Range |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `yoke_column_left` | `[0.84, 0.165, -0.27]` | `yoke_pitch` (translate) | `[1, 0, 0]` | `-0.11 .. +0.11 m` (`-0.11` aft = `+1.0` nose-up) | Continuous | `controls.elevator` | `f64 [-1.0, 1.0]` |
| `yoke` | `[0.72, 0.165, -0.27]` | `yoke_roll` (rotate, child of `yoke_column_left`) | `[1, 0, 0]` | `-1.0472 .. +1.0472 rad` (`±60°`, `+1.0` right roll) | Continuous | `controls.aileron` | `f64 [-1.0, 1.0]` |
| `yoke_column_right` | `[0.84, 0.165, +0.27]` | `yoke_pitch` (linked follower) | `[1, 0, 0]` | `-0.11 .. +0.11 m` | Linked to `controls.elevator` | `controls.elevator` | `f64 [-1.0, 1.0]` |
| `yoke_right` | `[0.72, 0.165, +0.27]` | `yoke_roll` (linked follower) | `[1, 0, 0]` | `-1.0472 .. +1.0472 rad` (`±60°`) | Linked to `controls.aileron` | `controls.aileron` | `f64 [-1.0, 1.0]` |
| `sw_yoke_trim_left` | `[0.69, 0.235, -0.365]` | `rocker_momentary` (3-pos rate) | `[0, 0, 1]` | `-0.1396 .. +0.1396 rad` (`±8°` switch pose) | `input_mode = "rate"` (`0.18 /s`); release returns switch pose to `0.0 rad` without resetting accumulated `controls.trim` | `controls.trim` | `f64 [-1.0, 1.0]` |
| `btn_yoke_ap_disc` | `[0.69, 0.248, -0.345]` | `momentary` (push) | `[1, 0, 0]` | `0.0 .. +0.004 m` | Spring-out; sets `false` | `autopilot.enabled` | `bool` |
| `pedal_rudder_left` | `[1.06, -0.21, -0.35]` | `pedal` (linked follower) | `[1, 0, 0]` | `-0.075 .. +0.075 m` (`linked_scale = -1.0` of right pedal) | Single inversion via `linked_scale = -1.0` | `controls.rudder` | `f64 [-1.0, 1.0]` |
| `pedal_rudder_right` | `[1.06, -0.21, -0.19]` | `pedal` (primary translate) | `[1, 0, 0]` | `-0.075 .. +0.075 m` (`+0.075` fwd = `+1.0` right yaw) | Primary rudder drag input | `controls.rudder` | `f64 [-1.0, 1.0]` |
| `pedal_brake_left` | `[1.06, -0.13, -0.35]` | `pedal_tilt` (rotate, child of `pedal_rudder_left`) | `[0, 0, 1]` | `0.0 .. -0.3840 rad` (`0 .. 22°` fwd tilt) | Spring-return `0.0` | `controls.brake_left` | `f64 [0.0, 1.0]` |
| `pedal_brake_right` | `[1.06, -0.13, -0.19]` | `pedal_tilt` (rotate, child of `pedal_rudder_right`) | `[0, 0, 1]` | `0.0 .. -0.3840 rad` (`0 .. 22°` fwd tilt) | Spring-return `0.0` | `controls.brake_right` | `f64 [0.0, 1.0]` |
| `pedal_copilot_left` | `[1.06, -0.21, +0.19]` | `pedal` (linked follower) | `[1, 0, 0]` | `-0.075 .. +0.075 m` (`linked_scale = -1.0` of right pedal) | Single inversion via `linked_scale = -1.0` | `controls.rudder` | `f64 [-1.0, 1.0]` |
| `pedal_copilot_right` | `[1.06, -0.21, +0.35]` | `pedal` (linked follower) | `[1, 0, 0]` | `-0.075 .. +0.075 m` (`linked_scale = +1.0` of right pedal) | Linked to `pedal_rudder_right` | `controls.rudder` | `f64 [-1.0, 1.0]` |
| `wheel_elevator_trim` | `[0.84, -0.06, -0.04]` | `rotary_continuous` (wheel) | `[0, 0, 1]` | `-21.9911 .. +21.9911 rad` (`±3.5` turns) | Continuous (`0.0` = takeoff mark) | `controls.trim` | `f64 [-1.0, 1.0]` |
| `lever_flaps` | `[0.94, 0.07, +0.13]` | `lever` (continuous + detents) | `[0, 0, 1]` | `0.0 .. +0.6283 rad` (`0 .. 36°` down) | M1 parity detents: `[0.0, 0.3333333333333333, 1.0]` (`0°, 10°, 30°`); `20°` (`0.6666666666666666`) is an explicit M3 optional gate | `controls.flaps` | `f64 [0.0, 1.0]` |
| `handle_parking_brake` | `[0.93, 0.03, -0.18]` | `push_pull` (pull & twist `90°`) | `[-1, 0, 0]` | `0.0 .. +0.045 m` | 2 detents: `false` (in), `true` (out); M3 bool outside the 8 M1 `Controls` fields | `sim_system` / `brakes.parking` | `bool` |

### 2.2 Powerplant, Mixture, Ignition & Pitot-Static Backup

| glTF Node Name | Position `[x, y, z]` (m) | Motion Type | Axis (Model) | Physical Travel | Detents / Return | Domain & Target Channel | Type & Range |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `plunger_throttle` | `[0.94, 0.07, -0.03]` | `push_pull` | `[1, 0, 0]` | `-0.075 .. 0.0 m` (`-0.075` out = `0.0` idle; `0.0` in = `1.0` full) | Continuous | `controls.throttle` | `f64 [0.0, 1.0]` |
| `collar_throttle_friction` | `[0.96, 0.07, -0.03]` | `rotary_continuous` | `[1, 0, 0]` | `0.0 .. +4.7124 rad` (`0 .. 270°`) | Continuous | `visual_only` / `cabin.throttle_friction` | `f64 [0.0, 1.0]` |
| `plunger_mixture` | `[0.94, 0.07, +0.05]` | `vernier` (push-pull + scroll fine twist) | `[1, 0, 0]` | `-0.075 .. 0.0 m` (`-0.075` out = `0.0` idle cut-off; `0.0` in = `1.0` full rich) | Coarse drag + `0.005`/tick wheel | `sim_system` / `engine.mixture` | `f64 [0.0, 1.0]` |
| `switch_ignition_key` | `[0.97, 0.08, -0.46]` | `rotary_detent` (5-pos key) | `[-1, 0, 0]` | `0.0, 0.5236, 1.0472, 1.5708, 2.1817 rad` (`0°, 30°, 60°, 90°, 125°`) | `["off", "right", "left", "both", "start"]`; `"start"` spring-returns to `"both"` | `sim_system` / `engine.magnetos` | `enum` |
| `pull_alt_static` | `[0.95, 0.04, -0.12]` | `push_pull` | `[-1, 0, 0]` | `0.0 .. +0.028 m` | 2 detents: `false` (normal), `true` (cabin static) | `sim_system` / `pitot_static.alt_static` | `bool` |

### 2.3 Fuel System Controls

| glTF Node Name | Position `[x, y, z]` (m) | Motion Type | Axis (Model) | Physical Travel | Detents / Return | Domain & Target Channel | Type & Range |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `selector_fuel_tank` | `[0.66, -0.27, 0.00]` | `rotary_detent` (3-pos pointer) | `[0, 1, 0]` | `-1.5708, 0.0, +1.5708 rad` (`-90°, 0°, +90°`) | 3 detents: `["left", "both", "right"]` | `sim_system` / `fuel.selector` | `enum` |
| `pull_fuel_shutoff` | `[0.84, -0.16, +0.03]` | `push_pull` (red T-handle) | `[-1, 0, 0]` | `0.0 .. +0.040 m` (`0.0 m` in = `true`/on; `+0.040 m` out = `false`/shutoff) | 2 detents (`true` default, guarded pull) | `sim_system` / `fuel.shutoff` | `bool` |
| `rocker_fuel_pump` | `[0.97, 0.09, -0.37]` | `rocker` (2-pos) | `[0, 0, 1]` | `-0.2443 .. +0.2443 rad` (`±14°`) | 2 detents: `false` (off), `true` (on) | `sim_system` / `fuel.aux_pump` | `bool` |

### 2.4 Electrical Master, Exterior Lights, Dimmers & Circuit Breakers

| glTF Node Name | Position `[x, y, z]` (m) | Motion Type | Axis (Model) | Physical Travel | Detents / Return | Domain & Target Channel | Type & Range |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `rocker_master_alt` | `[0.97, 0.09, -0.425]` | `rocker` (left split red) | `[0, 0, 1]` | `-0.2443 .. +0.2443 rad` (`±14°`) | 2 detents (`false` / `true`) | `sim_system` / `elec.master_alt` | `bool` |
| `rocker_master_bat` | `[0.97, 0.09, -0.408]` | `rocker` (right split red) | `[0, 0, 1]` | `-0.2443 .. +0.2443 rad` (`±14°`) | 2 detents (`false` / `true`) | `sim_system` / `elec.master_bat` | `bool` |
| `rocker_avionics_master` | `[0.97, 0.09, -0.215]` | `rocker` (white) | `[0, 0, 1]` | `-0.2443 .. +0.2443 rad` (`±14°`) | 2 detents (`false` / `true`) | `sim_system` / `elec.avionics_master` | `bool` |
| `rocker_light_beacon` | `[0.97, 0.09, -0.345]` | `rocker` | `[0, 0, 1]` | `-0.2443 .. +0.2443 rad` | 2 detents | `sim_system` / `lights.beacon` | `bool` |
| `rocker_light_landing` | `[0.97, 0.09, -0.325]` | `rocker` | `[0, 0, 1]` | `-0.2443 .. +0.2443 rad` | 2 detents | `sim_system` / `lights.landing` | `bool` |
| `rocker_light_taxi` | `[0.97, 0.09, -0.305]` | `rocker` | `[0, 0, 1]` | `-0.2443 .. +0.2443 rad` | 2 detents | `sim_system` / `lights.taxi` | `bool` |
| `rocker_light_nav` | `[0.97, 0.09, -0.285]` | `rocker` | `[0, 0, 1]` | `-0.2443 .. +0.2443 rad` | 2 detents | `sim_system` / `lights.nav` | `bool` |
| `rocker_light_strobe` | `[0.97, 0.09, -0.265]` | `rocker` | `[0, 0, 1]` | `-0.2443 .. +0.2443 rad` | 2 detents | `sim_system` / `lights.strobe` | `bool` |
| `rocker_pitot_heat` | `[0.97, 0.09, -0.245]` | `rocker` | `[0, 0, 1]` | `-0.2443 .. +0.2443 rad` | 2 detents | `sim_system` / `elec.pitot_heat` | `bool` |
| `knob_dimmer_panel` | `[0.97, 0.09, -0.185]` | `rotary_continuous` | `[-1, 0, 0]` | `0.0 .. +4.7124 rad` (`0 .. 270°`) | Continuous | `sim_system` / `lights.panel_dimmer` | `f64 [0.0, 1.0]` |
| `knob_dimmer_glareshield` | `[0.97, 0.09, -0.165]` | `rotary_continuous` | `[-1, 0, 0]` | `0.0 .. +4.7124 rad` | Continuous | `sim_system` / `lights.glareshield_dimmer` | `f64 [0.0, 1.0]` |
| `knob_dimmer_radios` | `[0.97, 0.09, -0.145]` | `rotary_continuous` | `[-1, 0, 0]` | `0.0 .. +4.7124 rad` | Continuous | `sim_system` / `lights.radio_dimmer` | `f64 [0.0, 1.0]` |
| `knob_dimmer_pedestal` | `[0.97, 0.09, -0.125]` | `rotary_continuous` | `[-1, 0, 0]` | `0.0 .. +4.7124 rad` | Continuous | `sim_system` / `lights.pedestal_dimmer` | `f64 [0.0, 1.0]` |
| `cb_alt_field` (`5 A`) | `[0.97, 0.048, -0.440]` | `breaker` (push-pull) | `[-1, 0, 0]` | `0.0 m` (`true`/closed) .. `+0.007 m` (`false`/open) | 2 detents (`true` default) | `sim_system` / `elec.breaker.alt_field` | `bool` |
| `cb_warn_annun` (`5 A`) | `[0.97, 0.048, -0.418]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.warn_annun` | `bool` |
| `cb_fuel_pump` (`5 A`) | `[0.97, 0.048, -0.396]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.fuel_pump` | `bool` |
| `cb_beacon_lt` (`5 A`) | `[0.97, 0.048, -0.374]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.beacon_strobe` | `bool` |
| `cb_land_lt` (`10 A`) | `[0.97, 0.048, -0.352]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.ldg_light` | `bool` |
| `cb_nav_lt` (`5 A`) | `[0.97, 0.048, -0.330]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.nav_lights` | `bool` |
| `cb_inst_lt` (`5 A`) | `[0.97, 0.048, -0.308]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.inst_lights` | `bool` |
| `cb_pitot_ht` (`10 A`) | `[0.97, 0.048, -0.286]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.pitot_heat` | `bool` |
| `cb_flaps` (`15 A`) | `[0.97, 0.048, -0.264]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.flaps` | `bool` |
| `cb_turn_coord` (`5 A`) | `[0.97, 0.048, -0.242]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.turn_coord` | `bool` |
| `cb_avionics_bus` (`15 A`) | `[0.97, 0.048, -0.220]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.avionics` | `bool` |
| `cb_nav_com1` (`10 A`) | `[0.97, 0.048, -0.198]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.nav_com1` | `bool` |
| `cb_xpdr` (`5 A`) | `[0.97, 0.048, -0.176]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.xpdr` | `bool` |
| `cb_autopilot` (`5 A`) | `[0.97, 0.048, -0.154]` | `breaker` | `[-1, 0, 0]` | `0.0 .. +0.007 m` | 2 detents | `sim_system` / `elec.breaker.autopilot` | `bool` |

### 2.5 Flight & Engine Instrument Bezel Controls

| glTF Node Name | Position `[x, y, z]` (m) | Motion Type | Axis (Model) | Physical Travel | Detents / Step | Domain & Target Channel | Type & Units |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `knob_altimeter_baro` | `[0.96, 0.365, -0.185]` | `rotary_continuous` (Kollsman) | `[-1, 0, 0]` | `0.0 .. +18.8496 rad` (3 turns) | `0.25 hPa` / scroll tick | `avionics` / `inst.altimeter_qnh_hpa` | `f64 [948.0, 1050.0] hPa` |
| `knob_attitude_bars` | `[0.96, 0.362, -0.270]` | `rotary_continuous` | `[-1, 0, 0]` | `-1.5708 .. +1.5708 rad` (`±90°`) | Continuous | `avionics` / `inst.attitude_ref_offset` | `f64 [-1.0, 1.0]` |
| `knob_dg_cage` | `[0.96, 0.225, -0.305]` | `push_pull` | `[1, 0, 0]` | `0.0 .. +0.005 m` | Push-in cages card | `avionics` / `inst.dg_caged` | `bool` |
| `knob_dg_sync` | `[0.96, 0.225, -0.305]` | `rotary_encoder` (endless) | `[-1, 0, 0]` | Endless (`2π rad` / turn) | `0.01745329 rad` (`1°`) / tick | `avionics` / `inst.dg_drift_corr_rad` | `f64 [-π, π) rad` |
| `knob_dg_heading_bug` | `[0.96, 0.225, -0.235]` | `rotary_encoder` (endless) | `[-1, 0, 0]` | Endless (`2π rad` / turn) | `1.0 deg` / tick (wraps `360.0`) | `autopilot` / `autopilot.heading` | `f64 [0.0, 360.0) deg` |
| `knob_cdi1_obs` | `[0.96, 0.365, -0.065]` | `rotary_encoder` (endless) | `[-1, 0, 0]` | Endless (`2π rad` / turn) | `1.0 deg` / tick (wraps `360.0`) | `avionics` / `nav.obs1_course_deg` | `f64 [0.0, 360.0) deg` |
| `knob_egt_ref` | `[0.96, 0.235, -0.495]` | `rotary_continuous` | `[-1, 0, 0]` | `0.0 .. +4.1888 rad` (`0 .. 240°`) | Continuous peak-EGT bug | `avionics` / `inst.egt_ref_bug` | `f64 [0.0, 1.0]` |
| `sw_annun_test_dim` | `[0.97, 0.465, -0.150]` | `toggle` (3-pos) | `[0, 0, 1]` | `-0.35, 0.0, +0.35 rad` | `["dim", "brt", "test"]`, spring `"test" -> "brt"` | `avionics` / `inst.annun_mode` | `enum` |
| `btn_clock_upper` | `[0.96, 0.450, -0.470]` | `momentary` | `[1, 0, 0]` | `0.0 .. +0.002 m` | Cycles OAT (`°C`/`°F`) / Bus `V` | `avionics` / `inst.clock_top_select` | `impulse` |
| `btn_clock_lower` | `[0.96, 0.415, -0.470]` | `momentary` | `[1, 0, 0]` | `0.0 .. +0.002 m` | Cycles `UTC / LT / FT / ET` | `avionics` / `inst.clock_mode_cycle` | `impulse` |
| `sw_elt_remote` | `[0.97, 0.430, +0.440]` | `toggle` (guarded 2-pos) | `[0, 0, 1]` | `0.0 .. +0.4363 rad` (`25°`) | `["arm", "on"]` | `avionics` / `avionics.elt_on` | `bool` |

### 2.6 Center Radio Stack, Moving-Map GPS, Transponder & Autopilot Head

| glTF Node Name | Position `[x, y, z]` (m) | Motion Type | Axis (Model) | Physical Travel | Step / Detents | Domain & Target Channel | Type & Units |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `btn_audio_com1` | `[0.96, 0.455, +0.045]` | `toggle` (pushbutton) | `[1, 0, 0]` | `0.0 .. +0.002 m` | Latched | `avionics` / `avionics.audio_com1` | `bool` |
| `btn_audio_nav1` | `[0.96, 0.455, +0.085]` | `toggle` (pushbutton) | `[1, 0, 0]` | `0.0 .. +0.002 m` | Ident audio monitor | `avionics` / `avionics.audio_nav1_id` | `bool` |
| `btn_audio_mkr` | `[0.96, 0.455, +0.125]` | `toggle` (pushbutton) | `[1, 0, 0]` | `0.0 .. +0.002 m` | Marker beacon audio | `avionics` / `avionics.audio_mkr` | `bool` |
| `knob_com1_vol` | `[0.96, 0.405, +0.035]` | `rotary_continuous` | `[-1, 0, 0]` | `0.0 .. +4.7124 rad` | `0.0` clicks COM1 off | `avionics` / `avionics.com1_volume` | `f64 [0.0, 1.0]` |
| `knob_com1_mhz` | `[0.96, 0.340, +0.038]` | `rotary_encoder` (outer) | `[-1, 0, 0]` | Endless | `input_mode = "freq_mhz"`: wraps whole MHz `118..=136` without altering `.kHz` fraction (`carry = false`) | `avionics` / `avionics.com1_stby_khz` | `u32 (kHz)` |
| `knob_com1_khz` | `[0.95, 0.340, +0.038]` | `rotary_encoder` (inner) | `[-1, 0, 0]` | Endless | `input_mode = "freq_khz"`: wraps `.000..=.975` in `25 kHz` steps within current MHz (`carry = false`, 25-kHz US VHF only) | `avionics` / `avionics.com1_stby_khz` | `u32 (kHz)` |
| `btn_com1_flip` | `[0.96, 0.395, +0.062]` | `momentary` | `[1, 0, 0]` | `0.0 .. +0.002 m` | Swaps COM1 active/standby | `avionics` / `avionics.com1_swap` | `impulse` |
| `knob_nav1_mhz` | `[0.96, 0.315, +0.038]` | `rotary_encoder` (lower outer) | `[-1, 0, 0]` | Endless | `input_mode = "freq_mhz"`: wraps whole MHz `108..=117` without altering `.kHz` fraction (`carry = false`) | `avionics` / `avionics.nav1_stby_khz` | `u32 (kHz)` |
| `knob_nav1_khz` | `[0.95, 0.315, +0.038]` | `rotary_encoder` (lower inner) | `[-1, 0, 0]` | Endless | `input_mode = "freq_khz"`: wraps `.000..=.950` in `50 kHz` steps within current MHz (`carry = false`) | `avionics` / `avionics.nav1_stby_khz` | `u32 (kHz)` |
| `btn_nav1_flip` | `[0.96, 0.365, +0.062]` | `momentary` | `[1, 0, 0]` | `0.0 .. +0.002 m` | Swaps NAV1 active/standby | `avionics` / `avionics.nav1_swap` | `impulse` |
| `btn_gps_cdi` | `[0.96, 0.305, +0.085]` | `momentary` | `[1, 0, 0]` | `0.0 .. +0.002 m` | Toggles `["gps", "vloc"]` | `avionics` / `nav.cdi_source` | `enum` |
| `btn_gps_direct` | `[0.96, 0.355, +0.185]` | `momentary` | `[1, 0, 0]` | `0.0 .. +0.002 m` | Opens Direct-To waypoint | `avionics` / `avionics.gps_direct_to` | `impulse` |
| `btn_gps_fpl` | `[0.96, 0.330, +0.185]` | `momentary` | `[1, 0, 0]` | `0.0 .. +0.002 m` | Toggles flight-plan page | `avionics` / `avionics.gps_fpl_page` | `impulse` |
| `knob_gps_range` | `[0.96, 0.310, +0.185]` | `rotary_detent` (5-pos) | `[-1, 0, 0]` | `-1.0472 .. +1.0472 rad` | `[2, 5, 10, 20, 40]` nm | `avionics` / `avionics.map_range_nm` | `u32` |
| `knob_xpdr_mode` | `[0.96, 0.250, +0.038]` | `rotary_detent` (4-pos) | `[-1, 0, 0]` | `0.0, 0.5236, 1.0472, 1.5708 rad` | `["off", "stby", "on", "alt"]` | `avionics` / `avionics.xpdr_mode` | `enum` |
| `btn_xpdr_ident` | `[0.96, 0.258, +0.064]` | `momentary` | `[1, 0, 0]` | `0.0 .. +0.002 m` | 18 s IDENT pulse | `avionics` / `avionics.xpdr_ident` | `bool` |
| `btn_xpdr_vfr` | `[0.96, 0.258, +0.182]` | `momentary` | `[1, 0, 0]` | `0.0 .. +0.002 m` | Sets squawk `1200` | `avionics` / `avionics.xpdr_vfr` | `impulse` |
| `knob_xpdr_code_outer` | `[0.96, 0.242, +0.162]` | `rotary_encoder` | `[-1, 0, 0]` | Endless | Cycles active octal digit `0..3` (MSB `0` to LSB `3`) | `avionics` / `avionics.xpdr_cursor` | `u8 [0, 3]` |
| `knob_xpdr_code_inner` | `[0.95, 0.242, +0.162]` | `rotary_encoder` | `[-1, 0, 0]` | Endless | `input_mode = "octal_digit"` (`cursor_channel = "avionics.xpdr_cursor"`, `radix = 8`, `carry = false`): wraps selected octal digit `0..7` in place | `avionics` / `avionics.xpdr_code` | `u16 (octal)` |
| `btn_ap_engage` | `[0.96, 0.175, +0.036]` | `momentary` (toggle action) | `[1, 0, 0]` | `0.0 .. +0.002 m` | Toggles AP master | `autopilot` / `autopilot.enabled` | `bool` |
| `btn_ap_hdg` | `[0.96, 0.175, +0.062]` | `momentary` (toggle action) | `[1, 0, 0]` | `0.0 .. +0.002 m` | Toggles heading hold | `autopilot` / `autopilot.heading_hold` | `bool` |
| `btn_ap_alt` | `[0.96, 0.175, +0.088]` | `momentary` (mode action) | `[1, 0, 0]` | `0.0 .. +0.002 m` | Toggles `"altitude"` vs `"off"` | `autopilot` / `autopilot.vertical_mode` | `enum` |
| `btn_ap_vs` | `[0.96, 0.175, +0.114]` | `momentary` (mode action) | `[1, 0, 0]` | `0.0 .. +0.002 m` | Toggles `"verticalSpeed"` vs `"off"` | `autopilot` / `autopilot.vertical_mode` | `enum` |
| `btn_ap_spd` | `[0.96, 0.175, +0.140]` | `momentary` (toggle action) | `[1, 0, 0]` | `0.0 .. +0.002 m` | Toggles speed-hold assist | `autopilot` / `autopilot.throttle_hold` | `bool` |
| `btn_ap_up` | `[0.96, 0.184, +0.166]` | `momentary` | `[1, 0, 0]` | `0.0 .. +0.002 m` | `+0.508 m/s` (`+100 fpm`) VS | `autopilot` / `autopilot.vertical_speed` | `f64 [-5.0, 5.0] m/s` |
| `btn_ap_dn` | `[0.96, 0.166, +0.166]` | `momentary` | `[1, 0, 0]` | `0.0 .. +0.002 m` | `-0.508 m/s` (`-100 fpm`) VS | `autopilot` / `autopilot.vertical_speed` | `f64 [-5.0, 5.0] m/s` |
| `knob_ap_alt_sel` | `[0.96, 0.175, +0.188]` | `rotary_encoder` | `[-1, 0, 0]` | Endless | `±30.48 m` (`±100 ft`) / tick | `autopilot` / `autopilot.altitude` | `f64 [0.0, 6096.0] m` |

### 2.7 Cabin & Environmental Controls (`visual_only`)

| glTF Node Name | Position `[x, y, z]` (m) | Motion Type | Axis (Model) | Physical Travel | Domain & Target Channel | Type & Range |
| --- | --- | --- | --- | --- | --- | --- |
| `pull_cabin_heat` | `[0.95, 0.05, +0.25]` | `push_pull` | `[-1, 0, 0]` | `0.0 .. +0.045 m` | `visual_only` / `cabin.heat` | `f64 [0.0, 1.0]` |
| `pull_cabin_air` | `[0.95, 0.05, +0.31]` | `push_pull` | `[-1, 0, 0]` | `0.0 .. +0.045 m` | `visual_only` / `cabin.air` | `f64 [0.0, 1.0]` |
| `lever_defrost` | `[0.95, 0.05, +0.19]` | `lever` (linear slide) | `[0, 0, 1]` | `-0.025 .. +0.025 m` | `visual_only` / `cabin.defrost` | `f64 [0.0, 1.0]` |
| `handle_door_left` | `[0.22, 0.18, -0.54]` | `lever` (rotate) | `[0, 0, 1]` | `0.0 .. +1.2217 rad` (`70°`) | `visual_only` / `cabin.door_left` | `f64 [0.0, 1.0]` |
| `handle_door_right` | `[0.22, 0.18, +0.54]` | `lever` (rotate) | `[0, 0, 1]` | `0.0 .. +1.2217 rad` (`70°`) | `visual_only` / `cabin.door_right` | `f64 [0.0, 1.0]` |
| `visor_left` | `[0.36, 0.96, -0.26]` | `lever` (hinged rotate) | `[0, 0, 1]` | `0.0 .. +1.9199 rad` (`110°`) | `visual_only` / `cabin.visor_left` | `f64 [0.0, 1.0]` |
| `visor_right` | `[0.36, 0.96, +0.26]` | `lever` (hinged rotate) | `[0, 0, 1]` | `0.0 .. +1.9199 rad` (`110°`) | `visual_only` / `cabin.visor_right` | `f64 [0.0, 1.0]` |
| `vent_air_left` | `[0.58, 0.90, -0.49]` | `push_pull` | `[0, 0, 1]` | `0.0 .. +0.025 m` | `visual_only` / `cabin.vent_left` | `f64 [0.0, 1.0]` |
| `vent_air_right` | `[0.58, 0.90, +0.49]` | `push_pull` | `[0, 0, -1]` | `0.0 .. +0.025 m` | `visual_only` / `cabin.vent_right` | `f64 [0.0, 1.0]` |

---

## 3. Complete Cockpit Instrument & Annunciator Inventory

Dial faces are authored in `B612` vector geometry (`vfs-avionics` via `vello`) or 3D bezel needles driven by `SensorFrame` and M3 `SystemsTelemetry`. All incoming simulation telemetry is strictly SI.

### 3.1 Flight Six-Pack, Navigation & Standby Instruments

| Instrument | Center `[x, y, z]` (m) | Bezel Size | Driven Nodes / Atlas Surface | Scale & Arc Markings | Lag / Error Model | SI Telemetry Inputs |
| --- | --- | --- | --- | --- | --- | --- |
| **Airspeed Indicator (ASI)** | `[0.97, 0.40, -0.39]` | `79.4 mm` (`3.125 in`) | `needle_asi` | `40..200 KIAS`; white flap arc `48..85`, green `53..129`, yellow `129..163`, red radial `163 KIAS` | Pitot blockage freeze / static leak bias when `pitot_static` degraded | `SensorFrame::ias` (`m/s`), `pitot_static.*` |
| **Attitude Indicator (AI)** | `[0.97, 0.40, -0.27]` | `79.4 mm` | `ai_pitch_card`, `ai_roll_ring`, `ai_ref_bars` | `±10°, ±20°, ±30°` pitch; `10°, 20°, 30°, 60°` bank ticks | Vacuum-driven gyro spin-up/precession/tumble below `11.8 kPa` (`3.5 inHg`) | `SensorFrame::roll`, `pitch` (`rad`), `telemetry.vacuum_pa` (`Pa`) |
| **Encoding Altimeter** | `[0.97, 0.40, -0.15]` | `79.4 mm` | `needle_alt_100`, `needle_alt_1k`, `needle_alt_10k`, `drum_kollsman` | `0..35 000 ft`; dual `inHg` (`28.0..31.0`) / `hPa` (`948..1050`) window; `<10 000 ft` striped flag | Static-port / cabin `alt_static` Venturi pressure drop (`~15 m` high reading on `alt_static`) | `SensorFrame::pressure_altitude` (`m`), `inst.altimeter_qnh_hpa` (`hPa`) |
| **Turn Coordinator (TC)** | `[0.97, 0.26, -0.39]` | `79.4 mm` | `tc_airplane`, `tc_slip_ball`, `tc_off_flag` | `L / R` 2-min standard-rate marks (`±0.05236 rad/s`); inclinometer race | DC electric gyro (`bus_volts >= 10.5 V` & `cb_turn_coord`); 1st-order `0.35 s` lag | `SensorFrame::yaw_rate`, `roll_rate` (`rad/s`), `slip` (`rad`), `telemetry.bus_volts` (`V`) |
| **Directional Gyro (DG)** | `[0.97, 0.26, -0.27]` | `79.4 mm` | `dg_compass_card`, `dg_heading_bug` | `0°..360°` (`5°` ticks, `30°` numerals), orange heading bug | Vacuum gyro drift (`~3° / 15 min` normal; rapid drift when vacuum low); caged via `knob_dg_cage` | `SensorFrame::heading` (`deg`), `inst.dg_drift_corr_rad` (`rad`), `autopilot.heading` (`deg`) |
| **Vertical Speed Indicator (VSI)** | `[0.97, 0.26, -0.15]` | `79.4 mm` | `needle_vsi` | `-2 000 .. +2 000 fpm` (`100 fpm` minor, `500 fpm` major) | Calibrated capillary diffuser lag (`τ = 1.8 s` 1st-order filter) | `SensorFrame::vertical_speed` (`m/s`) |
| **VOR / LOC / GS CDI 1** | `[0.97, 0.40, -0.03]` | `79.4 mm` | `cdi1_obs_ring`, `cdi1_lat_needle`, `cdi1_gs_needle`, `cdi1_flags` | `±10°` VOR (`2°`/dot), `±2.5°` LOC, `±0.7°` GS; `TO / FROM / NAV / GS` flags | Requires `avionics_bus_live` & valid `NAV1` / `GPS` signal | `nav.obs1_course_deg` (`deg`), `avionics.nav1_*`, `SensorFrame::location` |
| **Recording Tachometer** | `[0.97, 0.26, -0.03]` | `79.4 mm` | `needle_rpm`, `drum_hobbs` | `0..3 500 RPM`; green `2 100..2 500` (cruise), red radial `2 700 RPM`; 5-digit hours drum | Mechanical eddy-current damping (`τ = 0.15 s`); hours advance proportional to `rpm / 2566` | `SensorFrame::rpm` (`rev/min`), `telemetry.hobbs_seconds` (`s`) |
| **Wet Magnetic Compass** | `[0.86, 0.57, 0.00]` | `58.0 mm` | `compass_float_card` | `360°` floating card inside kerosene-filled housing + deviation card | Dip angle acceleration error (`ANDS`) & northerly turning error (`UNOS`) + fluid damping (`ζ = 0.45`) | `SensorFrame::heading` (`deg`), `pitch`, `roll`, `load_factor`, `SensorFrame::location` |
| **Clock / OAT / Voltmeter** | `[0.97, 0.43, -0.47]` | `57.2 mm` (`2.25 in`) | `vello` LCD sub-region | Upper line: `24.2 V` or `11 °C` / `52 °F`; lower line: `UTC`, `LT`, `FT`, `ET` | Powered by battery hot bus / `cb_warn_annun` | `SensorFrame::utc` (`ms`), `telemetry.oat_k` (`K`), `telemetry.bus_volts` (`V`) |

### 3.2 Engine & Systems Gauge Cluster (`57.2 mm` / `2.25 in` Dual Dials, Pilot Left Sub-Cluster)

| Instrument | Center `[x, y, z]` (m) | Driven Needles | Dial Scales (Converted in `vfs-avionics` Only) | SI Telemetry Inputs (`vfs-sim`) |
| --- | --- | --- | --- | --- |
| **Left / Right Fuel Quantity** | `[0.97, 0.34, -0.48]` | `needle_fuel_l`, `needle_fuel_r` | `0 .. 26.5 US gal` per side (`E, 5, 10, 15, 20, F=26`), red radial at `E` (`0` usable) | `telemetry.fuel_left_kg`, `telemetry.fuel_right_kg` (`kg`, `0.0 .. 72.121 kg` usable) |
| **EGT / Fuel Flow (Fuel-Injected)** | `[0.97, 0.27, -0.48]` | `needle_egt`, `needle_ff`, `needle_egt_ref` | Left scale: `1 250 .. 1 650 °F` (`25 °F` divisions); Right scale: `0 .. 19 GPH` (green `0..11.5 GPH`) | `telemetry.egt_k` (`K`), `SensorFrame::fuel_flow` (`kg/s`, `1 GPH = 7.55987e-4 kg/s`) |
| **Oil Temp / Oil Pressure** | `[0.97, 0.20, -0.48]` | `needle_oil_temp`, `needle_oil_press` | Left: `75 .. 245 °F` (green `100..245 °F`, red `245 °F`); Right: `0 .. 115 psi` (green `50..90`, red `20` & `115`) | `telemetry.oil_temp_k` (`K`), `telemetry.oil_pressure_pa` (`Pa`, `1 psi = 6894.757 Pa`) |
| **Vacuum Suction / Ammeter** | `[0.97, 0.14, -0.48]` | `needle_vac`, `needle_amps` | Left: `3 .. 7 inHg` (green `4.5..5.5 inHg`); Right: `-60 .. +60 A` (`0` center charge/discharge) | `telemetry.vacuum_pa` (`Pa`, `1 inHg = 3386.389 Pa`), `telemetry.ammeter_amps` (`A`) |

### 3.3 Annunciator Panel & Mechanical Position Indicators

| Element | Position `[x, y, z]` (m) | Visual Representation | Driving Telemetry / State |
| --- | --- | --- | --- |
| **Glareshield Annunciator Window** | `[0.97, 0.465, -0.27]` | `vello` backlit legend cells: `LOW FUEL L` (amber), `LOW FUEL R` (amber), `OIL PRESS` (red), `LOW VAC` (amber), `VOLTS` (red) | `telemetry.{low_fuel_left, low_fuel_right, low_oil_press, low_vacuum, low_volts}: bool` (overridden all-on when `inst.annun_mode == "test"`) |
| **`ALT AIR` Magnetic Indicator** | `[0.97, 0.465, -0.10]` | Mechanical red/white drum shutter | `telemetry.alt_air_open: bool` (trips open automatically on intake filter icing/blockage) |
| **Flap Position Pointer** | `[0.95, 0.07, +0.11]` | `indicator_flaps` vertical slot pointer next to `0° / 10° / 20° / 30°` placard | `SimulationState::surfaces[3]` (`rad`, `0.0 .. 0.523599 rad`) |
| **Elevator Trim Pointer** | `[0.85, -0.05, -0.03]` | `indicator_trim` linear index tab beside `NOSE DN / TAKEOFF / NOSE UP` slot | `Controls::trim` (`[-1.0, 1.0]`, corresponding to `±8°` tab travel) |
| **Acoustic Stall Warning Horn** | Wing leading-edge reed -> cabin audio | `vfs-audio` pneumatic reed tone (`5..10 kt` above stall in all flap configs, POH p. 4-30) | `telemetry.stall_horn_active: bool` (M1 fallback: `SensorFrame::stall > 0.02`) |

### 3.4 Proposed M3 `SystemsTelemetry` Contract Summary (For `vfs-sim` <-> `vfs-avionics` Coordination)

To keep `SensorFrame` parity-clean in M1 while preparing M3 systems, `vfs-avionics` expects the following SI channels once M3 systems land:

```rust
pub struct SystemsTelemetry {
    pub fuel_left_kg: f64,        // 0.0 ..= 72.121 usable kg (unusable 4.082 kg excluded or reported separately)
    pub fuel_right_kg: f64,       // 0.0 ..= 72.121 usable kg
    pub oil_temp_k: f64,          // K (normal operating 311.0 .. 391.5 K = 100 .. 245 F)
    pub oil_pressure_pa: f64,     // Pa (normal green arc 344_738 .. 620_528 Pa = 50 .. 90 psi)
    pub egt_k: f64,               // K (typical peak ~1089 K = 1500 F)
    pub cht_k: f64,               // K (redline 533.15 K = 500 F)
    pub oat_k: f64,               // K (from atmosphere.temperature)
    pub vacuum_pa: f64,           // Pa (normal green arc 15_239 .. 18_625 Pa = 4.5 .. 5.5 inHg)
    pub bus_volts: f64,           // V (28.0 V alternator charging, 24.0 V battery nominal)
    pub ammeter_amps: f64,        // A (battery charge/discharge current)
    pub hobbs_seconds: f64,       // s (accumulated engine time)
    pub avionics_bus_live: bool,  // master + avionics_master + cb_avionics_bus && bus_volts >= 10.5
    pub alt_air_open: bool,       // automatic alternate induction air door status
    pub low_fuel_left: bool,      // < ~5 US gal (13.6 kg) sustained
    pub low_fuel_right: bool,     // < ~5 US gal (13.6 kg) sustained
    pub low_oil_press: bool,      // < 137_895 Pa (20 psi)
    pub low_vacuum: bool,         // < 11_852 Pa (3.5 inHg)
    pub low_volts: bool,          // < 24.5 V
    pub stall_horn_active: bool,  // pneumatic reed active 5..10 kt above stall
}
```

---

## 4. Interaction-Map TOML Schema Specification

`tools/vfs-bake` compiles `assets-src/aircraft/<id>/interaction_map.toml` alongside `<id>_cockpit.glb`, verifying at bake time that every `[nodes.<node_name>]` table matches an existing glTF node with identity rest rotation `[0, 0, 0, 1]` and that no channel name or unit is unmapped.

### 4.1 Top-Level Metadata

```toml
schema_version = 1
aircraft_id = "vfs-trainer-180"
coordinate_space = "vfs-model-yup" # +X fwd, +Y up, +Z right (metres, radians)
```

### 4.2 Node Entry Table: `[nodes.<gltf_node_name>]`

Every interactive cockpit control is keyed by its exact glTF node name under `[nodes.<gltf_node_name>]`:

| Field | Required | Allowed Values / Type | Semantics |
| --- | --- | --- | --- |
| `label` | Yes | `String` (sentence case) | Human-readable tooltip title shown by `vfs-ui` on hover (if tooltips enabled) |
| `zone` | Yes | `"flight"`, `"engine"`, `"fuel"`, `"electrical"`, `"lighting"`, `"breakers"`, `"instruments"`, `"avionics"`, `"autopilot"`, `"cabin"` | Logical grouping for control binding UI and checklist highlighting |
| `domain` | Yes | `"controls"`, `"autopilot"`, `"sim_system"`, `"avionics"`, `"visual_only"` | Explicit destination subsystem; prevents hiding physics in animation state |
| `channel` | Yes | `String` (e.g., `"engine.mixture"`, `"controls.flaps"`) | Target state field within `domain` |
| `value_type` | Yes | `"f64"`, `"bool"`, `"enum"`, `"u32"`, `"u16"`, `"u8"`, `"impulse"` | Typed payload written to `channel` |
| `unit` | Yes | `"norm"`, `"rad"`, `"m"`, `"m/s"`, `"hPa"`, `"deg"`, `"kHz"`, `"nm"`, `"octal"`, `"bool"`, `"enum"`, `"impulse"` | Unit of the channel value (`"sim_system"` restricts numeric units to `"norm"` or SI) |
| `motion` | Yes | `"rotate"`, `"translate"`, `"none"` | Local glTF node transform driven by the control (`"none"` for flush membrane buttons) |
| `axis` | If `motion != "none"` | `[f64; 3]` unit vector in Model space | Local rotation axis (right-hand rule, `rad`) or translation unit vector (`m`) |
| `travel` | If `motion != "none"` | `[f64; 2]` (`[min, max]` in `rad` or `m`) | Physical node displacement corresponding to `range` endpoints (for continuous controls) |
| `range` | For numeric types | `[f64; 2]` (`[min, max]`) | Minimum and maximum channel values |
| `default` | Yes (except `"impulse"`) | Matching `value_type` | Cold-and-dark or standard initial value |
| `wrap` | Optional (`false`) | `bool` | For endless rotary encoders (`360.0 -> 0.0` or `2π -> 0.0`) |
| `step` | Optional | `f64` | Discrete increment per mouse-wheel tick or button click |
| `fine_step` | Optional | `f64` | Fine vernier / inner-ring increment (e.g., `0.005` on `plunger_mixture` scroll wheel) |
| `detents` | Optional | `Array` of `f64` or `String` | Snap values for gated levers, rotary switches, or enum states |
| `detent_angles` | For `"enum"` / uneven gates | `Array` of `f64` (`rad` or `m`) | Exact physical pose per entry in `detents` (must have equal length) |
| `spring_from` | Optional | Matching `value_type` (or array) | State(s) from which release triggers `spring_return` (e.g., `"start"` on ignition, `"test"` on annunciator). When omitted alongside `spring_return`, release always returns to `spring_return` |
| `spring_return` | Optional | Matching `value_type` | Value restored immediately on pointer/button release when `spring_from` matches (or unconditionally when `spring_from` is omitted) |
| `input_mode` | Optional (`"direct"`) | `"direct"`, `"rate"`, `"freq_mhz"`, `"freq_khz"`, `"octal_digit"` | Channel update semantics: `"rate"` integrates `rate_per_sec` while held and returns physical switch pose to `spring_center_pose` on release without resetting channel value; `"freq_mhz"` / `"freq_khz"` wrap whole-MHz or sub-MHz kHz component without carry; `"octal_digit"` wraps the base-8 digit indexed by `cursor_channel` without carry |
| `rate_per_sec` | For `input_mode = "rate"` | `f64` | Signed rate magnitude integrated per second while held (`sw_yoke_trim_left` = `0.18`) |
| `spring_center_pose` | For `input_mode = "rate"` | `f64` (`rad` or `m`) | Rest physical pose restored when momentary rate switch is released (`0.0`) |
| `cursor_channel` | For `input_mode = "octal_digit"` | `String` | Companion cursor channel selecting which digit `0..3` (MSB..LSB) to wrap mod `radix` |
| `guarded` | Optional (`false`) | `bool` | Requires two-step interaction or explicit confirmation click (e.g., `sw_elt_remote`, `pull_fuel_shutoff`) |
| `gesture` | Yes | `"drag_vertical"`, `"drag_horizontal"`, `"drag_fore_aft"`, `"wheel_or_drag"`, `"hold_rocker"`, `"click_toggle"`, `"click_cycle"`, `"click_momentary"`, `"yoke_2d"`, `"follower"` | Mouse/pointer interaction grammar in 3D cockpit raycast mode |
| `linked_from` | For `"follower"` | `String` (primary node name) | Evaluates physical pose directly from leader node (`follower_pose = linked_scale * leader_pose`) without registering a duplicate input writer |
| `linked_scale` | Optional (`1.0`) | `f64` | Multiplier applied to `linked_from` physical pose (e.g., `-1.0` for opposite rudder pedal; follower `travel` keeps the same sign convention as leader `travel` so no double-inversion occurs) |
| `sound_event` | Optional | `String` | `vfs-audio` cockpit Foley cue (`"rocker_click"`, `"breaker_snap"`, `"flap_gate"`, `"key_detent"`, `"vernier_slide"`) |

### 4.3 Bake-Time Validation Gates (`vfs-bake`)

1. Every key in `[nodes]` must exist in the compiled cockpit `.glb` node tree.
2. Every node with `motion != "none"` must have `|norm(axis) - 1.0| < 1e-6` and identity glTF rest rotation `[0, 0, 0, 1]`.
3. If `detents` and `detent_angles` are both present, their lengths must match (`>= 2`).
4. If `spring_return` is present on an `"enum"` node, `spring_return` (and `spring_from`, which is required on multi-latch enum switches) must belong to `detents`.
5. Any node with `domain = "sim_system"` must use `unit` in `["norm", "rad", "m", "m/s", "Pa", "K", "kg", "bool", "enum"]` — non-SI aviation display units (`"ft"`, `"kt"`, `"inHg"`, `"gal"`, `"degF"`) are rejected at bake time.
6. Every `"follower"` node with `linked_scale < 0` must keep the same `travel` sign ordering as its `linked_from` leader so `follower_pose = linked_scale * leader_pose` never double-inverts.

See [`interaction_map.toml`](interaction_map.toml) for the complete Trainer 180 draft instance.
