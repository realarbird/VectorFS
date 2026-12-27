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
use crate::autopilot::{GAINS_OVER, heading_gain};
use crate::engine::SimulationEngine;
use crate::sensors::read_sensors;
use crate::terrain::AnalyticTerrain;
use crate::trim::{InitialCondition, create_state_with_systems, trim_installed};
use vfs_core::systems::SystemsInitialCondition;

/// The gains the current model keeps: the bank's and the heading's.
const TODAY: [f64; 2] = [2.5, 1.4];
/// Half the bank's alone, which the strips had before the heading's fell with airspeed.
const BANK_S_ALONE: [f64; 2] = [1.25, 1.4];
const FT_8000: f64 = 2438.4;

/// `f` with `gains`, where given, in place of the aircraft's own, on this thread.
fn with_gains<T>(gains: Option<[f64; 2]>, f: impl FnOnce() -> T) -> T {
    GAINS_OVER.with(|g| g.set(gains));
    let out = f();
    GAINS_OVER.with(|g| g.set(None));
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

/// The gains in use are the aircraft's own: without the strip group today's, and with it half the bank's
/// and, under 65 kt, less of the heading's; after a reset, in a replay and after a change of the engine's
/// aircraft too.
#[test]
fn hh_the_gains_are_the_aircraft_s_own_at_each_use() {
    let _admit = Admit::new();
    // 2 s of a 10° change, as the engine's state at its end. A larger one asks for all the bank there is.
    let turned = |e: &mut SimulationEngine| {
        hold(e, true, false);
        e.ap.heading = (e.ap.heading + 10.0) % 360.0;
        fly(e, 240);
        format!("{:?}", e.state)
    };
    let start = |a: fn() -> AircraftDefinition, kt: f64| trimmed(a(), kt, Weather::default(), 172);
    let strips: fn() -> AircraftDefinition = || installation(true);
    let laws = |a, kt| {
        let [own, today, half] = [None, Some(TODAY), Some(BANK_S_ALONE)]
            .map(|gains| with_gains(gains, || turned(&mut start(a, kt))));
        assert_ne!(today, half);
        (own, today, half)
    };
    let (own, _, half) = laws(strips, 80.0);
    assert_eq!(own, half, "the strips at 80 kt");
    let (on_strips, today, half) = laws(strips, 60.0);
    assert!(on_strips != today && on_strips != half, "the strips at 60 kt");
    let (on_current, today, _) = laws(current, 60.0);
    assert_eq!(on_current, today, "the current model at 60 kt");

    // One engine flies the current model, then the strips, then the current model again.
    let mut e = start(current, 60.0);
    for (a, want) in [(strips, &on_strips), (current as fn() -> _, &on_current), (strips, &on_strips)] {
        turned(&mut e);
        let fresh = start(a, 60.0);
        e.aircraft = a();
        e.reset(fresh.state.clone(), fresh.controls).unwrap();
        e.paused = false;
        assert_eq!(&turned(&mut e), want, "after a change of the aircraft and a reset");
    }
    // And a replay of it, in an engine that has flown something else.
    let recording = e.recording().unwrap();
    let mut other = start(strips, 60.0);
    turned(&mut other);
    let mut session = other.begin_replay(recording).unwrap();
    to_its_end(&mut session, &mut other);
    assert_eq!(format!("{:?}", other.state), on_strips, "a replay");
}

/// The heading's gain with the strip group is the note's, and 1.4 to the bit from 65 kt up. Without the
/// group it's 1.4 at every airspeed.
#[test]
fn hh_the_heading_s_gain_is_the_note_s() {
    let at = |kt: f64| heading_gain(true, kt * KT);
    for (kt, gain) in [(0.0, 0.85), (50.0, 0.85), (55.0, 0.85), (57.5, 0.9875), (60.0, 1.125), (62.5, 1.2625)]
    {
        assert!((at(kt) - gain).abs() < 1e-12, "{kt} kt: {}", at(kt));
    }
    for kt in [65.001, 70.0, 90.0, 160.0] {
        assert_eq!(at(kt), 1.4, "{kt} kt");
    }
    for kt in [0.0, 40.0, 55.0, 60.0, 65.0, 120.0] {
        assert_eq!(heading_gain(false, kt * KT), 1.4, "{kt} kt, without the strips");
    }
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

/// Two minutes with the heading and altitude held in `turbulence`: the bank at each tick, °, up to the one
/// where the autopilot goes off, and whether it stays on.
fn banks(a: AircraftDefinition, kt: f64, turbulence: f64, seed: u32) -> (Vec<f64>, bool) {
    let mut e = trimmed(a, kt, Weather { turbulence, ..Weather::default() }, seed);
    hold(&mut e, true, false);
    let mut banks = vec![];
    while banks.len() < 120 * 120 && e.ap.enabled {
        banks.push(fly(&mut e, 1).sensors.roll / DEG);
    }
    (banks, e.ap.enabled)
}

/// The last minute's rms of bank over [`banks`], °, or when the autopilot went off, s.
fn rough(a: AircraftDefinition, kt: f64, turbulence: f64, seed: u32) -> Result<f64, f64> {
    let (banks, on) = banks(a, kt, turbulence, seed);
    if on { Ok(rms(&banks[60 * 120..])) } else { Err((banks.len() - 1) as f64 / 120.0) }
}

/// Gate HH3: in moderate and severe turbulence at 65, 75 and 90 kt the bank's rms is at most 1.1 times
/// what today's gains give on the strips, and the autopilot stays on wherever it does with today's.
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
        [None, Some(TODAY)].map(|gains| with_gains(gains, || rough(installation(true), kt, turbulence, seed)))
    });
    let mut failures = vec![];
    for (case, [own, today]) in cases.iter().zip(rows) {
        println!("HH3 (seed, turbulence, kt) {case:?}: {own:.3?}, with today's gains {today:.3?}");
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

/// What Gate HH4 says of two flights of [`banks`]: whether the strips pass, their bank's rms and the current
/// model's, °, over the time judged, and that time's end, s.
struct Beside {
    passes: bool,
    strips: f64,
    current: f64,
    to: f64,
}

/// Gate HH4's judgment. Where both autopilots stay on, the last minute's rms is at most the current model's
/// and 0.05°. Where the current model's lets go, the strips' stays on, and its rms is the lower over the time
/// both flew: from 60 s up to the tick of the letting go, or from the start if that came before.
fn hh4((strips, strips_on): &(Vec<f64>, bool), (current, current_on): &(Vec<f64>, bool)) -> Beside {
    let end = current.len();
    let from = if end > 60 * 120 { 60 * 120 } else { 0 };
    let over = |banks: &[f64]| banks.get(from..end.min(banks.len())).map_or(f64::NAN, rms);
    let (ours, theirs) = (over(strips), over(current));
    let calm = if *current_on { ours <= theirs + 0.05 } else { ours < theirs };
    Beside { passes: *strips_on && calm, strips: ours, current: theirs, to: (end - 1) as f64 / 120.0 }
}

/// Gate HH4: in light turbulence at 60 to 90 kt the strips pass [`hh4`] beside the current model.
///
/// The second half came on 27 December 2026 with the review's answer. As first worded the gate was the first
/// half alone, and by that 60 kt stays recorded as failed: the current model's autopilot lets go there, so
/// there was nothing to compare with (m7-strip-heading-hold.md).
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the strips' autopilot or numbers lands"]
fn hh4_in_light_turbulence_beside_the_current_model() {
    let speeds = [60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0];
    let rows = in_order(speeds.len(), threads(), |i| {
        let _admit = Admit::new();
        [installation(true), current()].map(|a| banks(a, speeds[i], 1.0 / 3.0, 172))
    });
    let mut failures = vec![];
    for (kt, [strips, current]) in speeds.iter().zip(&rows) {
        let is = hh4(strips, current);
        let how = match (strips.1, current.1) {
            (true, true) => "",
            (true, false) => ", where the current model's lets go; as first worded it fails",
            (false, _) => ", and the strips' lets go",
        };
        println!(
            "HH4 {kt} kt: {:.3}°, the current model {:.3}°, to {:.3} s{how}",
            is.strips, is.current, is.to
        );
        if !is.passes {
            failures.push(kt);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

/// HH4's judgment on banks made up here, a swing of a given size in each: what it has to refuse, a strips'
/// autopilot that stays on and rocks more than the current model did among them, and what it has to pass.
#[test]
fn hh4_judges_a_letting_go_by_the_time_both_flew() {
    // `size(second)` degrees of a 4 s swing, for so many seconds, and whether the autopilot stays on.
    let flown = |seconds: usize, on: bool, size: &dyn Fn(f64) -> f64| {
        let ticks = seconds * 120 + usize::from(!on);
        let bank = |t: f64| size(t) * (t * std::f64::consts::TAU / 4.0).sin();
        ((0..ticks).map(|i| bank(i as f64 / 120.0)).collect::<Vec<_>>(), on)
    };
    let steady = |seconds, on, size: f64| flown(seconds, on, &move |_| size);
    let passes = |strips: &(Vec<f64>, bool), current: &(Vec<f64>, bool)| hh4(strips, current).passes;

    let whole = steady(120, true, 1.5);
    assert!(passes(&steady(120, true, 1.56), &whole), "within 0.05° of rms");
    assert!(!passes(&steady(120, true, 1.6), &whole), "0.07° over");
    assert!(!passes(&steady(110, false, 0.5), &whole), "the strips' lets go and the current model's doesn't");

    let lets_go = steady(106, false, 1.5);
    assert!(passes(&steady(120, true, 1.49), &lets_go), "on, and the calmer");
    assert!(!passes(&steady(120, true, 1.5), &lets_go), "on, and as calm: not lower");
    assert!(!passes(&steady(120, true, 6.0), &lets_go), "on, and rocking four times as much");
    assert!(!passes(&steady(110, false, 0.5), &lets_go), "the strips' lets go too, and later");
    assert!(!passes(&steady(90, false, 0.5), &lets_go), "the strips' lets go first");
    assert!(!passes(&steady(40, false, 0.5), &lets_go), "and before what's judged");
    // Only what both flew counts: not the first minute, and nothing after the letting go.
    assert!(passes(&flown(120, true, &|t| if t < 106.0 { 1.0 } else { 9.0 }), &lets_go), "rough afterwards");
    assert!(!passes(&flown(120, true, &|t| if t < 106.0 { 2.0 } else { 0.0 }), &lets_go), "calm afterwards");
    assert!(!passes(&flown(120, true, &|t| if t < 60.0 { 0.0 } else { 2.0 }), &lets_go), "calm before");
    // A letting go inside the first minute is judged from the start.
    let early = steady(30, false, 1.5);
    assert!(passes(&steady(120, true, 1.0), &early) && !passes(&steady(120, true, 2.0), &early));
    let nothing = (vec![f64::NAN; 120 * 120], true);
    assert!(!passes(&nothing, &whole) && !passes(&nothing, &lets_go), "not a number");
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
/// past, and is within 2° for good no later than with today's gains, and at most 2 s later than with half
/// the bank's alone. The last limit came with the heading's falling gain.
#[test]
#[ignore = "slow (minutes in release); must pass before a change to the strips' autopilot or numbers lands"]
fn hh5_a_quarter_turn() {
    let speeds = [65.0, 70.0, 75.0, 80.0, 85.0, 90.0];
    let rows = in_order(speeds.len(), threads(), |i| {
        let _admit = Admit::new();
        [None, Some(BANK_S_ALONE), Some(TODAY)].map(|gains| with_gains(gains, || quarter_turn(speeds[i])))
    });
    let mut failures = vec![];
    for (kt, [(past, within, on), (past_half, within_half, _), (past_today, within_today, _)]) in
        speeds.iter().zip(rows)
    {
        println!(
            "HH5 {kt} kt: {past:.2}° past, within 2° after {within:.1} s; with half the bank's gain alone \
             {past_half:.2}°, {within_half:.1} s; with today's gains {past_today:.2}°, {within_today:.1} s"
        );
        if !on || past > 1.0 || within > within_today || within > within_half + 2.0 {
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

/// HH2's two cases at 55 kt with the flaps up, without the fin's fade, so that the law holds whichever way
/// the fade is ruled on.
#[test]
#[ignore = "by hand, in release, reported only"]
fn hh2_without_the_fin_s_fade() {
    let h = unfaded();
    for ft in [0.0, FT_8000] {
        let _admit = Admit::new();
        let mut a = installation(true);
        a.flight_model.as_mut().unwrap().strips = Some(h.d.clone());
        let case = (55.0, 0.0, FULL_FUEL, ft);
        let Swing { swing, on, .. } = swing(&h, a, case).expect("it trims");
        println!("HH2 without the fade {case:?}: {swing:.4}°{}", if on { "" } else { ", went off" });
    }
}
