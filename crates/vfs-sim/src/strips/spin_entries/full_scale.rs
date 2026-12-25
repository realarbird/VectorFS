//! Our loads in sideslip beside a full-size high-wing single's, NASA TN D-7149
//! (docs/design/m7-sideslip-at-full-scale.md). Static and reported only.
use super::super::revision2::{harness, with_the_tables};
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
pub(super) const THEIR_CENTER: f64 = 0.137;

/// One state's C_Y, C_n and C_l, whole and without the fin, about a tunnel's center, in mean
/// chords from the leading edge, in axes turned by `alpha` from the body's.
pub(super) fn theirs(x: &Loads, their_center: f64, alpha: f64, span: f64) -> [[f64; 2]; 3] {
    // The tunnel's center on ours: from the wing's quarter chord, at the datum's height.
    let center = 0.12 + (0.25 - their_center) * 1.514;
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

/// Ours at `alpha`, °, on [`MEASURED`]'s scale: the change over 8° of sideslip each way.
fn ours_at(h: &Harness, env: &EnvironmentSnapshot, base: &Flight, alpha: f64) -> [[f64; 2]; 3] {
    let at = |beta: f64| {
        let air = Air { eas_kt: 53.3, beta: beta * DEG, ..STEADY };
        let mut x = still(h, env, base, &air, alpha * DEG).expect("the static state");
        x.s.surfaces = [0.0; 4];
        x.memory = h.initial_memory(env, &x.s, &x.c, &mut h.scratch()).expect("its memory");
        let x = loads(h, env, &x.s, &x.c, Downwash::Lagged(&x.memory));
        theirs(&x, THEIR_CENTER, alpha * DEG, h.a.wing_span)
    };
    let (right, left) = (at(BETA), at(-BETA));
    std::array::from_fn(|i| std::array::from_fn(|j| 1e4 * (right[i][j] - left[i][j]) / (2.0 * BETA)))
}

#[test]
#[ignore = "the second profile revision's gate R5: by hand, in release, once"]
fn revision_2_r5_beside_the_full_size_airplane() {
    let (h, env) = (harness(with_the_tables), env());
    let level = condition(70.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    let (base, _, _) = trim_strips(&h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");
    let mut failures = vec![];
    for (alpha, measured) in MEASURED {
        let ours = ours_at(&h, &env, &base, alpha);
        let (side, yaw) = (ours[0][0] - measured[0][0], ours[1][0] - measured[1][0]);
        println!(
            "R5: α {alpha:2}°: C_Y {:+.1} ({side:+.1} of 12), C_n {:+.1} ({yaw:+.2} of 4)",
            ours[0][0], ours[1][0]
        );
        if !(side.abs() <= 12.0 && yaw.abs() <= 4.0) {
            failures.push(alpha);
        }
    }
    assert!(failures.is_empty(), "R5 fails at α {failures:?}");
}

#[test]
#[ignore = "our sideslip beside TN D-7149's, reported only: by hand, in release, once"]
fn our_sideslip_beside_a_full_size_airplane_s() {
    let (h, env) = (before_the_tables(), env());
    let level = condition(70.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    let (base, _, _) = trim_strips(&h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");
    println!(
        "per degree of sideslip, times 10,000; ours | the full-size airplane's; whole, then without the fin"
    );
    let mut kept = vec![];
    for (alpha, measured) in MEASURED {
        let ours = ours_at(&h, &env, &base, alpha);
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

/// α, °; then C_n and C_l at 10° of sideslip and no rotation, times 1,000: a small high-wing
/// model's, NASA CR-3201's figures A7 and A8, by eye. Body axes, 21.6% of the mean chord.
const PAST_THE_STALL: [(f64, &str, &str); 12] = [
    (18.0, "+11", "-25"),
    (20.0, "+11", "-25"),
    (25.0, "+19", "-25"),
    (30.0, "+23 to +26", "-20 to -25"),
    (35.0, "+23 to +26", "-20 to -25"),
    (40.0, "+23 to +26", "-20 to -25"),
    (45.0, "+15 to +17", "-20"),
    (50.0, "+15 to +17", "-20"),
    (60.0, "+7 to +21", "-20 to -30"),
    (70.0, "0 to -9", "-25 to -40"),
    (80.0, "0 to -9", "-25 to -40"),
    (90.0, "0 to -9", "-25 to -40"),
];

#[test]
#[ignore = "our sideslip beside CR-3201's, reported only: by hand, in release, once"]
fn our_sideslip_past_the_stall_beside_a_small_model_s() {
    const BETA: f64 = 10.0;
    let (h, env) = (before_the_tables(), env());
    let level = condition(70.0, super::super::gate_h::LIGHT_FUEL, 0.0);
    let (base, _, _) = trim_strips(&h, &env, &level, 0.0, &mut h.scratch()).expect("it trims");
    println!("per degree of sideslip, times 10,000: ours, whole, then without the fin | the small model's");
    for (alpha, yaw, roll) in PAST_THE_STALL {
        let at = |beta: f64| {
            let air = Air { eas_kt: 53.3, beta: beta * DEG, ..STEADY };
            let mut x = still(&h, &env, &base, &air, alpha * DEG).expect("the static state");
            x.s.surfaces = [0.0; 4];
            x.memory = h.initial_memory(&env, &x.s, &x.c, &mut h.scratch()).expect("its memory");
            let x = loads(&h, &env, &x.s, &x.c, Downwash::Lagged(&x.memory));
            theirs(&x, 0.216, 0.0, h.a.wing_span)
        };
        let (right, left) = (at(BETA), at(-BETA));
        let ours: [[f64; 2]; 3] =
            std::array::from_fn(|i| std::array::from_fn(|j| 1e4 * (right[i][j] - left[i][j]) / (2.0 * BETA)));
        println!(
            "  α {alpha:2}°: C_n {:+6.1} {:+6.1} | {yaw:<10}  C_l {:+6.1} {:+6.1} | {roll}",
            ours[1][0], ours[1][1], ours[2][0], ours[2][1]
        );
    }
}
