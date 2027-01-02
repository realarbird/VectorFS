//! M7 slice 2 step 7's gates in `vfs-sim`, part 7a (docs/design/m7-strip-step7.md): the propeller's
//! two fields, the strips' own trim and first memory, and the crash rule. The autopilot's gates
//! are m7-strip-heading-hold.md's. Everything here still flies behind the guard.
use sha2::{Digest, Sha256};
use vfs_core::flight_model::{PropellerFactorsDefinition, StripAerodynamicsDefinition};
use vfs_core::math::{DEG, hypot, norm, unrotate};
use vfs_core::systems::{MagnetoPosition, SystemsInitialCondition};
use vfs_core::types::{
    AircraftDefinition, Controls, EnvironmentSnapshot, SimulationState, Weather, neutral_controls,
};

use super::fit::optimizer::{in_order, threads};
use super::fit::tests::{State, loads, states};
use super::flight::Harness;
use super::gate_h::{FULL_FUEL, KT, LIGHT_FUEL, condition, env, memory_bits, scripted, trimmed};
use super::gate_s::{
    At, engine_on, fly, public, range, strips_memory, trimmed_with_systems, trimmed_with_systems_on,
    with_group,
};
use super::live::{Admit, BY_ITS_PATH, CRASH_RULE, Fault, INTO_THE_GROUND, Strips, into_the_ground};
use super::revision2::{harness, with_the_tables, without_them};
use crate::aerodynamics::evaluate_forces_for_strips;
use crate::aircraft::{trainer, trainer_m7_ground_wind, trainer_with_systems};
use crate::dynamics::{PHYSICS_DT, advance, copy_without_flight_model, derivatives_from};
use crate::engine::{PauseReason, ReplayProgress, ReplaySession, SimulationEngine};
use crate::error::SimError;
use crate::trim::{InitialCondition, create_state, create_state_with_systems, settle_strips, trim_installed};

/// The released combination: ground, wind and the strips, with its systems.
pub(super) fn released() -> AircraftDefinition {
    with_group(trainer_m7_ground_wind())
}

fn digest(bits: impl IntoIterator<Item = u64>) -> String {
    let mut h = Sha256::new();
    for b in bits {
        h.update(b.to_le_bytes());
    }
    format!("{:x}", h.finalize())
}

/// What production's strips make of a state without systems: the forces, the moments, the thrust,
/// the RPM's rate, the fuel flow and the stall, then the memory after a tick there.
fn production(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    s: &SimulationState,
    c: &Controls,
    h: &Harness,
) -> Vec<f64> {
    let memory = h.initial_memory(env, s, c, &mut h.scratch()).expect("the memory");
    let s = public(a, s, &memory);
    let strips = Strips::of(a, &s).expect("admitted").expect("the group");
    let f = strips.forces(&s, c, env, a).expect("the forces");
    let next = strips.advanced(&s, c, env, a).expect("the memory's step");
    let own = [f.thrust, f.rpm_derivative, f.fuel_flow, f.stall];
    let loads = f.force.into_iter().chain(f.moment).chain(own);
    loads.chain(next.tail_downwash_mps).chain(next.fin_sidewash_mps).collect()
}

/// The released combination's groups on the trainer without systems, as F2's states are.
fn without_systems() -> AircraftDefinition {
    AircraftDefinition { flight_model: released().flight_model, ..trainer() }
}

/// Gate P2: with both of the propeller's factors at 1, nothing moves. The digests were taken at
/// `09eaab7f`, before the fields existed: F2's 11 states through the harness and through
/// production, and gate H's scripted flight through the harness and, on the released aircraft with
/// its systems, through the engine.
///
/// The second profile revision's four tables came after them. With the tables left out the digests are
/// still those, and with them they're the ones it moved them to (m7-strip-profile-revision-2.md).
#[test]
fn p2_the_propeller_s_factors_at_1_change_nothing() {
    for (edit, digests) in [(without_them as fn(&_) -> _, P2), (with_the_tables, P2_WITH_REVISION_2)] {
        p2_on(edit, digests);
    }
}

fn p2_on(edit: fn(&StripAerodynamicsDefinition) -> StripAerodynamicsDefinition, digests: [&str; 4]) {
    let _admit = Admit::new();
    let edited = |mut a: AircraftDefinition| {
        let strips = a.flight_model.as_mut().unwrap().strips.as_mut().unwrap();
        *strips = edit(strips);
        a
    };
    let (h, a) = (harness(edit), edited(without_systems()));
    let states = states(&h);
    assert_eq!(states.len(), 11);
    let harness = digest(states.iter().flat_map(|State { env, s, c, .. }| loads(&h, env, s, c)));
    let live = digest(
        states.iter().flat_map(|State { env, s, c, .. }| production(&a, env, s, c, &h)).map(f64::to_bits),
    );
    let (trim, c) = trimmed(&h, &env(), 80.0);
    let flight = digest(scripted(&h, &env(), &trim, &c).into_iter().flat_map(|(s, m)| [s, m].concat()));
    let (start, c) = trimmed_with_systems_on(&h, 80.0, 0.0);
    let state = public(&edited(released()), &start.state, &start.memory);
    let mut engine = SimulationEngine::from_state(env(), state, c, edited(released())).unwrap();
    engine.paused = false;
    let mut flown = Sha256::new();
    for k in 0..1200 {
        let t = f64::from(k) / 120.0;
        let flaps = if (1.0..6.0).contains(&t) { 1.0 } else { 0.0 };
        let elevator = if (3.0..4.0).contains(&t) { c.elevator - 0.1 } else { c.elevator };
        engine.set_controls(Controls { flaps, elevator, ..c }).unwrap();
        fly(&mut engine, 1);
        // Debug prints an f64 so that it reads back to the bit.
        flown.update(format!("{:?}", engine.state));
    }
    let got = [harness, live, flight, format!("{:x}", flown.finalize())];
    assert_eq!(got, digests, "{got:#?}");
}

