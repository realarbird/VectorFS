//! The tool's gates that evaluate the rows (docs/design/m7-calibration-fit.md, section 6): F3 in
//! the suite, and F4 to F7 by hand, in release, each output committed before it's read.
use super::super::flight::Harness;
use super::super::gate_h::{FULL_FUEL, condition, env};
use super::super::gate7::{Model, full_throttle, throttle_at};
use super::optimizer::{Fitted, SMOOTH, fit, jacobian};
use super::report::{Run, parameter_file, report};
use super::rows::{self, predict, residuals, rows};
use super::{NAMES, PARAMETERS, Values, estimates, known, overlaid};
use crate::aircraft::trainer;
use crate::handbook::{KNOT, poh_aircraft};
use crate::trim::InitialCondition;

fn at(p: &[f64]) -> Result<Vec<rows::Prediction>, String> {
    predict(&harness(p)?)
}

fn harness(p: &[f64]) -> Result<Harness, String> {
    let p: Values = p.try_into().map_err(|_| "nine parameters")?;
    overlaid(poh_aircraft(), &p).map_err(|e| e.to_string())
}

/// Gate F3: at the estimates, by run 42's method and at its conditions (`report_7_r1_the_drag_gap`),
/// the sea-level climb at 74 KIAS and the level speed at 8,000 ft are its printed 916 fpm and
/// 148.7 KTAS.
#[test]
fn f3_the_overlay_measures_what_run_42_measured() {
    let h = overlaid(trainer(), &estimates()).unwrap();
    let env = env();
    let climb = full_throttle(0.0, 15.0, 0.01, |deg| {
        throttle_at(&h, &env, Model::Strips, &condition(74.0, FULL_FUEL, deg))
    });
    let (deg, (_, _, tas)) = climb.expect("a climb");
    let fpm = tas * (deg * vfs_core::math::DEG).sin() * 60.0 / 0.3048;
    assert_eq!(format!("{fpm:.0}"), "916");
    let high = |kt| InitialCondition { altitude_msl: 8000.0 * 0.3048, ..condition(kt, FULL_FUEL, 0.0) };
    let top = full_throttle(60.0, 160.0, 0.1, |kt| throttle_at(&h, &env, Model::Strips, &high(kt)));
    let (_, (_, _, tas)) = top.expect("a level speed");
    assert_eq!(format!("{:.1}", tas / KNOT), "148.7");
}

fn known_answer(threads: usize) -> (Fitted, String, String) {
    let at = |p: &[f64]| rows::predict_on(&harness(p)?, threads);
    let observed: Vec<f64> = at(&known()).expect("p* flies").iter().map(|p| p.value).collect();
    let start = at(&estimates()).expect("the estimates fly");
    let fitted = fit(&SMOOTH, &PARAMETERS, &estimates(), 0.0, |p| at(p).map(|r| residuals(&observed, &r)))
        .expect("the fit runs");
    let end = at(&fitted.p).expect("the answer flies");
    let harness = harness(&fitted.p).expect("the answer's harness");
    let title = "F5: the observations are the model's own at p*, the prior's weight 0";
    let run =
        Run { title, observed: &observed, start: &start, end: &end, fitted: &fitted, harness: &harness };
    let text = report(&run).expect("the report");
    let file = parameter_file("this run's commit", title, &fitted.p);
    (fitted, text, file)
}

