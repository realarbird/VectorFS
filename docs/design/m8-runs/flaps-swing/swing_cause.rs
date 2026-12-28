//! W1 and W2 of docs/design/m8-autopilot-flaps-swing-cause.md: a push in roll at a steady airspeed, with the parts of
//! the law taken out one at a time, and the airplane's own coefficients there. Needs the scratch switches.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use vfs_core::math::{DEG, FOOT, KNOT, norm};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{AutopilotCommand, EnvironmentSnapshot, VerticalMode, Weather};
use vfs_sim::aerodynamics::evaluate_forces;
use vfs_sim::aircraft::trainer_with_systems;
use vfs_sim::autopilot::{Law, SHARES};
use vfs_sim::engine::SimulationEngine;
use vfs_sim::terrain::AnalyticTerrain;
use vfs_sim::trim::InitialCondition;

const ARMS: [(&str, [f64; 4]); 9] = [
    ("nothing out", [1.0, 1.0, 1.0, 1.0]),
    ("heading out", [0.0, 1.0, 1.0, 1.0]),
    ("half heading", [0.5, 1.0, 1.0, 1.0]),
    ("half bank", [1.0, 0.5, 1.0, 1.0]),
    ("no slip to rudder", [1.0, 1.0, 0.0, 1.0]),
    ("no yaw to rudder", [1.0, 1.0, 1.0, 0.0]),
    ("ALT off", [1.0, 1.0, 1.0, 1.0]),
    ("nobody", [1.0, 1.0, 1.0, 1.0]),
    // T1 of m8-autopilot-slow-with-spd-off.md: a line over the ground in place of the heading.
    ("NAV", [1.0, 1.0, 1.0, 1.0]),
];
const SPEEDS: [f64; 7] = [54.0, 56.0, 58.0, 60.0, 62.0, 66.0, 75.0];
const DT: f64 = 1.0 / 120.0;

fn off(e: &SimulationEngine) -> String {
    let s = e.snapshot().unwrap().sensors;
    format!("{:.1} kt, {:.1} deg, stall {:.2}", s.ias / KNOT, s.alpha / DEG, s.stall)
}