/// Gate P3: with the factors away from 1, production's loads are the harness's, which applies them in
/// its own way, to 1e-9 of their size. They can't be the same to the bit: the harness adds a share
/// of the thrust afterwards, and gets the torque back from a second evaluation.
#[test]
fn p3_the_group_s_factors_are_the_harness_s() {
    let _admit = Admit::new();
    let plain = Harness::trainer().unwrap();
    let states = states(&plain);
    let factors = [
        [0.8, 1.0, 1.0],
        [1.2, 1.0, 1.0],
        [1.0, 0.8, 1.0],
        [1.0, 1.2, 1.0],
        [0.8, 0.8, 1.0],
        [0.8, 1.2, 1.0],
        [1.2, 0.8, 1.0],
        [1.2, 1.2, 1.0],
        // Gate LT1 (m7-low-speed-thrust.md).
        [1.0, 1.0, 1.4],
        [0.9, 1.1, 1.9],
    ];
    let (mut worst, mut slow) = (0.0f64, 0);
    for [thrust, power, standing] in factors {
        let mut h = Harness::trainer().unwrap();
        h.propeller = PropellerFactorsDefinition {
            thrust_factor: thrust,
            power_factor: power,
            standing_thrust_factor: standing,
        };
        let mut a = without_systems();
        a.flight_model.as_mut().unwrap().strips.as_mut().unwrap().propeller = h.propeller;
        for State { name, env, s, c } in &states {
            let what = format!("{name}, thrust x {thrust}, power x {power}, standing x {standing}");
            let memory = h.initial_memory(env, s, c, &mut h.scratch()).expect("the memory");
            let public = public(&a, s, &memory);
            let strips = Strips::of(&a, &public).expect("admitted").expect("the group");
            let own = strips.forces(&public, c, env, &a).expect("the forces");
            let theirs = h.lagged_forces(env, s, c, &memory).expect("the harness's");
            let next = strips.advanced(&public, c, env, &a).expect("the memory's step");
            let mut close = |part: &str, a: &[f64], b: &[f64]| {
                let size = b.iter().map(|x| x * x).sum::<f64>().sqrt();
                let off = a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum::<f64>().sqrt();
                worst = worst.max(off / size);
                assert!(a.len() == b.len() && off <= 1e-9 * size, "{what}: {part} off by {off} of {size}");
            };
            close("the force", &own.force, &theirs.force);
            close("the moment", &own.moment, &theirs.moment);
            close("the thrust", &[own.thrust], &[theirs.thrust]);
            close("the RPM's rate", &[own.rpm_derivative], &[theirs.rpm_derivative]);
            // The memory starts at the harness's targets, so production's own hold it there.
            close("the tail's targets", &next.tail_downwash_mps, &memory.tail_downwash_mps);
            close("the fin's targets", &next.fin_sidewash_mps, &memory.fin_sidewash_mps);
            assert_eq!(own.fuel_flow, theirs.fuel_flow, "{what}: the fuel flow");
            let whole = PropellerFactorsDefinition { standing_thrust_factor: 1.0, ..h.propeller };
            let whole = evaluate_forces_for_strips(s, c, env, &h.a, whole).expect("without G4").thrust;
            slow += usize::from((own.thrust - whole).abs() > 0.01 * whole.abs());
            assert!(norm(own.force) > 0.0);
        }
    }
    println!("P3: the furthest is {worst:.1e} of its size; the standing thrust moves {slow}");
    assert!(slow > 0, "no state is slow enough for the standing thrust's factor");
}

/// The contact tick works out the engine's rates apart from its forces, on aircraft without their flight
/// model, so a factor could be lost there alone. On the brakes at full throttle the power's factor slows
/// the engine, by about its square root, and the thrust's hardly does.
#[test]
fn p3_the_factors_reach_the_contact_tick() {
    let _admit = Admit::new();
    let settled = |thrust_factor, power_factor| {
        let standing_thrust_factor = 1.0;
        let mut engine = engine_on(released(), At::Runway, Weather::default());
        let model = engine.aircraft.flight_model.as_mut().unwrap();
        model.strips.as_mut().unwrap().propeller =
            PropellerFactorsDefinition { thrust_factor, power_factor, standing_thrust_factor };
        let c = engine.controls;
        engine.set_controls(Controls { brake_left: 1.0, brake_right: 1.0, ..c }).unwrap();
        fly(&mut engine, 5 * 120).state.rpm
    };
    // RPM² goes as 1 / the power's factor where the engine's torque holds.
    let (plain, thrust, power) = (settled(1.0, 1.0), settled(1.2, 1.0), settled(1.0, 1.2));
    println!(
        "P3: full throttle on the brakes, {plain:.1} RPM; thrust x 1.2, {thrust:.1}; power x 1.2, {power:.1}"
    );
    assert!((thrust - plain).abs() < 0.03 * plain, "the thrust's factor: {thrust} against {plain}");
    assert!((0.88..0.96).contains(&(power / plain)), "the power's factor: {power} against {plain}");
}

/// Gate LT1 on the wheels (m7-low-speed-thrust.md): the standing thrust's factor reaches the take-off's
/// roll. Five seconds after full throttle the airplane is faster by nearly the thrust's own share.
#[test]
fn lt1_the_standing_thrust_reaches_the_roll() {
    let _admit = Admit::new();
    let rolled = |standing_thrust_factor| {
        let mut engine = engine_on(released(), At::Runway, Weather::default());
        let model = engine.aircraft.flight_model.as_mut().unwrap();
        model.strips.as_mut().unwrap().propeller =
            PropellerFactorsDefinition { standing_thrust_factor, ..PropellerFactorsDefinition::UNCHANGED };
        let c = engine.controls;
        engine.set_controls(Controls { throttle: 1.0, brake_left: 0.0, brake_right: 0.0, ..c }).unwrap();
        norm(fly(&mut engine, 5 * 120).state.velocity)
    };
    let (plain, more) = (rolled(1.0), rolled(1.4));
    println!("LT1: after 5 s at full throttle, {plain:.2} m/s; with G4 at 1.4, {more:.2} m/s");
    assert!(plain > 2.0 && (1.15..1.6).contains(&(more / plain)), "{more} against {plain}");
}

