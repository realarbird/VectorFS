//! The tick atmosphere fix's identity gates (docs/design/m7-tick-cost-proposal.md, "The reviews,
//! and the frozen gates"), committed before the fix's code. Gate 2 holds the pressure-to-altitude
//! inversion to today's bisection, kept here as the reference. Gate 4 holds every frame five
//! flights publish to digests recorded on the base commit. Test-only.
use crate::{
    aerodynamics::{evaluate_forces, evaluate_forces_internal},
    aircraft::{trainer_m7_ground, trainer_with_systems},
    atmosphere::{
        CEILING_PRESSURE_PA, FLOOR_PRESSURE_PA, altitude_from_pressure_with_qnh, isa, isa_pressure,
        isa_temperature, isa_with_qnh, isa_without_viscosity,
    },
    engine::SimulationEngine,
    ground::pilot::{CircuitScript, TaxiScript, pose},
    sensors::read_sensors_with_force,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state_with_systems},
};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use vfs_core::{
    geodesy::{from_ecef, ned_basis, to_ecef},
    math::{DEG, dot, sub},
    systems::SystemsInitialCondition,
    types::{
        AircraftDefinition, Controls, EnvironmentSnapshot, SimulationSnapshot, SimulationState, VerticalMode,
        Weather,
    },
};

/// Standard QNH, hPa.
const STANDARD: f64 = 1013.25;
/// atmosphere.rs's Earth radius and layer bases (geopotential), m.
const RE: f64 = 6356766.0;
const BASES: [f64; 8] = [0.0, 11000.0, 20000.0, 32000.0, 47000.0, 51000.0, 71000.0, 84852.0];

