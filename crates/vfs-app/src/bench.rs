//! `--bench-suite <dir>`: the plan's twelve fixed shots, each at a fixed time on one fixed day in
//! fixed weather, from KJAC's short final to a sunset over an overcast, with the cockpit by day and
//! by night, an apron close-up and a takeoff in rain. Each shot is saved as a PNG, then timed with
//! everything on, and its passes timed on the GPU, into `suite.json`.
//!
//! A shot's aircraft is flown one second from its start in the default weather, so its lights and
//! panel come on as a pilot's would, then held: the same start over the same ground gives the same
//! state, bit for bit. Its frames are timed only once the ground, imagery and buildings around it
//! have stopped streaming, so neither the network nor the disk is in the times; for the same
//! ground run after run, keep `VFS_CACHE` (the buildings) and the elevation and imagery caches.
//! The streaming frames take no time step and the renderer restarts after them, so a shot's PNG
//! is the same picture whatever the speed of the build that took it: a change meant to leave the
//! image alone can be checked against the suite's PNGs byte for byte.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use vfs_core::geodesy::Geodetic;
use vfs_core::math::{DEG, KNOT};
use vfs_core::types::{AircraftDefinition, SimulationSnapshot, TerrainSampler, Weather};
use vfs_model::{BodyTransform, JointValues};
use vfs_render::FrameInputs;
use vfs_render::glam::DVec3;
use vfs_sim::trim::InitialCondition;
use vfs_world::airports::{Airport, approach_point};

use crate::stage::Stage;
use crate::{
    Chase, Quiet, SETTLE_BUILD_TIME, calibrate_stand_in, cloud_stack, cockpit, dev, flight, haze, kjac_apron,
    lights, lit, pass_times, pending_line, propeller_blur, save_png, shadow_focus, summary, sun, wind_ecef,
    windshield_rain, world,
};

/// The day every shot is taken: 15 October 2026, midnight UTC, in milliseconds since 1970. Mid
/// autumn: Jackson Hole's sun stands 38 degrees high at noon, and leaves are down at neither.
pub const DAY_MS: f64 = 1_792_022_400_000.0;

/// Frames timed per shot unless `--frames` says otherwise, after `WARM_UP` untimed.
pub const FRAMES: usize = 240;
const WARM_UP: usize = 30;
/// How long a shot waits for its ground and buildings to stop streaming.
const SETTLE_LIMIT: Duration = Duration::from_secs(180);
/// How long the aircraft flies from its start before it is held.
const FLOWN_S: f64 = 1.0;

/// Rain on Jackson Hole's runway 19: three miles in rain and mist under an overcast at 1 200 ft.
const KJAC_RAIN: &str = "KJAC 152100Z 19010KT 3SM RA BR OVC012 06/04 A2990";
/// Boston under a flat overcast at 2 000 ft, ten miles under it.
const KBOS_OVERCAST: &str = "KBOS 152200Z 04008KT 10SM OVC020 12/08 A3012";

/// Where a shot's aircraft starts.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    /// On the approach slope this many nautical miles before the threshold (3 is the window's
    /// spawn), at 85 knots.
    Final(f64),
    /// Lined up on the runway past its threshold, at full power, brakes off.
    TakeOff,
    /// Stopped on KJAC's apron 80 m out from the terminal, facing it, brakes on.
    Apron,
    /// This many metres over the top of the report's cloud layer, over the airport, at 95 knots
    /// towards the sun.
    OverDeck(f64),
}

/// Where a shot looks from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Camera {
    /// The window's chase camera, 14 m behind and 8 degrees over the aircraft.
    Chase,
    /// The left seat, looking ahead.
    Seat,
}

/// One of the suite's shots.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// Names its PNG and its entry in `suite.json`.
    pub name: &'static str,
    pub airport: &'static str,
    pub runway: &'static str,
    pub place: Place,
    /// The sun's elevation over the airport, degrees: the shot is taken the first minute after
    /// local noon (by longitude) that the sun stands no higher, on [`DAY_MS`].
    pub sun_deg: f64,
    /// The weather shown, read as the window reads a fetched report; the default weather without
    /// one (a few cumulus at 1 800 m).
    pub metar: Option<&'static str>,
    pub camera: Camera,
}