/// Gate LT3 (m7-low-speed-thrust.md): the thrust over the propeller's own is the note's formula, all of
/// the factor standing still and none of it from V/nD 0.42 up, where it ends without a corner.
#[test]
fn lt3_the_standing_thrust_fades_as_the_note_says() {
    let (a, standing) = (trainer(), 1.4);
    let (trim, c) = trimmed(&Harness::trainer().unwrap(), &env(), 90.0);
    let thrust = |j: f64, standing_thrust_factor: f64| {
        let factors =
            PropellerFactorsDefinition { standing_thrust_factor, ..PropellerFactorsDefinition::UNCHANGED };
        let velocity = [j * 40.0 * a.prop_diameter, 0.0, 0.0];
        let s = SimulationState { rpm: 2400.0, velocity, ..trim.state.clone() };
        evaluate_forces_for_strips(&s, &c, &env(), &a, factors).expect("the forces").thrust
    };
    let over = |j: f64| thrust(j, standing) / thrust(j, 1.0);
    for j in [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6] {
        let fade = if j < 0.42 { (1.0f64 - j / 0.42).powf(1.1) } else { 0.0 };
        let want = 1.0 + (standing - 1.0) * fade;
        assert!((over(j) - want).abs() < 1e-12, "J {j}: {} for {want}", over(j));
    }
    assert_eq!(thrust(0.42, standing).to_bits(), thrust(0.42, 1.0).to_bits());
    // The slope below the end goes to the 0 above it: each step nearer, it's flatter.
    let slopes = [1e-2, 1e-4, 1e-6, 1e-8].map(|d| (over(0.42 - d) - 1.0) / d);
    assert!(slopes.windows(2).all(|w| 0.0 < w[1] && w[1] < 0.7 * w[0]), "{slopes:?}");
}

/// The harness applies the factors itself, so it refuses a group that carries its own: they'd count
/// twice.
#[test]
fn p3_the_harness_refuses_a_group_with_factors() {
    let mut d = super::profile::strip_profile().0;
    assert!(Harness::new(trainer(), d.clone()).is_ok());
    for [thrust_factor, power_factor, standing_thrust_factor] in
        [[1.1, 1.0, 1.0], [1.0, 0.9, 1.0], [1.0, 1.0, 1.4]]
    {
        d.propeller = PropellerFactorsDefinition { thrust_factor, power_factor, standing_thrust_factor };
        assert!(Harness::new(trainer(), d.clone()).is_err(), "{:?}", d.propeller);
    }
}

/// The released combination without its thermals, which stir even calm air: for flights in still air.
fn in_still_air() -> AircraftDefinition {
    let mut a = released();
    a.flight_model.as_mut().unwrap().wind.as_mut().unwrap().thermals = None;
    a
}

/// `trim_aircraft`'s residual at `s`, on production's own forces with `s`'s own memory.
fn residual(a: &AircraftDefinition, env: &EnvironmentSnapshot, s: &SimulationState, c: &Controls) -> f64 {
    let strips = Strips::of(a, s).expect("admitted").expect("the group");
    let d = derivatives_from(s, c, a, &strips.forces(s, c, env, a).expect("the forces")).expect("the rates");
    let acc = unrotate(s.attitude, [d[3], d[4], d[5]]);
    hypot(&[acc[0], acc[1], acc[2], d[10], d[11], d[12], d[14] / 200.0])
}

const FT: f64 = 0.3048;

/// Gate TR1: the trim is the airplane's own. Its residual on the engine's own rates is a trim's, and
/// flown 10 s with the controls untouched in still air, the airplane stays where it was.
#[test]
fn tr1_the_trim_holds_for_ten_seconds() {
    let starts: Vec<(f64, f64, f64)> = (0..10)
        .flat_map(|k| [FULL_FUEL, LIGHT_FUEL].map(|fuel| (65.0 + 5.0 * f64::from(k), fuel)))
        .flat_map(|(kt, fuel)| [0.0, 8000.0].map(|ft| (kt, fuel, ft)))
        .collect();
    let rows = in_order(starts.len(), threads(), |i| {
        let _admit = Admit::new();
        let ((kt, fuel, ft), a, env) = (starts[i], in_still_air(), env());
        let at = InitialCondition { altitude_msl: ft * FT, ..condition(kt, fuel, 0.0) };
        let t = trim_installed(&a, &env, &at).unwrap_or_else(|e| panic!("{kt} kt, {fuel} kg, {ft} ft: {e}"));
        let off = residual(&a, &env, &t.state, &t.controls);
        let mut engine = SimulationEngine::from_state(env, t.state, t.controls, a).unwrap();
        let from = engine.snapshot().unwrap().sensors;
        engine.paused = false;
        let (mut worst, mut banks) = ([0.0f64; 3], vec![from.roll]);
        for _ in 0..10 {
            for _ in 0..120 {
                let now = fly(&mut engine, 1).sensors;
                let by =
                    [(now.ias - from.ias) / KT, (now.pitch - from.pitch) / DEG, (now.roll - from.roll) / DEG];
                worst = std::array::from_fn(|k| worst[k].max(by[k].abs()));
            }
            banks.push(engine.snapshot().unwrap().sensors.roll);
        }
        // The bank's growth rate over the last 5 s, 1/s: for a bank that runs away, and nothing else.
        let growth = ((banks[10] - from.roll) / (banks[5] - from.roll)).abs().ln() / 5.0;
        (off, t.iterations, from.roll / DEG, worst, growth)
    });
    let mut failures = vec![];
    for ((kt, fuel, ft), (off, steps, bank, [speed, pitch, roll], growth)) in starts.iter().zip(rows) {
        let row = format!(
            "TR1 {kt} kt, {fuel} kg, {ft} ft: residual {off:.1e} in {steps}; bank {bank:.3}°; in 10 s off by \
             {speed:.4} kt, {pitch:.4}° of pitch, {roll:.4}° of bank"
        );
        println!("{row}");
        if off > 1e-3 || speed > 0.5 || pitch > 0.5 || roll > 1.0 {
            failures.push(format!("{row}; the bank's growth {growth:+.2} a second"));
        }
    }
    assert!(failures.is_empty(), "{} of {} starts:\n{}", failures.len(), starts.len(), failures.join("\n"));
}

