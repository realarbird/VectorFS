//! A test-only taxi harness for the M7 ground gates: the trainer with the authored ground profile
//! on an analytic plane, through the 480 Hz contact integrator, its predictor's loads from the
//! aircraft. Not the live adapter: it records no dependencies, has no replay and holds the
//! engine's and control surfaces' state over each 1/120 s tick, advancing them after it.
//!
//! Each substep binds the surface under each wheel within the contact band, resolves its
//! material, builds the contact geometry and mass at the caster's angle, evaluates the struts
//! (`support`), and takes the aerodynamic and propulsive force and moment from the legacy
//! evaluator on a copy of the aircraft whose wheels can't reach the ground, so none of its
//! contact force enters, with the tail's downwash faded in from rest
//! (`evaluate_forces_faded_downwash`). The integrator then solves the tyre, brake, linkage and
//! stop impulses.
use super::{
    assembly::{Assembly, Surface},
    integrate::{Diagnostics, Failure, H, Modes, Policy, Prepared, State, WheelLimit, tick},
    mass::DOFS,
    material,
    predict::{Loads, predict},
    steering::Linkage,
    support::support,
};
use crate::{
    aerodynamics::{evaluate_forces_faded_downwash, mass_properties},
    aircraft::trainer,
    dynamics::PHYSICS_DT,
    error::SimError,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state},
};
use std::sync::Arc;
use vfs_core::{
    flight_model::GroundHandlingDefinition,
    geodesy::{EARTH_RATE, from_ecef, ned_basis, normal_gravity, to_ecef},
    math::{DEG, Vec3, add, dot, rotate, scale, sub, unit, unrotate},
    types::{
        AircraftDefinition, Controls, EnvironmentSnapshot, GearDefinition, SimulationState, TerrainSampler,
        Weather,
    },
};

/// A wheel within this height of its surface (centre over the surface, less its radius) is
/// bound to it: well beyond the struts' travel, so no compressed strut is ever unbound.
const CONTACT_BAND_M: f64 = 0.5;

/// The CG's starting height over the plane under it, m: the wheels just touching, the struts
/// not yet settled.
const START_HEIGHT_M: f64 = 1.32;

mod profile {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/m7-ground-profile-revised.rs"));
}

pub(super) struct Taxi {
    pub aircraft: AircraftDefinition,
    /// The same, its wheels too small to reach the ground: the legacy evaluator's aerodynamics
    /// and propulsion without its contact.
    smooth: AircraftDefinition,
    pub profile: GroundHandlingDefinition,
    pub env: EnvironmentSnapshot,
    terrain: Arc<AnalyticTerrain>,
    /// The engine, fuel, control surfaces and clock; its pose follows `state`.
    pub legacy: SimulationState,
    pub state: State,
}

impl Taxi {
    /// At rest, level, at 40° N 75° W on a plane through sea level rising `grade` (north, east;
    /// 0.05 is 5%), heading `heading`, with `fuel` kg.
    pub fn new(heading: f64, fuel: f64, grade: [f64; 2]) -> Result<Self, SimError> {
        let aircraft = trainer();
        let mut smooth = aircraft.clone();
        for gear in &mut smooth.gear {
            gear.radius = 1e-9;
        }
        let terrain = Arc::new(AnalyticTerrain::sloped(40.0 * DEG, -75.0 * DEG, 0.0, grade[0], grade[1]));
        let env = EnvironmentSnapshot {
            terrain: terrain.clone(),
            weather: Weather::default(),
            utc: 1793545200000.0,
            turbulence_seed: 172,
        };
        let condition = InitialCondition {
            lat: 40.0 * DEG,
            lon: -75.0 * DEG,
            altitude_msl: START_HEIGHT_M,
            heading,
            fuel: Some(fuel),
            ..Default::default()
        };
        let mut legacy = create_state(&aircraft, &env, &condition, 0.0)?;
        legacy.velocity = [0.0; 3];
        legacy.wheels = [0.0; 3];
        let state = State {
            position_ecef: legacy.position,
            attitude: legacy.attitude,
            velocity: [0.0; DOFS],
            wheel_angle: [0.0; 3],
            caster_angle: 0.0,
            linkage_angle: 0.0,
            modes: Modes::default(),
        };
        Ok(Self { aircraft, smooth, profile: profile::ground_profile(), env, terrain, legacy, state })
    }

