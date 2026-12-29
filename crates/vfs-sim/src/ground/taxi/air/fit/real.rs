//! The real ground fit's run (docs/design/m7-calibration-ground-fit-run.md): the 11 rolls' handbook
//! values, the prior's weight 1, over the frozen air file, once. It refuses to start without the air
//! fit's own file, and writes no parameter file if anything about the fit needs a review first.
use std::ffi::OsString;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::*;
use crate::strips::calibrated::{AIR, Frozen, pinned};
use crate::strips::fit::optimizer::cholesky;
use crate::strips::fit::real::{SELECTION, checked_out, findings, is_hex, settle};

/// The pavement's dry friction in the check that no fitted row reads it: the ground's own is 0.8.
const FRICTIONS: [f64; 2] = [0.5, 1.0];

/// The most a roll may move in that check, as a part of its row's u.
const MOVES: f64 = 0.05;

/// What a run that may start goes by.
struct Ready {
    title: String,
    commit: String,
    air: Frozen,
    parameter_file: PathBuf,
}

impl Ready {
    /// The air file's parameters with the ground's `p`, and another dry friction if one is given.
    fn overlay(&self, p: &[f64], friction: Option<f64>) -> Overlay {
        Overlay { friction, ..Overlay::new(&self.air.values, p) }
    }
}

/// The plan's item 1: every reason not to start.
fn ready(
    air: Result<Frozen, String>,
    selection: Option<&str>,
    commit: Option<OsString>,
    file: Option<OsString>,
    checked_out: impl Fn(&str) -> Result<(), String>,
) -> Result<Ready, String> {
    let air = air?;
    let selection = selection.ok_or("the held-out selection's hash isn't committed (SELECTION)")?;
    if !is_hex(selection, 64) || !air.run.contains(selection) {
        return Err(format!("the air file isn't the real air fit's: its run is {:?}", air.run));
    }
    let commit = commit.and_then(|c| c.into_string().ok()).filter(|c| is_hex(c, 40));
    let commit = commit.ok_or("VFS_FIT_COMMIT isn't a commit's full hash")?;
    checked_out(&commit)?;
    let file = file.filter(|f| !f.is_empty()).ok_or("VFS_FIT_FILE doesn't say where the file goes")?;
    let parameter_file = PathBuf::from(file);
    if parameter_file.exists() {
        return Err(format!("it has run: {} is there", parameter_file.display()));
    }
    // Found out now, and not after the fit.
    if !parameter_file.parent().is_some_and(Path::is_dir) {
        return Err(format!("there's no folder for {}", parameter_file.display()));
    }
    let title = format!(
        "the real ground fit: the 11 rolls' handbook values, the prior's weight 1, over the air file {}",
        air.sha256
    );
    Ok(Ready { title, commit, air, parameter_file })
}

/// The fit to the handbook's values, on the rolls as `at` gives them. The report ends with how much
/// of each answer is its prior's.
fn real_fit(ready: &Ready, at: impl Fn(&[f64]) -> Result<Vec<Rolled>, String>) -> Result<Answer, String> {
    let observed: Vec<f64> = rows().iter().map(|r| r.observed_ft).collect();
    let inputs = Inputs {
        title: &ready.title,
        commit: &ready.commit,
        air_sha256: &ready.air.sha256,
        air: &ready.air.values,
        observed: &observed,
        prior_weight: 1.0,
    };
    let mut answer = fitted_run(&inputs, at)?;
    let left = variance_left(&answer.fitted.jacobian, &parameters(&ready.air.values, answer.fitted.p[2]))?;
    let (text, io) = (&mut answer.report, |e: std::fmt::Error| e.to_string());
    writeln!(
        text,
        "\nthe prior's weight: name | the variance after the fit, over the prior's, were no bound met"
    )
    .map_err(io)?;
    for (name, left) in NAMES.iter().zip(left) {
        writeln!(text, "{name} | {left:.4}").map_err(io)?;
    }
    Ok(answer)
}