/// Gate TR2: every start the app can make on final trims, and its residual is a trim's in that wind.
#[test]
fn tr2_every_start_on_final_trims() {
    let mut starts = vec![];
    for ft in [0.0, 3000.0, 6451.0, 9000.0] {
        for warmer in [-20.0, 0.0, 30.0] {
            for fuel in [FULL_FUEL, LIGHT_FUEL] {
                starts.push((ft, warmer, fuel, 0.0, 0.0));
                for from in [0.0, 90.0, 180.0, 270.0] {
                    starts.extend([15.0, 30.0].map(|kt| (ft, warmer, fuel, kt, from)));
                }
            }
        }
    }
    assert_eq!(starts.len(), 216);
    let rows = in_order(starts.len(), threads(), |i| {
        let _admit = Admit::new();
        let ((ft, warmer, fuel, kt, from), a) = (starts[i], released());
        let wind = kt * KT;
        let steady = Weather {
            wind_direction: from,
            wind_speed: wind,
            gust: wind,
            temperature_delta: warmer,
            ..Weather::default()
        };
        // The app's weather can gust and be rough: the trim is in the mean wind all the same.
        let given = Weather { gust: wind + 5.0, turbulence: 0.5, ..steady };
        let at = InitialCondition { altitude_msl: ft * FT, ..condition(85.0, fuel, 0.0) };
        let t = trim_installed(&a, &EnvironmentSnapshot { weather: given, ..env() }, &at)?;
        let steady = EnvironmentSnapshot { weather: steady, ..env() };
        Ok::<_, SimError>((t.iterations, residual(&a, &steady, &t.state, &t.controls)))
    });
    let (mut failures, mut steps, mut worst) = (vec![], vec![], 0.0f64);
    for (start, row) in starts.iter().zip(rows) {
        match row {
            Ok((n, off)) if off <= 1e-3 => {
                steps.push(n);
                worst = worst.max(off);
            }
            other => failures.push(format!("{start:?}: {other:?}")),
        }
    }
    println!("TR2: {} trims in {:?} to {:?} steps", steps.len(), steps.iter().min(), steps.iter().max());
    println!("TR2: the largest residual is {worst:.1e}");
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Gate TR3: a trial of the line search that fails halves the step, and the trim finishes. A
/// failure at the first guess or in the Jacobian ends it with the solve's own error.
#[test]
fn tr3_a_failed_trial_halves_the_step() {
    let admit = Admit::new();
    let (a, env, at) = (released(), env(), condition(85.0, FULL_FUEL, 0.0));
    let plain = trim_installed(&a, &env, &at).expect("it trims");
    // The first guess is evaluation 1, the first Jacobian 2 to 8, and the first trial 9.
    for at_evaluation in [1, 2, 5, 8] {
        admit.fault(Some(Fault::Trim(at_evaluation)));
        let r = trim_installed(&a, &env, &at);
        assert!(matches!(r, Err(SimError::AeroSolve { .. })), "evaluation {at_evaluation}: {r:?}");
    }
    admit.fault(Some(Fault::OtherAtTrim(9)));
    let other = trim_installed(&a, &env, &at);
    assert!(matches!(other, Err(SimError::NonFinite("a planted error"))), "a trial's other error: {other:?}");
    admit.fault(Some(Fault::Trim(9)));
    let halved = trim_installed(&a, &env, &at).expect("it trims past a failed trial");
    println!("TR3: {} steps, and {} past a failed trial", plain.iterations, halved.iterations);
    assert_ne!(format!("{:?}", halved.state), format!("{:?}", plain.state), "the trial failed");
    admit.fault(None);
    for t in [&plain, &halved] {
        let off = residual(&a, &env, &t.state, &t.controls);
        assert!(off <= 1e-3 && t.residual <= 1e-3, "{off}, {}", t.residual);
    }
    let off = (halved.controls.elevator - plain.controls.elevator).abs();
    assert!(off < 1e-4, "both find the same trim: the elevator is off by {off}");
}

/// The app's "Runway ready": a running engine set to its ground idle, and the parking brake.
pub(super) fn runway_ready(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    at: &InitialCondition,
) -> Result<(SimulationState, Controls), SimError> {
    let mut state = create_state(a, env, at, 0.0)?;
    state.rpm = 650.0;
    let mut c = neutral_controls();
    crate::systems::initialize(&mut state, &mut c, a, env, SystemsInitialCondition::Running)?;
    c.systems.as_mut().unwrap().parking_brake = true;
    settle_strips(a, env, &mut state, &c)?;
    Ok((state, c))
}

/// At rest on the range, heading north.
pub(super) fn parked() -> InitialCondition {
    InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 1.32,
        fuel: Some(FULL_FUEL),
        ..Default::default()
    }
}

/// `env` in a wind of `kt` from `from`, that gusts and is rough where `rough`.
pub(super) fn windy(env: EnvironmentSnapshot, kt: f64, from: f64, rough: bool) -> EnvironmentSnapshot {
    let wind_speed = kt * KT;
    let (gust, turbulence) = if rough { (wind_speed + 5.0, 0.5) } else { (wind_speed, 0.0) };
    let weather = Weather { wind_direction: from, wind_speed, gust, turbulence, ..Weather::default() };
    EnvironmentSnapshot { weather, ..env }
}

