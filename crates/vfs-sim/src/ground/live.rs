//! M7 adapter step 2 (docs/design/m7-adapter-step2.md): the contact branch of
//! `dynamics::advance_with_autopilot` for the one installation, the adapter prototype's tick
//! (`taxi.rs`, `Taxi::advance_live`, docs/design/m7-adapter-prototype.md) moved onto the world.
//!
//! Admission is by identity (adapter step 4, docs/design/m7-adapter-step4.md): exactly the
//! aircraft [`checked_installation`] accepts, from a state whose memory [`checked_memory`]
//! accepts, with no other switch. The branch reads only the accepted public state and its ground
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
    roughness::{Chart, Envelope, Field, blend},
    solver,
    steering::Linkage,
    support::support,
};
use crate::{
    aerodynamics::{evaluate_forces_faded_downwash, evaluate_forces_for_strips, mass_properties},
    dynamics::{PHYSICS_DT, advance_legacy_view, copy_without_flight_model, derivatives, derivatives_from},
    error::{GroundSolveFailure, SimError},
    strips::live::{self as strips_live, Air, Fault, Strips},
};
use vfs_core::{
    flight_model::{
        BrakeMode, ContactMaterialEdge, FlightModelDefinition, FlightModelState, GroundHandlingDefinition,
        GroundHandlingFrame, GroundHandlingState, GroundMaterial, NoseSteeringState, WheelContactFrame,
        WheelGroundState,
    },
    geodesy::{EARTH_RATE, Geodetic, from_ecef, ned_basis, normal_gravity, to_ecef},
    math::{Vec3, add, dot, rotate, scale, sub, unit, unrotate},
    types::{
        AircraftDefinition, Controls, EnvironmentSnapshot, GearDefinition, SensorFrame, SimulationState,
    },
};

/// The installation's flight model.
pub(crate) const MODEL_ID: &str = "vectorfs-native-m7-ground-v1";

/// A wheel within this height of its surface (centre over the surface, less its radius) is
/// bound to it: the harness's band, well beyond the struts' travel.
const CONTACT_BAND_M: f64 = 0.5;

/// The roughness field's seed, XORed with the environment's `turbulence_seed`: the bumps
/// gates' seed, "M7_bumps" in ASCII (m7-adapter-step2.md, step 2b).
const BUMPS_SEED: u64 = 0x4d375f62756d7073;

/// The roughness amplitude's blend across a change of material, m (m7-roughness-field.md).
const EDGE_BLEND_M: f64 = 16.0;

/// How far from a change of material a sampler answers it, m: half the blend's width.
const EDGE_REACH_M: f64 = 0.5 * EDGE_BLEND_M;

#[cfg(test)]
thread_local! {
    static FAULT_AT_SUBSTEP: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static CONTACT_SUBSTEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(4) };
}

fn contact_substeps() -> usize {
    #[cfg(test)]
    {
        CONTACT_SUBSTEPS.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        4
    }
}

/// Test-only: a fault guard and nothing else (adapter step 4 removed the admission it once
/// carried): while it lives it can fail a substep on purpose. Dropping it, a panicking gate
/// included, clears the fault.
#[cfg(test)]
pub(crate) struct Admit;

#[cfg(test)]
impl Admit {
    pub fn new() -> Self {
        Self
    }

    /// Fails the substep with this index of every contact tick before its solve, as a failed
    /// solve (`SimError::GroundSolve`, its reason `InvalidInput`).
    pub fn fault_at_substep(&self, index: Option<usize>) {
        FAULT_AT_SUBSTEP.with(|f| f.set(index));
    }

    /// Overrides the number of contact substeps per 120 Hz tick (default 4) for Gate 4 tests.
    pub fn set_contact_substeps(&self, n: usize) {
        assert!(n >= 1);
        CONTACT_SUBSTEPS.with(|c| c.set(n));
    }
}

#[cfg(test)]
impl Drop for Admit {
    fn drop(&mut self) {
        FAULT_AT_SUBSTEP.with(|f| f.set(None));
        CONTACT_SUBSTEPS.with(|c| c.set(4));
    }
}

fn fault_at(index: usize) -> Result<(), SimError> {
    #[cfg(test)]
    if FAULT_AT_SUBSTEP.with(std::cell::Cell::get) == Some(index) {
        return Err(SimError::GroundSolve { substep: index, reason: GroundSolveFailure::InvalidInput });
    }
    let _ = index;
    Ok(())
}

/// The installation's ground definition, when `a` is the installation (as
/// [`checked_installation`] admits it) and `s` carries ground memory, and strip memory only with a
/// strip group a test admits; None for every other aircraft and state, which take the legacy path,
/// where a flight model is refused.
pub(crate) fn installed<'a>(
    a: &'a AircraftDefinition,
    s: &SimulationState,
) -> Option<&'a GroundHandlingDefinition> {
    let fm = s.flight_model.as_ref()?;
    fm.ground.as_ref()?;
    strips_live::checked_memory(a, s).ok()?;
    let expect_wind = a.flight_model.as_ref()?.wind.is_some();
    if fm.wind.is_some() != expect_wind {
        return None;
    }
    if expect_wind {
        crate::wind::field::checked_wind_memory(s).ok()?;
    }
    checked_installation(a).ok()
}

/// The installation's initial ground memory (adapter step 4, item 3): the harness's parked
/// start (`Modes::default()`), from which every gate ran. One wheel entry for each gear in the
/// gear's order and IDs, the tyres not sticking and the brakes not holding; the caster and the
/// linkage centred and at rest; and no chart, which is chosen when contact mode begins.
pub(crate) fn parked_memory(
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
) -> Result<GroundHandlingState, SimError> {
    let steering = profile.steering.as_ref().ok_or(SimError::InvalidInput("ground steering"))?;
    Ok(GroundHandlingState {
        wheels: a
            .gear
            .iter()
            .map(|g| WheelGroundState { gear_id: g.id.clone(), tire_sticking: false, brake_holding: false })
            .collect(),
        steering: Some(NoseSteeringState {
            gear_id: steering.gear_id.clone(),
            linkage_angle_rad: 0.0,
            caster_angle_rad: 0.0,
            caster_rate_rad_s: 0.0,
        }),
        roughness_chart: None,
    })
}

/// The one model ID that `model`'s groups may carry with the ground group. The strips' IDs exist only
/// where a test admits the group: elsewhere the ID expected is the one without it, and the group is
/// what's refused.
pub(crate) fn model_id_of(model: &FlightModelDefinition) -> &'static str {
    match (model.wind.is_some(), model.strips.is_some() && strips_live::admitted()) {
        (false, false) => MODEL_ID,
        (true, false) => crate::wind::field::GROUND_WIND_MODEL_ID,
        (false, true) => strips_live::GROUND_MODEL_ID,
        (true, true) => strips_live::GROUND_WIND_MODEL_ID,
    }
}