    fn policy(&self) -> Policy {
        Policy {
            tyre_recapture_mps: self.profile.tire_recapture_speed_mps,
            brake_recapture_rad_s: self.profile.brake_recapture_speed_rad_s,
            brake_static_multiplier: self.profile.brake_static_multiplier,
        }
    }

    /// The legacy state at `s`'s pose and motion, its body rate inertial.
    fn probe(&self, s: &State) -> SimulationState {
        let relative = [s.velocity[3], s.velocity[4], s.velocity[5]];
        SimulationState {
            position: s.position_ecef,
            velocity: [s.velocity[0], s.velocity[1], s.velocity[2]],
            attitude: s.attitude,
            omega: add(relative, unrotate(s.attitude, EARTH_RATE)),
            wheels: [s.velocity[6], s.velocity[7], s.velocity[8]],
            ..self.legacy.clone()
        }
    }

    fn prepare<'a>(&'a self, s: &State, controls: &Controls) -> Result<Prepared<'a>, SimError> {
        let gear: &[GearDefinition; 3] =
            self.aircraft.gear.as_slice().try_into().map_err(|_| SimError::InvalidInput("taxi gear"))?;
        let steering = self.profile.steering.as_ref().ok_or(SimError::InvalidInput("taxi steering"))?;
        let body = mass_properties(&self.aircraft, self.legacy.fuel);
        let mut materials = [None; 3];
        let (assembly, mass) = Assembly::from_gear(
            s.attitude,
            &body,
            &self.aircraft.gear,
            Some(steering),
            s.caster_angle,
            |g, centre| {
                let index =
                    gear.iter().position(|x| x.id == g.id).ok_or(SimError::InvalidInput("taxi gear"))?;
                let centre_ecef = add(s.position_ecef, rotate(s.attitude, centre));
                let at = from_ecef(centre_ecef);
                let sample = self.terrain.sample(at.lat, at.lon);
                let up_ecef = unit(sample.normal);
                let ground = to_ecef(at.lat, at.lon, sample.height_ellipsoid);
                let centre_height_m = dot(up_ecef, sub(centre_ecef, ground));
                if centre_height_m - g.radius > CONTACT_BAND_M {
                    return Ok(None);
                }
                materials[index] = Some(material::resolve(&sample, None, &self.profile)?);
                Ok(Some(Surface { up_ecef, centre_height_m }))
            },
        )?;
        let rolling = materials.map(|m| m.map_or(0.0, |m| m.rolling_resistance));
        let held = support(s, &assembly, &mass, gear, rolling, self.profile.rolling_reference_speed_mps)?;
        let forces = evaluate_forces_faded_downwash(&self.probe(s), controls, &self.env, &self.smooth)?;
        let at = from_ecef(s.position_ecef);
        let gravity = scale(ned_basis(at.lat, at.lon)[2], normal_gravity(at.lat, at.altitude));
        let loads = Loads {
            force_ecef: add(rotate(s.attitude, forces.force), held.loads.force_ecef),
            gravity_ecef: gravity,
            moment_body: add(forces.moment, held.loads.moment_body),
            wheel_torque_nm: held.loads.wheel_torque_nm,
            caster_torque_nm: 0.0,
        };
        let nose = assembly.caster().map(|c| c.wheel);
        let predicted_velocity = predict(s, &mass, nose, &loads, EARTH_RATE, H)?;
        let brakes = [0.0, controls.brake_left, controls.brake_right];
        let limits = std::array::from_fn(|i| {
            let (static_mu, kinetic_mu) =
                materials[i].map_or((0.0, 0.0), |m| (m.static_friction, m.kinetic_friction));
            WheelLimit {
                normal_impulse_ns: held.normal_n[i] * H,
                static_mu,
                kinetic_mu,
                brake_impulse_ns: brakes[i].clamp(0.0, 1.0) * gear[i].brake_torque * H / gear[i].radius,
            }
        });
        Ok(Prepared {
            assembly,
            mass,
            predicted_velocity,
            limits,
            caster: Some((steering.caster_limit_rad, steering.trail_m)),
            linkage: Some(Linkage { definition: steering, pedal: controls.rudder.clamp(-1.0, 1.0) }),
        })
    }

    /// One 1/120 s tick: four contact substeps, then the engine, fuel and surfaces advanced
    /// from the legacy derivatives at the new pose. Each substep's diagnostics come with the
    /// limits its impulses were bound by.
    pub fn tick(&mut self, controls: &Controls) -> Result<[(Diagnostics, [WheelLimit; 3]); 4], Failure> {
        let none =
            WheelLimit { normal_impulse_ns: 0.0, static_mu: 0.0, kinetic_mu: 0.0, brake_impulse_ns: 0.0 };
        let limits = std::cell::Cell::new([[none; 3]; 4]);
        let substep = std::cell::Cell::new(0);
        let (next, diagnostics) = tick(&self.state, self.legacy.time, self.policy(), |_, s| {
            let prepared = self.prepare(s, controls)?;
            let mut all = limits.get();
            all[substep.get()] = prepared.limits;
            limits.set(all);
            substep.set(substep.get() + 1);
            Ok(prepared)
        })?;
        self.state = next;
        let probe = self.probe(&self.state);
        let rates = crate::dynamics::derivatives(&probe, controls, &self.env, &self.smooth)?;
        self.legacy = SimulationState {
            time: self.legacy.time + PHYSICS_DT,
            fuel: (probe.fuel + PHYSICS_DT * rates[13]).max(0.0),
            rpm: (probe.rpm + PHYSICS_DT * rates[14]).max(0.0),
            surfaces: std::array::from_fn(|i| probe.surfaces[i] + PHYSICS_DT * rates[15 + i]),
            ..probe
        };
        let limits = limits.get();
        Ok(std::array::from_fn(|k| (diagnostics[k], limits[k])))
    }

    /// The CG's speed over the ground, m/s.
    pub fn ground_speed(&self) -> f64 {
        vfs_core::math::hypot(&[self.state.velocity[0], self.state.velocity[1], self.state.velocity[2]])
    }

    /// The plane's unit normal, ECEF.
    pub fn up(&self) -> Vec3 {
        unit(self.terrain.sample(self.terrain.latitude, self.terrain.longitude).normal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;
    use vfs_core::{math::hypot, types::neutral_controls};

    /// The systems-less trainer has no idle stop: with the throttle closed its engine makes no
    /// torque and stops. A tenth of full throttle idles it at about 690 rpm.
    const IDLE: f64 = 0.1;
    /// About 1 810 rpm, a run-up.
    const RUN_UP: f64 = 0.6;
    /// 2 344 rpm and about 1 690 N of thrust, as the M7 design's static audit has it.
    const FULL: f64 = 1.0;

    /// Full brakes throughout, from rest: 5 s at idle, the throttle run up to `throttle` over 5 s
    /// and that transient left 5 s to settle. Returns the aircraft and the controls.
    fn run_up(heading: f64, fuel: f64, grade: [f64; 2], throttle: f64) -> (Taxi, Controls) {
        let mut taxi = Taxi::new(heading, fuel, grade).unwrap();
        let mut controls = neutral_controls();
        controls.brake_left = 1.0;
        controls.brake_right = 1.0;
        for tick in 0..15 * 120 {
            let ramp = ((tick as f64 / 120.0 - 5.0) / 5.0).clamp(0.0, 1.0);
            controls.throttle = IDLE + (throttle - IDLE) * ramp;
            taxi.tick(&controls).unwrap();
        }
        (taxi, controls)
    }

    /// The largest share of its declared limit any impulse took in a tick: each tyre's against
    /// its static disc, each brake's against its static capacity.
    fn share(substeps: &[(Diagnostics, [WheelLimit; 3]); 4], multiplier: f64) -> f64 {
        let mut worst = 0.0f64;
        for (d, limits) in substeps {
            for (i, l) in limits.iter().enumerate() {
                let tyre = hypot(&d.impulses[3 * i..3 * i + 2]);
                let brake = d.impulses[3 * i + 2].abs();
                for (impulse, limit) in
                    [(tyre, l.normal_impulse_ns * l.static_mu), (brake, l.brake_impulse_ns * multiplier)]
                {
                    worst = worst.max(if limit > 0.0 {
                        impulse / limit
                    } else if impulse == 0.0 {
                        0.0
                    } else {
                        f64::INFINITY
                    });
                }
            }
        }
        worst
    }

    /// After `run_up`, 60 s more on the brakes. Every substep must solve inside the residual gate
    /// with the mains' tyres and brakes stuck and each impulse inside its limit; the CG may
    /// drift no more than 0.02 m across the plane nor move faster than 0.001 m/s.
    fn holds(heading: f64, fuel: f64, grade: [f64; 2], throttle: f64) {
        let (mut taxi, controls) = run_up(heading, fuel, grade, throttle);
        let up = taxi.up();
        let start = taxi.state.position_ecef;
        let (mut fastest, mut residual, mut worst) = (0.0f64, 0.0f64, 0.0f64);
        for _ in 0..60 * 120 {
            let substeps = taxi.tick(&controls).unwrap();
            let modes = taxi.state.modes;
            assert!(modes.tyre[1] && modes.tyre[2] && modes.brake[1] && modes.brake[2], "{modes:?}");
            residual = substeps.iter().fold(residual, |r, (d, _)| r.max(d.residual_mps));
            worst = worst.max(share(&substeps, taxi.profile.brake_static_multiplier));
            fastest = fastest.max(taxi.ground_speed());
        }
        let moved = sub(taxi.state.position_ecef, start);
        let drift = hypot(&sub(moved, scale(up, dot(moved, up))));
        eprintln!(
            "heading {heading} fuel {fuel} grade {grade:?} throttle {throttle}: {:.0} rpm, drift {drift:.2e} m, \
             fastest {fastest:.2e} m/s, residual {residual:.1e} m/s, impulses within {:.3} of their limits",
            taxi.legacy.rpm, worst
        );
        assert!(drift <= 0.02, "drift {drift} m");
        assert!(fastest <= 0.001, "speed {fastest} m/s");
        assert!(residual <= 1e-6);
        assert!(worst <= 1.0 + 1e-12, "an impulse took {worst} of its limit");
    }

    #[test]
    fn a_braked_trainer_holds_still_at_idle_and_with_no_fuel() {
        holds(0.0, 144.0, [0.0; 2], IDLE);
        // No fuel: the engine winds down and stops.
        holds(2.5, 0.0, [0.0; 2], IDLE);
    }

    #[test]
    fn a_braked_trainer_holds_still_at_run_up_and_full_power() {
        holds(1.2, 72.0, [0.0; 2], RUN_UP);
        holds(4.0, 144.0, [0.0; 2], FULL);
    }

    #[test]
    fn a_braked_trainer_holds_still_on_grades() {
        // Facing up 2% at full power; down 5% at run-up; across 5% and 2% at run-up and idle.
        holds(0.0, 144.0, [0.02, 0.0], FULL);
        holds(PI, 72.0, [0.05, 0.0], RUN_UP);
        holds(0.0, 144.0, [0.0, 0.05], RUN_UP);
        holds(0.5 * PI, 0.0, [0.02, 0.0], IDLE);
    }

    #[test]
    fn full_power_down_a_five_percent_grade_overpowers_the_brakes() {
        // Thrust and the grade together ask about 2 250 N of brakes that hold 2 147 N at most
        // (230 N m each, 1.4 times static, on 0.3 m wheels): the aircraft must roll forwards,
        // its brakes slipping inside their kinetic limit and its tyres rolling, not skidding.
        let (mut taxi, controls) = run_up(PI, 144.0, [0.05, 0.0], FULL);
        let up = taxi.up();
        let forward_body = rotate(taxi.state.attitude, [1.0, 0.0, 0.0]);
        let forward = unit(sub(forward_body, scale(up, dot(forward_body, up))));
        let start = taxi.state.position_ecef;
        for _ in 0..5 * 120 {
            let substeps = taxi.tick(&controls).unwrap();
            let modes = taxi.state.modes;
            assert!(!modes.brake[1] && !modes.brake[2] && modes.tyre[1] && modes.tyre[2], "{modes:?}");
            assert!(share(&substeps, 1.0) <= 1.0 + 1e-12);
        }
        let moved = sub(taxi.state.position_ecef, start);
        let ahead = dot(moved, forward);
        let across = hypot(&sub(sub(moved, scale(forward, ahead)), scale(up, dot(moved, up))));
        eprintln!("rolled {ahead:.2} m ahead, {across:.3} m across, at {:.2} m/s", taxi.ground_speed());
        assert!(ahead > 1.0 && across < 0.05 * ahead, "{ahead} m ahead, {across} m across");
    }
}
