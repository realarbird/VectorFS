//! Gate E's checks (m7-strip-step2.md, "Gate E"), as functions of a definition and its
//! prepared form. Gate E runs them on the trainer's profile once it is frozen; until then the
//! evaluator's own tests run them on `fixture`'s definition, which isn't the gate. Each returns
//! its failures; the signs against the legacy (item 3) need the trainer and come with the
//! profile.
use std::f64::consts::PI;
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::flight_model::{LiftingSurfaceKind, StripAerodynamicsDefinition, StripControl};
use vfs_core::math::{DEG, Vec3, dot};

use super::evaluate::{Commands, Ground, Input, Output, Scratch, Settings, evaluate};
use super::geometry::{Prepared, TAIL, WING, prepare};
use super::section::SectionSettings;
use super::solve::control_terms;

/// The six coefficients: force over q S, rolling and yawing moments over q S b, pitching over
/// q S c̄, about the datum.
pub(crate) fn coefficients(p: &Prepared, out: &Output, q: f64) -> [f64; 6] {
    let r = &p.reference;
    let (qs, qsb, qsc) = (q * r.area, q * r.area * r.span, q * r.area * r.mac);
    [
        out.force[0] / qs,
        out.force[1] / qs,
        out.force[2] / qs,
        out.moment[0] / qsb,
        out.moment[1] / qsc,
        out.moment[2] / qsb,
    ]
}

/// A flight point: velocity through the air V (cos α cos β, sin β, sin α cos β) at the datum,
/// rotating about that velocity at Ω̂ = Ω b / 2V.
pub(crate) fn flight(
    p: &Prepared,
    alpha: f64,
    beta: f64,
    speed: f64,
    rate: f64,
    commands: Commands,
) -> Input {
    let axis =
        [fdlibm::cos(alpha) * fdlibm::cos(beta), fdlibm::sin(beta), fdlibm::sin(alpha) * fdlibm::cos(beta)];
    let omega = rate * 2.0 * speed / p.reference.span;
    Input {
        point: [0.0; 3],
        velocity: axis.map(|c| speed * c),
        rates: axis.map(|c| omega * c),
        density: 1.225,
        commands,
        ground: None,
        thrust_n: 0.0,
        gradient: None,
    }
}

/// A flight point as [`flight`] has it, rotating instead about the body axes at
/// `rates` (Ω̂ = Ω b / 2V for p, q and r).
pub(crate) fn flight_about_body_axes(
    p: &Prepared,
    alpha: f64,
    beta: f64,
    speed: f64,
    rates: Vec3,
    commands: Commands,
) -> Input {
    let scale = 2.0 * speed / p.reference.span;
    Input { rates: rates.map(|r| r * scale), ..flight(p, alpha, beta, speed, 0.0, commands) }
}

/// The ground under a wings-level, pitch-zero attitude banked `bank`, the wing's mean point
/// `h` above it.
pub(crate) fn ground_at(p: &Prepared, h: f64, bank: f64) -> Ground {
    let normal = [0.0, -fdlibm::sin(bank), -fdlibm::cos(bank)];
    Ground { normal, datum_height: h - dot(normal, p.reference.mean_point) }
}

fn panel_span(p: &vfs_core::flight_model::PanelDefinition) -> f64 {
    let (dy, dz) = (
        p.tip_leading_edge_m[1] - p.root_leading_edge_m[1],
        p.tip_leading_edge_m[2] - p.root_leading_edge_m[2],
    );
    dy.hypot(dz)
}

fn near(a: Vec3, b: Vec3, tol: f64) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= tol)
}