/// With `twin` the bank is taken off that of the same flight without the push (W1b).
fn fly(stop: usize, kt: f64, arm: usize, load: f64, twin: bool) -> String {
    let mut aircraft = trainer_with_systems();
    aircraft.payload_mass = load;
    let (lat, lon) = (40.0 * DEG, -75.0 * DEG);
    let environment = EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(lat, lon, -3_000.0)),
        weather: Weather::default(),
        utc: 1_793_545_200_000.0,
        turbulence_seed: 172,
    };
    let start = InitialCondition { lat, lon, altitude_msl: 2_000.0 * FOOT, heading: 0.0, airspeed: kt.max(68.0) * KNOT, ..Default::default() };
    let mut e = SimulationEngine::new_with_systems(environment, &start, aircraft, SystemsInitialCondition::Running).unwrap();
    e.set_autopilot_law(Law::FollowedAngle).unwrap();
    e.paused = false;
    let s = e.snapshot().unwrap().sensors;
    e.ap = AutopilotCommand { enabled: true, heading_hold: true, vertical_mode: VerticalMode::Altitude, throttle_hold: true,
        heading: s.heading, altitude: s.altitude_indicated, airspeed: s.ias, ..Default::default() };
    e.controls.flaps = stop as f64 / 3.0;
    let head = format!("{stop}\t{kt:.0}\t{}", ARMS[arm].0);
    // Two minutes to slow down and settle, with the bank held level whatever the arm, so that nothing swings yet.
    SHARES.with(|s| s.set(ARMS[1].1));
    for tick in 0..120 * 120 {
        // A knot every second and a half down to the airspeed wanted.
        let wanted = (kt.max(68.0) - f64::from(tick) * DT / 1.5).max(kt) * KNOT;
        e.ap.airspeed = wanted;
        e.step().unwrap();
        if !e.ap.enabled { return format!("{head}\tnot held: lets go at {:.0} s, {}", f64::from(tick) * DT, off(&e)); }
    }
    let now = e.snapshot().unwrap();
    let steady = (now.sensors.ias / KNOT, now.sensors.alpha / DEG, now.sensors.stall, now.controls.throttle);
    if (steady.0 - kt).abs() > 0.5 { return format!("{head}\tnot held: {}", off(&e)); }
    // The airplane's own coefficients at this point, over small steps to both sides.
    let coefficients = {
        let density = evaluate_forces(&e.state, &now.controls, &e.environment, &e.aircraft).unwrap().atmosphere.density;
        let speed = norm(e.state.velocity);
        let (area, span) = (e.aircraft.wing_area, e.aircraft.wing_span);
        let q = 0.5 * density * speed * speed * area * span;
        let by = |change: &dyn Fn(&mut vfs_core::types::SimulationState, f64), step: f64| {
            let at = |x: f64| { let mut s = e.state.clone(); change(&mut s, x); evaluate_forces(&s, &now.controls, &e.environment, &e.aircraft).unwrap().moment };
            let (up, down) = (at(step), at(-step));
            [0, 2].map(|i| (up[i] - down[i]) / (2.0 * step * q))
        };
        let rate = 2.0 * speed / span;
        let p = by(&|s, x| s.omega[0] += x, 0.01).map(|c| c * rate);
        let r = by(&|s, x| s.omega[2] += x, 0.01).map(|c| c * rate);
        let aileron = by(&|s, x| s.surfaces[1] += x, 0.3 * DEG);
        let rudder = by(&|s, x| s.surfaces[2] += x, 0.3 * DEG);
        format!("{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}", p[0], p[1], r[1], aileron[0], aileron[1], rudder[1])
    };
    SHARES.with(|s| s.set(ARMS[arm].1));
    e.ap.heading = now.sensors.heading;
    if arm == 8 {
        let (place, track) = (now.sensors.location, now.sensors.track);
        e.ap.guide = Some(vfs_core::types::Guide { latitude: place.lat, longitude: place.lon, course: track, slope: None });
    }
    if arm == 6 || arm == 7 {
        (e.controls, e.ap.enabled) = (now.controls, false);
        if arm == 6 { e.step().unwrap(); e.ap.enabled = true; e.ap.vertical_mode = VerticalMode::Off; }
    }
    let without = if twin {
        let mut other = SimulationEngine::from_state(e.environment.clone(), e.state.clone(), e.controls, e.aircraft.clone()).unwrap();
        (other.ap, other.autopilot, other.paused) = (e.ap, e.autopilot.clone(), false);
        (0..45 * 120).map_while(|_| { let s = other.step().unwrap().sensors; (arm == 7 || other.ap.enabled).then_some(s.roll / DEG) }).collect()
    } else { vec![0.0; 45 * 120] };
    let push = std::env::var("PUSH").map_or(0.1, |p| p.parse::<f64>().unwrap());
    e.state.omega[0] += push * DEG;
    let (mut rolls, mut ended, mut slow, mut fast) = (vec![], String::new(), f64::MAX, 0.0_f64);
    for tick in 0..45 * 120 {
        let s = e.step().unwrap().sensors;
        if arm != 7 && !e.ap.enabled { ended = format!("lets go at {:.0} s", tick as f64 * DT); break; }
        let Some(before) = without.get(tick) else { ended = "the other let go".into(); break };
        rolls.push(s.roll / DEG - before);
        (slow, fast) = (slow.min(s.ias / KNOT), fast.max(s.ias / KNOT));
    }
    // The bank's turning points, and half the way between each two.
    let turns: Vec<(f64, f64)> = (5 * 120..rolls.len().saturating_sub(1))
        .filter(|&i| (rolls[i] - rolls[i - 1]) * (rolls[i + 1] - rolls[i]) < 0.0)
        .map(|i| (i as f64 * DT, rolls[i])).collect();
    let swings: Vec<(f64, f64)> = turns.windows(2).map(|w| ((w[0].0 + w[1].0) / 2.0, (w[1].1 - w[0].1).abs() / 2.0))
        .take_while(|s| s.1 > 1e-6 && s.1 < 3.0).collect();
    let grows = if swings.len() < 3 { "-\t-".to_owned() } else {
        let n = swings.len() as f64;
        let (mt, ml) = (swings.iter().map(|s| s.0).sum::<f64>() / n, swings.iter().map(|s| s.1.ln()).sum::<f64>() / n);
        let rate = swings.iter().map(|s| (s.0 - mt) * (s.1.ln() - ml)).sum::<f64>() / swings.iter().map(|s| (s.0 - mt).powi(2)).sum::<f64>();
        format!("{rate:+.3}\t{:.1}", 2.0 * (swings[swings.len() - 1].0 - swings[0].0) / (n - 1.0))
    };
    let most = rolls.iter().skip(35 * 120).fold(0.0_f64, |m, r| m.max(r.abs()));
    format!("{head}\theld\t{:.1}\t{:.2}\t{:.2}\t{:.2}\t{grows}\t{}\t{most:.4}\t{slow:.1}..{fast:.1}\t{coefficients}\t{ended}", steady.0, steady.1, steady.2, steady.3, swings.len())
}

fn main() {
    let load: f64 = std::env::args().nth(1).unwrap().parse().unwrap();
    let twin = std::env::args().nth(2).is_some_and(|a| a == "twin");
    let mut cases = vec![];
    for stop in 0..4 { for kt in SPEEDS { for arm in 0..ARMS.len() { cases.push((stop, kt, arm)); } } }
    if let Ok(only) = std::env::var("ONLY") {
        let only: Vec<f64> = only.split(',').map(|n| n.parse().unwrap()).collect();
        cases.retain(|c: &(usize, f64, usize)| c.0 as f64 == only[0] && c.1 == only[1]);
    }
    if let Ok(arms) = std::env::var("ARMS") {
        let arms: Vec<usize> = arms.split(',').map(|n| n.parse().unwrap()).collect();
        cases.retain(|c: &(usize, f64, usize)| arms.contains(&c.2));
    }
    let (next, rows) = (AtomicUsize::new(0), Mutex::new(vec![String::new(); cases.len()]));
    std::thread::scope(|scope| for _ in 0..4 { scope.spawn(|| loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some(&(stop, kt, arm)) = cases.get(i) else { break };
        let row = fly(stop, kt, arm, load, twin);
        rows.lock().unwrap()[i] = row;
    }); });
    println!("flaps\tkt\tarm\theld\tkt then\tangle\tstall\tthrottle\tgrows a second\tperiod, s\tswings\tmost bank in the last 10 s\tkt after\troll by p\tyaw by p\tyaw by r\troll by aileron\tyaw by aileron\tyaw by rudder\tends");
    for row in rows.into_inner().unwrap() { println!("{row}"); }
}
