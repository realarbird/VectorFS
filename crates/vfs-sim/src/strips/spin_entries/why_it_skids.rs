//! Why our spins keep the wind on the outside where the recorded one swung through
//! (docs/design/m7-why-it-skids.md). Static loads on states already flown, reported only.
use vfs_core::math::{Vec3, add, cross, mat_vec, scale, sub};

use super::super::evaluate::{Commands, Downwash};
use super::super::explore7::with_air;
use super::super::flight::{AddedYaw, with_added_yaw};
use super::super::gate_h::{FULL_FUEL, LIGHT_FUEL};
use super::super::geometry::{FIN, TAIL, WING};
use super::super::rotary::{at_the_tunnels_scale, held_in_sideslip};
use super::no_aileron::h_seen;
use super::one_change::Edit;
use super::skid::rates;
use super::utility::{TWO_ABOARD_FUEL, loaded};
use super::*;

const GRAVITY: f64 = 9.80665;
pub(super) const PARTS: [&str; 6] = ["wing, root half", "wing, tip half", "tail", "fin", "body", "propeller"];

/// The airframe's force and moment by [`PARTS`], N and N m, about the CG, and what makes coefficients
/// of them: q S, the span and the chord.
pub(super) struct Air {
    pub(super) force: [Vec3; 6],
    pub(super) moment: [Vec3; 6],
    qs: f64,
    span: f64,
    chord: f64,
    mass: f64,
    inertia: vfs_core::math::Mat3,
}

impl Air {
    pub(super) fn at(
        h: &Harness,
        env: &EnvironmentSnapshot,
        s: &SimulationState,
        c: &Controls,
        d: Downwash,
    ) -> Self {
        let mut sc = h.scratch();
        let (f, _) = h.forces(env, s, c, d, &mut sc).expect("evaluates");
        let own = h.split(env, s, c).expect("splits");
        let (mut force, mut moment) = ([[0.0; 3]; 6], [[0.0; 3]; 6]);
        for k in [WING, TAIL, FIN] {
            for (strip, r) in h.p.systems[k].strips.iter().zip(&sc.work[k].records) {
                let i = match k {
                    WING => usize::from(strip.reference[1].abs() > 0.25 * h.a.wing_span),
                    TAIL => 2,
                    _ => 3,
                };
                let push = add(r.lift, r.drag);
                force[i] = add(force[i], push);
                moment[i] = add(moment[i], add(cross(sub(strip.reference, f.cg), push), r.moment));
            }
        }
        (force[5], moment[5]) = (own.force, own.moment);
        let rest = |all: Vec3, by: &[Vec3; 6]| by.iter().fold(all, |left, part| sub(left, *part));
        (force[4], moment[4]) = (rest(f.force, &force), rest(f.moment, &moment));
        let qs = 0.5 * f.atmosphere.density * f.tas * f.tas * h.a.wing_area;
        Self { force, moment, qs, span: h.a.wing_span, chord: h.a.chord, mass: f.mass, inertia: f.inertia }
    }

    pub(super) fn whole(by: &[Vec3; 6]) -> Vec3 {
        by.iter().fold([0.0; 3], |all, part| add(all, *part))
    }

    /// C_Y, C_l, C_m and C_n, the sideways ones its way.
    pub(super) fn coefficients(&self, force: Vec3, moment: Vec3, side: f64) -> [f64; 4] {
        let (roll, yaw) = (self.qs * self.span, self.qs * self.span);
        [
            side * force[1] / self.qs,
            side * moment[0] / roll,
            moment[1] / (self.qs * self.chord),
            side * moment[2] / yaw,
        ]
    }

    pub(super) fn by_part(&self, i: usize, side: f64) -> [f64; 4] {
        self.coefficients(self.force[i], self.moment[i], side)
    }

    /// The moment a turn at `w` asks for to stay as it is.
    pub(super) fn asked(&self, w: Vec3) -> Vec3 {
        cross(w, mat_vec(self.inertia, w))
    }
}

fn four(v: [f64; 4]) -> String {
    format!("{:+.3} {:+.4} {:+.3} {:+.4}", v[0], v[1], v[2], v[3])
}

/// A steady turn about the vertical: the speed, m/s, α, the bank and the pitch angle, and what's left over
/// in C_l and C_n, its way.
#[derive(Clone, Copy)]
struct Steady {
    x: [f64; 4],
    left_over: [f64; 2],
}

/// The body's rates and its air for a steady turn.
fn turning(s: &SimulationState, x: [f64; 4], beta: f64, turn: f64) -> (SimulationState, Vec3, Vec3) {
    let [tas, alpha, bank, pitch] = x;
    let down = [-pitch.sin(), pitch.cos() * bank.sin(), pitch.cos() * bank.cos()];
    let w = scale(down, turn);
    (with_air(s, tas, alpha, beta, w), down, w)
}

/// One α of a steady turn: the speed, bank and pitch angle that balance the three forces, and what's left
/// over in C_m, C_l and C_n.
#[derive(Clone, Copy)]
struct Tried {
    x: [f64; 4],
    pitch: f64,
    left_over: [f64; 2],
}

/// The turn a state is held in: the sideslip and the turn rate, rad and rad/s.
struct Turn<'a> {
    h: &'a Harness,
    env: &'a EnvironmentSnapshot,
    s: &'a SimulationState,
    c: &'a Controls,
    beta: f64,
    rate: f64,
}