const fn shot(
    name: &'static str,
    airport: &'static str,
    runway: &'static str,
    place: Place,
    sun_deg: f64,
) -> Shot {
    Shot { name, airport, runway, place, sun_deg, metar: None, camera: Camera::Chase }
}

/// The suite, airport by airport so each builds its scenery once.
pub const SHOTS: [Shot; 12] = [
    shot("01-kjac-final", "KJAC", "19", Place::Final(3.0), 30.0),
    shot("02-kjac-short-final", "KJAC", "19", Place::Final(0.5), 30.0),
    shot("03-kjac-evening", "KJAC", "19", Place::Final(3.0), 8.0),
    shot("04-kjac-dusk", "KJAC", "19", Place::Final(3.0), -flight::DUSK_SUN_DEG),
    shot("05-kjac-night", "KJAC", "19", Place::Final(3.0), -20.0),
    Shot { metar: Some(KJAC_RAIN), ..shot("06-kjac-rain-final", "KJAC", "19", Place::Final(3.0), 30.0) },
    Shot { metar: Some(KJAC_RAIN), ..shot("07-kjac-rain-takeoff", "KJAC", "19", Place::TakeOff, 30.0) },
    shot("08-kjac-apron", "KJAC", "19", Place::Apron, 30.0),
    Shot { camera: Camera::Seat, ..shot("09-kjac-cockpit-day", "KJAC", "19", Place::Final(3.0), 30.0) },
    Shot { camera: Camera::Seat, ..shot("10-kjac-cockpit-night", "KJAC", "19", Place::Final(3.0), -20.0) },
    shot("11-kbos-final", "KBOS", "04R", Place::Final(3.0), 30.0),
    Shot {
        metar: Some(KBOS_OVERCAST),
        ..shot("12-kbos-sunset-over-deck", "KBOS", "04R", Place::OverDeck(400.0), 1.0)
    },
];

/// With `--cloud-layers`, after the twelve: the clearest view of several layers at once.
const LAYERED: [Shot; 2] = [
    Shot {
        metar: Some("KBOS 151600Z 04008KT 10SM SCT020 BKN050 12/04 A3012"),
        ..shot("13-kbos-two-layers", "KBOS", "04R", Place::Final(3.0), 30.0)
    },
    Shot {
        metar: Some("KBOS 151600Z 04008KT 10SM FEW020 SCT045 BKN080 12/04 A3012"),
        ..shot("14-kbos-three-layers", "KBOS", "04R", Place::Final(3.0), 30.0)
    },
];

/// The left seat's view ahead, as `--capture-flight`'s `cockpit-ahead`.
const SEAT: cockpit::Look = cockpit::Look { yaw: 0.0, pitch: -0.05, head: DVec3::ZERO };

/// How a suite runs: the frames timed per shot, the output's size, the render scale, stand-in load
/// and season.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub frames: usize,
    pub size: (u32, u32),
    pub render_scale: Option<f32>,
    pub stand_in: Option<f32>,
    pub season: dev::Season,
    /// Whether a report's cloud shows in all its layers, not one, with `LAYERED`'s shots added.
    pub cloud_layers: bool,
}

/// The weather a shot shows.
struct Shown {
    look: Weather,
    cirrus: dev::Cirrus,
    /// The report's cloud layers, to draw them all.
    sky: Option<vfs_world::clouds::Sky>,
    wet: f32,
    rain: f32,
    snow: f32,
    snow_cover: f32,
}

