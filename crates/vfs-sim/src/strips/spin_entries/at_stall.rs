//! What the ailerons and the elevator do when their surface stalls, without the second profile
//! revision's tables and with them (docs/design/m7-controls-at-the-stall.md, whose run 148 had a trial
//! rule in their place), and the revision's gate R6. Static.
use vfs_core::flight_model::StripControl;

use super::super::evaluate::{Commands, Downwash};
use super::super::geometry::{TAIL, WING};
use super::super::revision2::{harness, with_the_tables, without_them};
use super::super::solve::control_terms;
use super::super::spin_diagnosis::{Air, STEADY, still};
use super::full_scale::{THEIR_CENTER, theirs};
use super::skid::{Loads, loads, moved, the_p3};
use super::*;

/// The trainer without the second profile revision's tables, and with them.
fn both() -> [Harness; 2] {
    [harness(without_them), harness(with_the_tables)]
}

/// Half the difference of C_l between 10° of aileron each way, stability axes, at `alpha`, °, and how
/// many of each wing's aileron strips are past their stall: run 148's, 53.3 kt without the propeller.
fn aileron_roll(h: &Harness, env: &EnvironmentSnapshot, base: &Flight, alpha: f64) -> (f64, String) {
    let ailerons: Vec<usize> = h.p.systems[WING]
        .strips
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            s.controls.iter().any(|&(c, _)| h.p.systems[WING].controls[c].kind == StripControl::Aileron)
        })
        .map(|(i, _)| i)
        .collect();
    let at = |aileron: f64| {
        let air = Air { eas_kt: 53.3, ..STEADY };
        let mut x = still(h, env, base, &air, alpha * DEG).expect("the static state");
        x.s.surfaces = [0.0, aileron, 0.0, 0.0];
        x.memory = h.initial_memory(env, &x.s, &x.c, &mut h.scratch()).expect("its memory");
        loads(h, env, &x.s, &x.c, Downwash::Lagged(&x.memory))
    };
    let roll = |x: &Loads| theirs(x, THEIR_CENTER, alpha * DEG, h.a.wing_span)[2][0];
    // Of one wing's strips with an aileron, how many are past their stall. The lowered one is the one
    // whose strips fly at the greater angle.
    let stalled = |x: &Loads| {
        let half = |right: bool| {
            let of = ailerons.iter().filter(|&&i| (h.p.systems[WING].strips[i].reference[1] > 0.0) == right);
            let of: Vec<[f64; 2]> = of.map(|&i| x.wing[i]).collect();
            let mean = of.iter().map(|a| a[0]).sum::<f64>() / of.len() as f64;
            (mean, of.iter().filter(|a| a[0] > a[1]).count(), of.len())
        };
        let (one, two) = (half(true), half(false));
        let (down, up) = if one.0 > two.0 { (one, two) } else { (two, one) };
        format!("{}/{} down, {}/{} up", down.1, down.2, up.1, up.2)
    };
    let (right, left) = (at(10.0 * DEG), at(-10.0 * DEG));
    (0.5 * (roll(&right) - roll(&left)), stalled(&right))
}

#[test]
#[ignore = "the second profile revision's gate R6: by hand, in release, once"]
fn revision_2_r6_the_ailerons_at_the_stall() {
    let (h, env) = (harness(with_the_tables), env());
    let level = condition(70.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    let (base, _, _) = trim_strips(&h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");
    for alpha in (6..=20).map(f64::from) {
        let (roll, stalled) = aileron_roll(&h, &env, &base, alpha);
        println!("  α {alpha:2}°: {roll:+.4} ({stalled})");
    }
    let (roll, _) = aileron_roll(&h, &env, &base, 16.0);
    println!("R6: at 16°, {roll:.5}; the band is 0.025 to 0.037, and 0.031 is measured");
    assert!((0.025..=0.037).contains(&roll), "R6 fails: {roll:.5} at 16°");
}

/// c_l of a tail strip that's all elevator, at a fixed `alpha` with the elevator `up`, °.
fn tail_lift(h: &Harness, alpha: f64, up: f64) -> f64 {
    let system = &h.p.systems[TAIL];
    let whole = |s: &&super::super::geometry::Strip| {
        s.controls.iter().any(|&(c, share)| system.controls[c].kind == StripControl::Elevator && share == 1.0)
    };
    let strip = system.strips.iter().find(whole).expect("a strip that's all elevator");
    let polar = &h.p.polars[strip.polar];
    let commands = Commands { elevator: up * DEG / h.a.limits.elevator, ..Commands::default() };
    let terms = control_terms(system, strip, polar, &commands);
    polar.section(alpha * DEG + terms.angle, &terms, &h.settings.section).cl
}

#[test]
#[ignore = "the controls at the stall, reported only: by hand, in release, once"]
fn our_controls_at_the_stall() {
    let (hs, env) = (both(), env());
    let h = &hs[0];
    let level = condition(70.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    let trimmed =
        hs.each_ref().map(|h| trim_strips(h, &env, &level, 0.0, &mut h.scratch()).expect("it trims"));
    let (base, lc, _) = &trimmed[0];

    println!("A: half the difference of C_l between 10° each way, stability axes: without | with the tables");
    for alpha in (6..=20).map(f64::from) {
        let rows: [String; 2] = std::array::from_fn(|k| {
            let (roll, stalled) = aileron_roll(&hs[k], &env, &trimmed[k].0, alpha);
            format!("{roll:+.4} ({stalled})")
        });
        println!("  α {alpha:2}°: {} | {}", rows[0], rows[1]);
    }

    println!("\nB: C_m over the elevator (1 is the stick aft), the memory held: without | with the tables");
    let (p3, c) = the_p3(h, &env);
    for (name, flight, c) in [("P3", &p3, &c), ("level at 70 kt", base, lc)] {
        let rows: Vec<[f64; 2]> = (-5..=5)
            .map(|k| {
                let s = moved(&flight.state, 0, 0.2 * f64::from(k) * h.a.limits.elevator);
                hs.each_ref().map(|h| loads(h, &env, &s, c, Downwash::Lagged(&flight.memory)).all[1])
            })
            .collect();
        for (k, r) in (-5..=5).zip(&rows) {
            println!("  {name} {:+.1}: {:+.4} | {:+.4}", 0.2 * f64::from(k), r[0], r[1]);
        }
        let per = |a: usize, b: usize, j: usize| (rows[b][j] - rows[a][j]) / (0.2 * (b as f64 - a as f64));
        println!(
            "  {name}, per 1 of command: −1 to −0.2 {:+.4} | {:+.4}; −1 to 1 {:+.4} | {:+.4}",
            per(0, 4, 0),
            per(0, 4, 1),
            per(0, 10, 0),
            per(0, 10, 1)
        );
    }

    println!(
        "\nC: the tail's section, what the elevator up adds to c_l at a fixed α: without | with the tables"
    );
    println!("   the NACA 64-621's 0.38c aileron 10° up: -0.21 at 21°, -0.15 at 27°, -0.14 at 30°");
    for alpha in (15..=42).step_by(3).map(f64::from) {
        let change = |up: f64| hs.each_ref().map(|h| tail_lift(h, alpha, up) - tail_lift(h, alpha, 0.0));
        let (ten, full) = (change(10.0), change(28.0));
        println!(
            "  α {alpha:2}°, c_l {:+.3} without: 10° up {:+.3} | {:+.3}; 28° up {:+.3} | {:+.3}",
            tail_lift(h, alpha, 0.0),
            ten[0],
            ten[1],
            full[0],
            full[1]
        );
    }
}
