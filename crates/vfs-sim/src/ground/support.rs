//! Smooth normal support for the test-only contact predictor: each gear's compliant,
//! unilateral strut on its bound surface, in the legacy spring/damper form (flight-model-m7.md:
//! "the existing spring/damper form is the starting estimate, never a tensile ground force"),
//! with the tyre's rolling resistance and the axle's bearing drag as wheel torques.
//!
//! The strut acts along the surface normal at the tread's lowest point (`assembly::Contact`),
//! compressed by that point's depth under the surface plane and damped by its speed along the
//! normal. The travel stop stiffens as the legacy evaluator's does, `12 k excess²` past
//! `max_travel`. Its force is the normal support the predictor's loads carry and, times the
//! substep, the normal impulse that bounds the tyre's friction.
//!
//! Rolling resistance is a torque on the wheel from the ground, `-C_rr N r tanh(r s / v_ref)`
//! with the profile's coefficient (0.018 on asphalt) and reference speed (0.2 m/s): external to the aircraft, so it acts on
//! the wheel's coordinate and on the body's (the wheel turns with the body), and reaches the
//! airframe as drag through the tyre's own impulses when the tyre rolls. The bearing's
//! `0.02 N m s/rad` drag is internal, on the wheel's coordinate alone. Neither acts on a wheel
//! at rest, so a parked aircraft sees no creep from them.
use super::{assembly::Assembly, integrate::State, mass::Mass, predict::Loads};
use crate::error::SimError;
use vfs_core::{
    fdlibm::oracle::tanh,
    math::{Vec3, add, cross, dot, hypot, rotate, scale, sub, unrotate},
    types::GearDefinition,
};

/// The legacy evaluator's bearing drag on each wheel, N m s/rad.
pub(super) const BEARING_NM_S: f64 = 0.02;

/// The surface bound under one wheel: a point on it and its unit normal, ECEF.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ground {
    pub point_ecef: Vec3,
    pub up_ecef: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Support {
    /// Each strut's force along its surface normal, N; zero when clear.
    pub normal_n: [f64; 3],
    /// Each tread's depth under its surface plane, m; negative when clear.
    pub penetration_m: [f64; 3],
    /// The struts' force and moment, rolling resistance and bearing drag, as predictor loads
    /// (no gravity, aerodynamics or caster torque).
    pub loads: Loads,
}