impl Shown {
    fn of(shot: &Shot, utc: f64, airport: &Airport, cloud_layers: bool) -> Result<Self> {
        let Some(raw) = shot.metar else {
            return Ok(Self {
                look: Weather::default(),
                cirrus: dev::Cirrus::default(),
                sky: None,
                wet: 0.0,
                rain: 0.0,
                snow: 0.0,
                snow_cover: 0.0,
            });
        };
        let observed = vfs_world::metar::parse_metar(raw, Weather::default(), utc as i64, airport.elevation)
            .with_context(|| format!("{}'s report does not read", shot.name))?;
        Ok(Self {
            look: dev::weather_from_metar(&observed),
            cirrus: dev::cirrus_from_metar(&observed),
            sky: cloud_layers.then(|| cloud_stack::sky(&observed, airport.elevation)),
            wet: dev::wetness_from_metar(raw),
            rain: dev::rain_from_metar(raw),
            snow: dev::snow_from_metar(raw),
            snow_cover: dev::snow_cover_from_metar(raw),
        })
    }
}

/// Runs the suite into `dir`: a PNG a shot and `suite.json`.
pub fn run(dir: &Path, options: Options) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut results = Vec::new();
    let mut setup = serde_json::Map::new();
    let suite: Vec<&Shot> = SHOTS.iter().chain(LAYERED.iter().filter(|_| options.cloud_layers)).collect();
    let mut airports: Vec<&str> = suite.iter().map(|shot| shot.airport).collect();
    airports.dedup();
    for icao in airports {
        let mut world = world::World::new(world::airport(icao)?)?;
        let shots: Vec<&Shot> = suite.iter().copied().filter(|shot| shot.airport == icao).collect();
        let mut stage =
            Stage::new(&world, shots[0].runway, options.size, options.render_scale, options.stand_in, None)?;
        let day_of_year = options.season.day_of_year(DAY_MS);
        // One clock for the trees and the ground.
        if let Some(scenery) = &stage.scenery {
            scenery.set_day_of_year(day_of_year);
        }
        stage.capture.renderer_mut().set_season(Some(day_of_year));
        println!("bench suite at {icao} on {}", stage.capture.adapter());
        if setup.is_empty() {
            let (width, height) = stage.capture.size();
            setup.insert("adapter".into(), stage.capture.adapter().into());
            setup.insert("width".into(), width.into());
            setup.insert("height".into(), height.into());
            setup.insert("render_scale".into(), stage.capture.renderer_mut().render_scale().into());
            let (render_width, render_height) = stage.capture.renderer_mut().render_size();
            setup.insert("render_width".into(), render_width.into());
            setup.insert("render_height".into(), render_height.into());
            setup.insert("season".into(), options.season.label().into());
            setup.insert("day_of_year".into(), day_of_year.into());
            setup.insert("model_missing".into(), stage.model_missing.clone().into());
            setup.insert("cloud_layers".into(), options.cloud_layers.into());
        }
        setup.insert(format!("{icao}_buildings"), stage.scenery.is_some().into());
        setup.insert(format!("{icao}_kit"), stage.kit.is_some().into());
        for shot in shots {
            results.push(take(&mut stage, &mut world, shot, dir, options)?);
        }
    }
    let means: Vec<f64> = results.iter().filter_map(|r| r["frame"]["mean_ms"].as_f64()).collect();
    let worst = results.iter().filter_map(|r| r["frame"]["p95_ms"].as_f64()).fold(0.0, f64::max);
    let mean = means.iter().sum::<f64>() / means.len().max(1) as f64;
    println!("bench suite: mean of the shots' means {mean:.2} ms, worst shot's p95 {worst:.2} ms");
    let report = serde_json::json!({
        "setup": setup,
        "day_utc_ms": DAY_MS,
        "frames": options.frames,
        "warm_up": WARM_UP,
        "note": "Twelve fixed shots on 15 October 2026. Each frame is CPU encoding and GPU work in series, \
            waited for; timed once the shot's ground and buildings stopped streaming.",
        "mean_of_means_ms": mean,
        "worst_p95_ms": worst,
        "shots": results,
    });
    std::fs::write(dir.join("suite.json"), serde_json::to_string_pretty(&report)?)?;
    Ok(())
}

/// When `shot` is taken at `airport`, milliseconds since 1970.
pub fn shot_utc(shot: &Shot, airport: &Airport) -> f64 {
    flight::sun_time(airport.lat, airport.lon, DAY_MS, shot.sun_deg)
}

