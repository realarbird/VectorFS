//! The strips' second profile revision (docs/design/m7-strip-profile-revision-2.md): its tables,
//! written out here from the note and not from the profile, and its gates R1 to R8.
use vfs_core::flight_model::{LiftingSurfaceDefinition, StripAerodynamicsDefinition, StripControl};
use vfs_core::math::DEG;

use super::flight::Harness;
use super::gate_w::item_1_on;
use super::profile;
use super::validation::checked_definition;
use crate::aircraft::trainer;
use crate::error::SimError;

/// Change 1: (α, °; c, per radian), and its point, at 13.7% of the mean chord and the datum's height.
pub(super) const SIDE_FORCE: [[f64; 2]; 3] = [[0.0, 0.27], [8.0, 0.30], [16.0, 0.39]];
/// Change 2: (α, °; n, per radian).
pub(super) const YAW: [[f64; 2]; 4] = [[4.0, -0.030], [8.0, -0.022], [12.0, -0.013], [16.0, 0.0]];
/// Change 3: (α, °; the multiplier).
pub(super) const FIN_FADE: [[f64; 2]; 7] =
    [[0.0, 1.0], [4.0, 0.90], [8.0, 0.75], [12.0, 0.57], [16.0, 0.38], [18.0, 0.36], [25.0, 1.0]];
/// Change 4: (the deflection, °; with the lift; against it), the ailerons' and rudder's, then the
/// elevator's.
pub(super) const AILERONS_AND_RUDDER: [[f64; 3]; 6] = [
    [0.0, 0.0, 0.0],
    [5.0, 0.14, -0.16],
    [10.0, 0.25, -0.35],
    [15.0, 0.32, -0.51],
    [20.0, 0.47, -0.67],
    [25.0, 0.52, -0.76],
];
pub(super) const ELEVATOR: [[f64; 3]; 6] = [
    [0.0, 0.0, 0.0],
    [5.0, 0.08, -0.18],
    [10.0, 0.21, -0.37],
    [15.0, 0.25, -0.55],
    [20.0, 0.36, -0.76],
    [25.0, 0.45, -0.82],
];
/// The mean chord of the tunnel's moments (run 143's), m, and its point there.
const MEAN_CHORD_M: f64 = 1.514;
pub(super) const SIDE_POINT: [f64; 3] = [0.12 + (0.25 - 0.137) * MEAN_CHORD_M, 0.0, 0.0];

fn in_radians<const N: usize>(rows: &[[f64; N]]) -> Vec<[f64; N]> {
    rows.iter()
        .map(|row| {
            let mut row = *row;
            row[0] *= DEG;
            row
        })
        .collect()
}

/// `d` with the note's four tables, whatever it has.
pub(super) fn with_the_tables(d: &StripAerodynamicsDefinition) -> StripAerodynamicsDefinition {
    let mut d = without_them(d);
    d.body.side_force_per_rad = in_radians(&SIDE_FORCE);
    d.body.side_force_point_m = Some(SIDE_POINT);
    d.body.yaw_per_rad = in_radians(&YAW);
    d.interference.fin_sideslip_fade = in_radians(&FIN_FADE);
    for c in d.surfaces.iter_mut().flat_map(|s| &mut s.controls) {
        c.lift_limit_change = match c.control {
            StripControl::Aileron | StripControl::Rudder => in_radians(&AILERONS_AND_RUDDER),
            StripControl::Elevator => in_radians(&ELEVATOR),
            StripControl::Flaps | StripControl::Trim => vec![],
        };
    }
    d
}

/// `d` with none of the four.
pub(super) fn without_them(d: &StripAerodynamicsDefinition) -> StripAerodynamicsDefinition {
    let mut d = d.clone();
    d.body.side_force_per_rad.clear();
    d.body.side_force_point_m = None;
    d.body.yaw_per_rad.clear();
    d.interference.fin_sideslip_fade.clear();
    d.surfaces.iter_mut().flat_map(|s| &mut s.controls).for_each(|c| c.lift_limit_change.clear());
    d
}

fn profile_with(
    edit: fn(&StripAerodynamicsDefinition) -> StripAerodynamicsDefinition,
) -> StripAerodynamicsDefinition {
    edit(&profile::strip_profile().0)
}

/// The harness on the trainer with the four left out, and with them.
fn harness(edit: fn(&StripAerodynamicsDefinition) -> StripAerodynamicsDefinition) -> Harness {
    Harness::new(trainer(), profile_with(edit)).expect("the harness builds")
}

// ---- R1: left out is today's. ----

/// Gate W's item 1 before the revision, on the profile of 24 December (gate_w.rs's history).
const BEFORE_SHA256: &str = "0f0a85304ea0b9a567e177d7f9e7bc9db1b6d6631249d8f08311a401fada5f4a";

