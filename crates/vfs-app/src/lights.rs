//! What the aircraft's lamps and panel give off, from its light switches, dimmers and buses.
//!
//! Luminances are estimates in cd/m², chosen against the renderer's exposure: a nav light reads
//! clearly against a daylight sky and blooms at night, and backlit gauges are readable once the
//! eye has adapted to the dark but vanish in daylight.

use vfs_core::systems::SystemsFrame;
use vfs_core::types::{AircraftDefinition, SimulationSnapshot};
use vfs_model::Emission;

/// Per unit authored emissive factor. The trainer's lenses author factors of 6 to 8.
const NAV_NITS: f32 = 2_500.0;
const LANDING_NITS: f32 = 12_000.0;
const BEACON_NITS: f32 = 8_000.0;
const STROBE_NITS: f32 = 40_000.0;
/// White on a backlit gauge face at full panel dimmer.
const GAUGE_NITS: f32 = 120.0;
/// White on a radio or autopilot display at full radio dimmer, and its floor at the dimmer's stop.
const DISPLAY_NITS: f32 = 350.0;
const DISPLAY_FLOOR: f32 = 0.25;
/// A lit annunciator legend.
const LAMP_NITS: f32 = 900.0;

/// The rotating beacon's flash: on for `BEACON_ON` seconds every `BEACON_PERIOD`.
const BEACON_PERIOD: f64 = 1.4;
const BEACON_ON: f64 = 0.15;
/// The strobes double-flash every `STROBE_PERIOD` seconds.
const STROBE_PERIOD: f64 = 1.2;
const STROBE_FLASH: f64 = 0.05;
const STROBE_GAP: f64 = 0.12;

const GAUGES: [&str; 14] = [
    "gauge_face_asi",
    "gauge_face_ai",
    "gauge_face_alt",
    "gauge_face_cdi1",
    "gauge_face_tc",
    "gauge_face_dg",
    "gauge_face_vsi",
    "gauge_face_tach",
    "gauge_face_clock",
    "gauge_face_fuel_qty",
    "gauge_face_egt_ff",
    "gauge_face_oil_tp",
    "gauge_face_vac_amp",
    "compass_window_quad",
];
const DISPLAYS: [&str; 4] =
    ["display_face_navcom", "display_face_gps", "display_face_xpdr", "display_face_ap"];

/// Which exterior lights are lit. Without systems the legacy aircraft flies with them all on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Lit {
    beacon: bool,
    landing: bool,
    taxi: bool,
    nav: bool,
    strobe: bool,
}

fn lit(systems: Option<&SystemsFrame>, aircraft: &AircraftDefinition) -> Lit {
    let (Some(frame), Some(lighting)) =
        (systems, aircraft.systems.as_ref().and_then(|definition| definition.lighting.as_ref()))
    else {
        return Lit { beacon: true, landing: true, taxi: false, nav: true, strobe: true };
    };
    let powered = frame.lighting.map_or(0, |lights| lights.powered_switches);
    let on = |id: &str| {
        lighting
            .switches
            .iter()
            .find(|switch| switch.id == id)
            .is_some_and(|switch| powered >> switch.slot & 1 == 1)
    };
    Lit {
        beacon: on("beacon"),
        landing: on("landing"),
        taxi: on("taxi"),
        nav: on("nav"),
        strobe: on("strobe"),
    }
}

fn flashing(time: f64, period: f64, on: f64) -> bool {
    time.rem_euclid(period) < on
}

fn double_flash(time: f64) -> bool {
    let t = time.rem_euclid(STROBE_PERIOD);
    t < STROBE_FLASH || (STROBE_GAP..STROBE_GAP + STROBE_FLASH).contains(&t)
}

/// The exterior model's lamps at simulation time `time`.
pub fn exterior(snapshot: &SimulationSnapshot, aircraft: &AircraftDefinition) -> Emission {
    let lit = lit(snapshot.systems.as_ref(), aircraft);
    let time = snapshot.sensors.time;
    let mut emission = Emission::dark();
    let mut lamp = |prefix: &str, on: bool, nits: f32| {
        emission.lamps.insert(prefix.to_owned(), if on { nits } else { 0.0 });
    };
    lamp("light_nav", lit.nav, NAV_NITS);
    lamp("light_landing", lit.landing, LANDING_NITS);
    lamp("light_taxi", lit.taxi, LANDING_NITS);
    lamp("light_beacon", lit.beacon && flashing(time, BEACON_PERIOD, BEACON_ON), BEACON_NITS);
    lamp("light_strobe", lit.strobe && double_flash(time), STROBE_NITS);
    emission
}