/// Today's bisection, the reference: 48 halvings of [−1 000, 86 000] m, each decided on the full
/// ISA's pressure, exactly as `altitude_from_pressure_with_qnh` was before the fix.
fn reference(pressure: f64, qnh_hpa: f64) -> f64 {
    let mut lo = -1000.0;
    let mut hi = 86000.0;
    for _ in 0..48 {
        let mid = (lo + hi) / 2.0;
        if isa_with_qnh(mid, 0.0, qnh_hpa).pressure > pressure {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

/// Gate 2's QNHs, hPa: standard and an ulp either side, 940 and 1 060, and the extremes a caller
/// of the public inversion can pass.
fn qnhs() -> Vec<f64> {
    vec![
        STANDARD,
        STANDARD.next_up(),
        STANDARD.next_down(),
        940.0,
        1060.0,
        0.0,
        -0.0,
        -1013.25,
        1e-305,
        1e305,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ]
}

/// 1 001 altitudes `step` apart from `from`, m.
fn spaced(from: f64, step: f64) -> Vec<f64> {
    (0..=1000).map(|i| from + step * f64::from(i)).collect()
}

/// Each layer boundary's geometric altitude and 3 ulp either side of it, m.
fn boundaries() -> Vec<f64> {
    BASES
        .iter()
        .flat_map(|&h| {
            let z = RE * h / (RE - h);
            let mut below = z;
            let mut above = z;
            let mut out = vec![z];
            for _ in 0..3 {
                below = below.next_down();
                above = above.next_up();
                out.extend([below, above]);
            }
            out
        })
        .collect()
}

/// Gate 2's altitudes: every `stride`th of the two spaced lists, and every boundary.
fn altitudes(stride: usize) -> Vec<f64> {
    let mut out: Vec<f64> = spaced(-1000.0, 87.0).into_iter().step_by(stride).collect();
    out.extend(spaced(-500.0, 3.0).into_iter().step_by(stride));
    out.extend(boundaries());
    out
}

/// The targets at one QNH: the ISA pressure at each altitude and an ulp either side of it (these
/// bring the last halvings into the approximation's band), then the special pressures.
fn targets(qnh: f64, altitudes: &[f64]) -> Vec<f64> {
    let mut out = Vec::new();
    for &z in altitudes {
        let p = isa_with_qnh(z, 0.0, qnh).pressure;
        out.extend([p.next_down(), p, p.next_up()]);
    }
    let floor = isa(-1000.0, 0.0).pressure;
    let ceiling = isa(86000.0, 0.0).pressure;
    out.extend([
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.0,
        -0.0,
        -1.0,
        -101325.0,
        5e-324,
        1e-300,
        1e300,
        f64::MAX,
        floor.next_down(),
        floor,
        floor.next_up(),
        ceiling.next_down(),
        ceiling,
        ceiling.next_up(),
    ]);
    out
}

/// SplitMix64, for gate 2's random pairs.
struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [a, b), from the top 53 bits.
    fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * ((self.next() >> 11) as f64 / 9_007_199_254_740_992.0)
    }
}

/// Gate 2's comparisons so far, and the ones that differed.
#[derive(Default)]
struct Tally {
    compared: usize,
    failures: Vec<String>,
}

impl Tally {
    /// One comparison, `what` naming it if it failed.
    fn same(&mut self, ok: bool, what: impl FnOnce() -> String) {
        self.compared += 1;
        if !ok {
            self.failures.push(what());
        }
    }

    /// One comparison of bits.
    fn check(&mut self, got: f64, want: f64, what: impl FnOnce() -> String) {
        self.same(got.to_bits() == want.to_bits(), || {
            format!("{}: {got:e} ({:016x}) vs {want:e} ({:016x})", what(), got.to_bits(), want.to_bits())
        });
    }

    fn inversion(&mut self, pressure: f64, qnh: f64) {
        self.check(altitude_from_pressure_with_qnh(pressure, qnh), reference(pressure, qnh), || {
            format!("p {pressure:e} ({:016x}) qnh {qnh:e} ({:016x})", pressure.to_bits(), qnh.to_bits())
        });
    }

    fn finish(self, gate: &str) {
        println!("{gate}: {} comparisons, {} different", self.compared, self.failures.len());
        assert!(
            self.failures.is_empty(),
            "{} of {} comparisons differ; the first: {:#?}",
            self.failures.len(),
            self.compared,
            &self.failures[..self.failures.len().min(10)]
        );
    }
}

/// Gate 2's sensor read: for three states at QNH 1 013.25, an ulp either side, and 1e-10 hPa
/// either side, the indicated altitude is the reference at that QNH and the pressure altitude the
/// reference at standard, both on the evaluated static pressure. The 1e-10 hPa QNHs were added
/// after gate 5's run, on review (bus `6e3f8789`): one ulp off, the shared inversion gives the
/// same bits as the inversion at that QNH, so only a QNH between one ulp and 1e-9 hPa from
/// standard can catch the shared inversion taken within 1e-9 of it.
fn sensor_read(tally: &mut Tally) {
    let a = trainer_with_systems();
    for (altitude_msl, airspeed) in [(1.35, 0.0), (1000.0, 50.0), (3000.0, 55.0)] {
        for qnh in [STANDARD, STANDARD.next_up(), STANDARD.next_down(), STANDARD + 1e-10, STANDARD - 1e-10] {
            let env = environment(Weather { qnh, ..Weather::default() });
            let initial = InitialCondition {
                lat: START_LAT,
                lon: START_LON,
                altitude_msl,
                airspeed,
                ..Default::default()
            };
            let (s, c) =
                create_state_with_systems(&a, &env, &initial, 0.04, SystemsInitialCondition::Running)
                    .expect("initial state");
            let frame = read_sensors_with_force(&s, &c, &env, &a, None).expect("sensors");
            let pressure = evaluate_forces(&s, &c, &env, &a).expect("forces").atmosphere.pressure;
            let at = || format!("sensor read at {altitude_msl} m, qnh {qnh:e} ({:016x})", qnh.to_bits());
            tally
                .check(frame.altitude_indicated, reference(pressure, qnh), || format!("{}: indicated", at()));
            tally.check(frame.pressure_altitude, reference(pressure, STANDARD), || {
                format!("{}: pressure altitude", at())
            });
        }
    }
}

/// Gate 2 with every `stride`th spaced altitude and the first `random` random pairs.
fn gate_2(stride: usize, random: usize) {
    let altitudes = altitudes(stride);
    let mut tally = Tally::default();
    for qnh in qnhs() {
        for pressure in targets(qnh, &altitudes) {
            tally.inversion(pressure, qnh);
        }
    }
    let mut r = SplitMix(0x7469_636B);
    for _ in 0..random {
        let qnh = r.uniform(940.0, 1060.0);
        let altitude = r.uniform(-1000.0, 86000.0);
        let other = r.uniform(940.0, 1060.0);
        tally.inversion(isa_with_qnh(altitude, 0.0, other).pressure, qnh);
    }
    sensor_read(&mut tally);
    tally.finish("gate 2");
}

#[test]
fn gate_2_inversion_subset() {
    gate_2(10, 500);
}

#[test]
#[ignore = "gate 2's whole sweep: run in release for the review"]
fn gate_2_inversion_whole_sweep() {
    gate_2(1, 20_000);
}

/// Gate 3's force states: gate 2's three, and gate 4's starts, each through the legacy view the
/// engine evaluates (no flight model).
fn force_states() -> Vec<(AircraftDefinition, EnvironmentSnapshot, SimulationState, Controls)> {
    let gusty = gusty();
    let mut out = Vec::new();
    let mut add =
        |aircraft: AircraftDefinition, weather: Weather, altitude_msl: f64, airspeed: f64, alpha: f64| {
            let env = environment(weather);
            let initial = InitialCondition {
                lat: START_LAT,
                lon: START_LON,
                altitude_msl,
                airspeed,
                fuel: Some(144.0),
                ..Default::default()
            };
            let (mut s, c) =
                create_state_with_systems(&aircraft, &env, &initial, alpha, SystemsInitialCondition::Running)
                    .expect("initial state");
            s.flight_model = None;
            out.push((AircraftDefinition { flight_model: None, ..aircraft }, env, s, c));
        };
    for (altitude_msl, airspeed) in [(1.35, 0.0), (1000.0, 50.0), (3000.0, 55.0)] {
        add(trainer_with_systems(), Weather::default(), altitude_msl, airspeed, 0.04);
    }
    add(trainer_m7_ground(), Weather::default(), START_HEIGHT_M, 0.0, 0.0);
    add(trainer_with_systems(), Weather::default(), START_HEIGHT_M, 0.0, 0.0);
    add(trainer_with_systems(), Weather { qnh: 1002.5, temperature_delta: 8.0, ..gusty }, 1000.0, 50.0, 0.04);
    add(trainer_with_systems(), gusty, 1000.0, 50.0, 0.04);
    add(
        trainer_m7_ground(),
        Weather { qnh: 1021.3, temperature_delta: -12.0, ..Weather::default() },
        START_HEIGHT_M,
        0.0,
        0.0,
    );
    out
}

/// Gate 3 with every `stride`th spaced altitude: the ISA variants against `isa_with_qnh`, the
/// rate's constant bounds against `isa`, and the crate's force evaluation against the public one.
fn gate_3(stride: usize) {
    let mut zs = altitudes(stride);
    zs.extend([-2000.0, 90000.0, 0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY]);
    let mut tally = Tally::default();
    for &z in &zs {
        tally.check(isa_temperature(z), isa(z, 0.0).temperature, || format!("temperature-only at {z:e} m"));
        for dt in [-30.0, 0.0, 25.0] {
            for qnh in qnhs() {
                let at = || format!("{z:e} m ({:016x}), {dt} K, qnh {qnh:e}", z.to_bits());
                let full = isa_with_qnh(z, dt, qnh);
                let lean = isa_without_viscosity(z, dt, qnh);
                tally.check(isa_pressure(z, dt, qnh), full.pressure, || format!("{}: pressure-only", at()));
                tally.check(lean.pressure, full.pressure, || format!("{}: pressure", at()));
                tally.check(lean.temperature, full.temperature, || format!("{}: temperature", at()));
                tally.check(lean.density, full.density, || format!("{}: density", at()));
                tally.check(lean.sound_speed, full.sound_speed, || format!("{}: sound speed", at()));
                tally.same(lean.viscosity.is_nan(), || format!("{}: viscosity {:e}", at(), lean.viscosity));
            }
        }
    }
    tally.check(FLOOR_PRESSURE_PA, isa(-1000.0, 0.0).pressure, || "the floor".into());
    tally.check(CEILING_PRESSURE_PA, isa(86000.0, 0.0).pressure, || "the ceiling".into());
    for (i, (a, env, s, c)) in force_states().iter().enumerate() {
        let public = evaluate_forces(s, c, env, a).expect("forces");
        let mut internal = evaluate_forces_internal(s, c, env, a).expect("forces");
        tally.same(internal.atmosphere.viscosity.is_nan(), || format!("force state {i}: viscosity"));
        internal.atmosphere.viscosity = public.atmosphere.viscosity;
        let (internal, public) =
            (serde_json::to_string(&internal).unwrap(), serde_json::to_string(&public).unwrap());
        tally.same(internal == public, || format!("force state {i}: {internal} vs {public}"));
    }
    tally.finish("gate 3");
}

#[test]
fn gate_3_isa_variants_subset() {
    gate_3(10);
}

#[test]
#[ignore = "gate 3's whole sweep: run in release for the review"]
fn gate_3_isa_variants_whole_sweep() {
    gate_3(1);
}

/// m7_tick_cost's start (the replay gate's world): its origin, 70 m south of 40.05 N, 75 W, and
/// the CG's height parked there, m.
const START_LAT: f64 = 40.05 * DEG - 70.0 / 6_361_867.0;
const START_LON: f64 = -75.0 * DEG;
const START_HEIGHT_M: f64 = 1.32;

/// F3's and F4's wind.
fn gusty() -> Weather {
    Weather { wind_direction: 240.0, wind_speed: 8.0, gust: 3.0, turbulence: 0.3, ..Weather::default() }
}

fn environment(weather: Weather) -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(START_LAT, START_LON, 0.0)),
        weather,
        utc: 1793545200000.0,
        turbulence_seed: 172,
    }
}

