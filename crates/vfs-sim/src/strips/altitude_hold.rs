//! The altitude hold's gates, AH2 to AH7 (docs/design/m7-altitude-hold.md, "what each gate reads"),
//! on today's trainer and on the strips, with the autopilot's first law beside the second. AH1 is
//! every existing autopilot test and the corpus, and AH8 is the game's.
use vfs_core::math::{DEG, FOOT, KNOT, wrap_pi};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{AutopilotCommand, EnvironmentSnapshot, VerticalMode, Weather};

use super::fit::optimizer::{in_order, threads};
use super::gate_h::{FULL_FUEL, condition, env};
use super::gate_s::{fly, installation};
use super::live::Admit;
use crate::aerodynamics::RISING_AIR;
use crate::aircraft::trainer_with_systems;
use crate::autopilot::Law;
use crate::engine::SimulationEngine;
use crate::trim::InitialCondition;

const FT_8000: f64 = 8_000.0 * FOOT;
/// 500 ft a minute, m/s.
const CLIMB: f64 = 500.0 * FOOT / 60.0;
/// Where the altitude hold itself asks for no more than [`CLIMB`], metres to go.
const TAKEOVER: f64 = CLIMB / 0.045;
/// The six level starts: knots, and metres over the sea.
const STARTS: [(f64, f64); 6] =
    [(70.0, 0.0), (90.0, 0.0), (110.0, 0.0), (70.0, FT_8000), (90.0, FT_8000), (110.0, FT_8000)];

/// A tick of a flight.
#[derive(Clone, Copy)]
struct Row {
    /// Feet, and feet a minute.
    altitude: f64,
    climb: f64,
    /// Degrees.
    pitch: f64,
    heading: f64,
    /// Knots.
    ias: f64,
    throttle: f64,
    elevator: f64,
}

/// A flight on the autopilot. It ends with an error, the seconds flown and the airspeed, where the
/// autopilot lets go.
struct Held {
    e: SimulationEngine,
    rows: Vec<Row>,
}

type LetGo = (f64, f64);

impl Held {
    /// Level at `kt` on `law`, with heading and altitude held, and the airspeed where asked.
    fn new(strips: bool, law: Law, (kt, altitude_msl): (f64, f64), speed: bool, turbulence: f64) -> Self {
        let a = if strips { installation(true) } else { trainer_with_systems() };
        let at = InitialCondition { altitude_msl, ..condition(kt, FULL_FUEL, 0.0) };
        let weather = Weather { turbulence, ..Weather::default() };
        let environment = EnvironmentSnapshot { weather, ..env() };
        let running = SystemsInitialCondition::Running;
        let mut e = SimulationEngine::new_with_systems(environment, &at, a, running).expect("it trims");
        e.set_autopilot_law(law).unwrap();
        e.paused = false;
        let f = e.snapshot().unwrap().sensors;
        e.ap = AutopilotCommand {
            enabled: true,
            heading_hold: true,
            vertical_mode: VerticalMode::Altitude,
            throttle_hold: speed,
            heading: f.heading,
            altitude: f.altitude_indicated,
            airspeed: f.ias,
            ..Default::default()
        };
        Self { e, rows: vec![] }
    }