/// The cockpit's panel faces.
pub fn cockpit(snapshot: &SimulationSnapshot) -> Emission {
    let mut emission = Emission::dark();
    let (panel, radio, lamps) = match &snapshot.systems {
        Some(frame) => {
            let dimmers = frame.lighting.map_or([0.0; 4], |lights| lights.effective_dimmers);
            let lamps = frame
                .electrical
                .circuits
                .map_or(frame.electrical.main_bus_v > 10.0, |c| c.annunciators_powered);
            (dimmers[0] as f32, Some(dimmers[2] as f32), lamps)
        }
        // The legacy aircraft has no panel lighting.
        None => (0.0, None, true),
    };
    for face in GAUGES {
        emission.faces.insert(face.to_owned(), GAUGE_NITS * panel.clamp(0.0, 1.0));
    }
    // Displays light themselves; an unpowered one is drawn dark, so it gives off almost nothing.
    let display = DISPLAY_NITS
        * radio.map_or(1.0, |dimmer| DISPLAY_FLOOR + (1.0 - DISPLAY_FLOOR) * dimmer.clamp(0.0, 1.0));
    for face in DISPLAYS {
        emission.faces.insert(face.to_owned(), display);
    }
    emission.faces.insert("display_face_annunciator".to_owned(), if lamps { LAMP_NITS } else { 0.0 });
    emission
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use vfs_core::math::DEG;
    use vfs_core::systems::SystemsInitialCondition;
    use vfs_core::types::{EnvironmentSnapshot, standard_weather};
    use vfs_sim::aircraft::{trainer, trainer_with_systems};
    use vfs_sim::engine::SimulationEngine;
    use vfs_sim::terrain::AnalyticTerrain;
    use vfs_sim::trim::InitialCondition;

    use super::*;

    fn parked(aircraft: AircraftDefinition) -> SimulationEngine {
        let environment = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
            weather: standard_weather(),
            utc: 1793545200000.0,
            turbulence_seed: 172,
        };
        let at =
            InitialCondition { lat: 40.0 * DEG, lon: -75.0 * DEG, altitude_msl: 1.35, ..Default::default() };
        let mut e = SimulationEngine::new_with_systems(
            environment,
            &at,
            aircraft,
            SystemsInitialCondition::ColdAndDark,
        )
        .expect("engine");
        e.paused = false;
        e
    }

    #[test]
    fn cold_and_dark_is_dark_and_switches_light_what_they_name() {
        let mut e = parked(trainer_with_systems());
        let snapshot = e.snapshot().expect("snapshot");
        let outside = exterior(&snapshot, &e.aircraft);
        assert!(outside.lamps.values().all(|nits| *nits == 0.0), "{outside:?}");
        let inside = cockpit(&snapshot);
        assert!(inside.faces.values().all(|nits| *nits == 0.0 || *nits == DISPLAY_NITS * DISPLAY_FLOOR));
        assert_eq!(inside.faces["display_face_annunciator"], 0.0);

        let lighting = e.aircraft.systems.as_ref().and_then(|d| d.lighting.clone()).expect("lighting");
        let slot = |id: &str| lighting.switches.iter().find(|s| s.id == id).expect("switch").slot;
        let mut controls = e.controls;
        let mut systems = controls.systems.expect("systems");
        systems.electrical.master_battery = true;
        systems.lights.switches_on = 1 << slot("nav") | 1 << slot("landing");
        systems.lights.dimmers = [1.0, 0.0, 0.5, 0.0];
        controls.systems = Some(systems);
        e.set_controls(controls).expect("controls");
        for _ in 0..12 {
            e.step().expect("step");
        }
        let snapshot = e.snapshot().expect("snapshot");
        let outside = exterior(&snapshot, &e.aircraft);
        assert_eq!(outside.lamps["light_nav"], NAV_NITS);
        assert_eq!(outside.lamps["light_landing"], LANDING_NITS);
        assert_eq!(outside.lamps["light_beacon"], 0.0);
        assert_eq!(outside.lamps["light_strobe"], 0.0);
        let inside = cockpit(&snapshot);
        assert!(inside.faces["gauge_face_asi"] > 0.5 * GAUGE_NITS, "{inside:?}");
        assert!(inside.faces["display_face_gps"] > DISPLAY_NITS * DISPLAY_FLOOR);
        assert_eq!(inside.faces["display_face_annunciator"], LAMP_NITS);
    }

    #[test]
    fn the_legacy_aircraft_flies_with_its_lights_on_and_an_unlit_panel() {
        let e = SimulationEngine::new(
            EnvironmentSnapshot {
                terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
                weather: standard_weather(),
                utc: 1793545200000.0,
                turbulence_seed: 172,
            },
            &InitialCondition {
                lat: 40.0 * DEG,
                lon: -75.0 * DEG,
                altitude_msl: 1_000.0,
                airspeed: 50.0,
                ..Default::default()
            },
            trainer(),
        )
        .expect("engine");
        let snapshot = e.snapshot().expect("snapshot");
        assert_eq!(exterior(&snapshot, &e.aircraft).lamps["light_nav"], NAV_NITS);
        assert_eq!(cockpit(&snapshot).faces["gauge_face_asi"], 0.0);
    }

    #[test]
    fn the_beacon_and_strobes_flash() {
        let beacon: Vec<bool> =
            (0..140).map(|i| flashing(f64::from(i) * 0.01, BEACON_PERIOD, BEACON_ON)).collect();
        assert_eq!(beacon.iter().filter(|on| **on).count(), 15);
        let strobe: Vec<bool> = (0..120).map(|i| double_flash(f64::from(i) * 0.01)).collect();
        let rises = strobe.windows(2).filter(|w| !w[0] && w[1]).count() + usize::from(strobe[0]);
        assert_eq!(rises, 2, "two flashes a period");
    }
}