/// Gates F4, F5 and F7. The known answer found twice, once on four threads and once on one: the
/// same bytes both times; every parameter within 1% of its bound's width of p* and every residual
/// under 1e-3; every iterate inside every bound.
#[test]
#[ignore = "gates F4, F5 and F7: m7-calibration-fit.md; by hand, in release"]
fn f4_f5_f7_the_optimizer_finds_a_known_answer_twice() {
    let ((fitted, text, file), again) = std::thread::scope(|scope| {
        let one = scope.spawn(|| known_answer(1));
        (known_answer(4), one.join().expect("the second run"))
    });
    println!("{text}\n{file}");
    let mut failed = vec![];
    println!("F5: name | p* | found | the difference, % of its bound's width");
    for (j, (b, want)) in PARAMETERS.iter().zip(known()).enumerate() {
        let off = 100.0 * (fitted.p[j] - want) / (b.high - b.low);
        println!("{} | {want:.6} | {:.6} | {off:+.4}", NAMES[j], fitted.p[j]);
        if off.abs() >= 1.0 {
            failed.push(format!("F5: {} is off by {off:+.3}% of its bound's width", NAMES[j]));
        }
    }
    for (row, r) in rows().iter().zip(&fitted.residuals) {
        if r.abs() >= 1e-3 {
            failed.push(format!("F5: {}, {}: residual {r:+.3e}", row.source, row.channel.unit()));
        }
    }
    let inside = |p: &[f64]| p.iter().zip(&PARAMETERS).all(|(x, b)| (b.low..=b.high).contains(x));
    let out = fitted.iterates.iter().filter(|i| !inside(&i.p)).count();
    println!("F7: {} iterates, {out} outside a bound", fitted.iterates.len());
    if out > 0 {
        failed.push(format!("F7: {out} iterates are outside a bound"));
    }
    let same = (&fitted, &text, &file) == (&again.0, &again.1, &again.2);
    println!("F4: the run on one thread gives the same report and parameter file, to the byte: {same}");
    if !same {
        failed.push("F4: the second run differs".into());
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Gate F6, revision 1: at the estimates, the Jacobian at each step and at half of it agree in every
/// entry over 1e-6 of its column's largest: to 1%, relative, or to less than 1e-5 of u over the
/// parameter's whole bound. As written it was the first alone, and run 03 failed it.
#[test]
#[ignore = "gate F6: m7-calibration-fit.md; by hand, in release"]
fn f6_the_derivatives_are_smooth() {
    let observed: Vec<f64> = rows().iter().map(|r| r.observed).collect();
    let mut value = |p: &[f64]| at(p).map(|r| residuals(&observed, &r));
    let whole = jacobian(&SMOOTH, &PARAMETERS, &estimates(), 1.0, &mut value).expect("the Jacobian");
    let half = jacobian(&SMOOTH, &PARAMETERS, &estimates(), 0.5, &mut value).expect("at half the step");
    let (rows, mut failed) = (rows(), vec![]);
    println!(
        "name | the column's largest entry | entries compared | the largest relative difference | its row \
         | the largest difference over the bound of those past 1%, u"
    );
    for (j, (a, b)) in whole.iter().zip(&half).enumerate() {
        let largest = a.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let mut worst = (0.0, 0);
        let (mut compared, mut noise, width) = (0, 0.0f64, PARAMETERS[j].high - PARAMETERS[j].low);
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            if x.abs() <= 1e-6 * largest {
                continue;
            }
            compared += 1;
            let off = (x - y).abs() / x.abs();
            if off > worst.0 {
                worst = (off, i);
            }
            // So written, a NaN isn't close.
            let close = off <= 0.01;
            if !close {
                let over_the_bound = (x - y).abs() * width;
                noise = noise.max(over_the_bound);
                if over_the_bound < 1e-5 {
                    continue;
                }
                let (row, unit) = (&rows[i].source, rows[i].channel.unit());
                failed.push(format!("{}, {row}, {unit}: {x:.6e} and {y:.6e}, {:.2}%", NAMES[j], 100.0 * off));
            }
        }
        let at = &rows[worst.1].source;
        println!("{} | {largest:.4e} | {compared} | {:.2e} | {at} | {noise:.1e}", NAMES[j], worst.0);
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// The three rows F6 failed on.
fn sea_level_climbs() -> [String; 3] {
    ["ISA", "-20 C", "40 C"].map(|w| format!("figure 5-6, page 5-17: 0 ft, 74 KIAS, {w}"))
}

/// The residual of the row at `source` with A4 at `x` and the rest at their estimates.
fn at_cl_max(source: &str, x: f64) -> f64 {
    let row = rows().into_iter().find(|r| r.source == source).expect("the row");
    let mut p = estimates();
    p[3] = x;
    let h = overlaid(poh_aircraft(), &p).expect("the overlay");
    let got = rows::predict_only(&h, source).expect("it climbs");
    row.channel.residual(row.observed, got[0].value)
}

/// F6's diagnosis (run 03 failed on three entries): A4's derivative of each of the three
/// sea-level climbs at eight times to an eighth of the step, and the climb itself at nudges of A4
/// too small to matter. Noise in a flight's value makes a derivative's error double as the step
/// halves; a bend in the value makes it fall.
#[test]
#[ignore = "F6's diagnosis: m7-calibration-fit.md; by hand, in release"]
fn f6_diagnosis() {
    let b = PARAMETERS[3];
    let sources = sea_level_climbs();
    let lines: Vec<String> = std::thread::scope(|scope| {
        let flights = sources.each_ref().map(|source| {
            scope.spawn(move || {
                let value = |x: f64| at_cl_max(source, x);
                let mut out = format!("{source}\n");
                let nudged: Vec<f64> = (-4..=4).map(|k| value(b.estimate + f64::from(k) * 1e-12)).collect();
                let (low, high) =
                    nudged.iter().fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
                out += &format!(
                    "  the residual at nudges of 1e-12: from {low:.12} to {high:.12}, {:.1e}\n",
                    high - low
                );
                for scale in [8.0, 4.0, 2.0, 1.0, 0.5, 0.25, 0.125] {
                    let h = b.step(&SMOOTH) * scale;
                    let d = (value(b.estimate + h) - value(b.estimate - h)) / (2.0 * h);
                    out += &format!("  the step times {scale}: {d:.6e}\n");
                }
                out
            })
        });
        flights.map(|f| f.join().expect("the flights")).to_vec()
    });
    println!("{}: the derivative of (climb - observed) / u", NAMES[3]);
    print!("{}", lines.concat());
}

/// The diagnosis's second half again: run 06's nudges of 1e-12 round away. Nine values of A4,
/// 1e-7 apart, should move each climb by its slope times 8e-7: 4e-11 of u at ISA and -20 C, and
/// 8e-10 at 40 C. Any more is noise.
#[test]
#[ignore = "F6's diagnosis: m7-calibration-fit.md; by hand, in release"]
fn f6_diagnosis_nudges() {
    let sources = sea_level_climbs();
    std::thread::scope(|scope| {
        let flights = sources.each_ref().map(|source| {
            scope.spawn(move || {
                let at = |k: i32| at_cl_max(source, PARAMETERS[3].estimate + f64::from(k) * 1e-7);
                let values: Vec<f64> = (-4..=4).map(at).collect();
                values.iter().map(|v| v - values[4]).collect::<Vec<f64>>()
            })
        });
        for (source, flight) in sources.iter().zip(flights) {
            let off = flight.join().expect("the flights");
            let (low, high) = off.iter().fold((0.0f64, 0.0f64), |(l, h), x| (l.min(*x), h.max(*x)));
            let list: Vec<String> = off.iter().map(|x| format!("{x:+.1e}")).collect();
            println!("{source}: spread {:.1e}: {}", high - low, list.join(" "));
        }
    });
}

/// The 40 rows at the estimates, to compare one version of the model with another: first for the
/// rudder's travel (m7-control-travels.md).
#[test]
#[ignore = "a report: m7-control-travels.md; by hand, in release"]
fn the_rows_at_the_estimates() {
    let h = harness(&estimates()).expect("the estimates' harness");
    println!("the rudder's travel: {:.4} deg", rudder_travel_deg(&h));
    let predicted = rows::predict_on(&h, super::optimizer::threads()).expect("the estimates fly");
    for (row, p) in rows().iter().zip(&predicted) {
        println!("{} | {} | {:.9e} | {}", row.source, row.channel.unit(), p.value, p.note);
    }
}

fn rudder_travel_deg(h: &Harness) -> f64 {
    let controls = h.d.surfaces.iter().flat_map(|s| &s.controls);
    let mut rudders = controls.filter(|c| c.control == vfs_core::flight_model::StripControl::Rudder);
    rudders.next().expect("a rudder").deflection_per_command_rad / vfs_core::math::DEG
}

/// Check M3 of the warning's amendment: the 40 rows at F5's p*, whose A4 moves the margin. The
/// digest is the same with the margin held at the profile's.
#[test]
#[ignore = "check M3: m7-calibration-fit.md, the warning's margin; by hand, in release"]
fn m3_the_rows_beside_the_warning_s_margin() {
    use sha2::{Digest, Sha256};
    let h = harness(&known()).expect("p*'s harness");
    let mut hash = Sha256::new();
    for p in rows::predict_on(&h, super::optimizer::threads()).expect("p* flies") {
        hash.update(p.value.to_bits().to_le_bytes());
    }
    let margin = h.d.stall_warning.margin_rad / vfs_core::math::DEG;
    println!("M3, air: margin {margin:.2} deg; {} rows; {:x}", rows().len(), hash.finalize());
}
