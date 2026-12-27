//! M7 slice 4's ground fit (docs/design/m7-calibration-fit.md, "The ground fit's amendment"): the
//! two parameters, the overlay that puts them and the air fit's on a taxi, the 11 rows, the report
//! and the parameter file, and gates GF3 to GF7. Gate GF2 is with R5. Test-only.
//!
//! The real fit waits for the frozen air file. Nothing here changes the ground profile or the
//! trainer's definition: the overlay sets a taxi's own copies.
use std::fmt::Write;

use vfs_core::flight_model::GroundMaterial;

use super::*;
use crate::strips::fit::{
    self as air, Values,
    optimizer::{self, Bounded, Fitted, Method, jacobian, singular_values},
};
use crate::strips::revision2::before_it;

mod real;

/// The amendment's table: G1 and G2.
const NAMES: [&str; 2] = ["G1 rolling resistance, dry pavement", "G2 brake torque per main wheel, N m"];

/// The parameters' estimates, bounds and σ. The brakes must hold the propeller's thrust at the
/// coldest row, so G2's lower bound carries the air fit's thrust factor.
fn parameters(air: &Values) -> [Bounded; 2] {
    [
        Bounded { estimate: 0.018, low: 0.009, high: 0.035, sigma: 0.008 },
        Bounded { estimate: 230.0, low: 195.0 * air[A6], high: 400.0, sigma: 60.0 },
    ]
}

/// A6, the propeller's thrust, in the air fit's values.
const A6: usize = 5;

/// A roll moves in steps: a rotation and a lift-off are each decided at a whole tick. So the
/// derivatives are taken over a tenth of the bound, and a decrease a tick could make ends the fit.
const STEPPED: Method = Method { step: 0.1, smallest_decrease: 1e-4 };

/// The fastest the airplane may move as its brakes are released, m/s: past it they didn't hold.
const HELD_MPS: f64 = 0.01;

/// The start: each estimate, brought inside its bound.
fn start(bounds: &[Bounded; 2]) -> [f64; 2] {
    bounds.map(|b| b.clamped(b.estimate))
}

/// The air fit's parameters and the ground's, for a taxi.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Overlay {
    air: Values,
    rolling: f64,
    brake_nm: f64,
    /// The asphalt's dry friction, where it isn't the ground's own: the real run's check of it.
    friction: Option<f64>,
    /// Without the second profile revision's four tables, for gate GF3: its recorded run is older.
    before_revision_2: bool,
    /// Its wheels: the strips' own, or the version that a test names.
    pub(super) wear: Wear,
}

impl Overlay {
    fn new(air: &Values, p: &[f64]) -> Self {
        let (rolling, brake_nm) = (p[0], p[1]);
        Self { air: *air, rolling, brake_nm, friction: None, before_revision_2: false, wear: worn }
    }

    pub(super) fn at_the_estimates() -> Self {
        let air = air::estimates();
        Self::new(&air, &parameters(&air).map(|b| b.estimate))
    }

    /// The rolling resistance on the asphalt every row rolls on, its friction if one is given (the
    /// sliding friction stays the profile's part of it), the brakes' torque on both main
    /// wheels, and the strips with the air fit's overlay, on this taxi's own copies.
    pub(super) fn put(&self, mut taxi: Taxi, controls: &Controls) -> Result<Taxi, FlightError> {
        for surface in &mut taxi.profile.surfaces {
            if surface.material == GroundMaterial::Asphalt {
                surface.rolling_resistance_coefficient = self.rolling;
                if self.friction.is_some() {
                    surface.static_friction_override = self.friction;
                }
            }
        }
        for aircraft in [&mut taxi.aircraft, &mut taxi.smooth] {
            for main in &mut aircraft.gear[1..] {
                main.brake_torque = self.brake_nm;
            }
        }
        let mut harness = air::overlaid(taxi.smooth.clone(), &self.air)?;
        if self.before_revision_2 {
            harness = before_it(&harness)?;
        }
        taxi.with_harness(harness, controls)
    }
}

/// A fitted row: a take-off's or a landing's ground roll. A take-off's distance over 50 ft is
/// reported beside it.
struct Row {
    source: String,
    field: Field,
    observed_ft: f64,
    over_50ft_ft: Option<f64>,
}