/// Every material the profile must define, once each.
const MATERIALS: [GroundMaterial; 5] = [
    GroundMaterial::Asphalt,
    GroundMaterial::Concrete,
    GroundMaterial::Grass,
    GroundMaterial::Dirt,
    GroundMaterial::Water,
];

/// The installation's ground definition, refused unless `a` is exactly what this model admits
/// (m7-adapter-step3.md, item 1; m7-live-adapter.md, section 1): schema version 1, this model
/// at revision 1, M3 systems, three gears with distinct IDs, and a ground group within every
/// bound the contact code enforces as it runs: one entry for each material, each material's
/// coefficients and roughness (`material::checked_surface`), an override wherever the material
/// can't come from the canonical sample, one roughness band, the policy's speeds and
/// multiplier, and a steering group naming a steering gear, with its caster, linkage and
/// inertia as the assembly and the linkage require them. A strip group is refused unless a test
/// admits it (m7-strip-step1.md, item 2; m7-strip-step5.md, item 1).
pub(crate) fn checked_installation(a: &AircraftDefinition) -> Result<&GroundHandlingDefinition, SimError> {
    let refused = |what| Err(SimError::InvalidInput(what));
    let Some(model) = a.flight_model.as_ref() else {
        return refused("ground installation");
    };
    let Some(profile) = model.ground.as_ref() else {
        return refused("ground installation");
    };
    strips_live::checked_group(a, model)?;
    if model.schema_version != vfs_core::flight_model::FLIGHT_MODEL_SCHEMA_VERSION
        || model.model_id != model_id_of(model)
        || model.revision != 1
        || a.systems.is_none()
        || a.gear.len() != 3
        || a.gear.iter().enumerate().any(|(i, g)| g.id.is_empty() || a.gear[..i].iter().any(|e| e.id == g.id))
    {
        return refused("ground installation");
    }
    if let Some(wind) = model.wind.as_ref() {
        crate::wind::field::checked_wind_definition(wind)?;
    }
    if profile.surfaces.len() != MATERIALS.len()
        || MATERIALS.iter().any(|m| profile.surfaces.iter().filter(|s| s.material == *m).count() != 1)
    {
        return refused("ground material profiles");
    }
    for surface in &profile.surfaces {
        let canonical = matches!(
            surface.material,
            GroundMaterial::Asphalt | GroundMaterial::Grass | GroundMaterial::Water
        );
        if !canonical && surface.static_friction_override.is_none() {
            return refused("ground material profiles");
        }
        material::checked_surface(surface, surface.static_friction_override.unwrap_or(0.0))?;
    }
    let mut bands = profile.surfaces.iter().filter_map(|s| s.roughness);
    if let Some(first) = bands.next()
        && bands.any(|r| {
            r.minimum_wavelength_m.to_bits() != first.minimum_wavelength_m.to_bits()
                || r.maximum_wavelength_m.to_bits() != first.maximum_wavelength_m.to_bits()
        })
    {
        return refused("ground roughness bands");
    }
    // The tick's field is built from the roughest material's definition (`field`), and with the
    // bands equal every material's waves are the same: so each material's caps hold for its own
    // RMS exactly when its own definition passes the field's checks, which don't depend on the
    // seed. Refused here rather than at every step.
    for r in profile.surfaces.iter().filter_map(|s| s.roughness) {
        Field::new(0, r)?;
    }
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let at_least = |v: f64, floor: f64| v.is_finite() && v >= floor;
    if !at_least(profile.tire_recapture_speed_mps, 0.0)
        || !at_least(profile.brake_recapture_speed_rad_s, 0.0)
        || !at_least(profile.brake_static_multiplier, 1.0)
        || !positive(profile.slip_ratio_reference_speed_mps)
        || !positive(profile.rolling_reference_speed_mps)
    {
        return refused("ground policy");
    }
    let Some(d) = profile.steering.as_ref() else {
        return refused("ground steering");
    };
    let Some(wheel) = a.gear.iter().find(|g| g.id == d.gear_id && g.steering) else {
        return refused("ground steering gear binding");
    };
    if !positive(d.trail_m)
        || !positive(d.caster_limit_rad)
        || !positive(d.linkage_limit_rad)
        || d.linkage_limit_rad > d.caster_limit_rad
        || !positive(d.linkage_rate_rad_s)
        || !positive(d.linkage_stiffness_nm_per_rad)
        || !at_least(d.damping_nm_s_per_rad, 0.0)
        || !positive(d.linkage_torque_limit_nm)
        || !at_least(d.inertia_kg_m2, 0.5 * wheel.wheel_inertia)
    {
        return refused("ground steering");
    }
    Ok(profile)
}

/// `s`'s ground memory against the installation's `profile`: one entry for each gear in the
/// gear's order and IDs, steering memory for the steering gear, its numbers finite, the caster
/// within its stops and the linkage within its travel (as the assembly and the linkage refuse
/// them), and a chart only in contact mode, and then its own nearest node. Strip memory is
/// refused but with the strip group a test admits (m7-strip-step5.md, item 1).
pub(crate) fn checked_memory(
    s: &SimulationState,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
) -> Result<(), SimError> {
    let refused = Err(SimError::InvalidInput("ground memory"));
    let Some(fm) = s.flight_model.as_ref() else {
        return refused;
    };
    strips_live::checked_memory(a, s)?;
    let expect_wind = a.flight_model.as_ref().is_some_and(|m| m.wind.is_some());
    if fm.wind.is_some() != expect_wind {
        return refused;
    }
    if expect_wind {
        crate::wind::field::checked_wind_memory(s)?;
    }
    let Some(memory) = fm.ground.as_ref() else {
        return refused;
    };
    let (Some(d), Some(held)) = (profile.steering.as_ref(), memory.steering.as_ref()) else {
        return refused;
    };
    if memory.wheels.len() != a.gear.len()
        || memory.wheels.iter().zip(&a.gear).any(|(w, g)| w.gear_id != g.id)
        || held.gear_id != d.gear_id
        || ![held.linkage_angle_rad, held.caster_angle_rad, held.caster_rate_rad_s]
            .iter()
            .all(|v| v.is_finite())
        || held.caster_angle_rad.abs() > d.caster_limit_rad + 1e-12
        || held.linkage_angle_rad.abs() > d.linkage_limit_rad
    {
        return refused;
    }
    if let Some(node) = memory.roughness_chart {
        let canonical =
            Chart::nearest(node[0], node[1]).map_err(|_| SimError::InvalidInput("ground chart"))?;
        if !s.contact_mode || canonical.node.map(f64::to_bits) != node.map(f64::to_bits) {
            return Err(SimError::InvalidInput("ground chart"));
        }
    }
    Ok(())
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
    /// The roughness field, None when no material of the profile is rough.
    field: Option<Field>,
}

