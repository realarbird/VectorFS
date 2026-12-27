//! The autopilot's gates on the strips, HH2 to HH6 (docs/design/m7-strip-heading-hold.md, taken over
//! by m7-strip-step7.md, item 5). HH1 is every existing autopilot test and the corpus.
//!
//! The flights are the engine's, with the systems and the released pair's own trim, so that the gain
//! is the one the engine takes from the aircraft. The bank's rms is over the last of two minutes.
use std::sync::Arc;

use vfs_core::flight_model::StripAerodynamicsState;
use vfs_core::math::{DEG, FOOT, Vec3, add, cross, qconj, qmul, qnormalize, rotate, sub, unrotate, wrap_pi};
use vfs_core::types::{
    AircraftDefinition, AutopilotCommand, Controls, EnvironmentSnapshot, SimulationState, VerticalMode,
    Weather,
};

use super::fit::optimizer::{in_order, threads};
use super::flight::{Flight, Harness, trim_strips};
use super::gate_a::to_its_end;
use super::gate_h::{FULL_FUEL, KT, LIGHT_FUEL, condition, env, the_harness};
use super::gate_s::{fly, installation, public};
use super::live::Admit;
use super::revision2::without_them;
use super::spin_entries::one_change::{ARMS, arm};
use crate::aircraft::{trainer_m7_ground_wind, trainer_with_systems};
use crate::autopilot::{BANK_GAIN_OVER, Falls, HEADING_GAIN_FALLS, heading_gain};
use crate::engine::SimulationEngine;
use crate::sensors::read_sensors;
use crate::terrain::AnalyticTerrain;
use crate::trim::{InitialCondition, create_state_with_systems, trim_installed};
use vfs_core::systems::SystemsInitialCondition;

/// The gain the current model keeps.
const TODAY: f64 = 2.5;
const FT_8000: f64 = 2438.4;

/// `f` with `gain` in place of the aircraft's own, on this thread.
fn with_gain<T>(gain: Option<f64>, f: impl FnOnce() -> T) -> T {
    BANK_GAIN_OVER.with(|g| g.set(gain));
    let out = f();
    BANK_GAIN_OVER.with(|g| g.set(None));
    out
}

/// `f` with the heading's gain falling with airspeed as `falls`, on this thread.
fn with_the_falling_gain<T>(falls: Option<Falls>, f: impl FnOnce() -> T) -> T {
    HEADING_GAIN_FALLS.with(|g| g.set(falls));
    let out = f();
    HEADING_GAIN_FALLS.with(|g| g.set(None));
    out
}

/// The current model with its wind and without its thermals, as `installation(true)` has the strips'.
fn current() -> AircraftDefinition {
    let mut a = trainer_m7_ground_wind();
    a.flight_model.as_mut().unwrap().wind.as_mut().unwrap().thermals = None;
    a
}

/// `env` in `weather`, and in rough air with its ground 1,000 ft under the sea. The gusts' size goes by the
/// height over the ground, and `env`'s, 10 km down, gives those of high altitude.
pub(super) fn env_in(weather: Weather) -> EnvironmentSnapshot {
    let env = EnvironmentSnapshot { weather, ..env() };
    if weather.turbulence == 0.0 {
        return env;
    }
    let at = condition(90.0, FULL_FUEL, 0.0);
    EnvironmentSnapshot { terrain: Arc::new(AnalyticTerrain::new(at.lat, at.lon, -1_000.0 * FOOT)), ..env }
}

/// `a` trimmed level at `kt`, sea level, full fuel, flaps up.
fn trimmed(a: AircraftDefinition, kt: f64, weather: Weather, seed: u32) -> SimulationEngine {
    let t = trim_installed(&a, &env(), &condition(kt, FULL_FUEL, 0.0)).expect("it trims");
    let env = EnvironmentSnapshot { turbulence_seed: seed, ..env_in(weather) };
    let mut e = SimulationEngine::from_state(env, t.state, t.controls, a).expect("the engine takes it");
    e.paused = false;
    e
}

/// Holds the engine's heading, and its altitude and speed where asked.
fn hold(e: &mut SimulationEngine, altitude: bool, speed: bool) {
    let f = e.snapshot().unwrap().sensors;
    e.ap = AutopilotCommand {
        enabled: true,
        heading_hold: true,
        vertical_mode: if altitude { VerticalMode::Altitude } else { VerticalMode::Off },
        throttle_hold: speed,
        heading: f.heading,
        altitude: f.altitude_indicated,
        airspeed: f.ias,
        ..Default::default()
    };
}

