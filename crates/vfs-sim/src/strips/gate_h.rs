//! Gate H, the strips' flight harness (docs/design/m7-strip-step4.md, "Gate H"), and the states
//! it shares with slice gate 6. Written and committed before step 4's code, and run once.
//!
//! The states: the trainer at sea level ISA over the analytic terrain 10 km below, in still air,
//! so no gear touches and neither model's ground effect acts; full fuel (144 kg) unless an item
//! says otherwise. "To the bit" compares `to_bits`.
use std::sync::Arc;

use vfs_core::flight_model::StripAerodynamicsState;
use vfs_core::geodesy::{EARTH_RATE, from_ecef, ned_quaternion, to_ecef};
use vfs_core::math::{DEG, Vec3, add, cross, max, q_euler, qmul, qnormalize, rotate, sub, unrotate};
use vfs_core::types::{
    Controls, EnvironmentSnapshot, ForceResult, SimulationState, Weather, neutral_controls,
};

use super::flight::{
    Fault, Flight, FlightError, Harness, capturing_stages, trim_strips, trim_with, with_fault,
    with_legacy_forces,
};
use super::lag::advance;
use crate::aerodynamics::{evaluate_forces_internal, evaluate_forces_without_airframe, mass_properties};
use crate::aircraft::trainer;
use crate::dynamics::{PHYSICS_DT, PackedState, derivatives, pack, unpack};
use crate::terrain::AnalyticTerrain;
use crate::trim::{InitialCondition, create_state, trim_aircraft};

/// A knot, m/s.
pub(crate) const KT: f64 = 1852.0 / 3600.0;
/// Gate 6's two loadings' fuel, kg (the lead's answer 3): full, and light.
pub(crate) const FULL_FUEL: f64 = 144.0;
pub(crate) const LIGHT_FUEL: f64 = 5.0;
const LAT: f64 = 40.05 * DEG;
const LON: f64 = -75.0 * DEG;

/// Sea level ISA, still air, the analytic terrain 10 km below.
pub(crate) fn env() -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(LAT, LON, -10_000.0)),
        weather: Weather::default(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    }
}

/// A trim's initial condition: heading north at sea level, `kt` indicated, on a `path_deg` path.
pub(crate) fn condition(kt: f64, fuel: f64, path_deg: f64) -> InitialCondition {
    InitialCondition {
        lat: LAT,
        lon: LON,
        altitude_msl: 0.0,
        heading: 0.0,
        airspeed: kt * KT,
        fuel: Some(fuel),
        flight_path: Some(path_deg * DEG),
    }
}

pub(crate) fn the_harness() -> Harness {
    Harness::trainer().expect("the harness builds")
}

/// The packed state, the time and the flags, as bits. The systems and the flight model are
/// asserted absent: the harness has neither.
pub(crate) fn state_bits(s: &SimulationState) -> Vec<u64> {
    assert!(s.systems.is_none() && s.flight_model.is_none(), "no systems and no flight model");
    let mut v: Vec<u64> = pack(s).iter().map(|x| x.to_bits()).collect();
    v.extend([s.time.to_bits(), u64::from(s.contact_mode), u64::from(s.crashed), u64::from(s.rng)]);
    v
}

pub(crate) fn memory_bits(m: &StripAerodynamicsState) -> Vec<u64> {
    let mut v = vec![m.tail_downwash_mps.len() as u64, m.fin_sidewash_mps.len() as u64];
    v.extend(m.tail_downwash_mps.iter().chain(&m.fin_sidewash_mps).map(|x| x.to_bits()));
    v
}

fn flight_bits(f: &Flight) -> (Vec<u64>, Vec<u64>) {
    (state_bits(&f.state), memory_bits(&f.memory))
}

fn controls_bits(c: &Controls) -> Vec<u64> {
    assert!(c.systems.is_none(), "no systems");
    [c.elevator, c.aileron, c.rudder, c.throttle, c.trim, c.flaps, c.brake_left, c.brake_right]
        .iter()
        .map(|x| x.to_bits())
        .collect()
}

