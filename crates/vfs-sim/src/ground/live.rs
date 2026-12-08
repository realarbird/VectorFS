//! M7 adapter step 2 (docs/design/m7-adapter-step2.md): the contact branch of
//! `dynamics::advance_with_autopilot` for the one installation, the adapter prototype's tick
//! (`taxi.rs`, `Taxi::advance_live`, docs/design/m7-adapter-prototype.md) moved onto the world.
//!
//! Admission stays refused in production: [`admitted`] is false outside this crate's unit tests
//! until step 4 lifts the guard. The branch reads only the accepted public state and its ground
//! memory, and returns the next accepted state with its memory, or an error and nothing.
//!
//! The legacy evaluator refuses a state or aircraft carrying a flight model, so the branch runs
//! it, and the airborne step, on a legacy view with both stripped; in contact mode the view's
//! wheels are too small to reach the ground, so none of the legacy contact force enters.
use super::{
    assembly::{Assembly, Surface},
    integrate::{Diagnostics, Failure, Modes, Policy, Prepared, State, WheelLimit, check, substep},
    mass::{DOFS, Mass},
    material,
    predict::{Loads, predict},
    roughness::Chart,
    solver,
    steering::Linkage,
    support::support,
};
use crate::{
    aerodynamics::{evaluate_forces_faded_downwash, mass_properties},
    dynamics::{PHYSICS_DT, advance_with_autopilot, derivatives},
    error::{GroundSolveFailure, SimError},
};
use vfs_core::{
    flight_model::{
        FlightModelState, GroundHandlingDefinition, GroundHandlingState, NoseSteeringState, WheelGroundState,
    },
    geodesy::{EARTH_RATE, from_ecef, ned_basis, normal_gravity, to_ecef},
    math::{Vec3, add, dot, rotate, scale, sub, unit, unrotate},
    types::{AircraftDefinition, Controls, EnvironmentSnapshot, GearDefinition, SimulationState},
};

/// The installation's flight model.
pub(crate) const MODEL_ID: &str = "vectorfs-native-m7-ground-v1";

/// A wheel within this height of its surface (centre over the surface, less its radius) is
/// bound to it: the harness's band, well beyond the struts' travel.
const CONTACT_BAND_M: f64 = 0.5;

#[cfg(test)]
thread_local! {
    static ADMITTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FAULT_AT_SUBSTEP: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Whether the contact branch may run: never in production until adapter step 4; in this
/// crate's unit tests, while an [`Admit`] lives on the test's thread.
pub(crate) fn admitted() -> bool {
    #[cfg(test)]
    {
        ADMITTED.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// Test-only: admits the contact branch on this thread while it lives, and can fail a substep
/// on purpose. Dropping it, a panicking gate included, closes both again.
#[cfg(test)]
pub(crate) struct Admit;

#[cfg(test)]
impl Admit {
    pub fn new() -> Self {
        ADMITTED.with(|a| a.set(true));
        Self
    }

    /// Fails the substep with this index of every contact tick, before its solve.
    pub fn fault_at_substep(&self, index: Option<usize>) {
        FAULT_AT_SUBSTEP.with(|f| f.set(index));
    }
}

#[cfg(test)]
impl Drop for Admit {
    fn drop(&mut self) {
        ADMITTED.with(|a| a.set(false));
        FAULT_AT_SUBSTEP.with(|f| f.set(None));
    }
}

fn fault_at(index: usize) -> Result<(), SimError> {
    #[cfg(test)]
    if FAULT_AT_SUBSTEP.with(std::cell::Cell::get) == Some(index) {
        return Err(SimError::InvalidInput("injected ground fault"));
    }
    let _ = index;
    Ok(())
}

/// The installation's ground definition, when `a` is the installation and `s` carries ground
/// memory; None for every other aircraft and state, which take the legacy path unchanged.
pub(crate) fn installed<'a>(
    a: &'a AircraftDefinition,
    s: &SimulationState,
) -> Option<&'a GroundHandlingDefinition> {
    let model = a.flight_model.as_ref()?;
    s.flight_model.as_ref()?.ground.as_ref()?;
    if model.model_id != MODEL_ID {
        return None;
    }
    model.ground.as_ref()
}

/// The world, the aircraft's two legacy views and its ground definition, for one tick.
struct Tick<'a> {
    env: &'a EnvironmentSnapshot,
    /// The aircraft without its flight model, for the legacy evaluator and M3's systems.
    aircraft: AircraftDefinition,
    /// The same, its wheels too small to reach the ground: the legacy evaluator's aerodynamics
    /// and propulsion without its contact.
    smooth: AircraftDefinition,
    profile: &'a GroundHandlingDefinition,
    gear: [GearDefinition; 3],
}

