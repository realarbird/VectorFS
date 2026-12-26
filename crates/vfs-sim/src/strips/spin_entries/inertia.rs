//! P1 to P8 on the manufacturer's inertia (docs/design/m7-spins-on-the-manufacturers-inertia.md).
//! Reported only.
use super::super::evaluate::whole_wind::{SEEN, Seen};
use super::super::fit::optimizer::{in_order, threads};
use super::super::gate_h::{FULL_FUEL, LIGHT_FUEL};
use super::super::gate7r1::{Record, fly, summary};
use super::shielding::ruled;
use super::*;

/// NASA TM 80163, table I: the airplane's mass, kg, and its roll, pitch and yaw inertias, kg·m².
const MASS_KG: f64 = 837.93;
const MANUFACTURER_S: [f64; 3] = [1395.0, 1480.0, 2563.0];

/// Which of the three are the manufacturer's.
const AXES: [(&str, [bool; 3]); 4] = [
    ("roll alone", [true, false, false]),
    ("pitch alone", [false, true, false]),
    ("yaw alone", [false, false, true]),
    ("all three", [true; 3]),
];

fn diagonal(i: &[f64; 9]) -> [f64; 3] {
    [i[0], i[4], i[8]]
}

/// The three as our dry airplane's: way A, none of the 838 kg is fuel, or way B, what it has over our
/// empty airplane is.
fn dry(b: bool) -> [f64; 3] {
    let mut a = the_harness().a;
    if !b {
        return MANUFACTURER_S;
    }
    a.payload_mass = 0.0;
    let whole = diagonal(&mass_properties(&a, MASS_KG - a.empty_mass).inertia);
    let empty = diagonal(&a.empty_inertia);
    std::array::from_fn(|i| MANUFACTURER_S[i] - (whole[i] - empty[i]))
}

/// The nine airplanes: today's, then ways A and B by axis.
fn airplanes() -> Vec<(String, Harness)> {
    let mut v = vec![("today".to_owned(), before_the_tables())];
    for (way, b) in [("A", false), ("B", true)] {
        let dry = dry(b);
        for (name, axes) in AXES {
            let mut h = before_the_tables();
            for i in 0..3 {
                if axes[i] {
                    h.a.empty_inertia[4 * i] = dry[i];
                }
            }
            v.push((format!("{way}, {name}"), h));
        }
    }
    v
}

/// The note's table of airplanes, and nothing but the inertia changed.
#[test]
fn the_airplanes_are_the_note_s() {
    let want = [
        [-576.0, 1400.0, 95.0],
        [-431.0, 1255.0, 240.0],
        [-206.0, 1400.0, 465.0],
        [-576.0, 1313.0, 95.0],
        [-61.0, 1168.0, 610.0],
        [-800.0, 1624.0, -129.0],
        [-203.0, 1400.0, 468.0],
        [-576.0, 944.0, 95.0],
        [-427.0, 1169.0, 244.0],
    ];
    let all = airplanes();
    assert_eq!(all.len(), want.len());
    for ((name, h), want) in all.iter().zip(want) {
        let [light, full] = [LIGHT_FUEL, FULL_FUEL].map(|f| diagonal(&mass_properties(&h.a, f).inertia));
        let got = [light[0] - light[1], light[2] - light[0], full[0] - full[1]];
        assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1.0), "{name}: {got:?} {want:?}");
        let mut a = h.a.clone();
        a.empty_inertia = all[0].1.a.empty_inertia;
        assert_eq!(format!("{a:?}"), format!("{:?}", all[0].1.a), "{name}");
        assert_eq!(format!("{:?}", h.d), format!("{:?}", all[0].1.d), "{name}");
    }
}

