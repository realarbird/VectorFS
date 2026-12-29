//! M7 slice 4's ground fit (docs/design/m7-calibration-fit.md, "The ground fit's amendment", and
//! docs/design/m7-low-speed-thrust.md): the three parameters, the overlay that puts them and the air
//! fit's on a taxi, the 11 rows, the report and the parameter file, and gates GF3 to GF7 and LT4.
//! Gate GF2 is with R5. Test-only.
//!
//! The real fit waits for the frozen air file. Nothing here changes the ground profile or the
//! trainer's definition: the overlay sets a taxi's own copies.
use std::fmt::Write;

use vfs_core::flight_model::{GroundMaterial, PropellerFactorsDefinition};

use super::*;
use crate::strips::fit::{
    self as air, Values,
    optimizer::{self, Bounded, Fitted, Method, jacobian, singular_values},
};
use crate::strips::revision2::before_it;

mod held_out;
mod real;

/// The amendment's table and the standing thrust's row: G1, G2 and G4.
const NAMES: [&str; 3] = [
    "G1 rolling resistance, dry pavement",
    "G2 brake torque per main wheel, N m",
    "G4 the standing propeller's thrust, times ours",
];

/// What the fit moves in G2's place: G2 over [`least_brake`].
const MARGIN: &str = "H the brakes' hold, times what full throttle needs";

/// The torque per main wheel, N m, that holds full throttle at the coldest row, for each unit of the
/// thrust's factors: 195.6 at most as flown on the frozen air, at G4's lower bound (run 38 of
/// docs/design/m7-calibration-ground-fit-run.md), and 0.7% over it.
const HOLDS_NM: f64 = 197.0;

/// The least brake torque that G2 may have, N m: it holds the propeller's thrust at the coldest row,
/// with the air fit's thrust factor and a G4 of `standing`.
fn least_brake(air: &Values, standing: f64) -> f64 {
    HOLDS_NM * air[A6] * standing
}

/// The parameters' estimates, bounds and σ, where G4 is `standing`: G2's lower bound goes with it.
fn parameters(air: &Values, standing: f64) -> [Bounded; 3] {
    [
        Bounded { estimate: 0.018, low: 0.009, high: 0.035, sigma: 0.008 },
        Bounded { estimate: 230.0, low: least_brake(air, standing), high: 400.0, sigma: 60.0 },
        Bounded { estimate: 1.55, low: 1.2, high: 1.9, sigma: 0.15 },
    ]
}

/// What the fit moves: G1, H and G4. Each is clamped by itself, so the brakes hold at every point. H
/// has no prior of its own, and G2's is a row beside the rolls' ([`fitted_run`]).
fn moved() -> [Bounded; 3] {
    let [g1, _, g4] = parameters(&air::estimates(), 1.0);
    [g1, Bounded { estimate: 1.0, low: 1.0, high: 2.2, sigma: f64::INFINITY }, g4]
}

/// G1, G2 and G4 at a point that the fit moves.
fn named(air: &Values, q: &[f64]) -> [f64; 3] {
    [q[0], least_brake(air, q[2]) * q[1], q[2]]
}

/// A6, the propeller's thrust, in the air fit's values.
const A6: usize = 5;

/// A roll moves in steps: a rotation and a lift-off are each decided at a whole tick. So the
/// derivatives are taken over a tenth of the bound, and a decrease a tick could make ends the fit.
const STEPPED: Method = Method { step: 0.1, smallest_decrease: 1e-4 };

/// The fastest the airplane may move as its brakes are released, m/s: past it they didn't hold.
const HELD_MPS: f64 = 0.01;

/// The start, in what the fit moves: each estimate, G2's brought inside its bound.
fn start(air: &Values) -> [f64; 3] {
    let [g1, g2, g4] = parameters(air, 1.0).map(|b| b.estimate);
    [g1, moved()[1].clamped(g2 / least_brake(air, g4)), g4]
}

/// The air fit's parameters and the ground's, for a taxi.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Overlay {
    air: Values,
    rolling: f64,
    brake_nm: f64,
    standing: f64,
    /// The asphalt's dry friction, where it isn't the ground's own: the real run's check of it.
    friction: Option<f64>,
    /// Without the second profile revision's four tables, for gate GF3: its recorded run is older.
    before_revision_2: bool,
    /// Its wheels: the strips' own, or the version that a test names.
    pub(super) wear: Wear,
}

