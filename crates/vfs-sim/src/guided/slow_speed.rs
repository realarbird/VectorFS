//! SPD at slow speed on the autopilot's third law, by the gates of
//! docs/design/m8-autopilot-slow-speed-hold.md. The sign's gate is the app's.
use super::*;
use crate::autopilot::{ADDED_OVER, MOST_THROTTLE, Slowest, past};

mod earlier_guard;

const LIGHT: f64 = 1.0 / 3.0;
const SEEDS: [u32; 4] = [172, 114_650, 3_123_124_719, 3_190_065_193];
/// What the people and bags weigh, kg, for 1,157 kg and for the 1,027 that a player's airplane weighs with
/// 10% of its fuel. Full tanks, so that it stays put.
const FULL: f64 = 251.0;
const LIGHTER: f64 = 121.0;
const STOPS: [f64; 4] = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
/// The throttle that isn't enough for level flight at 60 kt, by the flaps' stop.
const TOO_LITTLE: [f64; 4] = [0.30, 0.30, 0.33, 0.35];
const LONGEST_WAIT_S: f64 = 900.0;

/// A flight on ALT and SPD: a minute at `from` in still air with the flaps set, where they're out, then
/// `seconds` asked for `to`, kt, in turbulence of `air`.
#[derive(Clone, Copy, Debug)]
struct Case {
    model: Model,
    load: f64,
    flaps: f64,
    from: f64,
    to: f64,
    air: f64,
    seed: u32,
    seconds: f64,
    feet: f64,
    /// A climb asked for, ft/min, in place of the altitude.
    climb: Option<f64>,
    /// Always turning, at 25° of bank.
    banked: bool,
    /// The most throttle it has, and when it has all of it again, seconds.
    most: Option<f64>,
    power_back: f64,
    /// When the air goes still, seconds.
    still_from: f64,
    /// Where it heads, degrees, and a wind: from where, kt, and how much more its gusts have.
    heading: f64,
    wind: [f64; 3],
}

const CASE: Case = Case {
    model: Trainer,
    load: FULL,
    flaps: 0.0,
    from: 75.0,
    to: 75.0,
    air: LIGHT,
    seed: 172,
    seconds: 300.0,
    feet: 2_000.0,
    climb: None,
    banked: false,
    most: None,
    power_back: f64::INFINITY,
    still_from: f64::INFINITY,
    heading: 0.0,
    wind: [270.0, 0.0, 0.0],
};

impl Case {
    fn named(&self) -> String {
        let mut name = format!(
            "{:?}, {:.0} kg, flaps {:.2}, {} to {} kt, {}",
            self.model,
            1_157.0 - FULL + self.load,
            self.flaps,
            self.from,
            self.to,
            if self.air == 0.0 { "still".to_owned() } else { format!("seed {}", self.seed) }
        );
        if self.banked {
            name += ", turning";
        }
        if let Some(climb) = self.climb {
            name += &format!(", VS {climb}");
        }
        if let Some(most) = self.most {
            name += &format!(", throttle to {most}");
        }
        if self.power_back.is_finite() {
            name += &format!(", all of it again after {} s", self.power_back);
        }
        if self.air > LIGHT {
            name += &format!(", turbulence {}", self.air);
        }
        name
    }

    fn start(&self, law: Law) -> SimulationEngine {
        let at = Geodetic { lat: 40.0 * DEG, lon: -75.0 * DEG, altitude: 0.0 };
        let mut e = flying_loaded(
            self.model,
            self.load,
            // The ground is far under it, as with no power left it sinks some 2,000 ft.
            (at, -3_000.0),
            (self.feet * FOOT, self.heading, self.from),
            (
                Weather {
                    wind_direction: self.wind[0],
                    wind_speed: self.wind[1] * KNOT,
                    ..Weather::default()
                },
                self.seed,
            ),
        );
        e.set_autopilot_law(law).unwrap();
        e
    }