    /// Flies until `done` of a tick, `seconds` at most.
    fn until(&mut self, seconds: f64, done: impl Fn(&Row) -> bool) -> Result<bool, LetGo> {
        for _ in 0..ticks(seconds) {
            let s = fly(&mut self.e, 1);
            let row = Row {
                altitude: s.sensors.altitude_indicated / FOOT,
                climb: s.sensors.vertical_speed / FOOT * 60.0,
                pitch: s.sensors.pitch / DEG,
                heading: s.sensors.heading,
                ias: s.sensors.ias / KNOT,
                throttle: s.controls.throttle,
                elevator: s.controls.elevator,
            };
            self.rows.push(row);
            if !self.e.ap.enabled {
                return Err((self.rows.len() as f64 / 120.0, row.ias));
            }
            if done(&row) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn fly(&mut self, seconds: f64) -> Result<(), LetGo> {
        self.until(seconds, |_| false).map(|_| ())
    }

    /// Feet off the altitude held, over `rows` from `from` to `to` seconds after row `start`.
    fn off(&self, start: usize, from: f64, to: f64) -> f64 {
        let target = self.e.ap.altitude / FOOT;
        most(self.rows[start + ticks(from)..start + ticks(to)].iter().map(|r| (r.altitude - target).abs()))
    }

    /// AH5's two: over the last minute, half the second 30 s's range is no more than the first's.
    fn swing(&self) -> [Read; 2] {
        let last = &self.rows[self.rows.len() - ticks(60.0)..];
        let half = |of: fn(&Row) -> f64, least: f64, name| {
            let [first, second] = [&last[..ticks(30.0)], &last[ticks(30.0)..]].map(|rows| {
                0.5 * (most(rows.iter().map(of)) - rows.iter().map(of).fold(f64::INFINITY, f64::min))
            });
            Read { name, value: second, limit: Some(first.max(least)) }
        };
        [half(|r| r.altitude, 1.0, "swing ft"), half(|r| r.pitch, 0.05, "swing °")]
    }
}

fn ticks(seconds: f64) -> usize {
    (seconds * 120.0).round() as usize
}

fn most(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(f64::NEG_INFINITY, f64::max)
}

/// The air rises at this many m/s on this thread, until it's dropped.
struct Rising;
impl Rising {
    fn at(mps: f64) -> Self {
        RISING_AIR.with(|r| r.set(mps));
        Self
    }
}
impl Drop for Rising {
    fn drop(&mut self) {
        RISING_AIR.with(|r| r.set(0.0));
    }
}

/// One of a flight's numbers and the most it may be, if it's judged.
struct Read {
    name: &'static str,
    value: f64,
    limit: Option<f64>,
}

fn at_most(name: &'static str, limit: f64, value: f64) -> Read {
    Read { name, value, limit: Some(limit) }
}

/// Flies every case on both airplanes and both laws, prints them, and holds the second law to its
/// limits. A flight that the autopilot ends on both laws is listed and not judged.
fn judged<C: Copy + Sync + std::fmt::Debug>(
    gate: &str,
    cases: &[C],
    flown: impl Fn(bool, Law, C) -> Result<Vec<Read>, LetGo> + Sync,
) {
    let all: Vec<_> =
        [false, true].into_iter().flat_map(|strips| cases.iter().map(move |c| (strips, *c))).collect();
    let rows = in_order(all.len(), threads(), |i| {
        let _admit = Admit::new();
        let (strips, case) = all[i];
        [Law::FollowedAngle, Law::KeptAngle].map(|law| flown(strips, law, case))
    });
    let say = |flight: &Result<Vec<Read>, LetGo>| match flight {
        Ok(reads) => {
            let reads = reads.iter().map(|r| match r.limit {
                Some(limit) => format!("{} {:.2} of {limit:.2}", r.name, r.value),
                None => format!("{} {:.2}, not judged", r.name, r.value),
            });
            reads.collect::<Vec<_>>().join("; ")
        }
        Err((s, kt)) => format!("the autopilot let go after {s:.1} s at {kt:.1} kt"),
    };
    let (mut failures, mut listed) = (vec![], 0);
    for ((strips, case), [new, old]) in all.iter().zip(&rows) {
        let failed = match (new, old) {
            (Ok(reads), _) => {
                reads.iter().any(|r| r.limit.is_some_and(|limit| r.value.is_nan() || r.value > limit))
            }
            (Err(_), Ok(_)) => true,
            (Err(_), Err(_)) => {
                listed += 1;
                false
            }
        };
        let name = if *strips { "strips" } else { "trainer" };
        println!("{gate} {name} {case:?}{}", if failed { " FAILS" } else { "" });
        println!("    law 2: {}\n    law 1: {}", say(new), say(old));
        if failed {
            failures.push(format!("{name} {case:?}"));
        }
    }
    println!("{gate}: {} flights, {} fail, {listed} let go on both laws", all.len(), failures.len());
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Gate AH2: the held speed changes by 20 kt, and 90 s later it's within 20 ft for a minute.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the altitude hold lands"]
fn ah2_it_holds_as_the_speed_changes() {
    let cases: Vec<_> = STARTS.iter().flat_map(|s| [20.0, -20.0].map(|by| (*s, by))).collect();
    judged("AH2", &cases, |strips, law, (start, by)| {
        let mut h = Held::new(strips, law, start, true, 0.0);
        h.fly(30.0)?;
        h.e.ap.airspeed += by * KNOT;
        let changed = h.rows.len();
        h.fly(150.0)?;
        let [a, b] = h.swing();
        Ok(vec![at_most("off ft", 20.0, h.off(changed, 90.0, 150.0)), a, b])
    });
}

/// Gate AH3: 1,000 ft up and down at 500 ft a minute.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the altitude hold lands"]
fn ah3_a_climb_and_a_descent() {
    let mut cases = vec![];
    for start in STARTS {
        for speed in [true, false] {
            if speed || start.0 > 70.0 {
                cases.extend([1.0, -1.0].map(|way| (start, way, speed)));
            }
        }
    }
    judged("AH3 (start, way, speed held)", &cases, |strips, law, (start, way, speed)| {
        let mut h = Held::new(strips, law, start, speed, 0.0);
        h.fly(10.0)?;
        let to = h.e.ap.altitude + way * 1_000.0 * FOOT;
        h.e.ap.vertical_mode = VerticalMode::VerticalSpeed;
        h.e.ap.vertical_speed = way * CLIMB;
        let near = (to - way * TAKEOVER) / FOOT;
        let there = h.until(300.0, |r| way * (r.altitude - near) >= 0.0)?;
        assert!(there, "it never got near");
        let last = &h.rows[h.rows.len() - ticks(30.0)..];
        let mean = last.iter().map(|r| r.climb).sum::<f64>() / last.len() as f64;
        let stopped = last.iter().any(|r| r.throttle >= 1.0 || r.throttle <= 0.0);
        let rate = (mean - way * 500.0).abs();
        h.e.ap.vertical_mode = VerticalMode::Altitude;
        h.e.ap.altitude = to;
        let takeover = h.rows.len();
        h.fly(150.0)?;
        let past = most(h.rows[takeover..].iter().map(|r| way * (r.altitude - to / FOOT)));
        let [a, b] = h.swing();
        Ok(vec![
            Read { name: "rate ft/min", value: rate, limit: (!stopped).then_some(50.0) },
            at_most("past ft", 50.0, past),
            at_most("settled ft", 20.0, h.off(takeover, 90.0, 150.0)),
            a,
            b,
        ])
    });
}

/// Gate AH4: 180° round on the heading hold.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the altitude hold lands"]
fn ah4_a_half_turn() {
    judged("AH4", &STARTS, |strips, law, start| {
        let mut h = Held::new(strips, law, start, true, 0.0);
        h.fly(10.0)?;
        let away = |r: &Row, bug: f64| (wrap_pi((r.heading - bug) * DEG) / DEG).abs();
        for _ in 0..2 {
            let bug = (h.e.ap.heading + 90.0) % 360.0;
            h.e.ap.heading = bug;
            assert!(h.until(180.0, |r| away(r, bug) <= 2.0)?, "it never got round");
        }
        h.fly(160.0)?;
        let bug = h.e.ap.heading;
        let round = h.rows.iter().rposition(|r| away(r, bug) > 2.0).map_or(0, |i| i + 1);
        let turn = h.off(0, 0.0, h.rows.len() as f64 / 120.0);
        let [a, b] = h.swing();
        Ok(vec![
            at_most("in the turn ft", 60.0, turn),
            at_most("after ft", 20.0, h.off(round, 60.0, 120.0)),
            a,
            b,
        ])
    });
}

/// Gate AH5 in turbulence: the elevator moves at most 1.1 times as much as on the first law. Its
/// limits are the first law's own numbers, so it judges for itself.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the altitude hold lands"]
fn ah5_the_elevator_in_rough_air() {
    let mut cases = vec![];
    for strips in [false, true] {
        for kt in [75.0, 90.0] {
            cases.extend([2.0 / 3.0, 1.0].map(|turbulence| (strips, kt, turbulence)));
        }
    }
    let rows = in_order(cases.len(), threads(), |i| {
        let _admit = Admit::new();
        let (strips, kt, turbulence) = cases[i];
        [Law::FollowedAngle, Law::KeptAngle].map(|law| {
            let mut h = Held::new(strips, law, (kt, 0.0), true, turbulence);
            h.fly(120.0)?;
            let last: Vec<f64> = h.rows[ticks(60.0)..].iter().map(|r| r.elevator).collect();
            let mean = last.iter().sum::<f64>() / last.len() as f64;
            let rms = |x: Vec<f64>| (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt();
            let about = rms(last.iter().map(|e| e - mean).collect());
            Ok::<_, LetGo>([about, rms(last.windows(2).map(|w| w[1] - w[0]).collect())])
        })
    });
    let mut failures = vec![];
    for (case, [new, old]) in cases.iter().zip(rows) {
        println!("AH5 (strips, kt, turbulence) {case:?}: law 2 {new:.5?}, law 1 {old:.5?}");
        let fine = match (new, old) {
            (Ok(new), Ok(old)) => new.iter().zip(old).all(|(new, old)| *new <= 1.1 * old),
            (new, old) => new.is_ok() || old.is_err(),
        };
        if !fine {
            failures.push(case);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

/// Gate AH6: in air that rises or sinks at 1 m/s it's within 20 ft after two minutes, for a minute.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the altitude hold lands"]
fn ah6_rising_air() {
    let cases = [(75.0, 1.0), (75.0, -1.0), (90.0, 1.0), (90.0, -1.0)];
    judged("AH6 (kt, rising m/s)", &cases, |strips, law, (kt, rising)| {
        let mut h = Held::new(strips, law, (kt, 0.0), true, 0.0);
        h.fly(10.0)?;
        let _air = Rising::at(rising);
        let began = h.rows.len();
        h.fly(180.0)?;
        Ok(vec![at_most("off ft", 20.0, h.off(began, 120.0, 180.0))])
    });
}

/// Gate AH7: 30 s in air that rises or sinks at 10 m/s, which it can't fly against, and then still
/// air: it comes back without going far past.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the altitude hold lands"]
fn ah7_back_from_a_limit() {
    let cases = [(75.0, 10.0), (75.0, -10.0), (90.0, 10.0), (90.0, -10.0)];
    judged("AH7 (kt, rising m/s)", &cases, |strips, law, (kt, rising)| {
        let mut h = Held::new(strips, law, (kt, 0.0), true, 0.0);
        h.fly(10.0)?;
        {
            let _air = Rising::at(rising);
            h.fly(30.0)?;
        }
        let still = h.rows.len();
        h.fly(180.0)?;
        let target = h.e.ap.altitude / FOOT;
        let away = h.rows[still - 1].altitude - target;
        let past = most(h.rows[still..].iter().map(|r| -away.signum() * (r.altitude - target)));
        let pitch = h.rows[..still].iter().map(|r| r.pitch);
        let [lowest, highest] = [-most(pitch.clone().map(|p| -p)), most(pitch)];
        Ok(vec![
            at_most("past ft", 50.0, past),
            at_most("settled ft", 20.0, h.off(still, 120.0, 180.0)),
            Read { name: "away ft", value: away, limit: None },
            Read { name: "lowest °", value: lowest, limit: None },
            Read { name: "highest °", value: highest, limit: None },
        ])
    });
}

/// Reported only: the engine at idle with the altitude held, from 90 kt: when each law's autopilot lets go.
#[test]
#[ignore = "reported only: m7-altitude-hold.md, the danger the plan doesn't name"]
fn at_idle_with_the_altitude_held() {
    for strips in [false, true] {
        for law in [Law::FollowedAngle, Law::KeptAngle] {
            let _admit = Admit::new();
            let mut h = Held::new(strips, law, (90.0, 0.0), false, 0.0);
            h.fly(5.0).unwrap();
            let idle = vfs_core::types::Controls { throttle: 0.0, ..h.e.controls };
            h.e.set_controls(idle).unwrap();
            let gone = h.fly(120.0);
            let last = h.rows.last().unwrap();
            let target = h.e.ap.altitude / FOOT;
            println!(
                "idle, strips {strips}, {law:?}: {gone:.1?}, {:+.0} ft off, pitch {:.1}°, {:.1} kt",
                last.altitude - target,
                last.pitch,
                last.ias
            );
        }
    }
}
