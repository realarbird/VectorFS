//! The strips against a rotary balance (docs/design/m7-strip-rotary-balance.md): NASA CR-3097's
//! model B, a 1/6.5-scale airplane with the 172's shape, held at an angle of attack and spun
//! about the wind. Static evaluations of the model at the same conditions, with no propeller.
//! Reported only, not a gate. Test-only.
use vfs_core::math::{DEG, Vec3, add, cross, scale, sub};

use super::evaluate::{Commands, Downwash, Failure, Input, Scratch, try_evaluate_with};
use super::flight::Harness;
use super::gate_h::the_harness;
use super::geometry::{FIN, TAIL, WING};

/// Ω b/2V: the report's nominal values at which its charts were read.
const RATES: [f64; 3] = [0.45, 0.65, 0.85];

/// One α's reads. The odd coefficients are half the difference between the clockwise read and
/// the counterclockwise one, which drops the model's and the tunnel's own asymmetry; negative
/// resists the rotation. The even ones are at no rotation, then the mean of the two directions
/// at 0.45 and 0.85.
struct Read {
    alpha: f64,
    /// Figures A1 and A2, by RATES.
    yaw: [f64; 3],
    roll: [f64; 3],
    /// Figure A67, the fin off.
    yaw_without_fin: [f64; 3],
    /// Figures A4, A6 and A3.
    normal: [f64; 3],
    axial: [f64; 3],
    pitch: [f64; 3],
}

const fn half([a, b, c]: [f64; 3], [x, y, z]: [f64; 3]) -> [f64; 3] {
    [0.5 * (x - a), 0.5 * (y - b), 0.5 * (z - c)]
}

/// The reads, counterclockwise then clockwise, in RATES' order.
#[rustfmt::skip]
const READS: [Read; 8] = [
    Read { alpha: 30.0, yaw: half([0.005, 0.011, 0.018], [-0.004, -0.014, -0.026]),
        roll: half([0.040, 0.075, 0.134], [-0.037, -0.081, -0.147]),
        yaw_without_fin: half([-0.001, 0.001, 0.001], [-0.002, -0.004, -0.006]),
        normal: [1.03, 1.18, 1.69], axial: [0.175, 0.165, 0.075], pitch: [-0.50, -0.64, -0.875] },
    Read { alpha: 40.0, yaw: half([0.005, 0.011, 0.025], [-0.006, -0.017, -0.035]),
        roll: half([0.039, 0.060, 0.101], [-0.036, -0.066, -0.106]),
        yaw_without_fin: half([0.006, 0.007, 0.014], [-0.008, -0.013, -0.022]),
        normal: [1.19, 1.35, 1.89], axial: [0.18, 0.17, 0.075], pitch: [-0.64, -0.80, -1.095] },
    Read { alpha: 50.0, yaw: half([0.004, 0.012, 0.035], [-0.007, -0.019, -0.044]),
        roll: half([0.027, 0.053, 0.088], [-0.031, -0.058, -0.092]),
        yaw_without_fin: half([0.009, 0.017, 0.025], [-0.014, -0.019, -0.032]),
        normal: [1.32, 1.51, 1.95], axial: [0.12, 0.145, 0.12], pitch: [-0.81, -1.00, -1.27] },
    Read { alpha: 55.0, yaw: half([0.003, 0.016, 0.042], [-0.002, -0.018, -0.049]),
        roll: half([0.025, 0.050, 0.076], [-0.023, -0.047, -0.075]),
        yaw_without_fin: half([0.011, 0.021, 0.031], [-0.014, -0.025, -0.035]),
        normal: [1.34, 1.52, 1.97], axial: [0.08, 0.095, 0.10], pitch: [-0.875, -1.07, -1.335] },
    Read { alpha: 60.0, yaw: half([0.004, 0.017, 0.046], [-0.004, -0.023, -0.052]),
        roll: half([0.022, 0.043, 0.063], [-0.016, -0.039, -0.066]),
        yaw_without_fin: half([0.013, 0.023, 0.036], [-0.015, -0.025, -0.038]),
        normal: [1.36, 1.57, 2.07], axial: [0.115, 0.10, 0.05], pitch: [-0.945, -1.16, -1.43] },
    Read { alpha: 70.0, yaw: half([0.012, 0.027, 0.050], [-0.010, -0.031, -0.064]),
        roll: half([0.013, 0.026, 0.040], [-0.008, -0.028, -0.043]),
        yaw_without_fin: half([0.018, 0.028, 0.037], [-0.019, -0.032, -0.047]),
        normal: [1.43, 1.67, 2.08], axial: [0.04, 0.04, 0.22], pitch: [-1.07, -1.26, -1.475] },
    Read { alpha: 80.0, yaw: half([0.019, 0.033, 0.058], [-0.018, -0.038, -0.061]),
        roll: half([0.004, 0.008, 0.013], [-0.001, -0.007, -0.014]),
        yaw_without_fin: half([0.023, 0.032, 0.046], [-0.027, -0.039, -0.045]),
        normal: [1.48, 1.76, 2.23], axial: [-0.055, 0.0, 0.295], pitch: [-1.19, -1.37, -1.56] },
    Read { alpha: 90.0, yaw: half([0.020, 0.037, 0.064], [-0.020, -0.037, -0.060]),
        roll: half([-0.009, -0.013, -0.021], [0.011, 0.015, 0.015]),
        yaw_without_fin: half([0.020, 0.029, 0.040], [-0.027, -0.035, -0.044]),
        normal: [1.50, 1.76, 2.33], axial: [-0.035, 0.0, 0.26], pitch: [-1.25, -1.45, -1.70] },
];