/// Item 1, geometry: each surface's strips against the test's own computation from its panels.
pub(crate) fn geometry(d: &StripAerodynamicsDefinition, wing_area: f64, p: &Prepared) -> Vec<String> {
    let mut f = Vec::new();
    let mut projected = 0.0;
    for (si, surface) in d.surfaces.iter().enumerate() {
        let (k, range) = &p.surfaces[si];
        let system = &p.systems[*k];
        let strips = &system.strips[range.clone()];
        let id = &surface.id;
        let n = surface.strips as usize;
        if strips.len() != n {
            f.push(format!("{id}: {} strips, not {n}", strips.len()));
            continue;
        }
        let spans: Vec<f64> = surface.panels.iter().map(panel_span).collect();
        let total: f64 = spans.iter().sum();
        // The panel and its parameter at a distance s along the span.
        let locate = |s: f64| {
            let mut start = 0.0;
            for (i, &l) in spans.iter().enumerate() {
                if s <= start + l || i + 1 == spans.len() {
                    return (i, (s - start) / l);
                }
                start += l;
            }
            unreachable!()
        };
        let edge = |s: f64| {
            let (i, t) = locate(s);
            let q = &surface.panels[i];
            let le: Vec3 = std::array::from_fn(|c| {
                q.root_leading_edge_m[c] + t * (q.tip_leading_edge_m[c] - q.root_leading_edge_m[c])
            });
            (
                le,
                q.root_chord_m + t * (q.tip_chord_m - q.root_chord_m),
                q.root_incidence_rad + t * (q.tip_incidence_rad - q.root_incidence_rad),
            )
        };
        // The bound line's x by the midpoint rule at 1e5 intervals.
        let (mut cx, mut c) = (0.0, 0.0);
        for i in 0..100_000 {
            let s = (i as f64 + 0.5) / 1e5 * total;
            let (le, chord, _) = edge(s);
            cx += chord * (le[0] - 0.25 * chord);
            c += chord;
        }
        let x_line = cx / c;
        let first = &surface.panels[0];
        let flip = surface.kind != LiftingSurfaceKind::Fin
            && first.tip_leading_edge_m[1] < first.root_leading_edge_m[1];
        let mut length = 0.0;
        for (j, s) in strips.iter().enumerate() {
            let (s0, s1) = (j as f64 * total / n as f64, (j + 1) as f64 * total / n as f64);
            let sm = 0.5 * (s0 + s1);
            if (s.length - total / n as f64).abs() > 1e-12 * total {
                f.push(format!("{id} strip {j}: width {} against S/n {}", s.length, total / n as f64));
            }
            length += s.length;
            let (le, chord, incidence) = edge(sm);
            let reference = [le[0] - 0.25 * chord, le[1], le[2]];
            if !near(s.reference, reference, 1e-12)
                || (s.chord - chord).abs() > 1e-12
                || (s.incidence - incidence).abs() > 1e-12
            {
                f.push(format!(
                    "{id} strip {j}: reference {:?}, chord {}, incidence {}",
                    s.reference, s.chord, s.incidence
                ));
            }
            let (e0, e1) = (edge(s0).0, edge(s1).0);
            let (p0, p1) = ([x_line, e0[1], e0[2]], [x_line, e1[1], e1[2]]);
            let (a, b) = if flip { (p1, p0) } else { (p0, p1) };
            if !near(s.a, a, 1e-9)
                || !near(s.b, b, 1e-9)
                || !near([0.0, s.a[1], s.a[2]], [0.0, a[1], a[2]], 1e-12)
                || !near([0.0, s.b[1], s.b[2]], [0.0, b[1], b[2]], 1e-12)
            {
                f.push(format!("{id} strip {j}: segment {:?} {:?} against {a:?} {b:?}", s.a, s.b));
            }
            // Shares, by the span measure.
            for (ci, control) in surface.controls.iter().enumerate() {
                let want = (s1.min(control.span_end_m) - s0.max(control.span_start_m)).max(0.0) / (s1 - s0);
                let got = s
                    .controls
                    .iter()
                    .find(|(c, _)| system.controls[*c].kind == control.control)
                    .map_or(0.0, |&(_, v)| v);
                if (got - want).abs() > 1e-12 {
                    f.push(format!("{id} strip {j}: control {ci} share {got} against {want}"));
                }
            }
            if surface.kind == LiftingSurfaceKind::Wing {
                let w = (b[1] - a[1]).abs();
                let h = d.interference.fuselage_half_width_m;
                let want = [a[1], b[1]].map(|y| ((y.abs() + 0.5 * w - h) / w).clamp(0.0, 1.0));
                if (0..2).any(|e| (s.leg_weights[e] - want[e]).abs() > 1e-12) {
                    f.push(format!("{id} strip {j}: band weights {:?} against {want:?}", s.leg_weights));
                }
                projected += s.chord * (s.b[1] - s.a[1]).abs();
            }
            // The fin's image: the root reflection, its ends swapped.
            let image = system.root_images[range.start + j];
            let z = first.root_leading_edge_m[2];
            let want = surface
                .reflected_at_root
                .then(|| [[s.b[0], s.b[1], 2.0 * z - s.b[2]], [s.a[0], s.a[1], 2.0 * z - s.a[2]]]);
            if image != want {
                f.push(format!("{id} strip {j}: root image {image:?} against {want:?}"));
            }
        }
        if (length - total).abs() > 1e-12 * total {
            f.push(format!("{id}: strip spans sum to {length}, S {total}"));
        }
        // Panel breaks on strip edges, and each panel's strips' areas its own.
        let mut start = 0.0;
        for (i, (q, &l)) in surface.panels.iter().zip(&spans).enumerate() {
            let (j0, j1) = (
                (start * n as f64 / total).round() as usize,
                ((start + l) * n as f64 / total).round() as usize,
            );
            if (j0 as f64 * total / n as f64 - start).abs() > 1e-12 * total {
                f.push(format!("{id} panel {i}: its root isn't on a strip edge"));
            }
            let area: f64 = strips[j0..j1].iter().map(|s| s.chord * s.length).sum();
            let want = 0.5 * (q.root_chord_m + q.tip_chord_m) * l;
            if (area - want).abs() > 1e-12 {
                f.push(format!("{id} panel {i}: strips' area {area} against {want}"));
            }
            start += l;
        }
        // Mirror pairs, to the bit.
        if let Some(pair) = &surface.mirror_of {
            let pi = d.surfaces.iter().position(|t| &t.id == pair).unwrap();
            let (pk, pr) = &p.surfaces[pi];
            let m = |v: Vec3| [v[0], -v[1], v[2]];
            for (j, (s, t)) in strips.iter().zip(&p.systems[*pk].strips[pr.clone()]).enumerate() {
                let same = s.a == m(t.b)
                    && s.b == m(t.a)
                    && s.reference == m(t.reference)
                    && s.control_point == m(t.control_point)
                    && s.span_axis == [-t.span_axis[0], t.span_axis[1], -t.span_axis[2]]
                    && s.chord_axis == m(t.chord_axis)
                    && s.normal == m(t.normal)
                    && (s.chord, s.length, s.incidence, s.polar) == (t.chord, t.length, t.incidence, t.polar)
                    && s.leg_weights == [t.leg_weights[1], t.leg_weights[0]];
                if !same {
                    f.push(format!("{id} strip {j}: not {pair}'s mirrored"));
                }
            }
        }
    }
    if (projected - wing_area).abs() > 1e-9 {
        f.push(format!("the wing's strips' projected area {projected} against {wing_area}"));
    }
    // The warning strip.
    let w = &d.stall_warning;
    let si = d.surfaces.iter().position(|s| s.id == w.surface).unwrap();
    let surface = &d.surfaces[si];
    let total: f64 = surface.panels.iter().map(panel_span).sum();
    let n = surface.strips as usize;
    let j = ((0..n).find(|&j| w.span_station_m < (j + 1) as f64 * total / n as f64)).unwrap_or(n - 1);
    let (k, range) = &p.surfaces[si];
    match p.warning {
        Some(got) if got.system == *k && got.strip == range.start + j => {}
        other => f.push(format!("the warning strip {other:?}, not {} of system {k}", range.start + j)),
    }
    f
}