impl Turn<'_> {
    /// The three accelerations left over, then C_m, C_l and C_n.
    fn off(&self, x: [f64; 4]) -> ([f64; 3], f64, [f64; 2]) {
        let (beta, side) = (self.beta, self.rate.signum());
        let (s, down, w) = turning(self.s, x, beta, self.rate);
        let air = Air::at(self.h, self.env, &s, self.c, Downwash::Instant);
        let [tas, alpha, ..] = x;
        let v = [tas * alpha.cos() * beta.cos(), tas * beta.sin(), tas * alpha.sin() * beta.cos()];
        let push = scale(Air::whole(&air.force), 1.0 / air.mass);
        let a = sub(add(push, scale(down, GRAVITY)), cross(w, v));
        let m = sub(Air::whole(&air.moment), air.asked(w));
        let qsb = air.qs * air.span;
        (a, m[1] / (air.qs * air.chord), [side * m[0] / qsb, side * m[2] / qsb])
    }

    /// The forces balanced at the guess's α by its speed, bank and pitch angle, by Newton's method.
    fn forces(&self, mut x: [f64; 4]) -> Option<Tried> {
        const FREE: [(usize, f64, f64); 3] = [(0, 1e-3, 5.0), (2, 1e-5, 0.15), (3, 1e-5, 0.15)];
        let (mut now, mut pitch, mut left_over) = self.off(x);
        for _ in 0..80 {
            if vfs_core::math::norm(now) < 1e-7 {
                return Some(Tried { x, pitch, left_over });
            }
            let mut slope = [0.0; 9];
            for (j, (at, by, _)) in FREE.iter().enumerate() {
                let mut y = x;
                y[*at] += by;
                let then = self.off(y).0;
                (0..3).for_each(|i| slope[3 * i + j] = (then[i] - now[i]) / by);
            }
            let step = mat_vec(vfs_core::math::inverse(slope).ok()?, scale(now, -1.0));
            let most = (0..3).fold(1.0f64, |a, j| a.max(step[j].abs() / FREE[j].2));
            let mut by = 1.0 / most;
            loop {
                let mut y = x;
                (0..3).for_each(|j| y[FREE[j].0] += by * step[j]);
                let then = self.off(y);
                if y[0] > 5.0 && vfs_core::math::norm(then.0) < vfs_core::math::norm(now) {
                    x = y;
                    (now, pitch, left_over) = then;
                    break;
                }
                by *= 0.5;
                if by < 1e-5 {
                    return None;
                }
            }
        }
        None
    }

    /// Every steady turn with α from 10 to 75°: the forces are balanced at each half degree from the guess's
    /// α both ways, and the pitching moment between two of them where it changes sign.
    fn steady(&self, guess: [f64; 4]) -> Vec<Steady> {
        let mut all: Vec<Tried> = vec![];
        for by in [0.5, -0.5] {
            let mut x = guess;
            while (10.0..=75.0).contains(&(x[1] / DEG)) {
                if let Some(found) = self.forces(x) {
                    x = found.x;
                    all.push(found);
                }
                x[1] += by * DEG;
            }
        }
        all.sort_by(|a, b| a.x[1].total_cmp(&b.x[1]));
        all.dedup_by(|a, b| (a.x[1] - b.x[1]).abs() < 1e-9);
        let between = all.windows(2).filter(|w| w[0].pitch.signum() != w[1].pitch.signum());
        between.filter_map(|w| self.halved(w[0], w[1])).collect()
    }

    fn halved(&self, mut a: Tried, mut b: Tried) -> Option<Steady> {
        for _ in 0..40 {
            let middle = self.forces(std::array::from_fn(|i| 0.5 * (a.x[i] + b.x[i])))?;
            if middle.pitch.signum() == a.pitch.signum() {
                a = middle;
            } else {
                b = middle;
            }
        }
        // A jump in the moment isn't a balance.
        (a.pitch.abs() < 1e-4).then_some(Steady { x: a.x, left_over: a.left_over })
    }
}

/// Of the steady turns, the one whose α is nearest to the guess's.
fn steady(
    h: &Harness,
    env: &EnvironmentSnapshot,
    (s, c): (&SimulationState, &Controls),
    (beta, rate): (f64, f64),
    guess: [f64; 4],
) -> Option<Steady> {
    let all = Turn { h, env, s, c, beta, rate }.steady(guess);
    all.into_iter().min_by(|a, b| (a.x[1] - guess[1]).abs().total_cmp(&(b.x[1] - guess[1]).abs()))
}

/// The profile as it ships, then the lead's fourth point.
const ARMS: [(&str, Edit); 4] = [
    ("as it is", |_| {}),
    ("no fade", |d| d.interference.fin_sideslip_fade.clear()),
    ("no body side force", |d| {
        d.body.side_force_per_rad.clear();
        d.body.side_force_point_m = None;
    }),
    ("neither", |d| {
        d.interference.fin_sideslip_fade.clear();
        d.body.side_force_per_rad.clear();
        d.body.side_force_point_m = None;
    }),
];

fn edited(h: &Harness, edit: Edit) -> Harness {
    let mut d = h.d.clone();
    edit(&mut d);
    let mut out = Harness::new(h.a.clone(), d).expect("the harness builds");
    (out.settings, out.propeller) = (h.settings, h.propeller);
    out
}

type Seen = (Flight, Controls, Sample, f64);

fn flown(h: &Harness, env: &EnvironmentSnapshot, fuel: f64, side: f64) -> Vec<Seen> {
    let mut seen: Vec<Seen> = vec![];
    h_seen(h, env, (fuel, side), &mut |f, c, x, turns| seen.push((f.clone(), *c, *x, turns)))
        .expect("H flies");
    seen
}

fn guess(x: &Sample, tas: f64) -> [f64; 4] {
    [tas, x.alpha, x.phi, x.theta]
}

fn tas(s: &SimulationState) -> f64 {
    vfs_core::math::norm(s.velocity)
}