/// The sun's bearing from `at`, radians clockwise from north, at `utc`.
fn sun_bearing(at: [f64; 2], utc: f64) -> f64 {
    let [north, east, _] = vfs_core::geodesy::ned_basis(at[0], at[1]).map(DVec3::from);
    let sun = DVec3::from(sun::direction_ecef(utc));
    sun.dot(east).atan2(sun.dot(north))
}

/// Where `shot`'s aircraft is placed, before its ground has arrived: latitude, longitude and the
/// way it faces, radians.
fn spot(shot: &Shot, airport: &Airport, utc: f64) -> Result<[f64; 3]> {
    let runway = airport
        .runways
        .iter()
        .find(|r| r.id == shot.runway)
        .with_context(|| format!("{} has no runway {}", airport.icao, shot.runway))?;
    Ok(match shot.place {
        Place::Final(nm) => {
            let point = approach_point(runway, nm * 1852.0);
            [point.lat, point.lon, runway.heading]
        }
        Place::TakeOff => [runway.lat, runway.lon, runway.heading],
        Place::Apron => {
            let (at, heading) = kjac_apron(airport)?;
            [at[0], at[1], heading]
        }
        Place::OverDeck(_) => [airport.lat, airport.lon, sun_bearing([airport.lat, airport.lon], utc)],
    })
}

/// `shot`'s start over `surface`, once the ground under [`spot`] has arrived.
fn start(
    shot: &Shot,
    airport: &Airport,
    surface: &vfs_world::SurfaceSnapshot,
    aircraft: &AircraftDefinition,
    shown: &Shown,
    [lat, lon, heading]: [f64; 3],
) -> Result<InitialCondition> {
    match shot.place {
        Place::Final(nm) => flight::on_final(airport, shot.runway, surface, nm * 1852.0),
        Place::TakeOff => flight::runway_start(airport, shot.runway, surface, aircraft),
        Place::Apron => flight::parked_at(lat, lon, heading, surface, aircraft)
            .context("no surface resolves under KJAC's apron"),
        Place::OverDeck(over) => Ok(InitialCondition {
            lat,
            lon,
            altitude_msl: airport.elevation + shown.look.cloud_base + crate::CLOUD_DEPTH_M + over,
            heading,
            airspeed: 95.0 * KNOT,
            fuel: None,
            flight_path: None,
        }),
    }
}

/// Waits for the elevation under `at` to arrive, so a start can stand on it.
fn wait_for_ground(world: &mut world::World, [lat, lon, heading]: [f64; 3]) -> Result<()> {
    let started = Instant::now();
    while !world.terrain().snapshot().ready(lat, lon) {
        ensure!(started.elapsed() < SETTLE_LIMIT, "the ground under the shot never arrived");
        world.update(Some([lat, lon, heading, 0.0]), &[]);
        std::thread::sleep(Duration::from_millis(30));
    }
    Ok(())
}

/// A shot's aircraft as it is held: its state, which aircraft it is, and how its joints stand.
struct Held {
    snapshot: SimulationSnapshot,
    aircraft: AircraftDefinition,
    joints: JointValues,
}

