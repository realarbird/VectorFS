//! Sections (m7-strip-step2.md, item 3): the full-circle polar, its attached line, the controls'
//! angles, the flaps' cl_max increment and the controls' pitching moment.
use std::f64::consts::PI;
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::math::{DEG, smoothstep};

/// The window of a polar's lift slope, the nodes from −2° to 6° (as gate 4's check), widened by
/// 1e-9 rad so a node written at either end in degrees is in it however it was converted.
const SLOPE_WINDOW: (f64, f64) = (-2.0 * DEG - 1e-9, 6.0 * DEG + 1e-9);

/// A full-circle polar, linear in α between its nodes, with its attached line (item 3).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Polar {
    alpha: Vec<f64>,
    cl: Vec<f64>,
    cd: Vec<f64>,
    cm: Vec<f64>,
    /// The bisection's first step, the greatest power of two below the node count.
    step: usize,
    /// The cl's upward sign change nearest 0°, interpolated.
    pub(crate) alpha_zero_lift: f64,
    /// The least-squares slope of the nodes from −2° to 6°, per radian.
    pub(crate) lift_slope: f64,
    /// The table's greatest cl and its angle, the first in table order.
    pub(crate) cl_max: f64,
    pub(crate) alpha_max: f64,
    /// The table's least cl and its angle, the first in table order.
    pub(crate) cl_min: f64,
    pub(crate) alpha_min: f64,
}

/// A section's coefficients at one angle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Coefficients {
    pub(crate) cl: f64,
    pub(crate) cd: f64,
    pub(crate) cm: f64,
}

/// Brings an angle to [−π, π]. The evaluator's angles are within one turn of it.
pub(crate) fn wrap(alpha: f64) -> f64 {
    if alpha > PI {
        alpha - 2.0 * PI
    } else if alpha < -PI {
        alpha + 2.0 * PI
    } else {
        alpha
    }
}

impl Polar {
    /// Test-only: no lift, drag or moment at any angle, the rest of the polar as it was
    /// (m7-strip-step5.md, gate S8: the body element's force alone).
    #[cfg(test)]
    pub(crate) fn silence(&mut self) {
        for table in [&mut self.cl, &mut self.cd, &mut self.cm] {
            table.fill(0.0);
        }
    }

    /// Test-only: past `held` each way and to `to`, the lift goes straight on at the section's own slope
    /// and the drag stays (m7-what-rolls-it.md). The definition's own bounds don't let such a table in.
    #[cfg(test)]
    pub(crate) fn straighten(&mut self, held: f64, to: f64) {
        let (down, up) = (self.at(-held), self.at(held));
        for (i, a) in self.alpha.iter().enumerate().filter(|(_, a)| a.abs() > held && a.abs() <= to + 1e-9) {
            let (from, at) = if *a > 0.0 { (up, held) } else { (down, -held) };
            self.cl[i] = from.cl + self.lift_slope * (a - at);
            self.cd[i] = from.cd;
            if self.cl[i] > self.cl_max {
                (self.cl_max, self.alpha_max) = (self.cl[i], *a);
            }
            if self.cl[i] < self.cl_min {
                (self.cl_min, self.alpha_min) = (self.cl[i], *a);
            }
        }
    }