impl Row {
    /// The policy's tolerance, ft: 10% of a take-off roll and 15% of a landing roll.
    fn u(&self, observed_ft: f64) -> f64 {
        observed_ft * if self.over_50ft_ft.is_some() { 0.10 } else { 0.15 }
    }
}

/// The five take-offs, then the six landings.
fn rows() -> Vec<Row> {
    let up = take_off_rows().into_iter().map(|(source, field, observed_ft, over)| Row {
        source: format!("take-off, {source}"),
        field,
        observed_ft,
        over_50ft_ft: Some(over),
    });
    let down = landing_rows().into_iter().map(|(source, field, observed_ft)| Row {
        source: format!("landing, {source}"),
        field,
        observed_ft,
        over_50ft_ft: None,
    });
    up.chain(down).collect()
}

/// A row as flown.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rolled {
    roll_ft: f64,
    over_50ft_ft: Option<f64>,
    /// A take-off's speed as the brakes are released, m/s.
    release_mps: Option<f64>,
    slides: Slides,
}

fn roll(row: &Row, overlay: Overlay) -> Result<Rolled, String> {
    let on = On::Overlay(overlay);
    if row.over_50ft_ft.is_none() {
        let l = landing(row.field, on)?;
        return Ok(Rolled {
            roll_ft: l.ground_roll_ft,
            over_50ft_ft: None,
            release_mps: None,
            slides: l.slides,
        });
    }
    let t = take_off(row.field, on, 4)?;
    let held = t.release_mps <= HELD_MPS;
    if !held {
        return Err(format!("the brakes didn't hold it: {:.3} m/s at their release", t.release_mps));
    }
    Ok(Rolled {
        roll_ft: t.ground_roll_ft,
        over_50ft_ft: Some(t.over_50ft_ft),
        release_mps: Some(t.release_mps),
        slides: t.slides,
    })
}

/// Every row's roll or its failure, in [`rows`]' order.
fn each_roll(overlay: Overlay, threads: usize) -> Vec<Result<Rolled, String>> {
    let rows = rows();
    let flown = optimizer::in_order(rows.len(), threads, |i| roll(&rows[i], overlay));
    rows.iter().zip(flown).map(|(row, r)| r.map_err(|e| format!("{}: {e}", row.source))).collect()
}

/// Every row's roll. The first that fails, in their order, is the error.
fn predict(overlay: Overlay, threads: usize) -> Result<Vec<Rolled>, String> {
    each_roll(overlay, threads).into_iter().collect()
}

/// (prediction − observation) / u, row by row.
fn residuals(observed: &[f64], rolls: &[Rolled]) -> Vec<f64> {
    let rows = rows();
    assert_eq!((rows.len(), rolls.len()), (observed.len(), observed.len()));
    rows.iter().zip(observed).zip(rolls).map(|((row, o), r)| (r.roll_ft - o) / row.u(*o)).collect()
}

/// A run's rows beside what they're fitted to, at the start and at the end.
struct Report<'a> {
    title: &'a str,
    bounds: &'a [Bounded; 2],
    observed: &'a [f64],
    start: &'a [Rolled],
    end: &'a [Rolled],
    fitted: &'a Fitted,
}