/// Clone `a` with `flight_model: None` without cloning `a.flight_model` (so wind definitions
/// never allocate on contact ticks).
fn clone_aircraft_without_flight_model(a: &AircraftDefinition) -> AircraftDefinition {
    AircraftDefinition {
        id: a.id.clone(),
        name: a.name.clone(),
        version: a.version,
        empty_mass: a.empty_mass,
        payload_mass: a.payload_mass,
        fuel_capacity: a.fuel_capacity,
        fuel_position: a.fuel_position,
        empty_inertia: a.empty_inertia,
        wing_area: a.wing_area,
        wing_span: a.wing_span,
        chord: a.chord,
        power: a.power,
        engine_loss: a.engine_loss,
        prop_diameter: a.prop_diameter,
        prop_inertia: a.prop_inertia,
        surfaces: a.surfaces.clone(),
        gear: a.gear.clone(),
        v_speeds: a.v_speeds,
        limits: a.limits,
        provenance: a.provenance.clone(),
        systems: a.systems.clone(),
        flight_model: None,
    }
}

/// Validate ground memory shape and chart against `a` and `profile` without building `Tick`.
fn checked_rebuild_memory(
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
    memory: &GroundHandlingState,
) -> Result<(), SimError> {
    let steering = profile.steering.as_ref().ok_or(SimError::InvalidInput("ground steering"))?;
    let held = memory.steering.as_ref().ok_or(SimError::InvalidInput("ground steering memory"))?;
    if a.gear.len() != 3 {
        return Err(SimError::InvalidInput("ground gear"));
    }
    if memory.wheels.len() != a.gear.len()
        || memory.wheels.iter().zip(&a.gear).any(|(w, g)| w.gear_id != g.id)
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
    Ok(())
}

impl<'a> Tick<'a> {
    fn new(
        env: &'a EnvironmentSnapshot,
        a: &AircraftDefinition,
        profile: &'a GroundHandlingDefinition,
    ) -> Result<Self, SimError> {
        let aircraft = clone_aircraft_without_flight_model(a);
        let mut smooth = aircraft.clone();
        for gear in &mut smooth.gear {
            gear.radius = 1e-9;
        }
        let gear: [GearDefinition; 3] =
            aircraft.gear.clone().try_into().map_err(|_| SimError::InvalidInput("ground gear"))?;
        Ok(Self { env, aircraft, smooth, profile, gear, field: field(profile, env)? })
    }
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
    advance_at_geo(s, c, env, a, profile, dt, autopilot, None)
}

/// [`advance`], optionally reusing the tick-start [`Geodetic`] position already computed by an
/// outer caller (`wind::field` or `SimulationEngine`). Contact substep geodesy is unchanged.
#[allow(clippy::too_many_arguments)]
pub(crate) fn advance_at_geo(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
    dt: f64,
    autopilot: bool,
    precomputed_geo: Option<Geodetic>,
) -> Result<SimulationState, SimError> {
    advance_measured_at_geo(s, c, env, a, profile, dt, autopilot, precomputed_geo).map(|(next, _, _)| next)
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
    advance_measured(s, c, env, a, profile, dt, autopilot).map(|(next, substeps, _)| (next, substeps))
}

/// [`advance`], with the contact tick's mean force without gravity on the airframe, ECEF, N
/// (None out of contact mode), optionally reusing the tick-start [`Geodetic`] position: what the
/// integrator applied over its substeps, which the engine keeps for the sensors
/// (m7-adapter-step3.md, item 3).
#[allow(clippy::too_many_arguments)]
pub(crate) fn advance_sensed_at_geo(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
    dt: f64,
    autopilot: bool,
    precomputed_geo: Option<Geodetic>,
) -> Result<(SimulationState, Option<Vec3>), SimError> {
    advance_measured_at_geo(s, c, env, a, profile, dt, autopilot, precomputed_geo)
        .map(|(next, _, mean)| (next, mean))
}

/// [`advance_observed`] and [`advance_sensed`] together.
pub(super) fn advance_measured(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
    dt: f64,
    autopilot: bool,
) -> Result<(SimulationState, Substeps, Option<Vec3>), SimError> {
    advance_measured_at_geo(s, c, env, a, profile, dt, autopilot, None)
}

#[allow(clippy::too_many_arguments)]
fn advance_measured_at_geo(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
    dt: f64,
    autopilot: bool,
    precomputed_geo: Option<Geodetic>,
) -> Result<(SimulationState, Substeps, Option<Vec3>), SimError> {
    if dt.to_bits() != PHYSICS_DT.to_bits() {
        return Err(SimError::InvalidTimestep);
    }
    let memory_ref = s
        .flight_model
        .as_ref()
        .and_then(|f| f.ground.as_ref())
        .ok_or(SimError::InvalidInput("ground memory"))?;
    let public = copy_without_flight_model(s);
    // Refuses memory that doesn't match the aircraft, or a chart off the lattice, before any
    // physics.
    checked_rebuild_memory(a, profile, memory_ref)?;
    let strips = Strips::of(a, s)?;
    crate::systems::checked_pair(&public, c, a)?;
    // dynamics::advance_with_autopilot's decision, unchanged.
    let geo = precomputed_geo.unwrap_or_else(|| from_ecef(public.position));
    let agl = geo.altitude - env.terrain.sample(geo.lat, geo.lon).height_ellipsoid;
    let contact_mode = if public.contact_mode { agl < 3.0 } else { agl < 2.0 };
    let (mut next, memory, substeps, mean) = if contact_mode {
        let tick = Tick::new(env, a, profile)?;
        contact(&tick, public, memory_ref.clone(), strips.as_ref(), c, autopilot)?
    } else {
        // Validate roughness bands as Tick::new would, without cloning aircraft or building waves.
        let _ = field(profile, env)?;
        let next = match &strips {
            None => advance_legacy_view(&public, c, env, a, dt, autopilot, Some(geo))?,
            Some(strips) => strips.advance_airborne(&public, c, env, a, autopilot)?,
        };
        let mut memory = memory_ref.clone();
        for wheel in &mut memory.wheels {
            (wheel.tire_sticking, wheel.brake_holding) = (false, false);
        }
        memory.roughness_chart = None;
        (next, memory, Vec::new(), None)
    };
    // The tick is accepted: the strips' memory advances, once, over the whole tick.
    let strips = match &strips {
        None => None,
        Some(strips) if !contact_mode => Some(strips.advanced_in_the_air(s, &mut next, c, env, a)?),
        Some(strips) => Some(
            strips
                .advanced(&next, c, env, a)
                .map_err(|e| strips_live::in_substep(substeps.len().saturating_sub(1), e))?,
        ),
    };
    let flight_model = FlightModelState { ground: Some(memory), wind: None, strips };
    Ok((SimulationState { flight_model: Some(flight_model), ..next }, substeps, mean))
}