/// Sets everything the frame shows of `held` but the camera, from the left seat if `seat`: the
/// aircraft, its lamps and shadow, the cockpit, the weather, the sky and the airport.
fn dress(stage: &mut Stage, world: &world::World, held: &Held, shown: &Shown, seat: bool, force_place: bool) {
    let Held { snapshot, aircraft, joints } = held;
    let s = &snapshot.sensors;
    let pose = BodyTransform::from_snapshot(snapshot);
    let model = &stage.aircraft;
    model.set_pose(pose);
    model.set_joints(joints.clone());
    model.set_visibility(cockpit::exterior_visibility(seat));
    model.set_emission(lights::exterior(snapshot, aircraft));
    model.set_propeller_blur(propeller_blur(s.rpm));
    model.set_windshield_rain(windshield_rain(s.ias, s.rpm, seat));
    let lamps = lights::beams(
        snapshot,
        aircraft,
        &pose,
        model.centre_of(lights::LANDING_LENS),
        model.centre_of(lights::TAXI_LENS),
        stage.cockpit.as_ref().and_then(cockpit::Cockpit::glareshield_strip),
    );
    if let Some(cockpit) = &mut stage.cockpit {
        // No time step: each needle reads exactly what the held aircraft measures, however many
        // times the shot dresses it.
        cockpit.update(stage.capture.gpu(), snapshot, aircraft, joints, 0.0, seat);
    }
    let surface = world.terrain().snapshot();
    stage.runways.set_surface(Arc::clone(&surface) as Arc<dyn TerrainSampler>);
    let look = &shown.look;
    if let Some(kit) = &mut stage.kit {
        let sun = sun::direction_ecef(s.utc);
        kit.update(&world.airport, surface, sun, look.wind_direction, s.time, force_place);
    }
    let elevation = world.airport.elevation;
    let renderer = stage.capture.renderer_mut();
    renderer.set_lamps(&lamps);
    renderer.set_shadow_focus(Some(shadow_focus(snapshot)));
    cloud_stack::show(renderer, look, elevation, s.location, shown.cirrus, shown.sky.as_ref());
    renderer.set_sidereal_angle(sun::sidereal_angle(s.utc));
    renderer.set_moon(Some(DVec3::from(sun::moon_ecef(s.utc))));
    let (seen, top) = haze(look, look.visibility, elevation);
    renderer.set_visibility(seen, top);
    renderer.set_surface_wind(wind_ecef(look.wind_direction, look.wind_speed, s.location).as_vec3());
    renderer.set_wetness(shown.wet);
    renderer.set_rain(shown.rain);
    renderer.set_snow(shown.snow);
    renderer.set_snow_cover(shown.snow_cover);
}

