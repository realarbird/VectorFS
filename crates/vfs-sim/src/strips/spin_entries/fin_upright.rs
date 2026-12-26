//! Why our fin and rudder die as the nose comes up (docs/design/m7-fin-at-high-alpha.md): the fin
//! as it is, and with its strips' span line stood upright. Static and reported only.
use super::super::evaluate::Downwash;
use super::super::geometry::{FIN, Strip};
use super::super::spin_diagnosis::{Air, STEADY, still};
use super::full_scale::theirs;
use super::skid::{Loads, loads, moved, the_p3};
use super::*;

/// The harness with the fin's strips' span line along the body's z axis, root to tip. The bound
/// lines, chords, places and controls stay.
fn upright() -> Harness {
    let mut h = before_the_tables();
    for strip in &mut h.p.systems[FIN].strips {
        let mut stood = Strip::new(
            strip.a,
            strip.b,
            strip.reference,
            [0.0, 0.0, -1.0],
            strip.chord,
            strip.incidence,
            strip.polar,
        );
        stood.controls = strip.controls.clone();
        stood.leg_weights = strip.leg_weights;
        *strip = stood;
    }
    h
}

/// The middle strip's speed across its span line over its whole speed and its angle, and how many strips are stalled.
fn strips(x: &Loads) -> String {
    let middle = x.fin.len() / 2;
    let past = x.fin.iter().filter(|a| a[0].abs() > a[1]).count();
    format!("{:.2}, {:+5.1}°, {past}/{}", x.fin_speed[middle], x.fin[middle][0], x.fin.len())
}

#[test]
#[ignore = "the fin and rudder at high α, reported only: by hand, in release, once"]
fn our_fin_as_the_nose_comes_up() {
    let env = env();
    let harnesses = [before_the_tables(), upright()];
    let level = condition(70.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    let h = &harnesses[0];
    let (base, _, _) = trim_strips(h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");
    // The yaw, body axes, 21.6% of the mean chord, and the loads.
    let at = |h: &Harness, alpha: f64, beta: f64, rudder: f64| {
        let air = Air { eas_kt: 53.3, beta: beta * DEG, ..STEADY };
        let mut x = still(h, &env, &base, &air, alpha * DEG).expect("the static state");
        x.s.surfaces = [0.0, 0.0, rudder, 0.0];
        x.memory = h.initial_memory(&env, &x.s, &x.c, &mut h.scratch()).expect("its memory");
        let x = loads(h, &env, &x.s, &x.c, Downwash::Lagged(&x.memory));
        (theirs(&x, 0.216, 0.0, h.a.wing_span)[1][0], x)
    };
    const ALPHAS: [f64; 12] = [0.0, 10.0, 18.0, 20.0, 25.0, 30.0, 35.0, 40.0, 44.0, 45.0, 50.0, 60.0];

    println!(
        "A: C_n per degree of sideslip, × 10,000, 10° each way; the middle strip's speed and angle; stalled"
    );
    for alpha in ALPHAS {
        let rows = harnesses.each_ref().map(|h| {
            let ((right, x), (left, _)) = (at(h, alpha, 10.0, 0.0), at(h, alpha, -10.0, 0.0));
            format!("{:+6.1} ({})", 1e4 * (right - left) / 20.0, strips(&x))
        });
        println!("  α {alpha:2}°: ours {} | upright {}", rows[0], rows[1]);
    }

    println!("\nB: half the difference of C_n between full rudder each way, no sideslip; stalled");
    for alpha in ALPHAS {
        let rows = harnesses.each_ref().map(|h| {
            let full = h.a.limits.rudder;
            let ((right, x), (left, _)) = (at(h, alpha, 0.0, full), at(h, alpha, 0.0, -full));
            format!("{:+.4} ({})", 0.5 * (right - left), strips(&x))
        });
        println!("  α {alpha:2}°: ours {} | upright {}", rows[0], rows[1]);
    }

    println!("\nC: P3's last state, its memory held: the whole C_n and the fin's, over the rudder");
    let (p3, c) = the_p3(h, &env);
    for k in -4..=4 {
        let command = 0.25 * f64::from(k);
        let rows = harnesses.each_ref().map(|h| {
            let s = moved(&p3.state, 2, command * h.a.limits.rudder);
            let x = loads(h, &env, &s, &c, Downwash::Lagged(&p3.memory));
            format!("{:+.4}, {:+.4} ({})", x.all[2], x.parts[FIN][2], strips(&x))
        });
        println!("  {command:+.2}: ours {} | upright {}", rows[0], rows[1]);
    }
}