    /// Asks for what the flight is about, `seconds` into it: before 0 it's settling.
    fn ask(&self, e: &mut SimulationEngine, seconds: f64) {
        e.controls.flaps = self.flaps;
        if self.banked {
            e.ap.heading = wrap360(e.snapshot().unwrap().sensors.heading + 90.0);
        }
        if seconds < 0.0 {
            return;
        }
        // Over the last two seconds, as no air stops at once.
        let rough = ((self.still_from - seconds) / 2.0).clamp(0.0, 1.0);
        e.environment.weather.turbulence = self.air * rough;
        e.environment.weather.gust =
            if self.wind[2] > 0.0 { (self.wind[1] + self.wind[2]) * KNOT } else { 0.0 };
        e.ap.airspeed = self.to * KNOT;
        if let Some(climb) = self.climb {
            e.ap.vertical_mode = VerticalMode::VerticalSpeed;
            e.ap.vertical_speed = climb * FOOT / 60.0;
        }
    }

    fn settles(&self) -> f64 {
        if self.flaps > 0.0 { 60.0 } else { 0.0 }
    }

    fn ticks(&self) -> u32 {
        ((self.settles() + self.seconds) / TICK).round() as u32
    }

    /// Flies it on `law`, and shows each tick and its second to `see`.
    fn fly(&self, law: Law, mut see: impl FnMut(f64, &SensorFrame)) -> Flown {
        MOST_THROTTLE.set(self.most);
        let mut e = self.start(law);
        let held = e.ap.altitude;
        let mut out = Flown { slowest: f64::MAX, ..Flown::default() };
        let (mut last, mut aims) = ((0.0, 0.0, 0), Slowest::default());
        for tick in 0..self.ticks() {
            let second = f64::from(tick) * TICK - self.settles();
            self.ask(&mut e, second);
            if second >= self.power_back {
                MOST_THROTTLE.set(None);
            }
            let snapshot = step(&mut e);
            let s = snapshot.sensors;
            if !e.ap.enabled {
                out.off = Some((second, s.ias / KNOT, s.alpha / DEG, s.stall));
                out.blind = !crate::systems::guidance_valid(&e.state, &snapshot.controls, &e.aircraft);
                break;
            }
            if second < 0.0 {
                continue;
            }
            see(second, &s);
            out.slowest = out.slowest.min(s.ias / KNOT);
            out.angle = out.angle.max(s.alpha / DEG);
            out.ends_low = (held - s.altitude_indicated) / FOOT;
            out.low = out.low.max(out.ends_low);
            out.aimed = out.aimed.max(aims.aimed(self.to * KNOT, &s, TICK) / KNOT);
            if snapshot.controls.throttle >= self.most.unwrap_or(1.0) && past(&s) > 0.0 {
                out.guarded += TICK;
            }
            if second >= self.seconds - 60.0 {
                last = (last.0 + s.ias / KNOT, last.1 + s.vertical_speed / FOOT * 60.0, last.2 + 1);
            }
        }
        MOST_THROTTLE.set(None);
        (out.ends, out.sinks) = (last.0 / f64::from(last.2.max(1)), last.1 / f64::from(last.2.max(1)));
        out
    }
}

#[derive(Default)]
struct Flown {
    /// The second it let go, the airspeed, kt, the angle of attack, degrees, and the stall's reading.
    off: Option<(f64, f64, f64, f64)>,
    /// Whether that was for its gyros: a dead engine turns too slowly for the pump that drives them.
    blind: bool,
    slowest: f64,
    angle: f64,
    low: f64,
    /// And at the end.
    ends_low: f64,
    /// The fastest SPD aimed for, kt, as the third law would.
    aimed: f64,
    /// For how long SPD's throttle was at its stop with the wing past its limit, seconds.
    guarded: f64,
    /// The last minute's mean airspeed, kt, and climb, ft/min.
    ends: f64,
    sinks: f64,
}

impl Flown {
    fn told(&self) -> String {
        let off = self.off.map_or("stays on".to_owned(), |(at, ias, angle, stall)| {
            let why = if self.blind { ", its gyros out" } else { "" };
            format!("LETS GO at {at:.0} s, {ias:.1} kt, {angle:.1}°, stall {stall:.2}{why}")
        });
        format!(
            "{off}; slowest {:.1} kt, most {:.1}°, {:.0} ft low and {:.0} at the end, aims for {:.1} kt at most; last minute {:.1} kt, {:.0} ft/min",
            self.slowest, self.angle, self.low, self.ends_low, self.aimed, self.ends, self.sinks
        )
    }
}

