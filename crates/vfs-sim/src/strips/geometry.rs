//! Strips, bound lines and influence (m7-strip-step2.md, item 2). A `System` is one solve's
//! strips: the wing's halves together, the half-tails together, or the fin. `Prepared` is the
//! evaluator's form of a definition, or of a test's strip sets (gate 2).
use std::ops::Range;
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::flight_model::StripControl;
use vfs_core::math::{Vec3, add, cross, dot, scale, sub};

use super::section::{Polar, glauert_moment};
use super::vortex::{AFT, Mirror, horseshoe};

pub(crate) fn length(v: Vec3) -> f64 {
    fdlibm::sqrt(dot(v, v))
}

/// One strip: its bound segment, where its section is taken, and its axes (item 2).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Strip {
    /// The bound segment, +y on the wing and half-tails, root to tip on the fin.
    pub(crate) a: Vec3,
    pub(crate) b: Vec3,
    /// The segment's midpoint, where the induced velocity is taken.
    pub(crate) control_point: Vec3,
    /// The leading edge at mid-span moved ¼c aft along x: the onset, section and force.
    pub(crate) reference: Vec3,
    /// ŝ, the true quarter chord's direction; ĉ, −x made normal to ŝ; n̂ = ŝ × ĉ.
    pub(crate) span_axis: Vec3,
    pub(crate) chord_axis: Vec3,
    pub(crate) normal: Vec3,
    /// l̂, the bound segment's direction, and its length, the strip's span s1 − s0.
    pub(crate) bound_axis: Vec3,
    pub(crate) length: f64,
    pub(crate) chord: f64,
    /// The section's incidence at mid-span.
    pub(crate) incidence: f64,
    /// Its polar, an index into `Prepared::polars`.
    pub(crate) polar: usize,
    /// (control, share): an index into its system's controls and the share of the strip's span
    /// the control covers.
    pub(crate) controls: Vec<(usize, f64)>,
    /// The fuselage band's weights of the legs at `a` and `b`, in the fin's sidewash.
    pub(crate) leg_weights: [f64; 2],
}

impl Strip {
    /// A strip from its bound segment, reference point and oriented quarter-chord direction.
    pub(crate) fn new(
        a: Vec3,
        b: Vec3,
        reference: Vec3,
        span_direction: Vec3,
        chord: f64,
        incidence: f64,
        polar: usize,
    ) -> Self {
        let span_axis = scale(span_direction, 1.0 / length(span_direction));
        let along = sub(AFT, scale(span_axis, dot(AFT, span_axis)));
        let chord_axis = scale(along, 1.0 / length(along));
        let bound = sub(b, a);
        let l = length(bound);
        Self {
            a,
            b,
            control_point: scale(add(a, b), 0.5),
            reference,
            span_axis,
            chord_axis,
            normal: cross(span_axis, chord_axis),
            bound_axis: scale(bound, 1.0 / l),
            length: l,
            chord,
            incidence,
            polar,
            controls: Vec::new(),
            leg_weights: [1.0, 1.0],
        }
    }
}

/// A control span as the evaluator uses it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Control {
    pub(crate) kind: StripControl,
    pub(crate) deflection_per_command: f64,
    pub(crate) angle_per_command: f64,
    pub(crate) large_deflection: Vec<[f64; 2]>,
    pub(crate) cl_max_increment: Vec<[f64; 2]>,
    /// Glauert's moment per unit of hinge deflection; 0 for the trim.
    pub(crate) glauert: f64,
}

impl Control {
    pub(crate) fn new(
        kind: StripControl,
        chord_fraction: f64,
        deflection_per_command: f64,
        angle_per_command: f64,
        large_deflection: Vec<[f64; 2]>,
        cl_max_increment: Vec<[f64; 2]>,
    ) -> Self {
        let glauert = if kind == StripControl::Trim { 0.0 } else { glauert_moment(chord_fraction) };
        Self { kind, deflection_per_command, angle_per_command, large_deflection, cl_max_increment, glauert }
    }
}

/// One solve's strips, their controls and their own influence in free air.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct System {
    pub(crate) strips: Vec<Strip>,
    pub(crate) controls: Vec<Control>,
    /// The tail's and fin's circulation equation is bounded where the flow runs along a bound
    /// line (item 5, question 5); the wing's isn't.
    pub(crate) bounded: bool,
    /// The fin's root image (proposal 4): each horseshoe reflected in z = z_root, its ends
    /// swapped. Empty where the root is free.
    pub(crate) root_images: Vec<[Vec3; 2]>,
    /// The velocity at control point i per unit circulation of strip j, [i n + j].
    pub(crate) influence: Vec<Vec3>,
}

impl System {
    pub(crate) fn empty() -> Self {
        Self::new(Vec::new(), Vec::new(), false, None)
    }

    pub(crate) fn new(
        strips: Vec<Strip>,
        controls: Vec<Control>,
        bounded: bool,
        root_plane_z: Option<f64>,
    ) -> Self {
        let mirror = |p: Vec3| [p[0], p[1], 2.0 * root_plane_z.unwrap_or(0.0) - p[2]];
        let root_images = match root_plane_z {
            Some(_) => strips.iter().map(|s| [mirror(s.b), mirror(s.a)]).collect(),
            None => Vec::new(),
        };
        let mut system = Self { strips, controls, bounded, root_images, influence: Vec::new() };
        let points: Vec<Vec3> = system.strips.iter().map(|s| s.control_point).collect();
        system.influence = system.influence_at(&points, false);
        system
    }

    pub(crate) fn len(&self) -> usize {
        self.strips.len()
    }