/// Test-only: how deep each strut's contact is at the accepted contact-mode state `s`, its chart
/// held, on the surface production binds it to: for the bumps gates' travel check through
/// production (m7-adapter-step2.md, gate 4a), which measures it on the surface the struts stood on.
#[cfg(test)]
pub(super) fn strut_depths(
    s: &SimulationState,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
) -> Result<[Option<f64>; 3], SimError> {
    let memory = s
        .flight_model
        .as_ref()
        .and_then(|f| f.ground.clone())
        .ok_or(SimError::InvalidInput("ground memory"))?;
    let node = memory.roughness_chart.ok_or(SimError::InvalidInput("ground roughness chart"))?;
    let chart = Chart::nearest(node[0], node[1])?;
    let tick = Tick::new(env, a, profile)?;
    let rough = tick.field.as_ref().map(|field| Rough { field, chart: &chart });
    let public = copy_without_flight_model(s);
    let state = rebuild(&tick, &public, &memory)?;
    let struts = bind(&tick, &public, &state, rough)?.struts;
    Ok(std::array::from_fn(|i| struts.contacts[i].map(|c| c.depth_m)))
}

/// Test-only: one bind at the accepted contact-mode state `s`, its chart held (or the CG's
/// nearest node where none is), as a substep at `s` binds it: whether each wheel's strut was
/// bound, for gate 12's count of the terrain samples a bind reads (m7-solver-convergence.md).
/// Nothing before the bind samples the terrain.
#[cfg(test)]
pub(super) fn bound(
    s: &SimulationState,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
) -> Result<[bool; 3], SimError> {
    let (tick, public, state, chart) = accepted(s, env, a, profile)?;
    let rough = tick.field.as_ref().map(|field| Rough { field, chart: &chart });
    let struts = bind(&tick, &public, &state, rough)?.struts;
    Ok(std::array::from_fn(|i| struts.contacts[i].is_some()))
}

/// The accepted state `s` as a tick sees it: the tick's views, the legacy part of `s`, the
/// integrator's state, and the chart: the one held, or the CG's nearest node where none is (out
/// of contact mode, or before the first contact tick).
fn accepted<'a>(
    s: &SimulationState,
    env: &'a EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &'a GroundHandlingDefinition,
) -> Result<(Tick<'a>, SimulationState, State, Chart), SimError> {
    let memory = s
        .flight_model
        .as_ref()
        .and_then(|f| f.ground.as_ref())
        .ok_or(SimError::InvalidInput("ground memory"))?;
    let tick = Tick::new(env, a, profile)?;
    let public = copy_without_flight_model(s);
    let state = rebuild(&tick, &public, memory)?;
    let chart = match memory.roughness_chart {
        Some(node) => Chart::nearest(node[0], node[1])?,
        None => {
            let at = from_ecef(public.position);
            Chart::nearest(at.lat, at.lon)?
        }
    };
    Ok((tick, public, state, chart))
}

/// The force without gravity on the airframe at the accepted state `s`, read with `controls`,
/// without the tyres' reactions, ECEF, N: the masked aerodynamic and propulsive force and the
/// struts' support, as a substep at `s` applies them (m7-adapter-step3.md, item 3).
fn sensed_force(
    s: &SimulationState,
    controls: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
    air: Air,
) -> Result<Vec3, SimError> {
    let (tick, public, state, chart) = accepted(s, env, a, profile)?;
    let rough = tick.field.as_ref().map(|field| Rough { field, chart: &chart });
    Ok(prepare(&tick, &public, &state, controls, PHYSICS_DT / 4.0, rough, air)?.0)
}

/// The sensors at the accepted state `s`, read with `controls` (m7-adapter-step3.md, item 3):
/// the legacy frame on the legacy views, its slip and load factor from the force without
/// gravity on the airframe. That force is `mean`, the last accepted contact tick's mean, where
/// the engine holds one; otherwise, in contact mode, [`sensed_force`]; out of contact mode the
/// legacy force, so airborne the frame is the legacy one.
///
/// With the strip group the forces are the strips' (m7-strip-step5.md, items 6 and 7). A frame
/// they fail in is an error where a tick starts from it. For a snapshot, it's read without the
/// airframe's forces, its stall 0, and marked not valid.
pub(crate) fn read_sensors(
    s: &SimulationState,
    controls: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
    mean: Option<Vec3>,
    reading: Reading,
) -> Result<SensorFrame, SimError> {
    let read = |air| {
        let public = copy_without_flight_model(s);
        let force = match mean {
            Some(force) => Some(force),
            None if public.contact_mode => Some(sensed_force(s, controls, env, a, profile, air)?),
            None => None,
        };
        let body = force.map(|f| unrotate(public.attitude, f));
        crate::sensors::read_sensors_on(&public, controls, env, a, body, air)
    };
    let Some(strips) = Strips::of(a, s)? else {
        return read(Air::Legacy);
    };
    let fault = match reading {
        Reading::ForTheTick => Fault::Before,
        Reading::ForASnapshot => Fault::Snapshot,
    };
    match strips_live::fault_at(fault).and_then(|()| read(Air::Strips(&strips))) {
        Err(SimError::AeroSolve { .. }) if reading == Reading::ForASnapshot => {
            Ok(SensorFrame { valid: false, ..read(Air::Without(strips.propeller))? })
        }
        frame => frame,
    }
}

/// What a sensor frame is read for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reading {
    /// The frame a tick starts from, which the autopilot flies on.
    ForTheTick,
    /// A published snapshot's.
    ForASnapshot,
}

/// Each wheel's frame observation at the accepted state `s`, for the tick just run with
/// `controls` (m7-frame-observations.md): in contact mode [`observed`] from production's
/// binding at `s`, its chart held. Out of contact mode no wheel is in contact and none is queried, and a
/// wheel's brake reports `Released` with its pedal at zero, otherwise `Holding` once its spin
/// is within the brake's recapture speed and `Sliding` while it still turns, since the airborne
/// path brakes the spin (m7-adapter-step2.md).
pub(crate) fn frame(
    s: &SimulationState,
    controls: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    profile: &GroundHandlingDefinition,
) -> Result<GroundHandlingFrame, SimError> {
    let (tick, public, state, chart) = accepted(s, env, a, profile)?;
    let brakes = brakes(&tick, controls);
    if !public.contact_mode {
        let steering = profile.steering.as_ref().ok_or(SimError::InvalidInput("ground steering"))?;
        let wheels = (0..3)
            .map(|i| WheelContactFrame {
                gear_id: tick.gear[i].id.clone(),
                contact: false,
                material: None,
                material_inferred: false,
                normal_load_n: 0.0,
                longitudinal_slip_ratio: 0.0,
                lateral_slip_speed_mps: 0.0,
                brake_mode: if brakes[i] <= 0.0 || tick.gear[i].brake_torque <= 0.0 {
                    BrakeMode::Released
                } else if public.wheels[i].abs() <= profile.brake_recapture_speed_rad_s {
                    BrakeMode::Holding
                } else {
                    BrakeMode::Sliding
                },
                steering_angle_rad: if tick.gear[i].id == steering.gear_id {
                    state.caster_angle
                } else {
                    0.0
                },
            })
            .collect();
        return Ok(GroundHandlingFrame { wheels });
    }
    let rough = tick.field.as_ref().map(|field| Rough { field, chart: &chart });
    let Binding { assembly, struts, mass, materials, .. } = bind(&tick, &public, &state, rough)?;
    let rolling = materials.map(|m| m.map_or(0.0, |m| m.rolling_resistance));
    let held = support(&state, &struts, &mass, &tick.gear, rolling, profile.rolling_reference_speed_mps)?;
    let found = materials.map(|m| m.map(|m| (m.material, m.inferred)));
    observed(&state, &assembly, held.normal_n, found, &tick.gear, profile, brakes)
}