impl Report<'_> {
    fn text(&self) -> Result<String, std::fmt::Error> {
        let (mut out, f) = (String::new(), self.fitted);
        let w = &mut out;
        let prior: f64 = f.prior.iter().sum();
        let accepted = f.iterates.iter().filter(|i| i.accepted).count() - 1;
        writeln!(w, "{}", self.title)?;
        writeln!(w, "phi {:.9e}: data {:.9e}, prior {prior:.9e}", f.data + prior, f.data)?;
        writeln!(w, "stopped by {:?} after {} trials, {accepted} accepted", f.stop, f.iterates.len() - 1)?;

        writeln!(w, "\nrows, ft: source | observed | u | start | end | residual at the start | at the end")?;
        let first = residuals(self.observed, self.start);
        for (i, row) in rows().iter().enumerate() {
            let o = self.observed[i];
            writeln!(
                w,
                "{} | {o:.4} | {:.4} | {:.4} | {:.4} | {:+.4} | {:+.3e}",
                row.source,
                row.u(o),
                self.start[i].roll_ft,
                self.end[i].roll_ft,
                first[i],
                f.residuals[i]
            )?;
        }

        writeln!(w, "\nreported, not fitted, over 50 ft, ft: source | the handbook's | start | end")?;
        for (i, row) in rows().iter().enumerate() {
            let over = [row.over_50ft_ft, self.start[i].over_50ft_ft, self.end[i].over_50ft_ft];
            if let [Some(book), Some(start), Some(end)] = over {
                writeln!(w, "{} | {book:.0} | {start:.1} | {end:.1}", row.source)?;
            }
        }

        writeln!(
            w,
            "\nat the end: source | speed at the brakes' release, m/s | substeps with a main tire at its \
             sliding limit after its spin-up | the largest normal force on one, N"
        )?;
        for (row, r) in rows().iter().zip(self.end) {
            let release = r.release_mps.map_or("-".to_owned(), |v| format!("{v:.1e}"));
            let Slides { substeps, largest_normal_n, .. } = r.slides;
            writeln!(w, "{} | {release} | {substeps} | {largest_normal_n:.1}", row.source)?;
        }

        writeln!(w, "\nparameters: name | start | end | bound | sigma | its prior term's share of phi")?;
        for (j, b) in self.bounds.iter().enumerate() {
            let p = f.p[j];
            let at = if p == b.low || p == b.high { " (at its bound)" } else { "" };
            let share = f.prior[j] / (f.data + prior);
            writeln!(
                w,
                "{} | {} | {p:.8}{at} | {} to {} | {} | {share:.4}",
                NAMES[j], f.iterates[0].p[j], b.low, b.high, b.sigma
            )?;
        }

        writeln!(w, "\nthe scaled Jacobian's singular values, each with its combination")?;
        for (value, along) in singular_values(&f.jacobian, self.bounds) {
            writeln!(w, "{value:.4e}: {:+.3} G1 {:+.3} G2", along[0], along[1])?;
        }

        writeln!(w, "\ntrials: phi | lambda | accepted | the parameters")?;
        for i in &f.iterates {
            let phi = i.phi.map_or("a row failed".to_owned(), |v| format!("{v:.9e}"));
            writeln!(w, "{phi} | {:.0e} | {} | {:.8} {:.6}", i.lambda, i.accepted, i.p[0], i.p[1])?;
        }
        Ok(out)
    }
}

/// The ground's parameter file: the air file it was fitted over by its SHA-256, each value with its
/// estimate, bound and σ, and the surfaces that take the rolling resistance.
fn parameter_file(commit: &str, run: &str, air_sha256: &str, bounds: &[Bounded; 2], p: &[f64]) -> String {
    let parameters: Vec<_> = bounds
        .iter()
        .zip(NAMES)
        .zip(p)
        .map(|((b, name), value)| {
            serde_json::json!({
                "name": name, "value": value, "estimate": b.estimate, "low": b.low, "high": b.high,
                "sigma": b.sigma,
            })
        })
        .collect();
    let file = serde_json::json!({
        "commit": commit,
        "run": run,
        "air_file_sha256": air_sha256,
        "parameters": parameters,
        "rolling_resistance_on": ["asphalt", "concrete"],
        "held": "the pavement's dry friction stays the profile's: no fitted row reads it",
    });
    serde_json::to_string_pretty(&file).expect("the parameter file") + "\n"
}

/// Gate GF3: at the estimates, each of the 11 rolls is the ground harness's reported run's, to its
/// last printed digit. The run is older than the second profile revision, so its four tables are left
/// out, and older than version 2 of the airplane, so it's on version 1's wheels.
#[test]
fn gf3_the_rolls_are_the_reported_run_s() {
    let reported = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/design/m7-calibration-runs/23-ground-rows-revision.txt"
    ));
    let overlay = Overlay { before_revision_2: true, wear: version_1, ..Overlay::at_the_estimates() };
    let rolls = predict(overlay, optimizer::threads()).expect("they roll");
    for (row, r) in rows().iter().zip(&rolls) {
        let (flight, source) = row.source.split_once(", ").expect("its flight and its source");
        let head = format!("{flight} | {source} | strips | roll ");
        // The first line shares its line with the test's name.
        let line =
            reported.lines().find_map(|l| l.split_once(&head)).unwrap_or_else(|| panic!("no {head}")).1;
        let printed = line.split_once(" ft ").expect("a roll in ft").0;
        assert_eq!(format!("{:.0}", r.roll_ft), printed, "{}", row.source);
    }
}

