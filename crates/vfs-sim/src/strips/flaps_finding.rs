//! The flaps finding's harness (m7-strip-flaps.md, "Finding: why the flaps raise CL_max so
//! little"), reported, not gated: run once by hand in release. It was first run as a scratch
//! harness at `86d8946`; the finding's numbers are its output.
//!
//! The legacy comparison's setup: the trainer's profile at 16, 8 and 8 under B, 40 m/s at sea
//! level, no thrust, fuel 0, moments about the legacy's CG, elevator 0 unless trimmed. α runs from
//! −6° to 20° every 0.1°, at flaps 0, 10 and 30. It prints:
//!
//! - the wing's strips and the legacy's CL_max and warning onset;
//! - CL_max trimmed, the strips' and the legacy's: at each α, the elevator command in [−1, 1]
//!   that zeroes Cm, by bisection;
//! - at each setting's CL peak, the wing's and the tail's shares and the first strip past its
//!   stall angle, the warning's onset, Σ cl c len / S by region, and each strip's α_e, stall
//!   angle, cl and limit;
//! - the two sensitivities: the flap's angle × N₊ = 48/55, and the flaps from the root.
use vfs_core::flight_model::{StripAerodynamicsDefinition, StripControl};
use vfs_core::math::{DEG, Vec3, add};

use super::cases::{DENSITY, SPEED, at_counts};
use super::comparison::wind;
use super::evaluate::{Scratch, Settings};
use super::geometry::{FIN, Prepared, TAIL, WING, prepare};
use super::legacy::{Legacy, Point, strips};
use super::profile;
use crate::aircraft::trainer;

/// The flaps' settings, degrees, and the sweep's α in tenths of a degree.
const FLAPS_DEG: [f64; 3] = [0.0, 10.0, 30.0];
const ALPHA_TENTHS: std::ops::RangeInclusive<i32> = -60..=200;

fn prepared(d: &StripAerodynamicsDefinition) -> Prepared {
    let a = trainer();
    prepare(&at_counts(d, 16, 8, 8), a.wing_area, a.prop_diameter).expect("the definition prepares")
}

fn point(alpha_deg: f64, flaps_deg: f64, elevator: f64) -> Point {
    Point { alpha_deg, flaps: flaps_deg / 30.0, elevator, ..Point::default() }
}

/// The elevator command in [−1, 1] that zeroes `cm`, by 60 bisections; None if it doesn't change
/// sign over the range.
fn trimmed(mut cm: impl FnMut(f64) -> f64) -> Option<f64> {
    let (mut lo, mut hi) = (-1.0, 1.0);
    let (clo, chi) = (cm(lo), cm(hi));
    if clo * chi > 0.0 {
        return None;
    }
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if (cm(mid) > 0.0) == (clo > 0.0) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(0.5 * (lo + hi))
}

/// The wind-axes CL of one system's lift and drag, from the evaluator's records.
fn by_system(sc: &Scratch, x: &Point, k: usize, area: f64) -> f64 {
    let mut f = [0.0; 3];
    for r in &sc.work[k].records {
        f = add(f, add(r.lift, r.drag));
    }
    let qs = 0.5 * DENSITY * SPEED * SPEED * area;
    wind(x, &[f[0] / qs, f[1] / qs, f[2] / qs, 0.0, 0.0, 0.0]).0
}

/// The untrimmed and the trimmed CL peaks of a prepared definition at one flaps setting:
/// ((CL, α), (CL, α, elevator)).
fn peaks(p: &Prepared, cg: Vec3, flaps_deg: f64) -> ((f64, f64), (f64, f64, f64)) {
    let s = Settings::bounded();
    let mut sc = Scratch::new(p);
    let (mut free, mut trim) = ((f64::NEG_INFINITY, 0.0), (f64::NEG_INFINITY, 0.0, 0.0));
    for k in ALPHA_TENTHS {
        let alpha = f64::from(k) / 10.0;
        let at = |e: f64| point(alpha, flaps_deg, e);
        let cl = wind(&at(0.0), &strips(p, &s, &mut sc, cg, &at(0.0)).c).0;
        if cl > free.0 {
            free = (cl, alpha);
        }
        let Some(e) = trimmed(|e| strips(p, &s, &mut sc, cg, &at(e)).c[4]) else { continue };
        let cl = wind(&at(e), &strips(p, &s, &mut sc, cg, &at(e)).c).0;
        if cl > trim.0 {
            trim = (cl, alpha, e);
        }
    }
    (free, trim)
}