/// The frame observation of each wheel (m7-frame-observations.md) at `s` in contact mode, from
/// its binding: the tyres' rows, each wheel's support and material (and whether it was
/// inferred), and the tick's brake commands. The harness's `Taxi::observe` calls it with its own
/// binding.
pub(super) fn observed(
    s: &State,
    assembly: &Assembly,
    normal_n: [f64; 3],
    materials: [Option<(GroundMaterial, bool)>; 3],
    gear: &[GearDefinition; 3],
    profile: &GroundHandlingDefinition,
    brakes: [f64; 3],
) -> Result<GroundHandlingFrame, SimError> {
    // The rows' speeds: ground-relative forward speed less the tread's spin speed, and right;
    // with the spins taken out, the forward speed alone.
    let slip = assembly.speeds(s.velocity)?;
    let mut unspun = s.velocity;
    unspun[6..9].fill(0.0);
    let ground = assembly.speeds(unspun)?;
    let nose = assembly.caster().map(|c| c.wheel);
    let reference = profile.slip_ratio_reference_speed_mps;
    let wheels = (0..3)
        .map(|i| {
            let contact = assembly.contacts[i].is_some() && normal_n[i] > 0.0;
            let (v, w) = (ground[3 * i], ground[3 * i] - slip[3 * i]);
            WheelContactFrame {
                gear_id: gear[i].id.clone(),
                contact,
                material: materials[i].map(|m| m.0),
                material_inferred: materials[i].is_some_and(|m| m.1),
                normal_load_n: if contact { normal_n[i] } else { 0.0 },
                longitudinal_slip_ratio: if contact {
                    (w - v) / v.abs().max(w.abs()).max(reference)
                } else {
                    0.0
                },
                lateral_slip_speed_mps: if contact { slip[3 * i + 1] } else { 0.0 },
                brake_mode: if brakes[i] <= 0.0 || gear[i].brake_torque <= 0.0 {
                    BrakeMode::Released
                } else if s.modes.brake[i] {
                    BrakeMode::Holding
                } else {
                    BrakeMode::Sliding
                },
                steering_angle_rad: if nose == Some(i) { s.caster_angle } else { 0.0 },
            }
        })
        .collect();
    Ok(GroundHandlingFrame { wheels })
}

/// The tick in contact mode, from the legacy view of the accepted state and its memory, with the
/// mean force without gravity its substeps applied (None if it flew none). A substep whose
/// gear plane is degenerate with a wheel inside the contact band isn't flown: the flight ends
/// there as crashed, as the crash rule ends it, the substeps already flown standing
/// (m7-solver-convergence.md, "The degenerate plane"). With `strips`, their forces are the
/// airframe's at every substep, on the memory they hold (m7-strip-step5.md, item 4).
fn contact(
    tick: &Tick,
    public: SimulationState,
    mut memory: GroundHandlingState,
    strips: Option<&Strips>,
    c: &Controls,
    autopilot: bool,
) -> Result<(SimulationState, GroundHandlingState, Substeps, Option<Vec3>), SimError> {
    let chart = match memory.roughness_chart {
        Some(node) => Chart::nearest(node[0], node[1])?,
        None => {
            let at = from_ecef(public.position);
            let chart = Chart::nearest(at.lat, at.lon)?;
            memory.roughness_chart = Some(chart.node);
            chart
        }
    };
    let rough = tick.field.as_ref().map(|field| Rough { field, chart: &chart });
    let air = strips.map_or(Air::Legacy, Air::Strips);
    let mut legacy = SimulationState { contact_mode: true, ..public };
    let mut state = rebuild(tick, &legacy, &memory)?;
    let policy = policy(tick.profile);
    check(&state, policy).map_err(|f| failed(0, f))?;
    let n_substeps = contact_substeps();
    let h = PHYSICS_DT / (n_substeps as f64);
    let mut substeps = Vec::with_capacity(n_substeps);
    let mut force = [0.0; 3];
    for i in 0..n_substeps {
        let before = legacy.clone();
        crate::systems::prepare(&mut legacy, c, &tick.aircraft, h, autopilot);
        fault_at(i)?;
        if strips.is_some() {
            strips_live::fault_at(Fault::Substep(i)).map_err(|e| strips_live::in_substep(i, e))?;
        }
        let (applied, prepared) =
            prepare(tick, &legacy, &state, c, h, rough, air).map_err(|e| strips_live::in_substep(i, e))?;
        let Some(prepared) = prepared else {
            legacy = SimulationState { crashed: true, ..before };
            break;
        };
        let (limits, assembly) = (prepared.limits, prepared.assembly);
        let (next, diagnostics) = substep(&state, policy, h, prepared).map_err(|f| failed(i, f))?;
        // What the integrator applied over the substep without gravity: the masked forces, the
        // struts' support, and the tyres' and brakes' impulses over the substep.
        let impulse = assembly.generalized_impulse(diagnostics.impulses)?;
        force = add(force, add(applied, scale([impulse[0], impulse[1], impulse[2]], 1.0 / h)));
        substeps.push((diagnostics, limits));
        state = next;
        // The engine, fuel and surfaces over the substep, from the legacy rates at the new
        // pose; then M3's systems, as after each of the legacy evaluator's substeps.
        let base = legacy.clone();
        let mut out = probe(&legacy, &state);
        // The strips' tick takes them from the same split as its forces.
        let rates = match strips {
            None => derivatives(&out, c, tick.env, &tick.smooth)?,
            Some(strips) => {
                let f = evaluate_forces_for_strips(&out, c, tick.env, &tick.smooth, strips.propeller)?;
                derivatives_from(&out, c, &tick.smooth, &f)?
            }
        };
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
    let mean = (!substeps.is_empty()).then(|| scale(force, 1.0 / substeps.len() as f64));
    Ok((legacy, memory, substeps, mean))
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
    material: GroundMaterial,
    inferred: bool,
    static_friction: f64,
    kinetic_friction: f64,
    rolling_resistance: f64,
}

/// The tick's roughness field and the session's chart, held in the ground memory.
#[derive(Clone, Copy)]
struct Rough<'a> {
    field: &'a Field,
    chart: &'a Chart,
}

