//! The one evaluation of the held-out rows (docs/design/m7-held-out-evaluation.md): the sealed cells on
//! the two frozen files, each judged by the policy's tolerance. It refuses to start before both files
//! are frozen and the holder has revealed the selection. What flies in the air is
//! `strips::fit::held_out`'s. Test-only.
use std::ffi::OsString;
use std::path::Path;

use super::*;
use crate::strips::calibrated::{AIR, Frozen, GROUND, Ground, pinned, pinned_ground};
use crate::strips::fit::held_out::{Cell, Channel, Inputs, Judged, Revealed, in_the_air, revealed};
use crate::strips::fit::overlaid;
use crate::strips::fit::real::{SELECTION, checked_out, is_hex};
use crate::strips::flight::Harness;

/// What every cell is flown on.
struct Model {
    /// The strips on the frozen air, with the standing thrust, at the handbook's weight. In the air
    /// their wheels change nothing (gate HE1).
    air: Harness,
    ground: Overlay,
}

impl Model {
    fn new(air: &Values, ground: &[f64; 3]) -> Result<Self, String> {
        let mut harness = overlaid(worn(poh_aircraft()), air).map_err(|e| format!("the overlay: {e}"))?;
        harness.propeller.standing_thrust_factor = ground[2];
        Ok(Self { air: harness, ground: Overlay::new(air, ground) })
    }

    /// A cell's prediction, in what it's judged by.
    fn fly(&self, cell: &Cell, inputs: &Inputs) -> Result<f64, String> {
        if !cell.on_the_ground() {
            return in_the_air(&self.air, cell, inputs);
        }
        let field = Field {
            pressure_altitude_ft: cell.altitude_ft,
            temperature_delta: cell.delta,
            weight_lb: cell.weight_lb,
        };
        // Only a take-off has a distance over 50 ft. The values here aren't read.
        let over_50ft_ft = (cell.channel != Channel::LandingRoll).then_some(0.0);
        let rolled =
            roll(&Row { source: cell.line.clone(), field, observed_ft: 0.0, over_50ft_ft }, self.ground)?;
        match cell.channel {
            Channel::TakeOffOver50Ft => rolled.over_50ft_ft.ok_or_else(|| "no distance over 50 ft".into()),
            _ => Ok(rolled.roll_ft),
        }
    }

    /// Every cell judged, in the reveal's order.
    fn judge(&self, Revealed { cells, inputs }: &Revealed, threads: usize) -> Vec<Judged> {
        let flown = optimizer::in_order(cells.len(), threads, |i| self.fly(&cells[i].0, inputs));
        cells.iter().zip(flown).map(|((cell, value), p)| Judged::new(cell.clone(), *value, p)).collect()
    }
}

/// The verdict's text, and how many miss.
fn report(judged: &[Judged]) -> (String, usize) {
    let misses = judged.iter().filter(|j| !j.passes()).count();
    let mut text = format!("{}\n", Judged::HEAD);
    for j in judged {
        text += &(j.text() + "\n");
    }
    text +=
        &format!("{} of {} within their tolerance, {misses} missed\n", judged.len() - misses, judged.len());
    (text, misses)
}

struct Ready {
    air: Frozen,
    ground: Ground,
    revealed: Revealed,
}

/// Section 4: every reason not to start. `reveal` is the file's path from the repository's root, and
/// `read` gives its text.
fn ready(
    air: Result<Frozen, String>,
    ground: impl Fn(&Frozen) -> Result<Ground, String>,
    selection: Option<&str>,
    [commit, reveal]: [Option<OsString>; 2],
    checked_out: impl Fn(&str, &str) -> Result<(), String>,
    read: impl Fn(&str) -> Result<String, String>,
) -> Result<Ready, String> {
    let selection = selection.ok_or("the held-out selection's hash isn't committed (SELECTION)")?;
    let air = air?;
    let ground = ground(&air)?;
    let commit = commit.and_then(|c| c.into_string().ok()).filter(|c| is_hex(c, 40));
    let commit = commit.ok_or("VFS_HELD_OUT_COMMIT isn't a commit's full hash")?;
    let reveal = reveal.and_then(|r| r.into_string().ok()).filter(|r| !r.is_empty());
    let reveal = reveal.ok_or("VFS_HELD_OUT_REVEAL doesn't name the reveal")?;
    checked_out(&commit, &reveal)?;
    let revealed = revealed(&read(&reveal)?, selection)?;
    Ok(Ready { air, ground, revealed })
}

