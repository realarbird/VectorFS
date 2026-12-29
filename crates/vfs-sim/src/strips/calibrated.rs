//! Slice 2's gates on the calibrated model (docs/design/m7-calibration-gates-rerun.md): the
//! frozen air file's loader, the reruns by the note's run numbers, and the wiring's checks C2 to
//! C4. Test-only.
//!
//! Each gate is the body its own test runs at the estimates, given another harness. The reruns
//! fail, saying why, if [`AIR`] names no file or one that isn't as pinned.
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::cases::{COUNTS, at_counts, gate_4};
use super::convergence::measure;
use super::evaluate::{Scratch, Settings};
use super::explore_r4::{RPM, at_the_ground, input as parked_input, parked};
use super::fit::report::parameter_file;
use super::fit::{Values, estimates, known, overlaid};
use super::flight::Harness;
use super::gate_h::the_harness;
use super::geometry::prepare;
use super::legacy::Legacy;
use super::{
    fade, gate_b, gate_e_profile, gate_h, gate_u, gate_v, gate_w, gate4, gate5, gate6, gate7r1, profile_runs,
    spin_entries, tap,
};
use crate::aircraft::{trainer, trainer_m7_ground};

/// The frozen air file, from the repository's root, and its SHA-256: run 30's, the real air fit
/// (docs/design/m7-calibration-fit.md).
pub(crate) const AIR: Option<(&str, &str)> = Some((
    "docs/design/m7-calibration-runs/30-the-real-air-fit-air.json",
    "b1cf0da423aefffcd519dc5a44d57237e258703614344b682dd8ca21f5c95288",
));

/// The frozen ground file and its SHA-256: run 40's answer (docs/design/m7-calibration-ground-fit-run.md).
pub(crate) const GROUND: Option<(&str, &str)> = Some((
    "docs/design/m7-calibration-runs/40-the-real-ground-fit-again-ground.json",
    "4e997f539e614a7706385f11bac301be33006d7fa244adf4ddab04ddd0709871",
));

/// Gate W item 1's digest on the calibrated model, once run 1 has recorded it.
const GATE_W_ITEM_1_SHA256: Option<&str> = None;

/// The parameters as the file names them, in order (fit.rs, `NAMES`).
const NAMES: [&str; 9] = [
    "A1 wing profile drag",
    "A2 tail and fin profile drag",
    "A3 body drag area, m2",
    "A4 wing cl_max",
    "A5 flaps cl_max increment",
    "A6 propeller thrust",
    "A7 propeller power",
    "A8 induction exponent",
    "A9 pumping fraction",
];

/// The file, as fit/report.rs's `parameter_file` writes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    commit: String,
    run: String,
    #[serde(rename = "drag")]
    _drag: String,
    parameters: Vec<Parameter>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Parameter {
    name: String,
    value: f64,
    estimate: f64,
    low: f64,
    high: f64,
    #[serde(rename = "sigma")]
    _sigma: f64,
}

