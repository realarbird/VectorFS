//! What the aircraft's lamps and panel give off, from its light switches, dimmers and buses.
//!
//! Luminances are estimates in cd/m², chosen against the renderer's exposure: a nav light reads
//! clearly against a daylight sky and blooms at night, and backlit gauges are readable once the
//! eye has adapted to the dark but vanish in daylight.

use vfs_core::systems::SystemsFrame;
use vfs_core::types::{AircraftDefinition, SimulationSnapshot};
use vfs_model::{BodyTransform, Emission, MODEL_TO_BODY_DMAT3};
use vfs_render::glam::{DVec3, Vec3};
use vfs_render::{Hood, Lamp};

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

/// The LED strip under the glareshield, which floods the panel on the glareshield dimmer. In the
/// trainer's cockpit it runs 0.76 m across the cabin, 6 cm aft of the panel's face and level with
/// its top. It is drawn as spots spaced along it (`GLARESHIELD_SPOTS`, metres to the right of its
/// centre), aimed `GLARESHIELD_TILT` degrees down towards the panel, full within 30 degrees of
/// that and gone by 80. Estimates, like the beams': at full dimmer the top row of gauges takes
/// about 35 lux and the bottom row about 6, the fall-off a strip that close to the panel gives.
/// The strip's mesh stays unlit: its emissive material covers every face of a 1 cm box, and from
/// the seat one sees its aft face, which on a real strip is its housing. Lit, it showed as a
/// glaring line along the foot of the windshield. Its light stops at the panel's back,
/// `GLARESHIELD_HOOD` metres ahead of the strip ([`Hood`]): lamps cast no shadows, and without
/// one the flood went on through the panel to the rudder pedals and firewall, and through the
/// firewall to the nose gear, exhaust and cowl, which glowed faintly from outside at night.
pub const GLARESHIELD_STRIP: &str = "glareshield_led_strip";
const GLARESHIELD_SPOTS: [f32; 4] = [-0.285, -0.095, 0.095, 0.285];
const GLARESHIELD_CD: f32 = 0.75;
const GLARESHIELD_BEAM: [f32; 2] = [30.0, 80.0];
const GLARESHIELD_TILT: f64 = 70.0;
const GLARESHIELD_HOOD: f32 = 0.085;
/// The strip's warm LED white, linear, as its material authors it.
const LED_WARM: [f32; 3] = [1.0, 0.74, 0.34];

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

/// The glareshield dimmer's setting, 0 to 1; 0 for the legacy aircraft, which has no panel
/// lighting. The dimmers are panel, glareshield, radio and pedestal, in that order.
fn glareshield_dimmer(snapshot: &SimulationSnapshot) -> f32 {
    let lighting = snapshot.systems.as_ref().and_then(|frame| frame.lighting);
    lighting.map_or(0.0, |lights| lights.effective_dimmers[1] as f32).clamp(0.0, 1.0)
}

