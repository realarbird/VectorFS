//! Why the ground's solve pauses a parked airplane (docs/design/m7-ground-pauses.md): P1 and P3, and
//! whether one creeps (runs 197 and 203).
//! P2, T3's landing roll, is beside T3 in gate_t.rs. These are reports, not gates, and they
//! change nothing.
use std::collections::BTreeMap;
use std::sync::Arc;

use vfs_core::math::{DEG, norm, sub};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{
    AircraftDefinition, Controls, EnvironmentSnapshot, TerrainSample, TerrainSampler, TerrainSurface,
};
use vfs_world::SurfaceSnapshot;
use vfs_world::geoid::Geoid;
use vfs_world::tiles::{CONTACT_ZOOM, TILE_SIZE, TerrainTile, TileKey};

use super::fit::optimizer::{in_order, threads};
use super::gate_a::{parked, released, runway_ready, windy};
use super::gate_s::range;
use super::live::Admit;
use crate::aircraft::{trainer_m7_ground_wind, trainer_with_systems};
use crate::engine::{PauseReason, SimulationEngine};
use crate::ground::pilot::pose;
use crate::ground::{Rule, capture::Capture, pauses};
use crate::terrain::AnalyticTerrain;
use crate::trim::{InitialCondition, create_state_with_systems};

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

/// The still air a stand begins with, ticks.
const SETTLE: usize = 600;

/// `a` facing `heading`, °, on its parking brake, `idle` or cold and dark: 5 s in still air, so that its
/// tires carry it, and then in `kt` from `from`, `rough` or steady. A start in the wind itself has no
/// weight on its wheels, and a side wind swings it before they grip.
pub(super) fn stood(
    a: AircraftDefinition,
    (idle, heading): (bool, f64),
    (kt, from, rough): (f64, f64, bool),
) -> SimulationEngine {
    stood_on(range(), InitialCondition { heading: heading * DEG, ..parked() }, a, idle, (kt, from, rough))
}

/// [`stood`] at `at` in `env`, whose own air is still.
fn stood_on(
    env: EnvironmentSnapshot,
    at: InitialCondition,
    a: AircraftDefinition,
    idle: bool,
    (kt, from, rough): (f64, f64, bool),
) -> SimulationEngine {
    let still = env.clone();
    let (state, c) = if idle {
        runway_ready(&a, &env, &at)
    } else {
        create_state_with_systems(&a, &env, &at, 0.0, SystemsInitialCondition::ColdAndDark)
    }
    .expect("the start");
    assert!(c.systems.expect("the systems").parking_brake);
    let mut engine = SimulationEngine::from_state(env, state, c, a).expect("the engine");
    engine.paused = false;
    for tick in 0..SETTLE {
        assert!(!engine.step().expect("a step").paused, "still air, tick {tick}");
    }
    engine.environment.weather = windy(still, kt, from, rough).weather;
    engine
}

/// How far, m, an airplane has gone from where it stood, and how far it has turned, °.
struct Gone {
    from: [f64; 3],
    heading: f64,
}

impl Gone {
    fn new(e: &SimulationEngine) -> Self {
        Self { from: e.state.position, heading: pose(&e.state, &e.environment).heading }
    }

    fn at(&self, e: &SimulationEngine) -> [f64; 2] {
        let turned = pose(&e.state, &e.environment).heading - self.heading;
        [norm(sub(e.state.position, self.from)), turned.sin().atan2(turned.cos()) / DEG]
    }
}

/// Each wheel in the last solve: its tire's limit, N s, its share of it forward and sideways, whether
/// it's held or slides, and its contact's speed over the ground after the solve, mm/s.
fn wheels(capture: &Capture) -> String {
    let recent = capture.recent();
    let c = recent.last().expect("a solve");
    let Ok(s) = &c.outcome else { return "the solve failed".to_owned() };
    let speed = |row: usize| c.velocity[row] + (0..10).map(|j| c.a[row][j] * s.impulses[j]).sum::<f64>();
    let wheel = |(w, name): (usize, &str)| {
        let limit = c.limits[w].tire;
        let held = c.note.expect("its note").tyre_static[w];
        format!(
            "{name} {limit:.3} N s, {:+.2} {:+.2} {} {:.4} mm/s",
            s.impulses[3 * w] / limit,
            s.impulses[3 * w + 1] / limit,
            if held { "held" } else { "slides" },
            1e3 * speed(3 * w).hypot(speed(3 * w + 1))
        )
    };
    [(0, "nose"), (1, "left"), (2, "right")].map(wheel).join("; ")
}