/// Item 2, sections: nodes, ends, attached lines, control angles, the flapped peak, S, and the
/// controls' moment and its fade.
pub(crate) fn sections(d: &StripAerodynamicsDefinition, p: &Prepared) -> Vec<String> {
    let mut f = Vec::new();
    for (polar, def) in p.polars.iter().zip(&d.polars) {
        let id = &def.id;
        for i in 0..def.alpha_rad.len() {
            let c = polar.at(def.alpha_rad[i]);
            if (c.cl, c.cd, c.cm) != (def.cl[i], def.cd[i], def.cm_quarter_chord[i]) {
                f.push(format!("{id}: node {i} isn't its values to the bit"));
            }
        }
        if polar.at(PI) != polar.at(-PI) {
            f.push(format!("{id}: ±π disagree"));
        }
        // α_L0 and a0 by item 3's rules, the test's own.
        let a = &def.alpha_rad;
        let cl = &def.cl;
        let zero = (1..a.len())
            .filter(|&i| cl[i - 1] < 0.0 && cl[i] >= 0.0)
            .map(|i| a[i - 1] - cl[i - 1] * (a[i] - a[i - 1]) / (cl[i] - cl[i - 1]))
            .min_by(|x, y| x.abs().total_cmp(&y.abs()))
            .unwrap();
        let window: Vec<(f64, f64)> = a
            .iter()
            .zip(cl)
            .filter(|(x, _)| (-2.0 * DEG - 1e-9..=6.0 * DEG + 1e-9).contains(*x))
            .map(|(x, y)| (*x, *y))
            .collect();
        let m = window.len() as f64;
        let (mx, my) =
            (window.iter().map(|q| q.0).sum::<f64>() / m, window.iter().map(|q| q.1).sum::<f64>() / m);
        let slope = window.iter().map(|q| (q.0 - mx) * (q.1 - my)).sum::<f64>()
            / window.iter().map(|q| (q.0 - mx) * (q.0 - mx)).sum::<f64>();
        if (polar.alpha_zero_lift - zero).abs() > 1e-12 || (polar.lift_slope - slope).abs() > 1e-12 {
            f.push(format!(
                "{id}: α_L0 {} a0 {} against {zero} {slope}",
                polar.alpha_zero_lift, polar.lift_slope
            ));
        }
        let s = SectionSettings::default();
        for x in [polar.alpha_zero_lift - s.flap_rise, s.flap_fall_end] {
            if polar.flap_weight(x, 0.0, &s) != 0.0 {
                f.push(format!("{id}: S isn't 0 at {x}"));
            }
        }
        if polar.flap_weight(polar.alpha_zero_lift, 0.0, &s) != 1.0 {
            f.push(format!("{id}: S isn't 1 at α_L0"));
        }
    }
    let commands_at = |kind: StripControl, command: f64| {
        let mut c = Commands::default();
        match kind {
            StripControl::Elevator => c.elevator = command,
            StripControl::Aileron => c.aileron = command,
            StripControl::Rudder => c.rudder = command,
            StripControl::Trim => c.trim = command,
            StripControl::Flaps => c.flaps = command,
        }
        c
    };
    let s = SectionSettings::default();
    for (si, surface) in d.surfaces.iter().enumerate() {
        let (k, range) = &p.surfaces[si];
        let system = &p.systems[*k];
        for control in &surface.controls {
            let commands: Vec<f64> = if control.control == StripControl::Flaps {
                vec![0.25, 0.5, 1.0]
            } else {
                vec![-1.0, -0.5, 0.3, 1.0]
            };
            for command in commands {
                let cmd = commands_at(control.control, command);
                let delta = control.deflection_per_command_rad * command;
                let factor = if control.large_deflection.is_empty() {
                    1.0
                } else {
                    interpolate(&control.large_deflection, delta)
                };
                for j in range.clone() {
                    let strip = &system.strips[j];
                    let polar = &p.polars[strip.polar];
                    let share = strip
                        .controls
                        .iter()
                        .find(|(c, _)| system.controls[*c].kind == control.control)
                        .map_or(0.0, |&(_, v)| v);
                    let t = control_terms(system, strip, polar, &cmd);
                    let angle = share * control.angle_per_command_rad * command * factor;
                    if (t.angle - angle).abs() > 1e-12 {
                        f.push(format!(
                            "{} strip {j}: {:?} angle {} against {angle}",
                            surface.id, control.control, t.angle
                        ));
                    }
                    // Glauert's increment, by θ.
                    let theta = fdlibm::acos(2.0 * control.chord_fraction - 1.0);
                    let glauert = if control.control == StripControl::Trim {
                        0.0
                    } else {
                        -0.5 * fdlibm::sin(theta) * (1.0 - fdlibm::cos(theta))
                    };
                    let moment = glauert * share * factor * delta;
                    if (t.moment - moment).abs() > 1e-12 {
                        f.push(format!(
                            "{} strip {j}: {:?} Δcm {} against {moment}",
                            surface.id, control.control, t.moment
                        ));
                    }
                    if share == 0.0 || t.moment == 0.0 {
                        continue;
                    }
                    // F: 1 inside the attached range, 0 at 90° and beyond, C¹ at its starts.
                    let stall = polar.alpha_max + t.angle_shift;
                    for x in [polar.alpha_min, 0.5 * (polar.alpha_min + stall), stall] {
                        if polar.moment_fade(x, t.angle_shift, &s) != 1.0 {
                            f.push(format!("{} strip {j}: F isn't 1 at {x}", surface.id));
                        }
                    }
                    for x in [90.0 * DEG, 120.0 * DEG, -90.0 * DEG, -150.0 * DEG] {
                        if polar.moment_fade(x, t.angle_shift, &s) != 0.0 {
                            f.push(format!("{} strip {j}: F isn't 0 at {x}", surface.id));
                        }
                    }
                    for (x, side) in [(stall, 1.0), (polar.alpha_min, -1.0)] {
                        let h = 1e-6;
                        let slope = (polar.moment_fade(x + side * h, t.angle_shift, &s) - 1.0) / h;
                        if slope.abs() > 1e-5 {
                            f.push(format!("{} strip {j}: F's slope {slope} at its start {x}", surface.id));
                        }
                    }
                }
            }
            // The flapped peak, cl_max + Δ at α_max + Δα, for each deflection in the table.
            if control.control == StripControl::Flaps {
                for point in &control.cl_max_increment {
                    let command = point[0] / control.deflection_per_command_rad;
                    let cmd = commands_at(StripControl::Flaps, command);
                    for j in range.clone() {
                        let strip = &system.strips[j];
                        let polar = &p.polars[strip.polar];
                        let t = control_terms(system, strip, polar, &cmd);
                        if t.cl_max_increment == 0.0 {
                            continue;
                        }
                        let peak = polar.cl_max + t.cl_max_increment;
                        let at = polar.section(polar.alpha_max + t.angle_shift, &t, &s).cl;
                        let mut highest = f64::NEG_INFINITY;
                        for i in -2000..=2000 {
                            let x = polar.alpha_max + t.angle_shift + i as f64 * 1e-3 * DEG * 10.0;
                            highest = highest.max(polar.section(x, &t, &s).cl);
                        }
                        if (at - peak).abs() > 1e-12 || highest > peak + 1e-12 {
                            f.push(format!(
                                "{} strip {j}: flapped peak {at} (sweep {highest}) against {peak}",
                                surface.id
                            ));
                        }
                    }
                }
            }
        }
    }
    f
}

