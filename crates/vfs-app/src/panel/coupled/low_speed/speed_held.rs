//! The sign with the airspeed held: gate 7 of docs/design/m8-autopilot-slow-speed-hold.md, on the flights of
//! its other gates.

use std::sync::atomic::{AtomicUsize, Ordering};

use vfs_sim::autopilot::Slowest;

use super::*;

const LIGHT: f64 = 1.0 / 3.0;
const SEEDS: [u32; 4] = [172, 114_650, 3_123_124_719, 3_190_065_193];
/// The people and bags, kg, for 1,157 kg and for 1,027, with full tanks.
const FULL: f64 = 251.0;
const LIGHTER: f64 = 121.0;
const STOPS: [f64; 4] = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];

/// On ALT and SPD: a minute at `from` in still air with the flaps set, where they're out, then asked for
/// `to`, kt.
#[derive(Clone, Copy, Debug)]
struct Case {
    payload: f64,
    flaps: f64,
    from: f64,
    to: f64,
    air: f64,
    seed: u32,
    seconds: f64,
    feet: f64,
    /// A climb asked for, ft/min, in place of the altitude.
    climb: Option<f64>,
    /// How much of its power the engine keeps.
    power: f64,
}

const CASE: Case = Case {
    payload: FULL,
    flaps: 0.0,
    from: 75.0,
    to: 75.0,
    air: LIGHT,
    seed: 172,
    seconds: 300.0,
    feet: 2_000.0,
    climb: None,
    power: 1.0,
};

/// What came of a flight, by its seconds since it was asked for.
#[derive(Clone, Copy, Debug, Default)]
struct Signs {
    /// When SPD first aimed for over 0.5 kt more than chosen, when the airplane was first 100 ft low, and when
    /// the sign lit first.
    faster: Option<f64>,
    low: Option<f64>,
    lit: Option<f64>,
    /// Its changes, those after the first minute, and whether it's lit at the end.
    changes: u32,
    late: u32,
    ends: bool,
    lowest: f64,
}

fn fly(case: &Case) -> Signs {
    let mut f = light(Model::Systems, case.feet * FOOT, case.from, (144.0, case.payload));
    f.e.ap.throttle_hold = true;
    f.e.environment.turbulence_seed = case.seed;
    f.e.controls.flaps = case.flaps;
    if case.flaps > 0.0 {
        f.frames(frames(1.0));
        assert!(!lit(&f), "as it settles: {case:?}");
    }
    let held = f.e.ap.altitude;
    f.e.environment.weather.turbulence = case.air;
    f.e.aircraft.power *= case.power;
    f.e.ap.airspeed = case.to * KNOT;
    if let Some(climb) = case.climb {
        f.e.ap.vertical_mode = VerticalMode::VerticalSpeed;
        f.e.ap.vertical_speed = climb * FT_MIN;
    }
    let (mut signs, mut aims) = (Signs::default(), Slowest::default());
    let dt = 2.0 * PHYSICS_DT;
    for frame in 0..frames(case.seconds / 60.0) {
        let (second, was) = (frame as f64 * dt, lit(&f));
        f.frame();
        assert!(f.e.ap.enabled, "it let go: {case:?}");
        let s = &f.shown.sensors;
        let low = (held - s.altitude_indicated) / FOOT;
        signs.lowest = signs.lowest.max(low);
        if aims.aimed(case.to * KNOT, s, dt) > (case.to + 0.5) * KNOT {
            signs.faster.get_or_insert(second);
        }
        if low > 100.0 {
            signs.low.get_or_insert(second);
        }
        signs.ends = lit(&f);
        if signs.ends {
            signs.lit.get_or_insert(second);
        }
        if signs.ends != was {
            signs.changes += 1;
            signs.late += u32::from(second > 60.0);
        }
    }
    signs
}

/// `made` of each number under `count`, in order, on every core.
fn in_order<T: Send>(count: usize, made: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let mut all: Vec<(usize, T)> = std::thread::scope(|scope| {
        let work = || {
            let taken =
                std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).filter(|i| *i < count));
            taken.map(|i| (i, made(i))).collect::<Vec<_>>()
        };
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        workers.into_iter().flat_map(|worker| worker.join().unwrap()).collect()
    });
    all.sort_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, one)| one).collect()
}

