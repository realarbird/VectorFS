//! Instantaneous contact kinematics, compiled only with the test-only ground foundation.
//!
//! Generalized coordinates match `mass`: ECEF linear velocity, body angular velocity,
//! three relative wheel spins and one optional relative caster rate. Angular velocity here
//! is relative to ECEF (subtract the Earth rate before constructing a live evaluator).
//! A positive spin rolls forwards. Tyre rows are ground-relative forward speed minus tread
//! speed and wheel-right speed; brake rows are radius times relative wheel spin. The frame's
//! published overspeed slip ratio will therefore have the opposite sign to the forward row.
//!
//! The struts are compliant and the wheels are fixed in the airframe, so a loaded wheel's
//! lowest point lies under its surface by the strut's compression. The real tread stands on
//! the surface: the tyre rows take the airframe's velocity at the point where the tread meets
//! the surface, that depth above the wheel's lowest point, and the wheel's own spin at its full
//! radius. (The strut's telescoping speed is left out.) Every tread on one plane then slips in
//! that plane alone: rolling a tilted airframe moves no tread across the surface relative to
//! another, which at the lowest points it would, by the depths' difference times the rate,
//! leaving a slip between the mains that no impulse can remove.
//!
//! This module does not sample terrain, choose contact/material/mode limits, predict smooth
//! motion, advance pose or publish state. Geometry and axes are frozen during the impulse.

use super::{mass, solver};
use crate::{aerodynamics::MassProperties, error::SimError};
use vfs_core::fdlibm::oracle::{cos, sin};
use vfs_core::math::{Mat3, Quat, Vec3, add, cross, dot, hypot, qnormalize, rotate, scale, sub, unrotate};
use vfs_core::{flight_model::NoseSteeringDefinition, types::GearDefinition};

/// Twice the area of the gear's ground-point triangle below which candidate (f)'s plane is
/// degenerate, m^2 (m7-solver-convergence.md, "The degenerate plane"): a tenth of the trainer's
/// 4.0 m^2 level gear triangle (its nose 1.65 m ahead of the mains, the mains 2.44 m apart),
/// passed only past about 84 degrees of bank or pitch. For another aircraft it would be a tenth
/// of its own level twice-area. Past about 96 degrees (inverted) the area can rise back over the
/// bound, the triangle's normal turned down before it is turned to the CG's up; slice 1 keeps
/// the rule as it is and notes it (the review, bus 43a9b027).
pub(super) const DEGENERATE_TWICE_AREA_M2: f64 = 0.4;

/// The mutation switch of m7-solver-convergence.md's gate 9, and its comparisons: test-only.
/// Candidate (f) is the bindings' only behavior in every build; in the unit tests a test can set
/// another mode on its thread, or `VFS_TRIAL_COMMON_PLANE` can name one for the whole test run.
#[cfg(test)]
pub(crate) mod trial {
    use std::cell::Cell;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) enum Mode {
        /// Candidate (f), the bindings' behavior: every tire's rows on the plane through the
        /// three wheels' canonical ground points, each wheel's height above it from the CG's and
        /// the wheel's offset, each tread point taken onto it along the normal even when the
        /// wheel is clear of it, and the struts on their own surfaces.
        #[default]
        GearPlane,
        /// The bindings before (f), for comparison: each wheel's rows on its own canonical plane,
        /// a clear tread at its lowest point, and the struts on the rows' surfaces.
        AsIs,
        /// Candidate (c), for comparison: every tire's rows on the canonical plane under the CG,
        /// with (f)'s heights, signed depth and struts.
        Both,
        /// (c) without the signed depth.
        PlaneOnly,
        /// The signed depth without the one plane: each wheel's rows on its own canonical plane
        /// (a mutation of gate 9, the same for (c) and (f)).
        SignedOnly,
        /// (c) with each wheel's height from its centre's and the plane's ECEF points.
        EcefHeights,
        /// (f) without the signed depth: a clear tread keeps its rows at its lowest point (a
        /// mutation of gate 9).
        GearUnsigned,
        /// (f) with each wheel's height from its centre's and the plane's ECEF points,
        /// `n.(x_i - G)` (a mutation of gate 9).
        GearEcef,
    }

    thread_local! {
        /// The thread's mode, when a test sets one.
        pub(crate) static MODE: Cell<Option<Mode>> = const { Cell::new(None) };
    }

    /// The test run's mode, `VFS_TRIAL_COMMON_PLANE`'s, read once: (f) when unset.
    fn run_mode() -> Mode {
        static RUN: std::sync::OnceLock<Mode> = std::sync::OnceLock::new();
        *RUN.get_or_init(|| match std::env::var("VFS_TRIAL_COMMON_PLANE").as_deref() {
            Err(_) | Ok("gear") => Mode::GearPlane,
            Ok("as-is") => Mode::AsIs,
            Ok("both" | "c") => Mode::Both,
            Ok("plane") => Mode::PlaneOnly,
            Ok("signed") => Mode::SignedOnly,
            Ok("ecef") => Mode::EcefHeights,
            Ok("gear-unsigned") => Mode::GearUnsigned,
            Ok("gear-ecef") => Mode::GearEcef,
            Ok(other) => panic!("VFS_TRIAL_COMMON_PLANE={other} names no mode"),
        })
    }

    pub(crate) fn mode() -> Mode {
        MODE.with(Cell::get).unwrap_or_else(run_mode)
    }
}

