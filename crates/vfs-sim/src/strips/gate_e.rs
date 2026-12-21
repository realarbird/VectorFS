//! Gate E's run on a test definition (m7-strip-step2.md, "Gate E"; the lead's list of its checks
//! that don't need the profile, 13 December): `fixture::swept`, written with these tests and
//! committed before they run, once. The trainer's profile cases (geometry and sections on the
//! profile, the signs against the legacy) run when the profile freezes.
//!
//! - Items 1 and 2, geometry and sections, at 12, 16 and 32 per half, the half-tails and fin
//!   at 6, 8 and 16: a definition's strips reproduce it, the control shares and angles, and
//!   Glauert's Δcm against the test's own computation.
//! - Items 4, 6 and 7, determinism, ground effect and the one-way wake, at 16, 8 and 8.
//! - Item 5, finiteness on the whole grid and exact rest, at 16, 8 and 8, by hand in release.
//!
//! Each runs for B and for D at ω 0.2 (K 83), and each must pass on its own.
use super::checks::{Grid, determinism, finiteness, geometry, ground, one_way, sections};
use super::evaluate::Settings;
use super::fixture::{PROP_DIAMETER_M, swept};
use super::geometry::prepare;

const COUNTS: [(u32, u32, u32); 3] = [(12, 6, 6), (16, 8, 8), (32, 16, 16)];

fn formulations() -> [(&'static str, Settings); 2] {
    [("B", Settings::bounded()), ("D at ω 0.2", Settings::damped(0.2))]
}

fn report(failures: &mut Vec<String>, what: String, found: Vec<String>) {
    println!(
        "{what}: {}",
        if found.is_empty() { "passed".into() } else { format!("{} failures", found.len()) }
    );
    failures.extend(found.into_iter().map(|f| format!("{what}: {f}")));
}

#[test]
fn gate_e_a_test_definition_s_strips_and_sections_reproduce_it() {
    let mut failures = Vec::new();
    for (wing, tail, fin) in COUNTS {
        let (d, area) = swept(wing, tail, fin);
        let p = prepare(&d, area, PROP_DIAMETER_M).unwrap();
        report(&mut failures, format!("geometry at {wing}, {tail}, {fin}"), geometry(&d, area, &p));
        report(&mut failures, format!("sections at {wing}, {tail}, {fin}"), sections(&d, &p));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn gate_e_a_test_definition_is_deterministic_in_ground_effect_and_one_way() {
    let (d, area) = swept(16, 8, 8);
    let p = prepare(&d, area, PROP_DIAMETER_M).unwrap();
    let mut failures = Vec::new();
    for (name, settings) in formulations() {
        report(
            &mut failures,
            format!("{name}: determinism"),
            determinism(&d, area, PROP_DIAMETER_M, &p, &settings),
        );
        report(&mut failures, format!("{name}: ground"), ground(&p, &settings));
        report(&mut failures, format!("{name}: one way"), one_way(&p, &settings));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
#[ignore = "gate E's finiteness grid on a test definition, 1,168,128 evaluations a formulation; by hand, in release"]
fn gate_e_a_test_definition_is_finite_on_the_grid_and_still_at_rest() {
    let (d, area) = swept(16, 8, 8);
    let p = prepare(&d, area, PROP_DIAMETER_M).unwrap();
    let mut failures = Vec::new();
    for (name, settings) in formulations() {
        let start = std::time::Instant::now();
        report(
            &mut failures,
            format!("{name}: finiteness and rest"),
            finiteness(&p, &settings, &Grid::gate()),
        );
        println!("{name}: {:.1} s", start.elapsed().as_secs_f64());
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