fn read(text: &str) -> Result<(File, Values), String> {
    let file: File = serde_json::from_str(text).map_err(|e| format!("the file doesn't read: {e}"))?;
    let names: Vec<&str> = file.parameters.iter().map(|p| p.name.as_str()).collect();
    if names != NAMES {
        return Err(format!("the file's parameters are {names:?}, not A1 to A9 in order"));
    }
    for (p, estimate) in file.parameters.iter().zip(estimates()) {
        if p.estimate.to_bits() != estimate.to_bits() {
            return Err(format!("{}: the file's estimate {} isn't the fit's {estimate}", p.name, p.estimate));
        }
        if !(p.low <= p.value && p.value <= p.high) {
            return Err(format!("{}: {} is outside [{}, {}]", p.name, p.value, p.low, p.high));
        }
    }
    let values = std::array::from_fn(|i| file.parameters[i].value);
    Ok((file, values))
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The model's digest: the strip definition, the aircraft and the propeller's factors, as JSON. The
/// standing thrust's isn't the air file's to set, and it's left out at 1, as it is in a definition.
fn model_digest(h: &Harness) -> String {
    let p = h.propeller;
    let mut factors = vec![p.thrust_factor, p.power_factor];
    factors.extend((p.standing_thrust_factor != 1.0).then_some(p.standing_thrust_factor));
    sha256(&serde_json::to_vec(&(&h.d, &h.a, factors)).expect("the model encodes"))
}

/// The harness a file's text gives, if its SHA-256 is `pinned` and it isn't the estimates'
/// model, with a line for a run's record.
fn load(text: &str, pinned: &str) -> Result<(Harness, String), String> {
    loaded(text, pinned).map(|f| (f.harness, f.record))
}

/// A frozen air file, read, and the model it gives.
pub(crate) struct Frozen {
    pub(crate) harness: Harness,
    pub(crate) values: Values,
    /// The file's `run`: what made it.
    pub(crate) run: String,
    pub(crate) sha256: String,
    pub(crate) record: String,
}

/// [`load`], with what the file itself says.
pub(crate) fn loaded(text: &str, pinned: &str) -> Result<Frozen, String> {
    let found = sha256(text.as_bytes());
    if found != pinned {
        return Err(format!("the file's SHA-256 is {found}, not the pinned {pinned}"));
    }
    let (file, values) = read(text)?;
    let h = overlaid(trainer(), &values).map_err(|e| format!("the overlay: {e}"))?;
    let digest = model_digest(&h);
    if digest == model_digest(&the_harness()) {
        return Err("the file's model is the estimates'".into());
    }
    let record = format!(
        "calibrated: file {found} (commit {}, run {}); model {digest}; A1 to A9 {values:?}",
        file.commit, file.run
    );
    Ok(Frozen { harness: h, values, run: file.run, sha256: found, record })
}

/// The file `pin` names, from the repository's root.
pub(crate) fn pinned(pin: Option<(&str, &str)>) -> Result<Frozen, String> {
    let (path, pinned) = pin.ok_or("no air file is frozen yet (AIR)")?;
    let full = format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&full).map_err(|e| format!("{full}: {e}"))?;
    loaded(&text, pinned)
}

/// The ground's parameters as its file names them, in order: G1, G2 and G4.
const GROUND_NAMES: [&str; 3] = [
    "G1 rolling resistance, dry pavement",
    "G2 brake torque per main wheel, N m",
    "G4 the standing propeller's thrust, times ours",
];

/// The ground's file, as the ground fit's `parameter_file` writes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroundFile {
    commit: String,
    run: String,
    air_file_sha256: String,
    parameters: Vec<Parameter>,
    #[serde(rename = "holding_margin")]
    _holding_margin: serde_json::Value,
    #[serde(rename = "rolling_resistance_on")]
    _rolling_resistance_on: Vec<String>,
    #[serde(rename = "standing_thrust_on")]
    _standing_thrust_on: String,
    #[serde(rename = "held")]
    _held: String,
}

/// A frozen ground file, read.
#[derive(Debug)]
pub(crate) struct Ground {
    /// G1, G2 and G4.
    pub(crate) values: [f64; 3],
    pub(crate) record: String,
}

/// A ground file's text, if its SHA-256 is `pinned` and it was fitted over the air file `air`, by its
/// SHA-256.
pub(crate) fn ground(text: &str, pinned: &str, air: &str) -> Result<Ground, String> {
    let found = sha256(text.as_bytes());
    if found != pinned {
        return Err(format!("the ground file's SHA-256 is {found}, not the pinned {pinned}"));
    }
    let file: GroundFile =
        serde_json::from_str(text).map_err(|e| format!("the ground file doesn't read: {e}"))?;
    if file.air_file_sha256 != air {
        return Err(format!("the ground file is over the air file {}, not {air}", file.air_file_sha256));
    }
    let names: Vec<&str> = file.parameters.iter().map(|p| p.name.as_str()).collect();
    if names != GROUND_NAMES {
        return Err(format!("the ground file's parameters are {names:?}, not G1, G2 and G4"));
    }
    if let Some(p) = file.parameters.iter().find(|p| !(p.low <= p.value && p.value <= p.high)) {
        return Err(format!("{}: {} is outside [{}, {}]", p.name, p.value, p.low, p.high));
    }
    let values = std::array::from_fn(|i| file.parameters[i].value);
    let record = format!(
        "the ground: file {found} (commit {}, run {}); G1, G2 and G4 {values:?}",
        file.commit, file.run
    );
    Ok(Ground { values, record })
}

