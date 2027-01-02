//! The autopilot's third law with SPD off, by the gates of docs/design/m8-autopilot-slow-with-spd-off.md: SO6
//! to SO9 and SO15. SO2's 800 flights, which SO3 to SO5 are read from, are flown by
//! docs/design/m8-runs/flaps-swing/flaps_swing.rs.
use super::*;
use crate::autopilot::{ASKED, MOST_THROTTLE};

const LIGHT: f64 = 1.0 / 3.0;
/// Still air, and a turbulence of a third on four seeds.
const AIRS: [Option<u32>; 5] = [None, Some(172), Some(114_650), Some(3_123_124_719), Some(3_190_065_193)];
/// What the people and bags weigh, kg, for 1,157 kg and for 1,027.
const LOADS: [f64; 2] = [251.0, 121.0];
/// The least airspeed any flight may get to, kt.
const LEAST: f64 = 52.0;

/// How a flight starts: `settled` minutes in still air on ALT and SPD at `kt` with the flaps at `stop`.
#[derive(Clone, Copy, Debug)]
struct Start {
    load: f64,
    stop: usize,
    air: Option<u32>,
    kt: f64,
    feet: f64,
    heading: f64,
    /// From where, kt, and what its gusts have on top.
    wind: [f64; 3],
    turbulence: f64,
    /// The autopilot off and on again after the first minute, with the flaps out, and a minute more.
    again: bool,
}

const START: Start = Start {
    load: LOADS[0],
    stop: 0,
    air: None,
    kt: 65.0,
    feet: 2_000.0,
    heading: 0.0,
    wind: [270.0, 0.0, 0.0],
    turbulence: LIGHT,
    again: true,
};

fn flaps(stop: usize) -> f64 {
    stop as f64 / 3.0
}

/// A flight that has settled: `level` is the throttle that held its speed over the last 20 s.
struct Settled {
    e: SimulationEngine,
    level: f64,
    start: Start,
}

/// What a flight came to from where it was judged on.
#[derive(Clone, Copy, Debug)]
struct Seen {
    /// The second it let go, and the airspeed, kt, and angle, degrees, then.
    off: Option<(f64, f64, f64)>,
    slowest: f64,
    angle: f64,
    /// Feet over the altitude asked for at the end, and the most over it.
    ends: f64,
    over: f64,
    /// From the second minute on: the second it was over 5° from the bank asked for, and the most it was off.
    strays: Option<f64>,
    most: f64,
    /// The bank's error over the last 150 s and the 150 s before, root mean square, degrees.
    halves: [f64; 2],
    /// Seconds that the guard was at work.
    worked: f64,
    /// The most that a tick's pitch asked for moved past what the law itself moves it, degrees.
    jumped: f64,
}

impl Seen {
    fn grows(&self) -> bool {
        self.off.is_none() && self.halves[1] > 0.5 && self.halves[1] > 1.25 * self.halves[0]
    }

    /// What's wrong by SO2's words, if anything.
    fn wrong(&self) -> Option<&'static str> {
        if self.off.is_some() {
            Some("it let go")
        } else if self.strays.is_some() {
            Some("the bank strays")
        } else if self.grows() {
            Some("the swing grows")
        } else {
            None
        }
    }

    fn told(&self) -> String {
        let off = self.off.map_or("stays on".to_owned(), |(at, ias, angle)| {
            format!("LETS GO at {at:.0} s, {ias:.1} kt, {angle:.1}°")
        });
        format!(
            "{off}; slowest {:.1} kt, most {:.1}°, {:+.0} ft at the end and {:+.0} at most, bank {:.1}° off at most, {:.2} then {:.2}; at work for {:.0} s",
            self.slowest,
            self.angle,
            self.ends,
            self.over,
            self.most,
            self.halves[0],
            self.halves[1],
            self.worked
        )
    }
}

impl Start {
    fn named(&self) -> String {
        format!(
            "{:.0} kg, stop {}, {}",
            1_157.0 - LOADS[0] + self.load,
            self.stop,
            self.air.map_or("still".to_owned(), |seed| format!("seed {seed}"))
        )
    }