/// Gate GF5's p*: each parameter at its estimate plus 0.3 of the way to its upper bound.
fn known(bounds: &[Bounded; 2]) -> [f64; 2] {
    bounds.map(|b| b.estimate + 0.3 * (b.high - b.estimate))
}

/// What a fit goes by, beside the rolls' model.
struct Inputs<'a> {
    title: &'a str,
    commit: &'a str,
    air_sha256: &'a str,
    bounds: &'a [Bounded; 2],
    observed: &'a [f64],
    prior_weight: f64,
}

/// One fit from the start to its observations, on the rolls as `at` gives them: the answer, its
/// rolls, the report and the parameter file.
fn fitted_run(
    inputs: &Inputs,
    at: impl Fn(&[f64]) -> Result<Vec<Rolled>, String>,
) -> Result<(Fitted, Vec<Rolled>, String, String), String> {
    let Inputs { title, commit, air_sha256, bounds, observed, prior_weight } = *inputs;
    let from = start(bounds);
    let first = at(&from).map_err(|e| format!("the start: {e}"))?;
    let fitted = optimizer::fit(&STEPPED, bounds, &from, prior_weight, |p| {
        at(p).map(|rolls| residuals(observed, &rolls))
    })?;
    let end = at(&fitted.p).map_err(|e| format!("the answer: {e}"))?;
    let report = Report { title, bounds, observed, start: &first, end: &end, fitted: &fitted };
    let text = report.text().map_err(|e| e.to_string())?;
    let file = parameter_file(commit, title, air_sha256, bounds, &fitted.p);
    Ok((fitted, end, text, file))
}

fn known_answer(threads: usize) -> (Fitted, Vec<Rolled>, String, String) {
    let air = air::estimates();
    let bounds = parameters(&air);
    let at = |p: &[f64]| predict(Overlay::new(&air, p), threads);
    let rolls: Vec<Rolled> = at(&known(&bounds)).expect("p* rolls");
    let observed: Vec<f64> = rolls.iter().map(|r| r.roll_ft).collect();
    let inputs = Inputs {
        title: "GF5: the observations are the model's own at p*, the prior's weight 0",
        commit: "this run's commit",
        air_sha256: "the estimates, no file",
        bounds: &bounds,
        observed: &observed,
        prior_weight: 0.0,
    };
    fitted_run(&inputs, at).expect("the fit runs")
}