fn interpolate(points: &[[f64; 2]], x: f64) -> f64 {
    if x <= points[0][0] {
        return points[0][1];
    }
    for w in points.windows(2) {
        if x <= w[1][0] {
            return w[0][1] + (x - w[0][0]) / (w[1][0] - w[0][0]) * (w[1][1] - w[0][1]);
        }
    }
    points[points.len() - 1][1]
}

/// Everything an evaluation writes, as bits.
fn bits(out: &Output, s: &Scratch) -> Vec<u64> {
    let mut v: Vec<u64> =
        out.force.iter().chain(&out.moment).chain([&out.warning]).map(|x| x.to_bits()).collect();
    for w in &s.work {
        for r in &w.records {
            v.extend([r.circulation, r.alpha_e, r.cl, r.cd, r.cm].map(f64::to_bits));
            v.extend(r.lift.iter().chain(&r.drag).chain(&r.moment).map(|x| x.to_bits()));
        }
    }
    v.extend(s.tail_wake.iter().chain(&s.fin_wake).map(|x| x.to_bits()));
    v
}

/// Item 4, determinism: twice, with others between, and freshly prepared.
pub(crate) fn determinism(
    d: &StripAerodynamicsDefinition,
    wing_area: f64,
    prop_diameter: f64,
    p: &Prepared,
    settings: &Settings,
) -> Vec<String> {
    let mut f = Vec::new();
    let mut input = flight(
        p,
        12.0 * DEG,
        7.0 * DEG,
        33.0,
        0.15,
        Commands { elevator: 0.3, aileron: -0.4, rudder: 0.6, trim: 0.2, flaps: 0.5 },
    );
    input.ground = Some(ground_at(p, 0.4 * p.reference.span, 10.0 * DEG));
    let mut s = Scratch::new(p);
    let first = bits(&evaluate(p, settings, &input, &mut s), &s);
    let again = bits(&evaluate(p, settings, &input, &mut s), &s);
    if first != again {
        f.push("the same input twice gave different bits".into());
    }
    for other in [
        flight(p, -30.0 * DEG, 0.0, 60.0, -0.3, Commands::default()),
        flight(p, 80.0 * DEG, 20.0 * DEG, 5.0, 0.4, Commands::default()),
    ] {
        evaluate(p, settings, &other, &mut s);
    }
    if bits(&evaluate(p, settings, &input, &mut s), &s) != first {
        f.push("other evaluations between changed the bits".into());
    }
    let fresh = prepare(d, wing_area, prop_diameter).unwrap();
    let mut t = Scratch::new(&fresh);
    if bits(&evaluate(&fresh, settings, &input, &mut t), &t) != first {
        f.push("a freshly prepared definition gave different bits".into());
    }
    f
}