/// A flight's published frames: a SHA-256 over each snapshot `step()` returned, serialized, and
/// their count.
#[derive(Default)]
struct Frames {
    hash: Sha256,
    ticks: u64,
}

impl Frames {
    fn add(&mut self, snapshot: &SimulationSnapshot) {
        self.hash.update(serde_json::to_vec(snapshot).expect("snapshot"));
        self.ticks += 1;
    }

    fn digest(self) -> String {
        format!("{} ticks {:x}", self.ticks, self.hash.finalize())
    }
}

/// m7_tick_cost's flight: parked on the analytic plane with the systems running and the wheels
/// stopped; the taxi script's run-up and taxi (60 s); then, if `circuit`, the circuit script to
/// a stop, its clock starting where the taxi ends.
fn scripted(aircraft: AircraftDefinition, weather: Weather, circuit_too: bool) -> String {
    let env = environment(weather);
    let condition = InitialCondition {
        lat: START_LAT,
        lon: START_LON,
        altitude_msl: START_HEIGHT_M,
        heading: 0.0,
        fuel: Some(144.0),
        ..Default::default()
    };
    let (mut state, running) =
        create_state_with_systems(&aircraft, &env, &condition, 0.0, SystemsInitialCondition::Running)
            .expect("initial state");
    state.velocity = [0.0; 3];
    state.wheels = [0.0; 3];
    let mut engine = SimulationEngine::from_state(env, state, running, aircraft).expect("engine");
    engine.paused = false;
    let origin = to_ecef(START_LAT, START_LON, 0.0);
    let [north, _, _] = ned_basis(START_LAT, START_LON);
    let (mut taxi, mut circuit) = (TaxiScript::default(), CircuitScript::default());
    let mut circuit_from = None;
    let mut frames = Frames::default();
    loop {
        let s = &engine.state;
        let p = pose(s, &engine.environment);
        let t = s.time;
        let c = if t < TaxiScript::SECONDS {
            let at = from_ecef(s.position);
            taxi.controls(&p, dot(sub(to_ecef(at.lat, at.lon, 0.0), origin), north), t)
        } else {
            if !circuit_too {
                break;
            }
            let from = *circuit_from.get_or_insert(t);
            if circuit.done(&p, t - from) {
                break;
            }
            circuit.controls(&p, t - from)
        };
        engine.set_controls(Controls { systems: running.systems, ..c }).expect("controls");
        let snapshot = engine.step().expect("step");
        assert!(!snapshot.paused, "paused at tick {}: {:?}", engine.ticks(), engine.pause_reason);
        assert!(!snapshot.state.crashed, "crashed at tick {}", engine.ticks());
        frames.add(&snapshot);
    }
    frames.digest()
}