struct Row {
    alpha: f64,
    cl: f64,
    wing: f64,
    tail: f64,
    fin: f64,
    warning: f64,
    first_stalled: Option<usize>,
}

#[test]
#[ignore = "the flaps finding, reported; by hand, in release, once"]
fn flaps_finding_strip_by_strip() {
    let (d, _) = profile::strip_profile();
    let p = prepared(&d);
    let area = trainer().wing_area;
    let legacy = Legacy::new();
    let cg = legacy.cg();
    let s = Settings::bounded();
    let mut sc = Scratch::new(&p);
    let wing = &p.systems[WING];
    let n = wing.strips.len();
    println!(
        "reference area {} span {} mac {}; wing strips {n}; warning {:?}",
        p.reference.area, p.reference.span, p.reference.mac, p.warning
    );
    for (j, c) in wing.controls.iter().enumerate() {
        println!("wing control {j}: {c:?}");
    }
    for (i, st) in wing.strips.iter().enumerate() {
        let pol = &p.polars[st.polar];
        println!(
            "strip {i:2}: y {:+.3} chord {:.3} len {:.3} incidence {:.2}° controls {:?} polar α_max {:.3}° \
             cl_max {:.4} α_L0 {:.3}° a0 {:.4}",
            st.reference[1],
            st.chord,
            st.length,
            st.incidence / DEG,
            st.controls,
            pol.alpha_max / DEG,
            pol.cl_max,
            pol.alpha_zero_lift / DEG,
            pol.lift_slope
        );
    }

    println!("\n=== the legacy, untrimmed");
    for flaps_deg in FLAPS_DEG {
        let (mut best, mut onset) = ((f64::NEG_INFINITY, 0.0), None);
        for k in ALPHA_TENTHS {
            let x = point(f64::from(k) / 10.0, flaps_deg, 0.0);
            let smp = legacy.sample(&x);
            let cl = wind(&x, &smp.c).0;
            if cl > best.0 {
                best = (cl, x.alpha_deg);
            }
            if onset.is_none() && smp.warning > 0.0 {
                onset = Some((x.alpha_deg, cl));
            }
        }
        println!(
            "flaps {flaps_deg}: CL_max {:.4} at α {:.1}°; warning from (α, CL) {onset:?}",
            best.0, best.1
        );
    }

    println!("\n=== trimmed: Cm 0 by the elevator, about the legacy's CG");
    for flaps_deg in FLAPS_DEG {
        let (_, strip) = peaks(&p, cg, flaps_deg);
        let mut old = (f64::NEG_INFINITY, 0.0, 0.0);
        for k in ALPHA_TENTHS {
            let alpha = f64::from(k) / 10.0;
            let Some(e) = trimmed(|e| legacy.sample(&point(alpha, flaps_deg, e)).c[4]) else { continue };
            let x = point(alpha, flaps_deg, e);
            let cl = wind(&x, &legacy.sample(&x).c).0;
            if cl > old.0 {
                old = (cl, alpha, e);
            }
        }
        println!(
            "flaps {flaps_deg}: strips CL_max {:.4} at α {:.1}° elevator {:+.3}; \
             legacy {:.4} at α {:.1}° elevator {:+.3}",
            strip.0, strip.1, strip.2, old.0, old.1, old.2
        );
    }

    let mut sweeps = Vec::new();
    for flaps_deg in FLAPS_DEG {
        let mut rows = Vec::new();
        for k in ALPHA_TENTHS {
            let x = point(f64::from(k) / 10.0, flaps_deg, 0.0);
            let smp = strips(&p, &s, &mut sc, cg, &x);
            let first_stalled = (0..n).find(|&i| {
                let pol = &p.polars[wing.strips[i].polar];
                sc.work[WING].records[i].alpha_e > pol.alpha_max + sc.work[WING].terms[i].angle_shift
            });
            rows.push(Row {
                alpha: x.alpha_deg,
                cl: wind(&x, &smp.c).0,
                wing: by_system(&sc, &x, WING, area),
                tail: by_system(&sc, &x, TAIL, area),
                fin: by_system(&sc, &x, FIN, area),
                warning: smp.warning,
                first_stalled,
            });
        }
        sweeps.push(rows);
    }
    let peak_of = |rows: &[Row]| -> f64 { rows.iter().max_by(|a, b| a.cl.total_cmp(&b.cl)).unwrap().alpha };
    let peak_alphas: Vec<f64> = sweeps.iter().map(|r| peak_of(r)).collect();

    println!("\n=== the shares at each setting's peak α");
    for (flaps_deg, rows) in FLAPS_DEG.iter().zip(&sweeps) {
        for at in &peak_alphas {
            let r = rows.iter().find(|r| (r.alpha - at).abs() < 1e-9).unwrap();
            println!(
                "flaps {flaps_deg} at α {:.1}°: CL {:.4} wing {:.4} tail {:.4}",
                r.alpha, r.cl, r.wing, r.tail
            );
        }
    }

    for (flaps_deg, rows) in FLAPS_DEG.into_iter().zip(&sweeps) {
        let peak = rows.iter().max_by(|a, b| a.cl.total_cmp(&b.cl)).unwrap();
        let wing_peak = rows.iter().max_by(|a, b| a.wing.total_cmp(&b.wing)).unwrap();
        let first = rows.iter().find(|r| r.first_stalled.is_some()).unwrap();
        let warn = rows.iter().find(|r| r.warning > 0.0).unwrap();
        println!("\n=== flaps {flaps_deg}");
        println!(
            "CL peak {:.4} at α {:.1}° (wing {:.4}, tail {:.4}, fin {:.4})",
            peak.cl, peak.alpha, peak.wing, peak.tail, peak.fin
        );
        println!(
            "wing-only CL peak {:.4} at α {:.1}° (total there {:.4})",
            wing_peak.wing, wing_peak.alpha, wing_peak.cl
        );
        println!(
            "first strip past its stall angle: strip {:?} at α {:.1}°, CL {:.4}",
            first.first_stalled, first.alpha, first.cl
        );
        let mg = legacy.mass() * 9.80665;
        let v = |cl: f64| (2.0 * mg / (DENSITY * area * cl)).sqrt();
        println!(
            "onset of the warning at α {:.1}°, CL {:.4}: 1 g speed {:.3} m/s; CL peak's 1 g speed {:.3} m/s; \
             ratio {:.4} (mass {:.1} kg)",
            warn.alpha,
            warn.cl,
            v(warn.cl),
            v(peak.cl),
            v(warn.cl) / v(peak.cl),
            legacy.mass()
        );
        // By region, Σ cl c len / S over both wings, at this peak and at flaps 0's.
        let regions: [(&str, &[usize]); 4] = [
            ("root 0", &[0]),
            ("edge 1", &[1]),
            ("flapped 2-7", &[2, 3, 4, 5, 6, 7]),
            ("outboard 8-15", &[8, 9, 10, 11, 12, 13, 14, 15]),
        ];
        for (what, at) in [("CL peak", peak.alpha), ("flaps 0's peak", peak_alphas[0])] {
            strips(&p, &s, &mut sc, cg, &point(at, flaps_deg, 0.0));
            let mut line = format!(" regions at the {what} (α {at:.1}°), Σ cl c len / S, both wings:");
            for (name, idx) in regions {
                let mut sum = 0.0;
                for &i in idx {
                    for j in [i, i + n / 2] {
                        let st = &wing.strips[j];
                        sum += sc.work[WING].records[j].cl * st.chord * st.length;
                    }
                }
                line += &format!(" {name} {:.4};", sum / area);
            }
            println!("{line}");
        }
        for r in rows.iter().filter(|r| (r.alpha * 10.0).round() as i64 % 20 == 0 && r.alpha >= 0.0) {
            println!(
                "  α {:5.1}: CL {:.4} wing {:.4} tail {:+.4} fin {:+.5} warning {:.3} first stalled {:?}",
                r.alpha, r.cl, r.wing, r.tail, r.fin, r.warning, r.first_stalled
            );
        }
        for (what, at) in [("CL peak", peak.alpha), ("first strip stall", first.alpha)] {
            strips(&p, &s, &mut sc, cg, &point(at, flaps_deg, 0.0));
            println!(" strips at the {what}, α {at:.1}° (left wing, then right's first):");
            for i in 0..n {
                let st = &wing.strips[i];
                let pol = &p.polars[st.polar];
                let (r, t) = (&sc.work[WING].records[i], &sc.work[WING].terms[i]);
                let stall = pol.alpha_max + t.angle_shift;
                let limit = pol.cl_max + t.cl_max_increment;
                println!(
                    "  {i:2} y {:+.3}: α_e {:6.2}° stall {:6.2}° (margin {:+6.2}°) \
                     cl {:.4} limit {:.4} ({:5.1}%) \
                     flap angle {:.2}° Δcl {:.4} shift {:.2}°",
                    st.reference[1],
                    r.alpha_e / DEG,
                    stall / DEG,
                    (stall - r.alpha_e) / DEG,
                    r.cl,
                    limit,
                    100.0 * r.cl / limit,
                    t.angle / DEG,
                    t.cl_max_increment,
                    t.angle_shift / DEG
                );
            }
        }
    }
}