/// The ground file `pin` names, from the repository's root, over the air file `air`.
pub(crate) fn pinned_ground(pin: Option<(&str, &str)>, air: &Frozen) -> Result<Ground, String> {
    let (path, pinned) = pin.ok_or("no ground file is frozen yet (GROUND)")?;
    let full = format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&full).map_err(|e| format!("{full}: {e}"))?;
    ground(&text, pinned, &air.sha256)
}

fn from_the_repository(pin: Option<(&str, &str)>) -> Result<(Harness, String), String> {
    pinned(pin).map(|f| (f.harness, f.record))
}

/// The calibrated harness, its record printed.
fn frozen() -> Harness {
    let (h, record) = from_the_repository(AIR).unwrap_or_else(|why| panic!("no calibrated model: {why}"));
    println!("{record}");
    h
}

/// The air file's harness with the ground file's standing thrust, both records printed.
fn frozen_on_both() -> Harness {
    let on_both = || {
        let air = pinned(AIR)?;
        let ground = pinned_ground(GROUND, &air)?;
        Ok((air.record.clone() + "\n" + &ground.record, standing(air.harness, &ground)))
    };
    let (record, h) = on_both().unwrap_or_else(|why: String| panic!("no calibrated model: {why}"));
    println!("{record}\nthe model's digest with both: {}", model_digest(&h));
    h
}

/// `h` with the ground file's G4. Its G1 and G2 are the tires' and the brakes'.
fn standing(mut h: Harness, ground: &Ground) -> Harness {
    h.propeller.standing_thrust_factor = ground.values[2];
    h
}

/// Slice gate 4, then its cases that change side against the estimates (section 3), which are
/// reported even if the gate fails.
fn slice_gate_4(h: &Harness) {
    let attached = |h: &Harness| -> Vec<(String, bool)> {
        let mut all = Vec::new();
        for (name, settings) in [("B", Settings::bounded()), ("D at ω 0.2", Settings::damped(0.2))] {
            let prepared = COUNTS.map(|(wing, tail, fin)| {
                prepare(&at_counts(&h.d, wing, tail, fin), h.a.wing_area, h.a.prop_diameter)
                    .expect("the profile prepares")
            });
            for case in gate_4() {
                let at = |p| measure(p, &settings, &case, &mut Scratch::new(p)).attached;
                all.push((format!("{name}, {}", case.name), prepared.iter().all(at)));
            }
        }
        all
    };
    let mut changed = 0;
    for ((case, now), (_, before)) in attached(h).into_iter().zip(attached(&the_harness())) {
        if now != before {
            changed += 1;
            println!("gate 4, {case}: {} now", if now { "attached" } else { "past stall" });
        }
    }
    println!("gate 4: {changed} cases change side against the estimates");
    profile_runs::gate_4_on(h);
}

/// Gate W item 1 as section 3 restates it: every Δu 0.0, and one digest at both thrusts, the
/// recorded one once there is one.
fn gate_w_item_1(h: &Harness) {
    let (digests, failures) = gate_w::item_1_on(h);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(digests.len(), 2);
    assert_eq!(digests[0].1, digests[1].1, "the two thrusts' digests");
    if let Some(recorded) = GATE_W_ITEM_1_SHA256 {
        assert_eq!(digests[0].1, recorded, "the recorded digest");
    }
}

type Gate = fn(&Harness);

/// One of section 6's runs: a test for each gate, and the list of them for C4. The second module has the
/// same gates on both files.
macro_rules! run {
    ($run:ident, $on_both:ident, $why:literal, { $($name:ident => $gate:expr,)+ }) => {
        mod $run {
            use super::*;

            pub(super) const GATES: &[(&str, Gate)] = &[$((stringify!($name), $gate)),+];

            $(#[test]
            #[ignore = $why]
            fn $name() {
                let gate: Gate = $gate;
                gate(&frozen());
            })+
        }

        mod $on_both {
            use super::*;

            $(#[test]
            #[ignore = "a calibrated run on both files: once the ground file is frozen, by hand, in release, once"]
            fn $name() {
                let gate: Gate = $gate;
                gate(&frozen_on_both());
            })+
        }
    };
}