/// Item 5's grid, as parameters, so the evaluator's own tests can run a coarser one.
pub(crate) struct Grid {
    pub(crate) step_deg: f64,
    pub(crate) speeds: Vec<f64>,
    /// Ω̂ about the body axes (p, q, r).
    pub(crate) rates: Vec<Vec3>,
    pub(crate) heights: Vec<f64>,
    pub(crate) banks_deg: Vec<f64>,
}

impl Grid {
    /// Gate E's: α and β every 15° round the circle, Ω̂ 0, and ±0.2 and ±0.4 about each body
    /// axis in turn (the lead's reading, 13 December), V 0.5, 5, 40 and 90 m/s, the controls
    /// neutral and at both ends, and free air and the ground at h/b 0.02, 0.1, 0.5 and 2.5,
    /// banked 0 and ±60°: every combination.
    pub(crate) fn gate() -> Self {
        let mut rates = vec![[0.0; 3]];
        for axis in 0..3 {
            for value in [0.2, -0.2, 0.4, -0.4] {
                let mut r = [0.0; 3];
                r[axis] = value;
                rates.push(r);
            }
        }
        Self {
            step_deg: 15.0,
            speeds: vec![0.5, 5.0, 40.0, 90.0],
            rates,
            heights: vec![0.02, 0.1, 0.5, 2.5],
            banks_deg: vec![0.0, 60.0, -60.0],
        }
    }
}