/// The systems trainer started at 1 000 m and 50 m/s as the systems tests start it, throttle
/// 0.6, with the autopilot holding a heading 20 degrees right and 120 m above the start, 60 s.
fn autopilot(weather: Weather) -> String {
    let a = trainer_with_systems();
    let env = environment(weather);
    let initial = InitialCondition {
        lat: START_LAT,
        lon: START_LON,
        altitude_msl: 1000.0,
        airspeed: 50.0,
        ..Default::default()
    };
    let (s, mut c) = create_state_with_systems(&a, &env, &initial, 0.04, SystemsInitialCondition::Running)
        .expect("initial state");
    c.throttle = 0.6;
    let mut engine = SimulationEngine::from_state(env, s, c, a).expect("engine");
    engine.paused = false;
    let first = engine.snapshot().expect("snapshot").sensors;
    engine.ap.enabled = true;
    engine.ap.heading_hold = true;
    engine.ap.heading = (first.heading + 20.0) % 360.0;
    engine.ap.vertical_mode = VerticalMode::Altitude;
    engine.ap.altitude = first.altitude_indicated + 120.0;
    let mut frames = Frames::default();
    for _ in 0..7200 {
        let snapshot = engine.step().expect("step");
        assert!(!snapshot.paused && !snapshot.state.crashed, "tick {}", engine.ticks());
        assert!(snapshot.autopilot.enabled, "the autopilot dropped at tick {}", engine.ticks());
        frames.add(&snapshot);
    }
    frames.digest()
}

