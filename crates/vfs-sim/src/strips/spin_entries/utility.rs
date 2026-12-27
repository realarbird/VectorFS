//! Spins at the 172S's utility category loading, the one its handbook approves them at
//! (docs/design/m7-spins-in-the-utility-category.md). Reported only.
use super::super::evaluate::whole_wind::{SEEN, Seen};
use super::super::gate_h::{FULL_FUEL, LIGHT_FUEL};
use super::super::gate7::{Script, Spec};
use super::super::gate7r1::{Record, fly, summary};
use super::shielding::{DRAWN, behind, ruled, the_plate, the_wake, with_fin};
use super::*;

/// The category's greatest weight, kg.
const MASS_KG: f64 = 998.0;
/// Two people of 77 kg, and the fuel that makes up the rest.
pub(super) const TWO_ABOARD_FUEL: f64 = 82.0;
/// The record's rows are half a second apart.
const ROW_S: f64 = 0.5;

/// `h` at the category's weight with `fuel` aboard, its CG at the wing's quarter chord.
pub(super) fn loaded(h: &Harness, fuel: f64) -> Harness {
    loaded_at(h, fuel, 25.0)
}

/// The same with the CG at `percent` of the chord.
fn loaded_at(h: &Harness, fuel: f64, percent: f64) -> Harness {
    let mut a = h.a.clone();
    a.payload_mass = MASS_KG - a.empty_mass - fuel;
    let aft = (percent - 25.0) / 100.0 * a.chord;
    behind_the_quarter_chord(h, a, fuel, aft).expect("the loading builds").0
}

/// The flights: P1 to P8, then two aboard, then six turns on each fuel, left then right.
fn specs() -> Vec<Spec> {
    let mut v: Vec<Spec> =
        super::super::gate7::flights().into_iter().filter(|s| s.id.starts_with('P')).collect();
    let mut add = |ids: [&'static str; 2], fuel: f64, turns: f64| {
        for (id, direction) in ids.into_iter().zip([-1.0, 1.0]) {
            v.push(Spec {
                id,
                script: Script::Spin { direction, turns },
                flaps_deg: 0.0,
                fuel,
                start_kt: 70.0,
            });
        }
    };
    add(["T1", "T2"], TWO_ABOARD_FUEL, 1.0);
    add(["T3", "T4"], TWO_ABOARD_FUEL, 3.0);
    add(["F6L", "F6R"], FULL_FUEL, 6.0);
    add(["T6L", "T6R"], TWO_ABOARD_FUEL, 6.0);
    add(["L6L", "L6R"], LIGHT_FUEL, 6.0);
    v
}

/// One of the record's rows: the time, EAS, α, the turn rate and n_z, in its units, and its phase.
#[derive(Debug, Clone, Copy)]
struct Row {
    t: f64,
    eas: f64,
    alpha: f64,
    turn: f64,
    nz: f64,
    phase: char,
}

fn row(line: &str) -> Row {
    let words: Vec<&str> = line.split_whitespace().collect();
    let at = |i: usize| words[i].parse().expect("a number");
    let phase = words[18].chars().next().expect("a phase");
    Row { t: at(0), eas: at(1), alpha: at(2), turn: at(9), nz: at(10), phase }
}

/// The pro-spin's rows, the first at or past its first turn's end, and the last. None if it never
/// makes a turn.
fn pro_spin(rows: &[Row]) -> Option<(Vec<Row>, usize)> {
    let rows: Vec<Row> = rows.iter().copied().filter(|r| r.phase == 'P').collect();
    let mut turned = 0.0;
    let first = rows.windows(2).position(|w| {
        turned += 0.5 * (w[0].turn + w[1].turn) * ROW_S;
        turned.abs() >= 360.0
    })?;
    Some((rows, first + 1))
}

/// The note's rule: the first of three rows in a line that are a spiral, before the recovery.
fn a_spiral(rows: &[Row]) -> Option<f64> {
    let (rows, first) = pro_spin(rows)?;
    let from = rows[first];
    let one = |r: &Row| r.alpha < 16.0 && r.eas >= from.eas + 10.0 && r.nz > from.nz;
    rows[first..].windows(3).find(|w| w.iter().all(one)).map(|w| w[0].t)
}

