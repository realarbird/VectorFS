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
use crate::ground::{Rule, capture::Capture, pauses};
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

/// 48 directions, and what stopped each that paused, as it was before G.
fn round(make: Make, (idle, kt, rough): (bool, f64, bool), ticks: usize) -> Vec<Pause> {
    let rows = in_order(48, threads(), |k| {
        pauses::under(pauses::ONE_ROUND, || parked_until(make(), (idle, kt, 7.5 * k as f64, rough), ticks))
    });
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

/// The trial's rounds: 84 of 48 sweeps in all, 4,032 (m7-ground-pauses.md says why).
pub(super) const ROUNDS: usize = 84;

/// What the solves that went on took and left.
#[derive(Default)]
pub(super) struct WentOn {
    /// How many took each number of rounds.
    rounds: BTreeMap<usize, usize>,
    left: f64,
}

impl WentOn {
    pub(super) fn add(&mut self, solves: &[(usize, f64)]) {
        for &(rounds, left) in solves {
            *self.rounds.entry(rounds).or_default() += 1;
            self.left = self.left.max(left);
        }
    }

    pub(super) fn text(&self) -> String {
        let all: usize = self.rounds.values().sum();
        let by: Vec<_> = self.rounds.iter().map(|(r, n)| format!("{r}: {n}")).collect();
        format!("{all} solves went on, at most {:.1e} m/s left; by rounds, {}", self.left, by.join(", "))
    }
}

/// `run` with [`ROUNDS`] allowed on this thread: what it gives, and the solves that went on.
pub(super) fn going_on<R>(run: impl FnOnce() -> R) -> (R, Vec<(usize, f64)>) {
    pauses::WENT_ON.with(|w| w.borrow_mut().clear());
    let out = pauses::under(Rule { rounds: ROUNDS, ..Rule::FLOWN }, run);
    (out, pauses::WENT_ON.with(|w| w.take()))
}

/// A parked start flown to its end or its first pause: the ticks it flew, and why it stopped.
fn flown(
    a: AircraftDefinition,
    (idle, kt, from, rough): (bool, f64, f64, bool),
    ticks: usize,
) -> (usize, Option<PauseReason>) {
    let _admit = Admit::new();
    let env = windy(range(), kt, from, rough);
    let (state, c) = if idle {
        runway_ready(&a, &env, &parked())
    } else {
        create_state_with_systems(&a, &env, &parked(), 0.0, SystemsInitialCondition::ColdAndDark)
    }
    .unwrap();
    let mut engine = SimulationEngine::from_state(env, state, c, a).unwrap();
    engine.paused = false;
    for tick in 0..ticks {
        if engine.step().unwrap().paused {
            return (tick, engine.pause_reason.clone());
        }
    }
    (ticks, None)
}

/// 48 directions flown to `ticks` with the failing solves going on: the ticks in all, the pauses
/// that are left, what went on, and the directions in which any did.
fn trial(
    make: Make,
    (idle, kt, rough): (bool, f64, bool),
    ticks: usize,
) -> (usize, Vec<String>, WentOn, Vec<f64>) {
    let rows = in_order(48, threads(), |k| {
        let from = 7.5 * k as f64;
        (from, going_on(|| flown(make(), (idle, kt, from, rough), ticks)))
    });
    let (mut flew, mut stopped, mut all, mut any) = (0, vec![], WentOn::default(), vec![]);
    for (from, ((ticks, why), on)) in rows {
        flew += ticks;
        all.add(&on);
        stopped.extend(why.map(|why| format!("    from {from}°, tick {ticks}: {why:?}")));
        if !on.is_empty() {
            any.push(from);
        }
    }
    (flew, stopped, all, any)
}

#[test]
#[ignore = "a trial (m7-ground-pauses.md, P4 on P1's starts), about 2 min in release"]
fn report_p4_p1_s_starts_with_the_failing_solves_going_on() {
    for (name, make) in MODELS {
        for kt in [3.0, 5.0, 7.0, 10.0, 15.0] {
            let (flew, stopped, on, any) = trial(make, (false, kt, false), 360);
            println!(
                "{name}, {kt} kt: {} of 48 pause in {flew} ticks; in {} directions, {}",
                stopped.len(),
                any.len(),
                on.text()
            );
            stopped.iter().for_each(|s| println!("{s}"));
        }
    }
}

/// P3 and P4 on the same starts. The two fly alike until a solve fails, so P3's own flight, to its
/// first pause, is only flown again for the starts in which one did.
#[test]
#[ignore = "a report and a trial (m7-ground-pauses.md, P3 and P4), about an hour in release"]
fn report_p3_and_p4_a_minute_parked() {
    let make = MODELS[0].1;
    let mut all = vec![];
    for (idle, rough) in [(false, false), (true, false), (false, true), (true, true)] {
        let how = if idle { "at idle" } else { "cold and dark" };
        let air = if rough { "gusts and turbulence" } else { "steady" };
        for kt in [0.0, 3.0, 5.0, 10.0, 15.0, 25.0] {
            let (flew, stopped, on, any) = trial(make, (idle, kt, rough), 7200);
            let paused = in_order(any.len(), threads(), |i| {
                pauses::under(pauses::ONE_ROUND, || parked_until(make(), (idle, kt, any[i], rough), 7200))
                    .expect("a solve failed, so it pauses")
            });
            let within = |s: usize| paused.iter().filter(|p| p.tick < 120 * s).count();
            println!(
                "{how}, {kt} kt, {air}\n  P3: of 48, {} pause within 3 s, {} within 10 s, {} within 60 s; fail again {}, go on with the brake off {}; {}",
                within(3),
                within(10),
                paused.len(),
                paused.iter().filter(|p| p.again).count(),
                paused.iter().filter(|p| p.off).count(),
                tally(paused.iter())
            );
            println!("  P4: {} pause in {flew} ticks; {}", stopped.len(), on.text());
            stopped.iter().for_each(|s| println!("{s}"));
            all.extend(paused);
        }
    }
    println!(
        "P3, all {}: {}; with the brake off {} go on",
        all.len(),
        tally(all.iter()),
        all.iter().filter(|p| p.off).count()
    );
}
