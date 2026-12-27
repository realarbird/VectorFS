//! Version 2's gates that aren't another item's already (docs/design/m7-stance-plan.md): ST2, how it
//! stands; ST6, hard landings and braking; ST7, a turn at 0.5 g; and ST8, that it flies as version 1 does.
//! Each flies both versions by name, whatever `VFS_STANCE` says.
use crate::aircraft::{trainer, trainer_m7_ground_wind};
use vfs_core::geodesy::{from_ecef, ned_basis};
use vfs_core::math::{DEG, add, scale};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{AircraftDefinition, Controls, SimulationState};

use super::gate_a::{parked, runway_ready};
use super::gate_gg::engine;
use super::gate_h::{FULL_FUEL, KT, LIGHT_FUEL, condition, env};
use super::gate_s::{grouped, public, range, trimmed_with_systems};
use super::gate_t::the_air_flights;
use super::live::Admit;
use super::wheels::version_2;
use crate::dynamics::PHYSICS_DT;
use crate::engine::SimulationEngine;
use crate::ground::pilot::{IDLE, Pilot, pose};
use crate::stance::{Watch, Wear, clearances, depths, pitch, version_1};
use crate::trim::{InitialCondition, create_state, create_state_with_systems, standing, trim_installed};

/// The released combination on version 1's wheels and on version 2's.
fn both() -> [AircraftDefinition; 2] {
    [version_1 as Wear, version_2].map(|wear| grouped(wear(trainer_m7_ground_wind())))
}

const FUELS: [(&str, f64); 2] = [("full", FULL_FUEL), ("light", LIGHT_FUEL)];
const IN: f64 = 0.0254;

/// Check V3: standing still on its struts, version 2 has the handbooks' angle, and its propeller's lowest
/// tip their 11¼ in over the ground, by ST2's limits. Version 1 has neither.
#[test]
fn the_propeller_is_as_far_off_the_ground_as_printed() {
    let env = range();
    for ((name, fuel), want) in FUELS.into_iter().zip([5.0, 4.8]) {
        let as_printed = |wear: Wear| {
            let a = wear(trainer());
            let at = InitialCondition { fuel: Some(fuel), ..parked() };
            let stands = standing(&a, &*env.terrain, &at).expect("it stands");
            let s = create_state(&a, &env, &stands, 0.0).expect("a state");
            let (nose_up, clear) = (pitch(&s) / DEG, clearances(&a, &s, &env)[0] / IN);
            eprintln!("version {}, {name}: {nose_up:+.2}°, the propeller {clear:.2} in clear", a.version);
            [(nose_up - want).abs() < 0.4, (clear - 11.25).abs() < 0.75]
        };
        assert_eq!(as_printed(version_2), [true; 2]);
        assert_eq!(as_printed(version_1), [false; 2]);
    }
}

/// ST2: cold on the runway in still air, after 10 s.
#[test]
#[ignore = "gate ST2: by hand, in release"]
fn st2_it_stands_as_the_handbooks_have_it() {
    let _admit = Admit::new();
    let mut fails = Vec::new();
    for a in both() {
        for ((name, fuel), want) in FUELS.into_iter().zip([5.0, 4.8]) {
            let at = InitialCondition { fuel: Some(fuel), ..parked() };
            let cold = SystemsInitialCondition::ColdAndDark;
            let (s, c) = create_state_with_systems(&a, &range(), &at, 0.0, cold).expect("the start");
            let began = pitch(&s) / DEG;
            let mut e = SimulationEngine::from_state(range(), s, c, a.clone()).expect("the engine");
            e.paused = false;
            for tick in 0..1200 {
                assert!(!e.step().expect("a step").paused, "tick {tick}");
            }
            let (stands, clear) = (pitch(&e.state) / DEG, clearances(&a, &e.state, &e.environment)[0] / IN);
            let loads = depths(&a, &e.state, &e.environment);
            let [nose, left, right] = std::array::from_fn(|i| loads[i] * a.gear[i].stiffness);
            println!(
                "ST2, version {}, {name}: {stands:+.3}° from {began:+.3}° at the start, the propeller {clear:.2} in clear, \
                 {:.1}% on the nose wheel, the CG {:.3} m up",
                a.version,
                100.0 * nose / (nose + left + right),
                pose(&e.state, &e.environment).height
            );
            if a.version == 2 && ((stands - want).abs() > 0.4 || (clear - 11.25).abs() > 0.75) {
                fails.push(format!("{name}: {stands:+.3}°, {clear:.2} in"));
            }
        }
    }
    assert!(fails.is_empty(), "{fails:?}");
}