/// A and B of the note.
#[test]
#[ignore = "the balance of H's spins by part and at other sideslips, reported only: by hand, in release, once"]
fn the_balance_of_our_spins() {
    let (base, env) = (the_harness(), env());
    println!(
        "C_Y C_l C_m C_n, about the CG, body axes; its way: + pushes the turn on, +β is wind from inside"
    );
    for fuel in [LIGHT_FUEL, TWO_ABOARD_FUEL, FULL_FUEL] {
        let h = loaded(&base, fuel);
        let arms: Vec<_> = ARMS.iter().map(|(name, edit)| (*name, edited(&h, *edit))).collect();
        for (name, side) in [("left", -1.0), ("right", 1.0)] {
            let seen = flown(&h, &env, fuel, side);
            println!("\n==== {fuel:.0} kg, {name}");
            for (f, c, x, turns) in &seen {
                let air = Air::at(&h, &env, &f.state, c, Downwash::Lagged(&f.memory));
                let w = rates(&f.state);
                println!(
                    "A, turns {turns:.0}: {:.1} kt, α {:.1}°, β {:+.1}°, p q r {:+.0} {:+.0} {:+.0}, Ω b/2V {:.2}",
                    x.eas / KT,
                    x.alpha / DEG,
                    side * x.beta / DEG,
                    side * w[0] / DEG,
                    w[1] / DEG,
                    side * w[2] / DEG,
                    side * x.turn * air.span / (2.0 * tas(&f.state))
                );
                for (i, part) in PARTS.iter().enumerate() {
                    println!("    {part:<16} {}", four(air.by_part(i, side)));
                }
                let (force, moment) = (Air::whole(&air.force), Air::whole(&air.moment));
                let asked = air.asked(w);
                println!("    {:<16} {}", "all of it", four(air.coefficients(force, moment, side)));
                println!("    {:<16} {}", "a turn asks for", four(air.coefficients([0.0; 3], asked, side)));
                let left = sub(moment, asked);
                println!(
                    "    left over, °/s²: roll {:+.0}, pitch {:+.0}, yaw {:+.0}",
                    side * left[0] / air.inertia[0] / DEG,
                    left[1] / air.inertia[4] / DEG,
                    side * left[2] / air.inertia[8] / DEG
                );
            }
            // The check, on the flight's last state: for the light left spin it's steady.
            let (f, c, x, _) = seen.last().expect("its end");
            if side * x.turn > 100.0 * DEG {
                match steady(&h, &env, (&f.state, c), (x.beta, x.turn), guess(x, tas(&f.state))) {
                    Some(at) => println!(
                        "  the check, at its end: TAS {:.1} for {:.1} m/s, α {:.1} for {:.1}°, left over C_l {:+.4}, C_n {:+.4}",
                        at.x[0],
                        tas(&f.state),
                        at.x[1] / DEG,
                        x.alpha / DEG,
                        at.left_over[0],
                        at.left_over[1]
                    ),
                    None => println!("  the check, at its end: no steady turn found"),
                }
            }
            let Some((f, c, x, _)) = seen.iter().find(|s| s.3 == 2.0) else { continue };
            for (arm, h) in &arms {
                println!(
                    "B, {arm}, at {:.0}°/s: β: TAS, α, bank, pitch; left over C_l, C_n",
                    side * x.turn / DEG
                );
                let start = side * x.beta / DEG;
                let mut rows: Vec<(f64, Option<Steady>)> = vec![];
                for up in [true, false] {
                    let mut x4 = guess(x, tas(&f.state));
                    let mut at =
                        if up { (start / 3.0).ceil() * 3.0 } else { (start / 3.0).ceil() * 3.0 - 3.0 };
                    while (-30.0..=12.0).contains(&at) {
                        let found = steady(h, &env, (&f.state, c), (side * at * DEG, x.turn), x4);
                        if let Some(s) = &found {
                            x4 = s.x;
                        }
                        rows.push((at, found));
                        at += if up { 3.0 } else { -3.0 };
                    }
                }
                rows.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (beta, found) in &rows {
                    match found {
                        Some(s) => println!(
                            "  {beta:+4.0}: {:5.1} {:5.1} {:+6.1} {:+6.1} | {:+.4} {:+.4}",
                            s.x[0],
                            s.x[1] / DEG,
                            side * s.x[2] / DEG,
                            s.x[3] / DEG,
                            s.left_over[0],
                            s.left_over[1]
                        ),
                        None => println!("  {beta:+4.0}: no steady turn found"),
                    }
                }
                if *arm != ARMS[0].0 {
                    continue;
                }
                for (beta, found) in rows.iter().filter(|r| [-24.0, -6.0, 6.0].contains(&r.0)) {
                    let Some(s) = found else { continue };
                    let (state, _, w) = turning(&f.state, s.x, side * beta * DEG, x.turn);
                    let air = Air::at(h, &env, &state, c, Downwash::Instant);
                    println!("    by part at {beta:+.0}°:");
                    for (i, part) in PARTS.iter().enumerate() {
                        println!("      {part:<16} {}", four(air.by_part(i, side)));
                    }
                    let asked = air.coefficients([0.0; 3], air.asked(w), side);
                    println!("      {:<16} {}", "a turn asks for", four(asked));
                }
            }
        }
    }
}

/// CR-3201's, by eye: α °, Ω b/2V, then C_n, C_l at 10° of wind from outside, at none and from inside, and
/// C_Y toward the inside from outside and inside (the note's table).
type Read = ([f64; 2], [f64; 3], [f64; 3], [f64; 2]);
const TURNED: [Read; 9] = [
    ([30.0, 0.3], [-0.032, -0.010, 0.013], [-0.002, -0.015, -0.031], [0.135, -0.14]),
    ([30.0, 0.4], [-0.035, -0.010, 0.012], [-0.014, -0.029, -0.040], [0.135, -0.165]),
    ([30.0, 0.5], [-0.040, -0.013, 0.017], [-0.031, -0.047, -0.053], [0.16, -0.185]),
    ([35.0, 0.3], [-0.036, -0.011, 0.012], [-0.004, -0.015, -0.028], [0.165, -0.17]),
    ([35.0, 0.4], [-0.042, -0.015, 0.011], [-0.018, -0.029, -0.040], [0.175, -0.195]),
    ([35.0, 0.5], [-0.046, -0.018, 0.014], [-0.030, -0.047, -0.053], [0.20, -0.215]),
    ([40.0, 0.3], [-0.039, -0.012, 0.011], [0.001, -0.015, -0.024], [0.19, -0.17]),
    ([40.0, 0.4], [-0.045, -0.017, 0.010], [-0.014, -0.029, -0.036], [0.20, -0.20]),
    ([40.0, 0.5], [-0.051, -0.021, 0.008], [-0.031, -0.047, -0.052], [0.23, -0.23]),
];