    /// The velocity at `p` per unit circulation of strip j in free air, its root image
    /// included; `weighted` scales its legs by the fuselage band's weights.
    pub(crate) fn at(&self, j: usize, p: Vec3, weighted: bool) -> Vec3 {
        let s = &self.strips[j];
        let [wa, wb] = if weighted { s.leg_weights } else { [1.0, 1.0] };
        let mut v = horseshoe(p, s.a, s.b, AFT, wa, wb);
        if let Some([ia, ib]) = self.root_images.get(j) {
            v = add(v, horseshoe(p, *ia, *ib, AFT, wb, wa));
        }
        v
    }

    /// The same for strip j's ground images: every horseshoe reflected in `ground` and its
    /// circulation reversed (ends swapped), the legs along the reflection of aft.
    pub(crate) fn image_at(&self, j: usize, p: Vec3, ground: &Mirror, aft: Vec3, weighted: bool) -> Vec3 {
        let s = &self.strips[j];
        let [wa, wb] = if weighted { s.leg_weights } else { [1.0, 1.0] };
        let mut v = horseshoe(p, ground.point(s.b), ground.point(s.a), aft, wb, wa);
        if let Some([ia, ib]) = self.root_images.get(j) {
            v = add(v, horseshoe(p, ground.point(*ib), ground.point(*ia), aft, wa, wb));
        }
        v
    }

    /// The influence of this system's strips at `points`, [i n + j], in free air.
    pub(crate) fn influence_at(&self, points: &[Vec3], weighted: bool) -> Vec<Vec3> {
        let mut out = Vec::with_capacity(points.len() * self.len());
        for &p in points {
            for j in 0..self.len() {
                out.push(self.at(j, p, weighted));
            }
        }
        out
    }
}

/// The wing's reference numbers, for the coefficients and the ground fade (item 2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Reference {
    /// The definition's `wing_area`; in gate 2, the strips' own area.
    pub(crate) area: f64,
    /// Twice the wing halves' greatest |y|.
    pub(crate) span: f64,
    /// The wing's MAC, ∫ c² ds / ∫ c ds.
    pub(crate) mac: f64,
    /// The area-weighted mean of the wing strips' reference points.
    pub(crate) mean_point: Vec3,
}

/// The body element (step 1's item 5).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Body {
    pub(crate) drag_area: f64,
    pub(crate) drag_point: Vec3,
    pub(crate) wing_height_roll: f64,
}

/// The warning strip (item 2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Warning {
    pub(crate) system: usize,
    pub(crate) strip: usize,
    pub(crate) margin: f64,
}

pub(crate) const WING: usize = 0;
pub(crate) const TAIL: usize = 1;
pub(crate) const FIN: usize = 2;

/// The evaluator's prepared form (item 1's `prepare`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Prepared {
    /// The wing, the tail and the fin, any of them empty.
    pub(crate) systems: [System; 3],
    /// The surfaces in definition order: (system, its strips' range there).
    pub(crate) surfaces: Vec<(usize, Range<usize>)>,
    /// The wing's influence at the tail's control points, every leg included, and at the
    /// fin's with the band's weights: [i n_wing + j].
    pub(crate) wing_at_tail: Vec<Vec3>,
    pub(crate) wing_at_fin: Vec<Vec3>,
    pub(crate) polars: Vec<Polar>,
    pub(crate) reference: Reference,
    pub(crate) body: Body,
    pub(crate) fin_sideslip_factor: f64,
    pub(crate) warning: Option<Warning>,
}

impl Prepared {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        systems: [System; 3],
        surfaces: Vec<(usize, Range<usize>)>,
        polars: Vec<Polar>,
        reference: Reference,
        body: Body,
        fin_sideslip_factor: f64,
        warning: Option<Warning>,
    ) -> Self {
        let points = |k: usize| -> Vec<Vec3> { systems[k].strips.iter().map(|s| s.control_point).collect() };
        let wing_at_tail = systems[WING].influence_at(&points(TAIL), false);
        let wing_at_fin = systems[WING].influence_at(&points(FIN), true);
        Self {
            systems,
            surfaces,
            wing_at_tail,
            wing_at_fin,
            polars,
            reference,
            body,
            fin_sideslip_factor,
            warning,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_carries_glauert_s_moment_but_the_trim_none() {
        let flap = Control::new(StripControl::Flaps, 0.25, 0.5, 0.3, vec![[0.0, 1.0]], vec![[0.0, 0.0]]);
        assert_eq!(flap.glauert, glauert_moment(0.25));
        assert!(flap.glauert < 0.0);
        let trim = Control::new(StripControl::Trim, 0.0, -0.1, -0.1, Vec::new(), Vec::new());
        assert_eq!(trim.glauert, 0.0);
    }

    #[test]
    fn a_strip_s_axes_follow_its_quarter_chord() {
        // A swept, dihedralled strip: ŝ along its quarter chord, ĉ aft and normal to ŝ, and
        // n̂ = ŝ × ĉ down; the bound segment's direction has no x.
        let s =
            Strip::new([0.0, 1.0, 0.0], [0.0, 2.0, -0.1], [-0.3, 1.5, -0.05], [-0.2, 1.0, -0.1], 1.2, 0.0, 0);
        assert!(dot(s.span_axis, s.chord_axis).abs() < 1e-16);
        assert!(s.chord_axis[0] < 0.0 && s.normal[2] > 0.0);
        assert!((length(s.normal) - 1.0).abs() < 1e-15);
        assert_eq!(s.bound_axis[0], 0.0);
        assert_eq!(s.control_point, [0.0, 1.5, -0.05]);
    }
}
