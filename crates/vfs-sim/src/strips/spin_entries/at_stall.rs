//! What the ailerons and the elevator do when their surface stalls, as it is and with the trial
//! rule (docs/design/m7-controls-at-the-stall.md). Static and reported only.
use vfs_core::flight_model::StripControl;

use super::super::evaluate::{Commands, Downwash};
use super::super::geometry::{TAIL, WING};
use super::super::solve::{at_stall::ON, control_terms};
use super::super::spin_diagnosis::{Air, STEADY, still};
use super::full_scale::{THEIR_CENTER, theirs};
use super::skid::{Loads, loads, moved, the_p3};
use super::*;

/// `run` with the trial rule on this thread.
fn ruled<R>(run: impl FnOnce() -> R) -> R {
    ON.with(|on| on.set(true));
    let out = run();
    ON.with(|on| on.set(false));
    out
}

/// Every run's own two columns: as it is, and with the rule.
fn both<R>(run: impl Fn() -> R) -> [R; 2] {
    [run(), ruled(&run)]
}

#[test]
#[ignore = "the controls at the stall, reported only: by hand, in release, once"]
fn our_controls_at_the_stall() {
    let (h, env) = (the_harness(), env());
    let level = condition(70.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    let (base, lc, _) = trim_strips(&h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");

    println!("A: half the difference of C_l between 10° each way, stability axes: as it is | with the rule");
    let limit = h.a.limits.aileron;
    let ailerons: Vec<usize> = h.p.systems[WING]
        .strips
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            s.controls.iter().any(|&(c, _)| h.p.systems[WING].controls[c].kind == StripControl::Aileron)
        })
        .map(|(i, _)| i)
        .collect();
    for alpha in (6..=20).map(f64::from) {
        let at = |aileron: f64| {
            let air = Air { eas_kt: 53.3, ..STEADY };
            let mut x = still(&h, &env, &base, &air, alpha * DEG).expect("the static state");
            x.s.surfaces = [0.0, aileron, 0.0, 0.0];
            x.memory = h.initial_memory(&env, &x.s, &x.c, &mut h.scratch()).expect("its memory");
            loads(&h, &env, &x.s, &x.c, Downwash::Lagged(&x.memory))
        };
        let roll = |x: &Loads| theirs(x, THEIR_CENTER, alpha * DEG, h.a.wing_span)[2][0];
        // Of one wing's strips with an aileron, how many are past their stall. The lowered one is
        // the one whose strips fly at the greater angle.
        let stalled = |x: &Loads| {
            let half = |right: bool| {
                let of =
                    ailerons.iter().filter(|&&i| (h.p.systems[WING].strips[i].reference[1] > 0.0) == right);
                let of: Vec<[f64; 2]> = of.map(|&i| x.wing[i]).collect();
                let mean = of.iter().map(|a| a[0]).sum::<f64>() / of.len() as f64;
                (mean, of.iter().filter(|a| a[0] > a[1]).count(), of.len())
            };
            let (one, two) = (half(true), half(false));
            let (down, up) = if one.0 > two.0 { (one, two) } else { (two, one) };
            format!("{}/{} down, {}/{} up", down.1, down.2, up.1, up.2)
        };
        let rows = both(|| {
            let (right, left) = (at(10.0 * DEG), at(-10.0 * DEG));
            format!("{:+.4} ({})", 0.5 * (roll(&right) - roll(&left)), stalled(&right))
        });
        println!("  α {alpha:2}°: {} | {}", rows[0], rows[1]);
    }
    println!("  the ailerons' limit is {:.1}°", limit / DEG);

    println!("\nB: C_m over the elevator (1 is the stick aft), the memory held: as it is | with the rule");
    let (p3, c) = the_p3(&h, &env);
    for (name, flight, c) in [("P3", &p3, &c), ("level at 70 kt", &base, &lc)] {
        let rows: Vec<[f64; 2]> = (-5..=5)
            .map(|k| {
                let s = moved(&flight.state, 0, 0.2 * f64::from(k) * h.a.limits.elevator);
                both(|| loads(&h, &env, &s, c, Downwash::Lagged(&flight.memory)).all[1])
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
        "\nC: the tail's section, what the elevator up adds to c_l at a fixed α: as it is | with the rule"
    );
    println!("   the NACA 64-621's 0.38c aileron 10° up: -0.21 at 21°, -0.15 at 27°, -0.14 at 30°");
    let system = &h.p.systems[TAIL];
    let whole = |s: &&super::super::geometry::Strip| {
        s.controls.iter().any(|&(c, share)| system.controls[c].kind == StripControl::Elevator && share == 1.0)
    };
    let strip = system.strips.iter().find(whole).expect("a strip that's all elevator");
    let polar = &h.p.polars[strip.polar];
    let cl = |alpha: f64, up: f64| {
        let commands = Commands { elevator: up * DEG / h.a.limits.elevator, ..Commands::default() };
        let terms = control_terms(system, strip, polar, &commands);
        polar.section(alpha * DEG + terms.angle, &terms, &h.settings.section).cl
    };
    for alpha in (15..=42).step_by(3).map(f64::from) {
        let change = |up: f64| both(|| cl(alpha, up) - cl(alpha, 0.0));
        let (ten, full) = (change(10.0), change(28.0));
        println!(
            "  α {alpha:2}°, c_l {:+.3} without: 10° up {:+.3} | {:+.3}; 28° up {:+.3} | {:+.3}",
            cl(alpha, 0.0),
            ten[0],
            ten[1],
            full[0],
            full[1]
        );
    }
}