/// `a` with its lowest wheel 2 cm over the runway, `nose_up`, at `kt` over the ground and sinking.
fn coming_down(
    a: &AircraftDefinition,
    (kt, sink): (f64, f64),
    nose_up: f64,
    fuel: f64,
    flaps: f64,
) -> SimulationEngine {
    let start = |height: f64| {
        let at = InitialCondition {
            altitude_msl: height,
            flight_path: Some(nose_up),
            fuel: Some(fuel),
            ..parked()
        };
        runway_ready(a, &range(), &at).expect("the start")
    };
    let over = -depths(a, &start(10.0).0, &range()).into_iter().fold(f64::NEG_INFINITY, f64::max);
    let (mut s, c) = start(10.0 - over + 0.02);
    let at = from_ecef(s.position);
    let [north, _, down] = ned_basis(at.lat, at.lon);
    s.velocity = add(scale(north, kt * KT), scale(down, sink));
    s.surfaces[3] = flaps * a.limits.flaps;
    let mut systems = c.systems;
    systems.as_mut().expect("the systems").parking_brake = false;
    engine(a.clone(), true, range(), s, Controls { systems, throttle: 0.0, flaps, ..c })
}

/// The angle at which all three wheels just touch, rad.
fn all_touch(a: &AircraftDefinition) -> f64 {
    let bottom = |i: usize| a.gear[i].position[2] + a.gear[i].radius;
    (bottom(0) - bottom(1)).atan2(a.gear[0].position[0] - a.gear[1].position[0])
}

/// Flies `e` until `until` or for `seconds`, watched. An error where it pauses.
fn watched(
    e: &mut SimulationEngine,
    a: &AircraftDefinition,
    seconds: f64,
    mut fly: impl FnMut(&mut SimulationEngine) -> bool,
) -> (Watch, Option<String>) {
    let mut watch = Watch::default();
    for tick in 0..(seconds / PHYSICS_DT).round() as usize {
        if !fly(e) {
            break;
        }
        let paused = e.step().expect("a step").paused;
        watch.see(a, &e.state, &e.environment);
        if paused {
            return (watch, Some(format!("stopped at tick {tick}: {:?}", e.pause_reason)));
        }
    }
    (watch, None)
}

#[test]
#[ignore = "gate ST6, hard landings and braking on both versions: by hand, in release"]
fn st6_hard_landings_and_braking() {
    let _admit = Admit::new();
    let mut fails = Vec::new();
    for a in both() {
        let mut judge =
            |what: String, (watch, stopped): (Watch, Option<String>), gated: bool, more: String| {
                let past = (0..3).any(|i| watch.pressed[i] > a.gear[i].max_travel);
                let passes = !past && watch.clear[0] > 0.0 && stopped.is_none();
                let verdict = if passes { "holds" } else { "FAILS" };
                let stopped = stopped.map_or(String::new(), |s| format!("; {s}"));
                println!("ST6, version {}, {what}: {verdict}; {watch}{more}{stopped}", a.version);
                if gated && a.version == 2 && !passes {
                    fails.push(what);
                }
            };
        let level = all_touch(&a);
        for (name, fuel) in FUELS {
            // Today's landings begin 6.5° nose-up: on_ground's wrong sign, and 2° more.
            let second = if a.version == 2 { level + 2.0 * DEG } else { -level + 2.0 * DEG };
            let ways =
                [2.6, 3.25, 3.9].into_iter().flat_map(|sink| [(sink, level, true), (sink, second, true)]);
            for (sink, nose_up, gated) in ways.chain([(3.0, -6.0 * DEG, false)]) {
                let mut e = coming_down(&a, (55.0, sink), nose_up, fuel, 1.0);
                let flown = watched(&mut e, &a, 4.0, |_| true);
                let what = format!("{name}, sinking {sink} m/s at {:+.1}°", nose_up / DEG);
                judge(what, flown, gated, String::new());
            }
            for flaps in [0.0, 1.0] {
                let (mut s, c) =
                    runway_ready(&a, &range(), &InitialCondition { fuel: Some(fuel), ..parked() }).unwrap();
                let at = from_ecef(s.position);
                s.velocity = scale(ned_basis(at.lat, at.lon)[0], 60.0 * KT);
                s.wheels = std::array::from_fn(|i| 60.0 * KT / a.gear[i].radius);
                s.surfaces[3] = flaps * a.limits.flaps;
                let mut systems = c.systems;
                systems.as_mut().unwrap().parking_brake = false;
                let c = Controls { systems, throttle: 0.0, flaps, brake_left: 1.0, brake_right: 1.0, ..c };
                let mut e = engine(a.clone(), true, range(), s, c);
                let mut rolled = 0.0;
                let flown = watched(&mut e, &a, 60.0, |e| {
                    let p = pose(&e.state, &e.environment);
                    rolled += p.speed * PHYSICS_DT;
                    let held = Controls { rudder: Pilot::rudder(&p), aileron: Pilot::aileron(&p), ..c };
                    e.set_controls(held).expect("the controls");
                    p.speed > 0.3
                });
                let end = pose(&e.state, &e.environment).speed;
                let more = format!("; {rolled:.0} m, and {end:.2} m/s at the end");
                judge(format!("{name}, braking from 60 kt, flaps {:.0}", 30.0 * flaps), flown, true, more);
            }
        }
    }
    println!("fails: {fails:?}");
    assert!(fails.is_empty());
}