/// Flies `cases` on the third law, prints each and fails on any that `wrong` says is.
fn all(cases: &[Case], wrong: impl Fn(&Case, &Flown) -> Option<String> + Sync) {
    let rows = in_order(cases.len(), threads(), |i| {
        let flown = cases[i].fly(Law::SlowestSpeed, |_, _| {});
        let slow = if flown.slowest < 52.0 { " (under 52 kt)" } else { "" };
        let wrong = wrong(&cases[i], &flown);
        let failed = wrong.as_ref().map_or(String::new(), |why| format!(" FAILS: {why}"));
        (format!("{}: {}{slow}{failed}", cases[i].named(), flown.told()), wrong.is_some())
    });
    for (row, _) in &rows {
        println!("{row}");
    }
    let failed = rows.iter().filter(|(_, failed)| *failed).count();
    assert_eq!(failed, 0, "of {}", rows.len());
}

fn stays_on(_: &Case, flown: &Flown) -> Option<String> {
    flown.off.map(|_| "it let go".to_owned())
}

fn each_seed(case: Case) -> impl Iterator<Item = Case> {
    let seeds = if case.air == 0.0 { &SEEDS[..1] } else { &SEEDS[..] };
    seeds.iter().map(move |seed| Case { seed: *seed, ..case })
}

/// Gate 1.
fn from_trim(model: Model) -> Vec<Case> {
    let case = Case { model, seconds: 600.0, ..CASE };
    [58.0, 60.0].into_iter().flat_map(|kt| each_seed(Case { from: kt, to: kt, ..case })).collect()
}

fn not_low(case: &Case, flown: &Flown) -> Option<String> {
    stays_on(case, flown).or_else(|| (flown.low > 30.0).then(|| "over 30 ft low".to_owned()))
}

#[test]
fn gate_1_it_holds_60_kt_in_light_turbulence() {
    all(&[Case { from: 58.0, to: 58.0, seconds: 90.0, ..CASE }], not_low);
}

#[test]
#[ignore = "8 flights of ten minutes; must pass before a change to the third law lands"]
fn gate_1_it_holds_60_kt_in_light_turbulence_for_ten_minutes() {
    all(&from_trim(Trainer), not_low);
}

/// Full flaps going out at 65 kt take the airplane under 60 kt for a moment, where the third law adds throttle. So
/// these are judged from where they've settled, and until then it adds none. What that minute is like with it is
/// `eg9b` (docs/design/m8-autopilot-earlier-guard.md, "EG9 as first written").
fn as_it_settles(settling: bool) {
    ADDED_OVER.set(settling.then_some(0.0));
}

/// How a flight's states on the second law and the third go together.
struct Together {
    /// The first tick after which they differ, and after which the second's airplane is under 60 kt or its
    /// wing over 10°, seconds into the flight.
    parts: Option<f64>,
    leaves: Option<f64>,
    slowest: f64,
}

fn together(case: &Case) -> Together {
    let mut e = [Law::FollowedAngle, Law::SlowestSpeed].map(|law| case.start(law));
    let mut out = Together { parts: None, leaves: None, slowest: case.from };
    let below = |s: &SensorFrame| s.ias < 60.0 * KNOT || s.alpha > 10.0 * DEG;
    for tick in 0..case.ticks() {
        let second = f64::from(tick) * TICK - case.settles();
        as_it_settles(second < 0.0);
        e.iter_mut().for_each(|e| case.ask(e, second));
        // What the laws read on the first tick of the flight itself. What it was while settling is over.
        if second.abs() < TICK / 2.0 {
            out.leaves = below(&e[0].snapshot().unwrap().sensors).then_some(second - TICK);
        }
        let s = step(&mut e[0]).sensors;
        step(&mut e[1]);
        assert!(e[0].ap.enabled, "the second law let go: {}", case.named());
        if e[0].state != e[1].state {
            out.parts = Some(second);
            break;
        }
        out.slowest = out.slowest.min(s.ias / KNOT);
        if out.leaves.is_none() && below(&s) {
            out.leaves = Some(second);
        }
    }
    as_it_settles(false);
    if out.parts.is_none() {
        assert_eq!(text(&e[0]), text(&e[1]));
    }
    out
}