/// C of the note.
#[test]
#[ignore = "our turning in a sideslip beside CR-3201's, reported only: by hand, in release, once"]
fn turning_in_a_sideslip() {
    let ours = the_harness();
    let theirs = at_the_tunnels_scale(&ours);
    println!("each: outside, none, inside; its way; CR-3201's | ours | ours with the tunnel's section");
    let mut slopes = [[0.0; 3]; 2];
    for ([alpha, rate], yaw, roll, across) in TURNED {
        let at = |h: &Harness| -> [[f64; 3]; 4] {
            let by = [-10.0, 0.0, 10.0].map(|beta: f64| {
                let x = held_in_sideslip(
                    h,
                    [alpha * DEG, beta * DEG],
                    rate,
                    Commands::default(),
                    &mut h.scratch(),
                );
                x.expect("a result")
            });
            let of = |f: &dyn Fn(&super::super::rotary::Held) -> f64| std::array::from_fn(|i| f(&by[i]));
            [of(&|x| x.moment[2]), of(&|x| x.moment[0]), of(&|x| x.side), of(&|x| x.yaw[2])]
        };
        let (a, b) = (at(&ours), at(&theirs));
        let three = |v: [f64; 3]| format!("{:+.4} {:+.4} {:+.4}", v[0], v[1], v[2]);
        println!("α {alpha:.0}°, {rate}");
        println!("    C_n {} | {} | {}", three(yaw), three(a[0]), three(b[0]));
        println!("    of it the fin            -           | {} | {}", three(a[3]), three(b[3]));
        println!("    C_l {} | {} | {}", three(roll), three(a[1]), three(b[1]));
        println!("    C_Y {:+.3}    -   {:+.3} | {} | {}", across[0], across[1], three(a[2]), three(b[2]));
        for (sum, all) in slopes.iter_mut().zip([[yaw, a[0], b[0]], [roll, a[1], b[1]]]) {
            sum.iter_mut().zip(all).for_each(|(s, v)| *s += (v[2] - v[0]) / 20.0 / 9.0);
        }
    }
    println!("a degree of sideslip, the mean of the nine, × 10,000: theirs, ours, ours with their section");
    println!("    C_n {:+.1} {:+.1} {:+.1}", 1e4 * slopes[0][0], 1e4 * slopes[0][1], 1e4 * slopes[0][2]);
    println!("    C_l {:+.1} {:+.1} {:+.1}", 1e4 * slopes[1][0], 1e4 * slopes[1][1], 1e4 * slopes[1][2]);
}

/// Spin 10 of CR-168438, to the left (`spins-cr168438.tsv`): s, KTAS, α, β at the left and the right tip,
/// then p, q, r, °/s.
const SPIN_10: [[f64; 10]; 12] = [
    [11.5, 66.4, 77.8, 42.9, 12.6, 4.1, 0.0, -77.8, 34.6, -43.0],
    [12.0, 79.9, 81.6, 51.2, 17.5, 7.4, 4.1, -96.8, 20.9, -44.3],
    [12.5, 89.3, 86.2, 54.6, 16.7, 5.5, 1.2, -121.6, 3.3, -49.5],
    [13.0, 94.9, 93.7, 54.0, 12.8, 0.0, -3.0, -134.9, 0.0, -55.3],
    [13.5, 96.2, 100.3, 49.6, 9.0, -1.5, -4.1, -138.9, 7.2, -57.3],
    [14.0, 100.6, 104.7, 47.9, 8.2, 0.0, -4.4, -142.8, 23.5, -55.2],
    [14.5, 106.6, 109.4, 48.6, 9.1, -1.3, -4.8, -153.3, 28.6, -57.3],
    [15.0, 113.1, 113.8, 50.3, 8.7, -3.0, -5.8, -166.4, 23.5, -58.6],
    [15.5, 116.9, 117.0, 49.2, 7.2, -5.6, -8.8, -176.9, 27.3, -58.6],
    [16.0, 118.4, 123.5, 45.2, 5.1, -6.8, -9.2, -172.9, 32.9, -62.5],
    [16.5, 123.7, 125.8, 44.7, 5.1, -4.9, -8.2, -175.0, 46.4, -57.3],
    [17.0, 129.3, 129.2, 46.0, 5.1, -6.4, -9.4, -190.0, 45.1, -58.6],
];
/// The manufacturer's inertias, kg m² (NASA TM 80163), and the air at about 10,000 ft and 36°F, kg/m³.
const MAKERS: [f64; 3] = [1395.0, 1480.0, 2563.0];
const DENSITY: f64 = 0.885;