    /// From a table running from exactly −π to exactly π, strictly increasing. The checks are
    /// the evaluator's own needs; a definition's polar is validated before it gets here.
    pub(crate) fn new(alpha: &[f64], cl: &[f64], cd: &[f64], cm: &[f64]) -> Result<Self, String> {
        let n = alpha.len();
        if n < 2 || cl.len() != n || cd.len() != n || cm.len() != n {
            return Err(format!("a polar needs matching columns of at least two nodes, got {n}"));
        }
        if alpha[0] != -PI || alpha[n - 1] != PI || alpha.windows(2).any(|w| w[0] >= w[1]) {
            return Err("a polar's angles run strictly increasing from −π to π".into());
        }
        let alpha_zero_lift = (1..n)
            .filter(|&i| cl[i - 1] < 0.0 && cl[i] >= 0.0)
            .map(|i| alpha[i - 1] - cl[i - 1] * (alpha[i] - alpha[i - 1]) / (cl[i] - cl[i - 1]))
            .min_by(|a, b| a.abs().total_cmp(&b.abs()))
            .ok_or("a polar needs an upward zero-lift crossing")?;
        let window: Vec<usize> =
            (0..n).filter(|&i| alpha[i] >= SLOPE_WINDOW.0 && alpha[i] <= SLOPE_WINDOW.1).collect();
        if window.len() < 2 {
            return Err("a polar needs two nodes from −2° to 6° for its lift slope".into());
        }
        let m = window.len() as f64;
        let mx = window.iter().map(|&i| alpha[i]).sum::<f64>() / m;
        let my = window.iter().map(|&i| cl[i]).sum::<f64>() / m;
        let sxy: f64 = window.iter().map(|&i| (alpha[i] - mx) * (cl[i] - my)).sum();
        let sxx: f64 = window.iter().map(|&i| (alpha[i] - mx) * (alpha[i] - mx)).sum();
        let lift_slope = sxy / sxx;
        if !(lift_slope > 0.0 && lift_slope.is_finite()) {
            return Err(format!("a polar's lift slope must be positive, got {lift_slope}"));
        }
        let (mut imax, mut imin) = (0, 0);
        for i in 1..n {
            if cl[i] > cl[imax] {
                imax = i;
            }
            if cl[i] < cl[imin] {
                imin = i;
            }
        }
        let mut step = 1;
        while step * 2 < n {
            step *= 2;
        }
        Ok(Self {
            alpha: alpha.to_vec(),
            cl: cl.to_vec(),
            cd: cd.to_vec(),
            cm: cm.to_vec(),
            step,
            alpha_zero_lift,
            lift_slope,
            cl_max: cl[imax],
            alpha_max: alpha[imax],
            cl_min: cl[imin],
            alpha_min: alpha[imin],
        })
    }

    /// The greatest node index whose angle is at most `alpha`, by bisection with a count of
    /// steps fixed by the table's length.
    fn bracket(&self, alpha: f64) -> usize {
        let mut i = 0;
        let mut step = self.step;
        while step > 0 {
            let j = i + step;
            if j < self.alpha.len() && self.alpha[j] <= alpha {
                i = j;
            }
            step >>= 1;
        }
        i
    }

    /// The table at `alpha`: a node's values to the bit, linear between nodes.
    pub(crate) fn at(&self, alpha: f64) -> Coefficients {
        let a = wrap(alpha);
        let i = self.bracket(a);
        if i + 1 == self.alpha.len() || a == self.alpha[i] {
            return Coefficients { cl: self.cl[i], cd: self.cd[i], cm: self.cm[i] };
        }
        let t = (a - self.alpha[i]) / (self.alpha[i + 1] - self.alpha[i]);
        let lerp = |v: &[f64]| v[i] + t * (v[i + 1] - v[i]);
        Coefficients { cl: lerp(&self.cl), cd: lerp(&self.cd), cm: lerp(&self.cm) }
    }
}

/// A (x, y) table, linear between its points and held at its ends; `empty` where it has none.
pub(crate) fn table(points: &[[f64; 2]], x: f64, empty: f64) -> f64 {
    match points {
        [] => empty,
        [only] => only[1],
        _ if x.is_nan() => x,
        _ => {
            if x <= points[0][0] {
                return points[0][1];
            }
            let last = points[points.len() - 1];
            if x >= last[0] {
                return last[1];
            }
            let k = points.partition_point(|p| p[0] <= x);
            let (p, q) = (points[k - 1], points[k]);
            if x == p[0] {
                return p[1];
            }
            p[1] + (x - p[0]) / (q[0] - p[0]) * (q[1] - p[1])
        }
    }
}

/// Glauert's thin-airfoil pitching moment per unit of hinge deflection,
/// −½ sin θ (1 − cos θ) with cos θ = 2 c_f/c − 1 (item 3, the lead's answer (b)).
pub(crate) fn glauert_moment(chord_fraction: f64) -> f64 {
    let cos = 2.0 * chord_fraction - 1.0;
    let sin = fdlibm::sqrt((1.0 - cos * cos).max(0.0));
    -0.5 * sin * (1.0 - cos)
}