/// Figure A13 less figure A1: the yaw that 25° of right rudder adds in a left spin, where it's
/// the recovery's rudder, then in a right one, by RATES. Positive is to the right.
const RUDDER: [(f64, [f64; 3], [f64; 3]); 8] = [
    (30.0, [0.006, 0.010, 0.014], [0.009, 0.012, 0.016]),
    (40.0, [0.003, 0.005, 0.006], [0.005, 0.008, 0.008]),
    (50.0, [0.000, 0.001, 0.002], [0.004, 0.004, 0.007]),
    (55.0, [-0.002, -0.002, -0.003], [0.000, -0.001, 0.003]),
    (60.0, [-0.001, 0.000, -0.001], [0.001, 0.004, 0.004]),
    (70.0, [0.000, 0.001, -0.001], [0.004, 0.005, 0.004]),
    (80.0, [0.001, -0.002, 0.000], [0.003, 0.004, 0.003]),
    (90.0, [0.000, 0.000, -0.004], [0.001, 0.002, 0.000]),
];

/// The model at one condition: the forces C_A, C_Y and C_N, the moments C_l, C_m and C_n about
/// the MAC's quarter chord at the datum's height, and C_n and C_m by the wing, tail, fin and body.
#[derive(Debug, Clone, Copy)]
pub(super) struct Held {
    axial: f64,
    pub(super) side: f64,
    normal: f64,
    pub(super) moment: Vec3,
    pub(super) yaw: [f64; 4],
    pub(super) pitch: [f64; 4],
    /// C_N by the wing alone.
    pub(super) wing_normal: f64,
}

/// The tunnel's fin at `alpha`°, by RATES: figure A1 less A67.
pub(super) fn their_fin(alpha: f64) -> [f64; 3] {
    let r = READS.iter().find(|r| r.alpha == alpha).expect("it's read there");
    std::array::from_fn(|i| r.yaw[i] - r.yaw_without_fin[i])
}

/// The tunnel's whole C_m at `alpha`°, at no rotation, 0.45 and 0.85.
pub(super) fn their_pitch(alpha: f64) -> [f64; 3] {
    READS.iter().find(|r| r.alpha == alpha).expect("it's read there").pitch
}