/// D of the note.
#[test]
#[ignore = "our loads in the recorded spin's states, reported only: by hand, in release, once"]
fn ours_in_the_recorded_spin() {
    const SIDE: f64 = -1.0;
    let (base, env) = (the_harness(), env());
    let h = loaded(&base, TWO_ABOARD_FUEL);
    let seen = flown(&h, &env, TWO_ABOARD_FUEL, SIDE);
    let (f, c, _, _) = seen.iter().find(|s| s.3 == 1.0).expect("a turn");
    let limits = &h.a.limits;
    let mut held = f.state.clone();
    held.surfaces = [limits.elevator, 0.0, SIDE * limits.rudder, 0.0];
    let arms: Vec<_> = ARMS.iter().map(|(name, edit)| (*name, edited(&h, *edit))).collect();
    println!(
        "C_l C_m C_n its way, without the propeller; the real one's from its rates, ours at the same state"
    );
    for more in [1.0, 1.65] {
        println!("\n==== the yaw rate {more} times the plotted one");
        let mut mean = [[0.0; 3]; 2];
        for k in 1..SPIN_10.len() {
            let row = SPIN_10[k];
            let w = |i: usize| [SPIN_10[i][7], SPIN_10[i][8], more * SPIN_10[i][9]].map(|v| v * DEG);
            let next = (k + 1).min(SPIN_10.len() - 1);
            let over = SPIN_10[next][0] - SPIN_10[k - 1][0];
            let ([p, q, r], dw) = (w(k), scale(sub(w(next), w(k - 1)), 1.0 / over));
            let v = 0.5 * (row[1] + row[2]) * KT;
            let (alpha, beta) = (0.5 * (row[3] + row[4]) * DEG, 0.5 * (row[5] + row[6]) * DEG);
            let [ix, iy, iz] = MAKERS;
            let gave = [
                ix * dw[0] + (iz - iy) * q * r,
                iy * dw[1] + (ix - iz) * p * r,
                iz * dw[2] + (iy - ix) * p * q,
            ];
            let qs = 0.5 * DENSITY * v * v * h.a.wing_area;
            let by = [SIDE / (qs * h.a.wing_span), 1.0 / (qs * h.a.chord), SIDE / (qs * h.a.wing_span)];
            let real: [f64; 3] = std::array::from_fn(|i| gave[i] * by[i]);
            let at = |h: &Harness| {
                Air::at(h, &env, &with_air(&held, v, alpha, beta, [p, q, r]), c, Downwash::Instant)
            };
            let own = |air: &Air| -> [f64; 3] {
                let m = sub(Air::whole(&air.moment), air.moment[5]);
                let all = air.coefficients([0.0; 3], m, SIDE);
                [all[1], all[2], all[3]]
            };
            let air = at(&arms[0].1);
            let ours = own(&air);
            let turn = vfs_core::math::norm([p, q, r]) * h.a.wing_span / (2.0 * v);
            println!(
                "t {:.1}: {:.0} KTAS, α {:.1}°, β {:+.1}°, p q r {:+.0} {:+.0} {:+.0}, Ω b/2V {turn:.2}",
                row[0],
                v / KT,
                alpha / DEG,
                SIDE * beta / DEG,
                SIDE * p / DEG,
                q / DEG,
                SIDE * r / DEG
            );
            let three = |v: [f64; 3]| format!("{:+.4} {:+.3} {:+.4}", v[0], v[1], v[2]);
            println!("    the real one     {}", three(real));
            println!("    ours             {}", three(ours));
            println!("    ours less it     {}", three(std::array::from_fn(|i| ours[i] - real[i])));
            for (i, part) in PARTS.iter().enumerate().take(5) {
                let x = air.by_part(i, SIDE);
                println!("      {part:<16} {}", three([x[1], x[2], x[3]]));
            }
            for (name, arm) in &arms[1..] {
                println!("      {name:<18} {}", three(own(&at(arm))));
            }
            if row[0] >= 14.0 {
                for i in 0..3 {
                    mean[0][i] += real[i] / 7.0;
                    mean[1][i] += ours[i] / 7.0;
                }
            }
        }
        println!("  the mean from 14 to 17 s: the real one {:+.4?}, ours {:+.4?}", mean[0], mean[1]);
    }
}

/// What the air gave the recorded airplane at a row of `SPIN_10`, N m, from its rates (the yaw rate 1.65
/// times the plotted one) and how they change.
fn gave(k: usize) -> ([f64; 3], [f64; 3]) {
    let w = |i: usize| [SPIN_10[i][7], SPIN_10[i][8], 1.65 * SPIN_10[i][9]].map(|v| v * DEG);
    let next = (k + 1).min(SPIN_10.len() - 1);
    let over = SPIN_10[next][0] - SPIN_10[k - 1][0];
    let ([p, q, r], dw) = (w(k), scale(sub(w(next), w(k - 1)), 1.0 / over));
    let [ix, iy, iz] = MAKERS;
    let moment =
        [ix * dw[0] + (iz - iy) * q * r, iy * dw[1] + (ix - iz) * p * r, iz * dw[2] + (iy - ix) * p * q];
    ([p, q, r], moment)
}

/// E of the note.
#[test]
#[ignore = "our loads in the recorded spin's place with its doubts, reported only: by hand, in release, once"]
fn the_recorded_place_with_its_doubts() {
    const SIDE: f64 = -1.0;
    let (base, env) = (the_harness(), env());
    let h = loaded(&base, TWO_ABOARD_FUEL);
    let seen = flown(&h, &env, TWO_ABOARD_FUEL, SIDE);
    let (f, c, _, _) = seen.iter().find(|s| s.3 == 1.0).expect("a turn");
    let limits = &h.a.limits;
    let sign = limits.elevator.signum();
    let ours = [limits.elevator, SIDE * limits.rudder];
    let theirs = [sign * 29.6 * DEG, SIDE * 27.6 * DEG];
    println!("our stops: elevator {:.1}, rudder {:.1}", ours[0] / DEG, ours[1] / DEG);
    println!(
        "the mean from 14 to 17 s: C_l C_m C_n, its way, without the propeller; C_N the whole airframe's"
    );
    // The vanes' x and height over the CG, m; α lowered, °; the elevator and the rudder.
    let cases = [
        ("as the vanes read", [0.0, 0.0], 0.0, ours),
        ("the booms' motion off", [1.5, 0.9], 0.0, ours),
        ("and alpha less 5", [1.5, 0.9], 5.0, ours),
        ("and alpha less 10", [1.5, 0.9], 10.0, ours),
        ("the booms off, their controls", [1.5, 0.9], 0.0, theirs),
        ("and alpha less 5", [1.5, 0.9], 5.0, theirs),
        ("and alpha less 10", [1.5, 0.9], 10.0, theirs),
    ];
    for (name, [ahead, up], less, [elevator, rudder]) in cases {
        let (mut real, mut all, mut parts, mut at) = ([0.0; 3], [0.0; 3], [[0.0; 4]; 5], [0.0; 4]);
        for (k, row) in SPIN_10.iter().enumerate().filter(|(_, row)| row[0] >= 14.0) {
            let (w, moment) = gave(k);
            let v = 0.5 * (row[1] + row[2]) * KT;
            // The vane's own speed sideways and downward, from the rates.
            let (side, down) = (w[2] * ahead + w[0] * up, -w[1] * ahead);
            let beta = ((0.5 * (row[5] + row[6]) * DEG).sin() - side / v).asin();
            let alpha = (0.5 * (row[3] + row[4]) - less) * DEG - down / v;
            let mut s = with_air(&f.state, v, alpha, beta, w);
            s.surfaces = [elevator, 0.0, rudder, 0.0];
            let air = Air::at(&h, &env, &s, c, Downwash::Instant);
            let qs = 0.5 * DENSITY * v * v * h.a.wing_area;
            let by = [SIDE / (qs * h.a.wing_span), 1.0 / (qs * h.a.chord), SIDE / (qs * h.a.wing_span)];
            for (i, part) in parts.iter_mut().enumerate() {
                let x = air.by_part(i, SIDE);
                let normal = -air.force[i][2] / air.qs;
                part.iter_mut().zip([x[1], x[2], x[3], normal]).for_each(|(p, x)| *p += x / 7.0);
                (0..3).for_each(|j| all[j] += x[j + 1] / 7.0);
            }
            (0..3).for_each(|j| real[j] += moment[j] * by[j] / 7.0);
            let normal = parts_normal(&air);
            let sum = [alpha / DEG, SIDE * beta / DEG, normal, v / KT];
            at.iter_mut().zip(sum).for_each(|(a, x)| *a += x / 7.0);
        }
        println!("\n{name}: {:.0} KTAS, α {:.1}°, β {:+.1}°, C_N {:.2}", at[3], at[0], at[1], at[2]);
        let three = |v: [f64; 3]| format!("{:+.4} {:+.3} {:+.4}", v[0], v[1], v[2]);
        println!("  the real one     {}", three(real));
        println!("  ours             {}", three(all));
        println!("  ours less it     {}", three(std::array::from_fn(|i| all[i] - real[i])));
        for (part, v) in PARTS.iter().zip(&parts) {
            println!("    {part:<16} {}   C_N {:+.2}", three([v[0], v[1], v[2]]), v[3]);
        }
    }
}