fn each_seed(case: Case) -> impl Iterator<Item = Case> {
    let seeds = if case.air == 0.0 { &SEEDS[..1] } else { &SEEDS[..] };
    seeds.iter().map(move |seed| Case { seed: *seed, ..case })
}

/// Flies `cases`, prints each and fails on any that isn't `right`.
fn all(cases: &[Case], right: impl Fn(&Signs) -> bool + Sync) {
    let rows = in_order(cases.len(), |i| {
        let signs = fly(&cases[i]);
        let ok = right(&signs);
        let Case { payload, flaps, from, to, air, seed, .. } = cases[i];
        let row = format!(
            "{:.0} kg, flaps {flaps:.2}, {from} to {to} kt, turbulence {air:.2}, seed {seed}: {signs:?}{}",
            1_157.0 - FULL + payload,
            if ok { "" } else { " FAILS" }
        );
        (row, ok)
    });
    rows.iter().for_each(|(row, _)| println!("{row}"));
    assert!(rows.iter().all(|(_, ok)| *ok));
}

/// (a), on gate 3's flights.
fn soon(signs: &Signs) -> bool {
    signs.faster.is_some_and(|faster| signs.lit.is_some_and(|lit| lit <= faster + 5.0)) && signs.ends
}

/// (c), on gate 5's.
fn before_it_s_low(signs: &Signs) -> bool {
    signs.lit.is_some_and(|lit| signs.low.is_none_or(|low| lit < low)) && signs.changes == 1
}

/// How much of its power the engine keeps, by the flaps' stop, for 60 kt to be more than it can hold. The
/// simulation's own gates hold the throttle to the same shares, and the airplane sinks about as fast there.
const TOO_LITTLE: [f64; 4] = [0.30, 0.30, 0.33, 0.35];

#[test]
fn gate_7_it_s_lit_where_spd_flies_faster_than_chosen_and_where_no_power_is_left() {
    all(&[Case { to: 58.0, seconds: 60.0, ..CASE }], soon);
    let lighter = Case { payload: LIGHTER, flaps: 1.0, from: 65.0, to: 60.0, ..CASE };
    all(&[Case { power: TOO_LITTLE[3], seconds: 120.0, ..lighter }], |s| {
        before_it_s_low(s) && s.low.is_some()
    });
}

#[test]
#[ignore = "slow, 64 flights; must pass before a change to the third law lands"]
fn gate_7_it_s_lit_soon_after_spd_flies_faster_than_chosen() {
    let mut cases = vec![];
    for payload in [FULL, LIGHTER] {
        for flaps in STOPS {
            for to in [58.0, 50.0] {
                cases.extend(each_seed(Case { payload, flaps, to, seconds: 120.0, ..CASE }));
            }
        }
    }
    all(&cases, soon);
}

/// (b): at the speeds where the sign could go on and off.
#[test]
fn gate_7_it_doesn_t_flicker() {
    all(&[Case { from: 61.5, to: 61.5, seconds: 120.0, ..CASE }], |signs| signs.late <= 1);
}

#[test]
#[ignore = "slow, 24 flights of ten minutes; must pass before a change to the third law lands"]
fn gate_7_it_doesn_t_flicker_in_ten_minutes() {
    let level = |to: f64, flaps: f64| {
        let from = if flaps > 0.0 { 65.0 } else { to };
        each_seed(Case { flaps, from, to, seconds: 600.0, ..CASE })
    };
    let mut cases: Vec<Case> =
        [58.0, 60.0, 61.0, 61.5, 62.0].into_iter().flat_map(|to| level(to, 0.0)).collect();
    cases.extend(level(59.0, 1.0));
    all(&cases, |signs| signs.late <= 1);
}

#[test]
#[ignore = "slow, 45 flights; must pass before a change to the third law lands"]
fn gate_7_it_s_lit_before_it_s_low_with_no_power_left() {
    let mut cases = vec![];
    for air in [0.0, LIGHT] {
        let up = Case { from: 70.0, to: 60.0, feet: 8_000.0, climb: Some(1_000.0), air, ..CASE };
        cases.extend(each_seed(up));
        for payload in [FULL, LIGHTER] {
            let weak = Case { payload, from: 65.0, to: 60.0, air, ..CASE };
            for (flaps, power) in STOPS.into_iter().zip(TOO_LITTLE) {
                cases.extend(each_seed(Case { flaps, power, ..weak }));
            }
        }
    }
    all(&cases, before_it_s_low);
}