    fn settle(self, law: Law) -> Settled {
        let at = Geodetic { lat: 40.0 * DEG, lon: -75.0 * DEG, altitude: 0.0 };
        let wind =
            Weather { wind_direction: self.wind[0], wind_speed: self.wind[1] * KNOT, ..Weather::default() };
        let start = (self.feet * FOOT, self.heading, self.kt);
        let air = (wind, self.air.unwrap_or(172));
        // The ground is far under it, as with too little throttle it sinks some thousand feet.
        let mut e = flying_loaded(Trainer, self.load, (at, -3_000.0), start, air);
        e.set_autopilot_law(law).unwrap();
        e.controls.flaps = flaps(self.stop);
        let minutes = if self.again { 2 } else { 1 };
        let (mut level, last) = (0.0, (20.0 / TICK).round() as u32);
        let ticks = (f64::from(60 * minutes) / TICK).round() as u32;
        for tick in 0..ticks {
            if self.again && tick == ticks / 2 {
                // Off for a tick with the controls where they are. ALT takes the height of the moment.
                let now = e.snapshot().unwrap();
                (e.controls, e.ap.enabled) = (now.controls, false);
                step(&mut e);
                (e.ap.enabled, e.ap.altitude) = (true, now.sensors.altitude_indicated);
            }
            let snapshot = step(&mut e);
            if tick >= ticks - last {
                level += snapshot.controls.throttle / f64::from(last);
            }
        }
        assert!(e.ap.enabled, "{} let go before it began", self.named());
        Settled { e, level, start: self }
    }
}

impl Settled {
    /// SPD off and the throttle to `to` over two seconds, if it's given. Then `seconds` in the flight's air, in
    /// which `ask` has its say before each tick and `see` after it.
    fn fly(
        mut self,
        to: Option<f64>,
        seconds: f64,
        mut ask: impl FnMut(f64, &mut SimulationEngine),
        mut see: impl FnMut(f64, &SimulationSnapshot, &SimulationEngine),
    ) -> Seen {
        let e = &mut self.e;
        e.ap.throttle_hold = to.is_none();
        e.environment.weather.turbulence = if self.start.air.is_some() { self.start.turbulence } else { 0.0 };
        if self.start.wind[2] > 0.0 {
            e.environment.weather.gust = (self.start.wind[1] + self.start.wind[2]) * KNOT;
        }
        let mut seen = Seen {
            off: None,
            slowest: f64::MAX,
            angle: f64::MIN,
            ends: 0.0,
            over: f64::MIN,
            strays: None,
            most: 0.0,
            halves: [0.0; 2],
            worked: 0.0,
            jumped: f64::MIN,
        };
        let mut before = None;
        let half = 150.0_f64.min(seconds / 2.0);
        for tick in 0..(seconds / TICK).round() as u32 {
            let second = f64::from(tick) * TICK;
            if let Some(to) = to {
                e.controls.throttle = self.level + (to - self.level) * (second / 2.0).min(1.0);
            }
            ask(second, e);
            let snapshot = step(e);
            let s = &snapshot.sensors;
            if !e.ap.enabled {
                seen.off = Some((second, s.ias / KNOT, s.alpha / DEG));
                break;
            }
            seen.slowest = seen.slowest.min(s.ias / KNOT);
            seen.angle = seen.angle.max(s.alpha / DEG);
            seen.ends = (s.altitude_indicated - e.ap.altitude) / FOOT;
            seen.over = seen.over.max(seen.ends);
            if e.autopilot.calm() > 0.0 {
                seen.worked += TICK;
            }
            let asked = ASKED.get();
            if let Some(before) = before.replace(asked) {
                seen.jumped = seen.jumped.max(jump(before, asked));
            }
            // Against the whole gain on every law, so that the calm one gets nothing for asking less.
            let bank = (wrap_pi((e.ap.heading - s.heading) * DEG) * 1.4).clamp(-25.0 * DEG, 25.0 * DEG);
            let off = (s.roll - bank) / DEG;
            if second >= 60.0 {
                seen.most = seen.most.max(off.abs());
                if off.abs() > 5.0 {
                    seen.strays.get_or_insert(second);
                }
            }
            if second >= seconds - 2.0 * half {
                seen.halves[usize::from(second >= seconds - half)] += off * off * TICK / half;
            }
            see(second, &snapshot, e);
        }
        seen.halves = seen.halves.map(f64::sqrt);
        seen
    }
}