/// C_N by everything but the propeller.
fn parts_normal(air: &Air) -> f64 {
    -air.force[..5].iter().map(|f| f[2]).sum::<f64>() / air.qs
}

/// F's gaps: C_l, C_m and C_n added, its way, and C_n for each degree from inside.
const GAPS: [(&str, [f64; 4]); 7] = [
    ("as it is", [0.0; 4]),
    ("W, the wing's yaw", [0.0, 0.0, -0.028, 0.0]),
    ("S, the slope", [0.0, 0.0, 0.0, 0.0021]),
    ("P, the pitch", [0.0, 0.24, 0.0, 0.0]),
    ("R, the roll", [0.015, 0.0, 0.0, 0.0]),
    ("W and S", [0.0, 0.0, -0.028, 0.0021]),
    ("W and P", [0.0, 0.24, -0.028, 0.0]),
];

/// A steady turn at a set α and sideslip: the speed, bank, pitch angle and turn rate its way, and what's
/// left over in C_l and C_n.
#[derive(Clone, Copy)]
struct Cell {
    x: [f64; 4],
    left_over: [f64; 2],
}

impl Turn<'_> {
    /// The forces and the pitching moment balanced at `alpha` by the speed, the two angles and the turn rate
    /// (`x`), with `pitch` added to C_m.
    fn cell(&self, alpha: f64, pitch: f64, mut x: [f64; 4]) -> Option<Cell> {
        const STEP: [(f64, f64); 4] = [(1e-3, 5.0), (1e-5, 0.15), (1e-5, 0.15), (1e-5, 0.3)];
        let side = self.rate.signum();
        let off = |x: [f64; 4]| {
            let turn = Turn { rate: side * x[3], ..*self };
            let (a, m, left_over) = turn.off([x[0], alpha, x[1], x[2]]);
            ([a[0], a[1], a[2], 10.0 * (m + pitch)], left_over)
        };
        let size = |v: &[f64; 4]| v.iter().map(|v| v * v).sum::<f64>().sqrt();
        let (mut now, mut left_over) = off(x);
        for _ in 0..80 {
            if size(&now) < 1e-7 {
                return Some(Cell { x, left_over });
            }
            let mut m = [[0.0; 5]; 4];
            for (j, (by, _)) in STEP.iter().enumerate() {
                let mut y = x;
                y[j] += by;
                let then = off(y).0;
                (0..4).for_each(|i| m[i][j] = (then[i] - now[i]) / by);
            }
            (0..4).for_each(|i| m[i][4] = -now[i]);
            for i in 0..4 {
                let best = (i..4).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs()))?;
                m.swap(i, best);
                if m[i][i].abs() < 1e-12 {
                    return None;
                }
                let row = m[i];
                for k in (0..4).filter(|k| *k != i) {
                    let by = m[k][i] / row[i];
                    m[k].iter_mut().zip(row).for_each(|(v, r)| *v -= by * r);
                }
            }
            let step: [f64; 4] = std::array::from_fn(|i| m[i][4] / m[i][i]);
            let most = (0..4).fold(1.0f64, |a, j| a.max(step[j].abs() / STEP[j].1));
            let mut by = 1.0 / most;
            loop {
                let y: [f64; 4] = std::array::from_fn(|j| x[j] + by * step[j]);
                let then = off(y);
                if y[0] > 5.0 && y[3] > 0.2 && size(&then.0) < size(&now) {
                    x = y;
                    (now, left_over) = then;
                    break;
                }
                by *= 0.5;
                if by < 1e-5 {
                    return None;
                }
            }
        }
        None
    }

    /// The cells for α from 12 to 65° at this sideslip, from the guess's α both ways.
    fn cells(&self, pitch: f64, alpha: f64, x: [f64; 4]) -> Vec<Option<Cell>> {
        let start = ((alpha / DEG).round().clamp(12.0, 65.0) - 12.0) as usize;
        let mut all = vec![None; 54];
        for up in [true, false] {
            let mut guess = x;
            let mut i = start;
            loop {
                if let Some(cell) = self.cell((12.0 + i as f64) * DEG, pitch, guess) {
                    guess = cell.x;
                    all[i] = Some(cell);
                }
                if i == if up { 53 } else { 0 } {
                    break;
                }
                i = if up { i + 1 } else { i - 1 };
            }
        }
        all
    }
}

