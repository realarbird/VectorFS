//! Ten-minute flights on ALT and HDG with the flaps at each stop: does the bank swing?
//! flaps_swing LAW LOAD [again|N]: LAW is 1 or 2, LOAD the people and bags, kg. With `again` only the flights with
//! the flaps out, and the autopilot is switched off and on again a minute after they went out, a minute before the
//! throttle moves. With a number, only that flight. With `same`, and `same again`, the wings level at 80 to 95 percent
//! of one level flight's throttle that's the same for every law: 0.55, 0.60 and 0.66 of the travel at the three stops,
//! or what LEVELS says ("0.5,0.55,0.6").
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use vfs_core::math::{DEG, FOOT, KNOT, wrap_pi, wrap360};
use vfs_core::systems::SystemsInitialCondition;
use vfs_core::types::{AutopilotCommand, EnvironmentSnapshot, VerticalMode, Weather};
use vfs_sim::aircraft::trainer_with_systems;
use vfs_sim::engine::SimulationEngine;
use vfs_sim::terrain::AnalyticTerrain;
use vfs_sim::trim::InitialCondition;

const SEEDS: [u32; 4] = [172, 114_650, 3_123_124_719, 3_190_065_193];
const POWERS: [&str; 4] = ["shut", "two thirds", "level", "full"];
const DT: f64 = 1.0 / 120.0;

#[derive(Clone, Copy)]
struct Case { stop: usize, power: usize, turning: bool, seed: Option<u32>, share: Option<f64> }