fn rms(x: &[f64]) -> f64 {
    (x.iter().map(|b| b * b).sum::<f64>() / x.len() as f64).sqrt()
}

/// The gain in use is the aircraft's own: the strips', half of it, with the group, and today's
/// without; after a reset, in a replay and after a change of the engine's aircraft too.
#[test]
fn hh_the_gain_is_the_aircraft_s_own_at_each_use() {
    let _admit = Admit::new();
    // 2 s of a 30° change, as the engine's state at its end.
    let turned = |e: &mut SimulationEngine| {
        hold(e, true, false);
        e.ap.heading = (e.ap.heading + 30.0) % 360.0;
        fly(e, 240);
        format!("{:?}", e.state)
    };
    let start = |a: fn() -> AircraftDefinition| trimmed(a(), 80.0, Weather::default(), 172);
    let strips: fn() -> AircraftDefinition = || installation(true);
    let [on_strips, on_current] = [(strips, 1.25), (current as fn() -> _, TODAY)].map(|(a, own)| {
        let own_turn = turned(&mut start(a));
        let [half, whole] = [1.25, TODAY].map(|g| with_gain(Some(g), || turned(&mut start(a))));
        assert_ne!(half, whole);
        assert_eq!(own_turn, if own == TODAY { whole } else { half }, "a gain of {own}");
        own_turn
    });

    // One engine flies the current model, then the strips, then the current model again.
    let mut e = start(current);
    for (a, want) in [(strips, &on_strips), (current as fn() -> _, &on_current), (strips, &on_strips)] {
        turned(&mut e);
        let fresh = start(a);
        e.aircraft = a();
        e.reset(fresh.state.clone(), fresh.controls).unwrap();
        e.paused = false;
        assert_eq!(&turned(&mut e), want, "after a change of the aircraft and a reset");
    }
    // And a replay of it, in an engine that has flown something else.
    let recording = e.recording().unwrap();
    let mut other = start(strips);
    turned(&mut other);
    let mut session = other.begin_replay(recording).unwrap();
    to_its_end(&mut session, &mut other);
    assert_eq!(format!("{:?}", other.state), on_strips, "a replay");
}

/// One of HH2's cases: the speed, the flaps, the fuel and the height.
type Case = (f64, f64, f64, f64);

fn hh2_cases() -> Vec<Case> {
    let mut cases = vec![];
    for ft in [0.0, FT_8000] {
        for flaps in [0.0, 1.0 / 3.0, 1.0] {
            for fuel in [FULL_FUEL, LIGHT_FUEL] {
                cases.extend((0..8).map(|k| (55.0 + 5.0 * f64::from(k), flaps, fuel, ft)));
            }
        }
    }
    cases
}

struct Swing {
    /// Half the bank's range at 50 to 60 s, °, and whether the autopilot was still on.
    swing: f64,
    on: bool,
    alpha_deg: f64,
    /// The least airspeed over the same ten seconds, kt.
    least_kt: f64,
}

/// HH2's flight of `case`: `a`, trimmed on `h`, after 3°/s of roll in still air, the heading held.
fn swing(h: &Harness, a: AircraftDefinition, case: Case) -> Option<Swing> {
    let (kt, flaps, fuel, altitude_msl) = case;
    let at = InitialCondition { altitude_msl, ..condition(kt, fuel, 0.0) };
    let (flight, c, _) = trim_strips(h, &env(), &at, flaps, &mut h.scratch()).ok()?;
    let running = SystemsInitialCondition::Running;
    let (r, rc) = create_state_with_systems(&trainer_with_systems(), &env(), &at, 0.0, running).unwrap();
    let state = SimulationState { systems: r.systems, ..flight.state };
    let mut s = public(&a, &state, &flight.memory);
    s.omega[0] += 3.0 * DEG;
    let c = Controls { systems: rc.systems, ..c };
    let mut e = SimulationEngine::from_state(env(), s, c, a).expect("the engine takes it");
    e.paused = false;
    let alpha_deg = e.snapshot().unwrap().sensors.alpha / DEG;
    hold(&mut e, false, false);
    let rows: Vec<_> = (0..60 * 120)
        .map(|_| {
            let s = fly(&mut e, 1).sensors;
            (s.roll / DEG, s.ias)
        })
        .collect();
    let last = &rows[50 * 120..];
    let (low, high) = last.iter().fold((f64::MAX, f64::MIN), |(l, h), (b, _)| (l.min(*b), h.max(*b)));
    let least_kt = last.iter().fold(f64::MAX, |l, (_, v)| l.min(*v)) / KT;
    Some(Swing { swing: 0.5 * (high - low), on: e.ap.enabled, alpha_deg, least_kt })
}

