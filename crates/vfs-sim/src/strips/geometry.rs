//! Strips, bound lines and influence (m7-strip-step2.md, item 2). A `System` is one solve's
//! strips: the wing's halves together, the half-tails together, or the fin. `Prepared` is the
//! evaluator's form of a definition, or of a test's strip sets (gate 2).
use std::ops::Range;
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::flight_model::{
    LiftingSurfaceDefinition, LiftingSurfaceKind, PanelDefinition, StripAerodynamicsDefinition, StripControl,
};
use vfs_core::math::{Vec3, add, cross, dot, hypot, scale, sub};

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
    /// The change of the section's greatest lift against the deflection's size, with the lift and
    /// against it; both empty without one.
    pub(crate) limit: [Vec<[f64; 2]>; 2],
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
        Self {
            kind,
            deflection_per_command,
            angle_per_command,
            large_deflection,
            cl_max_increment,
            limit: [Vec::new(), Vec::new()],
            glauert,
        }
    }

    /// With a definition's `lift_limit_change`.
    fn limited(mut self, change: &[[f64; 3]]) -> Self {
        self.limit = [1, 2].map(|column| change.iter().map(|p| [p[0], p[column]]).collect());
        self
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
    /// swapped; per strip, None where its root is free.
    pub(crate) root_images: Vec<Option<[Vec3; 2]>>,
    /// The velocity at control point i per unit circulation of strip j, [i n + j].
    pub(crate) influence: Vec<Vec3>,
}

/// A strip's horseshoe reflected in the plane z = `z` with its ends swapped (proposal 4): the
/// root image's bound segment, M b → M a.
pub(crate) fn root_image(s: &Strip, z: f64) -> [Vec3; 2] {
    let mirror = |p: Vec3| [p[0], p[1], 2.0 * z - p[2]];
    [mirror(s.b), mirror(s.a)]
}

impl System {
    pub(crate) fn empty() -> Self {
        Self::new(Vec::new(), Vec::new(), false, None)
    }

    /// Strips with their root images reflected in z = `root_plane_z`, or none.
    pub(crate) fn new(
        strips: Vec<Strip>,
        controls: Vec<Control>,
        bounded: bool,
        root_plane_z: Option<f64>,
    ) -> Self {
        let root_images = strips.iter().map(|s| root_plane_z.map(|z| root_image(s, z))).collect();
        Self::with_images(strips, controls, bounded, root_images)
    }

    pub(crate) fn with_images(
        strips: Vec<Strip>,
        controls: Vec<Control>,
        bounded: bool,
        root_images: Vec<Option<[Vec3; 2]>>,
    ) -> Self {
        assert_eq!(root_images.len(), strips.len(), "a root image, or none, per strip");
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
        if let Some([ia, ib]) = self.root_images[j] {
            v = add(v, horseshoe(p, ia, ib, AFT, wb, wa));
        }
        v
    }

    /// The same for strip j's ground images: every horseshoe reflected in `ground` and its
    /// circulation reversed (ends swapped), the legs along the reflection of aft.
    pub(crate) fn image_at(&self, j: usize, p: Vec3, ground: &Mirror, aft: Vec3, weighted: bool) -> Vec3 {
        let s = &self.strips[j];
        let [wa, wb] = if weighted { s.leg_weights } else { [1.0, 1.0] };
        let mut v = horseshoe(p, ground.point(s.b), ground.point(s.a), aft, wb, wa);
        if let Some([ia, ib]) = self.root_images[j] {
            v = add(v, horseshoe(p, ground.point(ib), ground.point(ia), aft, wa, wb));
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
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Body {
    pub(crate) drag_area: f64,
    pub(crate) drag_point: Vec3,
    pub(crate) wing_height_roll: f64,
    /// The side force's table and point, and the yaw's table; empty without them.
    pub(crate) side_force: Vec<[f64; 2]>,
    pub(crate) side_point: Vec3,
    pub(crate) yaw: Vec<[f64; 2]>,
}

/// The warning strip (item 2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Warning {
    pub(crate) system: usize,
    pub(crate) strip: usize,
    pub(crate) margin: f64,
}

/// The propeller disk (m7-strip-step3.md, item 2): its center, on the body x-axis's direction,
/// its radius, the aircraft's `prop_diameter / 2`, and the slipstream's edge band.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Propwash {
    pub(crate) hub: Vec3,
    pub(crate) radius: f64,
    pub(crate) band: f64,
}

/// The lags' numbers (item 3): U_min, and each lag's dᵢ, the wing's mean quarter-chord x less
/// the strip's reference x, tail strips then fin strips in system order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Lag {
    pub(crate) minimum_speed: f64,
    pub(crate) tail_distance: Vec<f64>,
    pub(crate) fin_distance: Vec<f64>,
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
    /// What multiplies the factor, by the body tables' angle; empty for 1.
    pub(crate) fin_sideslip_fade: Vec<[f64; 2]>,
    pub(crate) warning: Option<Warning>,
    /// A definition's propeller disk and lags (step 3); none for a test's strip sets.
    pub(crate) propwash: Option<Propwash>,
    pub(crate) lag: Option<Lag>,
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
            fin_sideslip_fade: Vec::new(),
            warning,
            propwash: None,
            lag: None,
        }
    }
}