/// Gate M1: a start's memory is the harness's targets at its final state in the mean wind, to the
/// bit, the engine's speed there included. Cold and dark in still air it's all zeros.
#[test]
fn m1_a_start_s_memory_is_its_final_state_s() {
    let _admit = Admit::new();
    let a = released();
    let h = Harness::with_systems(trainer_with_systems(), super::profile::strip_profile().0).unwrap();
    let final_ = condition(85.0, FULL_FUEL, 0.0);
    let [running, cold] = [SystemsInitialCondition::Running, SystemsInitialCondition::ColdAndDark];
    type Start = Result<(SimulationState, Controls), SimError>;
    let engine = |e: Result<SimulationEngine, SimError>| e.map(|e| (e.state.clone(), e.controls));
    for (kt, from) in [(0.0, 0.0), (20.0, 60.0)] {
        let (air, field) = (windy(env(), kt, from, kt > 0.0), windy(range(), kt, from, kt > 0.0));
        let starts: [(&str, &EnvironmentSnapshot, Start); 7] = [
            ("trim_installed", &air, trim_installed(&a, &air, &final_).map(|t| (t.state, t.controls))),
            ("new", &air, engine(SimulationEngine::new(air.clone(), &final_, a.clone()))),
            ("create_state", &air, create_state(&a, &air, &final_, 0.05).map(|s| (s, neutral_controls()))),
            ("running", &field, create_state_with_systems(&a, &field, &parked(), 0.0, running)),
            ("cold", &field, create_state_with_systems(&a, &field, &parked(), 0.0, cold)),
            (
                "new, cold",
                &field,
                engine(SimulationEngine::new_with_systems(field.clone(), &parked(), a.clone(), cold)),
            ),
            ("runway ready", &field, runway_ready(&a, &field, &parked())),
        ];
        for (name, env, start) in starts {
            let (s, c) = start.unwrap_or_else(|e| panic!("{name}, {kt} kt: {e}"));
            let mean = windy(env.clone(), kt, from, false);
            let bare = copy_without_flight_model(&s);
            let want = h.initial_memory(&mean, &bare, &c, &mut h.scratch()).expect("the harness's targets");
            let got = strips_memory(&s);
            assert_eq!(memory_bits(got), memory_bits(&want), "{name}, {kt} kt");
            // At version 2's angle the zeros are sums that round to 1e-21 m/s or so.
            let none = if a.version == 1 { 0.0 } else { 1e-15 };
            let mut all = got.tail_downwash_mps.iter().chain(&got.fin_sidewash_mps);
            let zeros = all.all(|v| v.abs() <= none);
            assert_eq!(zeros, name.ends_with("cold") && kt == 0.0, "{name}, {kt} kt: {got:?}");
        }
    }
    // A solve that fails there fails the start, and leaves the caller's state as it was. Without the
    // strips nothing is worked out, and nothing changes.
    let (mut s, c) = runway_ready(&a, &range(), &parked()).unwrap();
    s.velocity[0] = f64::NAN;
    let before = format!("{s:?}");
    assert!(settle_strips(&a, &range(), &mut s, &c).is_err());
    assert_eq!(format!("{s:?}"), before, "a failed start changes nothing");
    let plain = trainer_m7_ground_wind();
    let mut s = create_state(&plain, &range(), &parked(), 0.0).unwrap();
    let before = format!("{s:?}");
    settle_strips(&plain, &range(), &mut s, &neutral_controls()).unwrap();
    assert_eq!(format!("{s:?}"), before, "without the strips");
}

/// `session` replayed in `engine` to its end, which has the recording's terrain.
pub(super) fn to_its_end(session: &mut ReplaySession, engine: &mut SimulationEngine) {
    loop {
        match session.advance(engine, 1).unwrap() {
            ReplayProgress::Advanced { .. } => {}
            ReplayProgress::Complete(_) => return,
            ReplayProgress::WaitingForTerrain { tick, missing } => panic!("waiting at {tick}: {missing:?}"),
        }
    }
}

/// Gate M2: a reset, the recording restarted once the terrain is in, a replay and flying on after it
/// all keep the state's own memory, here one that a pull has left behind its targets.
#[test]
fn m2_a_given_memory_is_kept() {
    let _admit = Admit::new();
    let a = released();
    let mut engine = SimulationEngine::new(env(), &condition(85.0, FULL_FUEL, 0.0), a.clone()).unwrap();
    engine.paused = false;
    let level = engine.controls;
    let pull = |e: &mut SimulationEngine, by| {
        e.set_controls(Controls { elevator: level.elevator + by, ..level }).unwrap();
        fly(e, 30);
    };
    pull(&mut engine, -0.2);
    let (state, c) = (engine.state.clone(), engine.controls);
    let kept = memory_bits(strips_memory(&state));
    let mut settled = state.clone();
    settle_strips(&a, &env(), &mut settled, &c).unwrap();
    assert_ne!(memory_bits(strips_memory(&settled)), kept, "the memory is behind its targets");

    let memory = |e: &SimulationEngine| memory_bits(strips_memory(&e.state));
    let given = SimulationEngine::from_state(env(), state.clone(), c, a.clone()).unwrap();
    assert_eq!(memory(&given), kept, "from_state");
    // The app's `Begin` is a reset with the engine's own state.
    engine.reset(engine.state.clone(), engine.controls).unwrap();
    assert_eq!(memory(&engine), kept, "reset");

    engine.paused = false;
    pull(&mut engine, 0.1);
    let (end, recording) = (memory(&engine), engine.recording().unwrap());
    assert_ne!(end, kept);
    let mut other = SimulationEngine::new(env(), &condition(100.0, LIGHT_FUEL, 0.0), a.clone()).unwrap();
    let mut session = other.begin_replay(recording).unwrap();
    assert_eq!(memory(&other), kept, "a replay's start");
    to_its_end(&mut session, &mut other);
    assert_eq!(memory(&other), end, "a replay's end");
    // Flying on, the replay beside the flight it came from.
    other.paused = false;
    for e in [&mut engine, &mut other] {
        pull(e, 0.0);
    }
    assert_eq!(memory(&other), memory(&engine), "flying on after a replay");

    // Without one it's refused, and never made up.
    let mut without = state;
    without.flight_model.as_mut().unwrap().strips = None;
    assert!(SimulationEngine::from_state(env(), without.clone(), c, a).is_err(), "from_state");
    let before = engine.held();
    assert!(engine.reset(without, c).is_err(), "reset");
    assert_eq!(engine.held(), before, "a refused reset changes nothing");
}

/// A start at rest on the range in `kt` from `from`, at idle or cold, flown `ticks` ticks on the
/// brakes: the tick it paused at and why, if it did.
fn parked_in(
    a: AircraftDefinition,
    (idle, kt, from): (bool, f64, f64),
    ticks: usize,
) -> Result<Option<(usize, PauseReason)>, SimError> {
    let env = windy(range(), kt, from, false);
    let (state, c) = if idle {
        runway_ready(&a, &env, &parked())?
    } else {
        create_state_with_systems(&a, &env, &parked(), 0.0, SystemsInitialCondition::ColdAndDark)?
    };
    let mut engine = SimulationEngine::from_state(env, state, c, a)?;
    engine.paused = false;
    for tick in 0..ticks {
        if engine.step()?.paused {
            return Ok(Some((tick, engine.pause_reason.clone().expect("a reason"))));
        }
    }
    Ok(None)
}

