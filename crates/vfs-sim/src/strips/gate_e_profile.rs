//! Gate E's profile cases (m7-strip-step2.md, "Gate E"): items 1 and 2 on the trainer's frozen
//! profile at 12, 16 and 32 per half (the half-tails and fin at 6, 8 and 16), and item 3, the
//! signs against the legacy evaluator. Written and committed before they run, once.
//!
//! Item 3: at α 4°, 40 m/s and zero thrust, the change in each listed coefficient for a small
//! positive input has the legacy's sign. Both evaluators are set up as `legacy` sets them, the
//! strips' moment moved to the legacy's CG, where the legacy takes its moments. Each runs for B
//! and for D at ω 0.2 (K 83), at the profile's own counts.
use super::cases::at_counts;
use super::checks::{geometry, sections};
use super::evaluate::{Scratch, Settings};
use super::flight::Harness;
use super::gate_h::the_harness;
use super::geometry::prepare;
use super::legacy::{Legacy, Point, strips};
use super::tap;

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
fn gate_e_the_profile_s_strips_and_sections_reproduce_it() {
    items_1_and_2_on(&the_harness());
}

pub(super) fn items_1_and_2_on(h: &Harness) {
    let area = h.a.wing_area;
    let mut failures = Vec::new();
    for (wing, tail, fin) in COUNTS {
        let d = at_counts(&h.d, wing, tail, fin);
        let p = prepare(&d, area, h.a.prop_diameter).unwrap();
        tap::values(p.polars.iter().flat_map(|x| [&x.cl_max, &x.alpha_max, &x.lift_slope]));
        report(&mut failures, format!("geometry at {wing}, {tail}, {fin}"), geometry(&d, area, &p));
        report(&mut failures, format!("sections at {wing}, {tail}, {fin}"), sections(&d, &p));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ---- Item 3: the signs against the legacy. ----

/// The point both evaluators see: α 4°, β 0, 40 m/s, no rates and every command neutral.
const ALPHA_DEG: f64 = 4.0;

/// The small positive inputs and the coefficients each must move with the legacy's sign:
/// CX, CY, CZ, Cl, Cm, Cn are 0 to 5. Rates are rad/s; commands are the legacy's.
fn inputs() -> Vec<(&'static str, Point, Vec<usize>)> {
    let base = Point { alpha_deg: ALPHA_DEG, ..Point::default() };
    vec![
        ("α", Point { alpha_deg: ALPHA_DEG + 0.5, ..base }, vec![2]),
        ("β", Point { beta_deg: 0.5, ..base }, vec![1, 5]),
        ("p", Point { rates: [0.05, 0.0, 0.0], ..base }, vec![3]),
        ("r", Point { rates: [0.0, 0.0, 0.05], ..base }, vec![5]),
        ("elevator", Point { elevator: 0.05, ..base }, vec![4]),
        ("trim", Point { trim: 0.05, ..base }, vec![4]),
        ("aileron", Point { aileron: 0.05, ..base }, vec![3]),
        ("rudder", Point { rudder: 0.05, ..base }, vec![1, 5]),
        ("flaps", Point { flaps: 0.05, ..base }, vec![2]),
    ]
}

const NAMES: [&str; 6] = ["CX", "CY", "CZ", "Cl", "Cm", "Cn"];

#[test]
fn gate_e_the_profile_s_signs_are_the_legacy_s() {
    item_3_on(&the_harness());
}

/// The legacy is always the trainer's, whatever `h` is.
pub(super) fn item_3_on(h: &Harness) {
    let legacy = Legacy::new();
    let p = prepare(&h.d, h.a.wing_area, h.a.prop_diameter).unwrap();
    let cg = legacy.cg();
    let base = Point { alpha_deg: ALPHA_DEG, ..Point::default() };
    let legacy_base = legacy.sample(&base).c;
    let mut failures = Vec::new();
    for (name, settings) in formulations() {
        let mut scratch = Scratch::new(&p);
        let strips_base = strips(&p, &settings, &mut scratch, cg, &base).c;
        for (input, x, listed) in inputs() {
            let (l, s) = (legacy.sample(&x).c, strips(&p, &settings, &mut scratch, cg, &x).c);
            for i in listed {
                let (dl, ds) = (l[i] - legacy_base[i], s[i] - strips_base[i]);
                let same = dl != 0.0 && ds != 0.0 && dl.signum() == ds.signum();
                println!(
                    "{name}: {input} → Δ{}: strips {ds:+.6e}, legacy {dl:+.6e}{}",
                    NAMES[i],
                    if same { "" } else { "  FAILS" }
                );
                if !same {
                    failures.push(format!("{name}: {input} → Δ{}: strips {ds:+e}, legacy {dl:+e}", NAMES[i]));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