/// One accepted 1/120 s tick of the installation from `s`, an accepted state with its ground
/// memory: the legacy contact-mode decision; out of it the legacy airborne step on the legacy
/// view, every mode bit cleared and the chart dropped; in it the chart chosen if none is held,
/// four 1/480 s contact substeps with M3's systems after each, and the crash check. A failed
/// substep fails the tick, and the caller keeps `s`.
pub(crate) fn advance(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
    dt: f64,
    autopilot: bool,
) -> Result<SimulationState, SimError> {
    advance_observed(s, c, env, a, profile, dt, autopilot).map(|(next, _)| next)
}

/// Each contact substep's solver diagnostics, with the limits its impulses were bound by.
pub(super) type Substeps = Vec<(Diagnostics, [WheelLimit; 3])>;

/// [`advance`], with each contact substep's diagnostics, for the gates.
pub(super) fn advance_observed(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
    dt: f64,
    autopilot: bool,
) -> Result<(SimulationState, Substeps), SimError> {
    if dt.to_bits() != PHYSICS_DT.to_bits() {
        return Err(SimError::InvalidTimestep);
    }
    let memory = s
        .flight_model
        .as_ref()
        .and_then(|f| f.ground.clone())
        .ok_or(SimError::InvalidInput("ground memory"))?;
    let aircraft = AircraftDefinition { flight_model: None, ..a.clone() };
    let mut smooth = aircraft.clone();
    for gear in &mut smooth.gear {
        gear.radius = 1e-9;
    }
    let gear: [GearDefinition; 3] =
        aircraft.gear.clone().try_into().map_err(|_| SimError::InvalidInput("ground gear"))?;
    let tick = Tick { env, aircraft, smooth, profile, gear };
    let public = SimulationState { flight_model: None, ..s.clone() };
    // Refuses memory that doesn't match the aircraft, or a chart off the lattice, before any
    // physics.
    rebuild(&tick, &public, &memory)?;
    crate::systems::checked_pair(&public, c, &tick.aircraft)?;
    // dynamics::advance_with_autopilot's decision, unchanged.
    let geo = from_ecef(public.position);
    let agl = geo.altitude - env.terrain.sample(geo.lat, geo.lon).height_ellipsoid;
    let contact_mode = if public.contact_mode { agl < 3.0 } else { agl < 2.0 };
    let (next, memory, substeps) = if contact_mode {
        contact(&tick, public, memory, c, autopilot)?
    } else {
        let next = advance_with_autopilot(&public, c, env, &tick.aircraft, dt, autopilot)?;
        let mut memory = memory;
        for wheel in &mut memory.wheels {
            (wheel.tire_sticking, wheel.brake_holding) = (false, false);
        }
        memory.roughness_chart = None;
        (next, memory, Vec::new())
    };
    let flight_model = FlightModelState { ground: Some(memory) };
    Ok((SimulationState { flight_model: Some(flight_model), ..next }, substeps))
}

