//! Step 2's harnesses bound to the trainer's frozen profile (m7-strip-step2.md): slice gates 3
//! and 4, gate E's items 4 to 7, and the reported runs, the cost, the diagnostic and the legacy
//! comparison. Written and committed with the profile, before any of them runs on it. Each
//! runs once; the gates stay as tests.
use super::checks::{Grid, determinism, finiteness, ground, one_way};
use super::comparison::{compare, lookup};
use super::convergence::gate_4;
use super::cost::{EVALUATIONS, table};
use super::diagnostic::{Plan, report, run};
use super::evaluate::Settings;
use super::flight::Harness;
use super::gate_h::the_harness;
use super::gate3::gate_3;
use super::geometry::prepare;
use super::profile;
use crate::aircraft::trainer;
use vfs_core::flight_model::StripAerodynamicsDefinition;

fn the_profile() -> (StripAerodynamicsDefinition, f64) {
    (profile::strip_profile().0, trainer().wing_area)
}

fn none(what: &str, f: Vec<String>) {
    assert!(f.is_empty(), "{what}:\n{}", f.join("\n"));
}

#[test]
fn slice_gate_3_the_profile_is_symmetric() {
    gate_3_on(&the_harness());
}

pub(super) fn gate_3_on(h: &Harness) {
    let (d, area) = (&h.d, h.a.wing_area);
    none("gate 3", gate_3(d, area, h.a.prop_diameter));
}

#[test]
fn slice_gate_4_the_profile_converges() {
    gate_4_on(&the_harness());
}

pub(super) fn gate_4_on(h: &Harness) {
    let (d, area) = (&h.d, h.a.wing_area);
    none("gate 4", gate_4(d, area, h.a.prop_diameter));
}

/// Items 4, 6 and 7 at the profile's own counts, for B and for D at ω 0.2.
#[test]
fn gate_e_the_profile_is_deterministic_continuous_near_the_ground_and_one_way() {
    gate_e_4_6_7_on(&the_harness());
}

pub(super) fn gate_e_4_6_7_on(h: &Harness) {
    let (d, area) = (&h.d, h.a.wing_area);
    let p = prepare(d, area, h.a.prop_diameter).unwrap();
    for (name, settings) in [("B", Settings::bounded()), ("D at ω 0.2", Settings::damped(0.2))] {
        none(&format!("{name}: determinism"), determinism(d, area, h.a.prop_diameter, &p, &settings));
        none(&format!("{name}: ground"), ground(&p, &settings));
        none(&format!("{name}: one way"), one_way(&p, &settings));
    }
}

#[test]
#[ignore = "gate E's item 5 on the profile, 1,168,128 evaluations a formulation; by hand, in release, once"]
fn gate_e_the_profile_is_finite_on_the_grid_and_still_at_rest() {
    gate_e_5_on(&the_harness());
}

pub(super) fn gate_e_5_on(h: &Harness) {
    let (d, area) = (&h.d, h.a.wing_area);
    let p = prepare(d, area, h.a.prop_diameter).unwrap();
    let mut failures = Vec::new();
    for (name, settings) in [("B", Settings::bounded()), ("D at ω 0.2", Settings::damped(0.2))] {
        let start = std::time::Instant::now();
        let f = finiteness(&p, &settings, &Grid::gate());
        println!("{name}: {} failures, {:.1} s", f.len(), start.elapsed().as_secs_f64());
        failures.extend(f.into_iter().map(|x| format!("{name}: {x}")));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
#[ignore = "the cost on the profile, reported; by hand, in release, once, on the cloud VM"]
fn the_profile_s_cost() {
    let (d, area) = the_profile();
    table(&d, area, trainer().prop_diameter, EVALUATIONS);
}

#[test]
#[ignore = "the diagnostic past stall and its ground slice on the profile, reported; by hand, in release, once"]
fn the_profile_s_diagnostic() {
    let (d, area) = the_profile();
    let plan = Plan::full();
    let start = std::time::Instant::now();
    let runs = run(&d, area, trainer().prop_diameter, &plan);
    println!("{}", report(&plan, &runs).join("\n"));
    println!("{:.1} s", start.elapsed().as_secs_f64());
}

#[test]
#[ignore = "the legacy comparison on the profile, reported; by hand, once"]
fn the_profile_against_the_legacy() {
    let (d, area) = the_profile();
    println!("{}", compare(&d, area, trainer().prop_diameter).report().join("\n"));
}

/// F1 to F3 (m7-strip-flaps.md, section 4), under B on the legacy comparison's harness at the
/// profile's counts, 16, 8 and 8: V 40 m/s, sea level, zero thrust, fuel 0, the harness's flaps
/// 0, 10 and 30. They're orderings any flap must show, so no bound on the legacy's numbers is
/// set. Written and committed before it runs; it runs once, then stays as a test.
#[test]
fn flaps_f1_to_f3_the_profile_s_flaps_order_as_flaps_must() {
    flaps_on(&the_harness());
}

pub(super) fn flaps_on(h: &Harness) {
    let (d, area) = (&h.d, h.a.wing_area);
    let c = compare(d, area, h.a.prop_diameter);
    let b = &c.columns.iter().find(|(n, _)| *n == "B").expect("B's column").1;
    let v = |name: &str| {
        let x = lookup(b, name);
        println!("B: {name}: {x:+.6}");
        assert!(x.is_finite(), "B: {name} is {x}");
        x
    };
    let cl_max = [0, 10, 30].map(|f| v(&format!("CL_max, flaps {f}")));
    let speed = [0, 30].map(|f| v(&format!("warning onset 1 g speed, flaps {f}, m/s")));
    let lift = [10, 30].map(|f| v(&format!("ΔCL at α 0 for flaps {f}")));
    let mut f = Vec::new();
    if !(cl_max[0] < cl_max[1] && cl_max[1] < cl_max[2]) {
        f.push(format!("F1: CL_max at flaps 0, 10 and 30 is {cl_max:?}, not increasing"));
    }
    // Each value is finite, asserted above, so `>=` is the negation of `<`.
    if speed[1] >= speed[0] {
        f.push(format!(
            "F2: the warning's 1 g speed at flaps 30, {}, isn't below flaps 0's, {}",
            speed[1], speed[0]
        ));
    }
    if !(0.0 < lift[0] && lift[0] < lift[1]) {
        f.push(format!("F3: ΔCL at α 0 for flaps 10 and 30 is {lift:?}, not 0 < flaps 10's < flaps 30's"));
    }
    none("F1 to F3", f);
}