/// The record's row before the first recovery action, its columns as printed: EAS, α, β, p, q, r and
/// n_z; and the sideslip as each whole turn ends.
fn as_it_recovers(history: &[String]) -> Option<([f64; 7], Vec<f64>)> {
    const ROW_S: f64 = 0.5;
    let rows: Vec<Vec<&str>> = history
        .iter()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|w| w.last() == Some(&"P"))
        .collect();
    let at = |w: &[&str], i: usize| w[i].parse::<f64>().expect("a number");
    let last = rows.last()?;
    let (mut turned, mut betas) = (0.0, vec![]);
    for w in rows.windows(2) {
        turned += 0.5 * ROW_S * (at(&w[0], 9) + at(&w[1], 9)).abs() / 360.0;
        if turned >= (betas.len() + 1) as f64 {
            betas.push(at(&w[1], 3));
        }
    }
    Some(([1, 2, 3, 6, 7, 8, 10].map(|i| at(last, i)), betas))
}

#[test]
#[ignore = "P1 to P8 on the manufacturer's inertia, reported only: by hand, in release, once"]
fn the_spins_on_the_manufacturer_s_inertia() {
    let specs: Vec<_> =
        super::super::gate7::flights().into_iter().filter(|s| s.id.starts_with('P')).collect();
    let (all, env) = (airplanes(), env());
    let count = all.len() * 2 * specs.len();
    let split = |k: usize| (k / (2 * specs.len()), (k / specs.len()) % 2 == 1, k % specs.len());
    let flown: Vec<(Record, Seen)> = in_order(count, threads(), |k| {
        let (airplane, tail, spec) = split(k);
        SEEN.with(|s| s.set(Seen::default()));
        let r =
            ruled([false, tail, false], true, || fly(&all[airplane].1, &env, Model::Strips, &specs[spec]));
        (r, SEEN.with(std::cell::Cell::get))
    });
    println!(
        "turns to stop; turn rate at the first recovery action, °/s; in the row before it EAS kt, α°, β°, p q r °/s, n_z; β° as each whole turn ends"
    );
    for (k, (r, seen)) in flown.iter().enumerate() {
        let (airplane, tail, spec) = split(k);
        if spec == 0 {
            let rule = if tail { "the tail's rule" } else { "today's strips" };
            println!("\n==== {}; {rule}", all[airplane].0);
        }
        let stop = r.base.spin.as_ref().and_then(|s| s.turns_to_stop);
        let stop = stop.map_or("never".to_owned(), |t| format!("{t:.3}"));
        let turn = r.rev.first.map_or("none".to_owned(), |(_, turn)| format!("{:+.1}", turn / DEG));
        let row = as_it_recovers(&r.base.history).map_or("no rows".to_owned(), |(x, betas)| {
            let betas: Vec<String> = betas.iter().map(|b| format!("{b:+.1}")).collect();
            format!(
                "{:.1} kt, {:.1}, {:+.1}, {:+.0} {:+.0} {:+.0}, {:.2}; {}",
                x[0],
                x[1],
                x[2],
                x[3],
                x[4],
                x[5],
                x[6],
                betas.join(" ")
            )
        });
        let refused = if seen.refused > 0 { format!("; refused {}", seen.refused) } else { String::new() };
        let error = r.base.error.as_ref().map_or(String::new(), |e| format!("; {e}"));
        println!("  {} {stop}; {turn}; {row}{refused}{error}", r.base.id);
    }
    for (k, (r, _)) in flown.iter().enumerate() {
        let (airplane, tail, _) = split(k);
        println!("\n== {}{}, summary ==", all[airplane].0, if tail { ", the tail's rule" } else { "" });
        print!("{}", summary(r));
    }
    for (k, (r, _)) in flown.iter().enumerate() {
        let (airplane, tail, _) = split(k);
        let whole = ["today", "A, all three", "B, all three"].contains(&all[airplane].0.as_str());
        if whole && ["P3", "P5", "P7"].contains(&r.base.id) {
            println!(
                "\n== {}, {}{} ==",
                r.base.id,
                all[airplane].0,
                if tail { ", the tail's rule" } else { "" }
            );
            r.base.history.iter().for_each(|l| println!("{l}"));
        }
    }
}