#[test]
#[ignore = "the one evaluation of the held-out rows: m7-held-out-evaluation.md; after the reveal, by hand, in release, once"]
fn the_held_out_evaluation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let said = ["VFS_HELD_OUT_COMMIT", "VFS_HELD_OUT_REVEAL"].map(std::env::var_os);
    let ready = ready(
        pinned(AIR),
        |air| pinned_ground(GROUND, air),
        SELECTION,
        said,
        |commit, reveal| {
            let files: Vec<&str> = AIR.iter().chain(&GROUND).map(|(path, _)| *path).chain([reveal]).collect();
            checked_out(&root, commit, &files)
        },
        |reveal| std::fs::read_to_string(root.join(reveal)).map_err(|e| format!("{reveal}: {e}")),
    )
    .unwrap_or_else(|why| panic!("the evaluation can't start: {why}"));
    println!("{}\n{}", ready.air.record, ready.ground.record);
    let model = Model::new(&ready.air.values, &ready.ground.values).expect("the model");
    let (text, misses) = report(&model.judge(&ready.revealed, optimizer::threads()));
    println!("{text}");
    assert_eq!(misses, 0, "a miss is a finding: nothing is refitted to pass");
}

mod tests {
    use super::super::real::tests::made_up_air;
    use super::*;
    use crate::strips::fit::held_out::candidates;
    use crate::strips::fit::held_out::tests::{made_up, placed, stand_in_speeds};

    /// The ground's estimates over the air's: G1, G2 and G4.
    fn at_the_estimates() -> (Values, [f64; 3]) {
        let air = air::estimates();
        (air, named(&air, &start(&air)))
    }

    /// Gate HE1 on the ground: at the training rows' places the evaluation gives the ground fit's own
    /// rolls, to the bit: four take-offs, each with both distances, and five landings.
    #[test]
    fn he1_the_ground_s_training_rows_are_the_fit_s() {
        let (air, p) = at_the_estimates();
        let own = predict(Overlay::new(&air, &p), optimizer::threads()).expect("they roll");
        let model = Model::new(&air, &p).expect("the model");
        let mut places = vec![];
        for (row, rolled) in rows().iter().zip(own) {
            // The page iii rows aren't in the tables.
            let Some((_, place)) = row.source.split_once(", ") else { unreachable!() };
            let Some((_, at)) = place.split_once(", ") else { panic!("{place}") };
            let Some((ft, celsius)) = at.split_once(" ft, ") else { continue };
            let line = |page: &str, channel: &str| format!("1,{page},2550,{ft},,{celsius},\"{channel}\"");
            if let Some(over) = rolled.over_50ft_ft {
                places.push((line("5-15,5-5", "take-off ground roll, ft"), rolled.roll_ft));
                places.push((line("5-15,5-5", "take-off over 50 ft, ft"), over));
            } else {
                places.push((line("5-24,5-11", "landing ground roll, ft"), rolled.roll_ft));
            }
        }
        assert_eq!(places.len(), 2 * 4 + 5);
        let flown = optimizer::in_order(places.len(), optimizer::threads(), |i| {
            model.fly(&placed(&places[i].0), &Inputs::default()).expect("it flies")
        });
        for ((line, fits), got) in places.iter().zip(flown) {
            assert_eq!(got.to_bits(), fits.to_bits(), "{line}");
        }
    }

    /// A lighter airplane is lighter, is flown at its own figure's speeds, and lifts off slower and in
    /// less runway.
    #[test]
    fn a_lighter_take_off_is_flown_at_its_own_weight_and_speeds() {
        const LIGHTER: [(f64, [f64; 2]); 3] =
            [(2550.0, [51.0, 56.0]), (2400.0, [48.0, 54.0]), (2200.0, [44.0, 50.0])];
        let (air, p) = at_the_estimates();
        let model = Model::new(&air, &p).expect("the model");
        let run =
            |weight_lb| take_off_start(Field { weight_lb, ..Field::default() }, On::Overlay(model.ground), 4);
        let flown = optimizer::in_order(3, optimizer::threads(), |i| {
            let (weight_lb, speeds) = LIGHTER[i];
            let started = run(weight_lb).expect("it starts");
            let mass =
                crate::aerodynamics::mass_properties(&started.taxi.aircraft, started.taxi.legacy.fuel).mass;
            assert!((mass / crate::handbook::POUND - weight_lb).abs() < 1e-6, "{mass} kg at {weight_lb} lb");
            let own = fly_take_off_at(started, speeds).expect("it takes off");
            let place = |channel| placed(&format!("1,5-16,5-5,{weight_lb:.0},0,,15 C,\"{channel}\""));
            let both = ["take-off ground roll, ft", "take-off over 50 ft, ft"]
                .map(|channel| model.fly(&place(channel), &Inputs::default()).expect("it flies"));
            assert_eq!(both.map(f64::to_bits), [own.ground_roll_ft, own.over_50ft_ft].map(f64::to_bits));
            own
        });
        for (a, b) in flown.iter().zip(&flown[1..]) {
            assert!(a.lift_off_kias > b.lift_off_kias && a.at_50ft_kias > b.at_50ft_kias, "{a:?}, {b:?}");
            assert!(a.ground_roll_ft > b.ground_roll_ft && a.over_50ft_ft > b.over_50ft_ft, "{a:?}, {b:?}");
        }
        assert!(
            take_off(Field { weight_lb: 2300.0, ..Field::default() }, On::Overlay(model.ground), 4).is_err()
        );
    }