/// Run 197: does the lead's parked airplane creep, and is it the solver?
#[test]
#[ignore = "run 197, a parked airplane that creeps, a report: by hand, in release, once"]
fn report_a_parked_airplane_that_creeps() {
    const MINUTE: usize = 7200;
    let airplane = trainer_m7_ground_wind;
    for rounds in [1, Rule::FLOWN.rounds, ROUNDS] {
        println!("facing 40.1° in 25 kt from 135°, {rounds} rounds");
        pauses::under(Rule { rounds, ..Rule::FLOWN }, || {
            let _admit = Admit::new();
            let mut engine = stood(airplane(), (false, 40.1), (25.0, 135.0, false));
            let gone = Gone::new(&engine);
            let capture = Capture::new(1.0);
            pauses::WENT_ON.with(|w| w.take());
            for tick in 0..MINUTE {
                let paused = engine.step().expect("a step").paused;
                if tick == 1614 || tick % 120 == 119 || paused {
                    let [moved, turned] = gone.at(&engine);
                    println!(
                        "  tick {}: moved {moved:.4} m, turned {turned:+.3}°, {:.4} mm/s; {}",
                        tick + 1,
                        1e3 * norm(engine.state.velocity),
                        wheels(&capture)
                    );
                }
                if paused {
                    println!("  paused at tick {tick}: {:?}", engine.pause_reason);
                    break;
                }
            }
            let mut on: BTreeMap<usize, usize> = BTreeMap::new();
            pauses::WENT_ON.with(|w| w.take()).iter().for_each(|w| *on.entry(w.0).or_default() += 1);
            println!("  solves that went on, by the round they ended in: {on:?}");
        });
    }
    println!("facing north for 60 s in 25 kt, {} rounds", Rule::FLOWN.rounds);
    let rows = in_order(48, threads(), |k| {
        let _admit = Admit::new();
        let from = 7.5 * k as f64;
        let mut engine = stood(airplane(), (false, 0.0), (25.0, from, false));
        let gone = Gone::new(&engine);
        let mut ten = [0.0; 2];
        for tick in 0..MINUTE {
            if engine.step().expect("a step").paused {
                return format!("from {from}°: paused at tick {tick}: {:?}", engine.pause_reason);
            }
            if tick == 1199 {
                ten = gone.at(&engine);
            }
        }
        let end = gone.at(&engine);
        format!(
            "from {from}°: after 10 s moved {:.4} m, turned {:+.3}°; after 60 s {:.4} m, {:+.3}°, at {:.4} mm/s",
            ten[0],
            ten[1],
            end[0],
            end[1],
            1e3 * norm(engine.state.velocity)
        )
    });
    rows.iter().for_each(|r| println!("  {r}"));
}

/// Where the lead's start stands (vfs-app's flight.rs).
const JACKSON: [f64; 2] = [43.6 * DEG, -110.7 * DEG];

/// The app's ground with no airport on it, level at `height`, as the lead's `level` makes it.
fn the_app_s_ground(height: f32) -> SurfaceSnapshot {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
    let geoid = Geoid::parse_pgm(&std::fs::read(path).expect("the geoid's file")).expect("the geoid");
    let mut ground = SurfaceSnapshot::new(Arc::new(geoid));
    let [lat, lon] = JACKSON;
    let centre = TileKey::at(lat, lon, CONTACT_ZOOM).expect("a tile");
    for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
        let (x, y) = (centre.x.wrapping_add_signed(dx), centre.y.wrapping_add_signed(dy));
        let key = TileKey::new(CONTACT_ZOOM, x, y).expect("a tile");
        let tile = TerrainTile::from_heights(key, vec![height; TILE_SIZE * TILE_SIZE]).expect("heights");
        ground.insert_tile(Arc::new(tile)).expect("it goes in");
    }
    ground
}

/// The flat range as another material.
#[derive(Debug)]
struct Flat(AnalyticTerrain, TerrainSurface, f64);

impl TerrainSampler for Flat {
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        TerrainSample { surface: self.1, friction: self.2, ..self.0.sample(lat, lon) }
    }
    fn geoid(&self, lat: f64, lon: f64) -> f64 {
        self.0.geoid(lat, lon)
    }
    fn ready(&self, lat: f64, lon: f64) -> bool {
        self.0.ready(lat, lon)
    }
    fn replay_identity(&self, _lat: f64, _lon: f64) -> Option<String> {
        None
    }
}