impl Overlay {
    fn new(air: &Values, p: &[f64]) -> Self {
        let (rolling, brake_nm, standing) = (p[0], p[1], p[2]);
        Self { air: *air, rolling, brake_nm, standing, friction: None, before_revision_2: false, wear: worn }
    }

    /// The amendment's own two estimates, with the propeller's thrust as it is.
    pub(super) fn at_the_estimates() -> Self {
        let air = air::estimates();
        let [g1, g2, _] = parameters(&air, 1.0).map(|b| b.estimate);
        Self::new(&air, &[g1, g2, 1.0])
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
        harness.propeller.standing_thrust_factor = self.standing;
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
    /// G1's, G2's and G4's, at the answer's G4.
    bounds: &'a [Bounded; 3],
    observed: &'a [f64],
    start: &'a [Rolled],
    end: &'a [Rolled],
    /// In G1, G2 and G4.
    fitted: &'a Fitted,
    /// H at each iterate.
    margins: &'a [f64],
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
        let h = moved()[1];
        let (first, last) = (self.margins[0], f.p[1] / self.bounds[1].low);
        let at = if last == h.low || last == h.high { " (at its bound)" } else { "" };
        writeln!(w, "{MARGIN} | {first} | {last:.8}{at} | {} to {} | G2's", h.low, h.high)?;

        writeln!(w, "\nthe scaled Jacobian's singular values, each with its combination")?;
        for (value, along) in singular_values(&f.jacobian, self.bounds) {
            writeln!(w, "{value:.4e}: {:+.3} G1 {:+.3} G2 {:+.3} G4", along[0], along[1], along[2])?;
        }

        writeln!(w, "\ntrials: phi | lambda | accepted | the parameters | H")?;
        for (i, h) in f.iterates.iter().zip(self.margins) {
            let phi = i.phi.map_or("a row failed".to_owned(), |v| format!("{v:.9e}"));
            let [g1, g2, g4] = [i.p[0], i.p[1], i.p[2]];
            writeln!(w, "{phi} | {:.0e} | {} | {g1:.8} {g2:.6} {g4:.8} | {h:.8}", i.lambda, i.accepted)?;
        }
        Ok(out)
    }
}

/// The ground's parameter file: the air file it was fitted over by its SHA-256, each value with its
/// estimate, bound and σ, and what takes the rolling resistance and the standing thrust.
fn parameter_file(commit: &str, run: &str, air_sha256: &str, bounds: &[Bounded; 3], p: &[f64]) -> String {
    let h = moved()[1];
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
        "holding_margin": {
            "name": MARGIN, "value": p[1] / bounds[1].low, "low": h.low, "high": h.high,
        },
        "rolling_resistance_on": ["asphalt", "concrete"],
        "standing_thrust_on": "the thrust under V/nD 0.42, times 1 + (G4 - 1)(1 - J/0.42)^1.1",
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

/// Gate LT4's two known answers, as the fit moves them. In both G1 and G4 are 0.3 of the way from
/// their estimates to a bound, the same way, so that one lengthens the take-offs and the other shortens
/// them: up, with the brakes a fifth over what they need, and down, with H at its bound.
fn known() -> [[f64; 3]; 2] {
    let [g1, _, g4] = moved();
    let up = |b: Bounded| b.estimate + 0.3 * (b.high - b.estimate);
    let down = |b: Bounded| b.estimate + 0.3 * (b.low - b.estimate);
    [[up(g1), 1.2, up(g4)], [down(g1), 1.0, down(g4)]]
}

/// What a fit goes by, beside the rolls' model.
struct Inputs<'a> {
    title: &'a str,
    commit: &'a str,
    air_sha256: &'a str,
    air: &'a Values,
    observed: &'a [f64],
    prior_weight: f64,
}

/// One fit from the start to its observations.
#[derive(Debug, PartialEq)]
struct Answer {
    /// As the fit moved it: G1, H and G4, with G2's prior its last row.
    moved: Fitted,
    /// The same in G1, G2 and G4, the rolls its only rows.
    fitted: Fitted,
    /// The answer's rolls.
    end: Vec<Rolled>,
    report: String,
    file: String,
}