/// The evaluator's section numbers, test-only until the diagnostic's choice (item 8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SectionSettings {
    /// The flap weight's rise below α_L0, Estimated: 5°.
    pub(crate) flap_rise: f64,
    /// Where the flap weight and the controls' moment fade reach 0, Estimated: 90°.
    pub(crate) flap_fall_end: f64,
    pub(crate) moment_fade_end: f64,
    /// How far past the strip's own stall the other controls' change of its limits reaches 0,
    /// Estimated: 10° (m7-strip-profile-revision-2.md, change 4).
    pub(crate) limit_fade: f64,
    /// The controls' moment (question 3's option (b)). On; off only in the legacy comparison's
    /// "without the controls' Δcm" (m7-strip-step2.md, "The legacy comparison").
    pub(crate) controls_moment: bool,
    #[cfg(test)]
    pub(crate) past_90: super::jump_180::Past90,
    /// Test-only: the controls turn a strip less with the wind from behind (m7-section-past-90-plan.md).
    #[cfg(test)]
    pub(crate) controls_scaled: bool,
}

impl Default for SectionSettings {
    fn default() -> Self {
        Self {
            flap_rise: 5.0 * DEG,
            flap_fall_end: 90.0 * DEG,
            moment_fade_end: 90.0 * DEG,
            limit_fade: 10.0 * DEG,
            controls_moment: true,
            #[cfg(test)]
            past_90: super::jump_180::chosen(),
            #[cfg(test)]
            controls_scaled: super::section_past_90::controls_scaled(),
        }
    }
}

/// One strip's control terms at the evaluation's commands, fixed through its solve.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct ControlTerms {
    /// Σ share × angle_per_command × command × factor(δ), with the trim's factor 1.
    pub(crate) angle: f64,
    /// The flaps' cl_max increment, Σ share × cl_max_increment(δ).
    pub(crate) cl_max_increment: f64,
    /// What the other controls add to cl at the stall in positive lift and at the one in negative
    /// lift, Σ share × ±lift_limit_change(|δ|).
    pub(crate) upper: f64,
    pub(crate) lower: f64,
    /// How far the two stalls' angles move, by (Δ + upper) / a0 and lower / a0.
    pub(crate) angle_shift: f64,
    pub(crate) lower_shift: f64,
    /// Σ Glauert's moment × share × factor(δ) × δ, before the fade F.
    pub(crate) moment: f64,
}

impl Polar {
    /// The flap weight S(α_e) (item 3): 0 below α_L0 − 5°, rising by smoothstep to 1 at α_L0,
    /// 1 up to α_max + Δα, falling by smoothstep to 0 at 90°.
    pub(crate) fn flap_weight(&self, alpha_e: f64, shift: f64, s: &SectionSettings) -> f64 {
        let rise = smoothstep(self.alpha_zero_lift - s.flap_rise, self.alpha_zero_lift, alpha_e);
        let fall = 1.0 - smoothstep(self.alpha_max + shift, s.flap_fall_end, alpha_e);
        rise * fall
    }

    /// The strip's stall angles in negative and in positive lift.
    pub(crate) fn stalls(&self, c: &ControlTerms) -> [f64; 2] {
        [self.alpha_min + c.lower_shift, self.alpha_max + c.angle_shift]
    }

    /// The controls' moment fade F(α_e) (item 3): 1 between the strip's `stalls`, falling by
    /// smoothstep in |α_e| from each to 0 at 90°.
    pub(crate) fn moment_fade(&self, alpha_e: f64, stalls: [f64; 2], s: &SectionSettings) -> f64 {
        let [low, high] = stalls;
        if alpha_e > high {
            1.0 - smoothstep(high, s.moment_fade_end, alpha_e)
        } else if alpha_e < low {
            1.0 - smoothstep(-low, s.moment_fade_end, -alpha_e)
        } else {
            1.0
        }
    }

    /// What the ailerons, the elevator and the rudder add to cl through the section's limits
    /// (m7-strip-profile-revision-2.md, change 4): `upper` in positive lift and `lower` in negative,
    /// each growing by smoothstep from nothing at α_L0 to all of it at its own stall, and fading out past
    /// that.
    pub(crate) fn limit_change(&self, alpha_e: f64, c: &ControlTerms, s: &SectionSettings) -> f64 {
        let [low, high] = self.stalls(c);
        let zero = self.alpha_zero_lift;
        let up = smoothstep(0.0, high - zero, alpha_e - zero);
        let down = smoothstep(0.0, zero - low, zero - alpha_e);
        let above = 1.0 - smoothstep(high, high + s.limit_fade, alpha_e);
        let below = 1.0 - smoothstep(-low, -low + s.limit_fade, -alpha_e);
        c.upper * up * above + c.lower * down * below
    }