/// Gate M3: parked in wind from every side, cold and dark or at idle, every start gives a memory,
/// and the strips' solve doesn't fail in the first second. The ground's solve can pause one of
/// these, with or without the strips ([`report_the_ground_s_solve_parked_in_wind`]): that's
/// counted and printed, and isn't the strips' failure.
#[test]
fn m3_parked_in_wind() {
    let starts: Vec<(bool, f64, f64)> = [false, true]
        .into_iter()
        .flat_map(|idle| [5.0, 15.0, 25.0, 40.0].map(|kt| (idle, kt)))
        .flat_map(|(idle, kt)| (0..24).map(move |k| (idle, kt, 15.0 * f64::from(k))))
        .collect();
    assert_eq!(starts.len(), 192);
    let rows = in_order(starts.len(), threads(), |i| {
        let _admit = Admit::new();
        parked_in(released(), starts[i], 120)
    });
    let (mut failures, mut ground) = (vec![], 0);
    for (start, row) in starts.iter().zip(rows) {
        match row {
            Ok(None) => {}
            Ok(Some((tick, why @ PauseReason::GroundSolveFailed { .. }))) => {
                ground += 1;
                println!("M3 {start:?}: the ground's solve, not the strips', at tick {tick}: {why:?}");
            }
            other => failures.push(format!("{start:?}: {other:?}")),
        }
    }
    println!("M3: {} starts, {} failed; the ground's solve stopped {ground}", starts.len(), failures.len());
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Not a gate: how often the ground's solve pauses a cold start in its first 3 s on the brakes, with
/// the current model's wing and with the strips.
#[test]
#[ignore = "a report for the ground's solver, about 2.5 min in release"]
fn report_the_ground_s_solve_parked_in_wind() {
    let speeds = [0.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0];
    for (name, make) in [("no strips", trainer_m7_ground_wind as fn() -> _), ("strips", released)] {
        for kt in speeds {
            let rows = in_order(48, threads(), |k| {
                let _admit = Admit::new();
                let from = 7.5 * k as f64;
                (from, parked_in(make(), (false, kt, from), 360).unwrap())
            });
            let paused: Vec<_> = rows.into_iter().filter_map(|(from, r)| r.map(|r| (from, r))).collect();
            println!("{name}, {kt} kt: {} of 48 directions pause", paused.len());
            for (from, (tick, why)) in paused {
                println!("    from {from}°, tick {tick}: {why:?}");
            }
        }
    }
}

/// Not a gate: the power cut on the brakes in wind, where the memory still holds a fast propeller's
/// wash. A tail solved with that wash and a stopped propeller can fail, so this flies the quickest
/// way there: 5 s at full throttle, then 5 s at idle, or with the mixture and the magnetos off.
#[test]
#[ignore = "a report, about 3 min in release"]
fn report_a_power_cut_parked_in_wind() {
    for (off, kt) in [false, true].into_iter().flat_map(|off| [0.0, 5.0, 15.0, 25.0].map(|kt| (off, kt))) {
        let rows = in_order(24, threads(), |k| {
            let _admit = Admit::new();
            let (a, env) = (released(), windy(range(), kt, 15.0 * k as f64, false));
            let (state, c) = runway_ready(&a, &env, &parked()).unwrap();
            let mut engine = SimulationEngine::from_state(env, state, c, a).unwrap();
            engine.paused = false;
            let braked = Controls { brake_left: 1.0, brake_right: 1.0, ..c };
            engine.set_controls(Controls { throttle: 1.0, ..braked }).unwrap();
            for tick in 0..1200 {
                if tick == 600 {
                    let mut cut = Controls { throttle: 0.0, ..braked };
                    if off {
                        let e = &mut cut.systems.as_mut().unwrap().engine;
                        (e.mixture, e.magnetos) = (0.0, MagnetoPosition::Off);
                    }
                    engine.set_controls(cut).unwrap();
                }
                if engine.step().unwrap().paused {
                    return engine.pause_reason.clone();
                }
            }
            None
        });
        let ground = |r: &&PauseReason| matches!(r, PauseReason::GroundSolveFailed { .. });
        let paused: Vec<_> = rows.iter().flatten().collect();
        let theirs = paused.iter().filter(|r| ground(r)).count();
        println!(
            "engine off {off}, {kt} kt: of 24 directions the ground's solve pauses {theirs}, anything else {}",
            paused.len() - theirs
        );
    }
}

/// At `height` over the range, out of contact mode, `down`° nose down along its path at `mps`, on
/// the released pair without its thermals, with a start's own memory.
fn dive(a: &AircraftDefinition, mps: f64, down: f64, height: f64) -> Result<SimulationState, SimError> {
    let at =
        InitialCondition { altitude_msl: height, airspeed: mps, flight_path: Some(-down * DEG), ..parked() };
    create_state(a, &range(), &at, 0.0)
}

/// Gate C1: step 5's dive, 75° down at 260 m/s from about 2 m, whose solve fails in the ground, ends
/// as a crash with the state and the memory it started with, and its recording replays to the same.
#[test]
fn c1_the_dive_that_paused_crashes() {
    let _admit = Admit::new();
    let (a, trim) = (in_still_air(), trimmed_with_systems(90.0, 0.0));
    let took = |engine: &mut SimulationEngine| {
        let before = INTO_THE_GROUND.with(|n| n.get());
        engine.paused = false;
        engine.step().expect("a step");
        INTO_THE_GROUND.with(|n| n.get()) > before
    };
    let engine = |cm: u32| {
        let state = dive(&a, 260.0, 75.0, f64::from(cm) / 100.0).expect("the start");
        // The memory step 5's search had, the trim's at 90 kt.
        let state = public(&a, &copy_without_flight_model(&state), &trim.0.memory);
        // On the revised profile the trim's own controls carry it past the failure: these are neutral.
        SimulationEngine::from_state(range(), state, neutral_controls(), a.clone()).unwrap()
    };
    let cm = (201..=260).find(|cm| took(&mut engine(*cm))).expect("a dive that fails in the ground");
    let mut e = engine(cm);
    let start = e.state.clone();
    // Without the rule it pauses, as it did.
    CRASH_RULE.with(|r| r.set(false));
    e.paused = false;
    e.step().unwrap();
    CRASH_RULE.with(|r| r.set(true));
    assert!(matches!(e.pause_reason, Some(PauseReason::AeroSolveFailed { .. })), "{:?}", e.pause_reason);
    assert_eq!(format!("{:?}", e.state), format!("{start:?}"));

    // An input that isn't the start's: a recording with none would fill in the start's own.
    e.environment.weather.qnh += 5.0;
    e.paused = false;
    let snap = e.step().unwrap();
    println!("C1: from {cm} cm, {:?}", e.pause_reason);
    assert_eq!(e.pause_reason, Some(PauseReason::Crashed));
    assert!(snap.paused && snap.sensors.valid && snap.state.crashed && e.ticks() == 1);
    let want = SimulationState { time: start.time + PHYSICS_DT, crashed: true, ..start.clone() };
    assert_eq!(
        format!("{:?}", copy_without_flight_model(&e.state)),
        format!("{:?}", copy_without_flight_model(&want)),
        "the state it started from"
    );
    assert_eq!(memory_bits(strips_memory(&e.state)), memory_bits(strips_memory(&start)), "its memory");
    let recording = e.recording().expect("its recording");
    let inputs: Vec<_> = recording.body.events.iter().map(|i| (i.tick, i.weather)).collect();
    assert_eq!(inputs, [(0, e.environment.weather)], "the tick's input");
    let mut other = engine_on(released(), At::Runway, Weather::default());
    other.aircraft = a.clone();
    let mut session = other.begin_replay(recording).expect("the replay");
    to_its_end(&mut session, &mut other);
    assert_eq!(format!("{:?}", other.state), format!("{:?}", e.state), "replayed");
}

/// Gate C2: of 18,060 dives, 200 to 300 m/s and 70° to 88° down from 2 to 5 m, none ends on a failed
/// solve, and every one that the crash rule doesn't end is the same to the bit without it.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the strips' crash rule or numbers lands"]
fn c2_no_dive_ends_on_a_failed_solve() {
    let mut dives = vec![];
    for mps in (0..6).map(|k| 200.0 + 20.0 * f64::from(k)) {
        for down in (0..10).map(|k| 70.0 + 2.0 * f64::from(k)) {
            dives.extend((200..=500).map(|cm| (mps, down, f64::from(cm) / 100.0)));
        }
    }
    assert_eq!(dives.len(), 18_060);
    let rows = in_order(dives.len(), threads(), |i| {
        let _admit = Admit::new();
        let ((mps, down, height), a, env) = (dives[i], in_still_air(), range());
        let c = neutral_controls();
        let mut s = dive(&a, mps, down, height).map_err(|e| format!("the start: {e}"))?;
        for tick in 0..10 {
            CRASH_RULE.with(|r| r.set(false));
            let without = advance(&s, &c, &env, &a, PHYSICS_DT);
            CRASH_RULE.with(|r| r.set(true));
            let before = INTO_THE_GROUND.with(|n| n.get());
            let next = advance(&s, &c, &env, &a, PHYSICS_DT).map_err(|e| format!("tick {tick}: {e}"))?;
            let took = INTO_THE_GROUND.with(|n| n.get()) > before;
            match without {
                Err(SimError::AeroSolve { .. }) if took => {}
                Ok(same) if !took && format!("{same:?}") == format!("{next:?}") => {}
                other => return Err(format!("tick {tick}, the rule taken: {took}, without it {other:?}")),
            }
            if next.crashed {
                return Ok(took);
            }
            s = next;
        }
        Err("it doesn't reach the ground".into())
    });
    let failures: Vec<_> = dives
        .iter()
        .zip(&rows)
        .filter_map(|(d, r)| r.as_ref().err().map(|e| format!("{d:?}: {e}")))
        .collect();
    let took = |f: &dyn Fn(&(f64, f64, f64)) -> bool| {
        dives.iter().zip(&rows).filter(|(d, r)| f(d) && matches!(r, Ok(true))).count()
    };
    println!("C2: {} of {} dives take the crash rule's way out", took(&|_| true), dives.len());
    for down in (0..10).map(|k| 70.0 + 2.0 * f64::from(k)) {
        println!("    {down}° down: {} of 1806", took(&|d| d.1 == down));
    }
    let some: Vec<_> = failures.iter().take(20).collect();
    assert!(failures.is_empty(), "{} fail, the first {some:#?}", failures.len());
}

/// Gate C3: a failure planted at each stage of a tick well above the ground pauses and leaves the engine as
/// it was, and so does one of a dive's low stages that isn't the strips' own, as the error it is.
#[test]
fn c3_only_the_strips_failures_and_only_in_the_ground() {
    let admit = Admit::new();
    let mut engine = engine_on(released(), At::Air, Weather::default());
    fly(&mut engine, 10);
    let before = engine.held();
    for stage in 1..=4 {
        admit.fault(Some(Fault::Stage(stage)));
        engine.paused = false;
        engine.step().unwrap();
        let why = &engine.pause_reason;
        assert!(matches!(why, Some(PauseReason::AeroSolveFailed { .. })), "stage {stage}: {why:?}");
        assert_eq!(engine.held(), before, "stage {stage}");
    }
    // A 60° dive's last stage is in the ground, where its solve is fine.
    let (a, c) = (in_still_air(), neutral_controls());
    let low = dive(&a, 300.0, 60.0, 2.05).unwrap();
    let step = || advance(&low, &c, &range(), &a, PHYSICS_DT);
    let taken = || INTO_THE_GROUND.with(|n| n.get());
    admit.fault(None);
    let (before, crash) = (taken(), step().expect("a crash"));
    assert!(crash.crashed && taken() == before, "an ordinary crash");
    assert_ne!(crash.position, low.position, "and it moved");
    admit.fault(Some(Fault::OtherAtStage(4)));
    assert!(matches!(step(), Err(SimError::NonFinite("a planted error"))), "another error");
    // Its first stage is above the ground, and its path isn't: rule A.
    admit.fault(Some(Fault::Stage(1)));
    let ended = step().expect("a crash by its path");
    assert!(ended.crashed && ended.position == low.position && taken() == before + 1);
    admit.fault(Some(Fault::Stage(4)));
    let ended = step().expect("a crash");
    assert!(ended.crashed && ended.position == low.position && taken() == before + 2);
    // The memory's targets are the tick's solve too: this one ends at 0.41 m, where they fail.
    admit.fault(None);
    let ended = advance(&dive(&a, 290.0, 89.0, 2.715).unwrap(), &c, &range(), &a, PHYSICS_DT);
    assert!(ended.expect("a crash by its path").crashed && taken() == before + 3);
    // Gate C4, part 4: fast but not sinking, and low but slow.
    for (mps, down, height) in [(300.0, 10.0, 2.5), (60.0, 45.0, 2.05)] {
        let s = dive(&a, mps, down, height).unwrap();
        for at in [1, 2, 3, 4].map(Fault::Stage).into_iter().chain([Fault::Targets]) {
            admit.fault(Some(at));
            let r = advance(&s, &c, &range(), &a, PHYSICS_DT);
            assert!(matches!(r, Err(SimError::AeroSolve { .. })), "{mps} m/s, {down}°, {at:?}: {r:?}");
        }
    }
}

/// Gate C4 (m7-strip-step7.md, rule A), parts 1 to 3, on dives and descents that aren't C2's.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the strips' crash rule or numbers lands"]
fn c4_the_rule_by_the_tick_s_path() {
    let mut dives = vec![];
    for mps in (0..6).map(|k| 210.0 + 20.0 * f64::from(k)) {
        for down in (0..10).map(|k| 71.0 + 2.0 * f64::from(k)) {
            dives.extend((0..300).map(|k| (mps, down, 2.005 + 0.01 * f64::from(k))));
        }
    }
    let fast = dives.len();
    for mps in (1..=6).map(|k| 30.0 * f64::from(k)) {
        for down in [3.0, 10.0, 20.0, 35.0, 50.0, 65.0] {
            dives.extend((0..60).map(|k| (mps, down, 2.005 + 0.05 * f64::from(k))));
        }
    }
    assert_eq!((fast, dives.len() - fast), (18_000, 2_160));
    /// How a dive went: whether it took the rule's way out, and by its path; and of the ticks that
    /// meet the clause with a solve that works, how many crash and how many crash on the next.
    #[derive(Default, Clone, Copy)]
    struct Went {
        took: bool,
        by_path: bool,
        at_once: u64,
        next: u64,
    }
    let rows = in_order(dives.len(), threads(), |i| {
        let _admit = Admit::new();
        let ((mps, down, height), a, env) = (dives[i], in_still_air(), range());
        let c = neutral_controls();
        let mut s = dive(&a, mps, down, height).map_err(|e| format!("the start: {e}"))?;
        let (mut went, mut pending) = (Went::default(), false);
        for tick in 0..240 {
            // A slow descent is flown to its contact mode; a fast one through it, to its crash.
            if i >= fast && s.contact_mode {
                return Ok(went);
            }
            // The airborne ticks alone: under 2 m a tick is in contact mode, whatever the last one was.
            let up = vfs_core::geodesy::from_ecef(s.position).altitude >= 2.0;
            let clause = !s.contact_mode && up && into_the_ground(&s, &env);
            CRASH_RULE.with(|r| r.set(false));
            let without = advance(&s, &c, &env, &a, PHYSICS_DT);
            CRASH_RULE.with(|r| r.set(true));
            let counts = || (INTO_THE_GROUND.with(|n| n.get()), BY_ITS_PATH.with(|n| n.get()));
            let before = counts();
            let next = advance(&s, &c, &env, &a, PHYSICS_DT).map_err(|e| format!("tick {tick}: {e}"))?;
            let after = counts();
            (went.took, went.by_path) = (after.0 > before.0, after.1 > before.1);
            match without {
                Err(SimError::AeroSolve { .. }) if went.took => {}
                Ok(same) if !went.took && format!("{same:?}") == format!("{next:?}") => {}
                other => {
                    return Err(format!("tick {tick}, the rule taken: {}, without it {other:?}", went.took));
                }
            }
            if pending {
                if !next.crashed {
                    return Err(format!("tick {tick}: the clause's crash didn't come"));
                }
                went.next += 1;
            }
            pending = clause && !went.took && !next.crashed;
            went.at_once += u64::from(clause && !went.took && next.crashed);
            if next.crashed {
                return Ok(went);
            }
            s = next;
        }
        if i >= fast { Ok(went) } else { Err("it doesn't reach the ground".into()) }
    });
    let failures: Vec<_> = dives
        .iter()
        .zip(&rows)
        .filter_map(|(d, r)| r.as_ref().err().map(|e| format!("{d:?}: {e}")))
        .collect();
    for (name, rows) in [("fast", &rows[..fast]), ("slow and shallow", &rows[fast..])] {
        let went: Vec<Went> = rows.iter().flatten().copied().collect();
        println!(
            "C4, {name}: of {}, {} take the rule's way out, {} of them by the path alone; the clause met with a \
             solve that works: {} crash at once, {} on the next tick",
            rows.len(),
            went.iter().filter(|w| w.took).count(),
            went.iter().filter(|w| w.by_path).count(),
            went.iter().map(|w| w.at_once).sum::<u64>(),
            went.iter().map(|w| w.next).sum::<u64>()
        );
    }
    let slow = rows[fast..].iter().flatten().any(|w| w.took || w.by_path || w.at_once + w.next > 0);
    let some: Vec<_> = failures.iter().take(20).collect();
    assert!(failures.is_empty() && !slow, "slow: {slow}; {} fail, the first {some:#?}", failures.len());
}

const P2: [&str; 4] = [
    "3d7fe7a9613046b03079277bfc6a07bbd9b906593dd6eb4e19b09f0b18f1dccc",
    "09693c49daff607822389252b62370b805b047e8dc0f6d35ddc78e6b2c624ffb",
    "5b36ecb077017f8dbd791879890b6029ecf54c027d601e9d1605e55a219b4de5",
    "6a2e09c2d3f87064290682e630ef62768d26040d31aff19591b45d40b487f70e",
];
const P2_WITH_REVISION_2: [&str; 4] = [
    "734f861af73e5fca4a32c3b7b58d70fc429323a6614966d68c976833a86150f9",
    "0b8faefdcec79bda7d400663d9569ceaecc9c7dc5e5883d16251f427fec2482c",
    "5d4c2d96ab4a22a7031267959e51c50a655bcebccb37edc49d9327f7d671431a",
    "24216d8f00eedaecc6fc7dbbce5d001dc39f88781c3b3e577101768b7c00649c",
];