#[test]
fn the_loadings_are_the_note_s() {
    let h = the_harness();
    for (fuel, inertia) in [
        (FULL_FUEL, Some([1950.0, 1855.0, 3349.0])),
        (TWO_ABOARD_FUEL, None),
        (LIGHT_FUEL, Some([1274.0, 1850.0, 2674.0])),
    ] {
        let x = loaded(&h, fuel);
        let m = mass_properties(&x.a, fuel);
        assert!((m.mass - MASS_KG).abs() < 1e-9, "{}", m.mass);
        assert!((m.cg[0] - quarter_chord_x(&x)).abs() < 1e-12);
        let today = mass_properties(&h.a, fuel).inertia;
        let aft = loaded_at(&h, fuel, 33.0);
        let behind = quarter_chord_x(&aft) - mass_properties(&aft.a, fuel).cg[0];
        assert!((behind - 0.08 * h.a.chord).abs() < 1e-12, "{behind}");
        for i in 0..3 {
            assert!((m.inertia[4 * i] - today[4 * i]).abs() < 1.0, "{i}: {}", m.inertia[4 * i]);
            assert!(inertia.is_none_or(|x| (m.inertia[4 * i] - x[i]).abs() < 1.0), "{i}");
        }
    }
}

#[test]
fn a_spiral_is_three_rows_of_it() {
    let r = |k: usize, eas: f64, alpha: f64, nz: f64| Row {
        t: k as f64 * ROW_S,
        eas,
        alpha,
        turn: -180.0,
        nz,
        phase: 'P',
    };
    // The first turn ends two seconds in.
    let mut rows: Vec<Row> = (0..5).map(|k| r(k, 60.0, 30.0, 1.5)).collect();
    rows.extend((5..8).map(|k| r(k, 71.0, 12.0, 2.0)));
    assert_eq!(a_spiral(&rows), Some(2.5));
    for spoiled in [r(6, 69.0, 12.0, 2.0), r(6, 71.0, 17.0, 2.0), r(6, 71.0, 12.0, 1.4)] {
        let mut rows = rows.clone();
        rows[6] = spoiled;
        assert_eq!(a_spiral(&rows), None);
    }
    rows.iter_mut().for_each(|r| r.phase = 'R');
    assert_eq!(a_spiral(&rows), None);
}

/// The spins at the category's loading three ways: today, the tail's rule, and the drawn fin in the
/// wake. Reported only.
#[test]
#[ignore = "the spins at the utility category's loading, reported only: by hand, in release, once"]
fn the_spins_in_the_utility_category() {
    const WAYS: [(&str, bool, bool); 3] = [
        ("1, today", false, false),
        ("2, the tail's rule", true, false),
        ("3, the drawn fin in the wake", false, true),
    ];
    let way = |tail: bool, drawn: bool| -> Vec<(Record, u64)> {
        let (base, env) = (if drawn { with_fin(&DRAWN) } else { before_the_tables() }, env());
        let one = |spec: &Spec| {
            let h = loaded(&base, spec.fuel);
            let (wake, plate) =
                if drawn { (Some(the_wake(&h)), Some(the_plate(&h, &DRAWN))) } else { (None, None) };
            SEEN.with(|s| s.set(Seen::default()));
            let r = behind(wake, plate, || {
                ruled([false, tail, drawn], true, || fly(&h, &env, Model::Strips, spec))
            });
            (r, SEEN.with(std::cell::Cell::get).refused)
        };
        specs().iter().map(one).collect()
    };
    let flown: Vec<Vec<(Record, u64)>> = std::thread::scope(|scope| {
        let ways: Vec<_> = WAYS.iter().map(|&(_, t, d)| scope.spawn(move || way(t, d))).collect();
        ways.into_iter().map(|t| t.join().expect("a way")).collect()
    });
    println!("at each spin's end of the first turn | the pro-spin's end: EAS, α, turn rate, n_z");
    for ((name, ..), flown) in WAYS.iter().zip(&flown) {
        println!("\n==== way {name}; evaluations refused {}", flown.iter().map(|f| f.1).sum::<u64>());
        for (r, _) in flown {
            // The history's header isn't a row.
            let rows: Vec<Row> = r
                .base
                .history
                .iter()
                .filter(|l| l.trim_start().starts_with(|c: char| c.is_ascii_digit()))
                .map(|l| row(l))
                .collect();
            let show = |r: Row| format!("{:.1} kt {:.1}° {:+.0}°/s {:.2}", r.eas, r.alpha, r.turn, r.nz);
            let ends = pro_spin(&rows).map_or("no whole turn".to_owned(), |(rows, first)| {
                format!("{} | {}", show(rows[first]), show(*rows.last().expect("rows")))
            });
            let stop = r.base.spin.as_ref().map_or("no spin".to_owned(), |s| {
                let stop = s.turns_to_stop.map_or("never".to_owned(), |t| format!("{t:.2}"));
                format!("{:.2} turns, stops in {stop}", s.turns)
            });
            let spiral =
                a_spiral(&rows).map_or("no spiral".to_owned(), |t| format!("a spiral from {t:.1} s"));
            let last = rows.last().map_or(String::new(), |r| show(*r));
            println!("  {:<3} {stop}; {spiral}; {ends}; the record ends at {last}", r.base.id);
        }
    }
    for ((name, ..), flown) in WAYS.iter().zip(&flown) {
        println!("\n######## way {name}");
        for (r, _) in flown {
            print!("{}", summary(r));
        }
        for (r, _) in flown {
            println!("\n== {}, way {name} ==", r.base.id);
            r.base.history.iter().for_each(|l| println!("{l}"));
        }
    }
}