/// What sends the ground's fit to review. H may end at 1, where the brakes hold full throttle and no
/// more, as the handbook asks; G2 may not end over its own upper bound.
fn found_in(answer: &Answer) -> Vec<String> {
    let mut bounds = moved();
    bounds[1].low = bounds[1].low.next_down();
    let mut found = findings(&answer.moved, &bounds, &[NAMES[0], MARGIN, NAMES[2]], "GF7");
    let (g2, high) = (answer.fitted.p[1], parameters(&air::estimates(), 1.0)[1].high);
    // So written, a NaN isn't under it.
    let under = g2 < high;
    if !under {
        found.push(format!("{} ends at {g2}, not under {high}", NAMES[1]));
    }
    found
}

/// Each parameter's variance after the fit, as a part of its prior's: the diagonal of
/// (JᵀJ + I)⁻¹, J by the parameters in σ's. 1 is all prior and 0 all rows.
fn variance_left(jacobian: &[Vec<f64>], bounds: &[Bounded; 3]) -> Result<[f64; 3], String> {
    let unit = |i: usize, j: usize| if i == j { 1.0 } else { 0.0 };
    let of = |i: usize, j: usize| -> f64 {
        let sum: f64 = jacobian[i].iter().zip(&jacobian[j]).map(|(x, y)| x * y).sum();
        sum * bounds[i].sigma * bounds[j].sigma + unit(i, j)
    };
    let a: Vec<Vec<f64>> = (0..3).map(|i| (0..3).map(|j| of(i, j)).collect()).collect();
    let mut left = [0.0; 3];
    for (j, left) in left.iter_mut().enumerate() {
        let column: Vec<f64> = (0..3).map(|i| unit(i, j)).collect();
        *left = cholesky(&a, &column).ok_or("the rows' derivatives aren't finite")?[j];
    }
    Ok(left)
}

/// The plan's item 4: the answer's rolls again at each friction, by how far each moves in its row's
/// u. The table, and what in it stops the file.
fn friction_check(
    end: &[Rolled],
    at: impl Fn(f64) -> Vec<Result<Rolled, String>>,
) -> Result<(String, Vec<String>), String> {
    let (mut text, mut found) = (String::new(), vec![]);
    let io = |e: std::fmt::Error| e.to_string();
    writeln!(text, "the answer's rolls at another dry friction: friction | source | ft | moved, of its u")
        .map_err(io)?;
    for friction in FRICTIONS {
        let rolls = at(friction);
        assert_eq!((rows().len(), end.len()), (rolls.len(), rolls.len()));
        for ((row, own), roll) in rows().iter().zip(end).zip(rolls) {
            let source = &row.source;
            match roll {
                Ok(roll) => {
                    let moved = (roll.roll_ft - own.roll_ft) / row.u(row.observed_ft);
                    writeln!(text, "{friction} | {source} | {:.4} | {moved:+.4}", roll.roll_ft)
                        .map_err(io)?;
                    // So written, a NaN isn't small.
                    let small = moved.abs() <= MOVES;
                    if !small {
                        found.push(format!(
                            "at a friction of {friction}, {source} moves {moved:+.4} of its u"
                        ));
                    }
                }
                Err(why) => {
                    writeln!(text, "{friction} | {source} | failed").map_err(io)?;
                    found.push(format!("at a friction of {friction}, {why}"));
                }
            }
        }
    }
    Ok((text, found))
}

/// The substeps at the answer in which a main tire slides before it has first rolled freely. The report
/// counts what's after that, and a tire locked from its touchdown is all in here.
fn before_they_rolled(end: &[Rolled]) -> Result<String, std::fmt::Error> {
    let mut text = String::from(
        "at the end, before a main tire has first rolled freely: source | substeps at its sliding limit | the \
     largest normal force on one, N\n",
    );
    for (row, r) in rows().iter().zip(end) {
        writeln!(text, "{} | {} | {:.1}", row.source, r.slides.before, r.slides.before_normal_n)?;
    }
    Ok(text)
}