/// Gate HH2: after 3°/s of roll in still air, with the heading held, the swing at 50 to 60 s is under
/// 0.1° at every speed that trims from 55 to 90 kt, both fuel loads, flaps 0, 10 and 30, at sea level
/// and 8,000 ft. The swing is half the bank's range, as in the runs before it.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the strips' autopilot or numbers lands"]
fn hh2_the_swing_dies_away() {
    let cases = hh2_cases();
    let h = the_harness();
    let rows = in_order(cases.len(), threads(), |i| {
        let _admit = Admit::new();
        let flown = swing(&h, installation(true), cases[i])?;
        Some((flown.swing, flown.on))
    });
    let (mut failures, mut flown) = (vec![], 0);
    for (case, row) in cases.iter().zip(rows) {
        let Some((swing, on)) = row else {
            println!("HH2 {case:?}: no trim");
            continue;
        };
        flown += 1;
        println!("HH2 {case:?}: {swing:.4}°{}", if on { "" } else { ", and the autopilot went off" });
        if !on || swing.is_nan() || swing >= 0.1 {
            failures.push(case);
        }
    }
    println!("HH2: {flown} of {} trim and fly, {} fail", cases.len(), failures.len());
    assert!(flown > 80 && failures.is_empty(), "{failures:?}");
}

/// Two minutes with the heading and altitude held in `turbulence`: the last minute's rms of bank, °,
/// or when the autopilot went off, s.
fn rough(a: AircraftDefinition, kt: f64, turbulence: f64, seed: u32) -> Result<f64, f64> {
    let mut e = trimmed(a, kt, Weather { turbulence, ..Weather::default() }, seed);
    hold(&mut e, true, false);
    let mut banks = vec![];
    for t in 0..120 * 120 {
        banks.push(fly(&mut e, 1).sensors.roll / DEG);
        if !e.ap.enabled {
            return Err(f64::from(t) / 120.0);
        }
    }
    Ok(rms(&banks[60 * 120..]))
}

