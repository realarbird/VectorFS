//! Straight vortex segments and semi-infinite trailing legs (m7-strip-step2.md, item 2): the
//! reference script's `bound` and `leg`, in body FRD, with the legs' direction a parameter so a
//! ground image's legs can follow the reflection.
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::math::{Vec3, add, cross, dot, scale, sub};

const INV_FOUR_PI: f64 = 1.0 / (4.0 * std::f64::consts::PI);
/// The only cutoff: a point within a relative distance of 1e-10 of a segment's line gets nothing
/// from that segment, |r1 × r2|² ≤ 1e-20 |r1|² |r2|². No vortex core.
const CUTOFF_SQ: f64 = 1e-20;
/// Free air's trailing legs run aft, along the body's −x.
pub(crate) const AFT: Vec3 = [-1.0, 0.0, 0.0];

/// The velocity at `p` per unit circulation of the straight segment `a` → `b`.
pub(crate) fn segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let r1 = sub(p, a);
    let r2 = sub(p, b);
    let c = cross(r1, r2);
    let c2 = dot(c, c);
    let s1 = dot(r1, r1);
    let s2 = dot(r2, r2);
    if c2 <= CUTOFF_SQ * s1 * s2 {
        return [0.0; 3];
    }
    let n1 = fdlibm::sqrt(s1);
    let n2 = fdlibm::sqrt(s2);
    let n12 = n1 * n2;
    let d12 = dot(r1, r2);
    // n1 n2 + r1·r2, without the cancellation beside the segment (r1·r2 < 0), where it is
    // |r1 × r2|² / (n1 n2 − r1·r2).
    let sum = if d12 >= 0.0 { n12 + d12 } else { c2 / (n12 - d12) };
    scale(c, (n1 + n2) * INV_FOUR_PI / (n12 * sum))
}

/// The velocity at `p` per unit circulation of the semi-infinite vortex from `q` to infinity
/// along the unit vector `u`.
pub(crate) fn leg(p: Vec3, q: Vec3, u: Vec3) -> Vec3 {
    let r = sub(p, q);
    let c = cross(u, r);
    let c2 = dot(c, c);
    let s = dot(r, r);
    if c2 <= CUTOFF_SQ * s {
        return [0.0; 3];
    }
    let n = fdlibm::sqrt(s);
    let ur = dot(u, r);
    // n (n − u·r), without the cancellation behind q (u·r > 0), where n − u·r is
    // |u × r|² / (n + u·r).
    let d = if ur <= 0.0 { n * (n - ur) } else { n * c2 / (n + ur) };
    scale(c, INV_FOUR_PI / d)
}

/// The horseshoe from infinity along `u` to `a`, `a` → `b`, and `b` to infinity along `u`, each
/// leg scaled by its weight (the fuselage band's, in the fin's sidewash; 1 otherwise).
pub(crate) fn horseshoe(p: Vec3, a: Vec3, b: Vec3, u: Vec3, weight_a: f64, weight_b: f64) -> Vec3 {
    let mut v = segment(p, a, b);
    if weight_b != 0.0 {
        v = add(v, scale(leg(p, b, u), weight_b));
    }
    if weight_a != 0.0 {
        v = sub(v, scale(leg(p, a, u), weight_a));
    }
    v
}

/// A plane's reflection: the ground's, or the fin's root plane's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Mirror {
    /// The plane's unit normal.
    pub(crate) normal: Vec3,
    /// The height above the plane, along the normal, of the body datum.
    pub(crate) datum_height: f64,
}