/// Takes `shot`: places and flies the aircraft, waits for the view to settle, saves the frame and
/// times it. Returns its entry in `suite.json`.
fn take(
    stage: &mut Stage,
    world: &mut world::World,
    shot: &Shot,
    dir: &Path,
    Options { frames, cloud_layers, .. }: Options,
) -> Result<serde_json::Value> {
    let airport = world.airport.clone();
    stage.runways.set_approach(Some(shot.runway.to_owned()));
    let utc = shot_utc(shot, &airport);
    let shown = Shown::of(shot, utc, &airport, cloud_layers)?;
    let spot = spot(shot, &airport, utc)?;
    wait_for_ground(world, spot)?;
    let trainer = vfs_sim::aircraft::trainer_with_systems();
    let surface = world.terrain().snapshot();
    let initial = start(shot, &airport, &surface, &trainer, &shown, spot)?;
    let night = shot.sun_deg < 0.0;
    let (snapshot, aircraft) =
        flight::flown(Arc::clone(&surface), &initial, Weather::default(), utc, FLOWN_S, |trim, aircraft| {
            let mut controls = if night { lit(trim, aircraft) } else { trim };
            match shot.place {
                Place::TakeOff => {
                    (controls.throttle, controls.brake_left, controls.brake_right) = (1.0, 0.0, 0.0)
                }
                Place::Apron => (controls.brake_left, controls.brake_right) = (1.0, 1.0),
                Place::Final(_) | Place::OverDeck(_) => {}
            }
            controls
        })?;
    let mut joints = JointValues::default();
    let (mut propeller, mut wheels) = (0.0, [0.0; 3]);
    joints.step_from_snapshot(&snapshot, &aircraft, 1.0 / 30.0, &mut propeller, &mut wheels);
    if let Some(cockpit) = &mut stage.cockpit {
        cockpit.start_panel(&airport, shot.runway, &snapshot);
    }
    let held = Held { snapshot, aircraft, joints };
    let snapshot = &held.snapshot;
    let seat = shot.camera == Camera::Seat;
    let inputs = |dt: f32| -> FrameInputs {
        match shot.camera {
            Camera::Chase => Chase::default().inputs(snapshot, dt),
            Camera::Seat => SEAT.inputs(snapshot, dt),
        }
    };
    // The view streams in around the aircraft, each frame building more ground, as the captures do.
    let s = &snapshot.sensors;
    let moving = [s.location.lat, s.location.lon, s.track * DEG, s.ground_speed];
    let started = Instant::now();
    let mut quiet = Quiet::default();
    world.link.set_build_time(SETTLE_BUILD_TIME);
    while !quiet.done(Instant::now()) && started.elapsed() < SETTLE_LIMIT {
        world.update(Some(moving), stage.scenery.as_ref().map_or(&[], crate::scenery::Scenery::ground));
        if let Some(scenery) = &mut stage.scenery {
            scenery.update(
                s.location,
                s.track * DEG,
                s.ground_speed,
                !world.settled(),
                None,
                &mut world.data,
            );
        }
        dress(stage, world, &held, &shown, seat, quiet.frames == 0);
        // No time passes in these frames, however many the build takes: nothing moves in them.
        stage.capture.frame(&inputs(0.0))?;
        let settled = world.settled() && stage.scenery.as_ref().is_none_or(crate::scenery::Scenery::settled);
        quiet.frame(settled, Instant::now());
        std::thread::sleep(Duration::from_millis(30));
    }
    world.link.set_build_time(vfs_terrain::BUILD_TIME);
    let settled = quiet.done(Instant::now());
    let settle_s = started.elapsed().as_secs_f64();
    let pending = (!settled).then(|| pending_line(world, stage.scenery.as_ref()));
    match &pending {
        None => println!("{}: settled in {settle_s:.1} s", shot.name),
        Some(what) => println!("{}: not settled after {settle_s:.0} s ({what})", shot.name),
    }
    dress(stage, world, &held, &shown, seat, true);
    // From the first jitter offset and no history, so the shot doesn't depend on how many settle
    // frames came before it; then long frames, so the exposure adapts in a few of them, and two
    // turns of the eight jitter offsets, so the temporal pass converges.
    stage.capture.renderer_mut().restart();
    let mut pixels = Vec::new();
    for _ in 0..16 {
        pixels = stage.capture.frame(&inputs(0.5))?;
    }
    save_png(&dir.join(format!("{}.png", shot.name)), stage.capture.size(), &pixels)?;
    let timed = inputs(1.0 / 60.0);
    let stand_in = calibrate_stand_in(&mut stage.capture, &timed)?;
    for _ in 0..WARM_UP {
        stage.capture.time_frame(&timed)?;
    }
    let ms: Vec<f64> = (0..frames)
        .map(|_| stage.capture.time_frame(&timed).map(|d| d.as_secs_f64() * 1000.0))
        .collect::<Result<_>>()?;
    let frame = summary(&format!("{:<26}", shot.name), ms);
    let passes = pass_times(&mut stage.capture, &timed, WARM_UP, frames)?;
    let at: Geodetic = s.location;
    let sun_now = {
        let [_, _, down] = vfs_core::geodesy::ned_basis(at.lat, at.lon).map(DVec3::from);
        -DVec3::from(sun::direction_ecef(s.utc)).dot(down)
    };
    Ok(serde_json::json!({
        "name": shot.name,
        "airport": airport.icao,
        "runway": shot.runway,
        "place": format!("{:?}", shot.place),
        "camera": format!("{:?}", shot.camera),
        "utc_ms": utc,
        "utc": chrono::DateTime::from_timestamp_millis(utc as i64).map(|t| t.to_rfc3339()),
        "sun_deg": sun_now.asin() / DEG,
        "metar": shot.metar,
        "aircraft": {
            "lat_deg": at.lat / DEG,
            "lon_deg": at.lon / DEG,
            "altitude_msl_m": s.msl,
            "heading_deg": s.heading,
            "ias_kt": s.ias / KNOT,
        },
        "settled": settled,
        "settle_s": settle_s,
        "pending": pending,
        "stand_in": stand_in,
        "frame": frame,
        "gpu_passes": passes.unwrap_or(serde_json::Value::Null),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sun_elevation_deg(airport: &Airport, utc: f64) -> f64 {
        let [_, _, down] = vfs_core::geodesy::ned_basis(airport.lat, airport.lon).map(DVec3::from);
        (-DVec3::from(sun::direction_ecef(utc)).dot(down)).asin() / DEG
    }

    #[test]
    fn the_suite_is_twelve_shots_each_named_once_and_grouped_by_airport() {
        let names: std::collections::BTreeSet<_> = SHOTS.iter().map(|shot| shot.name).collect();
        assert_eq!(names.len(), 12);
        let mut airports: Vec<_> = SHOTS.iter().map(|shot| shot.airport).collect();
        airports.dedup();
        assert_eq!(airports, ["KJAC", "KBOS"], "each airport's shots run together");
        for want in
            ["short-final", "sunset-over-deck", "cockpit-day", "cockpit-night", "apron", "rain-takeoff"]
        {
            assert!(SHOTS.iter().any(|shot| shot.name.ends_with(want)), "the plan's {want} shot");
        }
    }

    #[test]
    fn each_shot_is_taken_the_minute_its_sun_comes_down_to_its_elevation() {
        for shot in &SHOTS {
            let airport = world::airport(shot.airport).expect("airport");
            let utc = shot_utc(shot, &airport);
            assert!((DAY_MS..DAY_MS + 1.5 * 86_400_000.0).contains(&utc), "{}", shot.name);
            let now = sun_elevation_deg(&airport, utc);
            let minute_before = sun_elevation_deg(&airport, utc - 60_000.0);
            assert!(
                now < shot.sun_deg && minute_before >= shot.sun_deg,
                "{}: {now} then {minute_before}",
                shot.name
            );
            assert!(now < minute_before, "{}: the sun is going down", shot.name);
        }
    }

    #[test]
    fn each_shot_s_weather_reads_and_its_aircraft_has_a_place() {
        for shot in &SHOTS {
            let airport = world::airport(shot.airport).expect("airport");
            let utc = shot_utc(shot, &airport);
            let shown = Shown::of(shot, utc, &airport, false).expect("weather");
            let [lat, lon, heading] = spot(shot, &airport, utc).expect("spot");
            let from = vfs_world::airports::metres_per_radian(airport.lat);
            let away = ((lat - airport.lat) * from[0]).hypot((lon - airport.lon) * from[1]);
            assert!(away < 10_000.0 && heading.is_finite(), "{}: {away} m from {}", shot.name, airport.icao);
            match shot.metar {
                Some(KJAC_RAIN) => {
                    assert!(
                        shown.rain > 0.0 && shown.wet > 0.0 && shown.look.cloud_coverage == 1.0,
                        "{}",
                        shot.name
                    );
                }
                Some(_) => assert!(shown.look.cloud_coverage == 1.0 && shown.rain == 0.0, "{}", shot.name),
                None => assert_eq!((shown.wet, shown.rain, shown.look.cloud_coverage), (0.0, 0.0, 0.18)),
            }
        }
    }

    #[test]
    fn the_layered_shots_have_two_layers_and_three_over_their_aircraft() {
        for (shot, layers) in LAYERED.iter().zip([2, 3]) {
            assert_eq!(shot.airport, SHOTS[SHOTS.len() - 1].airport, "taken with the last airport's");
            let airport = world::airport(shot.airport).expect("airport");
            let utc = shot_utc(shot, &airport);
            let sky = Shown::of(shot, utc, &airport, true).expect("weather").sky.expect("layers");
            assert_eq!((sky.layers.len(), sky.cirrus), (layers, None), "{}", shot.name);
        }
    }

    #[test]
    fn the_sunset_shot_flies_west_into_a_sun_just_over_the_deck() {
        let shot = SHOTS.iter().find(|shot| shot.name.ends_with("sunset-over-deck")).expect("shot");
        let airport = world::airport(shot.airport).expect("airport");
        let utc = shot_utc(shot, &airport);
        let [_, _, heading] = spot(shot, &airport, utc).expect("spot");
        let bearing = heading.to_degrees().rem_euclid(360.0);
        assert!(
            (230.0..280.0).contains(&bearing),
            "the October sun sets in the west-south-west, not {bearing}"
        );
        let elevation = sun_elevation_deg(&airport, utc);
        assert!((0.5..1.0).contains(&elevation), "{elevation}");
    }
}