/// The strips' trim at `kt`, flaps 0, full fuel, level.
pub(crate) fn trimmed(h: &Harness, env: &EnvironmentSnapshot, kt: f64) -> (Flight, Controls) {
    let mut scratch = h.scratch();
    let (flight, controls, _) =
        trim_strips(h, env, &condition(kt, FULL_FUEL, 0.0), 0.0, &mut scratch).expect("the strips trim");
    (flight, controls)
}

// ---------------------------------------------------------------------------------------------
// Item 1: the split.

/// Every field of a force result but the force, the moment and the stall, as bits.
fn bits_but_loads(f: &ForceResult) -> Vec<u64> {
    let m = &f.atmosphere;
    let mut v =
        vec![f.mass, f.tas, f.alpha, f.beta, f.dynamic_pressure, f.thrust, f.fuel_flow, f.rpm_derivative];
    v.extend(f.cg);
    v.extend(f.inertia);
    v.extend(f.gear_loads);
    v.extend(f.wheel_derivatives);
    v.extend(f.friction_derivatives);
    v.extend(f.friction_rates);
    v.extend(f.friction_targets);
    v.push(f.agl);
    v.extend([m.pressure, m.temperature, m.density, m.sound_speed, m.viscosity]);
    v.extend(f.wind);
    v.iter().map(|x| x.to_bits()).collect()
}

/// An airborne state at `kt` true, α, β and bank in degrees, body rates `rates` (rad/s, earth's
/// added), the propeller at `rpm`, the surfaces at small deflections and the flaps at `flaps`.
fn airborne(
    env: &EnvironmentSnapshot,
    kt: f64,
    (alpha, beta, bank): (f64, f64, f64),
    rates: Vec3,
    (throttle, rpm, flaps): (f64, f64, f64),
) -> (SimulationState, Controls) {
    let a = trainer();
    let mut s = create_state(&a, env, &condition(kt, FULL_FUEL, 0.0), 0.0).expect("a state");
    let attitude =
        qmul(ned_quaternion(LAT, LON).expect("the NED frame"), q_euler(bank * DEG, alpha * DEG, 0.0));
    let (al, be, v) = (alpha * DEG, beta * DEG, kt * KT);
    let body = [
        v * vfs_core::fdlibm::oracle::cos(al) * vfs_core::fdlibm::oracle::cos(be),
        v * vfs_core::fdlibm::oracle::sin(be),
        v * vfs_core::fdlibm::oracle::sin(al) * vfs_core::fdlibm::oracle::cos(be),
    ];
    s.attitude = attitude;
    s.velocity = rotate(attitude, body);
    s.omega = add(rates, unrotate(attitude, EARTH_RATE));
    s.rpm = rpm;
    let l = &a.limits;
    s.surfaces = [0.05 * l.elevator, 0.02 * l.aileron, -0.03 * l.rudder, flaps * l.flaps];
    let c = Controls {
        throttle,
        flaps,
        trim: 0.1,
        elevator: 0.05,
        aileron: 0.02,
        rudder: -0.03,
        ..neutral_controls()
    };
    (s, c)
}

