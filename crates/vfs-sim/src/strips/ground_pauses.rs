//! Why the ground's solve pauses a parked airplane (docs/design/m7-ground-pauses.md): P1 and P3.
//! P2, T3's landing roll, is beside T3 in gate_t.rs. These are reports, not gates, and they
//! change nothing.
use std::collections::BTreeMap;

use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{AircraftDefinition, Controls};

use super::fit::optimizer::{in_order, threads};
use super::gate_a::{parked, released, runway_ready, windy};
use super::gate_s::range;
use super::live::Admit;
use crate::aircraft::trainer_m7_ground_wind;
use crate::engine::{PauseReason, SimulationEngine};
use crate::ground::{capture::Capture, pauses};
use crate::trim::create_state_with_systems;

/// A parked start's pause.
struct Pause {
    from: f64,
    tick: usize,
    substep: usize,
    /// [`pauses::report`]'s verdict and its lines.
    verdict: String,
    lines: String,
    /// Whether the tick fails again as it is, and goes through with the parking brake off.
    again: bool,
    off: bool,
}

/// Parked on the parking brake in a wind, `idle` or cold and dark, until `ticks` or its first pause.
fn parked_until(
    a: AircraftDefinition,
    (idle, kt, from, rough): (bool, f64, f64, bool),
    ticks: usize,
) -> Option<Pause> {
    let _admit = Admit::new();
    let env = windy(range(), kt, from, rough);
    let (state, c) = if idle {
        runway_ready(&a, &env, &parked())
    } else {
        create_state_with_systems(&a, &env, &parked(), 0.0, SystemsInitialCondition::ColdAndDark)
    }
    .unwrap();
    assert!(c.systems.unwrap().parking_brake);
    let mut engine = SimulationEngine::from_state(env, state, c, a).unwrap();
    engine.paused = false;
    // Only failures are kept: no solve that passes leaves a metre a second.
    let capture = Capture::new(1.0);
    let tick = (0..ticks).find(|_| engine.step().unwrap().paused)?;
    let Some(PauseReason::GroundSolveFailed { substep, .. }) = engine.pause_reason else {
        panic!("{kt} kt from {from}: {:?}", engine.pause_reason)
    };
    let kept = capture.kept();
    drop(capture);
    assert_eq!(kept.len(), 1, "one failed solve ends the tick");
    let (verdict, lines) = pauses::report(&kept[0]);
    engine.paused = false;
    let again = engine.step().unwrap().paused;
    let mut off = c;
    off.systems.as_mut().unwrap().parking_brake = false;
    engine.set_controls(Controls { ..off }).unwrap();
    engine.paused = false;
    let off = !engine.step().unwrap().paused;
    Some(Pause { from, tick, substep, verdict, lines, again, off })
}

/// 48 directions, and what stopped each that paused.
fn round(make: Make, (idle, kt, rough): (bool, f64, bool), ticks: usize) -> Vec<Pause> {
    let rows = in_order(48, threads(), |k| parked_until(make(), (idle, kt, 7.5 * k as f64, rough), ticks));
    rows.into_iter().flatten().collect()
}

fn tally<'a>(pauses: impl Iterator<Item = &'a Pause>) -> String {
    let mut counts = BTreeMap::new();
    for p in pauses {
        *counts.entry(p.verdict.as_str()).or_insert(0) += 1;
    }
    counts.iter().map(|(v, n)| format!("{n} {v}")).collect::<Vec<_>>().join("; ")
}

type Make = fn() -> AircraftDefinition;
const MODELS: [(&str, Make); 2] = [("no strips", trainer_m7_ground_wind), ("strips", released)];

#[test]
#[ignore = "a report (m7-ground-pauses.md, P1), about 2 min in release"]
fn report_p1_what_the_parked_pauses_were_doing() {
    let mut all = vec![];
    for (name, make) in MODELS {
        for kt in [3.0, 5.0, 7.0, 10.0, 15.0] {
            let paused = round(make, (false, kt, false), 360);
            println!("{name}, {kt} kt: {} of 48 directions pause", paused.len());
            for p in &paused {
                println!("    from {}°, tick {}, substep {}: {}", p.from, p.tick, p.substep, p.verdict);
                print!("{}", p.lines);
            }
            all.extend(paused);
        }
    }
    println!("all {}: {}", all.len(), tally(all.iter()));
}

#[test]
#[ignore = "a report (m7-ground-pauses.md, P3), about 3 min in release"]
fn report_p3_how_often_a_parked_player_is_paused() {
    let mut all = vec![];
    for (idle, rough) in [(false, false), (true, false), (false, true), (true, true)] {
        let how = if idle { "at idle" } else { "cold and dark" };
        let air = if rough { "gusts and turbulence" } else { "steady" };
        for kt in [0.0, 3.0, 5.0, 10.0, 15.0, 25.0] {
            let paused = round(trainer_m7_ground_wind, (idle, kt, rough), 7200);
            let within = |s: usize| paused.iter().filter(|p| p.tick < 120 * s).count();
            println!(
                "{how}, {kt} kt, {air}: of 48, {} pause within 3 s, {} within 10 s, {} within 60 s; fail again {}, go on with the brake off {}; {}",
                within(3),
                within(10),
                paused.len(),
                paused.iter().filter(|p| p.again).count(),
                paused.iter().filter(|p| p.off).count(),
                tally(paused.iter())
            );
            all.extend(paused);
        }
    }
    println!(
        "all {}: {}; with the brake off {} go on",
        all.len(),
        tally(all.iter()),
        all.iter().filter(|p| p.off).count()
    );
}