/// How much more the pitch asked for moved in a tick than the law itself moves it, degrees. The climb fades
/// over 3° of the wing's room, at most 2.5° of pitch for each; a knot too slow on SPD takes 0.6° off; and
/// the rest, the kept angle and SPD's own smoothing, is under 0.03° a tick.
fn jump(before: [f64; 3], now: [f64; 3]) -> f64 {
    let [pitch, past, ias] = [0, 1, 2].map(|i| (now[i] - before[i]).abs());
    (pitch - 2.6 * past) / DEG - 1.2 * ias - 0.03
}

/// Flies `count` flights, prints each and fails if any is told to have failed.
fn all(count: usize, one: impl Fn(usize) -> (String, bool) + Sync) {
    let rows = in_order(count, threads(), one);
    for (row, ok) in &rows {
        println!("{row}{}", if *ok { "" } else { " FAILS" });
    }
    let failed = rows.iter().filter(|(_, ok)| !ok).count();
    println!("{failed} of {count} fail");
    assert_eq!(failed, 0);
}

/// Every weight and stop of `stops` in every air.
fn starts(stops: &[usize], start: Start) -> Vec<Start> {
    let mut all = vec![];
    for load in LOADS {
        for stop in stops {
            all.extend(AIRS.map(|air| Start { load, stop: *stop, air, ..start }));
        }
    }
    all
}

// -----------------------------------------------------------------------------------------------
// SO6: 500 ft/min at full throttle from 65 kt.

fn climbs(cases: &[Start]) {
    all(cases.len(), |i| {
        let [second, third] = [Law::FollowedAngle, Law::SlowestSpeed].map(|law| {
            let mut settled = cases[i].settle(law);
            settled.e.ap.vertical_mode = VerticalMode::VerticalSpeed;
            settled.e.ap.vertical_speed = 500.0 * FOOT / 60.0;
            let mut mean = 0.0;
            let seen = settled.fly(
                Some(1.0),
                120.0,
                |_, _| {},
                |at, now, _| {
                    if at >= 60.0 {
                        mean += now.sensors.vertical_speed / FOOT * 60.0 * TICK / 60.0;
                    }
                },
            );
            (mean, seen)
        });
        let ok = third.1.off.is_none() && (second.1.off.is_some() || third.0 >= 0.9 * second.0);
        let row = format!(
            "{}: climbs at {:.0} ft/min, law 2 at {:.0}; {}; law 2 {}",
            cases[i].named(),
            third.0,
            second.0,
            third.1.told(),
            second.1.told()
        );
        (row, ok)
    });
}

#[test]
fn so6_it_still_climbs_with_power_in_hand() {
    climbs(&[Start { stop: 3, air: AIRS[1], ..START }]);
}

#[test]
#[ignore = "80 flights; must pass before a change to the third law lands"]
fn so6_at_every_stop_it_still_climbs_with_power_in_hand() {
    climbs(&starts(&[0, 1, 2, 3], START));
}

// -----------------------------------------------------------------------------------------------
// SO7: two thirds of level flight's throttle for three minutes, then all of it.

fn power_back(cases: &[Start]) {
    all(cases.len(), |i| {
        let settled = cases[i].settle(Law::SlowestSpeed);
        let little = settled.level * 2.0 / 3.0;
        let (mut back, mut low, mut calm, mut off) = (None, 0.0_f64, 0.0, 0.0_f64);
        let seen = settled.fly(
            Some(little),
            480.0,
            |at, e| {
                if at >= 180.0 {
                    e.controls.throttle = little + (1.0 - little) * ((at - 180.0) / 2.0).min(1.0);
                }
            },
            |at, now, e| {
                let over = (now.sensors.altitude_indicated - e.ap.altitude) / FOOT;
                low = low.min(over);
                if at >= 180.0 && over.abs() <= 50.0 {
                    back.get_or_insert(at - 180.0);
                }
                if at >= 420.0 {
                    off = off.max(over.abs());
                }
                calm = e.autopilot.calm();
            },
        );
        let ok = seen.wrong().is_none() && back.is_some() && seen.over <= 100.0 && calm == 0.0;
        let back = back.map_or("NEVER".to_owned(), |at| format!("after {at:.0} s"));
        let row = format!(
            "{}: {low:.0} ft low, back {back}, {off:.0} ft off in the last minute, gain {calm:.2} calm; {}",
            cases[i].named(),
            seen.told()
        );
        (row, ok)
    });
}