/// Flies `cases` on both laws. Each is the same all the way, or `until` the second law's airplane is under
/// 60 kt or its wing over 10°.
fn both(cases: &[Case], until: bool) {
    let rows = in_order(cases.len(), threads(), |i| {
        let t = together(&cases[i]);
        let ok = t.parts.is_none_or(|parts| until && t.leaves.is_some_and(|leaves| leaves < parts));
        let say = |at: Option<f64>| at.map_or("never".to_owned(), |at| format!("at {at:.2} s"));
        let row = format!(
            "{}: parts {}; under 60 kt or over 10° {}; slowest till then {:.1} kt{}",
            cases[i].named(),
            say(t.parts),
            say(t.leaves),
            t.slowest,
            if ok { "" } else { " FAILS" }
        );
        (row, ok)
    });
    rows.iter().for_each(|(row, _)| println!("{row}"));
    assert!(rows.iter().all(|(_, ok)| *ok));
}

/// Gate 2a, but for the approaches.
fn as_the_second_law() -> Vec<Case> {
    let level = |kt, air| each_seed(Case { from: kt, to: kt, air, ..CASE });
    let mut all: Vec<Case> = [65.0, 75.0, 90.0, 110.0].into_iter().flat_map(|kt| level(kt, 0.0)).collect();
    all.extend([75.0, 90.0, 110.0].into_iter().flat_map(|kt| level(kt, LIGHT)));
    for load in [FULL, LIGHTER] {
        all.extend(STOPS[1..].iter().flat_map(|flaps| {
            each_seed(Case { load, flaps: *flaps, from: 65.0, to: 65.0, air: 0.0, ..CASE })
        }));
    }
    all.push(Case { climb: Some(500.0), air: 0.0, ..CASE });
    all
}

#[test]
fn gate_2_from_65_kt_it_flies_as_the_second_law_did() {
    let light = Case { seconds: 90.0, ..CASE };
    let flaps = Case { load: LIGHTER, flaps: 1.0, from: 65.0, to: 65.0, air: 0.0, ..light };
    both(&[light, flaps, Case { climb: Some(500.0), air: 0.0, ..light }], false);
}

#[test]
#[ignore = "23 flights on both laws; must pass before a change to the third law lands"]
fn gate_2_in_all_its_flights_from_65_kt_it_flies_as_the_second_law_did() {
    both(&as_the_second_law(), false);
}

/// Gate 2b.
fn near_the_floor() -> Vec<Case> {
    let mut all = vec![];
    for load in [FULL, LIGHTER] {
        for flaps in STOPS {
            for to in [60.0, 62.0, 65.0] {
                let from = if flaps == 0.0 { to } else { 65.0 };
                all.extend(each_seed(Case { load, flaps, from, to, ..CASE }));
            }
        }
    }
    all
}

#[test]
#[ignore = "96 flights on both laws; must pass before a change to the third law lands"]
fn gate_2_it_flies_as_the_second_law_did_until_under_60_kt_or_over_10_degrees() {
    both(&near_the_floor(), true);
}

/// An approach at `kt` with full flaps on `law`, from 5 NM out on the course and under the slope, a minute before
/// it gets there.
fn approaching(load: f64, kt: f64, seed: u32, law: Law) -> SimulationEngine {
    let ils = &TWENTY[0];
    let height = 5.0 * NM * (ils.angle * DEG).tan() - 60.0;
    let out = 5.0 * NM + 60.0 * kt * KNOT;
    let start = (ils.slope.1 + height, ils.course, kt);
    let air = (Weather::default(), seed);
    let mut e = flying_loaded(Trainer, load, (ils.place(out, 0.0), ils.slope.1), start, air);
    e.set_autopilot_law(law).unwrap();
    e.controls.flaps = 1.0;
    follow(&mut e, ils.guide(false));
    e
}