/// On its gear on the analytic plane at sea level, level, rolling at 10 kt, every gear
/// compressed by at least 3 cm.
pub(crate) fn on_the_gear() -> (EnvironmentSnapshot, SimulationState, Controls) {
    let a = trainer();
    let env = EnvironmentSnapshot { terrain: Arc::new(AnalyticTerrain::new(LAT, LON, 0.0)), ..env() };
    let mut s = create_state(&a, &env, &condition(10.0, FULL_FUEL, 0.0), 0.0).expect("a state");
    let attitude = qmul(ned_quaternion(LAT, LON).expect("the NED frame"), q_euler(0.0, 0.0, 0.0));
    let cg = mass_properties(&a, FULL_FUEL).cg;
    let ground = env.terrain.sample(LAT, LON).height_ellipsoid;
    // Body z is down, level: a gear's contact clears the plane at CG height ground + radius +
    // (z − z_cg).
    let lowest =
        a.gear.iter().map(|g| ground + g.radius + (g.position[2] - cg[2])).fold(f64::INFINITY, f64::min);
    s.attitude = attitude;
    s.position = to_ecef(LAT, LON, lowest - 0.03);
    s.velocity = rotate(attitude, [10.0 * KT, 0.0, 0.0]);
    s.omega = unrotate(attitude, EARTH_RATE);
    s.rpm = 1200.0;
    s.wheels = std::array::from_fn(|i| 10.0 * KT / a.gear[i].radius);
    let c = Controls { throttle: 0.3, ..neutral_controls() };
    (env, s, c)
}