/// `h` at `alpha` in still air away from the ground, turning clockwise at `rate` = Ω b/2V about
/// the wind through the quarter chord (the report's spin radius 0), with no propeller.
pub(super) fn held(
    h: &Harness,
    alpha: f64,
    rate: f64,
    commands: Commands,
    sc: &mut Scratch,
) -> Result<Held, Failure> {
    held_beside(h, alpha, 0.0, rate, commands, sc)
}

/// [`held`] with the quarter chord also moving to the right at `side` of the wind's speed, as it does
/// when the axis passes beside it.
pub(super) fn held_beside(
    h: &Harness,
    alpha: f64,
    side: f64,
    rate: f64,
    commands: Commands,
    sc: &mut Scratch,
) -> Result<Held, Failure> {
    let (sin, cos) = (vfs_core::fdlibm::oracle::sin(alpha), vfs_core::fdlibm::oracle::cos(alpha));
    held_along(h, [cos, side, sin], [cos, 0.0, sin], rate, commands, sc)
}

/// [`held`] at a sideslip, turning about the wind itself: + is wind from the right.
pub(super) fn held_in_sideslip(
    h: &Harness,
    [alpha, beta]: [f64; 2],
    rate: f64,
    commands: Commands,
    sc: &mut Scratch,
) -> Result<Held, Failure> {
    use vfs_core::fdlibm::oracle::{cos, sin};
    let wind = [cos(alpha) * cos(beta), sin(beta), sin(alpha) * cos(beta)];
    held_along(h, wind, wind, rate, commands, sc)
}

fn held_along(
    h: &Harness,
    velocity: Vec3,
    along: Vec3,
    rate: f64,
    commands: Commands,
    sc: &mut Scratch,
) -> Result<Held, Failure> {
    const SPEED: f64 = 25.0;
    const DENSITY: f64 = 1.225;
    let center = [h.p.reference.mean_point[0], 0.0, 0.0];
    let input = Input {
        point: center,
        velocity: scale(velocity, SPEED),
        rates: scale(along, rate * 2.0 * SPEED / h.a.wing_span),
        density: DENSITY,
        commands,
        ground: None,
        thrust_n: 0.0,
        gradient: None,
    };
    let out = try_evaluate_with(&h.p, &h.settings, &input, Downwash::Instant, sc)?;
    let qs = 0.5 * DENSITY * SPEED * SPEED * h.a.wing_area;
    let (b, c) = (h.a.wing_span, h.a.chord);
    let about = sub(out.moment, cross(center, out.force));
    let (mut yaw, mut pitch, mut wing_normal) = ([0.0; 4], [0.0; 4], 0.0);
    for k in [WING, TAIL, FIN] {
        for (strip, r) in h.p.systems[k].strips.iter().zip(&sc.work[k].records) {
            let one = add(cross(sub(strip.reference, center), add(r.lift, r.drag)), r.moment);
            yaw[k] += one[2] / (qs * b);
            pitch[k] += one[1] / (qs * c);
            if k == WING {
                wing_normal -= (r.lift[2] + r.drag[2]) / qs;
            }
        }
    }
    let total = about[2] / (qs * b);
    yaw[3] = total - yaw[0] - yaw[1] - yaw[2];
    pitch[3] = about[1] / (qs * c) - pitch[0] - pitch[1] - pitch[2];
    Ok(Held {
        axial: -out.force[0] / qs,
        side: out.force[1] / qs,
        normal: -out.force[2] / qs,
        moment: [about[0] / (qs * b), about[1] / (qs * c), total],
        yaw,
        pitch,
        wing_normal,
    })
}