/// The struts' support at `state`, with `assembly` and `mass` bound at its pose and `ground` the
/// surface each wheel's contact was built against (None where the assembly has no contact).
/// `rolling` is each tyre's rolling-resistance coefficient for its material, and `reference_mps`
/// the profile's tread speed at which the resistance reaches tanh(1) of its full value.
pub(super) fn support(
    state: &State,
    assembly: &Assembly,
    mass: &Mass,
    gear: &[GearDefinition; 3],
    ground: [Option<Ground>; 3],
    rolling: [f64; 3],
    reference_mps: f64,
) -> Result<Support, SimError> {
    if !reference_mps.is_finite() || reference_mps <= 0.0 {
        return Err(SimError::InvalidInput("ground rolling reference speed"));
    }
    let mut out = Support { normal_n: [0.0; 3], penetration_m: [f64::NEG_INFINITY; 3], loads: Loads::NONE };
    let u = &state.velocity;
    let omega = [u[3], u[4], u[5]];
    let linear = [u[0], u[1], u[2]];
    for i in 0..3 {
        let g = &gear[i];
        if ![g.stiffness, g.damping, g.max_travel, rolling[i]].iter().all(|v| v.is_finite())
            || g.stiffness < 0.0
            || g.damping < 0.0
            || g.max_travel <= 0.0
            || rolling[i] < 0.0
        {
            return Err(SimError::InvalidInput("ground strut"));
        }
        let spin = u[6 + i];
        let Some(rotor) = mass.rotor(i) else {
            return Err(SimError::InvalidInput("ground strut"));
        };
        out.loads.wheel_torque_nm[i] = -BEARING_NM_S * spin;
        let (contact, ground) = match (assembly.contacts[i], ground[i]) {
            (Some(contact), Some(ground)) => (contact, ground),
            (None, None) => continue,
            _ => return Err(SimError::InvalidInput("ground strut binding")),
        };
        let up = ground.up_ecef;
        if !ground.point_ecef.iter().chain(&up).all(|v| v.is_finite()) || (hypot(&up) - 1.0).abs() > 1e-10 {
            return Err(SimError::InvalidInput("ground strut surface"));
        }
        let point_ecef = add(state.position_ecef, rotate(state.attitude, contact.point_body));
        let depth = dot(up, sub(ground.point_ecef, point_ecef));
        out.penetration_m[i] = depth;
        if depth <= 0.0 {
            continue;
        }
        // The tread point's velocity: the airframe's, and the caster's swing for a steered wheel.
        let mut moving = cross(omega, contact.point_body);
        if let Some(c) = assembly.caster().filter(|c| c.wheel == i) {
            moving = add(moving, scale(cross(c.axis_body, sub(contact.point_body, c.pivot_body)), u[9]));
        }
        let speed = dot(add(linear, rotate(state.attitude, moving)), up);
        let compression = depth.min(g.max_travel);
        let excess = (depth - g.max_travel).max(0.0);
        let load =
            (g.stiffness * compression + g.stiffness * 12.0 * (excess * excess) - g.damping * speed).max(0.0);
        out.normal_n[i] = load;
        let force = scale(up, load);
        out.loads.force_ecef = add(out.loads.force_ecef, force);
        out.loads.moment_body =
            add(out.loads.moment_body, cross(contact.point_body, unrotate(state.attitude, force)));
        let radius = contact.support_radius_m;
        let resisting = -rolling[i] * load * radius * tanh(radius * spin / reference_mps);
        out.loads.wheel_torque_nm[i] += resisting;
        out.loads.moment_body = add(out.loads.moment_body, scale(rotor.axis, resisting));
    }
    if !out
        .normal_n
        .iter()
        .chain(&out.loads.force_ecef)
        .chain(&out.loads.moment_body)
        .chain(&out.loads.wheel_torque_nm)
        .all(|v| v.is_finite())
    {
        return Err(SimError::NonFinite("ground strut"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::{assembly::Wheel, integrate::Modes};
    use super::*;
    use crate::{
        aerodynamics::{evaluate_forces, mass_properties},
        aircraft::trainer,
        terrain::AnalyticTerrain,
        trim::{InitialCondition, create_state},
    };
    use std::sync::Arc;
    use vfs_core::{
        geodesy::{from_ecef, to_ecef},
        math::{DEG, unit},
        types::{EnvironmentSnapshot, TerrainSampler, Weather, neutral_controls},
    };

    fn state(
        position_ecef: Vec3,
        attitude: vfs_core::math::Quat,
        velocity: super::super::mass::Velocity,
    ) -> State {
        State {
            position_ecef,
            attitude,
            velocity,
            wheel_angle: [0.0; 3],
            caster_angle: 0.0,
            linkage_angle: 0.0,
            modes: Modes::default(),
        }
    }

    #[test]
    fn a_level_trainer_s_struts_carry_the_legacy_loads() {
        // The same pose and motion through the legacy evaluator and the strut binding: level on
        // the analytic plane, the CG 1.12 m up so every strut is compressed, sinking and rolling.
        let a = trainer();
        let terrain = Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0));
        let env = EnvironmentSnapshot {
            terrain: terrain.clone(),
            weather: Weather::default(),
            utc: 1793545200000.0,
            turbulence_seed: 172,
        };
        let condition =
            InitialCondition { lat: 40.0 * DEG, lon: -75.0 * DEG, altitude_msl: 1.12, ..Default::default() };
        let gear: &[GearDefinition; 3] = a.gear.as_slice().try_into().unwrap();
        for (sink, roll, spin) in [(0.0, 0.0, 0.0), (0.4, 0.0, 0.0), (-0.3, 0.25, 12.0), (0.9, -0.2, -6.0)] {
            let mut s = create_state(&a, &env, &condition, 0.0).unwrap();
            let up = unit(terrain.sample(40.0 * DEG, -75.0 * DEG).normal);
            // The legacy state's body rate is inertial; its struts see it less the Earth's.
            s.velocity = scale(up, -sink);
            s.omega = add([roll, 0.0, 0.0], unrotate(s.attitude, vfs_core::geodesy::EARTH_RATE));
            s.wheels = [spin; 3];
            let legacy = evaluate_forces(&s, &neutral_controls(), &env, &a).unwrap().gear_loads;
            let body = mass_properties(&a, s.fuel);
            let mut ground = [None; 3];
            let (assembly, mass) = Assembly::from_gear(s.attitude, &body, &a.gear, None, 0.0, |g, centre| {
                let at = from_ecef(add(s.position, rotate(s.attitude, centre)));
                let sample = terrain.sample(at.lat, at.lon);
                let index = gear.iter().position(|x| x.id == g.id).unwrap();
                let up_ecef = unit(sample.normal);
                ground[index] =
                    Some(Ground { point_ecef: to_ecef(at.lat, at.lon, sample.height_ellipsoid), up_ecef });
                Ok(Some(up_ecef))
            })
            .unwrap();
            let mut velocity = [0.0; super::super::mass::DOFS];
            velocity[..3].copy_from_slice(&s.velocity);
            velocity[3] = roll;
            velocity[6..9].copy_from_slice(&[spin; 3]);
            let held = support(
                &state(s.position, s.attitude, velocity),
                &assembly,
                &mass,
                gear,
                ground,
                [0.018; 3],
                0.2,
            )
            .unwrap();
            for i in 0..3 {
                assert!(legacy[i] > 500.0, "strut {i} is loaded: {}", legacy[i]);
                assert!(
                    (held.normal_n[i] - legacy[i]).abs() < 1e-3,
                    "strut {i}: {} against legacy {}",
                    held.normal_n[i],
                    legacy[i]
                );
                assert!(held.penetration_m[i] > 0.0 && held.penetration_m[i] < gear[i].max_travel);
            }
            // Their resultant is the struts' forces along the normal, applied at the treads.
            let total: f64 = held.normal_n.iter().sum();
            assert!(hypot(&sub(held.loads.force_ecef, scale(up, total))) < 1e-9 * total);
        }
    }

    /// One strut, its tread `depth` into a level surface, the airframe moving along the surface
    /// normal at `speed` and its wheel spinning at `spin`.
    fn strut(depth: f64, speed: f64, spin: f64) -> (Support, GearDefinition) {
        let gear = GearDefinition {
            id: "main".to_owned(),
            position: [0.0; 3],
            radius: 0.3,
            stiffness: 100000.0,
            damping: 7000.0,
            max_travel: 0.25,
            steering: false,
            wheel_inertia: 0.8,
            brake_torque: 230.0,
        };
        let up = [0.0, 0.0, -1.0];
        let centres = [[1.4, 0.0, 1.02], [-0.25, -1.22, 1.08], [-0.25, 1.22, 1.08]];
        let wheels = std::array::from_fn(|i| Wheel {
            centre_body: centres[i],
            spin_axis_body: [0.0, -1.0, 0.0],
            radius_m: 0.3,
            up_ecef: (i == 1).then_some(up),
        });
        let assembly = Assembly::new([1.0, 0.0, 0.0, 0.0], wheels, None).unwrap();
        let mass = assembly
            .mass(1000.0, [1000.0, 0.0, 0.0, 0.0, 1500.0, 0.0, 0.0, 0.0, 2000.0], [0.8; 3], None)
            .unwrap();
        let tread = assembly.contacts[1].unwrap().point_body;
        let mut velocity = [0.0; super::super::mass::DOFS];
        velocity[..3].copy_from_slice(&scale(up, speed));
        velocity[7] = spin;
        let ground = [None, Some(Ground { point_ecef: add(tread, scale(up, depth)), up_ecef: up }), None];
        let gears = [gear.clone(), gear.clone(), gear.clone()];
        (
            support(
                &state([0.0; 3], [1.0, 0.0, 0.0, 0.0], velocity),
                &assembly,
                &mass,
                &gears,
                ground,
                [0.018; 3],
                0.2,
            )
            .unwrap(),
            gear,
        )
    }

    #[test]
    fn struts_push_never_pull_and_stiffen_past_their_travel() {
        let (held, g) = strut(0.05, 0.0, 0.0);
        let load = g.stiffness * 0.05;
        assert!((held.normal_n[1] - load).abs() < 1e-6, "{}", held.normal_n[1]);
        // Pushing up on the left main, 1.22 m left of and 0.25 m behind the CG, raises the left
        // wing (positive roll) and lowers the nose (negative pitch).
        let moment = held.loads.moment_body;
        assert!(hypot(&sub(moment, [1.22 * load, -0.25 * load, 0.0])) < 1e-6, "{moment:?}");
        assert_eq!(held.normal_n[0], 0.0);
        // Compressing at 0.2 m/s (the airframe moving down, against the normal) adds damping.
        let (held, _) = strut(0.05, -0.2, 0.0);
        assert!((held.normal_n[1] - g.stiffness * 0.05 - g.damping * 0.2).abs() < 1e-6);
        // Extending fast: the damper would pull, so the strut lets go.
        let (held, _) = strut(0.01, 5.0, 0.0);
        assert_eq!(held.normal_n[1], 0.0);
        let (held, _) = strut(-0.01, -0.2, 0.0);
        assert_eq!(held.normal_n[1], 0.0);
        assert!((held.penetration_m[1] + 0.01).abs() < 1e-12);
        let (held, _) = strut(g.max_travel + 0.02, 0.0, 0.0);
        let expected = g.stiffness * g.max_travel + 12.0 * g.stiffness * 0.02 * 0.02;
        assert!((held.normal_n[1] - expected).abs() < 1e-6, "{} against {expected}", held.normal_n[1]);
    }

    #[test]
    fn rolling_resistance_and_bearing_drag_oppose_a_spin_and_vanish_at_rest() {
        let (still, _) = strut(0.05, 0.0, 0.0);
        assert_eq!(still.loads.wheel_torque_nm, [0.0; 3]);
        let (rolling, g) = strut(0.05, 0.0, 30.0);
        let load = g.stiffness * 0.05;
        // Well past 0.2 m/s the tyre resists with nearly C_rr N r; the bearing with 0.02 s.
        let resisting = -0.018 * load * 0.3 * tanh(9.0 / 0.2);
        assert!((rolling.loads.wheel_torque_nm[1] - (resisting - 0.02 * 30.0)).abs() < 1e-9);
        // The ground's torque is external: it turns the airframe too, about the wheel's axis.
        let delta = sub(rolling.loads.moment_body, strut(0.05, 0.0, 0.0).0.loads.moment_body);
        assert!(hypot(&sub(delta, [0.0, -resisting, 0.0])) < 1e-9, "{delta:?}");
        let (backwards, _) = strut(0.05, 0.0, -30.0);
        assert!((backwards.loads.wheel_torque_nm[1] + rolling.loads.wheel_torque_nm[1]).abs() < 1e-9);
    }

    #[test]
    fn a_contact_needs_its_surface_and_bad_struts_are_refused() {
        let centres = [[1.4, 0.0, 1.02], [-0.25, -1.22, 1.08], [-0.25, 1.22, 1.08]];
        let wheels = std::array::from_fn(|i| Wheel {
            centre_body: centres[i],
            spin_axis_body: [0.0, -1.0, 0.0],
            radius_m: 0.3,
            up_ecef: Some([0.0, 0.0, -1.0]),
        });
        let assembly = Assembly::new([1.0, 0.0, 0.0, 0.0], wheels, None).unwrap();
        let mass = assembly
            .mass(1000.0, [1000.0, 0.0, 0.0, 0.0, 1500.0, 0.0, 0.0, 0.0, 2000.0], [0.8; 3], None)
            .unwrap();
        let gear = trainer().gear;
        let gears: &[GearDefinition; 3] = gear.as_slice().try_into().unwrap();
        let s = state([0.0; 3], [1.0, 0.0, 0.0, 0.0], [0.0; super::super::mass::DOFS]);
        let level = Some(Ground { point_ecef: [0.0, 0.0, 1.5], up_ecef: [0.0, 0.0, -1.0] });
        assert!(support(&s, &assembly, &mass, gears, [level, level, level], [0.018; 3], 0.2).is_ok());
        assert!(support(&s, &assembly, &mass, gears, [level, None, level], [0.018; 3], 0.2).is_err());
        assert!(support(&s, &assembly, &mass, gears, [level; 3], [0.018, -0.1, 0.018], 0.2).is_err());
        let tilted = Some(Ground { point_ecef: [0.0, 0.0, 1.5], up_ecef: [0.0, 0.0, -2.0] });
        assert!(support(&s, &assembly, &mass, gears, [level, level, tilted], [0.018; 3], 0.2).is_err());
    }
}
