//! Our loads in sideslip beside a full-size high-wing single's, NASA TN D-7149
//! (docs/design/m7-sideslip-at-full-scale.md). Static and reported only.
use super::super::spin_diagnosis::{Air, STEADY, still};
use super::skid::{Four, Loads, loads};
use super::*;
use crate::strips::evaluate::Downwash;

/// α, °; then C_Y, C_n and C_l per degree of sideslip, times 10,000: the whole airplane's and the
/// one's without its fin. Stability axes, about 13.7% of the mean chord. Read from figures 13(a)
/// and 16(a).
const MEASURED: [(f64, [[f64; 2]; 3]); 6] = [
    (0.0, [[-94.0, -55.0], [13.0, -6.0], [-16.0, -10.0]]),
    (4.0, [[-94.0, -58.0], [10.0, -6.0], [-15.0, -12.0]]),
    (8.0, [[-90.0, -61.0], [9.0, -4.0], [-13.0, -13.0]]),
    (12.0, [[-89.0, -69.0], [8.0, -2.0], [-17.0, -14.0]]),
    (16.0, [[-89.0, -77.0], [8.0, 1.0], [-21.0, -18.0]]),
    (18.0, [[-87.0, -77.0], [9.0, 2.0], [-26.0, -20.0]]),
];
const BETA: f64 = 8.0;
/// Where the tunnel took its moments, in mean chords from the leading edge.
const THEIR_CENTER: f64 = 0.137;

/// One state's C_Y, C_n and C_l, whole and without the fin, in the tunnel's axes.
fn theirs(x: &Loads, alpha: f64, span: f64) -> [[f64; 2]; 3] {
    // The tunnel's center on ours: from the wing's quarter chord, at the datum's height.
    let center = 0.12 + (0.25 - THEIR_CENTER) * 1.514;
    let (arm_x, arm_z) = (x.cg[0] - center, x.cg[2]);
    let turned = |part: Four| -> [f64; 3] {
        let [roll, _, yaw, side] = part;
        let (roll, yaw) = (roll - arm_z * side / span, yaw + arm_x * side / span);
        [side, yaw * alpha.cos() - roll * alpha.sin(), roll * alpha.cos() + yaw * alpha.sin()]
    };
    // The wing's, the tail's, the fin's and the body's; the propeller's and the torque are left out.
    let parts: [[f64; 3]; 4] = std::array::from_fn(|k| turned(x.parts[k]));
    std::array::from_fn(|i| {
        let whole: f64 = parts.iter().map(|p| p[i]).sum();
        [whole, whole - parts[2][i]]
    })
}

#[test]
#[ignore = "our sideslip beside TN D-7149's, reported only: by hand, in release, once"]
fn our_sideslip_beside_a_full_size_airplane_s() {
    let (h, env) = (the_harness(), env());
    let level = condition(70.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    let (base, _, _) = trim_strips(&h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");
    println!(
        "per degree of sideslip, times 10,000; ours | the full-size airplane's; whole, then without the fin"
    );
    let mut kept = vec![];
    for (alpha, measured) in MEASURED {
        let at = |beta: f64| {
            let air = Air { eas_kt: 53.3, beta: beta * DEG, ..STEADY };
            let mut x = still(&h, &env, &base, &air, alpha * DEG).expect("the static state");
            x.s.surfaces = [0.0; 4];
            x.memory = h.initial_memory(&env, &x.s, &x.c, &mut h.scratch()).expect("its memory");
            theirs(&loads(&h, &env, &x.s, &x.c, Downwash::Lagged(&x.memory)), alpha * DEG, h.a.wing_span)
        };
        let (right, left) = (at(BETA), at(-BETA));
        let ours: [[f64; 2]; 3] =
            std::array::from_fn(|i| std::array::from_fn(|j| 1e4 * (right[i][j] - left[i][j]) / (2.0 * BETA)));
        let show = |x: &[[f64; 2]; 3]| {
            let one = |name: &str, v: [f64; 2]| format!("{name} {:+6.1} {:+6.1}", v[0], v[1]);
            [one("C_Y", x[0]), one("C_n", x[1]), one("C_l", x[2])].join("  ")
        };
        let fin = |x: &[[f64; 2]; 3]| x[1][0] - x[1][1];
        println!(
            "  α {alpha:2}°: {} | {}; the fin's C_n {:+.1} | {:+.1}",
            show(&ours),
            show(&measured),
            fin(&ours),
            fin(&measured)
        );
        kept.push([fin(&ours), fin(&measured)]);
    }
    let share = |j: usize| kept[4][j] / kept[0][j];
    println!("the fin keeps {:.2} of its C_n from α 0 to 16°, against {:.2}", share(0), share(1));
}