/// Run 203: the lead's start on five grounds, and gate W2's 48 on each.
#[test]
#[ignore = "run 203, the lead's creep by the ground's material, a report: by hand, in release, once"]
fn report_the_lead_s_creep_by_its_ground() {
    let [lat, lon] = JACKSON;
    let flat = |surface, friction| -> Arc<dyn TerrainSampler> {
        Arc::new(Flat(AnalyticTerrain::new(lat, lon, 0.0), surface, friction))
    };
    let grounds: [(&str, Arc<dyn TerrainSampler>); 6] = [
        ("the app's at 0 m", Arc::new(the_app_s_ground(0.0))),
        ("the app's at 1 m", Arc::new(the_app_s_ground(1.0))),
        ("the app's at 2000 m", Arc::new(the_app_s_ground(2000.0))),
        ("flat water", flat(TerrainSurface::Water, 0.08)),
        ("flat grass", flat(TerrainSurface::Grass, 0.42)),
        ("flat asphalt", flat(TerrainSurface::Asphalt, 0.78)),
    ];
    let start = |ground: &Arc<dyn TerrainSampler>, a: AircraftDefinition, idle: bool, kt: f64, from: f64| {
        let wheels = a.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
        let altitude_msl = ground.sample(lat, lon).height_msl + wheels;
        let at = InitialCondition { lat, lon, heading: 0.7, altitude_msl, ..Default::default() };
        stood_on(EnvironmentSnapshot { terrain: ground.clone(), ..range() }, at, a, idle, (kt, from, false))
    };
    for (name, ground) in &grounds {
        let s = ground.sample(lat, lon);
        println!("{name}: {:?}, friction {}, {} m", s.surface, s.friction, s.height_msl);
    }
    for (name, ground) in &grounds {
        for rounds in [1, Rule::FLOWN.rounds] {
            pauses::under(Rule { rounds, ..Rule::FLOWN }, || {
                let _admit = Admit::new();
                let mut engine = start(ground, trainer_m7_ground_wind(), false, 25.0, 135.0);
                let (gone, capture) = (Gone::new(&engine), Capture::new(1.0));
                let (mut most, mut lines, mut paused) = ([0.0f64; 2], vec![], String::new());
                for tick in 1..=3600 {
                    if engine.step().expect("a step").paused {
                        paused = format!(", paused at tick {tick}");
                        break;
                    }
                    let now = gone.at(&engine);
                    most = [0, 1].map(|i| most[i].max(now[i].abs()));
                    if tick % 120 == 0 && tick <= 1800 {
                        lines.push(format!(
                            "  {tick}: {:.3} m, {:+.3}°; {}",
                            now[0],
                            now[1],
                            wheels(&capture)
                        ));
                    }
                }
                println!("{name}, {rounds} rounds: {:.3} m and {:.3}° at most{paused}", most[0], most[1]);
                lines.iter().for_each(|l| println!("{l}"));
            });
        }
    }
    let cases: Vec<(f64, f64, bool)> = [5.0, 10.0, 25.0]
        .into_iter()
        .flat_map(|kt| (0..8).flat_map(move |k| [true, false].map(|idle| (kt, 45.0 * f64::from(k), idle))))
        .collect();
    let airplanes: [(&str, fn() -> AircraftDefinition); 2] =
        [("M7's", trainer_m7_ground_wind), ("the players'", trainer_with_systems)];
    for (whose, airplane) in airplanes {
        for (name, ground) in &grounds {
            let rows = in_order(cases.len(), threads(), |i| {
                let _admit = Admit::new();
                let (kt, from, idle) = cases[i];
                let mut engine = start(ground, airplane(), idle, kt, from);
                let (gone, mut most, mut paused) = (Gone::new(&engine), [0.0f64; 2], None);
                for tick in 1..=3600 {
                    if engine.step().expect("a step").paused {
                        paused = Some(tick);
                        break;
                    }
                    let now = gone.at(&engine);
                    most = [0, 1].map(|j| most[j].max(now[j].abs()));
                }
                (most, paused, gone.at(&engine))
            });
            let past = |r: &([f64; 2], Option<i32>, [f64; 2])| r.0[0] > 0.5 || r.0[1] > 1.0;
            let largest = |j: usize| rows.iter().map(|r| r.0[j]).fold(0.0, f64::max);
            println!(
                "{whose} on {name}: {} of 48 past 0.5 m or 1°, {} paused; {:.3} m and {:.3}° at most",
                rows.iter().filter(|r| past(r)).count(),
                rows.iter().filter(|r| r.1.is_some()).count(),
                largest(0),
                largest(1)
            );
            for ((kt, from, idle), r) in cases.iter().zip(&rows).filter(|(_, r)| past(r) || r.1.is_some()) {
                let pause = r.1.map_or(String::new(), |t| format!(", paused at tick {t}"));
                let start = if *idle { "idle" } else { "cold and dark" };
                println!("  {kt} kt from {from}°, {start}: {:.3} m, {:.3}°{pause}", r.0[0], r.0[1]);
            }
        }
    }
}