/// A panel's span, hypot(dy, dz), as the validation measures it.
pub(crate) fn panel_span(p: &PanelDefinition) -> f64 {
    hypot(&[
        p.tip_leading_edge_m[1] - p.root_leading_edge_m[1],
        p.tip_leading_edge_m[2] - p.root_leading_edge_m[2],
    ])
}

/// The point at `t` from `a` to `b`, `b` itself at t = 1 so a panel's corners are exact.
fn along(a: f64, b: f64, t: f64) -> f64 {
    if t == 1.0 { b } else { a + t * (b - a) }
}

fn along3(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    [along(a[0], b[0], t), along(a[1], b[1], t), along(a[2], b[2], t)]
}

/// The plane of a surface's bound lines (proposal 3): x = ∫ c x_c/4 ds / ∫ c ds, in closed form
/// per panel, c and x_c/4 both linear in s.
pub(crate) fn bound_line_x(surface: &LiftingSurfaceDefinition) -> f64 {
    let (mut moment, mut area) = (0.0, 0.0);
    for p in &surface.panels {
        let l = panel_span(p);
        let (c0, c1) = (p.root_chord_m, p.tip_chord_m);
        let x0 = p.root_leading_edge_m[0] - 0.25 * c0;
        let x1 = p.tip_leading_edge_m[0] - 0.25 * c1;
        let (dc, dx) = (c1 - c0, x1 - x0);
        moment += l * (c0 * x0 + 0.5 * (c0 * dx + dc * x0) + dc * dx / 3.0);
        area += l * 0.5 * (c0 + c1);
    }
    moment / area
}

/// The share of a span from `s0` to `s1` that a control from `start` to `end` covers.
pub(crate) fn share(s0: f64, s1: f64, start: f64, end: f64) -> f64 {
    (s1.min(end) - s0.max(start)).max(0.0) / (s1 - s0)
}

/// The fuselage band's weight of a wing leg at `y` for a strip `width` wide in y (proposal 4):
/// the share of the interval of that width centered on it outside |y| < `half_width`.
pub(crate) fn band_weight(y: f64, width: f64, half_width: f64) -> f64 {
    ((y.abs() + 0.5 * width - half_width) / width).clamp(0.0, 1.0)
}

/// `prepare` (item 2): a definition's strips, bound lines, shares, band, influence and polars,
/// and (step 3) its propeller disk, of the aircraft's `prop_diameter`, and its lags. It expects a
/// definition the validation (step 3a's `checked_definition`) accepts, and refuses only what it
/// can't build, and a tail or fin strip that isn't aft of the wing.
pub(crate) fn prepare(
    d: &StripAerodynamicsDefinition,
    wing_area: f64,
    prop_diameter: f64,
) -> Result<Prepared, String> {
    let prepared = build(d, wing_area, prop_diameter)?;
    let lag = prepared.lag.as_ref().expect("build makes the lags");
    for (k, distances) in [(TAIL, &lag.tail_distance), (FIN, &lag.fin_distance)] {
        if let Some((i, d)) = distances.iter().enumerate().find(|(_, d)| d.is_nan() || **d <= 0.0) {
            return Err(format!(
                "{} strip {i} isn't aft of the wing's mean quarter chord: d {d}",
                ["the wing's", "the tail's", "the fin's"][k]
            ));
        }
    }
    Ok(prepared)
}