/// That approach on both laws to where it lets go: whether they're the same, and the slowest it is. The minute
/// before it's judged it settles with the flaps out in still air, as every flight here with flaps does.
fn approach(load: f64, kt: f64, seed: u32) -> (Option<f64>, f64, f64) {
    let ils = &TWENTY[0];
    let mut e = [Law::FollowedAngle, Law::SlowestSpeed].map(|law| approaching(load, kt, seed, law));
    let mut slowest = f64::MAX;
    for tick in 0..(LONGEST_WAIT_S / TICK) as u32 {
        let settled = f64::from(tick) * TICK >= 60.0;
        as_it_settles(!settled);
        if settled {
            e.iter_mut().for_each(|e| e.environment.weather.turbulence = LIGHT);
        }
        let s = step(&mut e[0]).sensors;
        step(&mut e[1]);
        if e[0].state != e[1].state {
            return (Some(f64::from(tick) * TICK), slowest, (s.msl - ils.slope.1) / FOOT);
        }
        slowest = if settled { slowest.min(s.ias / KNOT) } else { slowest };
        if !e[0].ap.enabled {
            assert_eq!(text(&e[0]), text(&e[1]));
            return (None, slowest, (s.msl - ils.slope.1) / FOOT);
        }
        let sloped = |e: &SimulationEngine| e.ap.guide.is_some_and(|guide| guide.slope.is_some());
        if !sloped(&e[0]) && ils.needles(&s).0[1] <= 0.0 {
            e.iter_mut().for_each(|e| follow(e, ils.guide(true)));
        }
    }
    panic!("it never let go");
}

fn approaches(cases: &[(f64, f64, u32)]) {
    let rows = in_order(cases.len(), threads(), |i| {
        let (load, kt, seed) = cases[i];
        (cases[i], approach(load, kt, seed))
    });
    for ((load, kt, seed), (parts, slowest, height)) in &rows {
        println!(
            "{:.0} kg, {kt} kt, seed {seed}: {}, slowest {slowest:.1} kt, {height:.0} ft over the runway at the end",
            1_157.0 - FULL + load,
            parts.map_or("the same".to_owned(), |at| format!("PARTS at {at:.2} s"))
        );
    }
    assert!(rows.iter().all(|(_, (parts, _, height))| parts.is_none() && (*height - 200.0).abs() < 2.0));
}

#[test]
fn gate_2_an_approach_with_full_flaps_is_flown_as_the_second_law_did() {
    approaches(&[(LIGHTER, 65.0, SEEDS[1])]);
}

#[test]
#[ignore = "9 approaches on both laws; must pass before a change to the third law lands"]
fn gate_2_every_approach_with_full_flaps_is_flown_as_the_second_law_did() {
    let mut cases = vec![(FULL, 90.0, SEEDS[0])];
    cases.extend([FULL, LIGHTER].into_iter().flat_map(|load| SEEDS.map(|seed| (load, 65.0, seed))));
    approaches(&cases);
}

/// Gate 3: what's flown, and where paper has the last minute's mean airspeed, kt.
fn slowed_down(model: Model, loads: &[f64]) -> Vec<Case> {
    let mut all = vec![];
    for load in loads {
        for flaps in STOPS {
            for to in [58.0, 50.0] {
                all.extend(each_seed(Case { model, load: *load, flaps, to, ..CASE }));
            }
        }
    }
    for flaps in [0.0, 1.0] {
        for to in [65.0, 50.0] {
            all.extend(each_seed(Case { model, flaps, from: 65.0, to, banked: true, ..CASE }));
        }
    }
    all
}

fn on_paper(case: &Case) -> f64 {
    match (case.banked, case.flaps > 0.0, case.load == FULL) {
        (true, false, _) => {
            if case.to > 60.0 {
                65.5
            } else {
                65.2
            }
        }
        (true, true, _) => case.to.max(60.0),
        (false, true, _) => 60.0,
        (false, false, true) => 62.2,
        (false, false, false) => 60.3,
    }
}