run!(run_1, both_1, "the calibrated model's run 1: once the air file is frozen, by hand, in release, once", {
    slice_gate_3 => profile_runs::gate_3_on,
    slice_gate_4_and_its_changes => slice_gate_4,
    the_warning_s_margin => gate4::warning_margin_on,
    gate_5_item_1 => gate5::item_1_on,
    gate_5_item_2 => gate5::item_2_on,
    gate_5_item_3 => gate5::item_3_on,
    gate_5_item_4 => gate5::item_4_on,
    gate_5_item_5 => gate5::item_5_on,
    gate_5_item_6 => gate5::item_6_on,
    gate_e_items_1_and_2 => gate_e_profile::items_1_and_2_on,
    gate_e_item_3 => gate_e_profile::item_3_on,
    gate_e_items_4_6_and_7 => profile_runs::gate_e_4_6_7_on,
    flaps_f1_to_f3 => profile_runs::flaps_on,
    gate_h_items_2_and_3 => gate_h::items_2_and_3_on,
    gate_h_item_4 => gate_h::item_4_on,
    gate_h_item_5 => gate_h::item_5_on,
    gate_h_item_6 => gate_h::item_6_on,
    gate_h_item_8 => gate_h::item_8_on,
    gate_v_item_1 => gate_v::item_1_on,
    gate_w_item_1 => super::gate_w_item_1,
    gate_w_item_4 => gate_w::item_4_on,
    gate_w_item_5 => gate_w::item_5_on,
    gate_w_item_6 => gate_w::item_6_on,
    gate_u1 => gate_u::u1_on,
});
run!(run_2, both_2, "the calibrated model's run 2: once the air file is frozen, by hand, in release, once", {
    gate_b1_and_b2 => gate_b::b1_and_b2_on,
    gate_b4 => gate_b::b4_on,
});
run!(run_3, both_3, "the calibrated model's run 3: once the air file is frozen, by hand, in release, once", {
    fade_f2 => fade::f2_on,
    fade_f3a => fade::f3a_on,
    fade_f3b => fade::f3b_on,
    fade_f4 => fade::f4_on,
});
run!(run_4, both_4, "the calibrated model's run 4, about 12 minutes: once the air file is frozen, by hand, in release, once", {
    gate_e_item_5 => profile_runs::gate_e_5_on,
});
run!(run_5, both_5, "the calibrated model's run 5: once the air file is frozen, by hand, in release, once", {
    slice_gate_6 => gate6::gate_6_on,
});
run!(run_6, both_6, "the calibrated model's run 6: once the air file is frozen, by hand, in release, once", {
    gate_7_revision_1 => gate7r1::the_strips_on,
});

/// Section 7's 20 entries on the calibrated model: reported, no gate.
#[test]
#[ignore = "the F 172N's 20 spin entries on the calibrated model: once the air file is frozen, by hand, in release, once"]
fn the_f_172n_s_entries() {
    spin_entries::entries_on(&frozen());
}

/// The same on both files.
#[test]
#[ignore = "the F 172N's 20 spin entries on both files: once the ground file is frozen, by hand, in release, once"]
fn the_f_172n_s_entries_on_both() {
    spin_entries::entries_on(&frozen_on_both());
}

// ---- The wiring's checks (section 4). ----

/// A file as `parameter_file` writes one, for `p`.
fn written(p: &Values) -> String {
    // The bounds here aren't the fit's: only the reader's own check of them reads them.
    let parameters: Vec<_> = NAMES
        .iter()
        .zip(estimates())
        .zip(p)
        .map(|((name, e), v)| {
            serde_json::json!({
                "name": name, "value": v, "estimate": e, "low": e - 1.0, "high": e + 1.0, "sigma": 0.1,
            })
        })
        .collect();
    let file = serde_json::json!({
        "commit": "a test's", "run": "none", "drag": "made up", "parameters": parameters,
    });
    serde_json::to_string_pretty(&file).expect("the file") + "\n"
}