fn fly(law: u32, load: f64, again: bool, c: Case) -> String {
    let mut aircraft = trainer_with_systems();
    aircraft.payload_mass = load;
    let (lat, lon) = (40.0 * DEG, -75.0 * DEG);
    let (kt, feet) = (if c.stop == 0 { 75.0 } else { 65.0 }, if c.power == 0 { 8_000.0 } else { 2_000.0 });
    let environment = EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(lat, lon, -3_000.0)),
        weather: Weather::default(),
        utc: 1_793_545_200_000.0,
        turbulence_seed: c.seed.unwrap_or(172),
    };
    let start = InitialCondition { lat, lon, altitude_msl: feet * FOOT, heading: 0.0, airspeed: kt * KNOT, ..InitialCondition::default() };
    let mut e = SimulationEngine::new_with_systems(environment, &start, aircraft, SystemsInitialCondition::Running).unwrap();
    set_law(&mut e, law);
    e.paused = false;
    let s = e.snapshot().unwrap().sensors;
    e.ap = AutopilotCommand { enabled: true, heading_hold: true, vertical_mode: VerticalMode::Altitude, throttle_hold: true,
        heading: s.heading, altitude: s.altitude_indicated, airspeed: s.ias, ..Default::default() };
    e.controls.flaps = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0][c.stop];
    let (mut level, mut n) = (0.0, 0.0);
    // The largest and the mean square of the bank's error by the minute from the second on, and by the two halves of the last five.
    let (mut most, mut squares, mut counts) = ([0.0_f64; 9], [0.0_f64; 2], [0.0_f64; 2]);
    let (mut slowest, mut angle, mut strays) = (f64::MAX, f64::MIN, None);
    let mut off = String::new();
    let mut last = (0.0, 0.0, 0.0);
    let (mut spans, mut minute) = ([(f64::MAX, f64::MIN); 9], 0);
    let settles = if again { 120 } else { 60 };
    let mut to_share = 1.0;
    for tick in 0..((settles + 600) * 120) {
        let t = f64::from(tick - settles * 120) * DT;
        if again && tick == 60 * 120 {
            // Off for one tick with the controls where they are, and on again: ALT at the height of the moment.
            let now = e.snapshot().unwrap();
            (e.controls, e.ap.enabled) = (now.controls, false);
            e.step().unwrap();
            (e.ap.enabled, e.ap.altitude) = (true, now.sensors.altitude_indicated);
        }
        if t >= 0.0 {
            if e.ap.throttle_hold {
                level /= n;
                e.ap.throttle_hold = false;
                e.environment.weather.turbulence = if c.seed.is_some() { 1.0 / 3.0 } else { 0.0 };
            }
            if let Some(share) = c.share { level = levels()[c.stop - 1]; to_share = share; }
            let to = c.share.map_or([0.0, level * 2.0 / 3.0, level, 1.0][c.power], |_| level * to_share);
            e.controls.throttle = level + (to - level) * (t / 2.0).min(1.0);
            if c.turning {
                e.ap.heading = wrap360(e.snapshot().unwrap().sensors.heading + 90.0);
            }
        }
        let snapshot = e.step().unwrap();
        assert!(!snapshot.paused, "{:?}", e.pause_reason);
        let s = snapshot.sensors;
        if t >= -20.0 && t < 0.0 {
            level += snapshot.controls.throttle;
            n += 1.0;
        }
        if !e.ap.enabled {
            off = format!("lets go at {t:.0} s, {:.1} kt, {:.1} deg, stall {:.2}, bank {:.1}", s.ias / KNOT, s.alpha / DEG, s.stall, s.roll / DEG);
            break;
        }
        if t < 0.0 { continue; }
        let asked = (wrap_pi((e.ap.heading - s.heading) * DEG) * 1.4).clamp(-25.0 * DEG, 25.0 * DEG);
        let by = (s.roll - asked) / DEG;
        (slowest, angle) = (slowest.min(s.ias / KNOT), angle.max(s.alpha / DEG));
        last = (s.ias / KNOT, s.alpha / DEG, s.altitude_indicated / FOOT);
        if t >= 60.0 {
            minute = ((t / 60.0) as usize - 1).min(8);
            most[minute] = most[minute].max(by.abs());
            spans[minute] = (spans[minute].0.min(s.roll / DEG), spans[minute].1.max(s.roll / DEG));
            if by.abs() > 5.0 && strays.is_none() { strays = Some(t); }
        }
        if t >= 300.0 {
            let half = usize::from(t >= 450.0);
            squares[half] += by * by;
            counts[half] += 1.0;
        }
    }
    let rms = [0, 1].map(|i| if counts[i] > 0.0 { (squares[i] / counts[i]).sqrt() } else { f64::NAN });
    let grows = off.is_empty() && rms[1] > 0.5 && rms[1] > 1.25 * rms[0];
    let by_minute: Vec<String> = most[..=minute].iter().map(|m| format!("{m:.1}")).collect();
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\t{:.2}\t{:.2}\t{:.1}\t{:.1}\t{:.1}\t{:.1}\t{:.0}\t{:.2}\t{}",
        c.stop, c.share.map_or(POWERS[c.power].into(), |s| format!("{s:.2}")), if c.turning { "turning" } else { "level" }, c.seed.map_or("still".into(), |s| s.to_string()),
        if off.is_empty() { "stays" } else { &off }, strays.map_or("-".into(), |t| format!("{t:.0}")), if grows { "grows" } else { "-" },
        most.iter().copied().fold(0.0, f64::max), rms[0], rms[1], spans[minute].1 - spans[minute].0, slowest, angle, last.0, last.2, level, by_minute.join(" ")
    )
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (law, load): (u32, f64) = (args[1].parse().unwrap(), args[2].parse().unwrap());
    let mut cases = vec![];
    for stop in 0..4 { for power in 0..4 { for turning in [false, true] {
        for seed in [None].into_iter().chain(SEEDS.map(Some)) { cases.push(Case { stop, power, turning, seed, share: None }); }
    } } }
    let again = args.get(3).is_some_and(|a| a == "again");
    if again { cases.retain(|c| c.stop > 0); }
    let same = args.get(3).is_some_and(|a| a == "same");
    if same {
        cases.clear();
        for stop in 1..4 { for share in [0.95, 0.9, 0.85, 0.8] {
            for seed in [None].into_iter().chain(SEEDS.map(Some)) { cases.push(Case { stop, power: 2, turning: false, seed, share: Some(share) }); }
        } }
    }
    let again = again || args.get(4).is_some_and(|a| a == "again");
    if let Some(n) = args.get(3).and_then(|n| n.parse::<usize>().ok()) { cases = vec![cases[n]]; }
    let (next, rows) = (AtomicUsize::new(0), Mutex::new(vec![String::new(); cases.len()]));
    std::thread::scope(|scope| for _ in 0..4 { scope.spawn(|| loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some(case) = cases.get(i) else { break };
        let row = fly(law, load, again, *case);
        rows.lock().unwrap()[i] = row;
    }); });
    println!("flaps\tthrottle\tbank\tair\tends\tstrays at, s\tgrows\tmost off, deg\trms 300-450 s\trms 450-600 s\tlast minute's span, deg\tslowest, kt\tmost angle, deg\tlast kt\tlast ft\tlevel throttle\tmost off by the minute from the second on");
    for row in rows.into_inner().unwrap() { println!("{row}"); }
}

/// One level flight's throttle for every law, by the flap stop: LEVELS, or those at 1,157 kg.
fn levels() -> Vec<f64> {
    std::env::var("LEVELS").map_or(vec![0.55, 0.60, 0.66], |l| l.split(',').map(|n| n.parse().unwrap()).collect())
}