/// Item 5, finiteness on the grid and exact rest.
pub(crate) fn finiteness(p: &Prepared, settings: &Settings, grid: &Grid) -> Vec<String> {
    let mut f = Vec::new();
    let mut s = Scratch::new(p);
    let ends = [
        Commands::default(),
        Commands { elevator: 1.0, aileron: 1.0, rudder: 1.0, trim: 1.0, flaps: 1.0 },
        Commands { elevator: -1.0, aileron: -1.0, rudder: -1.0, trim: -1.0, flaps: 0.0 },
    ];
    let mut grounds: Vec<Option<Ground>> = vec![None];
    for &h in &grid.heights {
        for &bank in &grid.banks_deg {
            grounds.push(Some(ground_at(p, h * p.reference.span, bank * DEG)));
        }
    }
    let steps = (360.0 / grid.step_deg) as i32;
    let mut count = 0usize;
    for ia in 0..steps {
        for ib in 0..steps {
            let (alpha, beta) = (
                (-180.0 + grid.step_deg * f64::from(ia)) * DEG,
                (-180.0 + grid.step_deg * f64::from(ib)) * DEG,
            );
            for &speed in &grid.speeds {
                for &rate in &grid.rates {
                    for commands in ends {
                        for ground in &grounds {
                            let mut input = flight_about_body_axes(p, alpha, beta, speed, rate, commands);
                            input.ground = *ground;
                            let out = evaluate(p, settings, &input, &mut s);
                            count += 1;
                            let solves = out.solves.iter().flat_map(|r| [r.residual, r.residual_half]);
                            let all = bits(&out, &s).into_iter().map(f64::from_bits).chain(solves).chain(
                                s.work.iter().flat_map(|w| {
                                    w.records.iter().flat_map(|r| r.onset.into_iter().chain(r.induced))
                                }),
                            );
                            if all.clone().any(|x| !x.is_finite()) && f.len() < 20 {
                                f.push(format!("not finite at α {alpha}, β {beta}, V {speed}, Ω̂ {rate:?}, {commands:?}, {ground:?}"));
                            }
                        }
                    }
                }
            }
        }
    }
    println!("finiteness: {count} evaluations");
    let rest = Input {
        point: [0.0; 3],
        velocity: [0.0; 3],
        rates: [0.0; 3],
        density: 1.225,
        commands: Commands::default(),
        ground: None,
        thrust_n: 0.0,
        gradient: None,
    };
    let out = evaluate(p, settings, &rest, &mut s);
    if out.force != [0.0; 3] || out.moment != [0.0; 3] {
        f.push(format!("at rest: force {:?}, moment {:?}", out.force, out.moment));
    }
    f
}