/// `h` against the reads, surfaces neutral.
fn against(h: &Harness, sc: &mut Scratch) {
    let neutral = Commands::default();
    println!("odd in the rotation, model | tunnel; negative resists it");
    println!(
        "   α  Ωb/2V       C_n             C_n, no fin          C_l         wing     tail     fin     body"
    );
    for r in &READS {
        for (i, rate) in RATES.into_iter().enumerate() {
            match held(h, r.alpha * DEG, rate, neutral, sc) {
                Ok(m) => println!(
                    "{:4.0}  {rate:.2}  {:+.4} | {:+.4}  {:+.4} | {:+.4}  {:+.4} | {:+.4}  {}",
                    r.alpha,
                    m.moment[2],
                    r.yaw[i],
                    m.moment[2] - m.yaw[FIN],
                    r.yaw_without_fin[i],
                    m.moment[0],
                    r.roll[i],
                    m.yaw.map(|v| format!("{v:+.4}")).join("  ")
                ),
                Err(e) => println!("{:4.0}  {rate:.2}  no result: {e}", r.alpha),
            }
        }
    }
    println!("\neven in the rotation, model | tunnel; C_A positive aft");
    println!("   α  Ωb/2V      C_N            C_A            C_m");
    for r in &READS {
        for (i, rate) in [0.0, 0.45, 0.85].into_iter().enumerate() {
            match held(h, r.alpha * DEG, rate, neutral, sc) {
                Ok(m) => println!(
                    "{:4.0}  {rate:.2}  {:+.3} | {:+.3}  {:+.3} | {:+.3}  {:+.3} | {:+.3}",
                    r.alpha, m.normal, r.normal[i], m.axial, r.axial[i], m.moment[1], r.pitch[i]
                ),
                Err(e) => println!("{:4.0}  {rate:.2}  no result: {e}", r.alpha),
            }
        }
    }
}

/// The run: reported only.
#[test]
#[ignore = "the strips against NASA CR-3097's rotary balance, reported only: by hand, in release, once, its output committed before it's read"]
fn the_strips_against_the_rotary_balance() {
    let h = the_harness();
    let mut sc = h.scratch();
    let neutral = Commands::default();
    println!("the strips, no propeller, surfaces neutral; CR-3097's model B; Ω b/2V clockwise\n");
    against(&h, &mut sc);
    println!(
        "\nC_n that full right rudder adds: the model's 16.2° | the tunnel's 25°; positive is to the right"
    );
    println!("   α   left spin at 0.45, 0.65, 0.85                    right spin");
    let right = Commands { rudder: right_rudder(&h, &mut sc), ..neutral };
    for (alpha, left, clockwise) in RUDDER {
        let mut row = |side: f64, tunnel: [f64; 3]| {
            RATES
                .into_iter()
                .zip(tunnel)
                .map(|(rate, t)| {
                    let of = |c, sc: &mut Scratch| held(&h, alpha * DEG, side * rate, c, sc);
                    match (of(right, &mut sc), of(neutral, &mut sc)) {
                        (Ok(a), Ok(b)) => format!("{:+.4} | {t:+.3}", a.moment[2] - b.moment[2]),
                        _ => "no result".into(),
                    }
                })
                .collect::<Vec<_>>()
                .join("  ")
        };
        println!("{alpha:4.0}   {}   {}", row(-1.0, left), row(1.0, clockwise));
    }
    println!("\nthe wing's section alone, its polar: C_N and C_A on its own chord");
    let polar = &h.p.polars[h.p.systems[WING].strips[0].polar];
    for deg in [16.0, 18.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0_f64] {
        let c = polar.at(deg * DEG);
        let (sin, cos) = (vfs_core::fdlibm::oracle::sin(deg * DEG), vfs_core::fdlibm::oracle::cos(deg * DEG));
        println!("{deg:5.0}  C_N {:+.3}  C_A {:+.3}", c.cl * cos + c.cd * sin, c.cd * cos - c.cl * sin);
    }
}