#[test]
fn so7_with_power_back_its_level_again() {
    power_back(&[Start { load: LOADS[1], stop: 2, air: AIRS[2], ..START }]);
}

#[test]
#[ignore = "40 flights; must pass before a change to the third law lands"]
fn so7_at_every_stop_with_power_back_its_level_again() {
    power_back(&starts(&[0, 1, 2, 3], START));
}

// -----------------------------------------------------------------------------------------------
// SO8: a turn of 90°, with SPD on, and off with a tenth of the travel over level flight's throttle.

fn turns(cases: &[(Start, bool)]) {
    all(cases.len(), |i| {
        let (start, held) = cases[i];
        let [second, third] = [Law::FollowedAngle, Law::SlowestSpeed].map(|law| {
            let mut settled = start.settle(law);
            let to = (!held).then_some(settled.level + 0.1);
            let from = settled.e.ap.heading;
            settled.e.ap.heading = wrap360(from + 90.0);
            let (mut there, mut past) = (None, f64::MIN);
            let seen = settled.fly(
                to,
                120.0,
                |_, _| {},
                |at, now, e| {
                    let over = wrap_pi((now.sensors.heading - e.ap.heading) * DEG) / DEG;
                    past = past.max(over);
                    if over.abs() > 2.0 {
                        there = None;
                    } else {
                        there.get_or_insert(at);
                    }
                },
            );
            (there.filter(|_| seen.off.is_none()), past, seen)
        });
        let ok = match (second.0, third.0) {
            // Where law 2 doesn't get there at all, law 3 has nothing to be held to but its own staying on.
            (None, _) => third.2.off.is_none(),
            // In gusts either law goes over 1° past, and by a hair in or out of the 2° much later, so there it's
            // held to law 2 and its time is only told.
            _ if start.air.is_some() => third.2.off.is_none() && third.1 <= second.1 + 0.2,
            (Some(_), None) => false,
            (Some(two), Some(three)) => {
                (if start.kt > 60.0 { three <= two + 1.0 } else { three <= 1.5 * two }) && third.1 <= 1.0
            }
        };
        let told = |(there, past, seen): (Option<f64>, f64, Seen)| {
            let there = there.map_or("never within 2°".to_owned(), |at| format!("within 2° at {at:.1} s"));
            format!(
                "{there}, {past:.2}° past, slowest {:.1} kt, {:+.0} ft at the end",
                seen.slowest, seen.ends
            )
        };
        let spd = if held { "SPD on" } else { "SPD off" };
        (
            format!(
                "{} from {} kt, {spd}: {}; law 2: {}",
                start.named(),
                start.kt,
                told(third),
                told(second)
            ),
            ok,
        )
    });
}

#[test]
fn so8_it_turns_as_the_second_law_does_from_65_kt() {
    turns(&[(Start { stop: 3, ..START }, false)]);
}

#[test]
#[ignore = "320 flights; must pass before a change to the third law lands"]
fn so8_at_every_speed_it_turns_as_the_second_law_does() {
    let mut cases = vec![];
    for kt in [60.0, 65.0, 75.0, 90.0] {
        for start in starts(&[0, 3], Start { kt, ..START }) {
            cases.extend([true, false].map(|held| (start, held)));
        }
    }
    turns(&cases);
}

// -----------------------------------------------------------------------------------------------
// SO9: the sixty flights that the law wasn't designed on.

