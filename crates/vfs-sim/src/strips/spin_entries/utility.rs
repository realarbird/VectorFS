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
const TWO_ABOARD_FUEL: f64 = 82.0;
/// The record's rows are half a second apart.
const ROW_S: f64 = 0.5;

/// `h` at the category's weight with `fuel` aboard, its CG at the wing's quarter chord.
fn loaded(h: &Harness, fuel: f64) -> Harness {
    let mut a = h.a.clone();
    a.payload_mass = MASS_KG - a.empty_mass - fuel;
    at_the_quarter_chord(h, a, fuel).expect("the loading builds").0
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
        let (base, env) = (if drawn { with_fin(&DRAWN) } else { the_harness() }, env());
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