/// The tick in contact mode, from the legacy view of the accepted state and its memory.
fn contact(
    tick: &Tick,
    public: SimulationState,
    mut memory: GroundHandlingState,
    c: &Controls,
    autopilot: bool,
) -> Result<(SimulationState, GroundHandlingState, Substeps), SimError> {
    if memory.roughness_chart.is_none() {
        let at = from_ecef(public.position);
        memory.roughness_chart = Some(Chart::nearest(at.lat, at.lon)?.node);
    }
    let mut legacy = SimulationState { contact_mode: true, ..public };
    let mut state = rebuild(tick, &legacy, &memory)?;
    let policy = policy(tick.profile);
    check(&state, policy).map_err(|f| failed(0, f))?;
    let h = PHYSICS_DT / 4.0;
    let mut substeps = Vec::with_capacity(4);
    for i in 0..4 {
        crate::systems::prepare(&mut legacy, c, &tick.aircraft, h, autopilot);
        fault_at(i)?;
        let prepared = prepare(tick, &legacy, &state, c, h)?;
        let limits = prepared.limits;
        let (next, diagnostics) = substep(&state, policy, h, prepared).map_err(|f| failed(i, f))?;
        substeps.push((diagnostics, limits));
        state = next;
        // The engine, fuel and surfaces over the substep, from the legacy rates at the new
        // pose; then M3's systems, as after each of the legacy evaluator's substeps.
        let base = legacy.clone();
        let mut out = probe(&legacy, &state);
        let rates = derivatives(&out, c, tick.env, &tick.smooth)?;
        out.time = base.time + h;
        out.fuel = base.fuel + h * rates[13];
        out.rpm = base.rpm + h * rates[14];
        out.surfaces = std::array::from_fn(|k| base.surfaces[k] + h * rates[15 + k]);
        crate::systems::allocate(&base, &mut out, c, &tick.aircraft)?;
        out.fuel = out.fuel.max(0.0);
        out.rpm = out.rpm.max(0.0);
        crate::systems::finish(&base, &mut out, c, tick.env, &tick.aircraft, h, autopilot)?;
        legacy = out;
        let here = from_ecef(legacy.position);
        if here.altitude - tick.env.terrain.sample(here.lat, here.lon).height_ellipsoid < 0.4 {
            legacy.crashed = true;
            break;
        }
    }
    let memory = memory_of(tick, &state, memory.roughness_chart)?;
    Ok((legacy, memory, substeps))
}

/// A failed substep as the typed error.
fn failed(substep: usize, failure: Failure) -> SimError {
    match failure {
        Failure::Model(error) => error,
        Failure::Contact(contact) => SimError::GroundSolve {
            substep,
            reason: match contact {
                solver::Failure::NotConverged { residual_mps } => {
                    GroundSolveFailure::NotConverged { residual_mps }
                }
                solver::Failure::PositiveWork { work_j } => GroundSolveFailure::PositiveWork { work_j },
                solver::Failure::SingularBlock => GroundSolveFailure::SingularBlock,
                solver::Failure::InvalidInput => GroundSolveFailure::InvalidInput,
            },
        },
    }
}

fn policy(profile: &GroundHandlingDefinition) -> Policy {
    Policy {
        tyre_recapture_mps: profile.tire_recapture_speed_mps,
        brake_recapture_rad_s: profile.brake_recapture_speed_rad_s,
        brake_static_multiplier: profile.brake_static_multiplier,
    }
}