/// A fit of G1, H and G4 told in G1, G2 and G4: the prior's row is G2's prior again, and the
/// derivatives are each parameter's with the other two held.
fn told(air: &Values, moved: &Fitted) -> Fitted {
    let (margin, standing) = (moved.p[1], moved.p[2]);
    let (rolls, prior) = moved.residuals.split_at(moved.residuals.len() - 1);
    let column = |j: usize| &moved.jacobian[j][..rolls.len()];
    let brake = column(1).iter().map(|h| h / least_brake(air, standing)).collect();
    let thrust = column(2).iter().zip(column(1)).map(|(g4, h)| g4 - h * margin / standing).collect();
    let iterates =
        moved.iterates.iter().map(|i| optimizer::Iterate { p: named(air, &i.p).to_vec(), ..i.clone() });
    Fitted {
        p: named(air, &moved.p).to_vec(),
        residuals: rolls.to_vec(),
        jacobian: vec![column(0).to_vec(), brake, thrust],
        data: rolls.iter().fold(0.0, |s, r| s + r * r),
        prior: vec![moved.prior[0], prior[0] * prior[0], moved.prior[2]],
        stop: moved.stop.clone(),
        iterates: iterates.collect(),
    }
}

/// One fit from the start to its observations, on the rolls as `at` gives them for G1, G2 and G4.
fn fitted_run(inputs: &Inputs, at: impl Fn(&[f64]) -> Result<Vec<Rolled>, String>) -> Result<Answer, String> {
    let Inputs { title, commit, air_sha256, air, observed, prior_weight } = *inputs;
    let brake = parameters(air, 1.0)[1];
    let from = start(air);
    let first = at(&named(air, &from)).map_err(|e| format!("the start: {e}"))?;
    let moved = optimizer::fit(&STEPPED, &moved(), &from, prior_weight, |q| {
        let p = named(air, q);
        let mut r = residuals(observed, &at(&p)?);
        r.push(prior_weight.sqrt() * (p[1] - brake.estimate) / brake.sigma);
        Ok(r)
    })?;
    let fitted = told(air, &moved);
    let bounds = parameters(air, fitted.p[2]);
    let end = at(&fitted.p).map_err(|e| format!("the answer: {e}"))?;
    let margins: Vec<f64> = moved.iterates.iter().map(|i| i.p[1]).collect();
    let report = Report {
        title,
        bounds: &bounds,
        observed,
        start: &first,
        end: &end,
        fitted: &fitted,
        margins: &margins,
    };
    let report = report.text().map_err(|e| e.to_string())?;
    let file = parameter_file(commit, title, air_sha256, &bounds, &fitted.p);
    Ok(Answer { moved, fitted, end, report, file })
}

fn known_answer(q: &[f64; 3], threads: usize) -> Answer {
    let air = air::estimates();
    let at = |p: &[f64]| predict(Overlay::new(&air, p), threads);
    let rolls: Vec<Rolled> = at(&named(&air, q)).expect("p* rolls");
    let observed: Vec<f64> = rolls.iter().map(|r| r.roll_ft).collect();
    let inputs = Inputs {
        title: "GF5: the observations are the model's own at p*, the prior's weight 0",
        commit: "this run's commit",
        air_sha256: "the estimates, no file",
        air: &air,
        observed: &observed,
        prior_weight: 0.0,
    };
    fitted_run(&inputs, at).expect("the fit runs")
}

/// Gates GF4, GF5 and GF7, on each of LT4's known answers. It's found twice, the second time on one
/// thread: the same bytes; each number that the fit moves within 2% of its bound's width of p* and each
/// residual under 0.05; every iterate inside its bounds, and the airplane held at every take-off's
/// release (a row that isn't is an error, so no evaluation the fit accepted has one).
#[test]
#[ignore = "gates GF4, GF5 and GF7, on LT4's first answer: m7-low-speed-thrust.md; by hand, in release"]
fn gf4_gf5_gf7_the_ground_fit_finds_a_known_answer_twice() {
    a_known_answer_is_found_twice(&known()[0]);
}

#[test]
#[ignore = "gates GF4, GF5 and GF7, on LT4's second answer: m7-low-speed-thrust.md; by hand, in release"]
fn gf4_gf5_gf7_and_one_with_the_brakes_at_their_least() {
    a_known_answer_is_found_twice(&known()[1]);
}

