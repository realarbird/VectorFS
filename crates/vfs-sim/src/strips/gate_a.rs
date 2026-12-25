//! M7 slice 2 step 7's gates in `vfs-sim`, part 7a (docs/design/m7-strip-step7.md): the propeller's
//! two fields, the strips' own trim and first memory, and the crash rule. The autopilot's gates
//! are m7-strip-heading-hold.md's. Everything here still flies behind the guard.
use sha2::{Digest, Sha256};
use vfs_core::types::{AircraftDefinition, Controls, EnvironmentSnapshot, SimulationState};

use super::fit::tests::{State, loads, states};
use super::flight::Harness;
use super::gate_h::{env, scripted, trimmed};
use super::gate_s::{fly, public, trimmed_with_systems, with_group};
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

const P2: [&str; 4] = [
    "3d7fe7a9613046b03079277bfc6a07bbd9b906593dd6eb4e19b09f0b18f1dccc",
    "09693c49daff607822389252b62370b805b047e8dc0f6d35ddc78e6b2c624ffb",
    "5b36ecb077017f8dbd791879890b6029ecf54c027d601e9d1605e55a219b4de5",
    "6a2e09c2d3f87064290682e630ef62768d26040d31aff19591b45d40b487f70e",
];
