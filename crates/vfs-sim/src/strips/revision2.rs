//! The strips' second profile revision (docs/design/m7-strip-profile-revision-2.md): its tables,
//! written out here from the note and not from the profile, and its gates R1 to R8.
use std::collections::BTreeMap;

use vfs_core::flight_model::{LiftingSurfaceDefinition, StripAerodynamicsDefinition, StripControl};
use vfs_core::math::DEG;

use super::checks::{Grid, finiteness, flight_about_body_axes};
use super::evaluate::{Commands, Input, JUMPS, Scratch, Settings, body_in_a_sideslip, evaluate};
use super::explore_r4::{at_the_ground, input as parked_input, parked};
use super::flight::{FlightError, Harness};
use super::gate_b::{b1_and_b2_at_the_stops_on, b1_and_b2_on};
use super::gate_h::KT;
use super::gate_w::item_1_on;
use super::gate3::{gate_3, mirrored};
use super::geometry::{FIN, WING};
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

/// `h` as it flew before the revision: its own airplane, settings and factors, without the four tables.
pub(crate) fn before_it(h: &Harness) -> Result<Harness, FlightError> {
    let mut before = Harness::new(h.a.clone(), without_them(&h.d))?;
    (before.settings, before.propeller) = (h.settings, h.propeller);
    Ok(before)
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

/// The harness on the trainer with the four left out, or with them.
pub(super) fn harness(edit: fn(&StripAerodynamicsDefinition) -> StripAerodynamicsDefinition) -> Harness {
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

// ---- R2: a state's mirror image gives the mirrored forces. The lead's wording, 25 December: no state
// that's within 1e-8 N or N m without the tables goes past it with them, and the body's new terms
// mirror to the bit. ----

#[test]
#[ignore = "the second profile revision's gate R2: by hand, in release, once"]
fn revision_2_r2_the_mirror() {
    const ROUNDING: f64 = 1e-8;
    let (mut failures, mut off_by) = (vec![], vec![]);
    for (what, h) in [("without the tables", harness(without_them)), ("with them", harness(with_the_tables))]
    {
        let (p, s) = (&h.p, Settings::bounded());
        let (mut scratch, mut at_beta) = (Scratch::new(p), BTreeMap::new());
        let (mut whole, mut past, mut terms, mut offs) = (0, 0, 0, vec![]);
        for alpha in (-20..=90).step_by(5).map(f64::from) {
            for beta in [0.0, 4.0, 8.0, 15.0, 22.0, 30.0] {
                for rates in [[0.0; 3], [0.3, -0.05, 0.2], [-0.1, 0.1, 0.4]] {
                    for commands in [
                        Commands::default(),
                        Commands { elevator: 1.0, aileron: 1.0, rudder: 1.0, trim: 0.5, flaps: 0.0 },
                        Commands { elevator: -1.0, aileron: 1.0, rudder: -1.0, trim: 0.0, flaps: 1.0 },
                    ] {
                        let at = flight_about_body_axes(p, alpha * DEG, beta * DEG, 40.0, rates, commands);
                        let other = mirrored(&at);
                        let (a, b) =
                            (evaluate(p, &s, &at, &mut scratch), evaluate(p, &s, &other, &mut scratch));
                        let pairs = [
                            (a.force[0], b.force[0]),
                            (-a.force[1], b.force[1]),
                            (a.force[2], b.force[2]),
                            (-a.moment[0], b.moment[0]),
                            (a.moment[1], b.moment[1]),
                            (-a.moment[2], b.moment[2]),
                        ];
                        // By value, so that 0 and -0 agree.
                        whole += usize::from(pairs.iter().any(|(x, y)| x != y));
                        let off = pairs.iter().map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
                        offs.push(off);
                        if off > ROUNDING {
                            past += 1;
                            *at_beta.entry(beta as i32).or_insert(0) += 1;
                        }
                        let of = |i: &Input| body_in_a_sideslip(p, i.density, i.velocity);
                        let ((push, yaw), (push_m, yaw_m)) = (of(&at), of(&other));
                        terms += usize::from(-push[1] != push_m[1] || -yaw != yaw_m);
                    }
                }
            }
        }
        let largest = offs.iter().copied().fold(0.0, f64::max);
        println!(
            "R2, {what}: {} states; the whole force or moment differs from its mirror in {whole}, by up to \
             {largest:.2e} N or N m; past rounding in {past}, by sideslip {at_beta:?}; the body's new terms \
             in {terms}",
            offs.len()
        );
        // Gate 3's own cases and bound, on the same definition.
        let a = trainer();
        println!("gate 3, {what}: {} past its bound", gate_3(&h.d, a.wing_area, a.prop_diameter).len());
        if what == "with them" && terms > 0 {
            failures.push(format!("{terms} of the new terms aren't mirrored to the bit"));
        }
        off_by.push(offs);
    }
    let [without, with] = &off_by[..] else { unreachable!() };
    let (mut largest, mut new) = ([0.0f64; 2], 0);
    for (&without, &with) in without.iter().zip(with).filter(|(without, _)| **without <= ROUNDING) {
        largest = [largest[0].max(without), largest[1].max(with)];
        new += usize::from(with > ROUNDING);
    }
    println!(
        "R2, the states within {ROUNDING:.0e} without the tables: by up to {:.2e} without them and {:.2e} with \
         them; {new} go past it",
        largest[0], largest[1]
    );
    if new > 0 {
        failures.push(format!("{new} states go past rounding"));
    }
    assert!(failures.is_empty(), "R2 fails: {failures:?}");
}

// ---- The lead's check of change 4, 25 December, fixed before it was run: at every whole degree of
// deflection to the stops, (a) between the two stalls the lift never falls as the angle grows, except
// where the plain section's own does, and (b) at each stall the change is the table's. ----

#[test]
#[ignore = "the second profile revision's check of change 4 between the stalls: by hand, in release, once"]
fn revision_2_the_change_between_the_stalls() {
    let h = harness(with_the_tables);
    let s = super::section::SectionSettings::default();
    let mut failures = vec![];
    for (surface, kind) in
        [(1, StripControl::Elevator), (FIN, StripControl::Rudder), (0, StripControl::Aileron)]
    {
        let system = &h.p.systems[surface];
        let at = system.controls.iter().position(|c| c.kind == kind).expect("the control");
        let stop = system.controls[at].deflection_per_command.abs() / DEG;
        // The strip with the most of the control on it.
        let share = |i: usize| system.strips[i].controls.iter().find(|c| c.0 == at).map_or(0.0, |c| c.1);
        let most = (0..system.strips.len()).max_by(|&a, &b| share(a).total_cmp(&share(b))).unwrap();
        let strip = &system.strips[most];
        let polar = &h.p.polars[strip.polar];
        let zero = polar.alpha_zero_lift;
        println!("{kind:?}: strip {most}, share {:.3}, to {stop:.2}°", share(most));
        let whole = stop.floor() as i32;
        let mut deflections: Vec<f64> = (-whole..=whole).filter(|&d| d != 0).map(f64::from).collect();
        if stop > f64::from(whole) {
            deflections.extend([-stop, stop]);
        }
        for d in deflections {
            let mut commands = Commands::default();
            match kind {
                StripControl::Elevator => commands.elevator = d / stop,
                StripControl::Rudder => commands.rudder = d / stop,
                _ => commands.aileron = d / stop,
            }
            let c = super::solve::control_terms(system, strip, polar, &commands);
            let [low, high] = polar.stalls(&c);
            // (b)
            for (stall, table) in [(low, c.lower), (high, c.upper)] {
                let change = polar.limit_change(stall, &c, &s);
                if (change - table).abs() > 1e-12 {
                    failures.push(format!("{kind:?} {d}°, b: {change} at {:.2}°, not {table}", stall / DEG));
                }
            }
            if !(low < zero && zero < high) {
                failures.push(format!("{kind:?} {d}°: no lift isn't between the stalls"));
                continue;
            }
            // (a), on the lead's angles between the stalls and the stalls themselves.
            let angles: Vec<f64> = std::iter::once(low)
                .chain(
                    (-120..=120).map(|k| zero + 0.25 * f64::from(k) * DEG).filter(|x| low < *x && *x < high),
                )
                .chain([high])
                .collect();
            // As approved, for the report alone: over the 5° below no lift.
            let approved = |x: f64| {
                let rise = vfs_core::math::smoothstep(zero - 5.0 * DEG, zero, x);
                c.upper * rise + c.lower * (1.0 - rise)
            };
            for (form, change) in [
                ("this form", &(|x| polar.limit_change(x, &c, &s)) as &dyn Fn(f64) -> f64),
                ("as approved", &approved),
            ] {
                let read = |x: f64| x - change(x) / polar.lift_slope;
                let lift = |x: f64| polar.at(read(x)).cl + change(x);
                let (mut falls, mut own, mut most) = (0, 0, (0.0f64, 0.0));
                let mut top = (f64::NEG_INFINITY, 0.0);
                for w in angles.windows(2) {
                    top = if lift(w[0]) > top.0 { (lift(w[0]), w[0]) } else { top };
                    if lift(w[1]) - lift(w[0]) < -1e-12 {
                        // The plain section's own, where the table is read and at the same angles.
                        let plain = |a: f64, b: f64| polar.at(b).cl < polar.at(a).cl;
                        if plain(read(w[0]), read(w[1])) && read(w[1]) > read(w[0]) {
                            own += 1;
                        } else {
                            falls += 1;
                        }
                    }
                    if top.0 - lift(w[1]) > most.0 {
                        most = (top.0 - lift(w[1]), w[1]);
                    }
                }
                println!(
                    "  {d:6.2}°, {form}: stalls at {:.2}° and {:.2}°, lift {:+.3} and {:+.3}; {falls} of {} steps \
                     fall, and {own} where the section's own does; at most {:.3} under an earlier lift, at {:.2}°",
                    low / DEG,
                    high / DEG,
                    lift(low),
                    lift(high),
                    angles.len() - 1,
                    most.0,
                    most.1 / DEG
                );
                if form == "this form" && falls > 0 {
                    failures.push(format!("{kind:?} {d}°, a: {falls} steps fall"));
                }
            }
        }
    }
    println!("{} failures", failures.len());
    failures.iter().for_each(|f| println!("fails: {f}"));
    assert!(failures.is_empty(), "the check of change 4 fails");
}

// ---- R4: the solver, with the controls at both stops. ----

#[test]
#[ignore = "the second profile revision's gate R4, gate E's item 5: by hand, in release, once"]
fn revision_2_r4_item_5_finiteness() {
    // The grid has every control neutral, then at one stop, then at the other.
    let failures = finiteness(&harness(with_the_tables).p, &Settings::bounded(), &Grid::gate());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
#[ignore = "the second profile revision's gate R4, B1 and B2: by hand, in release, once"]
fn revision_2_r4_b1_and_b2() {
    b1_and_b2_on(&harness(with_the_tables));
}

#[test]
#[ignore = "the second profile revision's gate R4, B1 and B2 at the stops: by hand, in release, once"]
fn revision_2_r4_b1_and_b2_at_the_stops() {
    b1_and_b2_at_the_stops_on(&harness(with_the_tables));
}

// ---- R7: no jumps in a wind from any side. ----

/// Parked, `wind_kt` from every degree around, w from -0.5 to 0.5 m/s in steps of 0.01: the largest step
/// of the body's push, its yaw and the fin's force, each over its largest value at that wind.
fn largest_steps(h: &Harness, wind_kt: f64) -> [f64; 3] {
    let env = at_the_ground();
    let still = parked_input(h, &env, &parked(h, &env, 0.0, 0.0, 0.0));
    let (mut largest, mut step) = ([0.0f64; 3], [0.0f64; 3]);
    let mut scratch = Scratch::new(&h.p);
    for from in 0..360 {
        let (sin, cos) = (f64::from(from) * DEG).sin_cos();
        let mut last: Option<[[f64; 3]; 3]> = None;
        for k in -50..=50 {
            let velocity = [wind_kt * KT * cos, wind_kt * KT * sin, 0.01 * f64::from(k)];
            let at = Input { velocity, point: [0.0; 3], rates: [0.0; 3], thrust_n: 0.0, ..still };
            evaluate(&h.p, &Settings::bounded(), &at, &mut scratch);
            let mut fin = [0.0; 3];
            for r in &scratch.work[FIN].records {
                (0..3).for_each(|i| fin[i] += r.lift[i] + r.drag[i]);
            }
            let (push, yaw) = body_in_a_sideslip(&h.p, at.density, velocity);
            let now = [push, [0.0, 0.0, yaw], fin];
            let size = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
            for i in 0..3 {
                largest[i] = largest[i].max(size(now[i]));
                if let Some(last) = &last {
                    step[i] = step[i].max(size(std::array::from_fn(|j| now[i][j] - last[i][j])));
                }
            }
            last = Some(now);
        }
    }
    std::array::from_fn(|i| step[i] / largest[i])
}

#[test]
#[ignore = "the second profile revision's gate R7: by hand, in release, once"]
fn revision_2_r7_no_jumps() {
    let h = harness(with_the_tables);
    let mut passes = [true; 2];
    for (row, jumps) in [false, true].into_iter().enumerate() {
        JUMPS.with(|j| j.set(jumps));
        for wind in [15.0, 25.0] {
            let steps = largest_steps(&h, wind);
            println!(
                "R7, {}, {wind} kt: the largest step is {:.3}% of the push, {:.3}% of the yaw, {:.3}% of the \
                 fin's force",
                if jumps { "atan2(w, u)" } else { "asin(w / V)" },
                100.0 * steps[0],
                100.0 * steps[1],
                100.0 * steps[2]
            );
            passes[row] &= steps.iter().all(|s| *s <= 0.01);
        }
        JUMPS.with(|j| j.set(false));
    }
    assert!(passes[0], "R7 fails");
    assert!(!passes[1], "R7's mutation passes");
}

/// Where the fin's force steps by over 1% of its largest on R7's grid, with the four tables and without:
/// m7-strip-profile-revision-2.md, "R7's failure". At each such direction, its largest step, the w it's
/// at and the fin's strips' angles and lift coefficients on either side of it.
#[test]
#[ignore = "where the fin's force steps in gate R7, a report: by hand, in release"]
fn where_the_fin_s_force_steps() {
    let env = at_the_ground();
    for (name, h) in [("with them", harness(with_the_tables)), ("without", harness(without_them))] {
        let still = parked_input(&h, &env, &parked(&h, &env, 0.0, 0.0, 0.0));
        let mut scratch = Scratch::new(&h.p);
        for wind in [15.0, 25.0] {
            let (mut largest, mut found) = (0.0f64, vec![]);
            for from in 0..360 {
                let (sin, cos) = (f64::from(from) * DEG).sin_cos();
                let mut last: Option<([f64; 3], String)> = None;
                let mut most = (0.0f64, 0.0, String::new());
                for k in -50..=50 {
                    let w = 0.01 * f64::from(k);
                    let velocity = [wind * KT * cos, wind * KT * sin, w];
                    let at = Input { velocity, point: [0.0; 3], rates: [0.0; 3], thrust_n: 0.0, ..still };
                    evaluate(&h.p, &Settings::bounded(), &at, &mut scratch);
                    let (mut force, mut line) = ([0.0f64; 3], String::new());
                    for r in &scratch.work[FIN].records {
                        (0..3).for_each(|i| force[i] += r.lift[i] + r.drag[i]);
                        line += &format!(" {:.2}/{:+.2}", r.alpha_e / DEG, r.cl);
                    }
                    let size = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
                    largest = largest.max(size(force));
                    if let Some((before, was)) = &last {
                        let step = size(std::array::from_fn(|j| force[j] - before[j]));
                        if step > most.0 {
                            most = (step, w, format!("{was} | {line}"));
                        }
                    }
                    last = Some((force, line));
                }
                found.push((from, most));
            }
            println!("{name}, {wind} kt, over 1% of the fin's largest force:");
            for (from, (step, w, line)) in found.iter().filter(|f| f.1.0 > 0.01 * largest) {
                println!("  {from}°, {:.2}% into w {w:+.2}: {line}", 100.0 * step / largest);
            }
            let rest = found.iter().map(|f| f.1.0 / largest).filter(|s| *s <= 0.01).fold(0.0, f64::max);
            println!("  the largest step anywhere else: {:.3}%", 100.0 * rest);
        }
    }
}

/// Whether the fin's steps away from straight behind are jumps (run 183): at 25 kt from each direction,
/// the largest step's interval is cut in ten, and the largest of those again, five times over. A jump
/// keeps its size. Then the wing's strips on either side of what's left, and its wake at the fin.
#[test]
#[ignore = "whether the fin's force jumps in a wind from behind, a report: by hand, in release"]
fn whether_the_fin_s_steps_are_jumps() {
    let env = at_the_ground();
    let h = harness(with_the_tables);
    let still = parked_input(&h, &env, &parked(&h, &env, 0.0, 0.0, 0.0));
    let mut scratch = Scratch::new(&h.p);
    for from in [110, 130, 150, 170, 175, 180] {
        let (sin, cos) = (f64::from(from) * DEG).sin_cos();
        let mut read = |w: f64| {
            let velocity = [25.0 * KT * cos, 25.0 * KT * sin, w];
            let at = Input { velocity, point: [0.0; 3], rates: [0.0; 3], thrust_n: 0.0, ..still };
            evaluate(&h.p, &Settings::bounded(), &at, &mut scratch);
            let mut force = [0.0f64; 3];
            for r in &scratch.work[FIN].records {
                (0..3).for_each(|i| force[i] += r.lift[i] + r.drag[i]);
            }
            let wing: String = scratch.work[WING]
                .records
                .iter()
                .map(|r| format!(" {:.2}/{:+.3}", r.alpha_e / DEG, r.cl))
                .collect();
            (force, scratch.fin_wake.iter().map(|v| format!(" {v:+.3}")).collect::<String>(), wing)
        };
        let (mut low, mut wide) = (-0.5, 1.0);
        println!("{from}°:");
        for cut in [100, 10, 10, 10, 10, 10] {
            let part = wide / f64::from(cut);
            let mut last = read(low);
            let mut most = (0.0f64, low);
            for k in 1..=cut {
                let w = low + part * f64::from(k);
                let now = read(w);
                let d: [f64; 3] = std::array::from_fn(|i| now.0[i] - last.0[i]);
                let step = d.iter().map(|x| x * x).sum::<f64>().sqrt();
                if step > most.0 {
                    most = (step, w - part);
                }
                last = now;
            }
            (low, wide) = (most.1, part);
            println!("  {part:.1e} m/s wide, from w {low:+.7}: {:.4} N", most.0);
        }
        for w in [low, low + wide] {
            let (force, wake, wing) = read(w);
            println!(
                "  w {w:+.7}: the fin's force {force:.3?}\n    the wing's wake there{wake}\n    the wing{wing}"
            );
        }
    }
}

// ---- R8: the files. ----

/// The strip group without the tables, then with each one alone, into `VFS_REVISION_2_OUT`, for the build
/// before the revision to read.
#[test]
#[ignore = "the second profile revision's gate R8: writes files, by hand"]
fn revision_2_r8_files() {
    let out = std::path::PathBuf::from(std::env::var("VFS_REVISION_2_OUT").expect("VFS_REVISION_2_OUT"));
    let (none, all) = (profile_with(without_them), profile_with(with_the_tables));
    let mut files = vec![("without", none.clone())];
    let mut one = |name, edit: &dyn Fn(&mut StripAerodynamicsDefinition)| {
        let mut d = none.clone();
        edit(&mut d);
        files.push((name, d));
    };
    one("sideForcePerRad", &|d| d.body.side_force_per_rad.clone_from(&all.body.side_force_per_rad));
    one("sideForcePointM", &|d| d.body.side_force_point_m = all.body.side_force_point_m);
    one("yawPerRad", &|d| d.body.yaw_per_rad.clone_from(&all.body.yaw_per_rad));
    one("finSideslipFade", &|d| {
        d.interference.fin_sideslip_fade.clone_from(&all.interference.fin_sideslip_fade);
    });
    one("liftLimitChange", &|d| {
        let at = d.surfaces.iter_mut().zip(&all.surfaces);
        for (c, whole) in at.flat_map(|(s, t)| s.controls.iter_mut().zip(&t.controls)) {
            c.lift_limit_change.clone_from(&whole.lift_limit_change);
        }
    });
    for (name, d) in files {
        std::fs::write(out.join(format!("{name}.json")), serde_json::to_vec(&d).unwrap()).unwrap();
    }
}