fn where_paper_says(case: &Case, flown: &Flown) -> Option<String> {
    stays_on(case, flown).or_else(|| {
        let paper = on_paper(case);
        ((flown.ends - paper).abs() > 1.5).then(|| format!("paper has it end at {paper} kt"))
    })
}

#[test]
#[ignore = "80 flights; must pass before a change to the third law lands"]
fn gate_3_slowed_down_nothing_lets_go() {
    all(&slowed_down(Trainer, &[FULL, LIGHTER]), where_paper_says);
}

/// Of gate 3 and gate 5, the two that stand for the rest.
#[test]
fn gates_3_and_5_slowed_down_and_with_no_power_left_it_stays_on() {
    let lighter = Case { load: LIGHTER, flaps: 1.0, to: 50.0, ..CASE };
    all(&[Case { to: 50.0, ..CASE }, lighter].map(|case| Case { seconds: 150.0, ..case }), where_paper_says);
    let [heavy, light] = [(FULL, 0), (LIGHTER, 3)]
        .map(|(load, stop)| Case { seconds: 150.0, ..no_power(Trainer, load, stop, LIGHT, 172) });
    all(&[heavy, light], stays_on);
}

/// Gate 4.
#[test]
fn gate_4_its_swings_die_out() {
    die_out(&[(58.0, 0.0)]);
}

#[test]
#[ignore = "4 flights; must pass before a change to the third law lands"]
fn gate_4_at_every_speed_its_swings_die_out() {
    die_out(&[(58.0, 0.0), (60.0, 0.0), (62.0, 0.0), (58.0, 1.0)]);
}

fn die_out(cases: &[(f64, f64)]) {
    for &(to, flaps) in cases {
        let from = if flaps > 0.0 { 65.0 } else { to };
        let case = Case { from, to, flaps, still_from: 62.0, seconds: 302.0, ..CASE };
        let mut swings = [(f64::MAX, f64::MIN); 6];
        let flown = case.fly(Law::SlowestSpeed, |second, s| {
            if second >= 62.0 {
                let (least, most) = &mut swings[((second - 62.0) / 40.0) as usize];
                (*least, *most) = (least.min(s.ias / KNOT), most.max(s.ias / KNOT));
            }
        });
        assert!(flown.off.is_none());
        let swings = swings.map(|(least, most)| most - least);
        println!("{}: {swings:.2?} kt", case.named());
        for pair in swings.windows(2) {
            assert!(pair[1] <= 0.6 * pair[0] || pair[1] < 0.3, "{swings:?}");
        }
    }
}

/// Gate 5: 60 kt level with `TOO_LITTLE` throttle at the flaps' `stop`.
fn no_power(model: Model, load: f64, stop: usize, air: f64, seed: u32) -> Case {
    let (flaps, most) = (STOPS[stop], Some(TOO_LITTLE[stop]));
    Case { model, load, flaps, from: 65.0, to: 60.0, air, seed, most, ..CASE }
}

fn no_power_left(model: Model, loads: &[f64]) -> Vec<Case> {
    let mut all = vec![];
    for air in [0.0, LIGHT] {
        let up = Case { model, from: 70.0, to: 60.0, feet: 8_000.0, climb: Some(1_000.0), air, ..CASE };
        all.extend(each_seed(up));
        for load in loads {
            all.extend((0..4).flat_map(|stop| each_seed(no_power(model, *load, stop, air, 172))));
        }
    }
    all
}

#[test]
#[ignore = "45 flights; must pass before a change to the third law lands"]
fn gate_5_with_no_power_left_nothing_lets_go() {
    all(&no_power_left(Trainer, &[FULL, LIGHTER]), |case, flown| {
        let still = case.air == 0.0 && case.flaps == 0.0 && case.load == FULL;
        stays_on(case, flown).or_else(|| (still && flown.angle > 13.0).then(|| "over 13°".to_owned()))
    });
}