#[cfg(test)]
mod codex_review {
    use super::*;
    use std::sync::Arc;
    use vfs_core::math::DEG;
    use vfs_core::systems::{ElectricalLoadKind, SystemsInitialCondition};
    use vfs_core::types::{Controls, EnvironmentSnapshot, standard_weather};
    use vfs_sim::{
        aircraft::trainer_with_systems, engine::SimulationEngine, terrain::AnalyticTerrain,
        trim::InitialCondition,
    };

    fn engine(aircraft: AircraftDefinition) -> SimulationEngine {
        let env = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
            weather: standard_weather(),
            utc: 1793545200000.0,
            turbulence_seed: 172,
        };
        let at =
            InitialCondition { lat: 40.0 * DEG, lon: -75.0 * DEG, altitude_msl: 1.35, ..Default::default() };
        let mut e =
            SimulationEngine::new_with_systems(env, &at, aircraft, SystemsInitialCondition::ColdAndDark)
                .unwrap();
        e.paused = false;
        e
    }
    fn apply(e: &mut SimulationEngine, c: Controls) -> SimulationSnapshot {
        e.set_controls(c).unwrap();
        for _ in 0..4 {
            e.step().unwrap();
        }
        e.snapshot().unwrap()
    }
    fn slot(a: &AircraftDefinition, id: &str) -> u8 {
        a.systems
            .as_ref()
            .unwrap()
            .lighting
            .as_ref()
            .unwrap()
            .switches
            .iter()
            .find(|s| s.id == id)
            .unwrap()
            .slot
    }
    #[test]
    fn actual_breakers_and_dead_bus_silence_their_lamps_and_gauges() {
        let mut e = engine(trainer_with_systems());
        let nav = slot(&e.aircraft, "nav");
        let landing = slot(&e.aircraft, "landing");
        let loads = &e.aircraft.systems.as_ref().unwrap().electrical.loads;
        let nav_circuit = loads
            .iter()
            .find_map(|l| match l.consumer {
                ElectricalLoadKind::LightSwitch { slot, .. } if slot == nav => l.circuit,
                _ => None,
            })
            .unwrap();
        let panel_circuit = loads
            .iter()
            .find_map(|l| match l.consumer {
                ElectricalLoadKind::LightDimmer { index: 0, .. } => l.circuit,
                _ => None,
            })
            .unwrap();
        let mut c = e.controls;
        let s = c.systems.as_mut().unwrap();
        s.electrical.master_battery = true;
        s.lights.switches_on = (1 << nav) | (1 << landing);
        s.lights.dimmers[0] = 1.0;
        let powered = apply(&mut e, c);
        assert!(exterior(&powered, &e.aircraft).lamps["light_nav"] > 0.0);
        assert!(exterior(&powered, &e.aircraft).lamps["light_landing"] > 0.0);
        assert!(cockpit(&powered).faces["gauge_face_asi"] > 0.0);
        c.systems.as_mut().unwrap().electrical.breakers_closed &= !(1 << nav_circuit | 1 << panel_circuit);
        let pulled = apply(&mut e, c);
        assert_eq!(exterior(&pulled, &e.aircraft).lamps["light_nav"], 0.0);
        assert!(exterior(&pulled, &e.aircraft).lamps["light_landing"] > 0.0);
        assert_eq!(cockpit(&pulled).faces["gauge_face_asi"], 0.0);
        c.systems.as_mut().unwrap().electrical.master_battery = false;
        let dead = apply(&mut e, c);
        assert!(exterior(&dead, &e.aircraft).lamps.values().all(|v| *v == 0.0));
        assert_eq!(cockpit(&dead).faces["display_face_annunciator"], 0.0);
    }
    #[test]
    fn light_ids_follow_a_definition_with_nav_and_landing_slots_exchanged() {
        let mut a = trainer_with_systems();
        let old_nav = slot(&a, "nav");
        let old_landing = slot(&a, "landing");
        let swap = |s| {
            if s == old_nav {
                old_landing
            } else if s == old_landing {
                old_nav
            } else {
                s
            }
        };
        let d = a.systems.as_mut().unwrap();
        for switch in &mut d.lighting.as_mut().unwrap().switches {
            switch.slot = swap(switch.slot);
        }
        for load in &mut d.electrical.loads {
            if let ElectricalLoadKind::LightSwitch { slot, .. } = &mut load.consumer {
                *slot = swap(*slot);
            }
        }
        let mut e = engine(a);
        let mut c = e.controls;
        let s = c.systems.as_mut().unwrap();
        s.electrical.master_battery = true;
        s.lights.switches_on = 1 << slot(&e.aircraft, "nav");
        let snapshot = apply(&mut e, c);
        let emitted = exterior(&snapshot, &e.aircraft);
        assert!(emitted.lamps["light_nav"] > 0.0);
        assert_eq!(emitted.lamps["light_landing"], 0.0);
    }
}