/// A state in the air for item 1: its name, state and controls, whether it's at altitude, and
/// whether its throttle is 0.
pub(crate) type Case = (&'static str, SimulationState, Controls, bool, bool);

/// Item 1's states in the air. The fitting tool's gate F2 evaluates them too.
pub(crate) fn cases(env: &EnvironmentSnapshot) -> Vec<Case> {
    let mut cases = vec![];
    let level = |kt, alpha, rates, rpm| airborne(env, kt, (alpha, 0.0, 0.0), rates, (0.7, rpm, 0.0));
    let (s, c) = level(60.0, 6.0, [0.01, 0.02, -0.01], 2300.0);
    cases.push(("level 60 kt", s, c, true, false));
    let (s, c) = level(120.0, 0.0, [-0.02, 0.01, 0.03], 2600.0);
    cases.push(("level 120 kt", s, c, true, false));
    let (s, c) = airborne(env, 90.0, (3.0, 0.0, 30.0), [0.05, 0.03, 0.08], (0.0, 1800.0, 0.0));
    cases.push(("30° bank, 90 kt", s, c, true, true));
    let (s, c) = airborne(env, 90.0, (3.0, 10.0, 0.0), [-0.1, 0.02, -0.05], (0.0, 1800.0, 0.0));
    cases.push(("β 10°, 90 kt", s, c, true, true));
    let (s, c) = airborne(env, 70.0, (4.0, 0.0, 0.0), [0.02, -0.03, 0.01], (0.7, 2500.0, 1.0));
    cases.push(("flaps 30, 70 kt", s, c, true, false));
    cases
}

#[test]
fn gate_h_1_the_split_is_the_legacy_without_its_airframe() {
    let a = trainer();
    let env = env();
    let cases = cases(&env);
    let (ground_env, s, c) = on_the_gear();

    let mut failures = vec![];
    let mut check =
        |name: &str, env: &EnvironmentSnapshot, s: &SimulationState, c: &Controls, alt: bool, idle: bool| {
            let legacy = evaluate_forces_internal(s, c, env, &a).expect("the legacy's forces");
            let without = evaluate_forces_without_airframe(s, c, env, &a).expect("the split's forces");
            if bits_but_loads(&legacy) != bits_but_loads(&without) {
                failures.push(format!("{name}: a field other than the loads differs"));
            }
            if without.stall.to_bits() != 0.0f64.to_bits() {
                failures.push(format!("{name}: stall {}", without.stall));
            }
            if alt {
                let want = [legacy.thrust, 0.0, 0.0];
                if without.force.iter().zip(want).any(|(g, w)| g.to_bits() != w.to_bits()) {
                    failures.push(format!("{name}: force {:?}, want {want:?}", without.force));
                }
                let omega = sub(s.omega, unrotate(s.attitude, EARTH_RATE));
                let gyro = cross(omega, [(a.prop_inertia * s.rpm * std::f64::consts::PI) / 30.0, 0.0, 0.0]);
                // At throttle 0 the torque is +0, so the moment starts at [−0, 0, 0] as the
                // legacy writes it; otherwise only y and z are known.
                let want = sub([-0.0, 0.0, 0.0], gyro);
                let axes = if idle { 0..3 } else { 1..3 };
                for i in axes {
                    if without.moment[i].to_bits() != want[i].to_bits() {
                        failures.push(format!("{name}: moment[{i}] {} want {}", without.moment[i], want[i]));
                    }
                }
            } else if !legacy.gear_loads.iter().all(|&l| l > 0.0) {
                failures.push(format!("{name}: not on its gear, loads {:?}", legacy.gear_loads));
            }
            println!(
                "item 1, {name}: thrust {:.6} N, gear loads {:.3?} N, legacy stall {:.6}",
                legacy.thrust, legacy.gear_loads, legacy.stall
            );
        };
    for (name, s, c, alt, idle) in &cases {
        check(name, &env, s, c, *alt, *idle);
    }
    check("on the gear, 10 kt", &ground_env, &s, &c, false, false);
    assert!(failures.is_empty(), "{failures:#?}");
}

// ---------------------------------------------------------------------------------------------
// Items 2 and 3: one step, and the stages read m₀.

/// The disturbed start: the 90 kt trim with q 0.2 rad/s added, the air turned 5° to the right
/// (β 5°), and the aileron at 0.3; the memory is the trim's.
pub(crate) fn disturbed(f: &Flight, c: &Controls) -> (Flight, Controls) {
    let mut s = f.state.clone();
    let body = unrotate(s.attitude, s.velocity);
    let (sb, cb) = (vfs_core::fdlibm::oracle::sin(5.0 * DEG), vfs_core::fdlibm::oracle::cos(5.0 * DEG));
    // Rotate the body velocity about body z by β 5°: the side component becomes |v_xy| sin β.
    let turned = [body[0] * cb - body[1] * sb, body[0] * sb + body[1] * cb, body[2]];
    s.velocity = rotate(s.attitude, turned);
    s.omega = add(s.omega, [0.0, 0.2, 0.0]);
    (Flight { state: s, memory: f.memory.clone() }, Controls { aileron: 0.3, ..*c })
}

/// The test's own RK4 step: `rk4`'s formula, each stage the harness's derivatives at the memory
/// m₀ of the step's start; then the accepted state as `advance_core` makes it, and the memory
/// advanced to the accepted state's targets.
fn own_step(h: &Harness, env: &EnvironmentSnapshot, start: &Flight, c: &Controls) -> Flight {
    let mut scratch = h.scratch();
    let base = SimulationState { contact_mode: false, ..start.state.clone() };
    let x = pack(&base);
    let (t, dt) = (base.time, PHYSICS_DT);
    let mut d = |time: f64, y: &PackedState| -> PackedState {
        h.derivatives(env, &unpack(y, &base, time), c, &start.memory, &mut scratch).expect("a stage")
    };
    let stage = |k: &PackedState, step: f64| -> PackedState { std::array::from_fn(|i| x[i] + step * k[i]) };
    let k1 = d(t, &x);
    let k2 = d(t + dt / 2.0, &stage(&k1, dt / 2.0));
    let k3 = d(t + dt / 2.0, &stage(&k2, dt / 2.0));
    let k4 = d(t + dt, &stage(&k3, dt));
    let y: PackedState =
        std::array::from_fn(|i| x[i] + (dt / 6.0) * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]));
    let mut s = unpack(&y, &base, t + dt);
    s.attitude = qnormalize(s.attitude).expect("a unit attitude");
    s.fuel = max(0.0, s.fuel);
    s.rpm = max(0.0, s.rpm);
    let here = from_ecef(s.position);
    if here.altitude - env.terrain.sample(here.lat, here.lon).height_ellipsoid < 0.4 {
        s.crashed = true;
    }
    let mut scratch = h.scratch();
    let targets = h.targets(env, &s, c, &mut scratch).expect("the targets");
    let memory = advance(&start.memory, &targets, dt);
    Flight { state: s, memory }
}