/// Gate 4's digests, recorded by this test on the base commit (the lead's lane at
/// 7ce236683147b4097644522b2ac43a821a558ba0), before the fix's code. The pilot script reads
/// std's `asin` and `atan2`, so they hold for x86_64 Linux only.
const FRAMES: [(&str, &str); 5] = [
    ("F1", "16786 ticks c6182451521df0fddd00347e89a1c9ce2c203c5fc8fb3aaf332595b61cce5f8e"),
    ("F2", "16728 ticks c83afa56e6864a151c33d680d927ee7ccf760249dc367ba75bea9ce567c7bbc3"),
    ("F3", "7200 ticks 71c8b61bfaf57deca72d1b804e25e30d906a430a0de0959c9188be570a025041"),
    ("F4", "7200 ticks e71be497a12447e92fc6337f2de5471a6c75fd33cdedf0b04a1e4058b1302fce"),
    ("F5", "7201 ticks 782cec849f17ebf89e04d7b1d24dab90af15dd2632b1b48075491ea2b535b4a0"),
];

/// One of gate 4's flights, returning its digest.
type Flight = Box<dyn FnOnce() -> String + Send>;

#[test]
#[ignore = "gate 4: minutes; run in release for the review"]
fn gate_4_published_frames_are_unchanged() {
    // The pilot scripts read std's `asin` and `atan2`, so the digests hold where they were
    // recorded. Elsewhere the test compiles, so the Windows and macOS lints see its helpers used,
    // and returns.
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        eprintln!("gate 4: the digests were recorded on x86_64 Linux; not run here");
        return;
    }
    let gusty = gusty();
    let flights: [(&str, Flight); 5] = [
        ("F1", Box::new(|| scripted(trainer_m7_ground(), Weather::default(), true))),
        ("F2", Box::new(|| scripted(trainer_with_systems(), Weather::default(), true))),
        ("F3", Box::new(move || autopilot(Weather { qnh: 1002.5, temperature_delta: 8.0, ..gusty }))),
        ("F4", Box::new(move || autopilot(gusty))),
        (
            "F5",
            Box::new(|| {
                scripted(
                    trainer_m7_ground(),
                    Weather { qnh: 1021.3, temperature_delta: -12.0, ..Weather::default() },
                    false,
                )
            }),
        ),
    ];
    let got: Vec<(&str, String)> = std::thread::scope(|scope| {
        let running: Vec<_> = flights.into_iter().map(|(name, fly)| (name, scope.spawn(fly))).collect();
        running.into_iter().map(|(name, flight)| (name, flight.join().expect("flight"))).collect()
    });
    for (name, digest) in &got {
        println!("{name}: {digest}");
    }
    for ((name, got), (_, want)) in got.iter().zip(FRAMES) {
        assert_eq!(got, want, "{name}'s published frames differ from the base commit's");
    }
}