#[test]
#[ignore = "the real ground fit: m7-calibration-ground-fit-run.md; once the air file is frozen, by hand, in release, once"]
fn the_real_ground_fit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let said = |name: &str| std::env::var_os(name);
    let beside: Vec<&str> = AIR.iter().map(|(path, _)| *path).collect();
    let ready = ready(pinned(AIR), SELECTION, said("VFS_FIT_COMMIT"), said("VFS_FIT_FILE"), |commit| {
        checked_out(&root, commit, &beside)
    })
    .unwrap_or_else(|why| panic!("the real ground fit can't start: {why}"));
    println!("{}", ready.air.record);
    let threads = optimizer::threads();
    let answer = real_fit(&ready, |p| predict(ready.overlay(p, None), threads))
        .unwrap_or_else(|why| panic!("a finding, and nothing to freeze: {why}"));
    let Answer { fitted, end, report, file, .. } = &answer;
    println!("{report}\n{file}");
    println!("the parameter file's SHA-256: {:x}\n", Sha256::digest(file.as_bytes()));
    println!("{}", before_they_rolled(end).expect("the slides' table"));
    let at_friction = |mu| each_roll(ready.overlay(&fitted.p, Some(mu)), threads);
    let (table, by_friction) = friction_check(end, at_friction).expect("the friction's table");
    println!("{table}");
    let mut found = found_in(&answer);
    found.extend(by_friction);
    settle(&found, file, &ready.parameter_file).expect("the parameter file");
    assert!(found.is_empty(), "for review, and no parameter file is written: {found:#?}");
}

/// The rolls that the real fit starts from, on the frozen air, and their derivatives by gate GF6's steps,
/// for the predictions that go before it (docs/design/m7-calibration-ground-fit-run.md, "The rolls on the
/// frozen air"). It fits nothing and writes nothing.
#[test]
#[ignore = "a measurement: the rolls on the frozen air before the fit; by hand, in release"]
fn the_rolls_before_the_fit() {
    let air = pinned(AIR).unwrap_or_else(|why| panic!("no frozen air: {why}"));
    println!("{}\nthe airplane's version: {}", air.record, worn(poh_aircraft()).version);
    let (rows, threads) = (rows(), optimizer::threads());
    let start = start(&air.values);
    let p = named(&air.values, &start);
    println!("the start: {p:?}, as the fit moves it {start:?}; its bounds: {:?}", moved());
    let observed: Vec<f64> = rows.iter().map(|r| r.observed_ft).collect();
    let rolls = predict(Overlay::new(&air.values, &p), threads).expect("it rolls");
    println!("source | observed, ft | rolls, ft | over the handbook, % | of its u | slides | before rolling");
    for (row, r) in rows.iter().zip(&rolls) {
        let (off, slides) = (r.roll_ft - row.observed_ft, &r.slides);
        println!(
            "{} | {} | {:.2} | {:+.2} | {:+.4} | {} | {}",
            row.source,
            row.observed_ft,
            r.roll_ft,
            100.0 * off / row.observed_ft,
            off / row.u(row.observed_ft),
            slides.substeps,
            slides.before
        );
    }
    let mut value = |q: &[f64]| {
        let overlay = Overlay::new(&air.values, &named(&air.values, q));
        predict(overlay, threads).map(|rolls| residuals(&observed, &rolls))
    };
    for scale in [1.0, 0.5] {
        let columns = jacobian(&STEPPED, &moved(), &start, scale, &mut value).expect("it rolls");
        for (name, column) in [NAMES[0], MARGIN, NAMES[2]].iter().zip(&columns) {
            println!("the derivatives at {scale} of the step | {name} | {column:?}");
        }
    }
}

/// Each of `rows`' speed at the brakes' release after its run-up, m/s, at a G4 of `standing` with the
/// brakes at `holds` N m for each unit of the thrust's factors. No take-off is flown.
fn released(air: &Values, rows: &[Row], standing: f64, holds: f64) -> Vec<f64> {
    let brake_nm = holds * air[A6] * standing;
    let overlay = Overlay::new(air, &[0.018, brake_nm, standing]);
    optimizer::in_order(rows.len(), optimizer::threads(), |i| {
        run_up(rows[i].field, On::Overlay(overlay)).map(|run| run.speed_mps()).expect("it runs up")
    })
}