/// Gates GF4, GF5 and GF7. The known answer found twice, the second time on one thread: the same
/// bytes; each parameter within 2% of its bound's width of p* and each residual under 0.05; every
/// iterate inside its bounds, and the airplane held at every take-off's release (a row that isn't
/// is an error, so no evaluation the fit accepted has one).
#[test]
#[ignore = "gates GF4, GF5 and GF7: m7-calibration-fit.md; by hand, in release"]
fn gf4_gf5_gf7_the_ground_fit_finds_a_known_answer_twice() {
    let bounds = parameters(&air::estimates());
    let ((fitted, end, text, file), again) = std::thread::scope(|scope| {
        let one = scope.spawn(|| known_answer(1));
        let first = known_answer(optimizer::threads());
        (first, one.join().expect("the second run"))
    });
    println!("{text}\n{file}");
    let mut failed = vec![];
    println!("GF5: name | p* | found | the difference, % of its bound's width");
    for (j, (b, want)) in bounds.iter().zip(known(&bounds)).enumerate() {
        let off = 100.0 * (fitted.p[j] - want) / (b.high - b.low);
        println!("{} | {want:.6} | {:.6} | {off:+.4}", NAMES[j], fitted.p[j]);
        let found = off.abs() <= 2.0;
        if !found {
            failed.push(format!("GF5: {} is off by {off:+.3}% of its bound's width", NAMES[j]));
        }
    }
    for (row, r) in rows().iter().zip(&fitted.residuals) {
        let small = r.abs() <= 0.05;
        if !small {
            failed.push(format!("GF5: {}: residual {r:+.3e}", row.source));
        }
    }
    let inside = |p: &[f64]| p.iter().zip(&bounds).all(|(x, b)| (b.low..=b.high).contains(x));
    let out = fitted.iterates.iter().filter(|i| !inside(&i.p)).count();
    let failures = fitted.iterates.iter().filter(|i| i.phi.is_none()).count();
    let fastest = end.iter().filter_map(|r| r.release_mps).fold(0.0, f64::max);
    println!(
        "GF7: {} iterates, {out} outside a bound, {failures} with a row that failed; {fastest:.1e} m/s at \
         the answer's fastest release",
        fitted.iterates.len()
    );
    if out > 0 || failures > 0 {
        failed.push(format!("GF7: {out} iterates outside a bound, {failures} with a failed row"));
    }
    let same = (&fitted, &end, &text, &file) == (&again.0, &again.1, &again.2, &again.3);
    println!("GF4: the second run, on one thread, gives the same bytes: {same}");
    if !same {
        failed.push("GF4: the second run differs".into());
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Gate GF6: at the estimates, the Jacobian at each step and at half of it agree to 10%, relative,
/// in every entry over 1% of its column's largest.
#[test]
#[ignore = "gate GF6: m7-calibration-fit.md; by hand, in release"]
fn gf6_the_derivatives_are_smooth_enough() {
    let air = air::estimates();
    let (bounds, rows) = (parameters(&air), rows());
    let observed: Vec<f64> = rows.iter().map(|r| r.observed_ft).collect();
    let mut value = |p: &[f64]| {
        predict(Overlay::new(&air, p), optimizer::threads()).map(|rolls| residuals(&observed, &rolls))
    };
    let [whole, half] = [1.0, 0.5]
        .map(|scale| jacobian(&STEPPED, &bounds, &start(&bounds), scale, &mut value).expect("it rolls"));
    let mut failed = vec![];
    println!("name | row | at the step | at half of it | the difference, %");
    for (name, (a, b)) in NAMES.iter().zip(whole.iter().zip(&half)) {
        let largest = a.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        for (row, (x, y)) in rows.iter().zip(a.iter().zip(b)) {
            let off = 100.0 * (x - y).abs() / x.abs();
            let compared = x.abs() > 0.01 * largest;
            let note = if compared { "" } else { " (not compared)" };
            println!("{name} | {} | {x:.6e} | {y:.6e} | {off:.2}{note}", row.source);
            let close = off <= 10.0;
            if compared && !close {
                failed.push(format!("{name}, {}: {off:.2}%", row.source));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// The overlay sets the asphalt's rolling resistance, both main wheels' brakes on both of the
/// taxi's aircraft, and the strips' own overlay, and nothing else.
#[test]
fn the_overlay_sets_its_own_fields() {
    let taxi = check_7_taxi(false);
    let mut values = air::estimates();
    values[A6] = 1.1;
    let overlay = Overlay::new(&values, &[0.03, 300.0]);
    let laid = overlay.put(taxi.clone(), &neutral_controls()).unwrap();
    let slippery = Overlay { friction: Some(0.5), ..overlay };
    let slippery = slippery.put(taxi.clone(), &neutral_controls()).unwrap();
    let mut want = taxi;
    let asphalt = want.profile.surfaces.iter_mut().find(|s| s.material == GroundMaterial::Asphalt).unwrap();
    asphalt.rolling_resistance_coefficient = 0.03;
    for aircraft in [&mut want.aircraft, &mut want.smooth] {
        aircraft.gear[1].brake_torque = 300.0;
        aircraft.gear[2].brake_torque = 300.0;
    }
    assert_eq!(json(&laid.profile), json(&want.profile));
    assert_eq!(json(&laid.aircraft), json(&want.aircraft));
    assert_eq!(json(&laid.smooth), json(&want.smooth));
    let Air::Strips(harness) = &laid.air else { panic!("on the strips") };
    assert_eq!(json(&harness.a), json(&want.smooth));
    assert_eq!(harness.propeller, [1.1, 1.0]);
    // A friction of its own changes that alone.
    let asphalt = want.profile.surfaces.iter_mut().find(|s| s.material == GroundMaterial::Asphalt).unwrap();
    asphalt.static_friction_override = Some(0.5);
    assert_eq!(json(&slippery.profile), json(&want.profile));
    assert_eq!(json(&slippery.aircraft), json(&laid.aircraft));
}

/// Compared by its text.
fn json(x: &impl serde::Serialize) -> String {
    serde_json::to_string(x).expect("it serializes")
}

/// Brakes under the propeller's pull don't hold the airplane, and the row fails by name. Brakes past
/// what the pavement holds slide the main tires, and the flight counts it; the trainer's don't reach
/// it. On version 2 the nose wheel is down first in this script, so the brakes are on before the mains
/// touch: SC3's counts (docs/design/m7-calibration-ground-fit-run.md), a tire locked from its touchdown
/// and the trainer's own brakes.
#[test]
fn the_flights_report_brakes_that_do_not_hold_and_tires_that_slide() {
    let rows = rows();
    let flights: [(usize, f64, Wear); 5] = [
        (0, 120.0, worn),
        (5, 3000.0, version_1),
        (5, 230.0, version_1),
        (5, 3000.0, version_2),
        (5, 230.0, version_2),
    ];
    let [weak, strong, own, locked, second] = std::thread::scope(|scope| {
        flights
            .map(|(row, brake_nm, wear)| {
                let overlay = Overlay { brake_nm, wear, ..Overlay::at_the_estimates() };
                let row = &rows[row];
                scope.spawn(move || roll(row, overlay))
            })
            .map(|flight| flight.join().expect("a flight"))
    });
    let weak = weak.expect_err("120 N m can't hold full throttle");
    assert!(weak.starts_with("the brakes didn't hold it: "), "{weak}");
    let (strong, own) = (strong.expect("it lands"), own.expect("it lands"));
    eprintln!("sliding substeps: {} at 3,000 N m, {} at 230", strong.slides.substeps, own.slides.substeps);
    assert!(strong.slides.substeps > 100 && strong.slides.largest_normal_n > 1000.0, "{strong:?}");
    assert!(own.slides.substeps < strong.slides.substeps / 10, "{own:?}");
    let counts = |r: Result<Rolled, String>| {
        let slides = r.expect("it lands").slides;
        [slides.before, slides.substeps]
    };
    assert_eq!([counts(locked), counts(second)], [[2989, 0], [13, 192]]);
}

/// SC2: in every substep of a landing, a main tire at its sliding limit is in exactly one of its two
/// counts, the one before it has rolled freely or the one after. Counted here from the limits alone.
#[test]
fn sc2_every_sliding_substep_is_in_one_count() {
    for brake_nm in [230.0, 3000.0] {
        let overlay = Overlay { brake_nm, ..Overlay::at_the_estimates() };
        let mut run = landing_start(Field::default(), On::Overlay(overlay)).expect("the start");
        run.substeps = Some(vec![]);
        let slides = fly_landing(&mut run).expect("it lands").slides;
        let all = run.substeps.take().expect("the substeps");
        // Whether each main is loaded, and whether it's at its limit.
        let state = |i: usize| -> Vec<(bool, bool)> {
            let of = |(d, l): &(Diagnostics, [WheelLimit; 3])| {
                let (n, along, across) = (l[i].normal_impulse_ns, d.impulses[3 * i], d.impulses[3 * i + 1]);
                let held = (along * along + across * across).sqrt() < 0.999_999_999 * l[i].kinetic_mu * n;
                (n > 0.0, n > 0.0 && !held)
            };
            all.iter().map(of).collect()
        };
        let mains = [state(1), state(2)];
        let rolls = mains.each_ref().map(|m| m.iter().position(|s| *s == (true, false)).unwrap_or(m.len()));
        for (k, (m, rolls)) in mains.iter().zip(rolls).enumerate() {
            let at_it = |s: &[(bool, bool)]| s.iter().filter(|s| s.1).count();
            assert_eq!(slides.mains[k], [at_it(&m[..rolls]), at_it(&m[rolls..])], "{brake_nm} N m, main {k}");
            assert_eq!(slides.mains[k].iter().sum::<usize>(), at_it(m), "{brake_nm} N m, main {k}");
        }
        let either = |after: bool| {
            let at = |t: usize| (0..2).any(|k| mains[k][t].1 && (t >= rolls[k]) == after);
            (0..all.len()).filter(|t| at(*t)).count()
        };
        assert_eq!([slides.before, slides.substeps], [either(false), either(true)], "{brake_nm} N m");
        assert!(slides.before > 0, "{brake_nm} N m: a spin-up at least");
    }
}

/// The amendment's table and its two changes to the algorithm. G2's lower bound carries the thrust's
/// factor, and a start under it is brought to it.
#[test]
fn the_start_is_inside_the_bounds() {
    let mut air = air::estimates();
    let table = parameters(&air).map(|b| [b.estimate, b.low, b.high, b.sigma]);
    assert_eq!(table, [[0.018, 0.009, 0.035, 0.008], [230.0, 195.0, 400.0, 60.0]]);
    assert_eq!((STEPPED.step, STEPPED.smallest_decrease), (0.1, 1e-4));
    assert_eq!(start(&parameters(&air)), [0.018, 230.0]);
    air[A6] = 1.2;
    let bounds = parameters(&air);
    assert_eq!((bounds[1].low, start(&bounds)), (195.0 * 1.2, [0.018, 195.0 * 1.2]));
}

/// The 11 rows in order, with the policy's tolerances.
#[test]
fn the_rows_are_the_note_s() {
    let rows = rows();
    let observed: Vec<f64> = rows.iter().map(|r| r.observed_ft).collect();
    assert_eq!(observed, [960.0, 860.0, 1070.0, 1235.0, 1440.0, 575.0, 545.0, 625.0, 655.0, 735.0, 840.0]);
    let u: Vec<String> = rows.iter().map(|r| format!("{:.2}", r.u(r.observed_ft))).collect();
    assert_eq!((&u[0][..], &u[4][..], &u[5][..], &u[10][..]), ("96.00", "144.00", "86.25", "126.00"));
    assert!(rows[..5].iter().all(|r| r.over_50ft_ft.is_some() && r.source.starts_with("take-off, ")));
    assert!(rows[5..].iter().all(|r| r.over_50ft_ft.is_none() && r.source.starts_with("landing, ")));
}

/// A tire counts as sliding only after its spin-up, only loaded, only a main, and once a substep.
#[test]
fn the_slides_are_counted_after_the_spin_up() {
    let limit = |normal| WheelLimit {
        normal_impulse_ns: normal,
        static_mu: 0.8,
        kinetic_mu: 0.5,
        brake_impulse_ns: 0.0,
    };
    // Each wheel's normal and tire impulse.
    let substep = |wheels: [(f64, f64); 3]| {
        let mut impulses = [0.0; 10];
        for (i, (_, tire)) in wheels.iter().enumerate() {
            (impulses[3 * i], impulses[3 * i + 1]) = (0.6 * tire, -0.8 * tire);
        }
        let d =
            Diagnostics { impulses, speeds_mps: [0.0; 10], work_j: 0.0, residual_mps: 0.0, mode_solves: 1 };
        (d, wheels.map(|(normal, _)| limit(normal)))
    };
    let mut slides = Slides::default();
    let count = |slides: &mut Slides, wheels| {
        slides.count(&[substep(wheels)], 0.5);
        slides.substeps
    };
    // The spin-up: both mains slide, and the nose holds, so that it could count from here on. Then
    // the left holds, and the right and the nose slide.
    assert_eq!(count(&mut slides, [(10.0, 1.0), (10.0, 5.0), (10.0, 5.0)]), 0);
    assert_eq!(count(&mut slides, [(10.0, 5.0), (10.0, 4.9), (10.0, 5.0)]), 0);
    // The left slides again, then both do, and then only the nose, or a wheel with no load.
    assert_eq!(count(&mut slides, [(0.0, 0.0), (12.0, 6.0), (10.0, 4.0)]), 1);
    assert_eq!(count(&mut slides, [(0.0, 0.0), (10.0, 5.0), (14.0, 7.5)]), 2);
    assert_eq!(count(&mut slides, [(99.0, 60.0), (10.0, 1.0), (0.0, 0.0)]), 2);
    assert_eq!(slides.largest_normal_n, 28.0);
    // Before they had rolled: both in the first substep, and the right in the next two. The nose never.
    assert_eq!((slides.before, slides.before_normal_n), (2, 20.0));
    assert_eq!(slides.mains, [[1, 2], [2, 1]]);
}

/// SC1 (docs/design/m7-calibration-ground-fit-run.md): the slides that the report counts on each row at
/// the estimates, to the bit, to compare across a change of the counter. Without the handbook's distances.
#[test]
#[ignore = "gate SC1's counts on the 11 rows: by hand, in release"]
fn sc1_the_slides_on_every_row() {
    for (row, r) in rows().iter().zip(each_roll(Overlay::at_the_estimates(), optimizer::threads())) {
        let r = r.expect("it rolls");
        let Slides { substeps, largest_normal_n, .. } = r.slides;
        println!(
            "SC1 | {} | rolls {:016x} | {substeps} substeps | {largest_normal_n:?} N, {:016x}",
            row.source,
            r.roll_ft.to_bits(),
            largest_normal_n.to_bits()
        );
    }
}

/// Each line of the report has its own numbers in its own columns.
#[test]
fn the_report_s_columns_are_what_they_say() {
    let bounds = parameters(&air::estimates());
    let rows = rows();
    let observed: Vec<f64> = rows.iter().map(|r| r.observed_ft).collect();
    let off = |by: f64| -> Vec<Rolled> {
        rows.iter()
            .enumerate()
            .map(|(i, r)| Rolled {
                roll_ft: r.observed_ft + (by + 0.1 * i as f64) * r.u(r.observed_ft),
                over_50ft_ft: r.over_50ft_ft.map(|o| o + 100.0 * by),
                release_mps: r.over_50ft_ft.map(|_| 1e-6),
                slides: Slides {
                    substeps: i,
                    largest_normal_n: 100.0 * i as f64,
                    before: 7,
                    before_normal_n: 7.0,
                    ..Slides::default()
                },
            })
            .collect()
    };
    let (first, end) = (off(2.0), off(-3.0));
    let mut fitted = optimizer::fit(&STEPPED, &bounds, &start(&bounds), 1.0, |p| {
        Ok(vec![100.0 * (p[0] - 0.02), 0.01 * (p[1] - 250.0)])
    })
    .expect("a fit");
    fitted.residuals = residuals(&observed, &end);
    let report = Report {
        title: "a test",
        bounds: &bounds,
        observed: &observed,
        start: &first,
        end: &end,
        fitted: &fitted,
    };
    let text = report.text().expect("the report");
    let table = |head: &str, n: usize| -> Vec<Vec<String>> {
        let lines = text.lines().skip_while(|l| !l.starts_with(head)).skip(1).take(n);
        lines.map(|l| l.split(" | ").map(str::to_owned).collect()).collect()
    };
    for (i, cells) in table("rows, ft: ", 11).iter().enumerate() {
        let (row, o, by) = (&rows[i], observed[i], 0.1 * i as f64);
        let want = [
            row.source.clone(),
            format!("{o:.4}"),
            format!("{:.4}", row.u(o)),
            format!("{:.4}", first[i].roll_ft),
            format!("{:.4}", end[i].roll_ft),
            format!("{:+.4}", 2.0 + by),
            format!("{:+.3e}", residuals(&observed, &end)[i]),
        ];
        assert_eq!(cells[..], want, "row {i}");
    }
    let over = table("reported, not fitted", 6);
    assert_eq!(over[0][1..], ["1630", "1830.0", "1330.0"]);
    assert_eq!((over[4].len(), over[5].len()), (4, 1), "five take-offs, then the blank line");
    let at_the_end = table("at the end: ", 11);
    assert_eq!(at_the_end[4][1..], ["1.0e-6", "4", "400.0"]);
    assert_eq!(at_the_end[10][1..], ["-", "10", "1000.0"]);
    for (j, cells) in table("parameters: ", 2).iter().enumerate() {
        assert_eq!((&cells[0][..], &cells[1]), (NAMES[j], &format!("{}", bounds[j].estimate)));
        assert_eq!(cells[2], format!("{:.8}", fitted.p[j]));
        assert_ne!(fitted.p[j], bounds[j].estimate);
    }
    let file = parameter_file("c", "r", "abc", &bounds, &fitted.p);
    let file: serde_json::Value = serde_json::from_str(&file).unwrap();
    assert_eq!(file["air_file_sha256"], "abc");
    assert_eq!(file["parameters"][1]["value"], fitted.p[1]);
    assert_eq!(file["parameters"][1]["low"], 195.0);
}

/// Check M3 of the warning's amendment (m7-calibration-fit.md): the 11 rolls at GF5's p* on F5's
/// p* air, whose A4 moves the margin. The digest is the same with the margin held at the profile's.
#[test]
#[ignore = "check M3: m7-calibration-fit.md, the warning's margin; by hand, in release"]
fn m3_the_rolls_beside_the_warning_s_margin() {
    use sha2::{Digest, Sha256};
    let air = air::known();
    let overlay = Overlay::new(&air, &known(&parameters(&air)));
    let mut hash = Sha256::new();
    for r in predict(overlay, optimizer::threads()).expect("p* rolls") {
        hash.update(r.roll_ft.to_bits().to_le_bytes());
    }
    println!("M3, ground: {} rolls; {:x}", rows().len(), hash.finalize());
}
