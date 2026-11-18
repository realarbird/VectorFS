//! What the aircraft's lamps and panel give off, from its light switches, dimmers and buses.
//!
//! Luminances are estimates in cd/m², chosen against the renderer's exposure: a nav light reads
//! clearly against a daylight sky and blooms at night, and backlit gauges are readable once the
//! eye has adapted to the dark but vanish in daylight.

use vfs_core::systems::SystemsFrame;
use vfs_core::types::{AircraftDefinition, SimulationSnapshot};
use vfs_model::{BodyTransform, Emission, MODEL_TO_BODY_DMAT3};
use vfs_render::Lamp;
use vfs_render::glam::{DVec3, Vec3};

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

/// The beams that light the world, from the landing light's lens. Estimates, like the lens
/// luminances above, not measured values: a landing beam of the order of a 100 W sealed-beam
/// halogen lamp, full within 4 degrees of its axis and gone by 9, aimed 3 degrees below the
/// aircraft's longitudinal axis, and a wider, dimmer taxi beam aimed 8 degrees down. The model has
/// one lens for both, so the taxi beam leaves it too unless a model has its own taxi lens.
pub const LANDING_LENS: &str = "light_landing";
/// A taxi lens, where a model has its own; the trainer does not.
pub const TAXI_LENS: &str = "light_taxi";
const LANDING_CD: f32 = 100_000.0;
const LANDING_BEAM: [f32; 2] = [4.0, 9.0];
const LANDING_TILT: f64 = 3.0;
const TAXI_CD: f32 = 30_000.0;
const TAXI_BEAM: [f32; 2] = [10.0, 22.0];
const TAXI_TILT: f64 = 8.0;
/// A halogen lamp's warm white, linear.
const HALOGEN: [f32; 3] = [1.0, 0.8, 0.6];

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
    lamp(LANDING_LENS, lit.landing, LANDING_NITS);
    lamp(TAXI_LENS, lit.taxi, LANDING_NITS);
    lamp("light_beacon", lit.beacon && flashing(time, BEACON_PERIOD, BEACON_ON), BEACON_NITS);
    lamp("light_strobe", lit.strobe && double_flash(time), STROBE_NITS);
    emission
}

/// The lamps that light the world around the aircraft posed at `pose`: the landing beam and the
/// taxi beam, each while its switch is lit, from the landing and taxi lenses in Model space. The
/// taxi beam leaves the landing lens where there is no taxi lens. A beam whose lens the model
/// does not have (no model at all, say) is not lit. Lens positions are the model at rest.
pub fn beams(
    snapshot: &SimulationSnapshot,
    aircraft: &AircraftDefinition,
    pose: &BodyTransform,
    landing_lens: Option<Vec3>,
    taxi_lens: Option<Vec3>,
) -> Vec<Lamp> {
    let lit = lit(snapshot.systems.as_ref(), aircraft);
    let ecef = |lens: Vec3| pose.position_ecef + pose.body_to_ecef * (MODEL_TO_BODY_DMAT3 * lens.as_dvec3());
    let beam = |lens: Vec3, tilt: f64, intensity_cd: f32, [inner, outer]: [f32; 2]| {
        // Body axes are forward, right, down: a positive z tilts the beam down.
        let tilt = tilt.to_radians();
        Lamp {
            position_ecef: ecef(lens),
            direction_ecef: (pose.body_to_ecef * DVec3::new(tilt.cos(), 0.0, tilt.sin())).as_vec3(),
            intensity_cd,
            colour: HALOGEN,
            inner: inner.to_radians(),
            outer: outer.to_radians(),
        }
    };
    let mut lamps = Vec::new();
    if lit.landing
        && let Some(lens) = landing_lens
    {
        lamps.push(beam(lens, LANDING_TILT, LANDING_CD, LANDING_BEAM));
    }
    if lit.taxi
        && let Some(lens) = taxi_lens.or(landing_lens)
    {
        lamps.push(beam(lens, TAXI_TILT, TAXI_CD, TAXI_BEAM));
    }
    lamps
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

    /// The beams leave the lens where the model draws it, forward and below the aircraft's axis,
    /// and only while their switches are lit.
    #[test]
    fn the_landing_and_taxi_beams_leave_the_lens_forward_and_down_when_switched_on() {
        use vfs_render::glam::DMat3;

        let mut e = parked(trainer_with_systems());
        // An aircraft at an arbitrary place, rotated a quarter turn about ECEF z.
        let pose = BodyTransform {
            position_ecef: DVec3::new(-1_400_000.0, -4_300_000.0, 4_380_000.0),
            body_to_ecef: DMat3::from_rotation_z(std::f64::consts::FRAC_PI_2),
        };
        // The trainer's lens: 1.7 m out on the left wing (Model +z is right), a little up.
        let lens = Vec3::new(0.9, 0.4, -1.7);
        let snapshot = e.snapshot().expect("snapshot");
        assert!(beams(&snapshot, &e.aircraft, &pose, Some(lens), None).is_empty(), "cold and dark");

        let lighting = e.aircraft.systems.as_ref().and_then(|d| d.lighting.clone()).expect("lighting");
        let slot = |id: &str| lighting.switches.iter().find(|s| s.id == id).expect("switch").slot;
        let mut controls = e.controls;
        let mut systems = controls.systems.expect("systems");
        systems.electrical.master_battery = true;
        systems.lights.switches_on = 1 << slot("landing") | 1 << slot("taxi");
        controls.systems = Some(systems);
        e.set_controls(controls).expect("controls");
        for _ in 0..12 {
            e.step().expect("step");
        }
        let snapshot = e.snapshot().expect("snapshot");
        let lamps = beams(&snapshot, &e.aircraft, &pose, Some(lens), None);
        assert_eq!(lamps.len(), 2);
        // Model (0.9, 0.4, -1.7) is body (0.9, -1.7, -0.4): forward, left and up.
        let body = DVec3::new(0.9, -1.7, -0.4);
        for (lamp, tilt) in lamps.iter().zip([LANDING_TILT, TAXI_TILT]) {
            assert!((lamp.position_ecef - (pose.position_ecef + pose.body_to_ecef * body)).length() < 1e-6);
            let axis = pose.body_to_ecef.transpose() * lamp.direction_ecef.as_dvec3();
            let down = axis.z.atan2(axis.x).to_degrees();
            assert!((down - tilt).abs() < 1e-4 && axis.y.abs() < 1e-6, "{axis}");
        }
        assert!(lamps[0].intensity_cd > lamps[1].intensity_cd && lamps[0].outer < lamps[1].outer);
        assert!(beams(&snapshot, &e.aircraft, &pose, None, None).is_empty(), "no lens, no light");
        // A model with only a taxi lens lights only the taxi beam.
        let only_taxi = beams(&snapshot, &e.aircraft, &pose, None, Some(lens));
        assert_eq!(only_taxi.len(), 1);
        assert_eq!(only_taxi[0].intensity_cd, TAXI_CD);
        // A model with its own taxi lens sends the taxi beam from there.
        let taxi = Vec3::new(1.6, -0.3, 0.0);
        let own = beams(&snapshot, &e.aircraft, &pose, Some(lens), Some(taxi));
        assert_eq!(own[0].position_ecef, lamps[0].position_ecef);
        let at = pose.position_ecef + pose.body_to_ecef * DVec3::new(1.6, 0.0, 0.3);
        assert!((own[1].position_ecef - at).length() < 1e-6);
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