/// The integrator's state from the public state and the ground memory alone, its wheels'
/// rotation angles zero (nothing reads them). Refuses memory that doesn't match the aircraft's
/// gear and steering, and a chart that isn't its own nearest node.
fn rebuild(tick: &Tick, public: &SimulationState, memory: &GroundHandlingState) -> Result<State, SimError> {
    let steering = tick.profile.steering.as_ref().ok_or(SimError::InvalidInput("ground steering"))?;
    let held = memory.steering.as_ref().ok_or(SimError::InvalidInput("ground steering memory"))?;
    if memory.wheels.len() != tick.gear.len()
        || memory.wheels.iter().zip(&tick.gear).any(|(w, g)| w.gear_id != g.id)
        || held.gear_id != steering.gear_id
        || ![held.linkage_angle_rad, held.caster_angle_rad, held.caster_rate_rad_s]
            .iter()
            .all(|v| v.is_finite())
    {
        return Err(SimError::InvalidInput("ground memory"));
    }
    if let Some(node) = memory.roughness_chart {
        let canonical =
            Chart::nearest(node[0], node[1]).map_err(|_| SimError::InvalidInput("ground chart"))?;
        if canonical.node.map(f64::to_bits) != node.map(f64::to_bits) {
            return Err(SimError::InvalidInput("ground chart"));
        }
    }
    let relative = sub(public.omega, unrotate(public.attitude, EARTH_RATE));
    let mut velocity = [0.0; DOFS];
    velocity[..3].copy_from_slice(&public.velocity);
    velocity[3..6].copy_from_slice(&relative);
    velocity[6..9].copy_from_slice(&public.wheels);
    velocity[9] = held.caster_rate_rad_s;
    Ok(State {
        position_ecef: public.position,
        attitude: public.attitude,
        velocity,
        wheel_angle: [0.0; 3],
        caster_angle: held.caster_angle_rad,
        linkage_angle: held.linkage_angle_rad,
        modes: Modes {
            tyre: std::array::from_fn(|i| memory.wheels[i].tire_sticking),
            brake: std::array::from_fn(|i| memory.wheels[i].brake_holding),
        },
    })
}

/// The ground memory `s` holds, in the gear's order, with `chart`.
fn memory_of(tick: &Tick, s: &State, chart: Option<[f64; 2]>) -> Result<GroundHandlingState, SimError> {
    let steering = tick.profile.steering.as_ref().ok_or(SimError::InvalidInput("ground steering"))?;
    Ok(GroundHandlingState {
        wheels: tick
            .gear
            .iter()
            .enumerate()
            .map(|(i, g)| WheelGroundState {
                gear_id: g.id.clone(),
                tire_sticking: s.modes.tyre[i],
                brake_holding: s.modes.brake[i],
            })
            .collect(),
        steering: Some(NoseSteeringState {
            gear_id: steering.gear_id.clone(),
            linkage_angle_rad: s.linkage_angle,
            caster_angle_rad: s.caster_angle,
            caster_rate_rad_s: s.velocity[9],
        }),
        roughness_chart: chart,
    })
}

/// The legacy view at `s`'s pose and motion, its body rate inertial.
fn probe(legacy: &SimulationState, s: &State) -> SimulationState {
    let relative = [s.velocity[3], s.velocity[4], s.velocity[5]];
    SimulationState {
        position: s.position_ecef,
        velocity: [s.velocity[0], s.velocity[1], s.velocity[2]],
        attitude: s.attitude,
        omega: add(relative, unrotate(s.attitude, EARTH_RATE)),
        wheels: [s.velocity[6], s.velocity[7], s.velocity[8]],
        ..legacy.clone()
    }
}

/// Each wheel's brake command, the nose's none: the pedals', and with M3's parking brake set,
/// at least 1 on the mains, as the legacy evaluator takes it.
fn brakes(tick: &Tick, controls: &Controls) -> [f64; 3] {
    let parked =
        tick.aircraft.systems.as_ref().is_some_and(|d| crate::systems::resolve(controls, d).parking_brake);
    let main = |pedal: f64| if parked { pedal.max(1.0) } else { pedal };
    [0.0, main(controls.brake_left), main(controls.brake_right)]
}

/// A wheel's material, as much of it as the tick uses.
#[derive(Clone, Copy)]
struct Friction {
    static_friction: f64,
    kinetic_friction: f64,
    rolling_resistance: f64,
}

