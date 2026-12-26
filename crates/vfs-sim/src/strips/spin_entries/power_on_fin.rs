//! The fin's yaw from sideslip with power on, beside NASA TN D-7149's (docs/design/m7-power-on-the-fin.md).
//! Static and reported only.
use vfs_core::math::{Vec3, add, cross, scale, sub};

use super::super::evaluate::{Commands, Downwash, Input, try_evaluate_with};
use super::super::geometry::FIN;
use super::full_scale::THEIR_CENTER;
use super::what_rolls::states;
use super::*;

const ALPHAS: [f64; 6] = [0.0, 4.0, 8.0, 12.0, 16.0, 18.0];
const THRUSTS: [f64; 3] = [0.0, 0.14, 0.30];
const BETA: f64 = 8.0;
/// Per degree of sideslip × 10,000, read by eye. The fin's own C_n at no thrust and at 0.30 (the
/// points, then the drawn curve), and the whole airplane's C_Y, C_n and C_l by [`THRUSTS`].
const FINS_0: [f64; 6] = [19.0, 16.0, 13.0, 10.0, 7.0, 7.0];
const FINS_30: [[f64; 6]; 2] = [[22.1, 21.2, 18.2, 14.5, 11.2, 9.0], [22.1, 21.2, 15.4, 12.3, 11.2, 9.0]];
const WHOLE_N: [[f64; 6]; 3] =
    [[13.0, 10.0, 9.0, 8.0, 8.0, 9.0], [11.7, 11.4, 8.8, 6.4, 7.2, 11.1], [10.9, 10.4, 9.1, 7.4, 7.0, 7.9]];
const WHOLE_Y_30: [f64; 6] = [-118.0, -110.0, -108.0, -102.0, -103.0, -79.0];
const WHOLE_L_30: [f64; 6] = [-22.0, -17.0, -12.0, -15.0, -21.0, -20.0];

/// C_Y, C_n and C_l, the whole airplane's then the fin's own, in stability axes about the tunnel's center:
/// `h` at `alpha` and `beta` in still air with its wash from a thrust of `tc` q S, no rates, the surfaces
/// at 0. The propeller's own force and torque aren't in it.
fn at(h: &Harness, alpha: f64, beta: f64, tc: f64) -> [Vec3; 2] {
    const SPEED: f64 = 27.4;
    const DENSITY: f64 = 1.225;
    let (a, b) = (alpha * DEG, beta * DEG);
    let center = [0.12 + (0.25 - THEIR_CENTER) * 1.514, 0.0, 0.0];
    let q_s = 0.5 * DENSITY * SPEED * SPEED * h.a.wing_area;
    let input = Input {
        point: center,
        velocity: scale([a.cos() * b.cos(), b.sin(), a.sin() * b.cos()], SPEED),
        rates: [0.0; 3],
        density: DENSITY,
        commands: Commands::default(),
        ground: None,
        thrust_n: tc * q_s,
        gradient: None,
    };
    let mut sc = h.scratch();
    let out = try_evaluate_with(&h.p, &h.settings, &input, Downwash::Instant, &mut sc).expect("evaluates");
    let turned = |force: Vec3, moment: Vec3| {
        let [roll, _, yaw] = moment.map(|m| m / (q_s * h.a.wing_span));
        [force[1] / q_s, yaw * a.cos() - roll * a.sin(), roll * a.cos() + yaw * a.sin()]
    };
    let (mut force, mut moment) = ([0.0; 3], [0.0; 3]);
    for (strip, r) in h.p.systems[FIN].strips.iter().zip(&sc.work[FIN].records) {
        let one = add(r.lift, r.drag);
        force = add(force, one);
        moment = add(moment, add(cross(sub(strip.reference, center), one), r.moment));
    }
    [turned(out.force, sub(out.moment, cross(center, out.force))), turned(force, moment)]
}

/// [`at`]'s change per degree of sideslip × 10,000, over [`BETA`] each way.
fn slopes(h: &Harness, alpha: f64, tc: f64) -> [Vec3; 2] {
    let (right, left) = (at(h, alpha, BETA, tc), at(h, alpha, -BETA, tc));
    std::array::from_fn(|i| std::array::from_fn(|j| 1e4 * (right[i][j] - left[i][j]) / (2.0 * BETA)))
}