/// The chordwise force past the stall of NACA TN 3361's 0012, positive aft: c_d cos α − c_l sin α
/// from its figures 3(b) at 26, 28 and 32° and 1 from 45°, at R 1.8 × 10⁶, by eye. Good to about
/// 0.02 to 32° and 0.05 beyond.
const MEASURED: [(f64, f64); 7] =
    [(26.0, 0.036), (28.0, 0.054), (32.0, 0.050), (45.0, 0.01), (60.0, -0.02), (75.0, -0.065), (90.0, -0.08)];

/// (c_n, c_a) on the chord, c_a positive aft, at `a` from a lift and drag.
fn on_chord(a: f64, cl: f64, cd: f64) -> (f64, f64) {
    let (sin, cos) = (vfs_core::fdlibm::oracle::sin(a), vfs_core::fdlibm::oracle::cos(a));
    (cl * cos + cd * sin, cd * cos - cl * sin)
}

/// The trainer with only its wing's chordwise force changed, from its last measured lift point
/// (20.5°) to 90°: to MEASURED from 26°, linear between. Its force normal to the chord and its
/// moment stand. For this test alone: the 0012's isn't the 2412's.
fn with_the_measured_chordwise_force() -> Harness {
    let mut h = the_harness();
    let i = h.p.systems[WING].strips[0].polar;
    let t = &h.d.polars[i];
    let axial = |k: usize| on_chord(t.alpha_rad[k], t.cl[k], t.cd[k]).1;
    let first = t.alpha_rad.iter().rposition(|&a| a < 20.6 * DEG).expect("a node before 20.6°");
    let mut nodes = vec![(t.alpha_rad[first] / DEG, axial(first))];
    nodes.extend(MEASURED);
    let (mut cl, mut cd) = (t.cl.clone(), t.cd.clone());
    for k in first + 1..t.alpha_rad.len() {
        let a = t.alpha_rad[k];
        let deg = a / DEG;
        if deg > 90.0 + 1e-9 {
            break;
        }
        let j = nodes.iter().rposition(|n| n.0 <= deg).expect("past the first").min(nodes.len() - 2);
        let ((x0, y0), (x1, y1)) = (nodes[j], nodes[j + 1]);
        let by = y0 + (y1 - y0) * (deg - x0) / (x1 - x0) - axial(k);
        cl[k] -= by * vfs_core::fdlibm::oracle::sin(a);
        cd[k] += by * vfs_core::fdlibm::oracle::cos(a);
    }
    let polar = super::section::Polar::new(&t.alpha_rad, &cl, &cd, &t.cm_quarter_chord);
    h.p.polars[i] = polar.expect("the table's own angles");
    h
}

/// The second run, on what the first showed: reported only.
#[test]
#[ignore = "the rotary balance with the wing's chordwise force from TN 3361, reported only: by hand, in release, once, its output committed before it's read"]
fn the_rotary_balance_with_the_measured_chordwise_force() {
    let h = with_the_measured_chordwise_force();
    let mut sc = h.scratch();
    println!(
        "the strips, the wing's chordwise force past 20.5° from TN 3361's 0012; else as the first run\n"
    );
    against(&h, &mut sc);
}

/// Only the chordwise force changes, and only between 20.5 and 90°.
#[test]
fn the_measured_chordwise_force_changes_nothing_else() {
    let (old, new) = (the_harness(), with_the_measured_chordwise_force());
    let i = old.p.systems[WING].strips[0].polar;
    for k in 0..old.p.polars.len() {
        assert_eq!(old.p.polars[k] == new.p.polars[k], k != i);
    }
    let read = |h: &Harness, deg: f64| {
        let c = h.p.polars[i].at(deg * DEG);
        (on_chord(deg * DEG, c.cl, c.cd), c.cm)
    };
    for deg in [-60.0, 0.0, 10.0, 16.0, 20.0, 95.0, 120.0] {
        assert_eq!(read(&old, deg), read(&new, deg), "{deg}");
    }
    for (deg, axial) in MEASURED {
        let (a, b) = (read(&old, deg), read(&new, deg));
        assert!((a.0.0 - b.0.0).abs() < 1e-3 && a.1 == b.1, "{deg}: {a:?} {b:?}");
        assert!((b.0.1 - axial).abs() < 5e-3, "{deg}: {b:?} {axial}");
    }
}