/// ST7: the pedals bring the turn to 0.5 g in 5 s and hold it for 10 more.
#[test]
#[ignore = "gate ST7, a turn at 0.5 g on both versions: by hand, in release"]
fn st7_a_turn_at_half_a_g() {
    const G: f64 = 9.80665;
    let _admit = Admit::new();
    let mut fails = Vec::new();
    for a in both() {
        for kt in [15.0, 20.0, 25.0] {
            for side in [-1.0, 1.0] {
                let (mut s, c) = runway_ready(&a, &range(), &parked()).expect("the start");
                let at = from_ecef(s.position);
                s.velocity = scale(ned_basis(at.lat, at.lon)[0], kt * KT);
                s.wheels = std::array::from_fn(|i| kt * KT / a.gear[i].radius);
                let mut systems = c.systems;
                systems.as_mut().unwrap().parking_brake = false;
                let c = Controls { systems, ..c };
                let mut e = engine(a.clone(), true, range(), s, c);
                let (mut pedal, mut push) = (0.0, 0.3);
                let (mut sum, mut ticks, mut tilt) = (0.0, 0u32, 0.0f64);
                let (watch, stopped) = watched(&mut e, &a, 15.0, |e| {
                    let (t, p) = (e.state.time, pose(&e.state, &e.environment));
                    let across = p.speed * p.yaw_rate / G;
                    if t >= 10.0 {
                        (sum, ticks) = (sum + across, ticks + 1);
                    }
                    tilt = tilt.max(p.roll.abs());
                    let short = side * 0.5 * (t / 5.0).min(1.0) - across;
                    pedal = (pedal + 1.5 * short * PHYSICS_DT).clamp(-1.0, 1.0);
                    let slow = kt * KT - p.speed;
                    push = (push + 0.1 * slow * PHYSICS_DT).clamp(IDLE, 1.0);
                    let rudder = (pedal + 0.3 * short).clamp(-1.0, 1.0);
                    let throttle = (push + 0.4 * slow).clamp(IDLE, 1.0);
                    e.set_controls(Controls { rudder, throttle, ..c }).expect("the controls");
                    true
                });
                let held = sum / f64::from(ticks.max(1));
                let p = pose(&e.state, &e.environment);
                let what = format!("{kt} kt to the {}", if side < 0.0 { "left" } else { "right" });
                println!(
                    "ST7, version {}, {what}: {held:+.3} g over the last 5 s at {:.1} kt; the lightest wheel pressed in by \
                     {:.1} mm at the least; roll up to {:.1}°; {watch}{}",
                    a.version,
                    p.speed / KT,
                    1000.0 * watch.lightest,
                    tilt / DEG,
                    stopped.as_ref().map_or(String::new(), |s| format!("; {s}"))
                );
                let judged = held.abs() >= 0.49;
                if a.version == 2 && (stopped.is_some() || judged && watch.lightest <= 0.0) {
                    fails.push(what);
                }
            }
        }
    }
    println!("fails: {fails:?}");
    assert!(fails.is_empty());
}