/// What the gates don't ask, since the guard's numbers were chosen on their own seeds: other air, rougher
/// air, other throttles, a dead engine, a turn with no power left, and power that comes back. With the
/// engine dead it may let go for its gyros alone.
#[test]
#[ignore = "84 flights beside the gates"]
fn beyond_the_gates_nothing_lets_go() {
    let fresh = ["a", "b", "c"].map(seed);
    let mut cases = vec![];
    for (i, seed) in fresh.into_iter().enumerate() {
        for load in [FULL, LIGHTER] {
            for (stop, flaps) in STOPS.into_iter().enumerate() {
                cases.push(no_power(Trainer, load, stop, LIGHT, seed));
                cases.push(Case { load, flaps, to: [50.0, 58.0, 50.0][i], seed, ..CASE });
            }
        }
    }
    for stop in 0..4 {
        for most in [0.0, 0.40, 0.45, 0.50] {
            cases.push(Case { most: Some(most), ..no_power(Trainer, FULL, stop, LIGHT, fresh[0]) });
        }
        let turning = Case { banked: true, ..no_power(Trainer, FULL, stop, LIGHT, fresh[1]) };
        cases.push(turning);
        let rougher = no_power(Trainer, FULL, stop, 0.5, fresh[2]);
        cases.push(rougher);
        let back = Case { power_back: 60.0, ..no_power(Trainer, FULL, stop, LIGHT, fresh[0]) };
        cases.extend([back, Case { air: 0.0, ..back }]);
    }
    for kt in [58.0, 60.0, 62.0, 65.0] {
        cases.push(Case { from: kt, to: kt, air: 0.5, seed: fresh[0], ..CASE });
    }
    all(&cases, |case, flown| {
        let let_go = stays_on(case, flown).filter(|_| !(flown.blind && case.most == Some(0.0)));
        let level = flown.sinks.abs() < 60.0 || !case.power_back.is_finite();
        let_go.or_else(|| (!level).then(|| "not level again".to_owned()))
    });
}

/// The sixty flights with no power left in fresh.tsv, which the guard's numbers weren't chosen on. The first
/// 48 are judged; the others are rougher than the gates ask and are told beside the second law's.
#[test]
#[ignore = "60 flights beside the gates"]
fn on_fresh_flights_with_no_power_left_nothing_lets_go() {
    let list = include_str!("../../../../docs/design/m8-runs/slow-speed-hold/fresh.tsv");
    let cases: Vec<Case> = list.lines().skip(1).map(fresh).collect();
    assert_eq!(cases.len(), 60);
    let rows = in_order(cases.len(), threads(), |i| {
        let case = &cases[i];
        let third = case.fly(Law::SlowestSpeed, |_, _| {});
        let ok = i >= 48 || third.off.is_none();
        let slow = if third.slowest < 52.0 { " (under 52 kt)" } else { "" };
        let mut row = format!(
            "{}. {}, {} ft, heading {}, wind {:?}: no power left and past the limit for {:.0} s; {}{slow}",
            i + 1,
            case.named(),
            case.feet,
            case.heading,
            case.wind,
            third.guarded,
            third.told()
        );
        if i >= 48 {
            row += &format!("\n    on the second law: {}", case.fly(Law::FollowedAngle, |_, _| {}).told());
        }
        (if ok { row } else { row + " FAILS" }, ok, i < 48 && third.guarded > 0.0)
    });
    rows.iter().for_each(|(row, ..)| println!("{row}"));
    println!("the guard had work in {} of 48", rows.iter().filter(|(.., worked)| *worked).count());
    assert!(rows.iter().all(|(_, ok, _)| *ok));
}

/// One line of fresh.tsv.
fn fresh(line: &str) -> Case {
    let cells: Vec<&str> = line.split('\t').collect();
    let number = |i: usize| cells[i].parse::<f64>().unwrap();
    let flown = cells[11];
    Case {
        load: number(1) - 1_157.0 + FULL,
        feet: number(2),
        flaps: STOPS[number(3) as usize],
        heading: number(4),
        wind: [number(5), number(6), number(7)],
        air: number(7) / 12.0,
        most: Some(number(8)),
        from: number(9),
        to: number(10),
        banked: flown == "turning",
        climb: flown.strip_prefix("VS ").map(|climb| climb.parse().unwrap()),
        seed: cells[12].parse().unwrap(),
        ..CASE
    }
}