impl Mirror {
    pub(crate) fn height(&self, p: Vec3) -> f64 {
        self.datum_height + dot(self.normal, p)
    }
    pub(crate) fn point(&self, p: Vec3) -> Vec3 {
        sub(p, scale(self.normal, 2.0 * self.height(p)))
    }
    pub(crate) fn direction(&self, u: Vec3) -> Vec3 {
        sub(u, scale(self.normal, 2.0 * dot(u, self.normal)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_core::math::norm;

    fn close(a: Vec3, b: Vec3, tol: f64) -> bool {
        norm(sub(a, b)) <= tol * (1.0 + norm(b))
    }

    #[test]
    fn a_long_segment_is_an_infinite_line_and_a_leg_is_half_of_one() {
        // At distance h from an infinite line, |v| = 1 / (2π h); from a semi-infinite one that
        // starts abreast of the point, half of that.
        let h = 0.7;
        let p = [0.0, 0.0, h];
        let v = segment(p, [0.0, -1e7, 0.0], [0.0, 1e7, 0.0]);
        assert!(close(v, [1.0 / (2.0 * std::f64::consts::PI * h), 0.0, 0.0], 1e-12), "{v:?}");
        let l = leg(p, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert!(close(l, scale(v, 0.5), 1e-12), "{l:?}");
        // The leg is the segment's limit, in front of and behind its start.
        for p in [[3.0, 0.4, -0.2], [-3.0, 0.4, -0.2], [-40.0, 0.01, 0.02]] {
            let far = segment(p, [0.0, 0.0, 0.0], scale(AFT, 1e9));
            assert!(close(leg(p, [0.0; 3], AFT), far, 1e-8), "{p:?}");
        }
    }

    #[test]
    fn a_point_on_a_segment_s_line_gets_nothing() {
        let (a, b) = ([0.0, -1.0, 0.0], [0.0, 1.0, 0.0]);
        for p in [[0.0, 0.0, 0.0], [0.0, 3.0, 0.0], a, b, [0.0, 0.5, 1e-11]] {
            assert_eq!(segment(p, a, b), [0.0; 3], "{p:?}");
        }
        assert_eq!(leg([-5.0, 0.0, 0.0], [0.0; 3], AFT), [0.0; 3]);
        assert_eq!(leg([5.0, 0.0, 0.0], [0.0; 3], AFT), [0.0; 3]);
        assert_eq!(leg([0.0; 3], [0.0; 3], AFT), [0.0; 3]);
        assert_ne!(segment([0.0, 0.5, 1e-9], a, b), [0.0; 3]);
    }

    #[test]
    fn a_lifting_horseshoe_washes_down_between_its_legs() {
        // Positive circulation with the bound vortex along +y lifts (−z) in an aft-going
        // stream; between its legs it induces a downwash, +z in FRD.
        let v = horseshoe([0.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 1.0, 0.0], AFT, 1.0, 1.0);
        assert!(v[2] > 0.0 && v[0].abs() < 1e-15 && v[1].abs() < 1e-15, "{v:?}");
        assert!(close(v, [0.0, 0.0, 2.0 / (4.0 * std::f64::consts::PI)], 1e-15));
        let bound_only = horseshoe([0.3, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 1.0, 0.0], AFT, 0.0, 0.0);
        assert_eq!(bound_only, segment([0.3, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 1.0, 0.0]));
    }

    #[test]
    fn the_stable_forms_match_the_reference_s_where_it_is_well_conditioned() {
        // The reference's `bound` and `leg`, literally, at points away from the lines.
        fn reference_bound(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
            let (r1, r2) = (sub(p, a), sub(p, b));
            let (n1, n2) = (norm(r1), norm(r2));
            let c = cross(r1, r2);
            let d = n1 * n2 * (n1 * n2 + dot(r1, r2));
            scale(c, (n1 + n2) / (d * 4.0 * std::f64::consts::PI))
        }
        fn reference_leg(p: Vec3, q: Vec3, u: Vec3) -> Vec3 {
            let r = sub(p, q);
            let n = norm(r);
            scale(cross(u, r), 1.0 / (4.0 * std::f64::consts::PI * n * (n - dot(u, r))))
        }
        let (a, b) = ([0.1, -0.4, 0.2], [-0.2, 0.9, -0.1]);
        for p in [[0.5, 0.1, 0.3], [-2.0, 0.3, -0.7], [0.0, 0.25, 0.05], [3.0, -2.0, 1.0]] {
            assert!(close(segment(p, a, b), reference_bound(p, a, b), 1e-13), "{p:?}");
            assert!(close(leg(p, a, AFT), reference_leg(p, a, AFT), 1e-13), "{p:?}");
        }
    }

    #[test]
    fn a_mirror_reflects_points_and_directions() {
        let n = [0.6, 0.0, -0.8];
        let m = Mirror { normal: n, datum_height: 2.0 };
        let p = [1.0, 2.0, -0.5];
        let q = m.point(p);
        assert!((m.height(q) + m.height(p)).abs() < 1e-14);
        assert!(close(m.point(q), p, 1e-15));
        let u = m.direction(AFT);
        assert!((dot(u, n) + dot(AFT, n)).abs() < 1e-15 && (norm(u) - 1.0).abs() < 1e-15);
    }
}