/// ST7 again, since the pedals alone don't reach 0.5 g: full pedal in 2 s, and the inside brake raised
/// while the turn is short of it.
#[test]
#[ignore = "gate ST7 again, a turn on the inside brake on both versions: by hand, in release"]
fn st7_a_turn_on_the_inside_brake() {
    const G: f64 = 9.80665;
    let _admit = Admit::new();
    let mut fails = Vec::new();
    for a in both() {
        for kt in [10.0, 15.0, 20.0, 25.0] {
            for side in [-1.0, 1.0] {
                let (mut s, c) = runway_ready(&a, &range(), &parked()).expect("the start");
                let at = from_ecef(s.position);
                s.velocity = scale(ned_basis(at.lat, at.lon)[0], kt * KT);
                s.wheels = std::array::from_fn(|i| kt * KT / a.gear[i].radius);
                let mut systems = c.systems;
                systems.as_mut().unwrap().parking_brake = false;
                let c = Controls { systems, ..c };
                let mut e = engine(a.clone(), true, range(), s, c);
                let (mut brake, mut push) = (0.0, 0.3);
                let (mut sum, mut ticks, mut most, mut tilt) = (0.0, 0u32, 0.0f64, 0.0f64);
                let (watch, stopped) = watched(&mut e, &a, 15.0, |e| {
                    let (t, p) = (e.state.time, pose(&e.state, &e.environment));
                    let turn = side * p.speed * p.yaw_rate / G;
                    if t >= 10.0 {
                        (sum, ticks) = (sum + turn, ticks + 1);
                    }
                    (most, tilt) = (most.max(turn), tilt.max(p.roll.abs()));
                    brake = (brake + (0.5 - turn) * PHYSICS_DT).clamp(0.0, 1.0);
                    let slow = kt * KT - p.speed;
                    push = (push + 0.1 * slow * PHYSICS_DT).clamp(IDLE, 1.0);
                    let (brake_left, brake_right) = if side < 0.0 { (brake, 0.0) } else { (0.0, brake) };
                    let next = Controls {
                        rudder: side * (t / 2.0).min(1.0),
                        throttle: (push + 0.4 * slow).clamp(IDLE, 1.0),
                        brake_left,
                        brake_right,
                        ..c
                    };
                    e.set_controls(next).expect("the controls");
                    true
                });
                let held = sum / f64::from(ticks.max(1));
                let what = format!("{kt} kt to the {}", if side < 0.0 { "left" } else { "right" });
                println!(
                    "ST7 again, version {}, {what}: {held:.3} g over the last 5 s and {most:.3} at the most, at {:.1} kt on \
                     {brake:.2} of the brake; {}; the lightest wheel pressed in by {:.1} mm at the least; roll up to {:.1}°; \
                     {watch}{}",
                    a.version,
                    pose(&e.state, &e.environment).speed / KT,
                    if held >= 0.49 { "reached" } else { "not reached" },
                    1000.0 * watch.lightest,
                    tilt / DEG,
                    stopped.as_ref().map_or(String::new(), |s| format!("; {s}"))
                );
                if a.version == 2 && (stopped.is_some() || watch.lightest <= 0.0) {
                    fails.push(what);
                }
            }
        }
    }
    println!("fails: {fails:?}");
    assert!(fails.is_empty());
}

/// A state as text, which reads back to the bit.
fn text(s: &SimulationState) -> String {
    serde_json::to_string(s).expect("a state")
}

#[test]
#[ignore = "gate ST8, version 2 in the air is version 1 to the bit: by hand, in release"]
fn st8_in_the_air_it_flies_as_version_1() {
    let _admit = Admit::new();
    let [one, two] = both();
    let mut trims = 0;
    for (_, fuel) in FUELS {
        for altitude_msl in [0.0, 2438.4] {
            for kt in (5..=12).map(|k| 10.0 * f64::from(k)) {
                let at = InitialCondition { altitude_msl, ..condition(kt, fuel, 0.0) };
                let [a, b] = [&one, &two].map(|a| trim_installed(a, &env(), &at).map_err(|e| e.to_string()));
                match (a, b) {
                    (Ok(a), Ok(b)) => {
                        assert_eq!(text(&a.state), text(&b.state), "{kt} kt");
                        assert_eq!(format!("{:?}", a.controls), format!("{:?}", b.controls), "{kt} kt");
                        trims += 1;
                    }
                    (a, b) => assert_eq!(a.err(), b.err(), "{kt} kt: only one of them trims"),
                }
            }
        }
    }
    println!("ST8: {trims} trims, the same to the bit");
    // The installed trim has no flaps, so these start from the harness's and fly 10 s hands off.
    for (flaps, kt) in [(0.0, 90.0), (1.0 / 3.0, 80.0), (1.0, 70.0)] {
        let (f, c) = trimmed_with_systems(kt, flaps);
        let [a, b] = [&one, &two].map(|a| {
            let start = public(a, &f.state, &f.memory);
            let mut e = SimulationEngine::from_state(env(), start, c, a.clone()).expect("the engine");
            e.paused = false;
            (0..1200).map(|_| text(&e.step().expect("a step").state)).collect::<Vec<_>>()
        });
        let first = a.iter().zip(&b).position(|(a, b)| a != b);
        println!(
            "ST8, flaps {:.0} at {kt} kt: {} ticks; the first that differs: {first:?}",
            30.0 * flaps,
            a.len()
        );
        assert!(first.is_none() && a.first() != a.last(), "flaps {flaps}");
    }
    for (name, [a, b]) in the_air_flights([&one, &two]) {
        let first = a.iter().zip(&b).position(|(a, b)| a != b);
        println!("ST8, {name}: {} and {} ticks; the first that differs: {first:?}", a.len(), b.len());
        assert!(a.len() == b.len() && first.is_none(), "{name}");
    }
}