/// (d), on gate 2a's flights.
#[test]
#[ignore = "slow, 23 flights; must pass before a change to the third law lands"]
fn gate_7_it_s_never_lit_where_the_law_flies_as_the_second_did() {
    let level = |kt: f64, air: f64| each_seed(Case { from: kt, to: kt, air, ..CASE });
    let mut cases: Vec<Case> = [65.0, 75.0, 90.0, 110.0].into_iter().flat_map(|kt| level(kt, 0.0)).collect();
    cases.extend([75.0, 90.0, 110.0].into_iter().flat_map(|kt| level(kt, LIGHT)));
    for payload in [FULL, LIGHTER] {
        cases.extend(STOPS[1..].iter().map(|flaps| Case {
            payload,
            flaps: *flaps,
            from: 65.0,
            to: 65.0,
            air: 0.0,
            ..CASE
        }));
    }
    cases.push(Case { climb: Some(500.0), air: 0.0, ..CASE });
    all(&cases, |signs| signs.changes == 0);
}

/// (d), on its approaches: APR at 65 kt with full flaps.
#[test]
#[ignore = "slow, 8 flights; must pass before a change to the third law lands"]
fn gate_7_it_s_never_lit_on_an_approach_with_full_flaps() {
    let aid = twenty()[0];
    let ground = aid.slope.as_ref().unwrap().0.elevation;
    let flown = in_order(8, |i| {
        let air = Weather { turbulence: LIGHT, ..Weather::default() };
        let mut f = to_land(Model::Systems, aid, (5.0 * NM, 0.0), (1_500.0 * FOOT, 0.0, 65.0), air);
        f.panel.law = Law::NEWEST;
        f.e.environment.turbulence_seed = SEEDS[i % 4];
        f.e.aircraft.payload_mass = if i < 4 { FULL } else { LIGHTER };
        f.e.controls.flaps = 1.0;
        f.press(Mode::Approach);
        let mut lights = 0;
        while f.e.ap.enabled {
            f.frame();
            lights += u32::from(lit(&f));
        }
        (lights, (f.shown.sensors.msl - ground) / FOOT, f.sloped())
    });
    println!("{flown:.0?}");
    assert!(flown.iter().all(|(lights, height, _)| *lights == 0 && (*height - 200.0).abs() < 5.0));
}

/// With SPD off and too little power the third law keeps flying speed and leaves the slope, and the words say
/// so. The radio loses the slope 4.6 dots under it, before 200 ft, and APR goes with it.
#[test]
fn an_approach_with_too_little_power_says_that_it_s_below_the_slope() {
    let aid = twenty()[0];
    let ground = aid.slope.as_ref().unwrap().0.elevation;
    let mut f =
        to_land(Model::Systems, aid, (5.0 * NM, 0.0), (1_450.0 * FOOT, 0.0, 65.0), Weather::default());
    f.panel.law = Law::NEWEST;
    f.e.aircraft.payload_mass = FULL;
    f.e.controls.flaps = 1.0;
    f.press(Mode::Approach);
    for _ in 0..frames(2.0) {
        f.frame();
        if f.sloped() {
            break;
        }
    }
    assert!(f.sloped());
    f.e.ap.throttle_hold = false;
    f.e.controls.throttle = 0.0;
    let mut said: Vec<(String, f64)> = vec![];
    while f.sloped() {
        let needle = f.needles().1;
        f.frame();
        let now = f.panel.courses.says(Mode::Approach, &f.e.ap);
        if let Some(dots) = needle {
            assert_eq!(now == "on the course, below the slope", dots >= 2.5, "{now} at {dots}");
        }
        if said.last().is_none_or(|(last, _)| *last != now) {
            said.push((now, (f.shown.sensors.msl - ground) / FOOT));
        }
    }
    println!("{said:.0?}");
    let said: Vec<_> = said.iter().map(|(now, _)| now.as_str()).collect();
    assert_eq!(said, ["on the course and the slope", "on the course, below the slope", "off"]);
    assert!(f.e.ap.enabled);
}