/// Item 6, ground effect: free air's bits from 2b up; continuity across the fade's ends and the
/// floor's start; and at h/b 0.1 the wing's CL above free air's and its induced drag below.
pub(crate) fn ground(p: &Prepared, settings: &Settings) -> Vec<String> {
    let mut f = Vec::new();
    let b = p.reference.span;
    let mut s = Scratch::new(p);
    let base = flight(p, 6.0 * DEG, 0.0, 40.0, 0.0, Commands::default());
    let q = 0.5 * base.density * 40.0 * 40.0;
    let free = evaluate(p, settings, &base, &mut s);
    let free_bits = bits(&free, &s);
    for h in [2.0, 2.5, 4.0] {
        let input = Input { ground: Some(ground_at(p, h * b, 0.0)), ..base };
        if bits(&evaluate(p, settings, &input, &mut s), &s) != free_bits {
            f.push(format!("h/b {h} isn't free air's to the bit"));
        }
    }
    let at = |h: f64, bank: f64, s: &mut Scratch| {
        let input = Input { ground: Some(ground_at(p, h, bank)), ..base };
        coefficients(p, &evaluate(p, settings, &input, s), q)
    };
    // The floor starts where the lowest segment end is d_min above the plane: at a 60° bank,
    // the wing's mean point at the height that puts it there.
    let bank = 60.0 * DEG;
    let g = ground_at(p, 0.0, bank);
    let least = p
        .systems
        .iter()
        .flat_map(|sy| &sy.strips)
        .flat_map(|st| [st.a, st.b])
        .map(|e| g.datum_height + dot(g.normal, e))
        .fold(f64::INFINITY, f64::min);
    let floor_start = settings.floor - least;
    for (what, h, bank) in
        [("1.5 b", 1.5 * b, 0.0), ("2 b", 2.0 * b, 0.0), ("the floor's start", floor_start, bank)]
    {
        let (lo, hi) = (at(h - 1e-9 * b, bank, &mut s), at(h + 1e-9 * b, bank, &mut s));
        let worst = (0..6).map(|i| (hi[i] - lo[i]).abs()).fold(0.0, f64::max);
        println!("ground: across {what}, the largest change over ±1e-9 b is {worst:.3e}");
        if worst > 1e-9 {
            f.push(format!("across {what}: a coefficient changes {worst} over ±1e-9 b"));
        }
    }
    // The wing alone, at h/b 0.1 against free air.
    let wing = |s: &Scratch| {
        let lift_axis = [fdlibm::sin(6.0 * DEG), 0.0, -fdlibm::cos(6.0 * DEG)];
        let stream = [-fdlibm::cos(6.0 * DEG), 0.0, -fdlibm::sin(6.0 * DEG)];
        let mut cl = 0.0;
        let mut cdi = 0.0;
        for r in &s.work[WING].records {
            cl += dot([r.lift[0] + r.drag[0], r.lift[1] + r.drag[1], r.lift[2] + r.drag[2]], lift_axis);
            cdi += dot(r.lift, stream);
        }
        (cl / (q * p.reference.area), cdi / (q * p.reference.area))
    };
    evaluate(p, settings, &base, &mut s);
    let (cl_free, cdi_free) = wing(&s);
    evaluate(p, settings, &Input { ground: Some(ground_at(p, 0.1 * b, 0.0)), ..base }, &mut s);
    let (cl_ground, cdi_ground) = wing(&s);
    println!(
        "ground: the wing at α 6°, h/b 0.1: CL {cl_ground:.5} (free {cl_free:.5}), induced drag {cdi_ground:.5} (free {cdi_free:.5})"
    );
    if cl_ground <= cl_free || cdi_ground >= cdi_free {
        f.push(format!(
            "at h/b 0.1: CL {cl_ground} against free {cl_free}, induced drag {cdi_ground} against {cdi_free}"
        ));
    }
    f
}