#[test]
#[ignore = "the flaps finding's two sensitivities, reported; by hand, in release, once"]
fn flaps_finding_sensitivities() {
    let (base, _) = profile::strip_profile();
    let cg = Legacy::new().cg();
    let n_plus = 48.0 / 55.0;
    type Variant = Box<dyn Fn(&mut StripAerodynamicsDefinition)>;
    let variants: Vec<(&str, Variant)> = vec![
        ("the profile", Box::new(|_| {})),
        (
            "A: the flaps' angle × N₊ (48/55)",
            Box::new(move |d| {
                for w in 0..2 {
                    d.surfaces[w].controls[0].angle_per_command_rad *= n_plus;
                }
            }),
        ),
        (
            "B: the flaps from the root (span start 0)",
            Box::new(|d| {
                for w in 0..2 {
                    d.surfaces[w].controls[0].span_start_m = 0.0;
                }
            }),
        ),
        (
            "A and B",
            Box::new(move |d| {
                for w in 0..2 {
                    d.surfaces[w].controls[0].angle_per_command_rad *= n_plus;
                    d.surfaces[w].controls[0].span_start_m = 0.0;
                }
            }),
        ),
    ];
    for (name, change) in variants {
        let mut d = base.clone();
        change(&mut d);
        for w in 0..2 {
            assert_eq!(d.surfaces[w].controls[0].control, StripControl::Flaps);
        }
        let p = prepared(&d);
        let r: Vec<_> = FLAPS_DEG.iter().map(|&f| peaks(&p, cg, f)).collect();
        println!("{name}:");
        for (i, flaps_deg) in FLAPS_DEG.iter().enumerate() {
            let ((free, free_alpha), (trim, trim_alpha, _)) = r[i];
            println!(
                "  flaps {flaps_deg:2}: untrimmed {free:.4} at α {free_alpha:.1}° (ratio {:.4}); \
                 trimmed {trim:.4} at α {trim_alpha:.1}° (ratio {:.4})",
                free / r[0].0.0,
                trim / r[0].1.0
            );
        }
    }
}
