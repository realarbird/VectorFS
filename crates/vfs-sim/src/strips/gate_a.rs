//! M7 slice 2 step 7's gates in `vfs-sim`, part 7a (docs/design/m7-strip-step7.md): the propeller's
//! two fields, the strips' own trim and first memory, and the crash rule. The autopilot's gates
//! are m7-strip-heading-hold.md's. Everything here still flies behind the guard.
use sha2::{Digest, Sha256};
use vfs_core::flight_model::PropellerFactorsDefinition;
use vfs_core::math::norm;
use vfs_core::types::{AircraftDefinition, Controls, EnvironmentSnapshot, SimulationState, Weather};

use super::fit::tests::{State, loads, states};
use super::flight::Harness;
use super::gate_h::{env, scripted, trimmed};
use super::gate_s::{At, engine_on, fly, public, trimmed_with_systems, with_group};
use super::live::{Admit, Strips};
use crate::aircraft::{trainer, trainer_m7_ground_wind};
use crate::engine::SimulationEngine;

/// The released combination: ground, wind and the strips, with its systems.
fn released() -> AircraftDefinition {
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
#[test]
fn p2_the_propeller_s_factors_at_1_change_nothing() {
    let _admit = Admit::new();
    let (h, a) = (Harness::trainer().unwrap(), without_systems());
    let states = states(&h);
    assert_eq!(states.len(), 11);
    let harness = digest(states.iter().flat_map(|State { env, s, c, .. }| loads(&h, env, s, c)));
    let live = digest(
        states.iter().flat_map(|State { env, s, c, .. }| production(&a, env, s, c, &h)).map(f64::to_bits),
    );
    let (trim, c) = trimmed(&h, &env(), 80.0);
    let flight = digest(scripted(&h, &env(), &trim, &c).into_iter().flat_map(|(s, m)| [s, m].concat()));
    let (start, c) = trimmed_with_systems(80.0, 0.0);
    let state = public(&released(), &start.state, &start.memory);
    let mut engine = SimulationEngine::from_state(env(), state, c, released()).unwrap();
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
    assert_eq!(got, P2, "{got:#?}");
}

/// Gate P3: with the factors away from 1, production's loads are the harness's, which applies them in
/// its own way, to 1e-9 of their size. They can't be the same to the bit: the harness adds a share
/// of the thrust afterwards, and gets the torque back from a second evaluation.
#[test]
fn p3_the_group_s_factors_are_the_harness_s() {
    let _admit = Admit::new();
    let plain = Harness::trainer().unwrap();
    let states = states(&plain);
    let factors =
        [[0.8, 1.0], [1.2, 1.0], [1.0, 0.8], [1.0, 1.2], [0.8, 0.8], [0.8, 1.2], [1.2, 0.8], [1.2, 1.2]];
    let mut worst = 0.0f64;
    for [thrust, power] in factors {
        let mut h = Harness::trainer().unwrap();
        h.propeller = [thrust, power];
        let mut a = without_systems();
        a.flight_model.as_mut().unwrap().strips.as_mut().unwrap().propeller =
            PropellerFactorsDefinition { thrust_factor: thrust, power_factor: power };
        for State { name, env, s, c } in &states {
            let what = format!("{name}, thrust x {thrust}, power x {power}");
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
            assert!(norm(own.force) > 0.0);
        }
    }
    println!("P3: the furthest is {worst:.1e} of its size");
}

/// The contact tick works out the engine's rates apart from its forces, on aircraft without their flight
/// model, so a factor could be lost there alone. On the brakes at full throttle the power's factor slows
/// the engine, by about its square root, and the thrust's hardly does.
#[test]
fn p3_the_factors_reach_the_contact_tick() {
    let _admit = Admit::new();
    let settled = |thrust_factor, power_factor| {
        let mut engine = engine_on(released(), At::Runway, Weather::default());
        let model = engine.aircraft.flight_model.as_mut().unwrap();
        model.strips.as_mut().unwrap().propeller = PropellerFactorsDefinition { thrust_factor, power_factor };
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

/// The harness applies the factors itself, so it refuses a group that carries its own: they'd count
/// twice.
#[test]
fn p3_the_harness_refuses_a_group_with_factors() {
    let mut d = super::profile::strip_profile().0;
    assert!(Harness::new(trainer(), d.clone()).is_ok());
    for (thrust_factor, power_factor) in [(1.1, 1.0), (1.0, 0.9)] {
        d.propeller = PropellerFactorsDefinition { thrust_factor, power_factor };
        assert!(Harness::new(trainer(), d.clone()).is_err(), "{:?}", d.propeller);
    }
}

const P2: [&str; 4] = [
    "3d7fe7a9613046b03079277bfc6a07bbd9b906593dd6eb4e19b09f0b18f1dccc",
    "09693c49daff607822389252b62370b805b047e8dc0f6d35ddc78e6b2c624ffb",
    "5b36ecb077017f8dbd791879890b6029ecf54c027d601e9d1605e55a219b4de5",
    "6a2e09c2d3f87064290682e630ef62768d26040d31aff19591b45d40b487f70e",
];