/// The rudder command that yaws the model right at α 5°, not turning.
fn right_rudder(h: &Harness, sc: &mut Scratch) -> f64 {
    let mut yaw = |rudder| {
        let c = Commands { rudder, ..Commands::default() };
        held(h, 5.0 * DEG, 0.0, c, sc).expect("an attached state").moment[2]
    };
    if yaw(1.0) > yaw(-1.0) { 1.0 } else { -1.0 }
}

/// The conventions, at an attached state: right rudder is the airplane's own (+1), a clockwise
/// turn is resisted in roll, its mirror gives the mirrored moments, and with no turn there's no
/// roll or yaw.
#[test]
fn the_conventions_hold_where_the_flow_is_attached() {
    let h = the_harness();
    let mut sc = h.scratch();
    assert_eq!(right_rudder(&h, &mut sc), 1.0);
    let mut at = |rate| held(&h, 5.0 * DEG, rate, Commands::default(), &mut sc).unwrap();
    let (one, two, still) = (at(0.05), at(-0.05), at(0.0));
    assert!(one.moment[0] < -0.01, "{one:?}");
    for (a, b) in [
        (one.moment[0], -two.moment[0]),
        (one.moment[1], two.moment[1]),
        (one.moment[2], -two.moment[2]),
        (one.normal, two.normal),
        (one.axial, two.axial),
        (one.side, -two.side),
        (one.yaw.iter().sum(), one.moment[2]),
        (still.moment[0], 0.0),
        (still.moment[2], 0.0),
    ] {
        assert!((a - b).abs() < 1e-9, "{a} {b}: {one:?} {two:?} {still:?}");
    }
    assert!(still.normal > 0.3 && still.moment[1].abs() < 0.5, "{still:?}");
}

/// The half-differences keep the charts' sign: at every α but 90°, where the roll drives, the
/// tunnel's rotation is resisted in yaw and roll at 0.85.
#[test]
fn the_reads_resist_the_rotation() {
    for r in &READS {
        assert!(r.yaw[2] < 0.0 && r.yaw_without_fin[2] < 0.0, "α {}", r.alpha);
        assert_eq!(r.roll[2] < 0.0, r.alpha < 90.0, "α {}", r.alpha);
    }
}

/// Report 586's 2412 at 0.08 and 0.17 million: the lift.
const SLOW_LIFT: [(f64, f64); 7] =
    [(8.9, 0.97), (10.6, 1.01), (12.9, 0.97), (14.9, 0.935), (17.2, 0.885), (21.3, 0.83), (27.2, 0.82)];
/// And its chordwise force: Report 586's drag to the peak, then CR-3246's figure 9.
const SLOW_FORCE: [(f64, f64); 9] = [
    (8.9, -0.116),
    (10.6, -0.13),
    (14.5, 0.0),
    (16.0, 0.045),
    (20.0, 0.056),
    (27.0, 0.055),
    (30.0, 0.043),
    (35.0, 0.037),
    (45.0, -0.025),
];

fn along(nodes: &[(f64, f64)], x: f64) -> f64 {
    let j = nodes.iter().rposition(|n| n.0 <= x).expect("past the first").min(nodes.len() - 2);
    let ((x0, y0), (x1, y1)) = (nodes[j], nodes[j + 1]);
    y0 + (y1 - y0) * (x - x0) / (x1 - x0)
}