#[test]
fn revision_2_r1_left_out_is_the_evaluator_before_it() {
    let (digests, failures) = item_1_on(&harness(without_them));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    for (thrust, digest) in digests {
        assert_eq!(digest, BEFORE_SHA256, "thrust {thrust}");
    }
}

// ---- R3: each new check is caught by a mutation. ----

type Edit = Box<dyn Fn(&mut StripAerodynamicsDefinition)>;

/// Each case edits the profile with the tables, and must be refused with exactly `message`.
fn refused(message: &'static str, cases: Vec<(&str, Edit)>) {
    let good = profile_with(with_the_tables);
    checked_definition(&trainer(), &good).expect("the note's tables are accepted");
    for (label, edit) in cases {
        let mut d = good.clone();
        edit(&mut d);
        match checked_definition(&trainer(), &d) {
            Err(SimError::InvalidInput(m)) if m == message => {}
            other => panic!("{label}: {other:?}, not {message:?}"),
        }
    }
}

/// Edits one control's table wherever it is, so a mirrored pair still agrees.
fn limit(control: StripControl, f: fn(&mut Vec<[f64; 3]>)) -> Edit {
    Box::new(move |d| {
        let all = d.surfaces.iter_mut().flat_map(|s: &mut LiftingSurfaceDefinition| &mut s.controls);
        all.filter(|c| c.control == control).for_each(|c| f(&mut c.lift_limit_change));
    })
}

#[test]
fn revision_2_r3_c10_a_lift_limit_s_change() {
    use StripControl::{Aileron, Elevator, Flaps, Rudder, Trim};
    let some = |t: &mut Vec<[f64; 3]>| *t = vec![[0.0; 3], [1.0, 0.1, -0.1]];
    refused(
        "strip definition C10: a lift limit's change is invalid",
        vec![
            ("the flaps have one", limit(Flaps, some)),
            ("a trim has one", limit(Trim, some)),
            ("not increasing", limit(Elevator, |t| t.swap(1, 2))),
            (
                "it starts past 0°",
                limit(Rudder, |t| {
                    t.remove(0);
                }),
            ),
            ("it starts from a change with the lift", limit(Aileron, |t| t[0][1] = 0.01)),
            ("it starts from a change against it", limit(Aileron, |t| t[0][2] = -0.01)),
            (
                "it stops short of the travel",
                limit(Elevator, |t| {
                    t.pop();
                }),
            ),
            ("less lift with the lift", limit(Rudder, |t| t[1][1] = -0.01)),
            ("over 2 with the lift", limit(Rudder, |t| t[1][1] = 2.01)),
            ("more lift against the lift", limit(Elevator, |t| t[1][2] = 0.01)),
            ("no lift left", limit(Elevator, |t| t[5][2] = -1.25)),
        ],
    );
}

#[test]
fn revision_2_r3_r8_the_body_in_a_sideslip() {
    refused(
        "strip definition R8: the body's side force or yaw is invalid",
        vec![
            ("the side force not increasing", Box::new(|d| d.body.side_force_per_rad.swap(0, 1))),
            ("the side force past 90°", Box::new(|d| d.body.side_force_per_rad[2][0] = 1.6)),
            ("the side force below 0", Box::new(|d| d.body.side_force_per_rad[1][1] = -0.01)),
            ("the side force over 2", Box::new(|d| d.body.side_force_per_rad[1][1] = 2.01)),
            ("the side force without its point", Box::new(|d| d.body.side_force_point_m = None)),
            ("the point without its side force", Box::new(|d| d.body.side_force_per_rad.clear())),
            ("the yaw not increasing", Box::new(|d| d.body.yaw_per_rad.swap(0, 1))),
            ("the yaw past −90°", Box::new(|d| d.body.yaw_per_rad[0][0] = -1.6)),
            ("the yaw over 0.5", Box::new(|d| d.body.yaw_per_rad[1][1] = 0.51)),
            ("the yaw under −0.5", Box::new(|d| d.body.yaw_per_rad[1][1] = -0.51)),
        ],
    );
}

#[test]
fn revision_2_r3_r9_the_fin_s_fade() {
    refused(
        "strip definition R9: the fin's sideslip fade is invalid",
        vec![
            ("not increasing", Box::new(|d| d.interference.fin_sideslip_fade.swap(2, 3))),
            ("past 90°", Box::new(|d| d.interference.fin_sideslip_fade[6][0] = 1.6)),
            ("below 0", Box::new(|d| d.interference.fin_sideslip_fade[4][1] = -0.01)),
            ("over 1.5", Box::new(|d| d.interference.fin_sideslip_fade[4][1] = 1.51)),
        ],
    );
}