/// The lamps that light the world around the aircraft posed at `pose`, and its cockpit: the
/// landing beam and the taxi beam, each while its switch is lit, from the landing and taxi lenses
/// in Model space, and the glareshield's flood on its dimmer from the cockpit's strip. The taxi
/// beam leaves the landing lens where there is no taxi lens. A lamp whose lens or strip the model
/// does not have (no model at all, say) is not lit. Positions are the models at rest.
pub fn beams(
    snapshot: &SimulationSnapshot,
    aircraft: &AircraftDefinition,
    pose: &BodyTransform,
    landing_lens: Option<Vec3>,
    taxi_lens: Option<Vec3>,
    glareshield_strip: Option<Vec3>,
) -> Vec<Lamp> {
    let lit = lit(snapshot.systems.as_ref(), aircraft);
    let ecef = |lens: Vec3| pose.position_ecef + pose.body_to_ecef * (MODEL_TO_BODY_DMAT3 * lens.as_dvec3());
    let beam = |lens: Vec3, tilt: f64, intensity_cd: f32, [inner, outer]: [f32; 2], colour: [f32; 3]| {
        // Body axes are forward, right, down: a positive z tilts the beam down.
        let tilt = tilt.to_radians();
        Lamp {
            position_ecef: ecef(lens),
            direction_ecef: (pose.body_to_ecef * DVec3::new(tilt.cos(), 0.0, tilt.sin())).as_vec3(),
            intensity_cd,
            colour,
            inner: inner.to_radians(),
            outer: outer.to_radians(),
            hood: None,
        }
    };
    let mut lamps = Vec::new();
    if lit.landing
        && let Some(lens) = landing_lens
    {
        lamps.push(beam(lens, LANDING_TILT, LANDING_CD, LANDING_BEAM, HALOGEN));
    }
    if lit.taxi
        && let Some(lens) = taxi_lens.or(landing_lens)
    {
        lamps.push(beam(lens, TAXI_TILT, TAXI_CD, TAXI_BEAM, HALOGEN));
    }
    let glareshield = glareshield_dimmer(snapshot);
    if glareshield > 0.0
        && let Some(strip) = glareshield_strip
    {
        let forward = (pose.body_to_ecef * DVec3::X).as_vec3();
        let hood = Some(Hood { normal_ecef: forward, distance: GLARESHIELD_HOOD });
        for right in GLARESHIELD_SPOTS {
            let spot = strip + Vec3::new(0.0, 0.0, right);
            let cd = GLARESHIELD_CD * glareshield;
            lamps.push(Lamp { hood, ..beam(spot, GLARESHIELD_TILT, cd, GLARESHIELD_BEAM, LED_WARM) });
        }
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
        assert!(beams(&snapshot, &e.aircraft, &pose, Some(lens), None, None).is_empty(), "cold and dark");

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
        let lamps = beams(&snapshot, &e.aircraft, &pose, Some(lens), None, None);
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
        assert!(beams(&snapshot, &e.aircraft, &pose, None, None, None).is_empty(), "no lens, no light");
        // A model with only a taxi lens lights only the taxi beam.
        let only_taxi = beams(&snapshot, &e.aircraft, &pose, None, Some(lens), None);
        assert_eq!(only_taxi.len(), 1);
        assert_eq!(only_taxi[0].intensity_cd, TAXI_CD);
        // A model with its own taxi lens sends the taxi beam from there.
        let taxi = Vec3::new(1.6, -0.3, 0.0);
        let own = beams(&snapshot, &e.aircraft, &pose, Some(lens), Some(taxi), None);
        assert_eq!(own[0].position_ecef, lamps[0].position_ecef);
        let at = pose.position_ecef + pose.body_to_ecef * DVec3::new(1.6, 0.0, 0.3);
        assert!((own[1].position_ecef - at).length() < 1e-6);
    }

    /// The glareshield's strip floods the panel below it on its dimmer, brighter at the top, and
    /// nothing past the panel's back; with the dimmer at its stop or no strip in the model, it
    /// gives off nothing. The strip's mesh itself stays unlit.
    #[test]
    fn the_glareshield_strip_floods_the_panel_on_its_dimmer() {
        use vfs_render::glam::DMat3;

        let mut e = parked(trainer_with_systems());
        let pose = BodyTransform {
            position_ecef: DVec3::new(-1_400_000.0, -4_300_000.0, 4_380_000.0),
            body_to_ecef: DMat3::from_rotation_z(std::f64::consts::FRAC_PI_2),
        };
        // The trainer's strip, Model space: 0.905 m forward, 0.486 m up, 0.06 m left of centre.
        let strip = Vec3::new(0.905, 0.486, -0.06);
        fn dimmed(e: &mut SimulationEngine, glareshield: f64) -> SimulationSnapshot {
            let mut controls = e.controls;
            let mut systems = controls.systems.expect("systems");
            systems.electrical.master_battery = true;
            systems.lights.dimmers = [0.0, glareshield, 0.0, 0.0];
            controls.systems = Some(systems);
            e.set_controls(controls).expect("controls");
            for _ in 0..12 {
                e.step().expect("step");
            }
            e.snapshot().expect("snapshot")
        }

        let off = dimmed(&mut e, 0.0);
        assert!(beams(&off, &e.aircraft, &pose, None, None, Some(strip)).is_empty(), "dimmer at its stop");

        let full = dimmed(&mut e, 1.0);
        assert!(beams(&full, &e.aircraft, &pose, None, None, None).is_empty(), "no strip, no flood");
        let lamps = beams(&full, &e.aircraft, &pose, None, None, Some(strip));
        assert_eq!(lamps.len(), GLARESHIELD_SPOTS.len());
        let dimmer = glareshield_dimmer(&full);
        assert!(dimmer > 0.8, "the battery's voltage scales the dimmer a little: {dimmer}");
        assert!(!cockpit(&full).lamps.contains_key(GLARESHIELD_STRIP) && cockpit(&full).other_lamps == 0.0);
        let to_ecef =
            |model: Vec3| pose.position_ecef + pose.body_to_ecef * (MODEL_TO_BODY_DMAT3 * model.as_dvec3());
        for (lamp, right) in lamps.iter().zip(GLARESHIELD_SPOTS) {
            assert!((lamp.position_ecef - to_ecef(strip + Vec3::new(0.0, 0.0, right))).length() < 1e-6);
            let axis = pose.body_to_ecef.transpose() * lamp.direction_ecef.as_dvec3();
            assert!((axis.z.atan2(axis.x).to_degrees() - GLARESHIELD_TILT).abs() < 1e-4, "{axis}");
            assert_eq!(lamp.intensity_cd, GLARESHIELD_CD * dimmer);
            assert_eq!(lamp.colour, LED_WARM);
        }

        // The panel's face, 6 cm ahead of the strip, faces aft (Model -x). In front of the pilot,
        // the top row of gauges takes about 35 lux at full dimmer and the bottom row about 6.
        let normal = (pose.body_to_ecef * (MODEL_TO_BODY_DMAT3 * DVec3::NEG_X)).as_vec3();
        let lux = |lamps: &[Lamp], y: f32| -> f32 {
            let at = to_ecef(Vec3::new(0.968, y, -0.27));
            lamps.iter().map(|lamp| lamp.irradiance(at, normal)[0]).sum::<f32>() * vfs_render::NITS_PER_UNIT
        };
        let (top, bottom) = (lux(&lamps, 0.40) / dimmer, lux(&lamps, 0.26) / dimmer);
        assert!((25.0..45.0).contains(&top) && (4.0..9.0).contains(&bottom), "{top} lux, {bottom} lux");

        let half = dimmed(&mut e, 0.5);
        let ratio = lux(&beams(&half, &e.aircraft, &pose, None, None, Some(strip)), 0.40) / (top * dimmer);
        assert!((ratio - 0.5).abs() < 0.02, "{ratio}");

        // Past the panel's back (0.98 m forward), nothing, though each of these faces the strip
        // inside its beam: a rudder pedal and the firewall in the footwell, and outside the
        // firewall the nose strut. Without the hood each takes from a lux to several.
        let open: Vec<Lamp> = lamps.iter().map(|lamp| Lamp { hood: None, ..*lamp }).collect();
        for beyond in [Vec3::new(1.05, -0.2, -0.27), Vec3::new(1.12, 0.0, 0.2), Vec3::new(1.36, -0.99, 0.0)] {
            let at = to_ecef(beyond);
            let towards = (to_ecef(strip) - at).normalize().as_vec3();
            let lux = |lamps: &[Lamp]| {
                lamps.iter().map(|lamp| lamp.irradiance(at, towards)[0]).sum::<f32>()
                    * vfs_render::NITS_PER_UNIT
            };
            assert!(lux(&open) > 0.5 && lux(&lamps) == 0.0, "{beyond}: {} lux unhooded", lux(&open));
        }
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