/// `h` with its wing's section put on 0.5° nodes from 6.5 to 110°, and there `force(deg, c_n, c_a)`
/// in place of its (c_n, c_a) on the chord.
fn with_the_section(h: &Harness, force: impl Fn(f64, f64, f64) -> (f64, f64)) -> Harness {
    let mut d = h.d.clone();
    let i = h.p.systems[WING].strips[0].polar;
    let (old, polar) = (h.d.polars[i].clone(), &h.p.polars[i]);
    let new = &mut d.polars[i];
    for column in [&mut new.alpha_rad, &mut new.cl, &mut new.cd, &mut new.cm_quarter_chord] {
        column.clear();
    }
    let mut push = |a: f64, cl: f64, cd: f64, cm: f64| {
        new.alpha_rad.push(a);
        new.cl.push(cl);
        new.cd.push(cd);
        new.cm_quarter_chord.push(cm);
    };
    let kept = |k: &usize| (old.alpha_rad[*k], old.cl[*k], old.cd[*k], old.cm_quarter_chord[*k]);
    let within = |a: f64| (6.5 * DEG - 1e-9..=110.0 * DEG + 1e-9).contains(&a);
    let split = old.alpha_rad.iter().position(|&a| a >= 6.5 * DEG - 1e-9).expect("a node past 6.5°");
    for (a, cl, cd, cm) in (0..split).map(|k| kept(&k)) {
        push(a, cl, cd, cm);
    }
    for n in 13..=220 {
        let deg = 0.5 * f64::from(n);
        let a = deg * DEG;
        let c = polar.at(a);
        let (c_n, c_a) = on_chord(a, c.cl, c.cd);
        let (c_n, c_a) = force(deg, c_n, c_a);
        let (sin, cos) = (vfs_core::fdlibm::oracle::sin(a), vfs_core::fdlibm::oracle::cos(a));
        push(a, c_n * cos - c_a * sin, c_n * sin + c_a * cos, c.cm);
    }
    for (a, cl, cd, cm) in (split..old.alpha_rad.len()).map(|k| kept(&k)).filter(|n| !within(n.0)) {
        push(a, cl, cd, cm);
    }
    let mut out = Harness::new(h.a.clone(), d).expect("a definition the evaluator takes");
    (out.settings, out.propeller) = (h.settings, h.propeller);
    out
}

/// m7-wing-in-the-turn.md's step 3, from its patch: the wing's 2412 at the tunnel's Reynolds number. The solver's peak is the first one, 10.6°, not
/// the plate's lift at 45°.
pub(super) fn at_the_tunnels_scale(h: &Harness) -> Harness {
    let i = h.p.systems[WING].strips[0].polar;
    let of = |deg: f64| {
        let a = deg * DEG;
        let c = h.p.polars[i].at(a);
        (c.cl, on_chord(a, c.cl, c.cd))
    };
    let (start, end) = (of(6.5), of(45.0).1.0);
    let lift: Vec<_> = std::iter::once((6.5, start.0)).chain(SLOW_LIFT).collect();
    let pull: Vec<_> = std::iter::once((6.5, start.1.1)).chain(SLOW_FORCE).collect();
    let square = |deg: f64| {
        let (sin, cos) = (vfs_core::fdlibm::oracle::sin(deg * DEG), vfs_core::fdlibm::oracle::cos(deg * DEG));
        // c_n from the lift and the force along the chord.
        (along(&lift, deg) + along(&pull, deg) * sin) / cos
    };
    let last = SLOW_LIFT[6].0;
    let mut out = with_the_section(h, |deg, c_n, c_a| match deg {
        _ if deg >= 45.0 => (c_n, c_a),
        _ if deg <= last => (square(deg), along(&pull, deg)),
        _ => (along(&[(last, square(last)), (45.0, end)], deg), along(&pull, deg)),
    });
    let polar = &mut out.p.polars[i];
    polar.alpha_max = 10.5 * DEG;
    polar.cl_max = polar.at(10.5 * DEG).cl;
    out
}
