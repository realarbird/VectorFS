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
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

pub(super) fn at(p: &[f64]) -> Result<Vec<rows::Prediction>, String> {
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

/// A run's evaluations, each kept as a line of its file, so that a run that's cut short carries on
/// from there: the parameters' bits, then each row's bits and note. The file is one run's, on one
/// commit; without one, nothing is kept.
#[derive(Default)]
pub(super) struct Kept {
    file: Option<std::fs::File>,
    lines: HashMap<Vec<u64>, Vec<rows::Prediction>>,
    /// How many evaluations came from the file, and how many were flown.
    pub(super) counts: [usize; 2],
}

impl Kept {
    /// What ends a line. One without it was cut short, and is dropped.
    const END: &'static str = "\tend";

    pub(super) fn open(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let whole: Vec<&str> = text.lines().filter_map(|l| l.strip_suffix(Self::END)).collect();
        let bits = |hex: &str| u64::from_str_radix(hex, 16).expect("a kept number");
        let lines = whole.iter().map(|line| {
            let mut fields = line.split('\t');
            let p = fields.next().expect("the parameters").split(' ').map(bits).collect();
            let row = |f: &str| {
                let (value, note) = f.split_once(' ').expect("a kept row");
                rows::Prediction { value: f64::from_bits(bits(value)), note: note.into() }
            };
            (p, fields.map(row).collect())
        });
        let lines = lines.collect();
        let mut file = std::fs::File::create(path).expect("the kept evaluations' file");
        for line in whole {
            writeln!(file, "{line}{}", Self::END).expect("the kept evaluations");
        }
        Self { file: Some(file), lines, counts: [0, 0] }
    }

    /// The evaluation at `p`: the kept one, or `fly`'s, kept from now on. A failure isn't kept.
    pub(super) fn at(
        &mut self,
        p: &[f64],
        fly: impl FnOnce(&[f64]) -> Result<Vec<rows::Prediction>, String>,
    ) -> Result<Vec<rows::Prediction>, String> {
        let key: Vec<u64> = p.iter().map(|x| x.to_bits()).collect();
        if let Some(kept) = self.lines.get(&key) {
            self.counts[0] += 1;
            return Ok(kept.clone());
        }
        self.counts[1] += 1;
        let got = fly(p)?;
        if let Some(file) = &mut self.file {
            let mut line = key.iter().map(|b| format!("{b:x}")).collect::<Vec<_>>().join(" ");
            for r in &got {
                assert!(!r.note.contains(['\t', '\n']), "a note on one line");
                line += &format!("\t{:x} {}", r.value.to_bits(), r.note);
            }
            writeln!(file, "{line}{}", Self::END).expect("the evaluation is kept");
        }
        Ok(got)
    }
}

/// A run cut short in the middle of a line gives back every whole evaluation, to the bit, and flies
/// the rest again. Without a file, every evaluation is flown.
#[test]
fn a_run_cut_short_carries_on() {
    let path = std::env::temp_dir().join(format!("vfs-fit-kept-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let row = |value: f64, note: &str| rows::Prediction { value, note: note.into() };
    let answer = |p: &[f64]| vec![row(p[0] / 3.0, "a trim to 1.0e-9, 2 tries"), row(-0.0, "")];
    let flown = |p: &[f64]| Ok(answer(p));
    let points = [[0.1, 1.0], [0.1, 1.0 + f64::EPSILON], [0.3, -0.0]];
    let mut first = Kept::open(&path);
    for p in &points {
        assert_eq!(first.at(p, flown), Ok(answer(p)));
    }
    assert_eq!(first.at(&[9.0, 9.0], |_| Err("a row fails".into())), Err("a row fails".into()));
    assert_eq!(first.counts, [0, 4]);
    drop(first);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, &text[..text.len() - 3]).unwrap();
    for (start, kept) in [(1, 2), (2, 3)] {
        let mut again = Kept::open(&path);
        for (i, p) in points.iter().enumerate() {
            let got = again.at(p, |p| if i < kept { Err("it was kept".into()) } else { flown(p) }).unwrap();
            for (g, w) in got.iter().zip(answer(p)) {
                assert_eq!((g.value.to_bits(), &g.note), (w.value.to_bits(), &w.note), "start {start}");
            }
        }
        assert_eq!(again.counts, [kept, 3 - kept], "start {start}");
    }
    std::fs::remove_file(&path).unwrap();
    let mut none = Kept::default();
    for _ in 0..2 {
        assert_eq!(none.at(&points[0], flown), Ok(answer(&points[0])));
    }
    assert_eq!(none.counts, [0, 2]);
}

/// One fit from the estimates to `observed`, on the rows as `at` gives them, with its report and its
/// parameter file.
pub(super) fn fitted_run(
    title: &str,
    commit: &str,
    observed: &[f64],
    prior_weight: f64,
    at: impl Fn(&[f64]) -> Result<Vec<rows::Prediction>, String>,
) -> Result<(Fitted, String, String), String> {
    let start = at(&estimates())?;
    let fitted =
        fit(&SMOOTH, &PARAMETERS, &estimates(), prior_weight, |p| at(p).map(|r| residuals(observed, &r)))?;
    let end = at(&fitted.p).map_err(|e| format!("the answer: {e}"))?;
    let harness = harness(&fitted.p)?;
    let run = Run { title, observed, start: &start, end: &end, fitted: &fitted, harness: &harness };
    let text = report(&run)?;
    let file = parameter_file(commit, title, &fitted.p);
    Ok((fitted, text, file))
}

/// The known answer on `threads`. `VFS_FIT_KEPT` names where its evaluations are kept, a file for
/// each count of threads, so the two runs share none.
fn known_answer(threads: usize) -> (Fitted, String, String) {
    let kept = std::env::var_os("VFS_FIT_KEPT").map(|prefix| {
        let mut path = prefix;
        path.push(format!("-{threads}.txt"));
        Kept::open(&PathBuf::from(path))
    });
    let kept = RefCell::new(kept.unwrap_or_default());
    let at = |p: &[f64]| kept.borrow_mut().at(p, |p| rows::predict_on(&harness(p)?, threads));
    let observed: Vec<f64> = at(&known()).expect("p* flies").iter().map(|p| p.value).collect();
    let title = "F5: the observations are the model's own at p*, the prior's weight 0";
    let answer = fitted_run(title, "this run's commit", &observed, 0.0, at).expect("the fit runs");
    let [before, now] = kept.borrow().counts;
    println!("on {threads} threads: {now} evaluations flown, {before} from the file");
    answer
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

/// `h`'s wing with its section's drag past the lift's peak changed, for the measurement of
/// m7-strip-profile-changes.md. From the peak to the last measured lift point, 20.5°, the chordwise
/// force runs linearly to the one that `start` gives; from there to 90° the drag is Viterna-Corrigan's
/// from `start`. `start` is the drag at 20.5° from the lift there. The lift and the moment stand.
fn with_the_drag_past_the_stall(h: &Harness, start: impl Fn(f64, f64) -> f64) -> Harness {
    use vfs_core::fdlibm::oracle::{cos, sin};
    let mut d = h.d.clone();
    let wing = d.polars.iter_mut().find(|p| p.id == "naca-2412").expect("the wing's section");
    let a = &wing.alpha_rad;
    let last = a.iter().rposition(|&x| x < 20.6 * vfs_core::math::DEG).expect("the last measured lift");
    let peak = (0..=last).max_by(|&i, &j| wing.cl[i].total_cmp(&wing.cl[j])).expect("a peak");
    let right = a.iter().rposition(|&x| x < std::f64::consts::FRAC_PI_2 + 1e-9).expect("90°");
    let plate = wing.cd[right];
    let chordwise = |k: usize, cd: f64| cd * cos(a[k]) - wing.cl[k] * sin(a[k]);
    let started = start(a[last], wing.cl[last]);
    let (from, to) = (chordwise(peak, wing.cd[peak]), chordwise(last, started));
    let b2 = (started - plate * sin(a[last]) * sin(a[last])) / cos(a[last]);
    let changed: Vec<f64> = (0..a.len())
        .map(|k| match k {
            _ if k <= peak || k >= right => wing.cd[k],
            _ if k <= last => {
                let force = from + (to - from) * (a[k] - a[peak]) / (a[last] - a[peak]);
                (force + wing.cl[k] * sin(a[k])) / cos(a[k])
            }
            _ => plate * sin(a[k]) * sin(a[k]) + b2 * cos(a[k]),
        })
        .collect();
    wing.cd = changed;
    rebuilt(h, d)
}

/// `h` with its wing's chordwise force past 20.5° let go, as the NACA 4412's is measured to
/// (m7-strip-profile-changes.md, section 1). From the last measured lift point's own the force runs
/// linearly to `force` at `by`; from there to 90° the drag is Viterna-Corrigan's started at `by`. To
/// 20.5° nothing changes, and the lift and the moment stand.
fn with_the_flow_let_go(h: &Harness, by: f64, force: f64) -> Harness {
    use vfs_core::fdlibm::oracle::{cos, sin};
    let mut d = h.d.clone();
    let i = h.p.systems[super::super::geometry::WING].strips[0].polar;
    let cl = h.p.polars[i].at(by).cl;
    let wing = d.polars.iter_mut().find(|p| p.id == "naca-2412").expect("the wing's section");
    let a = &wing.alpha_rad;
    let last = a.iter().rposition(|&x| x < 20.6 * vfs_core::math::DEG).expect("the last measured lift");
    let right = a.iter().rposition(|&x| x < std::f64::consts::FRAC_PI_2 + 1e-9).expect("90°");
    let plate = wing.cd[right];
    let from = wing.cd[last] * cos(a[last]) - wing.cl[last] * sin(a[last]);
    let b2 = ((force + cl * sin(by)) / cos(by) - plate * sin(by) * sin(by)) / cos(by);
    let changed: Vec<f64> = (0..a.len())
        .map(|k| match k {
            _ if k <= last || k >= right => wing.cd[k],
            _ if a[k] < by => {
                let force = from + (force - from) * (a[k] - a[last]) / (by - a[last]);
                (force + wing.cl[k] * sin(a[k])) / cos(a[k])
            }
            _ => plate * sin(a[k]) * sin(a[k]) + b2 * cos(a[k]),
        })
        .collect();
    wing.cd = changed;
    rebuilt(h, d)
}

/// `h`'s wing twisted: its incidence runs linearly in the span from `root` to `tip`.
fn with_the_twist(h: &Harness, root: f64, tip: f64) -> Harness {
    let mut d = h.d.clone();
    for s in d.surfaces.iter_mut().filter(|s| s.kind == vfs_core::flight_model::LiftingSurfaceKind::Wing) {
        let half = s.panels.last().expect("a panel").tip_leading_edge_m[1].abs();
        for p in &mut s.panels {
            let at = |edge: [f64; 3]| root + (tip - root) * edge[1].abs() / half;
            (p.root_incidence_rad, p.tip_incidence_rad) =
                (at(p.root_leading_edge_m), at(p.tip_leading_edge_m));
        }
    }
    rebuilt(h, d)
}

fn rebuilt(h: &Harness, d: vfs_core::flight_model::StripAerodynamicsDefinition) -> Harness {
    let mut out = Harness::new(h.a.clone(), d).expect("a definition the evaluator takes");
    out.propeller = h.propeller;
    out
}

/// The measurement's versions of the model, by name.
fn the_proposed_changes(h: &Harness) -> [(&'static str, Harness); 4] {
    use vfs_core::{fdlibm::oracle as fdlibm, math::DEG};
    let aft = |a: f64, cl: f64| (0.05 + cl * fdlibm::sin(a)) / fdlibm::cos(a);
    [
        ("drag, low", with_the_drag_past_the_stall(h, |_, _| 0.30)),
        ("drag, high", with_the_drag_past_the_stall(h, aft)),
        ("twist", with_the_twist(h, 2.0 * DEG, -DEG)),
        ("let go", with_the_flow_let_go(h, 26.0 * DEG, -0.02)),
    ]
}

/// Which of the proposed changes to the profile the 40 rows read (m7-strip-profile-changes.md): each
/// row's move from today's model, in its u. The model against itself: no observation is printed.
#[test]
#[ignore = "a measurement: m7-strip-profile-changes.md; by hand, in release, once, its output committed before it's read"]
fn the_rows_beside_the_proposed_changes() {
    let h = harness(&estimates()).expect("the estimates' harness");
    let threads = super::optimizer::threads();
    let today = rows::predict_on(&h, threads).expect("the estimates fly");
    for (name, changed) in the_proposed_changes(&h) {
        let moved = match rows::predict_on(&changed, threads) {
            Ok(moved) => moved,
            Err(e) => {
                println!("{name}: a row doesn't fly: {e}");
                continue;
            }
        };
        let (mut largest, mut same) = (0.0f64, 0);
        for (row, (old, new)) in rows().iter().zip(today.iter().zip(&moved)) {
            let by = new.value - old.value;
            let in_u = by / row.channel.u(row.observed);
            largest = largest.max(in_u.abs());
            same += usize::from(new.value.to_bits() == old.value.to_bits());
            println!("{name} | {} | {by:+.4} {} | {in_u:+.4} u", row.source, row.channel.unit());
        }
        println!("{name}: {same} of {} rows identical, the largest move {largest:.4} u\n", moved.len());
    }
}

/// Each version changes what it says and nothing else.
#[test]
fn the_proposed_changes_are_the_note_s() {
    use vfs_core::{fdlibm::oracle as fdlibm, math::DEG};
    let h = harness(&estimates()).expect("the estimates' harness");
    let [(_, low), (_, high), (_, twist), (_, let_go)] = the_proposed_changes(&h);
    let wing = |h: &Harness| h.d.polars.iter().find(|p| p.id == "naca-2412").unwrap().clone();
    let (old, twisted) = (wing(&h), wing(&twist));
    assert_eq!(old, twisted, "the twist leaves the tables");
    // The note's table of the chordwise force at 20.5, 32, 45 and 60°.
    for (version, table) in [
        (&h, [-0.28, -0.23, -0.16, -0.08]),
        (&low, [-0.12, -0.10, -0.07, -0.03]),
        (&high, [0.05, 0.04, 0.03, 0.01]),
    ] {
        let polar = wing(version);
        assert_eq!((&polar.cl, &polar.cm_quarter_chord), (&old.cl, &old.cm_quarter_chord));
        for (deg, expected) in [20.5, 32.0, 45.0, 60.0].into_iter().zip(table) {
            let i = version.p.systems[super::super::geometry::WING].strips[0].polar;
            let c = version.p.polars[i].at(deg * DEG);
            let force = c.cd * fdlibm::cos(deg * DEG) - c.cl * fdlibm::sin(deg * DEG);
            assert!((force - expected).abs() < 0.006, "{deg}°: {force} against {expected}");
        }
        for (k, a) in polar.alpha_rad.iter().enumerate().filter(|(_, a)| **a < 15.8 * DEG || **a > 89.9 * DEG)
        {
            assert_eq!(polar.cd[k].to_bits(), old.cd[k].to_bits(), "{}°", a / DEG);
        }
    }
    // The revised drag: ours to 20.5° to the bit, and let go by 26°.
    let polar = wing(&let_go);
    assert_eq!((&polar.cl, &polar.cm_quarter_chord), (&old.cl, &old.cm_quarter_chord));
    for (k, a) in polar.alpha_rad.iter().enumerate() {
        let stands = *a < 20.6 * DEG || *a > 89.9 * DEG;
        assert_eq!(polar.cd[k].to_bits() == old.cd[k].to_bits(), stands, "{}°", a / DEG);
        let force = polar.cd[k] * fdlibm::cos(*a) - polar.cl[k] * fdlibm::sin(*a);
        if (25.9 * DEG..89.9 * DEG).contains(a) {
            assert!((-0.021..0.0).contains(&force), "{}°: {force}", a / DEG);
        }
    }
    let panels: Vec<_> =
        twist.d.surfaces[0].panels.iter().map(|p| [p.root_incidence_rad, p.tip_incidence_rad]).collect();
    assert_eq!((panels[0][0], panels[0][1]), (2.0 * DEG, panels[1][0]));
    assert!((panels[1][1] + DEG).abs() < 1e-12 && panels[0][1] < 2.0 * DEG, "{panels:?}");
}