/// C2: a file of the estimates gives the trainer's harness, to the bit.
#[test]
fn c2_a_file_of_the_estimates_is_the_trainer_s_harness() {
    let (_, p) = read(&written(&estimates())).expect("the file reads");
    assert_eq!(p.map(f64::to_bits), estimates().map(f64::to_bits));
    let (h, t) = (overlaid(trainer(), &p).expect("the overlay"), the_harness());
    let json = |h: &Harness| serde_json::to_string(&(&h.d, &h.a)).expect("the definitions encode");
    assert_eq!(json(&h), json(&t));
    assert_eq!(h.propeller, t.propeller);
    assert_eq!(model_digest(&h), model_digest(&t));
    let mut other = overlaid(trainer(), &p).expect("the overlay");
    other.propeller.standing_thrust_factor = 1.4;
    assert_ne!(model_digest(&other), model_digest(&t));
    // Gate V's ground trainer has the trainer's engine losses, which its body gives it.
    let losses = |a: &vfs_core::types::AircraftDefinition| serde_json::to_string(&a.engine_loss).unwrap();
    assert_eq!(losses(&trainer_m7_ground()), losses(&trainer()));
    // Values that aren't round read back to the bit too.
    let p = known().map(|x| x * (1.0 + f64::EPSILON));
    let (_, back) = read(&written(&p)).expect("the file reads");
    assert_eq!(back.map(f64::to_bits), p.map(f64::to_bits));
}

/// A file the fit's own writer makes, at values away from the estimates, loads with its digest
/// pinned and gives those values back to the bit.
#[test]
fn the_fit_s_own_file_loads() {
    let p = known().map(|x| x * (1.0 + f64::EPSILON));
    let text = parameter_file("a test's", "none", &p);
    let (h, _) = load(&text, &sha256(text.as_bytes())).expect("the fit's file loads");
    let (_, back) = read(&text).expect("the fit's file reads");
    assert_eq!(back.map(f64::to_bits), p.map(f64::to_bits));
    assert_eq!(model_digest(&h), model_digest(&overlaid(trainer(), &p).expect("the overlay")));
}

/// C3: the reruns refuse a missing pin, another file, and the estimates' own model.
#[test]
fn c3_a_calibrated_run_can_t_fly_the_estimates() {
    let refused = |r: Result<(Harness, String), String>| r.err().expect("refused");
    assert!(refused(from_the_repository(None)).starts_with("no air file is frozen yet"));
    let (one, own) = (written(&known()), written(&estimates()));
    let why = refused(load(&own, &sha256(own.as_bytes())));
    assert_eq!(why, "the file's model is the estimates'");
    assert!(refused(load(&one, &sha256(own.as_bytes()))).starts_with("the file's SHA-256 is"));
    let (h, record) = load(&one, &sha256(one.as_bytes())).expect("a file of its own values loads");
    assert!(record.contains(&model_digest(&h)) && record.contains(&sha256(one.as_bytes())), "{record}");
}

/// The reader refuses a file that isn't the fit's nine parameters in order.
#[test]
fn a_file_that_isn_t_the_fit_s_is_refused() {
    let text = written(&known());
    let bad = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        read(&text.replacen(from, to, 1)).err().expect("refused")
    };
    assert!(bad("A1 wing", "A2 wing").contains("not A1 to A9 in order"));
    assert!(bad("\"estimate\": 0.19", "\"estimate\": 0.2").contains("isn't the fit's"));
    assert!(bad("\"high\": 2.0", "\"high\": 1.0").contains("is outside"));
    assert!(bad("\"sigma\"", "\"spread\"").contains("doesn't read"));
    let mut file: serde_json::Value = serde_json::from_str(&text).unwrap();
    file["parameters"].as_array_mut().unwrap().pop();
    assert!(read(&file.to_string()).err().expect("refused").contains("not A1 to A9 in order"));
}