#[test]
#[ignore = "60 flights of ten minutes; flown once on a final law"]
fn so9_on_fresh_flights_nothing_lets_go() {
    let list = include_str!("../../../../docs/design/m8-runs/slow-with-spd-off/fresh.tsv");
    let lines: Vec<&str> = list.lines().skip(1).collect();
    assert!(lines.len() >= 60);
    let worked = std::sync::atomic::AtomicUsize::new(0);
    all(lines.len(), |i| {
        let cells: Vec<&str> = lines[i].split('\t').collect();
        let number = |i: usize| cells[i].parse::<f64>().unwrap();
        let start = Start {
            load: number(1) - 1_157.0 + LOADS[0],
            feet: number(2),
            stop: number(3) as usize,
            again: cells[4] == "before",
            heading: number(5),
            wind: [number(6), number(7), number(8)],
            turbulence: number(9),
            air: Some(cells[13].parse().unwrap()),
            kt: number(11),
        };
        let flown = cells[12];
        let mut settled = start.settle(Law::SlowestSpeed);
        if let Some(climb) = flown.strip_prefix("VS ") {
            settled.e.ap.vertical_mode = VerticalMode::VerticalSpeed;
            settled.e.ap.vertical_speed = climb.parse::<f64>().unwrap() * FOOT / 60.0;
        }
        let turning = flown == "turning";
        let seen = settled.fly(
            Some(number(10)),
            600.0,
            |_, e| {
                if turning {
                    e.ap.heading = wrap360(e.snapshot().unwrap().sensors.heading + 90.0);
                }
            },
            |_, _, _| {},
        );
        if seen.worked > 0.0 {
            worked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        let slow = if seen.slowest < LEAST { " (under 52 kt)" } else { "" };
        let row = format!("{}. {flown}, throttle {}: {}{slow}", i + 1, cells[10], seen.told());
        (row, seen.wrong().is_none())
    });
    let worked = worked.into_inner();
    println!("the guard had work in {worked}");
    assert!(worked >= 45);
}

// -----------------------------------------------------------------------------------------------
// SO15: the flaps moved while the guard is at work.

#[derive(Clone, Copy, Debug)]
enum Moved {
    /// Up from full, a stop every 15 s.
    Raised,
    AtOnce,
    /// Out from up, a stop every 15 s.
    Lowered,
}

fn moved(cases: &[(Start, Moved, f64, bool)]) {
    all(cases.len(), |i| {
        let (start, how, share, held) = cases[i];
        let mut settled = start.settle(Law::SlowestSpeed);
        let throttle = settled.level * share;
        if held {
            settled.e.ap.airspeed = 60.0 * KNOT;
            MOST_THROTTLE.set(Some(throttle));
        }
        // Two minutes with the throttle there, and three after the last stop.
        let seen = settled.fly(
            (!held).then_some(throttle),
            330.0,
            |at, e| {
                let stops = ((at - 120.0) / 15.0 + 1.0).clamp(0.0, 3.0) as usize;
                e.controls.flaps = flaps(match how {
                    Moved::Raised => 3 - stops,
                    Moved::AtOnce => {
                        if stops > 0 {
                            0
                        } else {
                            3
                        }
                    }
                    Moved::Lowered => stops,
                });
            },
            |_, _, _| {},
        );
        MOST_THROTTLE.set(None);
        let ok = seen.off.is_none() && seen.strays.is_none() && seen.slowest >= LEAST && seen.jumped <= 0.0;
        let spd = if held { "SPD on" } else { "SPD off" };
        let row = format!(
            "{}, {how:?}, {share:.2} of level's throttle, {spd}: {}; the pitch asked for moves {:+.3}° in a tick past the law's own",
            start.named(),
            seen.told(),
            seen.jumped
        );
        (row, ok)
    });
}

#[test]
fn so15_the_flaps_move_while_the_guard_is_at_work() {
    let full = Start { stop: 3, air: AIRS[1], ..START };
    moved(&[(full, Moved::AtOnce, 2.0 / 3.0, false), (full, Moved::AtOnce, 2.0 / 3.0, true)]);
}

#[test]
#[ignore = "120 flights; must pass before a change to the third law lands"]
fn so15_however_the_flaps_move_while_the_guard_is_at_work() {
    let mut cases = vec![];
    for (stop, how) in [(3, Moved::Raised), (3, Moved::AtOnce), (0, Moved::Lowered)] {
        for start in starts(&[stop], START) {
            for share in [2.0 / 3.0, 1.0] {
                cases.extend([true, false].map(|held| (start, how, share, held)));
            }
        }
    }
    moved(&cases);
}