/// Gate HB2 of docs/design/m7-calibration-ground-fit-run.md: with H at 1 the brakes hold every take-off's
/// run-up at each G4 of the fit's range, on the frozen air and on the estimates'.
#[test]
#[ignore = "gate HB2: m7-calibration-ground-fit-run.md; by hand, in release"]
fn hb2_the_least_brakes_hold_over_the_whole_range() {
    let frozen = pinned(AIR).unwrap_or_else(|why| panic!("no frozen air: {why}")).values;
    let rows: Vec<Row> = rows().into_iter().filter(|r| r.over_50ft_ft.is_some()).collect();
    assert_eq!(rows.len(), 5);
    let mut failed = vec![];
    for (name, air) in [("the frozen air", frozen), ("the estimates", air::estimates())] {
        for step in 0..=14 {
            let standing = 1.2 + 0.05 * f64::from(step);
            let speeds = released(&air, &rows, standing, HOLDS_NM);
            let fastest = speeds.iter().copied().fold(0.0, f64::max);
            println!("HB2: {name} | G4 {standing:.2} | {fastest:.1e} m/s at the fastest release");
            if !speeds.iter().all(|v| *v <= HELD_MPS) {
                failed.push(format!("{name}, G4 {standing:.2}: {speeds:.3?}"));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Gate HB3: at the corners of the fit's range every row finishes, on the frozen air. It says only
/// whether each did: no roll is printed, so that nothing of the real fit's rows is seen before it.
#[test]
#[ignore = "gate HB3: m7-calibration-ground-fit-run.md; by hand, in release"]
fn hb3_every_row_flies_at_the_range_s_corners() {
    let air = pinned(AIR).unwrap_or_else(|why| panic!("no frozen air: {why}")).values;
    let [g1, h, g4] = moved().map(|b| [b.low, b.high]);
    let mut failed = vec![];
    for corner in 0..8_usize {
        let q = [g1[corner & 1], h[corner >> 1 & 1], g4[corner >> 2]];
        let p = named(&air, &q);
        let rolls = each_roll(Overlay::new(&air, &p), optimizer::threads());
        let why: Vec<String> = rolls.into_iter().filter_map(Result::err).collect();
        println!("HB3: G1 {}, H {}, G4 {} (G2 {:.1} N m): {} of 11 fail", q[0], q[1], q[2], p[1], why.len());
        failed.extend(why.into_iter().map(|why| format!("at {q:?}: {why}")));
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

pub(super) mod tests {
    use super::super::optimizer::{Iterate, Stop};
    use super::*;
    use crate::strips::calibrated::loaded;
    use crate::strips::fit::report::parameter_file as air_file;
    use std::collections::BTreeSet;

    /// Gate HB1: at H 1 the brakes hold the coldest run-up from one end of G4's range to the other, and
    /// where run 37 stopped. At 195, what the bound was, they don't at its lower end.
    #[test]
    fn hb1_the_least_brakes_hold_the_coldest_run_up() {
        let air = pinned(AIR).expect("the frozen air").values;
        let coldest: Vec<Row> =
            rows().into_iter().filter(|r| r.source == "take-off, Fig. 5-4, 0 ft, 0 C").collect();
        assert_eq!(coldest.len(), 1);
        let at = |standing: f64, holds: f64| released(&air, &coldest, standing, holds)[0];
        let speeds = std::thread::scope(|scope| {
            [(1.2, HOLDS_NM), (1.379, HOLDS_NM), (1.9, HOLDS_NM), (1.2, 195.0)]
                .map(|(standing, holds)| scope.spawn(move || at(standing, holds)))
                .map(|run| run.join().expect("a run-up"))
        });
        assert!(speeds[..3].iter().all(|v| *v <= HELD_MPS), "{speeds:?}");
        assert!(speeds[3] > 10.0 * HELD_MPS, "{speeds:?}");
    }

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    /// An empty folder of this test's own.
    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("vfs-real-ground-fit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a folder");
        path
    }

    /// A made-up air file away from the estimates, as the air fit writes one, through the gates' own
    /// loader.
    pub(in super::super) fn made_up_air(run: &str) -> Frozen {
        let text = air_file(COMMIT, run, &air::known());
        loaded(&text, &format!("{:x}", Sha256::digest(text.as_bytes()))).expect("it loads")
    }

    fn the_fit_s() -> Frozen {
        made_up_air(&format!("the real air fit; the held-out selection's SHA-256 is {HASH}"))
    }

    fn started() -> Ready {
        ready(Ok(the_fit_s()), Some(HASH), Some(COMMIT.into()), Some("/a file".into()), |_| Ok(()))
            .unwrap_or_else(|why| panic!("{why}"))
    }

    /// Check RG1: each thing missing or wrong refuses the run, and with none it may start.
    #[test]
    fn it_refuses_to_start_early() {
        let folder = folder("ready");
        let path = folder.join("ground.json");
        let with = |air, selection: Option<&str>, commit: Option<&str>, file: Option<&Path>| {
            let file = file.map(|f| f.as_os_str().to_owned());
            ready(air, selection, commit.map(OsString::from), file, |_| Ok(()))
        };
        let refused = |r: Result<Ready, String>, why: &str| {
            let said = r.err().unwrap_or_else(|| panic!("it started, without: {why}"));
            assert!(said.contains(why), "{said}");
        };
        let (hash, commit, file) = (Some(HASH), Some(COMMIT), Some(path.as_path()));
        refused(with(pinned(None), hash, commit, file), "no air file is frozen yet");
        let text = air_file(COMMIT, HASH, &air::known());
        refused(with(loaded(&text, HASH), hash, commit, file), "not the pinned");
        let own = air_file(COMMIT, HASH, &air::estimates());
        let own = loaded(&own, &format!("{:x}", Sha256::digest(own.as_bytes())));
        refused(with(own, hash, commit, file), "the file's model is the estimates'");
        refused(with(Ok(the_fit_s()), None, commit, file), "isn't committed");
        refused(with(Ok(made_up_air("a test's")), hash, commit, file), "isn't the real air fit's");
        // Every text holds an empty one, so a selection that isn't a hash names nothing.
        refused(with(Ok(the_fit_s()), Some(""), commit, file), "isn't the real air fit's");
        for bad in [None, Some("HEAD"), Some(&COMMIT[..8])] {
            refused(with(Ok(the_fit_s()), hash, bad, file), "VFS_FIT_COMMIT");
        }
        let other = |c: &str| Err(format!("the code here isn't {c}'s"));
        let elsewhere = ready(Ok(the_fit_s()), hash, Some(COMMIT.into()), Some(path.clone().into()), other);
        refused(elsewhere, "the code here isn't");
        for bad in [None, Some(Path::new(""))] {
            refused(with(Ok(the_fit_s()), hash, commit, bad), "VFS_FIT_FILE");
        }
        refused(with(Ok(the_fit_s()), hash, commit, Some(&folder.join("none/ground.json"))), "no folder");
        let starts = with(Ok(the_fit_s()), hash, commit, file).expect("nothing is missing");
        assert_eq!((&starts.commit[..], &starts.parameter_file), (COMMIT, &path));
        assert_eq!(starts.air.values, air::known());
        assert!(starts.title.contains(&starts.air.sha256));
        std::fs::write(&path, "").unwrap();
        refused(with(Ok(the_fit_s()), hash, commit, file), "it has run");
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A roll that's `by` of its row's u past the handbook's.
    fn rolled(row: &Row, by: f64) -> Rolled {
        Rolled {
            roll_ft: row.observed_ft + by * row.u(row.observed_ft),
            over_50ft_ft: row.over_50ft_ft,
            release_mps: row.over_50ft_ft.map(|_| 0.0),
            slides: Slides::default(),
        }
    }

    /// SC1's other half: the second count is in the real run's own section, each row's in its own line.
    #[test]
    fn the_second_count_is_said_by_row() {
        let rows = rows();
        let slid = |i: usize| Slides { before: 3 + i, before_normal_n: 10.0 * i as f64, ..Slides::default() };
        let end: Vec<Rolled> =
            rows.iter().enumerate().map(|(i, r)| Rolled { slides: slid(i), ..rolled(r, 0.0) }).collect();
        let text = before_they_rolled(&end).unwrap();
        let lines: Vec<&str> = text.lines().skip(1).collect();
        let want: Vec<String> =
            (0..11).map(|i| format!("{} | {} | {}.0", rows[i].source, 3 + i, 10 * i)).collect();
        assert_eq!(lines, want);
    }

    /// Check RG2, the fit's findings: each, alone, is found and leaves no parameter file; without one
    /// the file is written, and never over another.
    #[test]
    fn a_finding_leaves_nothing_to_freeze() {
        let folder = folder("settle");
        let path = folder.join("ground.json");
        let (air, bounds, names) = (air::estimates(), moved(), [NAMES[0], MARGIN, NAMES[2]]);
        let p = vec![0.018, 1.05, 1.3];
        let iterate = |p: &[f64]| Iterate { p: p.to_vec(), phi: Some(1.0), lambda: 1e-3, accepted: true };
        let good = Fitted {
            p: p.clone(),
            residuals: vec![],
            jacobian: vec![],
            data: 1.0,
            prior: vec![0.0; 3],
            stop: Stop::SmallDecrease,
            iterates: vec![iterate(&p)],
        };
        let mut bad = vec![];
        for stop in [Stop::Iterations, Stop::AllHeld] {
            bad.push((Fitted { stop, ..good.clone() }, "it stopped by"));
        }
        for (j, b) in bounds.iter().enumerate() {
            // H at its lower bound isn't one, below; at its upper one G2 is over its own too.
            let ends = if j == 1 { vec![1.99, f64::NAN] } else { vec![b.low, b.high, f64::NAN] };
            for end in ends {
                let mut p = p.clone();
                p[j] = end;
                bad.push((Fitted { p, ..good.clone() }, if end == 1.99 { NAMES[1] } else { names[j] }));
            }
            for past in [b.low - 1e-9, b.high + 1e-9] {
                let mut p = p.clone();
                p[j] = past;
                let iterates = vec![iterate(&good.p), iterate(&p)];
                bad.push((Fitted { iterates, ..good.clone() }, "GF7: 1 of 2 iterates"));
            }
        }
        let findings = |f: &Fitted| {
            let fitted = Fitted { p: named(&air, &f.p).to_vec(), ..f.clone() };
            let (report, file) = (String::new(), String::new());
            found_in(&Answer { moved: f.clone(), fitted, end: vec![], report, file })
        };
        for (f, why) in bad {
            let found = findings(&f);
            settle(&found, "the file", &path).unwrap();
            // A number that isn't one has no G2 either.
            let most = if f.p[1..].iter().any(|x| x.is_nan()) { 2 } else { 1 };
            assert!(found.len() == most && found[0].contains(why), "{why}: {found:?}");
            assert!(!path.exists(), "{why}");
        }
        let upper = findings(&Fitted { p: vec![0.018, 2.2, 1.3], ..good.clone() });
        assert!(upper.len() == 2 && upper[0].contains(MARGIN) && upper[1].contains(NAMES[1]), "{upper:?}");
        for h in [1.05, 1.0] {
            let p = vec![0.018, h, 1.3];
            let iterates = vec![iterate(&p)];
            assert_eq!(findings(&Fitted { p, iterates, ..good.clone() }), Vec::<String>::new());
        }
        settle(&[], "the file", &path).unwrap();
        assert!(settle(&[], "another", &path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "the file");
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Check RG2, the friction's: a row that moves by more than 0.05 of its u either way, or fails to
    /// fly, at either friction, is one finding that names both. At 0.05 less a little there's none.
    #[test]
    fn a_roll_the_friction_moves_is_a_finding() {
        let rows = rows();
        // Away from the handbook, so that a move is from the answer's own roll.
        let end: Vec<Rolled> = rows.iter().map(|r| rolled(r, 0.3)).collect();
        let still = |friction: f64| -> Vec<Result<Rolled, String>> {
            assert!(FRICTIONS.contains(&friction));
            rows.iter().map(|r| Ok(rolled(r, 0.3 + 0.0499))).collect()
        };
        let (text, found) = friction_check(&end, still).unwrap();
        assert_eq!((text.lines().count(), found), (1 + 2 * rows.len(), vec![]));
        assert_eq!(text.lines().filter(|l| l.ends_with(" | +0.0499")).count(), 2 * rows.len());
        for (at, (i, row)) in FRICTIONS.into_iter().flat_map(|f| rows.iter().enumerate().map(move |r| (f, r)))
        {
            for past in [0.0501, -0.0501, f64::NAN] {
                let one = |friction: f64| {
                    let mut rolls = still(friction);
                    if friction == at {
                        rolls[i] = Ok(rolled(row, 0.3 + past));
                    }
                    rolls
                };
                let (_, found) = friction_check(&end, one).unwrap();
                let named = |f: &String| f.contains(&format!("of {at}, {} moves", row.source));
                assert!(found.len() == 1 && named(&found[0]), "{past}: {found:?}");
            }
            let one = |friction: f64| {
                let mut rolls = still(friction);
                if friction == at {
                    rolls[i] = Err(format!("{}: it didn't fly", row.source));
                }
                rolls
            };
            let (text, found) = friction_check(&end, one).unwrap();
            assert_eq!(found, [format!("at a friction of {at}, {}: it didn't fly", row.source)]);
            assert!(text.contains(&format!("{at} | {} | failed", row.source)));
        }
    }

    /// Check RG3: on a made-up model, linear in the parameters, the run fits the handbook's values
    /// with the prior's weight 1. A row's residual is 2z − c, z its parameter's distance from its
    /// estimate in σ's, so n rows and the prior put z at 2cn / (4n + 1) and leave 1 / (4n + 1) of the
    /// prior's variance. c is 1, but 5 for G2, which puts it past what the brakes must hold. The
    /// report and the file say what they came from.
    #[test]
    fn the_real_run_fits_the_handbook_with_its_prior() {
        let ready = started();
        let (rows, bounds) = (rows(), parameters(&air::known(), 1.0));
        let z = |p: &[f64], j: usize| (p[j] - bounds[j].estimate) / bounds[j].sigma;
        let c = [1.0, 5.0, 1.0];
        let made_up = |p: &[f64]| {
            Ok(rows.iter().enumerate().map(|(i, r)| rolled(r, 2.0 * z(p, i % 3) - c[i % 3])).collect())
        };
        let answer = real_fit(&ready, made_up).expect("the fit runs");
        assert_eq!(found_in(&answer), Vec::<String>::new());
        let Answer { fitted, end, report: text, file, .. } = answer;
        assert_eq!(Ok(end), made_up(&fitted.p));
        let last: Vec<&str> = text.lines().rev().take(3).collect();
        for (j, n) in [4.0, 4.0, 3.0].into_iter().enumerate() {
            let (want, got) = (2.0 * c[j] * n / (4.0 * n + 1.0), z(&fitted.p, j));
            assert!((got - want).abs() < 1e-3, "{}: {got} for {want}", NAMES[j]);
            assert_eq!(last[2 - j], format!("{} | {:.4}", NAMES[j], 1.0 / (4.0 * n + 1.0)));
        }
        assert!(text.starts_with(&format!("{}\n", ready.title)));
        let file: serde_json::Value = serde_json::from_str(&file).expect("the parameter file reads");
        assert_eq!((&file["commit"], &file["run"]), (&COMMIT.into(), &ready.title.clone().into()));
        assert_eq!(file["air_file_sha256"], ready.air.sha256);
        assert_eq!(file["parameters"][1]["low"], 197.0 * air::known()[A6] * fitted.p[2]);
        // Of the air it has the file's SHA-256 and none of the nine numbers.
        let keys: Vec<_> = file.as_object().unwrap().keys().map(String::as_str).collect();
        let mut want = ["commit", "run", "air_file_sha256", "parameters", "holding_margin", "held"].to_vec();
        want.extend(["rolling_resistance_on", "standing_thrust_on"]);
        assert_eq!(BTreeSet::from_iter(keys), BTreeSet::from_iter(want));
        let named: Vec<_> = file["parameters"].as_array().unwrap().iter().map(|p| &p["name"]).collect();
        assert_eq!(named, NAMES);
    }

    /// The variance with the first two parameters' columns not square to each other: J, in σ's, is
    /// [[1, 1], [0, 1]] by their rows, so their JᵀJ + I is [[2, 1], [1, 3]]. The third has its own row.
    #[test]
    fn the_prior_s_part_counts_both_parameters_together() {
        let bounds = parameters(&air::estimates(), 1.0);
        let j = [vec![1.0 / 0.008, 0.0, 0.0], vec![1.0 / 60.0, 1.0 / 60.0, 0.0], vec![0.0, 0.0, 2.0 / 0.15]];
        let left = variance_left(&j, &bounds).unwrap();
        for (left, want) in left.iter().zip([0.6, 0.4, 0.2]) {
            assert!((left - want).abs() < 1e-12, "{left} for {want}");
        }
        assert!(variance_left(&[vec![f64::NAN], vec![1.0], vec![1.0]], &bounds).is_err());
    }

    /// The friction reaches the tires: brakes past what the pavement holds take longer to stop the
    /// airplane where it holds less.
    #[test]
    fn a_locked_wheel_s_landing_reads_the_friction() {
        let rows = rows();
        let on = |mu| Overlay { brake_nm: 3000.0, friction: Some(mu), ..Overlay::at_the_estimates() };
        let row = &rows[5];
        let [low, high] =
            optimizer::in_order(2, 2, |i| roll(row, on(FRICTIONS[i])).expect("it lands").roll_ft)
                .try_into()
                .expect("two rolls");
        assert!(low > 1.3 * high, "{low} ft at {}, {high} ft at {}", FRICTIONS[0], FRICTIONS[1]);
    }

    /// Check RG4: the loaded air file's model is the one a taxi rolls on, to the bit, and G2's lower
    /// bound carries its A6.
    #[test]
    fn the_air_file_s_model_reaches_the_taxi() {
        let ready = started();
        let (frozen, p) = (&ready.air, named(&ready.air.values, &start(&ready.air.values)));
        let on = |friction| ready.overlay(&p, friction);
        let taxi = on(None).put(check_7_taxi(false), &neutral_controls()).unwrap();
        let Air::Strips(harness) = &taxi.air else { panic!("on the strips") };
        assert_eq!(json(&harness.d), json(&frozen.harness.d));
        assert_eq!(json(&harness.a.engine_loss), json(&frozen.harness.a.engine_loss));
        let with_g4 = PropellerFactorsDefinition { standing_thrust_factor: 1.55, ..frozen.harness.propeller };
        assert_eq!(harness.propeller, with_g4);
        let own = check_7_taxi(true);
        let Air::Strips(own) = &own.air else { panic!("on the strips") };
        assert_ne!(json(&harness.d), json(&own.d));
        assert_eq!(p[1], 197.0 * air::known()[A6] * 1.55);
        assert_ne!(air::known()[A6], 1.0);
        let slippery = on(Some(0.5)).put(check_7_taxi(false), &neutral_controls()).unwrap();
        let frictions = [&taxi, &slippery].map(|t| {
            let asphalt = t.profile.surfaces.iter().find(|s| s.material == GroundMaterial::Asphalt).unwrap();
            (asphalt.static_friction_override, asphalt.rolling_resistance_coefficient)
        });
        assert_eq!(frictions, [(None, 0.018), (Some(0.5), 0.018)]);
    }
}