/// The tick's roughness field (step 2b): one field serves every material, so their bands must
/// agree; its definition is the roughest material's, which caps the amplitude; and its seed is
/// the bumps gates' with the environment's. None when no material of the profile is rough.
fn field(profile: &GroundHandlingDefinition, env: &EnvironmentSnapshot) -> Result<Option<Field>, SimError> {
    let mut rough = profile.surfaces.iter().filter_map(|s| s.roughness);
    let Some(first) = rough.next() else {
        return Ok(None);
    };
    let mut widest = first;
    for r in rough {
        if r.minimum_wavelength_m.to_bits() != first.minimum_wavelength_m.to_bits()
            || r.maximum_wavelength_m.to_bits() != first.maximum_wavelength_m.to_bits()
        {
            return Err(SimError::InvalidInput("ground roughness bands"));
        }
        if r.height_rms_m > widest.height_rms_m {
            widest = r;
        }
    }
    Field::new(BUMPS_SEED ^ u64::from(env.turbulence_seed), widest).map(Some)
}

/// A material's roughness amplitude, m RMS: zero for a material without roughness.
pub(super) fn rms(profile: &GroundHandlingDefinition, material: GroundMaterial) -> Result<f64, SimError> {
    let surface = profile
        .surfaces
        .iter()
        .find(|s| s.material == material)
        .ok_or(SimError::InvalidInput("missing ground material profile"))?;
    Ok(surface.roughness.map_or(0.0, |r| r.height_rms_m))
}

/// A sampler's edge answer, refused unless it is what the trait promises.
fn checked_edge(edge: ContactMaterialEdge) -> Result<ContactMaterialEdge, SimError> {
    let g = edge.gradient_ecef;
    if !edge.distance_m.is_finite()
        || edge.distance_m > 0.0
        || edge.distance_m < -EDGE_REACH_M
        || !g.iter().all(|v| v.is_finite())
        || (dot(g, g).sqrt() - 1.0).abs() > 1e-9
        || edge.content_identity.len() != 64
        || !edge.content_identity.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err(SimError::InvalidInput("ground material edge"));
    }
    Ok(edge)
}

/// The roughness envelope at a point whose material's RMS is `here_rms_m`: that RMS, blended
/// over 16 m toward the material beyond the nearest change where `edge` answers one, its
/// gradient taken into the chart. Approached from either side of a change it is the same.
pub(super) fn envelope(
    profile: &GroundHandlingDefinition,
    chart: &Chart,
    here_rms_m: f64,
    edge: Option<ContactMaterialEdge>,
) -> Result<Envelope, SimError> {
    let Some(edge) = edge else {
        return Ok(Envelope { rms_m: here_rms_m, gradient: [0.0; 2] });
    };
    let edge = checked_edge(edge)?;
    blended(chart, here_rms_m, rms(profile, edge.beyond)?, edge.distance_m, edge.gradient_ecef)
}

/// The amplitude `distance_m` from a change of material along the ECEF `gradient_ecef` (its
/// unit gradient, toward the material whose RMS is `beyond_rms_m`), blended over 16 m from
/// `here_rms_m`, its gradient in the chart.
pub(super) fn blended(
    chart: &Chart,
    here_rms_m: f64,
    beyond_rms_m: f64,
    distance_m: f64,
    gradient_ecef: Vec3,
) -> Result<Envelope, SimError> {
    blend(here_rms_m, beyond_rms_m, distance_m, chart.project(gradient_ecef), EDGE_BLEND_M)
}

/// What [`bind`] finds under the wheels: the tires' rows and mass on the gear's plane, the
/// struts' contacts on their own surfaces, and each wheel's material; and whether the gear's
/// plane is degenerate with a wheel inside the contact band, where no wheel has rows and the
/// tick's substep ends the flight as crashed.
struct Binding {
    assembly: Assembly,
    struts: Assembly,
    mass: Mass,
    materials: [Option<Friction>; 3],
    degenerate: bool,
}