/// `prepare` without its refusal of a lag's distance ≤ 0 (step 3a): every distance as computed.
/// `checked_definition`'s E1 and N3 call it.
pub(crate) fn build(
    d: &StripAerodynamicsDefinition,
    wing_area: f64,
    prop_diameter: f64,
) -> Result<Prepared, String> {
    #[cfg(test)]
    let d = &*super::section_past_90::on_trial(d);
    let polars = d
        .polars
        .iter()
        .map(|p| {
            Polar::new(&p.alpha_rad, &p.cl, &p.cd, &p.cm_quarter_chord).map_err(|e| format!("{}: {e}", p.id))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut strips: [Vec<Strip>; 3] = Default::default();
    let mut images: [Vec<Option<[Vec3; 2]>>; 3] = Default::default();
    let mut controls: [Vec<Control>; 3] = Default::default();
    let mut surfaces = Vec::new();
    let mut warning = None;
    let half_width = d.interference.fuselage_half_width_m;
    for surface in &d.surfaces {
        let k = match surface.kind {
            LiftingSurfaceKind::Wing => WING,
            LiftingSurfaceKind::HorizontalTail => TAIL,
            LiftingSurfaceKind::Fin => FIN,
        };
        let first = surface.panels.first().ok_or_else(|| format!("{}: no panels", surface.id))?;
        let offset = controls[k].len();
        for c in &surface.controls {
            let control = Control::new(
                c.control,
                c.chord_fraction,
                c.deflection_per_command_rad,
                c.angle_per_command_rad,
                c.large_deflection.clone(),
                c.cl_max_increment.clone(),
            );
            controls[k].push(control.limited(&c.lift_limit_change));
        }
        // Each panel's strips, from its break's strip index (step 1's strip-edge check).
        let spans: Vec<f64> = surface.panels.iter().map(panel_span).collect();
        let total: f64 = spans.iter().sum();
        let n = surface.strips as usize;
        let mut counts = Vec::with_capacity(spans.len());
        let (mut reached, mut last) = (0.0, 0);
        for (i, l) in spans.iter().enumerate() {
            reached += l;
            let q = if i + 1 == spans.len() { n } else { ((reached * n as f64) / total).round() as usize };
            if q <= last || q > n {
                return Err(format!("{}: panel {i} holds no strip", surface.id));
            }
            counts.push(q - last);
            last = q;
        }
        let x_bound = bound_line_x(surface);
        // The wing's and half-tails' bound segments run +y, so a half that runs toward −y is
        // taken tip to root; the fin's run root to tip.
        let flip = surface.kind != LiftingSurfaceKind::Fin
            && first.tip_leading_edge_m[1] < first.root_leading_edge_m[1];
        let root_z = first.root_leading_edge_m[2];
        let start = strips[k].len();
        let mut s_start = 0.0;
        for (p, (&l, &m)) in surface.panels.iter().zip(spans.iter().zip(&counts)) {
            let polar = d
                .polars
                .iter()
                .position(|q| q.id == p.polar)
                .ok_or_else(|| format!("{}: polar {}", surface.id, p.polar))?;
            let edge = |t: f64| along3(p.root_leading_edge_m, p.tip_leading_edge_m, t);
            let chord = |t: f64| along(p.root_chord_m, p.tip_chord_m, t);
            let quarter = |t: f64| {
                let e = edge(t);
                [e[0] - 0.25 * chord(t), e[1], e[2]]
            };
            for i in 0..m {
                let (t0, t1) = (i as f64 / m as f64, (i + 1) as f64 / m as f64);
                let tm = (2 * i + 1) as f64 / (2 * m) as f64;
                let (e0, e1) = (edge(t0), edge(t1));
                let (p0, p1) = ([x_bound, e0[1], e0[2]], [x_bound, e1[1], e1[2]]);
                let (a, b, direction) = if flip {
                    (p1, p0, sub(quarter(t0), quarter(t1)))
                } else {
                    (p0, p1, sub(quarter(t1), quarter(t0)))
                };
                let incidence = along(p.root_incidence_rad, p.tip_incidence_rad, tm);
                let mut strip = Strip::new(a, b, quarter(tm), direction, chord(tm), incidence, polar);
                let (s0, s1) = (s_start + t0 * l, s_start + t1 * l);
                for (ci, c) in surface.controls.iter().enumerate() {
                    let covered = share(s0, s1, c.span_start_m, c.span_end_m);
                    if covered > 0.0 {
                        strip.controls.push((offset + ci, covered));
                    }
                }
                if k == WING {
                    let width = (b[1] - a[1]).abs();
                    strip.leg_weights =
                        [band_weight(a[1], width, half_width), band_weight(b[1], width, half_width)];
                }
                images[k].push(surface.reflected_at_root.then(|| root_image(&strip, root_z)));
                strips[k].push(strip);
                // The warning strip: s0 ≤ station < s1, the surface's last strip taking its end.
                if surface.id == d.stall_warning.surface && warning.is_none() {
                    let station = d.stall_warning.span_station_m;
                    let last_strip = strips[k].len() - start == n;
                    if s0 <= station && (station < s1 || last_strip && station <= s1) {
                        warning = Some(Warning {
                            system: k,
                            strip: strips[k].len() - 1,
                            margin: d.stall_warning.margin_rad,
                        });
                    }
                }
            }
            s_start += l;
        }
        surfaces.push((k, start..strips[k].len()));
    }
    let warning = warning.ok_or("the stall warning's surface and station hold no strip")?;
    // The wing's reference numbers (item 2).
    let wings: Vec<&PanelDefinition> =
        d.surfaces.iter().filter(|s| s.kind == LiftingSurfaceKind::Wing).flat_map(|s| &s.panels).collect();
    let half_span = wings
        .iter()
        .map(|p| p.root_leading_edge_m[1].abs().max(p.tip_leading_edge_m[1].abs()))
        .fold(0.0, f64::max);
    let (mut c2, mut c1) = (0.0, 0.0);
    for p in &wings {
        let (a, dc, l) = (p.root_chord_m, p.tip_chord_m - p.root_chord_m, panel_span(p));
        c2 += l * (a * a + a * dc + dc * dc / 3.0);
        c1 += l * (a + 0.5 * dc);
    }
    let (mut weight, mut mean) = (0.0, [0.0; 3]);
    for s in &strips[WING] {
        let area = s.chord * s.length;
        weight += area;
        mean = add(mean, scale(s.reference, area));
    }
    let reference = Reference {
        area: wing_area,
        span: 2.0 * half_span,
        mac: c2 / c1,
        mean_point: scale(mean, 1.0 / weight),
    };
    // The lags' dᵢ (step 3, item 3): the wing's mean quarter-chord x less each receiving
    // strip's reference x, along the body x-axis. `prepare` refuses a strip ahead of the wing.
    let distances = |k: usize| -> Vec<f64> {
        strips[k].iter().map(|s| reference.mean_point[0] - s.reference[0]).collect()
    };
    let lag = Lag {
        minimum_speed: d.lag.minimum_airspeed_mps,
        tail_distance: distances(TAIL),
        fin_distance: distances(FIN),
    };
    let [sw, st, sf] = strips;
    let [iw, it, i_f] = images;
    let [cw, ct, cf] = controls;
    let systems = [
        System::with_images(sw, cw, false, iw),
        System::with_images(st, ct, true, it),
        System::with_images(sf, cf, true, i_f),
    ];
    let body = Body {
        drag_area: d.body.drag_area_m2,
        drag_point: d.body.drag_point_m,
        wing_height_roll: d.body.wing_height_roll_per_rad,
        side_force: d.body.side_force_per_rad.clone(),
        side_point: d.body.side_force_point_m.unwrap_or_default(),
        yaw: d.body.yaw_per_rad.clone(),
    };
    let mut prepared = Prepared::new(
        systems,
        surfaces,
        polars,
        reference,
        body,
        d.interference.fin_sideslip_factor,
        Some(warning),
    );
    prepared.propwash =
        Some(Propwash { hub: d.propwash.hub_m, radius: 0.5 * prop_diameter, band: d.propwash.edge_band_m });
    prepared.lag = Some(lag);
    prepared.fin_sideslip_fade.clone_from(&d.interference.fin_sideslip_fade);
    Ok(prepared)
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