/// Gate HH3: in moderate and severe turbulence at 65, 75 and 90 kt the bank's rms is at most 1.1 times
/// what today's gain gives on the strips, and the autopilot stays on wherever it does with today's.
/// The gate is on the seed of the runs before it; two more are printed, and gate nothing.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the strips' autopilot or numbers lands"]
fn hh3_in_rough_air() {
    let mut cases = vec![];
    for seed in [172, 1, 2] {
        for turbulence in [2.0 / 3.0, 1.0] {
            cases.extend([65.0, 75.0, 90.0].map(|kt| (seed, turbulence, kt)));
        }
    }
    let rows = in_order(cases.len(), threads(), |i| {
        let _admit = Admit::new();
        let (seed, turbulence, kt) = cases[i];
        [None, Some(TODAY)].map(|gain| with_gain(gain, || rough(installation(true), kt, turbulence, seed)))
    });
    let mut failures = vec![];
    for (case, [own, today]) in cases.iter().zip(rows) {
        println!("HH3 (seed, turbulence, kt) {case:?}: {own:.3?}, with today's gain {today:.3?}");
        let fine = match (own, today) {
            (Ok(own), Ok(today)) => own <= 1.1 * today,
            (Err(_), Ok(_)) => false,
            (_, Err(_)) => true,
        };
        if case.0 == 172 && !fine {
            failures.push(case);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

/// Gate HH4: in light turbulence at 60 to 90 kt the bank's rms is at most the current model's and
/// 0.05°. At 60 kt it's known to fail since the ground was put right: the current model's autopilot lets go
/// there, so there's nothing to compare with (m7-strip-heading-hold.md).
#[test]
#[ignore = "slow (minutes in release); must pass at 65 to 90 kt before a change to the strips' autopilot or numbers lands"]
fn hh4_in_light_turbulence_beside_the_current_model() {
    let speeds = [60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0];
    let rows = in_order(speeds.len(), threads(), |i| {
        let _admit = Admit::new();
        [installation(true), current()].map(|a| rough(a, speeds[i], 1.0 / 3.0, 172))
    });
    let mut failures = vec![];
    for (kt, [strips, current]) in speeds.iter().zip(rows) {
        println!("HH4 {kt} kt: {strips:.3?}, the current model {current:.3?}");
        if !matches!((strips, current), (Ok(s), Ok(c)) if s <= c + 0.05) {
            failures.push(kt);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

/// HH5's turn at `kt`: how far it goes past, °, when it's within 2° for good, s, and whether the
/// autopilot is still on.
fn quarter_turn(kt: f64) -> (f64, f64, bool) {
    let mut e = trimmed(installation(true), kt, Weather::default(), 172);
    hold(&mut e, true, true);
    let to = (e.ap.heading + 90.0) % 360.0;
    fly(&mut e, 5 * 120);
    e.ap.heading = to;
    let errors: Vec<f64> =
        (0..115 * 120).map(|_| wrap_pi((fly(&mut e, 1).sensors.heading - to) * DEG) / DEG).collect();
    let past = errors.iter().fold(0.0f64, |m, e| m.max(*e));
    let within = errors.iter().rposition(|e| e.abs() > 2.0).map_or(0.0, |t| t as f64 / 120.0);
    (past, within, e.ap.enabled)
}

/// Gate HH5: a 90° change at 65 to 90 kt in still air, the altitude and speed held, goes at most 1°
/// past, and is within 2° for good no later than with today's gain.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the strips' autopilot or numbers lands"]
fn hh5_a_quarter_turn() {
    let speeds = [65.0, 70.0, 75.0, 80.0, 85.0, 90.0];
    let rows = in_order(speeds.len(), threads(), |i| {
        let _admit = Admit::new();
        [None, Some(TODAY)].map(|gain| with_gain(gain, || quarter_turn(speeds[i])))
    });
    let mut failures = vec![];
    for (kt, [(past, within, on), (past_today, within_today, _)]) in speeds.iter().zip(rows) {
        println!(
            "HH5 {kt} kt: {past:.2}° past, within 2° after {within:.1} s; with today's gain \
             {past_today:.2}°, {within_today:.1} s"
        );
        if !on || past > 1.0 || within > within_today {
            failures.push(kt);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

// ---------------------------------------------------------------------------------------------
// HH6, the linear model.

/// The state about a trim: a small turn of the body (3), the velocity in body axes (3), the rates
/// (3), the elevator, aileron and rudder, and the RPM.
const N: usize = 13;

struct About<'a> {
    h: &'a Harness,
    env: EnvironmentSnapshot,
    flight: Flight,
    c: Controls,
}

impl About<'_> {
    fn state(&self, x: &[f64; N]) -> SimulationState {
        let s = &self.flight.state;
        let attitude =
            qnormalize(qmul(s.attitude, [1.0, 0.5 * x[0], 0.5 * x[1], 0.5 * x[2]])).expect("an attitude");
        let body = add(unrotate(s.attitude, s.velocity), [x[3], x[4], x[5]]);
        SimulationState {
            attitude,
            velocity: rotate(attitude, body),
            omega: add(s.omega, [x[6], x[7], x[8]]),
            surfaces: [s.surfaces[0] + x[9], s.surfaces[1] + x[10], s.surfaces[2] + x[11], s.surfaces[3]],
            rpm: s.rpm + x[12],
            ..s.clone()
        }
    }

    fn rates(&self, s: &SimulationState, m: &StripAerodynamicsState) -> [f64; N] {
        let d = self.h.derivatives(&self.env, s, &self.c, m, &mut self.h.scratch()).expect("its rates");
        let turn = qmul(qconj(s.attitude), [d[6], d[7], d[8], d[9]]);
        let turn: Vec3 = [2.0 * turn[1], 2.0 * turn[2], 2.0 * turn[3]];
        let body = unrotate(s.attitude, s.velocity);
        let accel = sub(unrotate(s.attitude, [d[3], d[4], d[5]]), cross(turn, body));
        [
            turn[0], turn[1], turn[2], accel[0], accel[1], accel[2], d[10], d[11], d[12], d[15], d[16],
            d[17], d[14],
        ]
    }

    fn memory(&self, s: &SimulationState) -> (Vec<f64>, Vec<f64>) {
        let t = self.h.targets(&self.env, s, &self.c, &mut self.h.scratch()).expect("its targets");
        ([t.tail, t.fin].concat(), [t.tail_tau, t.fin_tau].concat())
    }

    /// Roll, heading, sideslip and yaw rate, as the autopilot reads them.
    fn read(&self, s: &SimulationState) -> [f64; 4] {
        let f = read_sensors(s, &self.c, &self.env, &self.h.a).expect("its sensors");
        [f.roll, wrap_pi(f.heading * DEG), f.beta, f.yaw_rate]
    }

    /// Central differences of a step `size` times (0.01°, 0.005 m/s, 0.01°/s, 0.01°, 0.1 RPM).
    fn print(&self, size: f64) {
        let steps: [f64; N] = std::array::from_fn(|j| {
            size * match j {
                0..=2 | 6..=11 => 0.01 * DEG,
                3..=5 => 0.005,
                _ => 0.1,
            }
        });
        let at = |j: usize, by: f64| {
            let mut x = [0.0; N];
            x[j] = by;
            self.state(&x)
        };
        let row = |name: &str, i: usize, v: &[f64]| {
            let v: Vec<String> = v.iter().map(|x| format!("{x:.9e}")).collect();
            println!("{name} {i} {}", v.join(" "));
        };
        let m = &self.flight.memory;
        let (_, tau) = self.memory(&self.flight.state);
        row("tau", 0, &tau);
        for (j, h) in steps.iter().enumerate() {
            let (up, down) = (at(j, *h), at(j, -h));
            let slope =
                |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| (a - b) / (2.0 * h)).collect::<Vec<_>>();
            row("A", j, &slope(&self.rates(&up, m), &self.rates(&down, m)));
            row("T", j, &slope(&self.memory(&up).0, &self.memory(&down).0));
            row("C", j, &slope(&self.read(&up), &self.read(&down)));
        }
        let tail = m.tail_downwash_mps.len();
        for j in 0..tau.len() {
            let h = 0.005 * size;
            let moved = |by: f64| {
                let mut m = m.clone();
                if j < tail {
                    m.tail_downwash_mps[j] += by;
                } else {
                    m.fin_sidewash_mps[j - tail] += by;
                }
                self.rates(&self.flight.state, &m)
            };
            let (up, down) = (moved(h), moved(-h));
            row("G", j, &up.iter().zip(&down).map(|(a, b)| (a - b) / (2.0 * h)).collect::<Vec<_>>());
        }
    }
}
/// Gate HH6's matrices: the linear model at 55 to 90 kt, at sea level and 8,000 ft, printed by columns
/// for m7-strip-runs' 101-heading-hold-linear.py: the state's rates by the state (A) and by the wake's
/// memory (G), the memory's targets by the state (T), its time constants, and what the autopilot reads
/// by the state (C). 119-hh6.py closes the loop round them and is the gate.
#[test]
#[ignore = "prints HH6's matrices, by hand, in release"]
fn hh6_the_linear_model_s_matrices() {
    let h = the_harness();
    for (name, altitude_msl) in [("strips", 0.0), ("strips-8000ft", FT_8000)] {
        for kt in (0..8).map(|k| 55.0 + 5.0 * f64::from(k)) {
            matrices(&h, name, kt, altitude_msl);
        }
    }
}

/// One case of HH6's matrices, on `h`.
fn matrices(h: &Harness, name: &str, kt: f64, altitude_msl: f64) {
    let at = InitialCondition { altitude_msl, ..condition(kt, FULL_FUEL, 0.0) };
    let (flight, c, _) = match trim_strips(h, &env(), &at, 0.0, &mut h.scratch()) {
        Ok(start) => start,
        Err(why) => {
            println!("# {name} {kt}: {why}");
            return;
        }
    };
    let about = About { h, env: env(), flight, c };
    let s = read_sensors(&about.flight.state, &c, &about.env, &h.a).expect("its sensors");
    let l = &h.a.limits;
    println!(
        "case {name} kt {kt} flaps 0 fuel {FULL_FUEL} step 1 alpha {:.3} tas {:.3} aileron {:.5} rudder {:.5}",
        s.alpha / DEG,
        s.tas,
        l.aileron,
        l.rudder
    );
    about.print(1.0);
}

/// HH2's two failing cases on the second profile revision, without each of its four changes, and without
/// any (m7-strip-heading-hold.md, "HH2's two failures, one change at a time"), then HH6's matrices for each.
#[test]
#[ignore = "by hand, in release, reported only"]
fn hh2_with_each_change_left_out() {
    let mut arms: Vec<(&str, Harness)> = ARMS[..5].iter().map(|(name, edit)| (*name, arm(*edit))).collect();
    arms.push(("none-of-the-four", arm(|d| *d = without_them(d))));
    let cases = [(55.0, 0.0, FULL_FUEL, 0.0), (55.0, 0.0, FULL_FUEL, FT_8000)];
    let rows = in_order(arms.len() * cases.len(), threads(), |i| {
        let _admit = Admit::new();
        let h = &arms[i / cases.len()].1;
        let mut a = installation(true);
        a.flight_model.as_mut().unwrap().strips = Some(h.d.clone());
        swing(h, a, cases[i % cases.len()])
    });
    for (i, row) in rows.into_iter().enumerate() {
        let (name, case) = (arms[i / cases.len()].0, cases[i % cases.len()]);
        match row {
            Some(Swing { swing, on, alpha_deg, least_kt }) => println!(
                "{name} {case:?}: {swing:.4}°, trimmed at {alpha_deg:.2}°, {least_kt:.1} kt at least{}",
                if on { "" } else { ", and the autopilot went off" }
            ),
            None => println!("{name} {case:?}: no trim"),
        }
    }
    for (name, h) in &arms {
        for (place, altitude_msl) in [("", 0.0), ("-8000ft", FT_8000)] {
            matrices(h, &format!("{name}{place}"), 55.0, altitude_msl);
        }
    }
}

/// The laws on trial are the note's: in step, 1.4 at 90 kt and over and no lower than at 50 kt; the line,
/// 1.4 at 65 kt and over and 0.85 at 55 kt and under. Off, it's 1.4 at every airspeed.
#[test]
fn the_falling_gain_is_the_note_s() {
    let at = |falls: Option<Falls>, kt: f64| with_the_falling_gain(falls, || heading_gain(kt * KT));
    for (kt, in_step, line) in [
        (0.0, 0.7778, 0.85),
        (50.0, 0.7778, 0.85),
        (55.0, 0.8556, 0.85),
        (57.5, 0.8944, 0.9875),
        (60.0, 0.9333, 1.125),
        (65.0, 1.0111, 1.4),
        (90.0, 1.4, 1.4),
        (120.0, 1.4, 1.4),
    ] {
        for (falls, gain) in [(Falls::InStep, in_step), (Falls::Line, line)] {
            assert!((at(Some(falls), kt) - gain).abs() < 1e-4, "{falls:?}, {kt} kt: {}", at(Some(falls), kt));
        }
        assert_eq!(at(None, kt), 1.4);
    }
}

/// The profile without the fin's fade.
fn unfaded() -> Harness {
    let (_, edit) = ARMS.iter().find(|(name, _)| *name == "no-fin-fade").expect("its arm");
    arm(*edit)
}

/// HH6's matrices between its own speeds, where the straight line is looked at too, and without the fade.
#[test]
#[ignore = "prints the straight line's matrices, by hand, in release"]
fn the_line_s_matrices() {
    let (h, unfaded) = (the_harness(), unfaded());
    for (place, altitude_msl) in [("", 0.0), ("-8000ft", FT_8000)] {
        for kt in [57.5, 62.5] {
            matrices(&h, &format!("strips{place}"), kt, altitude_msl);
            matrices(&unfaded, &format!("no-fin-fade{place}"), kt, altitude_msl);
        }
    }
}

/// The heading's gain in step with the airspeed (m7-strip-heading-hold.md, "The gain at 55 kt", A).
#[test]
#[ignore = "the trial of the falling heading gain, by hand, in release, once"]
fn the_falling_heading_gain() {
    the_trial(Falls::InStep);
}

/// The heading's gain on a straight line from 55 to 65 kt (the same note, "One more law").
#[test]
#[ignore = "the trial of the straight line, by hand, in release, once"]
fn the_heading_gain_on_a_line() {
    the_trial(Falls::Line);
}

/// `law` on HH2's cases, the two at 55 kt without the fin's fade too, and on HH5's turns beside the
/// present law's.
fn the_trial(law: Falls) {
    let h = the_harness();
    let unfaded = unfaded();
    let mut a_unfaded = installation(true);
    a_unfaded.flight_model.as_mut().unwrap().strips = Some(unfaded.d.clone());
    let cases = hh2_cases();
    let two = [0.0, FT_8000].map(|ft| (55.0, 0.0, FULL_FUEL, ft));
    let mut failures = vec![];
    let rows = in_order(cases.len() + two.len(), threads(), |i| {
        let _admit = Admit::new();
        with_the_falling_gain(Some(law), || match cases.get(i) {
            Some(case) => swing(&h, installation(true), *case),
            None => swing(&unfaded, a_unfaded.clone(), two[i - cases.len()]),
        })
    });
    for (i, row) in rows.into_iter().enumerate() {
        let (name, case) =
            cases.get(i).map_or_else(|| ("without the fade", two[i - cases.len()]), |c| ("the profile", *c));
        match row {
            None => println!("HH2 {name} {case:?}: no trim"),
            Some(x) => {
                println!("HH2 {name} {case:?}: {:.4}°{}", x.swing, if x.on { "" } else { ", went off" });
                if !x.on || x.swing.is_nan() || x.swing >= 0.1 {
                    failures.push(format!("HH2 {name} {case:?}"));
                }
            }
        }
    }
    let speeds = [65.0, 70.0, 75.0, 80.0, 85.0, 90.0];
    let rows = in_order(speeds.len(), threads(), |i| {
        let _admit = Admit::new();
        let new = with_the_falling_gain(Some(law), || quarter_turn(speeds[i]));
        [new, quarter_turn(speeds[i]), with_gain(Some(TODAY), || quarter_turn(speeds[i]))]
    });
    for (kt, [new, present, whole]) in speeds.iter().zip(rows) {
        println!(
            "HH5 {kt} kt: {:.2}° past, within 2° after {:.1} s; the present law {:.2}°, {:.1} s; a bank gain \
             of 2.5 {:.2}°, {:.1} s",
            new.0, new.1, present.0, present.1, whole.0, whole.1
        );
        if !new.2 || new.0 > 1.0 || new.1 > whole.1 {
            failures.push(format!("HH5 {kt} kt"));
        }
        if new.1 > present.1 + 2.0 {
            failures.push(format!("HH5's second limit {kt} kt"));
        }
    }
    println!("fails: {failures:?}");
}

/// Two minutes as [`rough`] flies them, kept whole.
struct Ride {
    /// By tick, up to the one where the autopilot lets go: the bank, °, and the airspeed, kt.
    banks: Vec<f64>,
    ias: Vec<f64>,
    /// When it lets go, s, and what it read then.
    off: Option<(f64, String)>,
}

impl Ride {
    fn new(a: AircraftDefinition, kt: f64, turbulence: f64, seed: u32) -> Self {
        let mut e = trimmed(a, kt, Weather { turbulence, ..Weather::default() }, seed);
        hold(&mut e, true, false);
        let mut ride = Ride { banks: vec![], ias: vec![], off: None };
        for t in 0..120 * 120 {
            let s = fly(&mut e, 1).sensors;
            ride.banks.push(s.roll / DEG);
            ride.ias.push(s.ias / KT);
            if !e.ap.enabled {
                let (alpha, height) = (s.alpha / DEG, s.altitude_indicated / FOOT);
                let read = format!(
                    "{:.1} kt, bank {:+.1}°, α {alpha:.1}°, the warning {:.2}, {height:.0} ft",
                    s.ias / KT,
                    s.roll / DEG,
                    s.stall
                );
                ride.off = Some((f64::from(t) / 120.0, read));
                break;
            }
        }
        ride
    }

    /// The bank's rms from `from` s to `to`, °, as far as it was flown.
    fn rms(&self, from: usize, to: usize) -> f64 {
        let end = (to * 120).min(self.banks.len());
        rms(&self.banks[(from * 120).min(end)..end])
    }

    /// What [`rough`] says of it.
    fn judged(&self) -> Result<f64, f64> {
        self.off.as_ref().map_or_else(|| Ok(self.rms(60, 120)), |(t, _)| Err(*t))
    }

    fn by_ten_seconds(&self) -> String {
        let last = self.banks.len().div_ceil(1200);
        (0..last).map(|i| format!("{:.2}", self.rms(10 * i, 10 * (i + 1)))).collect::<Vec<_>>().join(" ")
    }

    fn least_kt(&self) -> f64 {
        self.ias.iter().fold(f64::MAX, |least, v| least.min(*v))
    }
}

/// Gate HH3's limit, for `own` beside today's gain.
fn hh3_holds(own: Result<f64, f64>, today: Result<f64, f64>) -> bool {
    match (own, today) {
        (Ok(own), Ok(today)) => own <= 1.1 * today,
        (Err(_), Ok(_)) => false,
        (_, Err(_)) => true,
    }
}

/// Gate HH4's limit, for the strips beside the current model.
fn hh4_holds(strips: Result<f64, f64>, current: Result<f64, f64>) -> bool {
    matches!((strips, current), (Ok(s), Ok(c)) if s <= c + 0.05)
}

/// HH3 and HH4 with the heading's gain on the straight line, beside the present law's (the note's "HH3 and
/// HH4 on the straight line"). The law comes with the strips, so the current model never flies it.
#[test]
#[ignore = "HH3 and HH4 on the straight line, by hand, in release, once"]
fn the_line_in_rough_air() {
    let line = |f: &dyn Fn() -> Ride| with_the_falling_gain(Some(Falls::Line), f);
    let mut cases = vec![];
    for seed in [172, 1, 2] {
        for turbulence in [2.0 / 3.0, 1.0] {
            cases.extend([65.0, 75.0, 90.0].map(|kt| (seed, turbulence, kt)));
        }
    }
    let rows = in_order(cases.len(), threads(), |i| {
        let _admit = Admit::new();
        let (seed, turbulence, kt) = cases[i];
        let ride = || Ride::new(installation(true), kt, turbulence, seed);
        [line(&ride), ride(), with_gain(Some(TODAY), ride)]
    });
    let mut failures = vec![];
    for (case, rides) in cases.iter().zip(&rows) {
        let [law, present, today] = rides.each_ref().map(Ride::judged);
        println!(
            "HH3 (seed, turbulence, kt) {case:?}: the line {law:.3?}, the present law {present:.3?}, with \
             today's gain {today:.3?}; at least {:.1} kt",
            rides[0].least_kt()
        );
        for (name, own) in [("the line", law), ("the present law", present)] {
            if case.0 == 172 && !hh3_holds(own, today) {
                failures.push(format!("HH3 {name} {case:?}"));
            }
        }
    }

    let speeds = [60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0];
    let rows = in_order(speeds.len(), threads(), |i| {
        let _admit = Admit::new();
        let ride = |a: AircraftDefinition| Ride::new(a, speeds[i], 1.0 / 3.0, 172);
        let rides = [line(&|| ride(installation(true))), ride(installation(true)), ride(current())];
        // The gate's own flights say the same, to the bit.
        let gate = [installation(true), current()].map(|a| rough(a, speeds[i], 1.0 / 3.0, 172));
        assert_eq!([rides[1].judged(), rides[2].judged()], gate, "{} kt", speeds[i]);
        rides
    });
    for (kt, rides) in speeds.iter().zip(&rows) {
        let [law, present, current] = rides.each_ref().map(Ride::judged);
        println!(
            "HH4 {kt} kt: the line {law:.3?}, the present law {present:.3?}, the current model \
             {current:.3?}; at least {:.1} kt",
            rides[0].least_kt()
        );
        for (name, own) in [("the line", law), ("the present law", present)] {
            if !hh4_holds(own, current) {
                failures.push(format!("HH4 {name} {kt} kt"));
            }
        }
    }
    println!("fails as worded: {failures:?}");

    let names = ["the line", "the present law", "the current model"];
    let rides = &rows[0];
    println!("\nHH4 at 60 kt, beside the wording:");
    for (name, ride) in names.iter().zip(rides) {
        let off = ride.off.as_ref();
        println!(
            "  {name}: {}; the bank's rms by 10 s: {}",
            off.map_or("on for two minutes".to_owned(), |(t, read)| format!("lets go at {t:.3} s, {read}")),
            ride.by_ten_seconds()
        );
    }
    // To the tick where the current model's lets go: the same number of ticks on each.
    let end = rides[2].banks.len();
    let to_there =
        |from: usize| rides.each_ref().map(|r| (r.banks.len() >= end).then(|| rms(&r.banks[from..end])));
    for (from, what) in [(60 * 120, "from 60 s, the gate's own start"), (0, "from the start, not judged")] {
        if from < end {
            let [law, present, current] = to_there(from);
            println!(
                "  up to that tick, {:.3} s, {what}: the line {law:.3?}, the present law {present:.3?}, the \
                 current model {current:.3?}",
                (end - 1) as f64 / 120.0
            );
        }
    }
}

/// The two limits are the gates', on numbers made up for them.
#[test]
fn the_limits_of_hh3_and_hh4() {
    assert!(hh3_holds(Ok(1.1), Ok(1.0)) && !hh3_holds(Ok(1.11), Ok(1.0)));
    assert!(
        !hh3_holds(Err(90.0), Ok(1.0)) && hh3_holds(Err(90.0), Err(95.0)) && hh3_holds(Ok(9.0), Err(95.0))
    );
    assert!(hh4_holds(Ok(1.04), Ok(1.0)) && !hh4_holds(Ok(1.06), Ok(1.0)));
    assert!(!hh4_holds(Ok(1.0), Err(106.0)) && !hh4_holds(Err(106.0), Ok(1.0)));
}