    /// Gate HE5: each of section 4's reasons refuses the evaluation, and with none it may start.
    #[test]
    fn he5_it_refuses_to_start_early() {
        const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
        let (text, hash) = made_up(|_| ());
        let frozen = || Ok(made_up_air("a run"));
        let ground = |_: &Frozen| Ok(Ground { values: [0.014, 262.0, 1.43], record: "made up".into() });
        let said = || [Some(OsString::from(COMMIT)), Some(OsString::from("a file"))];
        let good = |_: &str, _: &str| Ok(());
        let read = |_: &str| Ok(text.clone());
        let all =
            ready(frozen(), ground, Some(&hash), said(), good, read).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!((all.revealed.cells.len(), all.ground.values[2]), (6, 1.43));
        let refused = |r: Result<Ready, String>, why: &str| {
            let said = r.err().unwrap_or_else(|| panic!("{why}: it would start"));
            assert!(said.contains(why), "{why}: {said}");
        };
        refused(ready(frozen(), ground, None, said(), good, read), "SELECTION");
        refused(ready(pinned(None), ground, Some(&hash), said(), good, read), "no air file");
        let none = |air: &Frozen| pinned_ground(None, air);
        refused(ready(frozen(), none, Some(&hash), said(), good, read), "no ground file");
        let [commit, reveal] = said();
        refused(ready(frozen(), ground, Some(&hash), [None, reveal], good, read), "VFS_HELD_OUT_COMMIT");
        refused(ready(frozen(), ground, Some(&hash), [commit, None], good, read), "VFS_HELD_OUT_REVEAL");
        let short = [Some(OsString::from("0123")), Some(OsString::from("a file"))];
        refused(ready(frozen(), ground, Some(&hash), short, good, read), "VFS_HELD_OUT_COMMIT");
        let dirty = |_: &str, _: &str| Err("not that commit's".to_owned());
        refused(ready(frozen(), ground, Some(&hash), said(), dirty, read), "not that commit's");
        let another = "0".repeat(64);
        refused(ready(frozen(), ground, Some(&another), said(), good, read), "not the sealed");
        refused(ready(frozen(), ground, Some(&hash), said(), good, |_| Err("gone".into())), "gone");
    }

    /// The file that the ground fit writes is the one that the evaluation reads.
    #[test]
    fn the_ground_fit_s_own_file_loads() {
        let (air, p) = at_the_estimates();
        let text = parameter_file("a commit", "a run", "an air file", &parameters(&air, p[2]), &p);
        let pinned = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(text.as_bytes()));
        let read = crate::strips::calibrated::ground(&text, &pinned, "an air file").expect("it loads");
        assert_eq!(read.values.map(f64::to_bits), p.map(f64::to_bits));
    }

    /// The verdict counts a failed flight as a miss, and leaves none out.
    #[test]
    fn every_cell_is_judged() {
        let cell = placed("1,5-24,5-11,2550,0,,10 C,\"landing ground roll, ft\"");
        let judged = |p: Result<f64, String>| Judged::new(cell.clone(), 600.0, p);
        let (text, misses) = report(&[judged(Ok(610.0)), judged(Err("it fell".into())), judged(Ok(900.0))]);
        assert_eq!((misses, text.lines().count()), (2, 5), "{text}");
        assert!(text.ends_with("1 of 3 within their tolerance, 2 missed\n"), "{text}");
    }

    /// Gate HE3: every candidate can be flown, on the estimates with the training edition's climb
    /// speeds. It says how many finish by channel, and prints no prediction.
    #[test]
    #[ignore = "gate HE3: m7-held-out-evaluation.md, all 560 candidates; by hand, in release"]
    fn he3_every_candidate_can_be_flown() {
        let (air, p) = at_the_estimates();
        let model = Model::new(&air, &p).expect("the model");
        let cells = candidates().expect("the list reads");
        // A cruise's published speed isn't known: one that a 172 flies at any of the list's RPM.
        let inputs = Inputs {
            climb_kias: stand_in_speeds(),
            ktas: cells.iter().filter(|c| c.rpm.is_some()).map(|c| (c.index, 105.0)).collect(),
        };
        let flown = optimizer::in_order(cells.len(), optimizer::threads(), |i| {
            model.fly(&cells[i], &inputs).map(f64::is_finite)
        });
        let mut counts = std::collections::BTreeMap::new();
        for (cell, done) in cells.iter().zip(&flown) {
            let (finished, all) = counts.entry(cell.channel).or_insert((0, 0));
            *finished += usize::from(*done == Ok(true));
            *all += 1;
            if *done != Ok(true) {
                println!("HE3: {}: {done:?}", cell.line);
            }
        }
        for (channel, (finished, all)) in &counts {
            println!("HE3: {channel:?}: {finished} of {all} finish");
        }
        assert!(flown.iter().all(|done| *done == Ok(true)), "a cell can't be flown");
    }
}