/// The surfaces under the wheels at `s`'s pose: the tyres' rows and mass, and each wheel's
/// material from the world. Smooth ground: the struts stand on the canonical surface, as the
/// tyres' rows do (roughness waits on the edge question, m7-adapter-step2.md).
fn bind(
    tick: &Tick,
    legacy: &SimulationState,
    s: &State,
) -> Result<(Assembly, Mass, [Option<Friction>; 3]), SimError> {
    let steering = tick.profile.steering.as_ref().ok_or(SimError::InvalidInput("ground steering"))?;
    let body = mass_properties(&tick.aircraft, legacy.fuel);
    let mut materials = [None; 3];
    let terrain = &tick.env.terrain;
    let (assembly, mass) = Assembly::from_gear(
        s.attitude,
        &body,
        &tick.aircraft.gear,
        Some(steering),
        s.caster_angle,
        |g, centre| {
            let index =
                tick.gear.iter().position(|x| x.id == g.id).ok_or(SimError::InvalidInput("ground gear"))?;
            let centre_ecef = add(s.position_ecef, rotate(s.attitude, centre));
            let at = from_ecef(centre_ecef);
            let sample = terrain.sample(at.lat, at.lon);
            let up_ecef = unit(sample.normal);
            let plane = to_ecef(at.lat, at.lon, sample.height_ellipsoid);
            let centre_height_m = dot(up_ecef, sub(centre_ecef, plane));
            if centre_height_m - g.radius > CONTACT_BAND_M {
                return Ok(None);
            }
            let detail = terrain.contact_material(at.lat, at.lon);
            let resolved = material::resolve(&sample, detail.as_ref(), tick.profile)?;
            materials[index] = Some(Friction {
                static_friction: resolved.static_friction,
                kinetic_friction: resolved.kinetic_friction,
                rolling_resistance: resolved.rolling_resistance,
            });
            Ok(Some(Surface { up_ecef, centre_height_m }))
        },
    )?;
    Ok((assembly, mass, materials))
}

fn prepare<'a>(
    tick: &'a Tick,
    legacy: &SimulationState,
    s: &State,
    controls: &Controls,
    h: f64,
) -> Result<Prepared<'a>, SimError> {
    let steering = tick.profile.steering.as_ref().ok_or(SimError::InvalidInput("ground steering"))?;
    let (assembly, mass, materials) = bind(tick, legacy, s)?;
    let rolling = materials.map(|m| m.map_or(0.0, |m| m.rolling_resistance));
    let held = support(s, &assembly, &mass, &tick.gear, rolling, tick.profile.rolling_reference_speed_mps)?;
    let forces = evaluate_forces_faded_downwash(&probe(legacy, s), controls, tick.env, &tick.smooth)?;
    let at = from_ecef(s.position_ecef);
    let gravity = scale(ned_basis(at.lat, at.lon)[2], normal_gravity(at.lat, at.altitude));
    let applied: Vec3 = add(rotate(s.attitude, forces.force), held.loads.force_ecef);
    let loads = Loads {
        force_ecef: applied,
        gravity_ecef: gravity,
        moment_body: add(forces.moment, held.loads.moment_body),
        wheel_torque_nm: held.loads.wheel_torque_nm,
        caster_torque_nm: 0.0,
    };
    let nose = assembly.caster().map(|c| c.wheel);
    let predicted_velocity = predict(s, &mass, nose, &loads, EARTH_RATE, h)?;
    let brakes = brakes(tick, controls);
    let limits = std::array::from_fn(|i| {
        let (static_mu, kinetic_mu) =
            materials[i].map_or((0.0, 0.0), |m| (m.static_friction, m.kinetic_friction));
        WheelLimit {
            normal_impulse_ns: held.normal_n[i] * h,
            static_mu,
            kinetic_mu,
            brake_impulse_ns: brakes[i].clamp(0.0, 1.0) * tick.gear[i].brake_torque * h / tick.gear[i].radius,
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