/// The surfaces under the wheels at `s`'s pose, from the world (m7-solver-convergence.md, "The
/// proposal", candidate (f)). The canonical sample under each wheel's centre, all three first;
/// then every tire's rows on the plane through the three samples' ground points, each wheel's
/// centre height above it from the CG's, and each strut on its own surface: the canonical
/// surface, or with a field that surface raised by the field under its wheel, its normal tilted
/// by the field's gradient (m7-bumps-and-materials.md). A wheel is bound only inside the contact
/// band of its strut's surface. Where the three ground points' triangle is degenerate and a
/// wheel is inside the band, no wheel has rows and the binding says so.
fn bind(tick: &Tick, legacy: &SimulationState, s: &State, rough: Option<Rough>) -> Result<Binding, SimError> {
    let steering = tick.profile.steering.as_ref().ok_or(SimError::InvalidInput("ground steering"))?;
    let body = mass_properties(&tick.aircraft, legacy.fuel);
    let mut materials = [None; 3];
    let mut strut_surfaces = [None; 3];
    #[cfg(test)]
    let mut canonical_surfaces = [None; 3];
    let terrain = &tick.env.terrain;
    // Test-only comparison: candidate (c)'s plane under the CG (off unless the switch sets it).
    let common = super::assembly::one_plane().then(|| {
        let at = from_ecef(s.position_ecef);
        let sample = terrain.sample(at.lat, at.lon);
        let up_ecef = unit(sample.normal);
        let plane = to_ecef(at.lat, at.lon, sample.height_ellipsoid);
        (up_ecef, plane, dot(up_ecef, sub(s.position_ecef, plane)))
    });
    // The canonical sample under each wheel's centre, before any wheel's surface is built.
    let sampled =
        Assembly::centres(&body, &tick.aircraft.gear, Some(steering), s.caster_angle)?.map(|centre| {
            let centre_ecef = add(s.position_ecef, rotate(s.attitude, centre));
            let at = from_ecef(centre_ecef);
            (centre_ecef, at.lat, at.lon, terrain.sample(at.lat, at.lon))
        });
    // (f)'s plane through the three ground points.
    let gear_plane = super::assembly::gear_plane().then(|| {
        let at = from_ecef(s.position_ecef);
        super::assembly::gear_plane_through(
            sampled.each_ref().map(|(_, lat, lon, sample)| to_ecef(*lat, *lon, sample.height_ellipsoid)),
            s.position_ecef,
            scale(ned_basis(at.lat, at.lon)[2], -1.0),
        )
    });
    let degenerate_plane = matches!(gear_plane, Some(None));
    let mut degenerate = false;
    let common = common.or(gear_plane.flatten());
    let rows_on = |canonical: Surface, centre: Vec3, centre_ecef: Vec3| match common {
        Some((up_ecef, plane, cg_height_m)) => Surface {
            up_ecef,
            centre_height_m: if super::assembly::heights_from_cg() {
                cg_height_m + dot(up_ecef, rotate(s.attitude, centre))
            } else {
                dot(up_ecef, sub(centre_ecef, plane))
            },
        },
        None => canonical,
    };
    let (assembly, mass) = Assembly::from_gear(
        s.attitude,
        &body,
        &tick.aircraft.gear,
        Some(steering),
        s.caster_angle,
        |g, centre| {
            let index =
                tick.gear.iter().position(|x| x.id == g.id).ok_or(SimError::InvalidInput("ground gear"))?;
            let (centre_ecef, lat, lon, sample) = &sampled[index];
            let (centre_ecef, lat, lon) = (*centre_ecef, *lat, *lon);
            let up_ecef = unit(sample.normal);
            let plane = to_ecef(lat, lon, sample.height_ellipsoid);
            let centre_height_m = dot(up_ecef, sub(centre_ecef, plane));
            let canonical = Surface { up_ecef, centre_height_m };
            let strut = match rough {
                None => {
                    if centre_height_m - g.radius > CONTACT_BAND_M {
                        return Ok(None);
                    }
                    let detail = terrain.contact_material(lat, lon);
                    let resolved = material::resolve(sample, detail.as_ref(), tick.profile)?;
                    materials[index] = Some(Friction {
                        material: resolved.material,
                        inferred: resolved.inferred,
                        static_friction: resolved.static_friction,
                        kinetic_friction: resolved.kinetic_friction,
                        rolling_resistance: resolved.rolling_resistance,
                    });
                    canonical
                }
                Some(rough) => {
                    let detail = terrain.contact_material(lat, lon);
                    let resolved = material::resolve(sample, detail.as_ref(), tick.profile)?;
                    let here = resolved.roughness.map_or(0.0, |r| r.height_rms_m);
                    let edge = terrain.contact_material_edge(lat, lon);
                    let xy = rough.chart.locate(centre_ecef);
                    let strut =
                        match rough.chart.faded(xy, envelope(tick.profile, rough.chart, here, edge)?)? {
                            None => canonical,
                            Some(faded) => {
                                let bump = rough.field.sample(xy, faded)?;
                                let ground = add(plane, scale(up_ecef, bump.height_m));
                                let up = rough.chart.roughened_normal(up_ecef, bump);
                                Surface { up_ecef: up, centre_height_m: dot(up, sub(centre_ecef, ground)) }
                            }
                        };
                    if strut.centre_height_m - g.radius > CONTACT_BAND_M {
                        return Ok(None);
                    }
                    materials[index] = Some(Friction {
                        material: resolved.material,
                        inferred: resolved.inferred,
                        static_friction: resolved.static_friction,
                        kinetic_friction: resolved.kinetic_friction,
                        rolling_resistance: resolved.rolling_resistance,
                    });
                    strut
                }
            };
            strut_surfaces[index] = Some(strut);
            #[cfg(test)]
            {
                canonical_surfaces[index] = Some(canonical);
            }
            if degenerate_plane {
                degenerate = true;
                return Ok(None);
            }
            Ok(Some(rows_on(canonical, centre, centre_ecef)))
        },
    )?;
    let struts = if rough.is_none() && !super::assembly::struts_apart() {
        assembly
    } else {
        Assembly::from_gear(
            s.attitude,
            &body,
            &tick.aircraft.gear,
            Some(steering),
            s.caster_angle,
            |g, _| Ok(tick.gear.iter().position(|x| x.id == g.id).and_then(|i| strut_surfaces[i])),
        )?
        .0
    };
    #[cfg(test)]
    if super::assembly::struts_apart() && super::solver::capture::stats_on() {
        let as_is = Assembly::from_gear(
            s.attitude,
            &body,
            &tick.aircraft.gear,
            Some(steering),
            s.caster_angle,
            |g, _| Ok(tick.gear.iter().position(|x| x.id == g.id).and_then(|i| canonical_surfaces[i])),
        )?
        .0;
        super::solver::capture::moved(super::assembly::rows_moved(s.attitude, &as_is, &assembly, &struts));
    }
    Ok(Binding { assembly, struts, mass, materials, degenerate })
}

/// The force a substep at `s` applies without gravity or the tires (ECEF, N), and its solver
/// input: None where the gear's plane is degenerate with a wheel in the band (no wheel has
/// rows, and the substep isn't solved; the force stands, the struts on their own surfaces). The
/// airframe's aerodynamics are `air`'s.
fn prepare<'a>(
    tick: &'a Tick,
    legacy: &SimulationState,
    s: &State,
    controls: &Controls,
    h: f64,
    rough: Option<Rough>,
    air: Air,
) -> Result<(Vec3, Option<Prepared<'a>>), SimError> {
    let steering = tick.profile.steering.as_ref().ok_or(SimError::InvalidInput("ground steering"))?;
    let Binding { assembly, struts, mass, materials, degenerate } = bind(tick, legacy, s, rough)?;
    let rolling = materials.map(|m| m.map_or(0.0, |m| m.rolling_resistance));
    let held = support(s, &struts, &mass, &tick.gear, rolling, tick.profile.rolling_reference_speed_mps)?;
    let at_pose = probe(legacy, s);
    let forces = match air {
        Air::Legacy => evaluate_forces_faded_downwash(&at_pose, controls, tick.env, &tick.smooth)?,
        Air::Strips(strips) => strips.forces(&at_pose, controls, tick.env, &tick.smooth)?,
        Air::Without(propeller) => {
            evaluate_forces_for_strips(&at_pose, controls, tick.env, &tick.smooth, propeller)?
        }
    };
    let at = from_ecef(s.position_ecef);
    let gravity = scale(ned_basis(at.lat, at.lon)[2], normal_gravity(at.lat, at.altitude));
    let applied: Vec3 = add(rotate(s.attitude, forces.force), held.loads.force_ecef);
    if degenerate {
        return Ok((applied, None));
    }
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
    let prepared = Prepared {
        assembly,
        mass,
        predicted_velocity,
        limits,
        caster: Some((steering.caster_limit_rad, steering.trail_m)),
        linkage: Some(Linkage { definition: steering, pedal: controls.rudder.clamp(-1.0, 1.0) }),
    };
    Ok((applied, Some(prepared)))
}