/// Whether every tire's rows go on candidate (c)'s plane, under the CG: a comparison mode of the
/// test-only switch, never outside the unit tests.
pub(super) fn one_plane() -> bool {
    #[cfg(test)]
    {
        matches!(trial::mode(), trial::Mode::Both | trial::Mode::PlaneOnly | trial::Mode::EcefHeights)
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// Whether each wheel's height above the rows' plane comes from the CG's and the wheel's
/// offset: (f)'s, in every build; the switch's ECEF-height mutations turn it off in the tests.
pub(super) fn heights_from_cg() -> bool {
    #[cfg(test)]
    {
        matches!(
            trial::mode(),
            trial::Mode::Both | trial::Mode::PlaneOnly | trial::Mode::GearPlane | trial::Mode::GearUnsigned
        )
    }
    #[cfg(not(test))]
    {
        true
    }
}

/// Whether a clear tread's point is taken onto its plane, the signed depth: (f)'s, in every
/// build; the switch's unsigned modes and the bindings before (f) turn it off in the tests.
fn signed_depth() -> bool {
    #[cfg(test)]
    {
        matches!(
            trial::mode(),
            trial::Mode::Both
                | trial::Mode::SignedOnly
                | trial::Mode::EcefHeights
                | trial::Mode::GearPlane
                | trial::Mode::GearEcef
        )
    }
    #[cfg(not(test))]
    {
        true
    }
}

/// Whether every tire's rows go on (f)'s plane through the gear's three canonical ground points:
/// in every build; the switch's other modes turn it off in the tests.
pub(super) fn gear_plane() -> bool {
    #[cfg(test)]
    {
        matches!(trial::mode(), trial::Mode::GearPlane | trial::Mode::GearUnsigned | trial::Mode::GearEcef)
    }
    #[cfg(not(test))]
    {
        true
    }
}

/// Whether the struts' contacts are an assembly of their own, on their own surfaces, apart from
/// the rows': (f)'s, in every build, with or without a rough ground; only the bindings before
/// (f), a comparison in the tests, stand the struts on the rows' surfaces without one.
pub(super) fn struts_apart() -> bool {
    #[cfg(test)]
    {
        trial::mode() != trial::Mode::AsIs
    }
    #[cfg(not(test))]
    {
        true
    }
}

/// Candidate (f)'s plane (m7-solver-convergence.md, "The proposal"): through the three wheels'
/// canonical ground points, `points`, in the gear's order. Returns the unit normal, turned to
/// `up`'s side (the ellipsoid's up at the CG), a point on the plane (the points' mean) and the
/// CG's height above the plane; None where the points' triangle is degenerate, twice its area
/// under [`DEGENERATE_TWICE_AREA_M2`] or not a number.
pub(super) fn gear_plane_through(
    points: [Vec3; solver::WHEELS],
    position_ecef: Vec3,
    up: Vec3,
) -> Option<(Vec3, Vec3, f64)> {
    let [a, b, c] = points;
    let (ab, ac) = (sub(b, a), sub(c, a));
    let m = cross(ab, ac);
    let twice_area = hypot(&m);
    if twice_area.is_nan() || twice_area < DEGENERATE_TWICE_AREA_M2 {
        return None;
    }
    let n = scale(m, if dot(m, up) < 0.0 { -1.0 } else { 1.0 } / twice_area);
    let point = add(a, scale(add(ab, ac), 1.0 / 3.0));
    Some((n, point, dot(n, sub(position_ecef, point))))
}

/// Test-only: how far the bound rows moved a loaded wheel's rows, the largest over the wheels
/// whose strut is compressed: from where the binding before (f) puts the point they act at (on
/// the wheel's own canonical plane, a clear tread at its lowest point; `as_is` is the assembly
/// on those planes) to where `rows` put it, in metres (m7-solver-convergence.md, gate 10).
#[cfg(test)]
pub(crate) fn rows_moved(attitude: Quat, as_is: &Assembly, rows: &Assembly, struts: &Assembly) -> f64 {
    let attitude = qnormalize(attitude).unwrap();
    (0..solver::WHEELS)
        .filter_map(|i| {
            let strut = struts.contacts[i]?;
            let was = as_is.contacts[i]?;
            let now = rows.contacts[i]?;
            (strut.depth_m > 0.0).then(|| {
                let up = unrotate(attitude, was.up_ecef);
                hypot(&sub(now.surface_point_body, add(was.point_body, scale(up, was.depth_m.max(0.0)))))
            })
        })
        .fold(0.0, f64::max)
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Wheel {
    /// Wheel centre relative to the instantaneous body CG, in body axes.
    pub centre_body: Vec3,
    /// Unit positive-spin axis in body axes: negative wheel-right for forward rolling.
    pub spin_axis_body: Vec3,
    pub radius_m: f64,
    /// The surface bound under the wheel. None leaves the tyre rows inactive, for example
    /// outside the contact band; brakes and mechanical stops need no terrain. Missing required
    /// terrain inside the contact band is an error for the caller, not a reason to silently
    /// substitute None. Sampling/readiness belongs to the caller.
    pub surface: Option<Surface>,
}

/// The plane of the surface bound under one wheel.
#[derive(Debug, Clone, Copy)]
pub(super) struct Surface {
    /// Unit canonical/roughened surface normal in ECEF.
    pub up_ecef: Vec3,
    /// The wheel centre's height over the plane along that normal, m.
    pub centre_height_m: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Caster {
    pub wheel: usize,
    pub pivot_body: Vec3,
    /// Unit positive relative-steering axis in body coordinates.
    pub axis_body: Vec3,
    /// Converts the relative caster rate to the solver's contact-speed units.
    pub stop_lever_m: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Contact {
    /// The lowest point on the wheel's tilted circular tread, body axes.
    pub point_body: Vec3,
    /// Where the tread meets the surface, and where its rows measure slip and its impulses
    /// act: `point_body` raised `depth_m` along the normal while it is under the surface.
    pub surface_point_body: Vec3,
    /// How far `point_body` lies under the surface along its normal, m: the strut's
    /// compression; negative when the wheel is clear.
    pub depth_m: f64,
    pub up_ecef: Vec3,
    pub forward_ecef: Vec3,
    pub right_ecef: Vec3,
    /// Normal distance from wheel centre to the lowest point on its tilted circular tread.
    pub support_radius_m: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Assembly {
    pub rows: mass::Jacobian,
    pub contacts: [Option<Contact>; solver::WHEELS],
    wheels: [Wheel; solver::WHEELS],
    caster: Option<Caster>,
}

fn unit_axis(v: Vec3) -> Result<Vec3, SimError> {
    let length = hypot(&v);
    if !length.is_finite() || (length - 1.0).abs() > 1e-10 {
        return Err(SimError::InvalidInput("ground contact unit axis"));
    }
    Ok(scale(v, 1.0 / length))
}

fn finite(v: Vec3) -> bool {
    v.iter().all(|c| c.is_finite())
}

impl Assembly {
    pub fn caster(&self) -> Option<Caster> {
        self.caster
    }

    /// Build geometry and mass from the same authored gear order. The caller samples its
    /// pinned surface for each gear ID at the articulated, CG-relative wheel centre.
    pub fn from_gear(
        attitude: Quat,
        body: &MassProperties,
        gear: &[GearDefinition],
        steering: Option<&NoseSteeringDefinition>,
        angle: f64,
        mut surface: impl FnMut(&GearDefinition, Vec3) -> Result<Option<Surface>, SimError>,
    ) -> Result<(Self, mass::Mass), SimError> {
        let (mut wheels, caster) = Self::geometry(body, gear, steering, angle)?;
        let gear: &[GearDefinition; solver::WHEELS] =
            gear.try_into().map_err(|_| SimError::InvalidInput("ground gear count"))?;
        for (g, wheel) in gear.iter().zip(&mut wheels) {
            wheel.surface = surface(g, wheel.centre_body)?;
        }
        let assembly = Self::new(attitude, wheels, caster)?;
        let mass = assembly.mass(
            body.mass,
            body.inertia,
            gear.each_ref().map(|g| g.wheel_inertia),
            steering.map(|d| d.inertia_kg_m2),
        )?;
        Ok((assembly, mass))
    }

    /// Each wheel's centre relative to the CG, in body axes and the gear's order, as
    /// [`Assembly::from_gear`] gives it to its `surface` (the caster's swing included): for a
    /// binding that reads the ground under every wheel before it builds any wheel's surface.
    pub fn centres(
        body: &MassProperties,
        gear: &[GearDefinition],
        steering: Option<&NoseSteeringDefinition>,
        angle: f64,
    ) -> Result<[Vec3; solver::WHEELS], SimError> {
        Ok(Self::geometry(body, gear, steering, angle)?.0.map(|w| w.centre_body))
    }

    /// The gear's wheels, without surfaces, and the caster, checked.
    fn geometry(
        body: &MassProperties,
        gear: &[GearDefinition],
        steering: Option<&NoseSteeringDefinition>,
        angle: f64,
    ) -> Result<([Wheel; solver::WHEELS], Option<Caster>), SimError> {
        let gear: &[GearDefinition; solver::WHEELS] =
            gear.try_into().map_err(|_| SimError::InvalidInput("ground gear count"))?;
        for (i, g) in gear.iter().enumerate() {
            if g.id.is_empty() || gear[..i].iter().any(|earlier| earlier.id == g.id) {
                return Err(SimError::InvalidInput("ground gear identity"));
            }
        }
        let mut wheels = gear.each_ref().map(|g| Wheel {
            centre_body: sub(g.position, body.cg),
            spin_axis_body: [0.0, -1.0, 0.0],
            radius_m: g.radius,
            surface: None,
        });
        let caster = if let Some(d) = steering {
            if !d.trail_m.is_finite()
                || d.trail_m <= 0.0
                || !d.caster_limit_rad.is_finite()
                || d.caster_limit_rad <= 0.0
                || !angle.is_finite()
                || angle.abs() > d.caster_limit_rad + 1e-12
            {
                return Err(SimError::InvalidInput("ground caster installation"));
            }
            let index = gear
                .iter()
                .position(|g| g.id == d.gear_id && g.steering)
                .ok_or(SimError::InvalidInput("ground steering gear binding"))?;
            // The transverse central inertia of an axisymmetric wheel is at least half its
            // axial spin inertia. The caster includes that wheel and its fork.
            if d.inertia_kg_m2 < 0.5 * gear[index].wheel_inertia {
                return Err(SimError::InvalidInput("ground assembled caster inertia"));
            }
            let wheel = &mut wheels[index];
            let pivot_body = add(wheel.centre_body, [d.trail_m, 0.0, 0.0]);
            let (sine, cosine) = (sin(angle), cos(angle));
            // The neutral centre comes from the gear definition. Right steer around a
            // forward pivot swings the centre left in the body frame.
            wheel.centre_body = add(wheel.centre_body, [d.trail_m * (1.0 - cosine), -d.trail_m * sine, 0.0]);
            wheel.spin_axis_body = [sine, -cosine, 0.0];
            Some(Caster { wheel: index, pivot_body, axis_body: [0.0, 0.0, 1.0], stop_lever_m: d.trail_m })
        } else if angle == 0.0 {
            None
        } else {
            return Err(SimError::InvalidInput("ground angle without caster"));
        };
        for wheel in &wheels {
            if !finite(wheel.centre_body) || !wheel.radius_m.is_finite() || wheel.radius_m <= 0.0 {
                return Err(SimError::InvalidInput("ground wheel geometry"));
            }
        }
        Ok((wheels, caster))
    }

    pub fn new(
        attitude: Quat,
        mut wheels: [Wheel; solver::WHEELS],
        mut caster: Option<Caster>,
    ) -> Result<Self, SimError> {
        let attitude = qnormalize(attitude).map_err(|_| SimError::InvalidInput("ground contact attitude"))?;
        for wheel in &mut wheels {
            if !finite(wheel.centre_body) || !wheel.radius_m.is_finite() || wheel.radius_m <= 0.0 {
                return Err(SimError::InvalidInput("ground wheel geometry"));
            }
            wheel.spin_axis_body = unit_axis(wheel.spin_axis_body)?;
            if let Some(surface) = &mut wheel.surface {
                if !surface.centre_height_m.is_finite() {
                    return Err(SimError::InvalidInput("ground wheel height"));
                }
                surface.up_ecef = unit_axis(surface.up_ecef)?;
            }
        }
        if let Some(c) = &mut caster {
            if c.wheel >= solver::WHEELS
                || !finite(c.pivot_body)
                || !c.stop_lever_m.is_finite()
                || c.stop_lever_m <= 0.0
            {
                return Err(SimError::InvalidInput("ground caster geometry"));
            }
            c.axis_body = unit_axis(c.axis_body)?;
            // The approved instantaneous mass has body/rotor coupling but no wheel/caster
            // rotor cross inertia. Its articulated interpretation is valid only when these
            // axes are orthogonal; reject unsupported geometry instead of omitting that term.
            if dot(c.axis_body, wheels[c.wheel].spin_axis_body).abs() > 1e-10 {
                return Err(SimError::InvalidInput("ground wheel/caster cross inertia unsupported"));
            }
        }
        let mut rows = [[0.0; mass::DOFS]; solver::ROWS];
        let mut contacts = [None; solver::WHEELS];
        for (i, wheel) in wheels.iter().enumerate() {
            // A wheel brake acts on the relative rotor coordinate, hence its opposite body
            // reaction comes through M^-1. It works without a surface. Adding a body torque
            // here would count the reaction twice.
            rows[3 * i + 2][6 + i] = wheel.radius_m;
            let Some(Surface { up_ecef, centre_height_m }) = wheel.surface else { continue };
            let up_body = unrotate(attitude, up_ecef);
            let in_plane = sub(up_body, scale(wheel.spin_axis_body, dot(up_body, wheel.spin_axis_body)));
            let projected = hypot(&in_plane);
            if !projected.is_finite() || projected < 1e-8 {
                return Err(SimError::InvalidInput("ground wheel parallel to surface"));
            }
            let radial = scale(in_plane, -wheel.radius_m / projected);
            let point = add(wheel.centre_body, radial);
            let support_radius_m = wheel.radius_m * projected;
            let depth_m = support_radius_m - centre_height_m;
            let surface_point =
                add(point, scale(up_body, if signed_depth() { depth_m } else { depth_m.max(0.0) }));
            let forward_body = scale(cross(wheel.spin_axis_body, up_body), 1.0 / projected);
            let right_body = cross(forward_body, up_body);
            let forward = rotate(attitude, forward_body);
            let right = rotate(attitude, right_body);
            for (local, (body, ecef)) in
                [(forward_body, forward), (right_body, right)].into_iter().enumerate()
            {
                let row = &mut rows[3 * i + local];
                row[..3].copy_from_slice(&ecef);
                row[3..6].copy_from_slice(&cross(surface_point, body));
                row[6 + i] = dot(body, cross(wheel.spin_axis_body, radial));
                if let Some(c) = caster.filter(|c| c.wheel == i) {
                    row[9] = dot(body, cross(c.axis_body, sub(surface_point, c.pivot_body)));
                }
            }
            contacts[i] = Some(Contact {
                point_body: point,
                surface_point_body: surface_point,
                depth_m,
                up_ecef,
                forward_ecef: forward,
                right_ecef: right,
                support_radius_m,
            });
        }
        if let Some(c) = caster {
            rows[solver::ROWS - 1][9] = c.stop_lever_m;
        }
        if !rows.iter().flatten().all(|v| v.is_finite())
            || contacts.iter().flatten().any(|c| {
                !finite(c.point_body) || !finite(c.surface_point_body) || !c.support_radius_m.is_finite()
            })
        {
            return Err(SimError::NonFinite("ground contact Jacobian"));
        }
        Ok(Self { rows, contacts, wheels, caster })
    }

    /// Construct the algebraic rotor mass for the bound installation or a synthetic solver fixture.
    pub fn mass(
        &self,
        linear: f64,
        locked: Mat3,
        wheel_inertias: [f64; solver::WHEELS],
        caster_inertia: Option<f64>,
    ) -> Result<mass::Mass, SimError> {
        if self.caster.is_some() != caster_inertia.is_some() {
            return Err(SimError::InvalidInput("ground caster inertia binding"));
        }
        mass::Mass::new(
            linear,
            locked,
            std::array::from_fn(|i| mass::Rotor {
                axis: self.wheels[i].spin_axis_body,
                inertia: wheel_inertias[i],
            }),
            self.caster.zip(caster_inertia).map(|(c, inertia)| mass::Rotor { axis: c.axis_body, inertia }),
        )
    }

    pub fn speeds(&self, velocity: mass::Velocity) -> Result<[f64; solver::ROWS], SimError> {
        if !velocity.iter().all(|v| v.is_finite()) || (self.caster.is_none() && velocity[9] != 0.0) {
            return Err(SimError::InvalidInput("ground contact velocity"));
        }
        let speed = self.rows.map(|row| row.into_iter().zip(velocity).map(|(a, b)| a * b).sum());
        if !speed.iter().all(|v: &f64| v.is_finite()) {
            return Err(SimError::NonFinite("ground contact speed"));
        }
        Ok(speed)
    }

    pub fn generalized_impulse(&self, impulses: [f64; solver::ROWS]) -> Result<mass::Velocity, SimError> {
        if !impulses.iter().all(|v| v.is_finite())
            || (self.caster.is_none() && impulses[solver::ROWS - 1] != 0.0)
        {
            return Err(SimError::InvalidInput("ground contact impulse"));
        }
        if self
            .contacts
            .iter()
            .enumerate()
            .any(|(i, contact)| contact.is_none() && (impulses[3 * i] != 0.0 || impulses[3 * i + 1] != 0.0))
        {
            return Err(SimError::InvalidInput("ground tyre impulse without a surface"));
        }
        let impulse =
            std::array::from_fn(|i| (0..solver::ROWS).map(|row| self.rows[row][i] * impulses[row]).sum());
        if !impulse.iter().all(|v: &f64| v.is_finite()) {
            return Err(SimError::NonFinite("ground generalized contact impulse"));
        }
        Ok(impulse)
    }

    pub fn apply(
        &self,
        mass: &mass::Mass,
        before: mass::Velocity,
        impulses: [f64; solver::ROWS],
    ) -> Result<mass::Velocity, SimError> {
        mass.kinetic_energy(before)?;
        let delta = mass.response(self.generalized_impulse(impulses)?)?;
        let after = std::array::from_fn(|i| before[i] + delta[i]);
        mass.kinetic_energy(after)?;
        Ok(after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_core::{
        fdlibm::oracle as math,
        math::{norm, q_euler, qmul, unit},
    };

    fn wheels() -> [Wheel; 3] {
        let centres = [[1.4, 0.0, 1.02], [-0.25, -1.22, 1.08], [-0.25, 1.22, 1.08]];
        std::array::from_fn(|i| Wheel {
            centre_body: centres[i],
            spin_axis_body: [0.0, -1.0, 0.0],
            radius_m: [0.23, 0.3, 0.3][i],
            surface: touching([0.0, 0.0, -1.0], [0.23, 0.3, 0.3][i]),
        })
    }
    /// A surface just touching a wheel of radius `radius` with any tilt: its centre a radius
    /// over the plane, so the lowest point never reaches under it.
    fn touching(up_ecef: Vec3, radius: f64) -> Option<Surface> {
        Some(Surface { up_ecef, centre_height_m: radius })
    }
    fn caster() -> Caster {
        Caster { wheel: 0, pivot_body: [1.48, 0.0, 1.02], axis_body: [0.0, 0.0, 1.0], stop_lever_m: 0.08 }
    }
    fn assembly(caster_installed: bool) -> Assembly {
        Assembly::new([1.0, 0.0, 0.0, 0.0], wheels(), caster_installed.then(caster)).unwrap()
    }
    fn mass(a: &Assembly) -> mass::Mass {
        a.mass(
            1157.0,
            [1250.0, 0.0, -85.0, 0.0, 1850.0, 0.0, -85.0, 0.0, 2650.0],
            [0.4, 0.8, 0.8],
            a.caster.map(|_| 0.06),
        )
        .unwrap()
    }
    fn near(a: f64, b: f64, limit: f64) {
        assert!((a - b).abs() <= limit, "{a} != {b}, error {}", (a - b).abs());
    }

    fn turn(axis: Vec3, angle: f64, point: Vec3) -> Vec3 {
        // Independent finite rotation of a marked material point, not a reselected tread point.
        add(
            add(scale(point, math::cos(angle)), scale(cross(axis, point), math::sin(angle))),
            scale(axis, dot(axis, point) * (1.0 - math::cos(angle))),
        )
    }

    mod profile {
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/m7-ground-profile-revised.rs"));
    }

    #[test]
    fn authored_caster_mass_uses_the_bound_wheel_and_rejects_impossible_inertia() {
        let mut aircraft = crate::aircraft::trainer();
        let body = crate::aerodynamics::mass_properties(&aircraft, aircraft.fuel_capacity);
        let mut steering = profile::ground_profile().steering.unwrap();
        aircraft.gear.swap(0, 2);
        let bind = |gear: &[GearDefinition], steering: Option<&NoseSteeringDefinition>| {
            Assembly::from_gear([1.0, 0.0, 0.0, 0.0], &body, gear, steering, 0.0, |_, _| Ok(None))
        };
        let (a, mass) = bind(&aircraft.gear, Some(&steering)).unwrap();
        let mut velocity = [0.0; mass::DOFS];
        velocity[9] = 1.0;
        let expected = 0.06 + 0.5 * aircraft.gear[2].wheel_inertia + 0.01 + 8.0 * steering.trail_m.powi(2);
        near(mass.momentum(velocity).unwrap()[9], expected, 1e-15);
        let floor = 0.5 * aircraft.gear[2].wheel_inertia;
        steering.inertia_kg_m2 = floor;
        assert!(bind(&aircraft.gear, Some(&steering)).is_ok());
        for bad in [floor.next_down(), 0.06, f64::NAN, f64::INFINITY] {
            steering.inertia_kg_m2 = bad;
            assert!(bind(&aircraft.gear, Some(&steering)).is_err());
        }
        assert!(a.mass(body.mass, body.inertia, [0.8; 3], None).is_err());
        steering.inertia_kg_m2 = floor;
        steering.gear_id = aircraft.gear[0].id.clone();
        assert!(bind(&aircraft.gear, Some(&steering)).is_err());
        let (fixed, _) = bind(&aircraft.gear, None).unwrap();
        assert!(fixed.caster().is_none());
        assert!(fixed.mass(body.mass, body.inertia, [0.8; 3], Some(0.3212)).is_err());
        steering.gear_id = aircraft.gear[2].id.clone();
        assert!(bind(&aircraft.gear[..2], Some(&steering)).is_err());
        aircraft.gear[0].id = steering.gear_id.clone();
        assert!(bind(&aircraft.gear, Some(&steering)).is_err());
    }

    #[test]
    fn authored_wheels_keep_geometry_mass_and_surface_bound_to_the_same_id() {
        let mut aircraft = crate::aircraft::trainer();
        let body = crate::aerodynamics::mass_properties(&aircraft, aircraft.fuel_capacity);
        let d = profile::ground_profile().steering.unwrap();
        aircraft.gear[1].wheel_inertia = 0.62;
        aircraft.gear[1].radius = 0.28;
        aircraft.gear.rotate_left(1);
        let attitude = q_euler(0.0, 0.0, 0.42);
        for angle in [-d.caster_limit_rad, 0.0, d.caster_limit_rad] {
            let mut sampled = Vec::new();
            let (a, mass) =
                Assembly::from_gear(attitude, &body, &aircraft.gear, Some(&d), angle, |g, centre| {
                    sampled.push((g.id.clone(), centre));
                    Ok((g.id != "right-main")
                        .then_some(Surface { up_ecef: [0.0, 0.0, -1.0], centre_height_m: g.radius }))
                })
                .unwrap();
            let caster = a.caster().unwrap();
            assert_eq!(aircraft.gear[caster.wheel].id, "nose");
            for (i, g) in aircraft.gear.iter().enumerate() {
                let neutral = sub(g.position, body.cg);
                let axle = [0.0, -1.0, 0.0];
                let (centre, axis) = if g.id == "nose" {
                    let pivot = add(neutral, [d.trail_m, 0.0, 0.0]);
                    assert_eq!(caster.pivot_body, pivot);
                    let down = [0.0, 0.0, 1.0];
                    (add(pivot, turn(down, angle, sub(neutral, pivot))), turn(down, angle, axle))
                } else {
                    (neutral, axle)
                };
                assert_eq!(sampled[i].0, g.id);
                near(hypot(&sub(sampled[i].1, centre)), 0.0, 1e-14);
                near(hypot(&sub(a.wheels[i].spin_axis_body, axis)), 0.0, 1e-14);
                assert_eq!(a.rows[3 * i + 2][6 + i], g.radius);
                assert_eq!(a.contacts[i].is_some(), g.id != "right-main");
                let mut spin = [0.0; mass::DOFS];
                spin[6 + i] = 1.0;
                let momentum = mass.momentum(spin).unwrap();
                near(momentum[6 + i], g.wheel_inertia, 1e-14);
                for j in 0..3 {
                    near(momentum[3 + j], axis[j] * g.wheel_inertia, 1e-14);
                }
            }
        }
    }

    #[test]
    fn incomplete_installations_and_surface_errors_reject_the_authored_assembly() {
        let mut aircraft = crate::aircraft::trainer();
        let body = crate::aerodynamics::mass_properties(&aircraft, 0.0);
        let mut d = profile::ground_profile().steering.unwrap();
        let attitude = [1.0, 0.0, 0.0, 0.0];
        let bind = |gear: &[GearDefinition], d: Option<&NoseSteeringDefinition>, angle| {
            Assembly::from_gear(attitude, &body, gear, d, angle, |_, _| Ok(None))
        };
        assert!(bind(&aircraft.gear, None, 0.1).is_err());
        assert!(bind(&aircraft.gear, Some(&d), f64::NAN).is_err());
        assert!(bind(&aircraft.gear, Some(&d), d.caster_limit_rad + 0.01).is_err());
        let missing = Assembly::from_gear(attitude, &body, &aircraft.gear, Some(&d), 0.0, |g, _| {
            if g.id == "right-main" {
                Err(SimError::InvalidInput("missing pinned surface"))
            } else {
                Ok(None)
            }
        });
        assert!(matches!(missing, Err(SimError::InvalidInput("missing pinned surface"))));
        d.trail_m = 0.0;
        assert!(bind(&aircraft.gear, Some(&d), 0.0).is_err());
        aircraft.gear[1].id = aircraft.gear[2].id.clone();
        assert!(bind(&aircraft.gear, None, 0.0).is_err());
        aircraft.gear[1].id.clear();
        assert!(bind(&aircraft.gear, None, 0.0).is_err());
    }

    #[test]
    fn forward_rolling_and_brake_signs_match_contact_speed_units() {
        let a = assembly(false);
        let mut v = [3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        for (i, wheel) in wheels().iter().enumerate() {
            v[6 + i] = 3.0 / wheel.radius_m;
        }
        let speed = a.speeds(v).unwrap();
        for i in 0..3 {
            near(speed[3 * i], 0.0, 1e-14);
            near(speed[3 * i + 1], 0.0, 1e-14);
            near(speed[3 * i + 2], 3.0, 1e-14);
            near(a.contacts[i].unwrap().support_radius_m, wheels()[i].radius_m, 1e-14);
        }
        near(speed[9], 0.0, 0.0);
    }

    #[test]
    fn tilted_tread_uses_one_circular_geometry_and_tangent_frame() {
        let mut w = wheels();
        let up = unit([0.1, 0.3, -1.0]);
        w[0].surface = touching(up, w[0].radius_m);
        let a = Assembly::new([1.0, 0.0, 0.0, 0.0], w, None).unwrap();
        let c = a.contacts[0].unwrap();
        let radial = sub(c.point_body, w[0].centre_body);
        near(norm(radial), w[0].radius_m, 1e-14);
        near(dot(radial, w[0].spin_axis_body), 0.0, 1e-14);
        near(-dot(radial, up), c.support_radius_m, 1e-14);
        near(c.depth_m, c.support_radius_m - w[0].radius_m, 1e-15);
        // Restated for candidate (f) before its gated run (m7-solver-convergence.md, "The tests
        // (c) changes by design", item 1; the review, bus 43a9b027): a clear wheel's tread
        // point is taken onto its plane, where it was its lowest point.
        let up_body = unrotate([1.0, 0.0, 0.0, 0.0], up);
        assert!(
            c.depth_m < 0.0 && c.surface_point_body == add(c.point_body, scale(up_body, c.depth_m)),
            "a clear wheel's tread point is taken onto its plane"
        );
        near(w[0].radius_m + dot(up, sub(c.surface_point_body, w[0].centre_body)), 0.0, 1e-14);
        for direction in [c.forward_ecef, c.right_ecef] {
            near(norm(direction), 1.0, 1e-14);
            near(dot(direction, up), 0.0, 1e-14);
        }
        near(dot(c.forward_ecef, c.right_ecef), 0.0, 1e-14);
        near(a.rows[0][6], -w[0].radius_m, 1e-14);
        near(a.rows[1][6], 0.0, 1e-14);
    }

    #[test]
    fn compressed_treads_slip_where_they_meet_the_surface() {
        // A rolled, pitched airframe on a plane through its treads, its struts compressed by
        // different amounts, as a strut binding leaves it. ECEF here is the plane's frame.
        let attitude = q_euler(0.03, -0.02, 0.4);
        let up = [0.0, 0.0, -1.0];
        let plane = [0.0, 0.0, 1.22];
        let mut w = wheels();
        for wheel in &mut w {
            let centre = rotate(attitude, wheel.centre_body);
            wheel.surface = Some(Surface { up_ecef: up, centre_height_m: dot(up, sub(centre, plane)) });
        }
        let c = caster();
        let a = Assembly::new(attitude, w, Some(c)).unwrap();
        let contacts = a.contacts.map(Option::unwrap);
        // The nose's tread swings about the caster where it stands on the surface.
        let nose = contacts[0];
        let swing = cross(c.axis_body, sub(nose.surface_point_body, c.pivot_body));
        near(a.rows[0][9], dot(unrotate(attitude, nose.forward_ecef), swing), 1e-15);
        near(a.rows[1][9], dot(unrotate(attitude, nose.right_ecef), swing), 1e-15);
        for (i, c) in contacts.iter().enumerate() {
            assert!(c.depth_m > 0.01 && c.depth_m < 0.25, "strut {i}: {}", c.depth_m);
            near(dot(up, sub(rotate(attitude, c.surface_point_body), plane)), 0.0, 1e-14);
            near(dot(up, sub(rotate(attitude, c.point_body), plane)), -c.depth_m, 1e-14);
            // The wheel's own spin still rolls it at its full radius.
            near(a.rows[3 * i][6 + i], -w[i].radius_m, 1e-14);
        }
        assert!((contacts[1].depth_m - contacts[2].depth_m).abs() > 0.02);
        // On one plane the mains' lateral rows coincide: rolling or pitching the airframe
        // moves neither tread across the surface relative to the other.
        for column in 0..mass::DOFS {
            near(a.rows[7][column], a.rows[4][column], 1e-14);
        }
        // At the lowest points a roll rate would: by the depths' difference times the rate.
        let roll = [0.05, 0.0, 0.0];
        let across = |c: &Contact| dot(c.right_ecef, rotate(attitude, cross(roll, c.point_body)));
        let lowest = across(&contacts[1]) - across(&contacts[2]);
        let mut v = [0.0; mass::DOFS];
        v[3..6].copy_from_slice(&roll);
        let speed = a.speeds(v).unwrap();
        near(speed[4] - speed[7], 0.0, 1e-15);
        assert!(lowest.abs() > 0.5 * 0.05 * (contacts[1].depth_m - contacts[2].depth_m).abs(), "{lowest}");
    }

    #[test]
    fn a_trailing_caster_has_the_aligning_reaction_and_scaled_stop() {
        let a = assembly(true);
        let mut v = [0.0; mass::DOFS];
        v[9] = 1.0;
        let speed = a.speeds(v).unwrap();
        near(speed[0], 0.0, 1e-14);
        near(speed[1], -0.08, 1e-14);
        near(speed[9], 0.08, 1e-14);
        let mut impulse = [0.0; solver::ROWS];
        impulse[1] = 40.0;
        let applied = a.generalized_impulse(impulse).unwrap();
        near(applied[9], -3.2, 1e-13);
        near(applied[1], 40.0, 1e-14);
    }

    #[test]
    fn caster_binding_and_rows_follow_the_supplied_wheel_order() {
        let original = assembly(true);
        let mut reordered = wheels();
        reordered.swap(0, 2);
        let moved =
            Assembly::new([1.0, 0.0, 0.0, 0.0], reordered, Some(Caster { wheel: 2, ..caster() })).unwrap();
        let velocity = [2.0, 0.1, 0.0, 0.03, -0.02, 0.1, 4.0, 3.0, 2.0, 0.2];
        let mut reordered_velocity = velocity;
        reordered_velocity.swap(6, 8);
        let before = original.speeds(velocity).unwrap();
        let after = moved.speeds(reordered_velocity).unwrap();
        for (new, old) in [2, 1, 0].into_iter().enumerate() {
            for row in 0..3 {
                near(after[3 * new + row], before[3 * old + row], 1e-14);
            }
        }
        near(after[9], before[9], 0.0);
    }

    #[test]
    fn every_row_matches_finite_motion_of_the_marked_tread_point() {
        let attitude = q_euler(0.18, -0.12, 0.37);
        let mut w = wheels();
        let steer = 0.16;
        w[0].spin_axis_body = turn([0.0, 0.0, 1.0], steer, [0.0, -1.0, 0.0]);
        let c = caster();
        w[0].centre_body = add(c.pivot_body, turn(c.axis_body, steer, sub(w[0].centre_body, c.pivot_body)));
        for wheel in &mut w {
            wheel.surface = touching(unit([0.03, -0.08, -1.0]), wheel.radius_m);
        }
        let a = Assembly::new(attitude, w, Some(c)).unwrap();
        let velocity = [2.1, -0.8, 0.3, 0.14, -0.07, 0.19, 5.0, -2.0, 3.0, 0.4];
        let analytic = a.speeds(velocity).unwrap();
        let omega = [velocity[3], velocity[4], velocity[5]];
        let angular_speed = norm(omega);
        // Restated for candidate (f) before its gated run (m7-solver-convergence.md, "The tests
        // (c) changes by design", item 3; the review, bus 43a9b027): the marked point is the one
        // the rows act at, the tread point on the plane, carried by the caster and the body, plus
        // the tread's displacement by the wheel's spin at its lowest point.
        let position = |wheel: usize, dt: f64| {
            let contact = a.contacts[wheel].unwrap();
            let radial = sub(contact.point_body, w[wheel].centre_body);
            let spun = sub(turn(w[wheel].spin_axis_body, velocity[6 + wheel] * dt, radial), radial);
            let point = add(contact.surface_point_body, spun);
            let point = if wheel == c.wheel {
                add(c.pivot_body, turn(c.axis_body, velocity[9] * dt, sub(point, c.pivot_body)))
            } else {
                point
            };
            let axis = scale(omega, 1.0 / angular_speed);
            let half = angular_speed * dt * 0.5;
            let s = math::sin(half);
            let increment = [math::cos(half), axis[0] * s, axis[1] * s, axis[2] * s];
            add(scale([velocity[0], velocity[1], velocity[2]], dt), rotate(qmul(attitude, increment), point))
        };
        for h in [1e-5, 1e-6] {
            for i in 0..3 {
                let measured = scale(sub(position(i, h), position(i, -h)), 0.5 / h);
                near(dot(measured, a.contacts[i].unwrap().forward_ecef), analytic[3 * i], 2e-9);
                near(dot(measured, a.contacts[i].unwrap().right_ecef), analytic[3 * i + 1], 2e-9);
                near(w[i].radius_m * velocity[6 + i], analytic[3 * i + 2], 1e-14);
            }
        }
    }

    #[test]
    fn jacobian_transpose_is_virtual_work_and_the_physical_contact_wrench() {
        for q in [[1.0, 0.0, 0.0, 0.0], q_euler(0.31, -0.27, 1.19)] {
            let a = Assembly::new(q, wheels(), Some(caster())).unwrap();
            let velocity = [2.0, -0.3, 0.1, 0.1, -0.2, 0.05, 4.0, -3.0, 2.0, 0.4];
            let impulses = [0.7, -0.4, 0.2, -0.5, 0.3, -0.1, 0.9, 0.2, -0.3, 0.6];
            let generalized = a.generalized_impulse(impulses).unwrap();
            let row_work: f64 =
                a.speeds(velocity).unwrap().into_iter().zip(impulses).map(|(v, p)| v * p).sum();
            let full_work: f64 = velocity.into_iter().zip(generalized).map(|(v, p)| v * p).sum();
            near(row_work, full_work, 1e-13);
            let mut force = [0.0; 3];
            let mut torque = [0.0; 3];
            for (i, c) in a.contacts.iter().enumerate() {
                let c = c.unwrap();
                let f = add(scale(c.forward_ecef, impulses[3 * i]), scale(c.right_ecef, impulses[3 * i + 1]));
                force = add(force, f);
                // Restated for candidate (f) before its gated run (m7-solver-convergence.md, "The
                // tests (c) changes by design", item 2; the review, bus 43a9b027): the moment
                // about the point the rows act at.
                torque = add(torque, cross(c.surface_point_body, unrotate(q, f)));
            }
            for i in 0..3 {
                near(generalized[i], force[i], 1e-14);
                near(generalized[3 + i], torque[i], 1e-14);
            }
        }
    }

    #[test]
    fn assembled_three_wheel_solve_preserves_full_energy_accounting() {
        let a = assembly(true);
        let mass = mass(&a);
        let before = [0.04, 0.02, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let matrix = mass.effective_mass(&a.rows).unwrap();
        let limits = [
            solver::Limits { tire: 100.0, brake: 0.0 },
            solver::Limits { tire: 100.0, brake: 10.0 },
            solver::Limits { tire: 100.0, brake: 10.0 },
        ];
        let solved =
            solver::solve(&matrix, a.speeds(before).unwrap(), limits, mass.kinetic_energy(before).unwrap())
                .unwrap();
        let after = a.apply(&mass, before, solved.impulses).unwrap();
        let change = mass.kinetic_energy(after).unwrap() - mass.kinetic_energy(before).unwrap();
        near(change, solved.work_j, 1e-12);
        assert!(change <= 0.0 && solved.residual_mps <= solver::RESIDUAL_LIMIT_MPS);
        let speed = a.speeds(after).unwrap();
        for i in 0..3 {
            assert!(speed[3 * i].abs() < 1e-6 && speed[3 * i + 1].abs() < 1e-6);
        }
    }

    #[test]
    fn airborne_braking_and_caster_stops_keep_the_opposite_body_reaction() {
        for caster_stop in [false, true] {
            let mut w = wheels();
            for wheel in &mut w {
                wheel.surface = None;
            }
            let a = Assembly::new([1.0, 0.0, 0.0, 0.0], w, caster_stop.then(caster)).unwrap();
            assert!(a.contacts.iter().all(Option::is_none));
            let mass = mass(&a);
            let mut before = [0.0; mass::DOFS];
            before[if caster_stop { 9 } else { 7 }] = 2.0;
            let mut limits = [solver::Limits { tire: 0.0, brake: 0.0 }; 3];
            if !caster_stop {
                limits[1].brake = 10.0;
            }
            let stop = caster_stop.then_some(solver::Stop {
                wheel: 0,
                target_mps: 0.0,
                minimum_impulse: f64::NEG_INFINITY,
                maximum_impulse: 0.0,
            });
            let solved = solver::solve_with_stop(
                &mass.effective_mass(&a.rows).unwrap(),
                a.speeds(before).unwrap(),
                limits,
                stop,
                mass.kinetic_energy(before).unwrap(),
            )
            .unwrap();
            let after = a.apply(&mass, before, solved.impulses).unwrap();
            let initial = mass.momentum(before).unwrap();
            let final_momentum = mass.momentum(after).unwrap();
            for i in 0..6 {
                near(initial[i], final_momentum[i], 1e-12);
            }
            assert!(after[3..6].iter().any(|v| v.abs() > 1e-8));
            assert!(mass.kinetic_energy(after).unwrap() < mass.kinetic_energy(before).unwrap());
        }
    }

    #[test]
    fn absent_surface_needs_no_tangent_frame_and_cannot_supply_a_tyre_impulse() {
        let mut w = wheels();
        for wheel in &mut w {
            wheel.surface = None;
        }
        let a = Assembly::new(q_euler(std::f64::consts::FRAC_PI_2, 0.0, 0.0), w, None).unwrap();
        for i in 0..solver::WHEELS {
            assert_eq!(a.rows[3 * i], [0.0; mass::DOFS]);
            assert_eq!(a.rows[3 * i + 1], [0.0; mass::DOFS]);
            near(a.rows[3 * i + 2][6 + i], w[i].radius_m, 0.0);
            let mut impulse = [0.0; solver::ROWS];
            impulse[3 * i] = 1.0;
            assert!(matches!(
                a.generalized_impulse(impulse),
                Err(SimError::InvalidInput("ground tyre impulse without a surface"))
            ));
        }
    }

    #[test]
    fn malformed_geometry_and_uninstalled_coordinates_fail_closed() {
        let identity = [1.0, 0.0, 0.0, 0.0];
        assert!(Assembly::new([0.0; 4], wheels(), None).is_err());
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let mut w = wheels();
            w[0].radius_m = bad;
            assert!(Assembly::new(identity, w, None).is_err());
        }
        let mut w = wheels();
        w[0].surface = touching([0.0; 3], w[0].radius_m);
        assert!(Assembly::new(identity, w, None).is_err());
        for bad in [f64::NAN, f64::INFINITY] {
            let mut w = wheels();
            w[0].surface = Some(Surface { up_ecef: [0.0, 0.0, -1.0], centre_height_m: bad });
            assert!(Assembly::new(identity, w, None).is_err());
        }
        let mut w = wheels();
        w[0].spin_axis_body = w[0].surface.unwrap().up_ecef;
        assert!(Assembly::new(identity, w, None).is_err());
        let mut c = caster();
        c.wheel = 3;
        assert!(Assembly::new(identity, wheels(), Some(c)).is_err());
        let mut c = caster();
        c.axis_body = unit([0.0, 0.1, 1.0]);
        assert!(Assembly::new(identity, wheels(), Some(c)).is_err());
        let a = assembly(false);
        let mut v = [0.0; mass::DOFS];
        v[9] = 1.0;
        assert!(a.speeds(v).is_err());
        assert!(a.generalized_impulse(v).is_err());
        assert!(a.mass(1157.0, [1.0; 9], [0.4; 3], Some(0.06)).is_err());
    }
}