/// Section 4's first two traps: the static thrust gates 5 and W take is the legacy's to the bit at
/// the estimates, and carries A6 elsewhere.
#[test]
fn the_static_thrust_carries_a6() {
    let legacy = Legacy::new();
    let own = legacy.static_thrust();
    assert_eq!(legacy.static_thrust_of(&the_harness()).to_bits(), own.to_bits());
    let p = known();
    let h = overlaid(trainer(), &p).expect("the overlay");
    let ratio = legacy.static_thrust_of(&h) / own;
    assert!(p[5] != 1.0 && (ratio - p[5]).abs() <= 1e-12, "{ratio} against A6 {}", p[5]);
    // The first trap: U1's parked state takes its thrust through the split too.
    let env = at_the_ground();
    let thrust = |h: &Harness| parked_input(h, &env, &parked(h, &env, 0.0, 0.0, RPM)).thrust_n;
    let ratio = thrust(&h) / thrust(&the_harness());
    assert!((ratio - p[5]).abs() <= 1e-12, "parked: {ratio} against A6 {}", p[5]);
}

/// The ground's reader refuses another file, another air file's, and one that isn't the fit's three
/// parameters in order.
#[test]
fn a_ground_file_that_isn_t_the_fit_s_is_refused() {
    let parameters: Vec<_> = GROUND_NAMES
        .iter()
        .zip([0.014, 262.0, 1.43])
        .map(|(name, v)| {
            serde_json::json!({
                "name": name, "value": v, "estimate": v, "low": 0.5 * v, "high": 2.0 * v, "sigma": 0.1,
            })
        })
        .collect();
    let file = serde_json::json!({
        "commit": "a test's", "run": "none", "air_file_sha256": "the air's", "parameters": parameters,
        "holding_margin": { "value": 1.0 }, "rolling_resistance_on": ["asphalt"],
        "standing_thrust_on": "made up", "held": "made up",
    });
    let read = |file: &serde_json::Value| {
        let text = file.to_string();
        ground(&text, &sha256(text.as_bytes()), "the air's")
    };
    assert_eq!(read(&file).expect("it reads").values, [0.014, 262.0, 1.43]);
    let refused = |why: &str, edit: &dyn Fn(&mut serde_json::Value)| {
        let mut other = file.clone();
        edit(&mut other);
        let said = read(&other).expect_err(why);
        assert!(said.contains(why), "{why}: {said}");
    };
    refused("over the air file another", &|f| f["air_file_sha256"] = "another".into());
    refused("not G1, G2 and G4", &|f| f["parameters"].as_array_mut().unwrap().swap(0, 1));
    refused("not G1, G2 and G4", &|f| drop(f["parameters"].as_array_mut().unwrap().pop()));
    refused("is outside", &|f| f["parameters"][2]["value"] = 5.0.into());
    refused("doesn't read", &|f| f["more"] = 1.into());
    let text = file.to_string();
    assert!(ground(&text, "another", "the air's").expect_err("refused").contains("not the pinned another"));
    let air = pinned(AIR).expect("the frozen air");
    assert!(pinned_ground(None, &air).expect_err("refused").starts_with("no ground file is frozen yet"));
}

/// The frozen ground file is run 40's answer, over the frozen air file, and its G4 is in the harness.
#[test]
fn the_frozen_ground_file_is_the_fit_s() {
    let air = pinned(AIR).expect("the frozen air");
    let ground = pinned_ground(GROUND, &air).expect("the frozen ground");
    assert_eq!(ground.values, [0.013202337336474747, 264.8202279129955, 1.441908017226093]);
    let another = Frozen { sha256: "another".into(), ..air };
    assert!(pinned_ground(GROUND, &another).is_err_and(|why| why.contains("over the air file")));
    assert_eq!(frozen_on_both().propeller.standing_thrust_factor, ground.values[2]);
}

/// Both files' harness is the air file's but for the propeller's standing thrust, and that reaches its
/// digest.
#[test]
fn both_files_are_the_air_s_with_the_standing_thrust() {
    let air = pinned(AIR).expect("the frozen air").harness;
    let (before, factors) = (model_digest(&air), air.propeller);
    let h = standing(air, &Ground { values: [0.014, 262.0, 1.43], record: String::new() });
    assert_eq!(h.propeller.standing_thrust_factor, 1.43);
    assert_eq!(
        [h.propeller.thrust_factor, h.propeller.power_factor],
        [factors.thrust_factor, factors.power_factor]
    );
    assert_ne!(model_digest(&h), before);
    let whole = Harness { propeller: factors, ..h };
    assert_eq!(model_digest(&whole), before);
}