/// Where both of what's left over go through zero between four cells, by the plane through three of them:
/// α°, β° and the cell's own numbers there.
fn both_zero(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Option<[f64; 2]> {
    // left = a + s (b - a) + t (c - a) = 0, inside the triangle.
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    let det = u[0] * v[1] - u[1] * v[0];
    if det.abs() < 1e-18 {
        return None;
    }
    let s = (-a[0] * v[1] + a[1] * v[0]) / det;
    let t = (-u[0] * a[1] + u[1] * a[0]) / det;
    (s >= 0.0 && t >= 0.0 && s + t <= 1.0).then_some([s, t])
}

/// F of the note.
#[test]
#[ignore = "the balance with one gap closed at a time, reported only: by hand, in release, once"]
fn the_balance_with_a_gap_closed() {
    const SIDE: f64 = -1.0;
    const EACH: f64 = 2.0;
    let (base, env) = (the_harness(), env());
    let betas: Vec<f64> = (0..25).map(|i| -36.0 + EACH * f64::from(i)).collect();
    println!("steady spins to the left: α, β its way; TAS, bank, pitch, turn rate its way; Ω b/2V");
    for fuel in [LIGHT_FUEL, TWO_ABOARD_FUEL, FULL_FUEL] {
        let h = loaded(&base, fuel);
        let seen = flown(&h, &env, fuel, SIDE);
        let (f, c, x, _) = seen.iter().find(|s| s.3 == 2.0).expect("two turns");
        let turn =
            |beta: f64| Turn { h: &h, env: &env, s: &f.state, c, beta: SIDE * beta * DEG, rate: x.turn };
        let start = [tas(&f.state), x.phi, x.theta, SIDE * x.turn];
        let grid = |pitch: f64| -> Vec<Vec<Option<Cell>>> {
            let from = betas.iter().position(|b| *b >= SIDE * x.beta / DEG).expect("in range");
            let mut all = vec![vec![]; betas.len()];
            for up in [true, false] {
                let mut guess = start;
                let mut i = from;
                loop {
                    all[i] = turn(betas[i]).cells(pitch, x.alpha, guess);
                    let near = ((x.alpha / DEG).round().clamp(12.0, 65.0) - 12.0) as usize;
                    if let Some(cell) = &all[i][near] {
                        guess = cell.x;
                    }
                    if i == if up { betas.len() - 1 } else { 0 } {
                        break;
                    }
                    i = if up { i + 1 } else { i - 1 };
                }
            }
            all
        };
        let grids = [grid(0.0), grid(0.24)];
        println!(
            "\n==== {fuel:.0} kg; the flight after two turns: α {:.1}°, β {:+.1}°",
            x.alpha / DEG,
            SIDE * x.beta / DEG
        );
        for g in &grids {
            let found = g.iter().flatten().flatten().count();
            println!("  cells balanced: {found} of {}", 54 * betas.len());
        }
        for (name, [roll, pitch, yaw, slope]) in GAPS {
            let g = &grids[usize::from(pitch != 0.0)];
            println!("  {name}:");
            let mut any = false;
            for i in 0..betas.len() - 1 {
                for j in 0..53 {
                    let at = |di: usize, dj: usize| {
                        g[i + di][j + dj].as_ref().map(|c| {
                            let beta = betas[i + di];
                            (c.x, [c.left_over[0] + roll, c.left_over[1] + yaw + slope * beta])
                        })
                    };
                    for corners in [[(0, 0), (1, 0), (0, 1)], [(1, 1), (0, 1), (1, 0)]] {
                        let [Some(a), Some(b), Some(c)] = corners.map(|(di, dj)| at(di, dj)) else {
                            continue;
                        };
                        let Some([s, t]) = both_zero(a.1, b.1, c.1) else { continue };
                        let mix = |f: &dyn Fn(usize) -> f64| f(0) + s * (f(1) - f(0)) + t * (f(2) - f(0));
                        let x: [f64; 4] = std::array::from_fn(|k| mix(&|n| [a.0, b.0, c.0][n][k]));
                        let beta = mix(&|n| betas[i + corners[n].0]);
                        let alpha = mix(&|n| (12 + j + corners[n].1) as f64);
                        println!(
                            "    α {alpha:4.1}°, β {beta:+5.1}°; {:4.1} m/s, bank {:+.0}°, pitch {:+.0}°, {:.0}°/s, {:.2}",
                            x[0],
                            SIDE * x[1] / DEG,
                            x[2] / DEG,
                            x[3] / DEG,
                            x[3] * h.a.wing_span / (2.0 * x[0])
                        );
                        any = true;
                    }
                }
            }
            if !any {
                println!("    none");
            }
        }
    }
}

/// Faded in from α 20 to 25°.
fn faded(alpha: f64) -> f64 {
    ((alpha / DEG - 20.0) / 5.0).clamp(0.0, 1.0)
}

/// S and W of the note, by hand and not a model: C_n added at α, a sideslip and Ω b/2V.
fn the_grip(alpha: f64, beta: f64, _: f64) -> f64 {
    faded(alpha) * 0.0021 * beta / DEG
}

fn against_the_turn(alpha: f64, _: f64, turn: f64) -> f64 {
    -faded(alpha) * 0.028 * (turn / 0.3).clamp(-1.0, 1.0)
}

const ADDED: [(&str, Option<AddedYaw>); 3] = [
    ("as it is", None),
    ("S, the grip on the sideslip", Some(the_grip)),
    ("W, the wing's yaw taken back", Some(against_the_turn)),
];

/// The note's S and W: H's six two-turn flights, the straight stall and P1, with each.
#[test]
#[ignore = "entry H, a straight stall and P1 with a yaw added by hand, a diagnosis: by hand, in release, once"]
fn the_spins_with_a_yaw_added() {
    use super::super::gate7::{Model, flights};
    use super::super::gate7r1::{fly, summary};
    let (base, env) = (the_harness(), env());
    println!(
        "Rates, the sideslip and the turn are positive its way. β under 0 is wind from outside the turn."
    );
    let mut rows = vec![];
    for (name, yaw) in ADDED {
        println!("\n==== {name}");
        for fuel in [TWO_ABOARD_FUEL, LIGHT_FUEL, FULL_FUEL] {
            let h = loaded(&base, fuel);
            for (to, side) in [("left", -1.0), ("right", 1.0)] {
                let id = format!("2 turns, {fuel:.0} kg, {to}");
                match with_added_yaw(yaw, || h_seen(&h, &env, (fuel, side), &mut |_, _, _, _| {})) {
                    Ok(f) => {
                        println!("  {id}: the most skid {:+.1}°; {}", f.skid, f.said());
                        rows.push((format!("{id}, {name}"), f.rows));
                    }
                    Err(e) => println!("  {id}: no result: {e}"),
                }
            }
        }
        for spec in flights().iter().filter(|s| ["S1", "P1"].contains(&s.id)) {
            let r = with_added_yaw(yaw, || fly(&base, &env, Model::Strips, spec));
            print!("{}", summary(&r));
            rows.push((format!("{}, {name}", spec.id), r.base.history));
        }
    }
    for (id, rows) in rows {
        println!("\n== {id} ==");
        rows.iter().for_each(|l| println!("{l}"));
    }
}

/// S turns the nose into the wind and W out of the turn, both the same to either side, and neither adds
/// anything under α 20° or to a harness outside its call.
#[test]
fn the_added_yaws_are_the_note_s() {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
    assert!(near(the_grip(25.0 * DEG, 10.0 * DEG, 0.0), 0.021));
    assert!(near(the_grip(22.5 * DEG, -10.0 * DEG, 0.0), -0.0105));
    assert!(near(against_the_turn(40.0 * DEG, 0.0, 0.6), -0.028));
    assert!(near(against_the_turn(40.0 * DEG, 0.0, -0.15), 0.014));
    assert!(the_grip(20.0 * DEG, 1.0, 0.0) == 0.0 && against_the_turn(20.0 * DEG, 0.0, 1.0) == 0.0);

    let (base, env) = (the_harness(), env());
    let h = loaded(&base, LIGHT_FUEL);
    let (flight, c, _) =
        trim_strips(&h, &env, &condition(70.0, LIGHT_FUEL, 0.0), 0.0, &mut h.scratch()).expect("trims");
    let s = with_air(&flight.state, 35.0, 0.6, 0.2, [2.0, 0.0, 1.5]);
    let moment = |yaw| {
        with_added_yaw(yaw, || {
            h.forces(&env, &s, &c, Downwash::Instant, &mut h.scratch()).expect("evaluates").0.moment
        })
    };
    let plain = moment(None);
    let air = Air::at(&h, &env, &s, &c, Downwash::Instant);
    for yaw in [the_grip as AddedYaw, against_the_turn] {
        let added = sub(moment(Some(yaw)), plain);
        let turn = (2.0 * 0.6f64.cos() * 0.2f64.cos() + 1.5 * 0.6f64.sin() * 0.2f64.cos()) * air.span / 70.0;
        assert!(added[0] == 0.0 && added[1] == 0.0);
        assert!((added[2] / (air.qs * air.span) - yaw(0.6, 0.2, turn)).abs() < 1e-6, "{added:?}");
    }
    assert_eq!(moment(None), plain);
}

/// The parts add up to the whole, and a state's own steady turn is found from a wrong guess.
#[test]
fn the_parts_add_up() {
    let (base, env) = (the_harness(), env());
    let h = loaded(&base, LIGHT_FUEL);
    let (flight, c, _) =
        trim_strips(&h, &env, &condition(70.0, LIGHT_FUEL, 0.0), 0.0, &mut h.scratch()).expect("trims");
    // Idle, with the stick back.
    let c = Controls { throttle: 0.0, elevator: 1.0, ..c };
    let mut s = with_air(&flight.state, 35.0, 0.6, -0.4, [2.0, -0.6, 1.5]);
    (s.rpm, s.surfaces[0]) = (800.0, h.a.limits.elevator);
    let air = Air::at(&h, &env, &s, &c, Downwash::Instant);
    let (f, _) = h.forces(&env, &s, &c, Downwash::Instant, &mut h.scratch()).expect("evaluates");
    for i in 0..3 {
        assert!((Air::whole(&air.moment)[i] - f.moment[i]).abs() < 1e-6, "{i}");
        assert!((Air::whole(&air.force)[i] - f.force[i]).abs() < 1e-6, "{i}");
    }
    // Forces balanced from a wrong guess are balanced when they're worked out afresh.
    let at = Turn { h: &h, env: &env, s: &s, c: &c, beta: -0.4, rate: 3.2 };
    let at = at.forces([32.0, 0.8, -0.2, -0.8]).expect("a balance");
    let (s, down, w) = turning(&s, at.x, -0.4, 3.2);
    let air = Air::at(&h, &env, &s, &c, Downwash::Instant);
    let v = [at.x[1].cos() * 0.4f64.cos(), -0.4f64.sin(), at.x[1].sin() * 0.4f64.cos()];
    let a = add(scale(Air::whole(&air.force), 1.0 / air.mass), scale(down, GRAVITY));
    assert!(vfs_core::math::norm(sub(a, cross(w, scale(v, at.x[0])))) < 1e-6);
    // F's triangles: a zero inside one, and none in one that's all on one side.
    let [x, y] = both_zero([-1.0, -1.0], [3.0, -1.0], [-1.0, 1.0]).expect("inside");
    assert!((x - 0.25).abs() < 1e-12 && (y - 0.5).abs() < 1e-12);
    assert!(both_zero([1.0, -1.0], [3.0, -1.0], [2.0, 1.0]).is_none());
}