/// Of the earlier guard's EG6 (docs/design/m8-autopilot-earlier-guard.md): slowed to 60 kt with the flaps out and
/// all its power, it's hardly ever lit, and goes out again.
fn slowed_to_60(from: f64, payload: f64, flaps: f64) -> impl Iterator<Item = Case> {
    [0.0, LIGHT]
        .into_iter()
        .flat_map(move |air| each_seed(Case { payload, flaps, from, to: 60.0, air, seconds: 180.0, ..CASE }))
}

#[test]
fn eg6_with_all_its_power_60_kt_doesn_t_light_it() {
    let light = slowed_to_60(65.0, FULL, STOPS[1]).last().unwrap();
    all(&[Case { seconds: 60.0, ..light }], |signs| signs.changes == 0);
}

#[test]
#[ignore = "slow, 60 flights; must pass before a change to the third law lands"]
fn eg6_with_all_its_power_60_kt_lights_it_in_at_most_three_of_sixty() {
    let mut cases = vec![];
    for from in [75.0, 65.0] {
        for payload in [FULL, LIGHTER] {
            cases.extend(STOPS[1..].iter().flat_map(|flaps| slowed_to_60(from, payload, *flaps)));
        }
    }
    assert_eq!(cases.len(), 60);
    let signs = in_order(cases.len(), |i| fly(&cases[i]));
    for (case, signs) in cases.iter().zip(&signs) {
        println!("{case:?}: {signs:?}");
    }
    let lit = signs.iter().filter(|signs| signs.lit.is_some()).count();
    println!("lit in {lit} of 60");
    assert!(lit <= 3 && signs.iter().all(|signs| !signs.ends));
}

/// No gate: eight approaches on APR at 65 kt with full flaps, where the engine keeps too little of its power from
/// 1,000 ft over the runway.
#[test]
#[ignore = "a measurement, 8 flights"]
fn told_an_approach_whose_engine_weakens_at_1_000_ft() {
    let aid = twenty()[0];
    let ground = aid.slope.as_ref().unwrap().0.elevation;
    let flown = in_order(8, |i| {
        let air = Weather { turbulence: LIGHT, ..Weather::default() };
        let mut f = to_land(Model::Systems, aid, (5.0 * NM, 0.0), (1_500.0 * FOOT, 0.0, 65.0), air);
        f.panel.law = Law::NEWEST;
        f.e.environment.turbulence_seed = SEEDS[i % 4];
        f.e.aircraft.payload_mass = if i < 4 { FULL } else { LIGHTER };
        f.e.controls.flaps = 1.0;
        f.press(Mode::Approach);
        let whole = f.e.aircraft.power;
        let height = |f: &Flown| (f.shown.sensors.msl - ground) / FOOT;
        let (mut weak, mut signs, mut said) = (None, vec![], String::new());
        let mut slowest = f64::MAX;
        for frame in 0..frames(8.0) {
            f.frame();
            let second = frame as f64 * 2.0 * PHYSICS_DT;
            if weak.is_none() && height(&f) < 1_000.0 {
                weak = Some(second);
                f.e.aircraft.power = whole * TOO_LITTLE[3];
            }
            let Some(weak) = weak else { continue };
            if !f.e.ap.enabled || height(&f) < 50.0 {
                let how = if f.e.ap.enabled { "still on near the ground" } else { "it let go" };
                signs.push(format!("{how} {:.0} s after, at {:.0} ft", second - weak, height(&f)));
                break;
            }
            slowest = slowest.min(f.shown.sensors.ias / KNOT);
            let now = format!("{}, LOW SPD {}", f.panel.courses.says(Mode::Approach, &f.e.ap), lit(&f));
            if now != said {
                signs.push(format!("{now} {:.1} s after, at {:.0} ft", second - weak, height(&f)));
                said = now;
            }
        }
        format!("{i}: {slowest:.1} kt at the slowest; {}", signs.join("; "))
    });
    flown.iter().for_each(|row| println!("{row}"));
}