#[test]
#[ignore = "the fin's yaw with power on beside TN D-7149's, reported only: by hand, in release, once"]
fn the_fin_with_power_on() {
    let (h, env) = (the_harness(), env());
    let ours: Vec<[[Vec3; 2]; 3]> = ALPHAS.map(|a| THRUSTS.map(|t| slopes(&h, a, t))).to_vec();
    println!("per degree of sideslip, times 10,000: ours | the full-size airplane's");
    for (i, alpha) in ALPHAS.iter().enumerate() {
        for (j, tc) in THRUSTS.iter().enumerate() {
            let [whole, fin] = ours[i][j];
            print!("  α {alpha:2}°, T/qS {tc:.2}: C_n {:+5.1} | {:+5.1}", whole[1], WHOLE_N[j][i]);
            let theirs = [Some(FINS_0[i]), None, Some(FINS_30[0][i])][j];
            print!(
                ", the fin's {:+5.1} | {}",
                fin[1],
                theirs.map_or("  -  ".into(), |v| format!("{v:+5.1}"))
            );
            print!("; C_Y {:+6.1}, C_l {:+5.1}", whole[0], whole[2]);
            if j == 2 {
                print!(" | {:+6.1}, {:+5.1}", WHOLE_Y_30[i], WHOLE_L_30[i])
            }
            println!();
        }
    }
    let gain = |i: usize| ours[i][2][1][1] / ours[i][0][1][1];
    println!(
        "\nthe fin's gain, 0.30 over 0, and that less the gain at α 0°: ours | theirs, by the points | by the curve"
    );
    let mut over = [[0; 2]; 2];
    for (i, alpha) in ALPHAS.iter().enumerate() {
        let theirs = FINS_30.map(|f| f[i] / FINS_0[i]);
        let (mine, its) = (gain(i) - gain(0), theirs.map(|g| g - FINS_30[0][0] / FINS_0[0]));
        println!(
            "  α {alpha:2}°: {:.2} | {:.2} | {:.2};  {mine:+.2} | {:+.2} | {:+.2}",
            gain(i),
            theirs[0],
            theirs[1],
            its[0],
            its[1]
        );
        for k in 0..2 {
            over[k][0] += usize::from(i >= 3 && its[k] - mine > 0.3);
            over[k][1] += usize::from(i >= 3 && mine - its[k] > 0.3);
        }
    }
    for (name, [theirs, ours]) in ["the points", "the curve"].iter().zip(over) {
        println!(
            "  by {name}, of α 12, 16 and 18°: theirs over ours by more than 0.3 at {theirs}, ours over theirs at {ours}"
        );
    }
    let (copy, _) = the_copy(&the_harness()).expect("the copy builds");
    println!("\n44a's own T/qS from the rudder's start");
    for (k, (flight, c, x)) in states(&copy, &env, 44).iter().enumerate().filter(|(k, _)| k % 5 == 0) {
        let f = copy.split(&env, &flight.state, c).expect("its forces");
        let thrust = copy.input(&env, &flight.state, c, &f).thrust_n;
        let q_s = 0.5 * 1.225 * x.eas * x.eas * copy.a.wing_area;
        println!("  {:.1} s: {:.2}", 0.1 * k as f64, thrust / q_s);
    }
}

/// With no thrust it's run 238's comparison: the same loads by another road.
#[test]
fn with_no_thrust_it_is_the_earlier_comparison() {
    // Run 238: α, then the whole C_Y, C_n and C_l, and the fin's own C_n.
    let run_238 = [
        (0.0, [-103.7, 15.9, -13.3], 21.2),
        (8.0, [-93.1, 11.9, -10.4], 15.3),
        (16.0, [-88.8, 8.2, -6.8], 7.5),
    ];
    for (alpha, whole, fin) in run_238 {
        let ours = slopes(&the_harness(), alpha, 0.0);
        for (a, b) in ours[0].iter().zip(whole) {
            assert!((a - b).abs() < 0.3, "α {alpha}: {a} {b}");
        }
        assert!((ours[1][1] - fin).abs() < 0.3, "α {alpha}: {} {fin}", ours[1][1]);
    }
}