/// The gates no parameter reaches. Gate 5 item 1 reads the lags' targets at one state, α 4° with the
/// flaps up and no thrust: they're the wing's circulation there. A1 to A3 change drag alone, A4
/// starts at 0.6 of cl_max, past it, and A5 needs the flaps.
const UNREACHED: [&str; 1] = ["gate_5_item_1"];

/// [`UNREACHED`]'s gate does read the harness it's given: another lift curve, other numbers.
#[test]
fn gate_5_item_1_reads_the_harness_it_is_given() {
    let mut d = the_harness().d;
    for polar in &mut d.polars {
        polar.cl.iter_mut().for_each(|cl| *cl *= 1.01);
    }
    let other = Harness::new(trainer(), d).expect("the definition prepares");
    let digest = |h: &Harness| tap::tapped(|| gate5::item_1_on(h)).2;
    assert_ne!(digest(&other), digest(&the_harness()));
}

/// The gates that fly, trim or take the propeller's thrust: A6 to A9 alone must reach these, and no
/// others (section 1).
const THROUGH_THE_HARNESS: [&str; 10] = [
    "gate_5_item_2",
    "gate_h_items_2_and_3",
    "gate_h_item_4",
    "gate_h_item_5",
    "gate_h_item_6",
    "gate_h_item_8",
    "gate_w_item_5",
    "gate_u1",
    "slice_gate_6",
    "gate_7_revision_1",
];

/// C4: whether each gate's numbers, by [`tap`], differ between the estimates and two made-up files:
/// F5's point, and the same with A1 to A5 at their estimates. It says only that. A gate may fail
/// on made-up values, so its own output and any panic stay captured: run this without
/// `--nocapture`.
fn c4(runs: &[&[(&str, Gate)]]) {
    let made_up = |p: &Values| {
        let text = written(p);
        load(&text, &sha256(text.as_bytes())).expect("the made-up file loads").0
    };
    let (all, trainer) = (made_up(&known()), the_harness());
    let a6_to_a9 = made_up(&std::array::from_fn(|i| if i < 5 { estimates()[i] } else { known()[i] }));
    let mut out = std::io::stdout();
    let mut wrong = Vec::new();
    for (name, gate) in runs.iter().copied().flatten() {
        let digest = |h: &Harness| {
            let (_, count, sum) = tap::tapped(|| catch_unwind(AssertUnwindSafe(|| gate(h))).is_ok());
            // A gate whose numbers weren't seen at all hasn't shown anything.
            assert!(count > 0, "{name}: nothing was tapped");
            sum
        };
        let base = digest(&trainer);
        for (what, h, expected) in [
            ("A1 to A9", &all, !UNREACHED.contains(name)),
            ("A6 to A9", &a6_to_a9, THROUGH_THE_HARNESS.contains(name)),
        ] {
            let differs = digest(h) != base;
            let line = if differs { "differs" } else { "doesn't" };
            let not = if differs == expected { "" } else { ", NOT AS EXPECTED" };
            writeln!(out, "C4: {name}, {what}: {line}{not}").expect("stdout");
            if differs != expected {
                wrong.push(format!("{name}, {what}: {line}"));
            }
        }
    }
    assert!(wrong.is_empty(), "not as expected: {wrong:#?}");
}

#[test]
#[ignore = "check C4 on runs 1, 2, 3, 5 and 6: by hand, in release, without --nocapture"]
fn c4_the_file_reaches_every_gate() {
    c4(&[run_1::GATES, run_2::GATES, run_3::GATES, run_5::GATES, run_6::GATES]);
}

#[test]
#[ignore = "check C4 on run 4, whose gate takes about 12 minutes a pass: by hand, in release, without --nocapture"]
fn c4_the_file_reaches_gate_e_item_5() {
    c4(&[run_4::GATES]);
}