/// Item 7, one way: the elevator, trim or rudder leave the wing's circulation to the bit, and
/// the rudder the tail's.
pub(crate) fn one_way(p: &Prepared, settings: &Settings) -> Vec<String> {
    let mut f = Vec::new();
    let mut s = Scratch::new(p);
    for ground in [None, Some(ground_at(p, 0.2 * p.reference.span, 15.0 * DEG))] {
        let mut base = flight(
            p,
            9.0 * DEG,
            6.0 * DEG,
            40.0,
            0.1,
            Commands { aileron: 0.2, flaps: 0.4, ..Commands::default() },
        );
        base.ground = ground;
        evaluate(p, settings, &base, &mut s);
        let (wing, tail) = (s.work[WING].gamma.clone(), s.work[TAIL].gamma.clone());
        for (what, commands) in [
            ("elevator", Commands { elevator: 0.7, ..base.commands }),
            ("trim", Commands { trim: -0.6, ..base.commands }),
            ("rudder", Commands { rudder: 0.8, ..base.commands }),
        ] {
            evaluate(p, settings, &Input { commands, ..base }, &mut s);
            if s.work[WING].gamma.iter().zip(&wing).any(|(a, b)| a.to_bits() != b.to_bits()) {
                f.push(format!("the {what} changed the wing's circulation ({ground:?})"));
            }
            if what == "rudder"
                && s.work[TAIL].gamma.iter().zip(&tail).any(|(a, b)| a.to_bits() != b.to_bits())
            {
                f.push(format!("the rudder changed the tail's circulation ({ground:?})"));
            }
        }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strips::fixture::{PROP_DIAMETER_M, definition};

    fn none(what: &str, f: Vec<String>) {
        assert!(f.is_empty(), "{what}:\n{}", f.join("\n"));
    }

    #[test]
    fn gate_e_s_grid_is_every_combination_of_its_values() {
        let g = Grid::gate();
        let points = (360.0 / g.step_deg) as usize;
        let grounds = 1 + g.heights.len() * g.banks_deg.len();
        assert_eq!(g.rates.len(), 13);
        assert_eq!(points * points * g.speeds.len() * g.rates.len() * 3 * grounds, 1_168_128);
    }

    #[test]
    fn the_fixture_s_strips_reproduce_its_panels() {
        for (wing, tail, fin) in [(12, 6, 6), (16, 8, 8), (32, 16, 16)] {
            let (d, area) = definition(wing, tail, fin);
            let p = prepare(&d, area, PROP_DIAMETER_M).unwrap();
            none(&format!("geometry at {wing}, {tail}, {fin}"), geometry(&d, area, &p));
            none(&format!("sections at {wing}, {tail}, {fin}"), sections(&d, &p));
        }
    }

    #[test]
    fn the_fixture_evaluates_deterministically_finitely_and_one_way() {
        let (d, area) = definition(16, 8, 8);
        let p = prepare(&d, area, PROP_DIAMETER_M).unwrap();
        let grid = Grid {
            step_deg: 45.0,
            speeds: vec![0.5, 40.0],
            rates: vec![[0.0; 3], [0.0, -0.4, 0.0]],
            heights: vec![0.02, 0.5],
            banks_deg: vec![60.0],
        };
        for settings in [Settings::bounded(), Settings::damped(0.2)] {
            let what = format!("{:?}", settings.formulation);
            none(&format!("{what}: determinism"), determinism(&d, area, PROP_DIAMETER_M, &p, &settings));
            none(&format!("{what}: finiteness"), finiteness(&p, &settings, &grid));
            none(&format!("{what}: ground"), ground(&p, &settings));
            none(&format!("{what}: one way"), one_way(&p, &settings));
        }
    }
}