    /// The section at the effective angle, with its controls' terms: the flapped table
    /// cl(α_e − Δα S) + Δ S, its cd and cm at the shifted angle, and the controls' moment. The
    /// other controls' change of the limits shifts the table the same way.
    pub(crate) fn section(&self, alpha_e: f64, c: &ControlTerms, s: &SectionSettings) -> Coefficients {
        let mut out = if c.upper != 0.0 || c.lower != 0.0 {
            let flaps = c.cl_max_increment * self.flap_weight(alpha_e, c.angle_shift, s);
            let change = flaps + self.limit_change(alpha_e, c, s);
            let mut shifted = self.at(alpha_e - change / self.lift_slope);
            shifted.cl += change;
            shifted
        } else if c.cl_max_increment == 0.0 {
            self.at(alpha_e)
        } else {
            let weight = self.flap_weight(alpha_e, c.angle_shift, s);
            let mut shifted = self.at(alpha_e - c.angle_shift * weight);
            shifted.cl += c.cl_max_increment * weight;
            shifted
        };
        if s.controls_moment && c.moment != 0.0 {
            out.cm += c.moment * self.moment_fade(alpha_e, self.stalls(c), s);
        }
        out
    }

    /// Whether the effective angle is inside the strip's attached range, between its `stalls`.
    pub(crate) fn attached(&self, alpha_e: f64, c: &ControlTerms) -> bool {
        let [low, high] = self.stalls(c);
        alpha_e >= low && alpha_e <= high
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Gate 2's section: cl = 2π α across ±20°, nodes every 1°, with a bounded full-circle
    /// continuation beyond (never reached at gate 2's 1°); cd and cm zero.
    pub(crate) fn thin_airfoil() -> Polar {
        let mut deg: Vec<f64> = vec![-180.0, -150.0, -120.0, -90.0, -60.0, -30.0];
        deg.extend((-20..=20).map(f64::from));
        deg.extend([30.0, 60.0, 90.0, 120.0, 150.0, 180.0]);
        let alpha: Vec<f64> = deg
            .iter()
            .map(|&d| {
                if d == 180.0 {
                    PI
                } else if d == -180.0 {
                    -PI
                } else {
                    d * DEG
                }
            })
            .collect();
        let cl: Vec<f64> = alpha
            .iter()
            .zip(&deg)
            .map(|(&a, &d)| {
                if d.abs() <= 20.0 {
                    2.0 * PI * a
                } else if d.abs() == 180.0 {
                    0.0
                } else {
                    fdlibm::sin(2.0 * a)
                }
            })
            .collect();
        let zero = vec![0.0; alpha.len()];
        Polar::new(&alpha, &cl, &zero, &zero).unwrap()
    }

    #[test]
    fn the_thin_airfoil_section_is_its_line() {
        let p = thin_airfoil();
        assert!(p.alpha_zero_lift.abs() < 1e-18, "{}", p.alpha_zero_lift);
        assert!((p.lift_slope / (2.0 * PI) - 1.0).abs() < 1e-14, "{}", p.lift_slope);
        assert_eq!((p.alpha_max, p.alpha_min), (20.0 * DEG, -20.0 * DEG));
        for d in [-19.5, -3.25, 0.0, 1.0, 7.75, 19.9] {
            let a = d * DEG;
            assert!((p.at(a).cl - 2.0 * PI * a).abs() < 1e-14, "{d}");
        }
        assert_eq!(p.at(PI), p.at(-PI));
        assert_eq!(p.at(PI + 0.1), p.at(-PI + 0.1));
    }

    #[test]
    fn a_node_gives_its_values_to_the_bit() {
        let p = thin_airfoil();
        for i in 0..p.alpha.len() {
            let c = p.at(p.alpha[i]);
            assert_eq!((c.cl, c.cd, c.cm), (p.cl[i], p.cd[i], p.cm[i]), "node {i}");
        }
    }

    #[test]
    fn the_bisection_finds_every_bracket_at_every_length() {
        // −π, k nodes spread below −10°, the slope window's nodes every 1°, then π.
        for k in 0..40 {
            let mut alpha = vec![-PI];
            alpha.extend((1..=k).map(|i| -PI + (PI - 10.0 * DEG) * i as f64 / (k + 1) as f64));
            alpha.extend((-2..=6).map(|d| f64::from(d) * DEG));
            alpha.push(PI);
            let n = alpha.len();
            let mut cl: Vec<f64> = alpha.iter().map(|&a| fdlibm::sin(a)).collect();
            cl[n - 1] = cl[0];
            let zero = vec![0.0; n];
            let p = Polar::new(&alpha, &cl, &zero, &zero).unwrap();
            for j in 0..n {
                assert_eq!(p.bracket(p.alpha[j]), j, "length {n}");
                if j + 1 < n {
                    assert_eq!(p.bracket(0.5 * (p.alpha[j] + p.alpha[j + 1])), j, "length {n}");
                }
            }
        }
    }

    #[test]
    fn tables_hold_their_ends() {
        let t = [[-0.5, 0.8], [0.0, 1.0], [0.3, 0.7]];
        assert_eq!(table(&t, -1.0, 9.0), 0.8);
        assert_eq!(table(&t, 0.0, 9.0), 1.0);
        assert_eq!(table(&t, 0.3, 9.0), 0.7);
        assert_eq!(table(&t, 1.0, 9.0), 0.7);
        assert!((table(&t, 0.15, 9.0) - 0.85).abs() < 1e-15);
        assert_eq!(table(&[], 0.2, 1.0), 1.0);
    }

    #[test]
    fn glauert_s_moment_vanishes_for_a_whole_section_and_is_negative_for_a_flap() {
        assert_eq!(glauert_moment(0.0), 0.0);
        assert_eq!(glauert_moment(1.0), 0.0);
        // A quarter-chord flap: θ = 120°, −½ (√3/2)(3/2).
        assert!((glauert_moment(0.25) + 0.375 * 3f64.sqrt()).abs() < 1e-15);
        assert!(glauert_moment(0.3) < 0.0);
    }

    #[test]
    fn the_weights_and_fade_reach_their_ends() {
        let p = thin_airfoil();
        let s = SectionSettings::default();
        let shift = 2.0 * DEG;
        assert_eq!(p.flap_weight(p.alpha_zero_lift - s.flap_rise, shift, &s), 0.0);
        assert_eq!(p.flap_weight(p.alpha_zero_lift, shift, &s), 1.0);
        assert_eq!(p.flap_weight(p.alpha_max + shift, shift, &s), 1.0);
        assert_eq!(p.flap_weight(90.0 * DEG, shift, &s), 0.0);
        let stalls = p.stalls(&ControlTerms { angle_shift: shift, ..ControlTerms::default() });
        assert_eq!(stalls, [p.alpha_min, p.alpha_max + shift]);
        assert_eq!(p.moment_fade(p.alpha_max + shift, stalls, &s), 1.0);
        assert_eq!(p.moment_fade(p.alpha_min, stalls, &s), 1.0);
        assert_eq!(p.moment_fade(90.0 * DEG, stalls, &s), 0.0);
        assert_eq!(p.moment_fade(-90.0 * DEG, stalls, &s), 0.0);
        assert_eq!(p.moment_fade(-170.0 * DEG, stalls, &s), 0.0);
    }

    /// Change 4 of m7-strip-profile-revision-2.md: nothing at the angle of no lift, all of each side's
    /// change at that side's own stall, and the mirrored section's change mirrored to the bit.
    #[test]
    fn a_limit_s_change_grows_from_no_lift_to_each_stall() {
        let p = Polar { alpha_zero_lift: 0.0, ..thin_airfoil() };
        let s = SectionSettings::default();
        let terms = |upper: f64, lower: f64| ControlTerms {
            upper,
            lower,
            angle_shift: upper / p.lift_slope,
            lower_shift: lower / p.lift_slope,
            ..ControlTerms::default()
        };
        // A rudder one way, and the other way in the mirror.
        let (one, other) = (terms(0.47, 0.67), terms(-0.67, -0.47));
        let [low, high] = p.stalls(&one);
        assert_eq!(p.limit_change(0.0, &one, &s), 0.0);
        assert_eq!(p.limit_change(high, &one, &s), 0.47);
        assert_eq!(p.limit_change(low, &one, &s), 0.67);
        for k in -1800..=1800 {
            let a = 0.1 * f64::from(k) * DEG;
            assert_eq!(p.limit_change(a, &one, &s), -p.limit_change(-a, &other, &s), "{a}");
        }
    }
}