/// Slice 2 step 1's gate 3 (m7-strip-step1.md): `installed` returns None for the strip group's
/// cases, and Some for the factory with its own memory; on step 7a's ground+wind model, the checks
/// and both `installed` refuse the group and its memory.
#[cfg(test)]
mod strips {
    use super::{checked_installation, checked_memory, installed};
    use crate::{
        SimError,
        aircraft::{trainer_m7_ground, trainer_m7_ground_wind, trainer_with_systems},
        engine::SimulationEngine,
        terrain::AnalyticTerrain,
        trim::{InitialCondition, create_state_with_systems},
        wind::field::checked_wind_installation,
    };
    use std::sync::Arc;
    use vfs_core::{
        flight_model::{
            FlightModelDefinition, FlightModelState, StripAerodynamicsState, WindDisturbanceState,
        },
        math::DEG,
        systems::SystemsInitialCondition,
        types::{AircraftDefinition, EnvironmentSnapshot, SimulationState, Weather},
    };

    fn state(a: &AircraftDefinition) -> SimulationState {
        let env = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
            weather: Weather::default(),
            utc: 1793545200000.0,
            turbulence_seed: 172,
        };
        let at = InitialCondition {
            lat: 40.0 * DEG,
            lon: -75.0 * DEG,
            altitude_msl: 1.32,
            fuel: Some(144.0),
            ..Default::default()
        };
        create_state_with_systems(a, &env, &at, 0.0, SystemsInitialCondition::Running).unwrap().0
    }

    /// The group's presence is what's under test, so it has no surfaces or polars here.
    fn with_group(mut a: AircraftDefinition) -> AircraftDefinition {
        let group = serde_json::from_value(serde_json::json!({
            "surfaces": [],
            "polars": [],
            "body": { "dragAreaM2": 0.19, "dragPointM": [0.12, 0.0, -0.75], "wingHeightRollPerRad": -0.0304 },
            "interference": { "fuselageHalfWidthM": 0.5, "finSideslipFactor": 0.8607 },
            "stallWarning": { "surface": "left-wing", "spanStationM": 1.5, "marginRad": 0.1 },
            "propwash": { "hubM": [1.865, 0.0, -0.02], "edgeBandM": 0.2 },
            "lag": { "minimumAirspeedMps": 5.0 },
            "propeller": { "thrustFactor": 1.0, "powerFactor": 1.0 }
        }))
        .unwrap();
        let model: &mut FlightModelDefinition = a.flight_model.as_mut().unwrap();
        model.strips = Some(group);
        a
    }

    #[test]
    fn installed_refuses_the_strip_group_and_its_memory() {
        let factory = trainer_m7_ground();
        let parked = state(&factory);
        assert!(installed(&factory, &parked).is_some());
        // (b) the factory with the group, with its own memory.
        assert!(installed(&with_group(factory.clone()), &parked).is_none());
        // (c) the factory with strip memory added to its own.
        let mut with_memory = parked.clone();
        with_memory.flight_model.as_mut().unwrap().strips =
            Some(StripAerodynamicsState { tail_downwash_mps: vec![0.0; 16], fin_sidewash_mps: vec![0.0; 8] });
        assert!(installed(&factory, &with_memory).is_none());
        // (a) the systems trainer with a flight model holding only the group, and (d) a state
        // holding only strip memory: no ground memory, so None as before.
        let only_memory = SimulationState {
            flight_model: Some(FlightModelState {
                ground: None,
                wind: None,
                strips: with_memory.flight_model.unwrap().strips,
            }),
            ..parked.clone()
        };
        let mut systems = trainer_with_systems();
        systems.flight_model = factory.flight_model.clone();
        let systems = with_group(AircraftDefinition {
            flight_model: systems.flight_model.map(|m| FlightModelDefinition { ground: None, ..m }),
            ..systems
        });
        assert!(installed(&systems, &state(&trainer_with_systems())).is_none());
        assert!(installed(&factory, &only_memory).is_none());
    }

    /// Item 8, made exact (m7-strip-step1.md, "Slice 3's wind"): on the wind factory after 120
    /// turbulent ticks, `checked_installation` and `checked_wind_installation` refuse (e) and (g)'s
    /// definition, `checked_memory` refuses (f) and (g)'s state, and both `installed` return None
    /// for each; every one accepts the factory itself.
    #[test]
    fn the_wind_model_refuses_the_strip_group_and_its_memory() {
        let env = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
            weather: Weather {
                wind_direction: 270.0,
                wind_speed: 0.0,
                gust: 0.0,
                turbulence: 2.0 / 3.0,
                ..Weather::default()
            },
            utc: 1793545200000.0,
            turbulence_seed: 172,
        };
        let at = InitialCondition {
            lat: 40.0 * DEG,
            lon: -75.0 * DEG,
            altitude_msl: 1.32,
            fuel: Some(144.0),
            ..Default::default()
        };
        let factory = trainer_m7_ground_wind();
        let (state, controls) =
            create_state_with_systems(&factory, &env, &at, 0.0, SystemsInitialCondition::Running).unwrap();
        let mut engine = SimulationEngine::from_state(env, state, controls, factory.clone()).unwrap();
        engine.paused = false;
        for _ in 0..120 {
            assert!(!engine.step().unwrap().paused);
        }
        let own = engine.state.clone();
        let wind = own.flight_model.as_ref().and_then(|f| f.wind);
        assert!(wind.is_some_and(|w| w != WindDisturbanceState::default()), "{wind:?}");

        let profile = checked_installation(&factory).unwrap();
        assert!(checked_wind_installation(&factory).is_ok());
        assert!(checked_memory(&own, &factory, profile).is_ok());
        assert!(installed(&factory, &own).is_some());
        assert!(crate::wind::field::installed(&factory, &own).is_some());

        let group = with_group(factory.clone());
        let mut memory = own.clone();
        memory.flight_model.as_mut().unwrap().strips =
            Some(StripAerodynamicsState { tail_downwash_mps: vec![0.0; 16], fin_sidewash_mps: vec![0.0; 8] });
        let refused = |r: Result<(), SimError>, why: &str, what: &str| {
            assert!(matches!(r, Err(SimError::InvalidInput(w)) if w == why), "{what}: {r:?}");
        };
        refused(checked_installation(&group).map(|_| ()), "strip aerodynamics", "checked_installation");
        refused(
            checked_wind_installation(&group).map(|_| ()),
            "strip aerodynamics",
            "checked_wind_installation",
        );
        refused(checked_memory(&memory, &factory, profile), "strip memory", "(f) checked_memory");
        refused(checked_memory(&memory, &group, profile), "strip memory", "(g) checked_memory");
        for (what, a, s) in [("(e)", &group, &own), ("(f)", &factory, &memory), ("(g)", &group, &memory)] {
            assert!(installed(a, s).is_none(), "{what}: live::installed");
            assert!(crate::wind::field::installed(a, s).is_none(), "{what}: wind::field::installed");
        }
    }
}