/// The newer wind isn't judged on its numbers, as no player flies it, but where the second law stays on the
/// third has to.
#[test]
#[ignore = "81 flights on both laws; must pass before a change to the third law lands"]
fn on_the_newer_wind_it_stays_on_wherever_the_second_law_does() {
    let mut cases = from_trim(GroundWind);
    cases.extend(slowed_down(GroundWind, &[FULL]));
    cases.extend(no_power_left(GroundWind, &[FULL]));
    let rows = in_order(cases.len(), threads(), |i| {
        let [second, third] = [Law::FollowedAngle, Law::SlowestSpeed].map(|law| cases[i].fly(law, |_, _| {}));
        let ok = second.off.is_some() || third.off.is_none();
        let row = format!("{}\n    2: {}\n    3: {}", cases[i].named(), second.told(), third.told());
        (if ok { row } else { row + " FAILS" }, ok)
    });
    rows.iter().for_each(|(row, _)| println!("{row}"));
    assert!(rows.iter().all(|(_, ok)| *ok));
}

/// Gate 6: a flight that the third law adds speed to, saved, loaded and replayed, and resumed from a
/// minute in.
#[test]
fn gate_6_a_flight_on_the_third_law_replays_and_resumes() {
    let case = Case { to: 50.0, seconds: 120.0, ..CASE };
    let fly_on = |e: &mut SimulationEngine, ticks: std::ops::Range<u32>| {
        for tick in ticks {
            case.ask(e, f64::from(tick) * TICK);
            step(e);
        }
    };
    let begin = || {
        let mut e = case.start(Law::SlowestSpeed);
        case.ask(&mut e, 0.0);
        e
    };
    let mut e = begin();
    fly_on(&mut e, 0..7_200);
    let (state, controls, ap, autopilot) = (e.state.clone(), e.controls, e.ap, e.autopilot.clone());
    fly_on(&mut e, 7_200..14_400);
    let end = text(&e);
    let recording = e.recording().unwrap();
    assert_eq!(recording.header.autopilot_law, 3);
    let bytes = recording.to_bytes().unwrap();
    let decoded = Recording::from_bytes(&bytes, &case.model.aircraft()).unwrap();
    let mut again = begin();
    let mut session = again.begin_replay(decoded).unwrap();
    while !matches!(session.advance(&mut again, 1_200).unwrap(), ReplayProgress::Complete(_)) {}
    assert_eq!(text(&again), end, "replayed");

    let mut on =
        SimulationEngine::from_state(begin().environment.clone(), state, controls, case.model.aircraft())
            .unwrap();
    on.set_autopilot_law(Law::SlowestSpeed).unwrap();
    (on.ap, on.autopilot, on.paused) = (ap, autopilot, false);
    fly_on(&mut on, 7_200..14_400);
    assert_eq!(text(&on), end, "resumed");
}

/// Gate 8, by the two functions that the third law adds to a tick.
#[test]
#[ignore = "a measurement, for a release build on a quiet machine"]
fn gate_8_it_costs_little() {
    let s = CASE.start(Law::SlowestSpeed).snapshot().unwrap().sensors;
    let mut rounds: Vec<f64> = (0..21)
        .map(|_| {
            let (start, mut sum, mut aims) = (std::time::Instant::now(), 0.0, Slowest::default());
            for _ in 0..200_000 {
                let s = std::hint::black_box(&s);
                sum += aims.aimed(30.0, s, TICK) + past(s);
            }
            std::hint::black_box(sum);
            start.elapsed().as_secs_f64() / 200_000.0 * 1e6
        })
        .collect();
    rounds.sort_by(f64::total_cmp);
    println!("the third law adds {:.4} µs a tick of 0.05 allowed", rounds[10]);
    assert!(rounds[10] <= 0.05);
}