fn a_known_answer_is_found_twice(known: &[f64; 3]) {
    let bounds = moved();
    let (first, again) = std::thread::scope(|scope| {
        let one = scope.spawn(|| known_answer(known, 1));
        let first = known_answer(known, optimizer::threads());
        (first, one.join().expect("the second run"))
    });
    let Answer { moved: fitted, end, report, file, .. } = &first;
    println!("{report}\n{file}");
    let mut failed = vec![];
    println!("GF5: name | p* | found | the difference, % of its bound's width");
    for (j, (b, want)) in bounds.iter().zip(known).enumerate() {
        let (name, off) = ([NAMES[0], MARGIN, NAMES[2]][j], 100.0 * (fitted.p[j] - want) / (b.high - b.low));
        println!("{name} | {want:.6} | {:.6} | {off:+.4}", fitted.p[j]);
        let found = off.abs() <= 2.0;
        if !found {
            failed.push(format!("GF5: {name} is off by {off:+.3}% of its bound's width"));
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
    let same = first == again;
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
    let rows = rows();
    let observed: Vec<f64> = rows.iter().map(|r| r.observed_ft).collect();
    let mut value = |q: &[f64]| {
        let overlay = Overlay::new(&air, &named(&air, q));
        predict(overlay, optimizer::threads()).map(|rolls| residuals(&observed, &rolls))
    };
    let [whole, half] = [1.0, 0.5]
        .map(|scale| jacobian(&STEPPED, &moved(), &start(&air), scale, &mut value).expect("it rolls"));
    let mut failed = vec![];
    println!("name | row | at the step | at half of it | the difference, %");
    for (name, (a, b)) in [NAMES[0], MARGIN, NAMES[2]].iter().zip(whole.iter().zip(&half)) {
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
    let overlay = Overlay::new(&values, &[0.03, 300.0, 1.4]);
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
    let PropellerFactorsDefinition { thrust_factor, power_factor, standing_thrust_factor } =
        harness.propeller;
    assert_eq!([thrust_factor, power_factor, standing_thrust_factor], [1.1, 1.0, 1.4]);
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

/// The amendment's table with the standing thrust's row, and its two changes to the algorithm. G2's
/// lower bound carries both of the thrust's factors, and a start under it is brought to it.
#[test]
fn the_start_is_inside_the_bounds() {
    let mut air = air::estimates();
    let table = |b: Bounded| [b.estimate, b.low, b.high, b.sigma];
    let want = [[0.018, 0.009, 0.035, 0.008], [230.0, 197.0, 400.0, 60.0], [1.55, 1.2, 1.9, 0.15]];
    assert_eq!(parameters(&air, 1.0).map(table), want);
    assert_eq!(moved().map(table), [want[0], [1.0, 1.0, 2.2, f64::INFINITY], want[2]]);
    assert_eq!((STEPPED.step, STEPPED.smallest_decrease), (0.1, 1e-4));
    assert_eq!(start(&air), [0.018, 1.0, 1.55]);
    assert_eq!(named(&air, &start(&air)), [0.018, 197.0 * 1.55, 1.55]);
    air[A6] = 1.2;
    assert_eq!(parameters(&air, 1.4)[1].low, 197.0 * 1.2 * 1.4);
    // Where the estimate's inside, the start is the estimate.
    air[A6] = 0.7;
    let g2 = named(&air, &start(&air))[1];
    assert!((g2 - 230.0).abs() < 1e-12 && start(&air)[1] > 1.0, "{g2}");
}

/// The fit's numbers told in G1, G2 and G4: a model that's linear in those has its own derivatives and
/// its own prior again, and the same Φ.
#[test]
fn a_fit_in_the_margin_is_told_in_the_brakes_torque() {
    let air = air::known();
    let bounds = parameters(&air, 1.0);
    let slopes = [[30.0, 0.002, -1.0], [10.0, -0.01, 0.0], [-5.0, 0.004, 2.0]];
    let row = |p: &[f64; 3], s: &[f64; 3]| s.iter().zip(p).map(|(s, p)| s * p).sum::<f64>();
    let q = [0.02, 1.1, 1.5];
    let of = |q: &[f64]| -> Result<Vec<f64>, String> {
        let p = named(&air, q);
        let mut r: Vec<f64> = slopes.iter().map(|s| row(&p, s)).collect();
        r.push((p[1] - bounds[1].estimate) / bounds[1].sigma);
        Ok(r)
    };
    // A step small enough that the product of H and G4 is as good as straight.
    let small = Method { step: 1e-5, smallest_decrease: 1e-4 };
    let r = of(&q).unwrap();
    let at = optimizer::Iterate { p: q.to_vec(), phi: Some(7.0), lambda: 1e-3, accepted: true };
    let fit = Fitted {
        p: q.to_vec(),
        jacobian: jacobian(&small, &moved(), &q, 1.0, &mut |q: &[f64]| of(q)).unwrap(),
        data: r.iter().map(|x| x * x).sum(),
        residuals: r,
        prior: vec![0.5, 0.0, 0.25],
        stop: optimizer::Stop::SmallDecrease,
        iterates: vec![at],
    };
    let told = told(&air, &fit);
    let p = named(&air, &q);
    assert_eq!((&told.p[..], &told.iterates[0].p[..], told.residuals.len()), (&p[..], &p[..], 3));
    for (j, column) in told.jacobian.iter().enumerate() {
        for (got, s) in column.iter().zip(&slopes) {
            assert!((got - s[j]).abs() < 1e-6 * (1.0 + s[j].abs()), "{}: {got} for {}", NAMES[j], s[j]);
        }
    }
    let z = (p[1] - 230.0) / 60.0;
    assert_eq!(told.prior, [0.5, z * z, 0.25]);
    let phi = |f: &Fitted| f.data + f.prior.iter().sum::<f64>();
    assert!((phi(&told) - phi(&fit)).abs() < 1e-12 * phi(&fit));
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
    let air = air::estimates();
    let moved = optimizer::fit(&STEPPED, &moved(), &start(&air), 1.0, |q| {
        let p = named(&air, q);
        Ok(vec![100.0 * (p[0] - 0.02), 0.05 * (p[1] - 380.0), 10.0 * (p[2] - 1.5), (p[1] - 230.0) / 60.0])
    })
    .expect("a fit");
    let mut fitted = told(&air, &moved);
    let bounds = parameters(&air, fitted.p[2]);
    let margins: Vec<f64> = moved.iterates.iter().map(|i| i.p[1]).collect();
    fitted.residuals = residuals(&observed, &end);
    let report = Report {
        title: "a test",
        bounds: &bounds,
        observed: &observed,
        start: &first,
        end: &end,
        fitted: &fitted,
        margins: &margins,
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
    let from = named(&air, &start(&air));
    let parameters = table("parameters: ", 4);
    for (j, cells) in parameters[..3].iter().enumerate() {
        assert_eq!((&cells[0][..], &cells[1]), (NAMES[j], &format!("{}", from[j])));
        assert_eq!(cells[2], format!("{:.8}", fitted.p[j]));
        assert_ne!(fitted.p[j], from[j]);
    }
    let margin = fitted.p[1] / (197.0 * fitted.p[2]);
    assert!(margin > 1.0 && (margin - moved.p[1]).abs() < 1e-12, "{margin}");
    assert_eq!(parameters[3][..3], [MARGIN.to_owned(), "1".into(), format!("{margin:.8}")]);
    let trials = table("trials: ", moved.iterates.len());
    let last = trials.last().unwrap();
    let ends = moved.iterates.last().unwrap();
    assert_eq!(last[4], format!("{:.8}", ends.p[1]));
    let file = parameter_file("c", "r", "abc", &bounds, &fitted.p);
    let file: serde_json::Value = serde_json::from_str(&file).unwrap();
    assert_eq!(file["air_file_sha256"], "abc");
    assert_eq!(file["parameters"][1]["value"], fitted.p[1]);
    assert_eq!(file["parameters"][1]["low"], 197.0 * fitted.p[2]);
    assert_eq!(file["parameters"][2]["value"], fitted.p[2]);
    assert_eq!(file["holding_margin"]["value"], margin);
}

/// Check M3 of the warning's amendment (m7-calibration-fit.md): the 11 rolls at GF5's p* on F5's
/// p* air, whose A4 moves the margin. The digest is the same with the margin held at the profile's.
#[test]
#[ignore = "check M3: m7-calibration-fit.md, the warning's margin; by hand, in release"]
fn m3_the_rolls_beside_the_warning_s_margin() {
    use sha2::{Digest, Sha256};
    let air = air::known();
    let overlay = Overlay::new(&air, &named(&air, &known()[0]));
    let mut hash = Sha256::new();
    for r in predict(overlay, optimizer::threads()).expect("p* rolls") {
        hash.update(r.roll_ft.to_bits().to_le_bytes());
    }
    println!("M3, ground: {} rolls; {:x}", rows().len(), hash.finalize());
}
