//! The tool's gates that evaluate the rows (docs/design/m7-calibration-fit.md, section 6): F3 in
//! the suite, and F4 to F7 by hand, in release, each output committed before it's read.
use super::super::gate_h::{FULL_FUEL, condition, env};
use super::super::gate7::{Model, full_throttle, throttle_at};
use super::optimizer::{Fitted, fit, jacobian};
use super::report::{Run, parameter_file, report};
use super::rows::{self, predict, residuals, rows};
use super::{NAMES, PARAMETERS, Values, estimates, overlaid};
use crate::aircraft::trainer;
use crate::handbook::{KNOT, poh_aircraft};
use crate::trim::InitialCondition;

fn at(p: &[f64]) -> Result<Vec<rows::Prediction>, String> {
    let p: Values = p.try_into().map_err(|_| "nine parameters")?;
    predict(&overlaid(poh_aircraft(), &p).map_err(|e| e.to_string())?)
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

/// Gate F5's p*: each parameter at its estimate plus 0.3 of the way to its upper bound.
fn known() -> Values {
    PARAMETERS.map(|b| b.estimate + 0.3 * (b.high - b.estimate))
}

fn known_answer() -> (Vec<f64>, Fitted, String, String) {
    let observed: Vec<f64> = at(&known()).expect("p* flies").iter().map(|p| p.value).collect();
    let start = at(&estimates()).expect("the estimates fly");
    let fitted = fit(&PARAMETERS, &estimates(), 0.0, |p| at(p).map(|r| residuals(&observed, &r)))
        .expect("the fit runs");
    let end = at(&fitted.p).expect("the answer flies");
    let harness = overlaid(poh_aircraft(), &fitted.p.clone().try_into().unwrap()).unwrap();
    let title = "F5: the observations are the model's own at p*, the prior's weight 0";
    let run =
        Run { title, observed: &observed, start: &start, end: &end, fitted: &fitted, harness: &harness };
    let text = report(&run).expect("the report");
    let file = parameter_file("this run's commit", title, &fitted.p);
    (observed, fitted, text, file)
}

/// Gates F4, F5 and F7. The known answer found twice: the same bytes both times; every parameter
/// within 1% of its bound's width of p* and every residual under 1e-3; every iterate inside every
/// bound.
#[test]
#[ignore = "gates F4, F5 and F7: m7-calibration-fit.md; by hand, in release"]
fn f4_f5_f7_the_optimizer_finds_a_known_answer_twice() {
    let (_, fitted, text, file) = known_answer();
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
    let (_, again, text_again, file_again) = known_answer();
    let same = fitted == again && text == text_again && file == file_again;
    println!("F4: the second run's report and parameter file are the same bytes: {same}");
    if !same {
        failed.push("F4: the second run differs".into());
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Gate F6: at the estimates, the Jacobian at each step and at half of it agree to 1%, relative,
/// in every entry over 1e-6 of its column's largest.
#[test]
#[ignore = "gate F6: m7-calibration-fit.md; by hand, in release"]
fn f6_the_derivatives_are_smooth() {
    let observed: Vec<f64> = rows().iter().map(|r| r.observed).collect();
    let mut value = |p: &[f64]| at(p).map(|r| residuals(&observed, &r));
    let whole = jacobian(&PARAMETERS, &estimates(), 1.0, &mut value).expect("the Jacobian");
    let half = jacobian(&PARAMETERS, &estimates(), 0.5, &mut value).expect("at half the step");
    let (rows, mut failed) = (rows(), vec![]);
    println!(
        "name | the column's largest entry | entries compared | the largest relative difference | its row"
    );
    for (j, (a, b)) in whole.iter().zip(&half).enumerate() {
        let largest = a.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let mut worst = (0.0, 0);
        let mut compared = 0;
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            if x.abs() <= 1e-6 * largest {
                continue;
            }
            compared += 1;
            let off = (x - y).abs() / x.abs();
            if off > worst.0 {
                worst = (off, i);
            }
            if off > 0.01 {
                let (row, unit) = (&rows[i].source, rows[i].channel.unit());
                failed.push(format!("{}, {row}, {unit}: {x:.6e} and {y:.6e}, {:.2}%", NAMES[j], 100.0 * off));
            }
        }
        let at = &rows[worst.1].source;
        println!("{} | {largest:.4e} | {compared} | {:.2e} | {at}", NAMES[j], worst.0);
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