#[test]
fn gate_h_2_and_3_one_step_is_rk4_at_the_start_s_memory() {
    items_2_and_3_on(&the_harness());
}

pub(super) fn items_2_and_3_on(h: &Harness) {
    let env = env();
    let (trim, c0) = trimmed(h, &env, 90.0);
    let (bumped, c1) = disturbed(&trim, &c0);
    let mut failures = vec![];
    for (name, start, c) in [("trimmed", &trim, &c0), ("disturbed", &bumped, &c1)] {
        let mut scratch = h.scratch();
        let (got, stages) = capturing_stages(|| h.tick(&env, start, c, &mut scratch, PHYSICS_DT));
        let got = got.expect("the tick");
        let want = own_step(h, &env, start, c);
        if state_bits(&got.state) != state_bits(&want.state) {
            failures.push(format!("item 2, {name}: the state isn't the test's RK4's"));
        }
        if memory_bits(&got.memory) != memory_bits(&want.memory) {
            failures.push(format!("item 2, {name}: the memory isn't advance(m₀, targets, h)'s"));
        }
        if stages.len() != 4 {
            failures.push(format!("item 3, {name}: {} stages recorded", stages.len()));
        }
        for (k, used) in stages.iter().enumerate() {
            let m = StripAerodynamicsState {
                tail_downwash_mps: used.tail.clone(),
                fin_sidewash_mps: used.fin.clone(),
            };
            if memory_bits(&m) != memory_bits(&start.memory) {
                failures.push(format!("item 3, {name}: stage {} read a memory other than m₀", k + 1));
            }
        }
        let moved = got
            .memory
            .tail_downwash_mps
            .iter()
            .chain(&got.memory.fin_sidewash_mps)
            .zip(start.memory.tail_downwash_mps.iter().chain(&start.memory.fin_sidewash_mps))
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max);
        println!(
            "items 2 and 3, {name}: {} stages, the memory moved by at most {moved:.3e} m/s",
            stages.len()
        );
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

// ---------------------------------------------------------------------------------------------
// Item 4: nothing is committed but an accepted step's update.

#[test]
fn gate_h_4_a_failed_tick_commits_nothing() {
    item_4_on(&the_harness());
}

pub(super) fn item_4_on(h: &Harness) {
    let env = env();
    let (trim, c0) = trimmed(h, &env, 90.0);
    let (start, c) = disturbed(&trim, &c0);
    let mut scratch = h.scratch();
    let clean = h.tick(&env, &start, &c, &mut scratch, PHYSICS_DT).expect("the clean tick");
    let mut failures = vec![];
    for fault in [Fault::Stage(1), Fault::Stage(2), Fault::Stage(3), Fault::Stage(4), Fault::Targets] {
        let before = flight_bits(&start);
        let result = with_fault(fault, || h.tick(&env, &start, &c, &mut scratch, PHYSICS_DT));
        match result {
            Err(FlightError::Fault(f)) if f == fault => {}
            other => failures.push(format!("{fault:?}: {other:?}, not the fault")),
        }
        if flight_bits(&start) != before {
            failures.push(format!("{fault:?}: the caller's flight changed"));
        }
        let next = h.tick(&env, &start, &c, &mut scratch, PHYSICS_DT).expect("the next good tick");
        if flight_bits(&next) != flight_bits(&clean) {
            failures.push(format!("{fault:?}: the next good tick isn't the clean tick"));
        }
        println!("item 4, {fault:?}: refused, the flight unchanged, the next tick clean");
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

// ---------------------------------------------------------------------------------------------
// Item 5: resume.

fn run(h: &Harness, env: &EnvironmentSnapshot, from: &Flight, c: &Controls, ticks: usize) -> Flight {
    let mut scratch = h.scratch();
    let mut f = from.clone();
    for _ in 0..ticks {
        f = h.tick(env, &f, c, &mut scratch, PHYSICS_DT).expect("a tick");
    }
    f
}

#[test]
fn gate_h_5_a_flight_resumes_from_json_to_the_bit() {
    item_5_on(&the_harness());
}

pub(super) fn item_5_on(h: &Harness) {
    let env = env();
    let (trim, c) = trimmed(h, &env, 90.0);
    let straight = run(h, &env, &trim, &c, 1200);
    let half = run(h, &env, &trim, &c, 600);
    let json = serde_json::to_string(&half).expect("the flight writes");
    let read: Flight = serde_json::from_str(&json).expect("the flight reads");
    let resumed = run(h, &env, &read, &c, 600);
    println!("item 5: {} bytes of JSON at tick 600, t = {} s", json.len(), resumed.state.time);
    assert_eq!(flight_bits(&resumed), flight_bits(&straight), "the resumed flight differs");
}

// ---------------------------------------------------------------------------------------------
// Item 6: the trimmed start is settled.

#[test]
fn gate_h_6_the_trimmed_start_is_settled() {
    item_6_on(&the_harness());
}

pub(super) fn item_6_on(h: &Harness) {
    let env = env();
    let mut scratch = h.scratch();
    let (trim, c, t) =
        trim_strips(h, &env, &condition(90.0, FULL_FUEL, 0.0), 0.0, &mut scratch).expect("the strips trim");
    let targets = h.targets(&env, &trim.state, &c, &mut scratch).expect("the targets");
    let want = StripAerodynamicsState {
        tail_downwash_mps: targets.tail.clone(),
        fin_sidewash_mps: targets.fin.clone(),
    };
    let next = h.tick(&env, &trim, &c, &mut scratch, PHYSICS_DT).expect("a tick");
    let moved = next
        .memory
        .tail_downwash_mps
        .iter()
        .chain(&next.memory.fin_sidewash_mps)
        .zip(trim.memory.tail_downwash_mps.iter().chain(&trim.memory.fin_sidewash_mps))
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);
    println!(
        "item 6: residual {:.3e} in {} iterations; one tick moved the memory by {moved:.3e} m/s",
        t.residual, t.iterations
    );
    assert_eq!(memory_bits(&trim.memory), memory_bits(&want), "the memory isn't the state's targets");
    assert!(moved <= 1e-6, "a lag moved by {moved:e} m/s");
    assert!(t.residual <= 1e-3, "residual {}", t.residual);
}

// ---------------------------------------------------------------------------------------------
// Item 7: refusals.

#[test]
fn gate_h_7_refusals_change_nothing() {
    let h = the_harness();
    let env = env();
    let (trim, c) = trimmed(&h, &env, 90.0);
    let mut scratch = h.scratch();
    let mut cases = vec![];
    // 1.5 m above the plane: the CG put 1.5 m above the terrain under it.
    let mut low = trim.clone();
    let g = from_ecef(low.state.position);
    let ground = env.terrain.sample(g.lat, g.lon).height_ellipsoid;
    low.state.position = to_ecef(g.lat, g.lon, ground + 1.5);
    cases.push(("1.5 m above the plane", low));
    let mut nan = trim.clone();
    nan.memory.tail_downwash_mps[0] = f64::NAN;
    cases.push(("a tail value NaN", nan));
    let mut short = trim.clone();
    short.memory.fin_sidewash_mps.pop();
    cases.push(("a fin memory one short", short));
    let mut failures = vec![];
    for (name, f) in &cases {
        let before = flight_bits(f);
        match h.tick(&env, f, &c, &mut scratch, PHYSICS_DT) {
            Err(FlightError::Refused(why)) => println!("item 7, {name}: refused, {why}"),
            other => failures.push(format!("{name}: {other:?}, not a refusal")),
        }
        if flight_bits(f) != before {
            failures.push(format!("{name}: the caller's flight changed"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

// ---------------------------------------------------------------------------------------------
// Item 8: determinism.

/// Item 8's script: flaps 0 to 30 at 1 s and back at 6 s, the elevator 0.1 down from 3 s to 4 s.
pub(crate) fn scripted(
    h: &Harness,
    env: &EnvironmentSnapshot,
    from: &Flight,
    c: &Controls,
) -> Vec<(Vec<u64>, Vec<u64>)> {
    let mut scratch = h.scratch();
    let mut f = from.clone();
    let mut record = vec![];
    for k in 0..1200 {
        let t = f64::from(k) * PHYSICS_DT;
        let flaps = if (1.0..6.0).contains(&t) { 1.0 } else { 0.0 };
        let elevator = if (3.0..4.0).contains(&t) { c.elevator - 0.1 } else { c.elevator };
        let now = Controls { flaps, elevator, ..*c };
        f = h.tick(env, &f, &now, &mut scratch, PHYSICS_DT).expect("a tick");
        record.push(flight_bits(&f));
    }
    record
}

#[test]
fn gate_h_8_a_scripted_flight_is_deterministic() {
    item_8_on(&the_harness());
}

pub(super) fn item_8_on(h: &Harness) {
    let env = env();
    let (trim, c) = trimmed(h, &env, 80.0);
    let first = scripted(h, &env, &trim, &c);
    let second = scripted(h, &env, &trim, &c);
    let differ = first.iter().zip(&second).position(|(a, b)| a != b);
    println!("item 8: {} ticks each; first difference at {differ:?}", first.len());
    assert_eq!(differ, None, "the two runs differ");
}

// ---------------------------------------------------------------------------------------------
// Item 9: the generic trim is `trim_aircraft`.

#[test]
fn gate_h_9_the_generic_trim_is_trim_aircraft_at_flaps_0() {
    let a = trainer();
    let env = env();
    let mut failures = vec![];
    for kt in [65.0, 110.0] {
        let p = condition(kt, FULL_FUEL, 0.0);
        let want = trim_aircraft(&a, &env, &p).expect("the legacy trims");
        let got =
            trim_with(&a, &env, &p, 0.0, |s, c, e| derivatives(s, c, e, &a)).expect("the generic trims");
        if state_bits(&got.state) != state_bits(&want.state) {
            failures.push(format!("{kt} kt: the state differs"));
        }
        if controls_bits(&got.controls) != controls_bits(&want.controls) {
            failures.push(format!("{kt} kt: the controls differ"));
        }
        if got.residual.to_bits() != want.residual.to_bits() || got.iterations != want.iterations {
            failures.push(format!(
                "{kt} kt: residual {} in {} against {} in {}",
                got.residual, got.iterations, want.residual, want.iterations
            ));
        }
        println!("item 9, {kt} kt: residual {:.3e} in {} iterations", want.residual, want.iterations);
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

// ---------------------------------------------------------------------------------------------
// Item 10: the tick's integration is the legacy's.

#[test]
fn gate_h_10_with_the_legacy_s_forces_the_tick_is_dynamics_advance() {
    let a = trainer();
    let h = the_harness();
    let env = env();
    let legacy = trim_aircraft(&a, &env, &condition(90.0, FULL_FUEL, 0.0)).expect("the legacy trims");
    let mut scratch = h.scratch();
    let memory = h.initial_memory(&env, &legacy.state, &legacy.controls, &mut scratch).expect("a memory");
    let mut flight = Flight { state: legacy.state.clone(), memory };
    let mut s = legacy.state.clone();
    let c = legacy.controls;
    let mut differ = None;
    with_legacy_forces(|| {
        for k in 0..600 {
            flight = h.tick(&env, &flight, &c, &mut scratch, PHYSICS_DT).expect("a tick");
            s = crate::dynamics::advance(&s, &c, &env, &a, PHYSICS_DT).expect("the legacy's tick");
            if differ.is_none() && state_bits(&flight.state) != state_bits(&s) {
                differ = Some(k);
            }
        }
    });
    println!("item 10: 600 ticks; first difference at {differ:?}");
    assert_eq!(differ, None, "the tick isn't dynamics::advance");
}