/// The note's rule for the second set: whether a row before the recovery is a spin.
pub(super) fn it_spins(alpha_deg: f64, turn_deg_s: f64) -> bool {
    alpha_deg >= 20.0 && turn_deg_s.abs() >= 45.0
}

/// A way of the second set: its name, the tail's rule, and the drawn fin in the wake.
type Way = (&'static str, bool, bool);

/// `run` on `way`'s airplane as loaded.
fn on<R>(way: &Way, h: &Harness, run: impl FnOnce() -> R) -> R {
    let &(_, tail, drawn) = way;
    let (wake, plate) = if drawn { (Some(the_wake(h)), Some(the_plate(h, &DRAWN))) } else { (None, None) };
    behind(wake, plate, || ruled([false, tail, drawn], true, run))
}

fn airplane(way: &Way) -> Harness {
    if way.2 { with_fin(&DRAWN) } else { before_the_tables() }
}

/// The second set's part A: gate 7's one-turn spin with the CG walked aft. Reported only.
#[test]
#[ignore = "the one-turn spins with the CG walked aft, reported only: by hand, in release, once"]
fn the_cg_walk() {
    const WAYS: [Way; 2] = [("1, today", false, false), ("3, the drawn fin in the wake", false, true)];
    let walk = |way: &Way, fuel: f64| -> Vec<String> {
        let (base, env) = (airplane(way), env());
        let mut lines = vec![];
        for percent in (25..=33).map(f64::from) {
            let h = loaded_at(&base, fuel, percent);
            for (side, direction) in [("left", -1.0), ("right", 1.0)] {
                let script = Script::Spin { direction, turns: 1.0 };
                let spec = Spec { id: "walk", script, flaps_deg: 0.0, fuel, start_kt: 70.0 };
                let r = on(way, &h, || fly(&h, &env, Model::Strips, &spec));
                let rows: Vec<Row> = r
                    .base
                    .history
                    .iter()
                    .filter(|l| l.trim_start().starts_with(|c: char| c.is_ascii_digit()))
                    .map(|l| row(l))
                    .collect();
                let show = |r: &Row| format!("{:.1} kt {:.1}° {:+.0}°/s {:.2}", r.eas, r.alpha, r.turn, r.nz);
                let held = rows.iter().rev().find(|r| r.phase == 'P');
                let spins = held.is_some_and(|r| it_spins(r.alpha, r.turn));
                let (turns, stop) =
                    r.base.spin.as_ref().map_or((f64::NAN, None), |s| (s.turns, s.turns_to_stop));
                let stop = stop.map_or("never".to_owned(), |t| format!("{t:.2}"));
                let error = r.base.error.map_or(String::new(), |e| format!("; {e}"));
                lines.push(format!(
                    "  {percent:.0}% {side:<5} {}; {turns:.2} turns held, stops in {stop}; as the recovery starts {}; at the end {}{error}",
                    if spins { "SPINS" } else { "doesn't spin" },
                    held.map_or("no rows".to_owned(), show),
                    rows.last().map_or("no rows".to_owned(), show),
                ));
            }
        }
        lines
    };
    let (walk, ways) = (&walk, &WAYS);
    let all: Vec<_> = std::thread::scope(|scope| {
        let runs: Vec<_> = ways
            .iter()
            .flat_map(|w| [LIGHT_FUEL, FULL_FUEL].map(|f| (w, f, scope.spawn(move || walk(w, f)))))
            .collect();
        runs.into_iter().map(|(w, f, t)| (w.0, f, t.join().expect("a walk"))).collect()
    });
    for (name, fuel, lines) in all {
        println!("\n==== way {name}; {fuel} kg of fuel");
        lines.iter().for_each(|l| println!("{l}"));
    }
}

/// The handbook's surer entry, by the note's numbers: the elevator's rate to the warning, the ramps'
/// time to full, and the longest the spin is held.
const QUICKER_PER_S: f64 = 0.03;
const TO_FULL_S: f64 = 2.0;
const HELD_AT_MOST_S: f64 = 15.0;

/// One of the surer entries on `h`: whether it spins, its report, and its rows.
fn surer(
    h: &Harness,
    env: &EnvironmentSnapshot,
    fuel: f64,
    side: f64,
    turns: f64,
) -> Result<(bool, String, Vec<String>), FlightError> {
    #[derive(Clone, Copy, PartialEq)]
    enum At {
        Settle,
        Slow,
        In,
        Out,
        Pull,
    }
    let mut tick = h.scratch();
    let (flight, trim, _) = trim_strips(h, env, &condition(70.0, fuel, 0.0), 0.0, &mut tick)?;
    let mut engine = Engine { h, model: Model::Strips, flight, tick, look: h.scratch() };
    let (mut c, mut at, mut since) = (trim, At::Settle, 0.0);
    let (mut from, mut idle, mut held) = (0.0, false, 0.0);
    let mut recovery = Recovery::default();
    // The turns since the first recovery action, a tick each.
    let mut out_turns: Vec<f64> = vec![0.0];
    let (mut spins, mut before, mut stop) = (false, String::new(), None);
    let mut rows = vec![];
    let mut k: u64 = 0;
    loop {
        let t = k as f64 * PHYSICS_DT;
        let x = engine.observe(env, &c, t)?;
        if k.is_multiple_of(60) {
            rows.push(format!(
                "{t:6.1} {:6.1} {:6.1} {:6.1} {:7.1} {:7.1} {:7.1} {:5.2} {:4.2} | {:6.3} {:6.3} {:6.3} {:5.3} {}",
                x.eas / KT,
                x.alpha / DEG,
                x.beta / DEG,
                x.phi / DEG,
                x.theta / DEG,
                x.turn / DEG,
                x.nz,
                x.warning,
                c.elevator,
                c.aileron,
                c.rudder,
                c.throttle,
                ["settle", "slow", "in", "out", "pull"][at as usize]
            ));
        }
        let one_turn = 2.0 * std::f64::consts::PI;
        let mut done = false;
        match at {
            At::Settle if t >= SETTLE_S - 1e-9 => (at, since) = (At::Slow, t),
            At::Slow if x.warning > 0.0 || c.elevator >= 1.0 => (at, since, from) = (At::In, t, c.elevator),
            At::In => {
                if t - since >= TO_FULL_S - 1e-9 {
                    held += side * x.turn * PHYSICS_DT / one_turn;
                }
                idle |= held >= 0.5;
                if held >= turns || t - since >= TO_FULL_S + HELD_AT_MOST_S - 1e-9 {
                    spins = it_spins(x.alpha / DEG, x.turn / DEG);
                    before = format!(
                        "{held:.2} turns held in {:.1} s; as the recovery starts {:.1} kt {:.1}° {:+.0}°/s {:.2}",
                        t - since - TO_FULL_S,
                        x.eas / KT,
                        x.alpha / DEG,
                        x.turn / DEG,
                        x.nz
                    );
                    (at, since) = (At::Out, t);
                    recovery.observe(&x);
                }
            }
            At::Out => {
                out_turns.push(out_turns[out_turns.len() - 1] + x.turn.abs() * PHYSICS_DT / one_turn);
                if recovery.observe(&x).is_some() {
                    // The window that shows the stop is a second long.
                    stop = Some(out_turns[out_turns.len().saturating_sub(1 + (1.0 / PHYSICS_DT) as usize)]);
                    (at, since) = (At::Pull, t);
                } else {
                    done = t - since >= SPIN_PHASE_CAP_S - 1e-9;
                }
            }
            At::Pull => done = x.gamma >= 0.0 || t - since >= SPIN_PHASE_CAP_S - 1e-9,
            _ => {}
        }
        if done {
            let stop = stop.map_or("never".to_owned(), |t: f64| format!("{t:.2}"));
            let text = format!(
                "stops in {stop}; {before}; at the end {:.1} kt {:.1}° {:+.0}°/s",
                x.eas / KT,
                x.alpha / DEG,
                x.turn / DEG
            );
            return Ok((spins, text, rows));
        }
        let bank_hold = (-K_PHI * x.phi - K_P * x.p).clamp(-1.0, 1.0);
        let beta_hold = (K_BETA * x.beta).clamp(-1.0, 1.0);
        c = match at {
            At::Settle => Controls { aileron: bank_hold, rudder: beta_hold, ..trim },
            At::Slow => Controls {
                elevator: (trim.elevator + QUICKER_PER_S * (t - since)).min(1.0),
                aileron: bank_hold,
                rudder: beta_hold,
                ..trim
            },
            At::In => {
                let w = ((t - since) / TO_FULL_S).min(1.0);
                Controls {
                    elevator: from + w * (1.0 - from),
                    aileron: if idle { 0.0 } else { bank_hold + w * (side - bank_hold) },
                    rudder: beta_hold + w * (side - beta_hold),
                    throttle: if idle { 0.0 } else { trim.throttle },
                    ..trim
                }
            }
            At::Out => Controls {
                elevator: SPIN_RECOVERY_ELEVATOR,
                aileron: 0.0,
                rudder: recovery.rudder,
                throttle: 0.0,
                ..trim
            },
            At::Pull => Controls {
                elevator: (trim.elevator + PULL_GAIN * (PULL_TARGET - x.nz)).clamp(-1.0, 1.0),
                aileron: 0.0,
                rudder: 0.0,
                throttle: 0.0,
                ..trim
            },
        };
        engine.tick(env, &c)?;
        k += 1;
    }
}

/// The second set's part B: the handbook's surer entry at the category's loading. Reported only.
#[test]
#[ignore = "the handbook's surer spin entry at 25% of the chord, reported only: by hand, in release, once"]
fn the_surer_entries() {
    const WAYS: [Way; 3] = [
        ("1, today", false, false),
        ("2, the tail's rule", true, false),
        ("3, the drawn fin in the wake", false, true),
    ];
    let flights = |way: &Way| {
        let (base, env) = (airplane(way), env());
        let mut all = vec![];
        for turns in [1.0, 2.0] {
            for fuel in [LIGHT_FUEL, TWO_ABOARD_FUEL, FULL_FUEL] {
                let h = loaded(&base, fuel);
                for (name, side) in [("left", -1.0), ("right", 1.0)] {
                    let id = format!("{turns:.0} turn(s), {fuel:.0} kg, {name}");
                    all.push((id, on(way, &h, || surer(&h, &env, fuel, side, turns))));
                }
            }
        }
        all
    };
    let flights = &flights;
    let all: Vec<_> = std::thread::scope(|scope| {
        let runs: Vec<_> = WAYS.iter().map(|w| scope.spawn(move || flights(w))).collect();
        runs.into_iter().map(|t| t.join().expect("a way")).collect()
    });
    for ((name, ..), flown) in WAYS.iter().zip(&all) {
        println!("\n==== way {name}");
        for (id, flight) in flown {
            match flight {
                Ok((true, text, _)) => println!("  {id}: SPINS; {text}"),
                Ok((false, text, _)) => println!("  {id}: doesn't spin; {text}"),
                Err(e) => println!("  {id}: no result: {e}"),
            }
        }
    }
    println!("\n  t, EAS, α, β, φ, θ, turn, n_z, warning | elevator, aileron, rudder, throttle, phase");
    for ((name, ..), flown) in WAYS.iter().zip(&all) {
        for (id, flight) in flown {
            println!("\n== {id}, way {name} ==");
            if let Ok((.., rows)) = flight {
                rows.iter().for_each(|l| println!("{l}"));
            }
        }
    }
}
