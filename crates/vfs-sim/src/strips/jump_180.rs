//! The solver's jump as a surface's air comes from behind and crosses 180° (docs/design/m7-jump-at-180.md):
//! run 189's map of it for the whole airplane, by hand. Reported only.
use vfs_core::flight_model::StripAerodynamicsState;
use vfs_core::math::{DEG, Vec3, add, cross, norm, scale, sub};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::Weather;

use super::evaluate::{Downwash, Input, Output, Scratch, Settings, try_evaluate_with};
use super::explore_r4::{at_the_ground, input, parked};
use super::fit::optimizer::{in_order, threads};
use super::flight::Harness;
use super::gate_a::released;
use super::gate_h::{FULL_FUEL, KT, LIGHT_FUEL, the_harness};
use super::gate_s::range;
use super::live::Admit;
use super::report4::pitch;
use crate::aerodynamics::mass_properties;
use crate::engine::SimulationEngine;
use crate::trim::{InitialCondition, create_state_with_systems};

const WINDS: [f64; 3] = [10.0, 25.0, 40.0];
/// Pitches, in hundredths of a degree.
const PITCHES: std::ops::RangeInclusive<i32> = -400..=600;
/// The least step reported at 25 kt, N or N m.
const LEAST: f64 = 5.0;

/// A step between two pitches 0.01° apart: the pitch after it, and the change in the force and the
/// moment about the CG with the wake's memory held, and with it settled.
struct Step {
    pitch: f64,
    held: [Vec3; 2],
    settled: [Vec3; 2],
}

fn loads(h: &Harness, at: &Input, wake: Downwash, scratch: &mut Scratch, cg: Vec3) -> [Vec3; 2] {
    let Output { force, moment, .. } =
        try_evaluate_with(&h.p, &Settings::bounded(), at, wake, scratch).expect("it solves");
    [force, sub(moment, cross(cg, force))]
}

/// The steps in a level wind of `kt` from `from`, °, off the nose, as the airplane pitches up.
fn steps(h: &Harness, still: &[Input], kt: f64, from: f64, cg: Vec3) -> Vec<Step> {
    let mut scratch = h.scratch();
    let mut out = vec![];
    let mut last: Option<([Vec3; 2], StripAerodynamicsState)> = None;
    for (k, still) in PITCHES.zip(still) {
        let pitch = 0.01 * f64::from(k);
        let ((s, c), (sp, cp)) = ((from * DEG).sin_cos(), (pitch * DEG).sin_cos());
        let velocity = scale([c * cp, s, c * sp], kt * KT);
        let at = Input { velocity, point: [0.0; 3], rates: [0.0; 3], thrust_n: 0.0, ..*still };
        let held = last.as_ref().map(|(_, m)| loads(h, &at, Downwash::Lagged(m), &mut scratch, cg));
        let now = loads(h, &at, Downwash::Instant, &mut scratch, cg);
        if let (Some(held), Some((before, _))) = (held, &last) {
            let change = |v: [Vec3; 2]| [sub(v[0], before[0]), sub(v[1], before[1])];
            let (held, settled) = (change(held), change(now));
            let least = LEAST * (kt / 25.0) * (kt / 25.0);
            if held.iter().chain(&settled).any(|v| norm(*v) > least) {
                out.push(Step { pitch, held, settled });
            }
        }
        let memory = StripAerodynamicsState {
            tail_downwash_mps: scratch.tail_wake.clone(),
            fin_sidewash_mps: scratch.fin_wake.clone(),
        };
        last = Some((now, memory));
    }
    out
}

/// The live airplane's pitch, °, after 10 s on its wheels in still air, cold and dark.
fn parked_pitch(fuel: f64) -> f64 {
    let _admit = Admit::new();
    let at = InitialCondition { fuel: Some(fuel), ..super::gate_a::parked() };
    let env = vfs_core::types::EnvironmentSnapshot { weather: Weather::default(), ..range() };
    let (state, c) =
        create_state_with_systems(&released(), &env, &at, 0.0, SystemsInitialCondition::ColdAndDark)
            .expect("the start");
    let mut engine = SimulationEngine::from_state(env, state, c, released()).expect("the engine");
    engine.paused = false;
    for tick in 0..1200 {
        assert!(!engine.step().expect("a step").paused, "tick {tick}");
    }
    pitch(&engine.state) / DEG
}

#[test]
#[ignore = "run 189, the jump at 180° for the whole airplane, a report: by hand, in release, once"]
fn the_jump_at_180_for_the_whole_airplane() {
    let (h, env) = (the_harness(), at_the_ground());
    let cg = mass_properties(&h.a, FULL_FUEL).cg;
    for (name, fuel) in [("full", FULL_FUEL), ("light", LIGHT_FUEL)] {
        println!("parked, {name} fuel: pitch {:+.2}°", parked_pitch(fuel));
    }
    let still: Vec<Input> =
        PITCHES.map(|k| input(&h, &env, &parked(&h, &env, 0.01 * f64::from(k) * DEG, 0.0, 0.0))).collect();
    let cases: Vec<(f64, f64)> =
        WINDS.iter().flat_map(|kt| (0..72).map(move |k| (*kt, 5.0 * f64::from(k)))).collect();
    let rows = in_order(cases.len(), threads(), |i| steps(&h, &still, cases[i].0, cases[i].1, cg));
    println!("each step: the pitch | held: force N (x y z), moment N m (roll pitch yaw) | settled: the same");
    let show = |[f, m]: [Vec3; 2]| {
        format!("{:+7.1} {:+7.1} {:+7.1}, {:+8.1} {:+7.1} {:+8.1}", f[0], f[1], f[2], m[0], m[1], m[2])
    };
    for ((kt, from), row) in cases.iter().zip(&rows) {
        let all = row.iter().fold([[0.0; 3]; 2], |a, s| [add(a[0], s.settled[0]), add(a[1], s.settled[1])]);
        println!("{kt} kt from {from}°: {} steps; all together, settled {}", row.len(), show(all));
        for s in row {
            println!("  {:+.2}° | {} | {}", s.pitch, show(s.held), show(s.settled));
        }
    }
}
