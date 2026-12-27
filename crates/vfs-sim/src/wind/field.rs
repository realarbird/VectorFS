//! M7 slice 3 atmospheric disturbance tick field and identity-based admission
//! (`docs/design/m7-wind-step3.md`, `docs/design/m7-wind-admission.md`).
//!
//! Production admits only `GROUND_WIND_MODEL_ID` (`vectorfs-native-m7-ground-wind-v1`, revision 1,
//! full ground + wind profile validation); standalone `WIND_MODEL_ID` remains `#[cfg(test)]`.
use super::{
    dryden::{DrydenOutput, DrydenTickCoeffs, cached_span_factor, checked_dryden_definition},
    noise::white_noise_quad,
    ridge::{RidgeUnavailable, checked_ridge_definition, evaluate_ridge_updraft_along},
    thermals::{checked_thermal_definition, evaluate_thermal_updraft, mean_wind_en_mps},
};
use crate::{aerodynamics::mass_properties, dynamics::PHYSICS_DT, error::SimError};
use std::cell::RefCell;
use vfs_core::{
    fdlibm::oracle as fdlibm,
    flight_model::{
        FLIGHT_MODEL_SCHEMA_VERSION, FlightModelState, GroundHandlingDefinition, WindDisturbanceDefinition,
        WindDisturbanceFrame, WindDisturbanceState,
    },
    geodesy::{Geodetic, from_ecef, ned_basis},
    math::{DEG, Mat3, Quat, Vec3, add, norm, rotate, scale, sub, unrotate},
    types::{AircraftDefinition, Controls, EnvironmentSnapshot, SimulationState, Weather},
};

/// Test-only wind-only flight model identity (`docs/design/m7-wind-replay-cost.md`).
#[cfg(test)]
pub(crate) const WIND_MODEL_ID: &str = "vectorfs-native-m7-wind-v1";
/// Admitted combined ground+wind flight model identity (`docs/design/m7-wind-admission.md`).
pub(crate) const GROUND_WIND_MODEL_ID: &str = "vectorfs-native-m7-ground-wind-v1";

thread_local! {
    static ACTIVE_FIELD: RefCell<Option<TickAirField>> = const { RefCell::new(None) };
}

/// Borrow the immutable active tick air field (if executing inside an admitted wind tick) without
/// copying [`TickAirField`] out of the thread-local cell.
#[inline]
pub(crate) fn with_active_field_ref<R>(f: impl FnOnce(Option<&TickAirField>) -> R) -> R {
    ACTIVE_FIELD.with(|cell| f(cell.borrow().as_ref()))
}

/// Run `f` with `field` installed as the immutable active tick air field (restoring the previous
/// value on drop, even on panic).
pub(crate) fn with_active_field<R>(field: &TickAirField, f: impl FnOnce() -> R) -> R {
    struct Reset(Option<TickAirField>);
    impl Drop for Reset {
        fn drop(&mut self) {
            ACTIVE_FIELD.with(|cell| *cell.borrow_mut() = self.0);
        }
    }
    let prev = ACTIVE_FIELD.with(|cell| cell.borrow_mut().replace(*field));
    let _reset = Reset(prev);
    f()
}

/// Validate a [`WindDisturbanceDefinition`] and all its active sub-groups (fail closed).
pub(crate) fn checked_wind_definition(def: &WindDisturbanceDefinition) -> Result<(), SimError> {
    checked_dryden_definition(&def.dryden)?;
    if !def.pitot_position_body_m.iter().all(|v| v.is_finite()) {
        return Err(SimError::InvalidInput("wind pitot position"));
    }
    if let Some(ridge) = &def.ridge {
        checked_ridge_definition(ridge)?;
    }
    if let Some(thermals) = &def.thermals {
        checked_thermal_definition(thermals)?;
    }
    Ok(())
}

/// Validate a wind installation on `a`: `GROUND_WIND_MODEL_ID` (with full ground + wind
/// validation) in production, plus standalone `WIND_MODEL_ID` strictly under `#[cfg(test)]`.
pub(crate) fn checked_wind_installation(
    a: &AircraftDefinition,
) -> Result<&WindDisturbanceDefinition, SimError> {
    let Some(model) = a.flight_model.as_ref() else {
        return Err(SimError::InvalidInput("wind installation"));
    };
    let Some(wind) = model.wind.as_ref() else {
        return Err(SimError::InvalidInput("wind installation"));
    };
    if model.schema_version != FLIGHT_MODEL_SCHEMA_VERSION || model.revision != 1 {
        return Err(SimError::InvalidInput("wind installation"));
    }
    if model.ground.is_some() {
        // `GROUND_WIND_MODEL_ID`, or with the strip group its test-only ID.
        if model.model_id != crate::ground::live::model_id_of(model) {
            return Err(SimError::InvalidInput("wind installation"));
        }
        // Validates the complete ground + wind installation (including `checked_wind_definition`).
        crate::ground::live::checked_installation(a)?;
        return Ok(wind);
    }
    #[cfg(test)]
    {
        if model.model_id != WIND_MODEL_ID || model.strips.is_some() {
            return Err(SimError::InvalidInput("wind installation"));
        }
        checked_wind_definition(wind)?;
        Ok(wind)
    }
    #[cfg(not(test))]
    Err(SimError::InvalidInput("wind installation"))
}

/// Validate wind memory on `s` (all 8 Dryden states finite, optional thermal anchor & air offset finite).
pub(crate) fn checked_wind_memory(s: &SimulationState) -> Result<&WindDisturbanceState, SimError> {
    let Some(mem) = s.flight_model.as_ref().and_then(|f| f.wind.as_ref()) else {
        return Err(SimError::InvalidInput("wind memory"));
    };
    let nums = [
        mem.u_state,
        mem.v_state[0],
        mem.v_state[1],
        mem.w_state[0],
        mem.w_state[1],
        mem.p_state,
        mem.q_state,
        mem.r_state,
        mem.thermal_air_offset_m[0],
        mem.thermal_air_offset_m[1],
    ];
    if !nums.iter().all(|v| v.is_finite()) {
        return Err(SimError::InvalidInput("wind memory"));
    }
    if let Some(anchor) = mem.thermal_anchor
        && !anchor.iter().all(|v| v.is_finite())
    {
        return Err(SimError::InvalidInput("wind thermal anchor"));
    }
    Ok(mem)
}

/// Returns the wind definition when `a` and `s` carry a valid, matching wind installation and memory,
/// and `s` strip memory only with a strip group a test admits (m7-strip-step1.md, "Slice 3's wind":
/// `live::installed` refuses it otherwise, so without this the tick would run without its ground
/// model).
pub(crate) fn installed<'a>(
    a: &'a AircraftDefinition,
    s: &SimulationState,
) -> Option<&'a WindDisturbanceDefinition> {
    let fm = s.flight_model.as_ref()?;
    fm.wind.as_ref()?;
    crate::strips::live::checked_memory(a, s).ok()?;
    let expect_ground = a.flight_model.as_ref()?.ground.is_some();
    if fm.ground.is_some() != expect_ground {
        return None;
    }
    checked_wind_memory(s).ok()?;
    checked_wind_installation(a).ok()
}

/// Legacy mean wind in ECEF from an already-computed NED basis, matching `aerodynamics::wind_at`
/// to the bit when `gust == wind_speed` and `turbulence == 0.0`.
#[inline]
pub(crate) fn mean_wind_ecef_from_ned(ned: [Vec3; 3], weather: &Weather) -> Vec3 {
    let [n, e, d] = ned;
    let dir = weather.wind_direction * DEG;
    let down = 0.0;
    #[cfg(test)]
    let down = down - crate::aerodynamics::RISING_AIR.with(std::cell::Cell::get);
    add(
        add(
            scale(n, -fdlibm::cos(dir) * weather.wind_speed),
            scale(e, -fdlibm::sin(dir) * weather.wind_speed),
        ),
        scale(d, down),
    )
}

/// Legacy mean wind in ECEF at `position`, matching `aerodynamics::wind_at` to the bit when
/// `gust == wind_speed` and `turbulence == 0.0`.
#[inline]
pub(crate) fn mean_wind_ecef(position: Vec3, weather: &Weather) -> Vec3 {
    let g = from_ecef(position);
    mean_wind_ecef_from_ned(ned_basis(g.lat, g.lon), weather)
}

/// Immutable air velocity field for a single accepted 120 Hz tick.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TickAirField {
    weather: Weather,
    attitude_0: Quat,
    down_0: Vec3,
    pub dryden: DrydenOutput,
    pub ridge_updraft_mps: f64,
    pub thermal_updraft_mps: f64,
    pub pitot_offset_body: Vec3,
    pub noise_counter: u64,
    #[cfg_attr(not(test), allow(dead_code))]
    pub v_conv_mps: f64,
    zero_disturbance: bool,
}

/// Result of preparing a tick air field when ridge terrain may not yet be resident.
#[allow(clippy::large_enum_variant)]
pub(crate) enum PrepareOutcome {
    Ready(TickAirField, WindDisturbanceState, Geodetic),
    TerrainUnavailable { lat: f64, lon: f64 },
}

impl TickAirField {
    /// Build a synthetic tick air field directly for unit testing (Gate 5 no-double-counting).
    #[cfg(test)]
    pub(crate) fn synthetic(
        weather: Weather,
        attitude_0: Quat,
        down_0: Vec3,
        dryden: DrydenOutput,
        ridge_updraft_mps: f64,
        thermal_updraft_mps: f64,
        pitot_offset_body: Vec3,
    ) -> Self {
        let zero_disturbance = dryden.linear_body_mps.iter().all(|&v| v == 0.0)
            && dryden.rotary_body_rad_s.iter().all(|&v| v == 0.0)
            && ridge_updraft_mps == 0.0
            && thermal_updraft_mps == 0.0;
        Self {
            weather,
            attitude_0,
            down_0,
            dryden,
            ridge_updraft_mps,
            thermal_updraft_mps,
            pitot_offset_body,
            noise_counter: 0,
            v_conv_mps: 5.0,
            zero_disturbance,
        }
    }

    /// Prepare the immutable tick air field and provisional next wind memory once at tick start,
    /// returning `PrepareOutcome::TerrainUnavailable` without logging into `RecordingTerrain`
    /// whenever ridge lift requires an unready tile.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_checked(
        def: &WindDisturbanceDefinition,
        wind_state: &WindDisturbanceState,
        s: &SimulationState,
        env: &EnvironmentSnapshot,
        a: &AircraftDefinition,
        dt: f64,
        raw_terrain: Option<&dyn vfs_core::types::TerrainSampler>,
        precomputed: Option<(Geodetic, [Vec3; 3])>,
        span_factor: Option<f64>,
    ) -> Result<PrepareOutcome, SimError> {
        Self::prepare_inner(
            def,
            wind_state,
            s,
            env,
            env.terrain.as_ref(),
            raw_terrain,
            a,
            dt,
            true,
            precomputed,
            span_factor,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_inner(
        def: &WindDisturbanceDefinition,
        wind_state: &WindDisturbanceState,
        s: &SimulationState,
        env: &EnvironmentSnapshot,
        terrain: &dyn vfs_core::types::TerrainSampler,
        raw_terrain: Option<&dyn vfs_core::types::TerrainSampler>,
        a: &AircraftDefinition,
        dt: f64,
        allow_ridge: bool,
        precomputed: Option<(Geodetic, [Vec3; 3])>,
        span_factor: Option<f64>,
    ) -> Result<PrepareOutcome, SimError> {
        #[cfg(feature = "timing")]
        let _wind_total = crate::timing::WindClock::start(crate::timing::WindSlot::Total);
        let (geo, ned) = match precomputed {
            Some(pair) => pair,
            None => {
                let geo = from_ecef(s.position);
                let ned = ned_basis(geo.lat, geo.lon);
                (geo, ned)
            }
        };
        if allow_ridge
            && let Some(ridge_def) = &def.ridge
            && env.weather.wind_speed > ridge_def.min_wind_fade_start_mps
            && !terrain.ready(geo.lat, geo.lon)
        {
            let probe = raw_terrain.unwrap_or(terrain).sample(geo.lat, geo.lon);
            let agl_est = geo.altitude - probe.height_ellipsoid;
            if probe.quality == vfs_core::types::TerrainQuality::Stale
                || agl_est < 4.0 * ridge_def.height_scale_m
            {
                return Ok(PrepareOutcome::TerrainUnavailable { lat: geo.lat, lon: geo.lon });
            }
        }
        let terrain_cg = terrain.sample(geo.lat, geo.lon);
        let agl = geo.altitude - terrain_cg.height_ellipsoid;
        let down_0 = ned[2];

        let mean_0 = mean_wind_ecef_from_ned(ned, &env.weather);
        let tas_0 = norm(sub(s.velocity, mean_0));

        let (coeffs, dryden, mut next_state) = {
            #[cfg(feature = "timing")]
            let _wind_dryden = crate::timing::WindClock::start(crate::timing::WindSlot::Dryden);
            let eta = white_noise_quad(u64::from(env.turbulence_seed), wind_state.noise_counter, dt);
            let span = span_factor.unwrap_or_else(|| cached_span_factor(def.dryden.wing_span_m));
            let coeffs = DrydenTickCoeffs::new_with_span_factor(
                &def.dryden,
                agl,
                tas_0,
                env.weather.turbulence,
                env.weather.wind_speed,
                env.weather.gust,
                dt,
                span,
            );
            let (dryden, next_state) = coeffs.step(wind_state, eta);
            (coeffs, dryden, next_state)
        };

        let ridge_updraft_mps = {
            #[cfg(feature = "timing")]
            let _wind_ridge = crate::timing::WindClock::start(crate::timing::WindSlot::Ridge);
            if allow_ridge {
                match &def.ridge {
                    Some(ridge_def) => {
                        let dir = env.weather.wind_direction * DEG;
                        let u_hat = add(scale(ned[0], -fdlibm::cos(dir)), scale(ned[1], -fdlibm::sin(dir)));
                        match evaluate_ridge_updraft_along(
                            ridge_def,
                            geo.lat,
                            geo.lon,
                            agl,
                            env.weather.wind_speed,
                            u_hat,
                            terrain,
                        ) {
                            Ok(v) => v,
                            Err(RidgeUnavailable::TerrainNotReady { lat, lon }) => {
                                return Ok(PrepareOutcome::TerrainUnavailable { lat, lon });
                            }
                        }
                    }
                    None => 0.0,
                }
            } else {
                0.0
            }
        };

        let thermal_updraft_mps = {
            #[cfg(feature = "timing")]
            let _wind_thermals = crate::timing::WindClock::start(crate::timing::WindSlot::Thermals);
            match &def.thermals {
                Some(thermal_def) => {
                    let anchor = *next_state.thermal_anchor.get_or_insert([geo.lat, geo.lon]);
                    let w = evaluate_thermal_updraft(
                        thermal_def,
                        u64::from(env.turbulence_seed),
                        anchor,
                        wind_state.thermal_air_offset_m,
                        env.utc + s.time * 1000.0,
                        geo.lat,
                        geo.lon,
                        agl,
                        &env.weather,
                    );
                    let u_en = mean_wind_en_mps(&env.weather);
                    next_state.thermal_air_offset_m = [
                        wind_state.thermal_air_offset_m[0] + u_en[0] * dt,
                        wind_state.thermal_air_offset_m[1] + u_en[1] * dt,
                    ];
                    w
                }
                None => 0.0,
            }
        };

        let cg = mass_properties(a, s.fuel).cg;
        let pitot_offset_body = sub(def.pitot_position_body_m, cg);
        let zero_disturbance = dryden.linear_body_mps.iter().all(|&v| v == 0.0)
            && dryden.rotary_body_rad_s.iter().all(|&v| v == 0.0)
            && ridge_updraft_mps == 0.0
            && thermal_updraft_mps == 0.0;

        let field = Self {
            weather: env.weather,
            attitude_0: s.attitude,
            down_0,
            dryden,
            ridge_updraft_mps,
            thermal_updraft_mps,
            pitot_offset_body,
            noise_counter: wind_state.noise_counter,
            v_conv_mps: coeffs.v_conv,
            zero_disturbance,
        };
        Ok(PrepareOutcome::Ready(field, next_state, geo))
    }

    /// Pure sensor-read preparation (Option a from Step 3 review R2): builds the exact next-tick
    /// `TickAirField` from `(seed, noise_counter)` without advancing any state. If a ridge stencil
    /// tile is currently unavailable (e.g. paused waiting for terrain), re-runs `prepare_inner`
    /// with `allow_ridge = false` on `raw_terrain` so ridge lift is `0` without calling
    /// `RecordingTerrain::sample` on the unready tile and never falling back to legacy `wind_at`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_for_sensors(
        def: &WindDisturbanceDefinition,
        s: &SimulationState,
        env: &EnvironmentSnapshot,
        raw_terrain: &dyn vfs_core::types::TerrainSampler,
        a: &AircraftDefinition,
        precomputed: Option<(Geodetic, [Vec3; 3])>,
        span_factor: Option<f64>,
    ) -> Result<Self, SimError> {
        let wind_state = checked_wind_memory(s)?;
        match Self::prepare_checked(
            def,
            wind_state,
            s,
            env,
            a,
            PHYSICS_DT,
            Some(raw_terrain),
            precomputed,
            span_factor,
        )? {
            PrepareOutcome::Ready(field, _, _) => Ok(field),
            PrepareOutcome::TerrainUnavailable { .. } => {
                match Self::prepare_inner(
                    def,
                    wind_state,
                    s,
                    env,
                    raw_terrain,
                    Some(raw_terrain),
                    a,
                    PHYSICS_DT,
                    false,
                    precomputed,
                    span_factor,
                )? {
                    PrepareOutcome::Ready(field, _, _) => Ok(field),
                    PrepareOutcome::TerrainUnavailable { .. } => {
                        Err(SimError::InvalidInput("wind sensor prepare terrain unavailable"))
                    }
                }
            }
        }
    }

    /// Prepare the immutable tick air field and provisional next wind memory once at tick start.
    pub(crate) fn prepare(
        def: &WindDisturbanceDefinition,
        wind_state: &WindDisturbanceState,
        s: &SimulationState,
        env: &EnvironmentSnapshot,
        a: &AircraftDefinition,
        dt: f64,
    ) -> Result<(Self, WindDisturbanceState, Geodetic), SimError> {
        match Self::prepare_checked(def, wind_state, s, env, a, dt, None, None, None)? {
            PrepareOutcome::Ready(field, next, geo) => Ok((field, next, geo)),
            PrepareOutcome::TerrainUnavailable { .. } => {
                Err(SimError::InvalidInput("wind ridge terrain not ready"))
            }
        }
    }

    /// Air velocity at the CG in ECEF. Matches legacy `wind_at` to the bit when disturbance is 0.
    #[inline]
    pub(crate) fn air_at_cg(&self, position: Vec3) -> Vec3 {
        let mean = mean_wind_ecef(position, &self.weather);
        if self.zero_disturbance {
            return mean;
        }
        let gust_ecef = rotate(self.attitude_0, self.dryden.linear_body_mps);
        let updraft_ecef = scale(self.down_0, -(self.ridge_updraft_mps + self.thermal_updraft_mps));
        add(mean, add(gust_ecef, updraft_ecef))
    }

    /// Body-frame gradient velocity `J r` rotated from tick-start attitude into current `attitude`.
    /// Subtracted from `v + omega x r` at each aerodynamic surface; zero when disturbance is 0.
    #[inline]
    pub(crate) fn gradient_body_at(&self, attitude: Quat, r_body_m: Vec3) -> Vec3 {
        if self.zero_disturbance {
            return [0.0; 3];
        }
        let [pg, qg, rg] = self.dryden.rotary_body_rad_s;
        let [rx, ry, _rz] = r_body_m;
        let grad_0 = [0.0, -rg * rx, qg * rx + pg * ry];
        if attitude == self.attitude_0 { grad_0 } else { unrotate(attitude, rotate(self.attitude_0, grad_0)) }
    }

    /// The gradient J itself in body axes at `attitude`, for the strips, which read it at each of
    /// their points (m7-strip-step5.md, item 5): its columns are [`Self::gradient_body_at`] of the
    /// axes. None when the disturbance is 0, so a still tick's strips do the arithmetic they do
    /// without a wind installation.
    pub(crate) fn gradient_body(&self, attitude: Quat) -> Option<Mat3> {
        if self.zero_disturbance {
            return None;
        }
        let [x, y, z] =
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|r| self.gradient_body_at(attitude, r));
        Some([x[0], y[0], z[0], x[1], y[1], z[1], x[2], y[2], z[2]])
    }

    /// Air velocity at the pitot probe in ECEF (`mean + R_0 (g + J r_pitot) + R_n (ridge + thermal)`).
    #[inline]
    pub(crate) fn air_at_pitot(&self, position: Vec3) -> Vec3 {
        let mean = mean_wind_ecef(position, &self.weather);
        if self.zero_disturbance {
            return mean;
        }
        let local_body = self.dryden.velocity_at(self.pitot_offset_body);
        let gust_ecef = rotate(self.attitude_0, local_body);
        let updraft_ecef = scale(self.down_0, -(self.ridge_updraft_mps + self.thermal_updraft_mps));
        add(mean, add(gust_ecef, updraft_ecef))
    }

    /// Derived observation frame for snapshots and diagnostics.
    pub(crate) fn frame(&self) -> WindDisturbanceFrame {
        WindDisturbanceFrame {
            linear_gust_body_mps: self.dryden.linear_body_mps,
            rotary_gust_body_rad_s: self.dryden.rotary_body_rad_s,
            ridge_updraft_mps: self.ridge_updraft_mps,
            thermal_updraft_mps: self.thermal_updraft_mps,
            noise_counter: self.noise_counter,
        }
    }
}

fn attach_wind_state(mut next: SimulationState, wind_state: WindDisturbanceState) -> SimulationState {
    match next.flight_model.as_mut() {
        Some(fm) => fm.wind = Some(wind_state),
        None => {
            next.flight_model = Some(FlightModelState { ground: None, wind: Some(wind_state), strips: None })
        }
    }
    next
}

/// Outcome of one engine wind tick: either committed state + derived wind frame, or a clean pause
/// waiting for a missing ridge terrain tile (zero noise consumed).
#[allow(clippy::large_enum_variant)]
pub(crate) enum WindStep {
    Advanced { state: SimulationState, ground_force: Option<Vec3>, wind_frame: WindDisturbanceFrame },
    TerrainUnavailable { lat: f64, lon: f64 },
}

/// Refuses a tick whose definition installs the ground model when no ground profile was admitted
/// for it, rather than running it without the ground (fail-closed; the lead's note (f) on step 7a,
/// bus `1d86eb00`). Today `installed` and `ground::live::installed` agree, so this can only trip
/// if they drift apart.
fn refuse_ground_definition_without_ground(
    a: &AircraftDefinition,
    ground: Option<&GroundHandlingDefinition>,
) -> Result<(), SimError> {
    if ground.is_none() && a.flight_model.as_ref().is_some_and(|m| m.ground.is_some()) {
        return Err(SimError::InvalidInput("ground installation"));
    }
    Ok(())
}

/// Advance one tick with a wind installation through `dynamics::advance_with_autopilot`,
/// preparing `TickAirField` once and committing `next_wind_state` only on `Ok` (zero clones of
/// `AircraftDefinition` or `SimulationState.flight_model`).
pub(crate) fn advance_with_wind(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
    wind: &WindDisturbanceDefinition,
    dt: f64,
    autopilot: bool,
) -> Result<SimulationState, SimError> {
    if !dt.is_finite() || dt <= 0.0 || dt > PHYSICS_DT + 1e-10 {
        return Err(SimError::InvalidTimestep);
    }
    let wind_state = checked_wind_memory(s)?;
    let ground = crate::ground::live::installed(a, s);
    refuse_ground_definition_without_ground(a, ground)?;
    let (field, next_wind_state, geo) = TickAirField::prepare(wind, wind_state, s, env, a, dt)?;
    let next = with_active_field(&field, || match ground {
        Some(profile) => crate::ground::live::advance_at_geo(s, c, env, a, profile, dt, autopilot, Some(geo)),
        None => crate::dynamics::advance_legacy_view(s, c, env, a, dt, autopilot, Some(geo)),
    })?;
    Ok(attach_wind_state(next, next_wind_state))
}

/// Advance one tick with a wind (and optional ground) installation for `SimulationEngine`,
/// returning the next state, optional M7 contact force, and derived wind frame — or
/// `WindStep::TerrainUnavailable` when a ridge stencil tile is not yet resident.
#[allow(clippy::too_many_arguments)]
pub(crate) fn advance_sensed_with_wind(
    s: &SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    raw_terrain: &dyn vfs_core::types::TerrainSampler,
    a: &AircraftDefinition,
    ground: Option<&GroundHandlingDefinition>,
    wind: &WindDisturbanceDefinition,
    dt: f64,
    autopilot: bool,
    precomputed: Option<(Geodetic, [Vec3; 3])>,
    span_factor: Option<f64>,
) -> Result<WindStep, SimError> {
    if !dt.is_finite() || dt <= 0.0 || dt > PHYSICS_DT + 1e-10 {
        return Err(SimError::InvalidTimestep);
    }
    let wind_state = checked_wind_memory(s)?;
    refuse_ground_definition_without_ground(a, ground)?;
    let (field, next_wind_state, geo) = match TickAirField::prepare_checked(
        wind,
        wind_state,
        s,
        env,
        a,
        dt,
        Some(raw_terrain),
        precomputed,
        span_factor,
    )? {
        PrepareOutcome::Ready(field, next, geo) => (field, next, geo),
        PrepareOutcome::TerrainUnavailable { lat, lon } => {
            return Ok(WindStep::TerrainUnavailable { lat, lon });
        }
    };
    let (next, force) = with_active_field(&field, || match ground {
        Some(profile) => {
            crate::ground::live::advance_sensed_at_geo(s, c, env, a, profile, dt, autopilot, Some(geo))
        }
        None => {
            crate::dynamics::advance_legacy_view(s, c, env, a, dt, autopilot, Some(geo)).map(|st| (st, None))
        }
    })?;
    Ok(WindStep::Advanced {
        state: attach_wind_state(next, next_wind_state),
        ground_force: force,
        wind_frame: field.frame(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        aerodynamics::evaluate_forces,
        aircraft::{trainer, trainer_with_systems},
        dynamics::pack,
        engine::{PauseReason, SimulationEngine},
        systems::SystemsInitialCondition,
        terrain::AnalyticTerrain,
        trim::{InitialCondition, create_state, create_state_with_systems},
        wind::profile,
    };
    use std::sync::Arc;
    use vfs_core::{
        flight_model::{FlightModelDefinition, GroundHandlingState, NoseSteeringState, WheelGroundState},
        math::dot,
        types::standard_weather,
    };

    fn ground_profile() -> GroundHandlingDefinition {
        mod gp {
            include!("../../../../docs/design/m7-ground-profile-revised.rs");
        }
        gp::ground_profile()
    }

    fn wind_only_aircraft(with_thermals: bool) -> AircraftDefinition {
        let mut wp = profile::wind_profile();
        if !with_thermals {
            wp.thermals = None;
        }
        let mut a = trainer_with_systems();
        a.flight_model = Some(FlightModelDefinition {
            schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
            model_id: WIND_MODEL_ID.into(),
            revision: 1,
            ground: None,
            wind: Some(wp),
            strips: None,
            provenance: profile::wind_provenance(),
        });
        a
    }

    fn ground_and_wind_aircraft() -> AircraftDefinition {
        let mut wp = profile::wind_profile();
        wp.thermals = None;
        let mut a = trainer_with_systems();
        a.flight_model = Some(FlightModelDefinition {
            schema_version: FLIGHT_MODEL_SCHEMA_VERSION,
            model_id: GROUND_WIND_MODEL_ID.into(),
            revision: 1,
            ground: Some(ground_profile()),
            wind: Some(wp),
            strips: None,
            provenance: profile::wind_provenance(),
        });
        a
    }

    fn ground_and_wind_engine(weather: Weather, seed: u32) -> (SimulationEngine, Controls) {
        let lat = 40.0 * DEG;
        let lon = -75.0 * DEG;
        let terrain = Arc::new(AnalyticTerrain::new(lat, lon, 0.0));
        let env = EnvironmentSnapshot { terrain, weather, utc: 1_793_545_200_000.0, turbulence_seed: seed };
        let ic = InitialCondition {
            lat,
            lon,
            altitude_msl: 1.35,
            heading: 0.0,
            fuel: Some(144.0),
            ..Default::default()
        };
        let systems_aircraft = trainer_with_systems();
        let (mut state, mut controls) =
            create_state_with_systems(&systems_aircraft, &env, &ic, 0.0, SystemsInitialCondition::Running)
                .unwrap();
        state.velocity = [0.0; 3];
        state.wheels = [0.0; 3];
        controls.throttle = 0.0;
        controls.brake_left = 1.0;
        controls.brake_right = 1.0;

        let aircraft = ground_and_wind_aircraft();
        let gp = ground_profile();
        let steering = gp.steering.as_ref().unwrap();
        state.flight_model = Some(FlightModelState {
            ground: Some(GroundHandlingState {
                wheels: aircraft
                    .gear
                    .iter()
                    .map(|g| WheelGroundState {
                        gear_id: g.id.clone(),
                        tire_sticking: false,
                        brake_holding: false,
                    })
                    .collect(),
                steering: Some(NoseSteeringState {
                    gear_id: steering.gear_id.clone(),
                    linkage_angle_rad: 0.0,
                    caster_angle_rad: 0.0,
                    caster_rate_rad_s: 0.0,
                }),
                roughness_chart: None,
            }),
            wind: Some(WindDisturbanceState::default()),
            strips: None,
        });
        let mut engine = SimulationEngine::from_state(env, state, controls, aircraft).unwrap();
        engine.paused = false;
        (engine, controls)
    }

    fn state_bits(s: &SimulationState) -> Vec<u64> {
        let mut bits = Vec::with_capacity(28);
        bits.push(s.time.to_bits());
        for v in pack(s) {
            bits.push(v.to_bits());
        }
        bits.push(u64::from(s.contact_mode));
        bits.push(u64::from(s.crashed));
        bits
    }

    #[test]
    fn gate2_full_flight_zero_intensity_matches_legacy_to_the_bit() {
        let lat = 40.0 * DEG;
        let lon = -75.0 * DEG;
        let weather = Weather {
            wind_direction: 240.0,
            wind_speed: 8.0,
            gust: 8.0,
            turbulence: 0.0,
            ..standard_weather()
        };
        let env = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(lat, lon, 0.0)),
            weather,
            utc: 1_793_545_200_000.0,
            turbulence_seed: 172,
        };
        let ic = InitialCondition {
            lat,
            lon,
            altitude_msl: 500.0,
            airspeed: 50.0,
            heading: 0.0,
            ..Default::default()
        };
        let legacy_aircraft = trainer_with_systems();
        let (legacy_state, controls) =
            create_state_with_systems(&legacy_aircraft, &env, &ic, 0.0, SystemsInitialCondition::Running)
                .unwrap();

        let wind_aircraft = wind_only_aircraft(false);
        let mut wind_state = legacy_state.clone();
        wind_state.flight_model = Some(FlightModelState {
            ground: None,
            wind: Some(WindDisturbanceState::default()),
            strips: None,
        });

        let mut eng_legacy =
            SimulationEngine::from_state(env.clone(), legacy_state, controls, legacy_aircraft).unwrap();
        let mut eng_wind = SimulationEngine::from_state(env, wind_state, controls, wind_aircraft).unwrap();
        eng_legacy.paused = false;
        eng_wind.paused = false;

        let zero_bits = 0.0_f64.to_bits();
        for tick in 1..=120u64 {
            eng_legacy.step().unwrap();
            eng_wind.step().unwrap();
            assert_eq!(
                state_bits(&eng_wind.state),
                state_bits(&eng_legacy.state),
                "tick {tick}: zero-intensity wind flight diverged from legacy bits"
            );
            assert_eq!(
                serde_json::to_vec(&eng_wind.state.systems).unwrap(),
                serde_json::to_vec(&eng_legacy.state.systems).unwrap(),
                "tick {tick}: systems memory diverged from legacy bits"
            );
            let wm = eng_wind.state.flight_model.as_ref().unwrap().wind.unwrap();
            assert_eq!(wm.noise_counter, tick);
            for s in [
                wm.u_state,
                wm.v_state[0],
                wm.v_state[1],
                wm.w_state[0],
                wm.w_state[1],
                wm.p_state,
                wm.q_state,
                wm.r_state,
            ] {
                assert_eq!(s.to_bits(), zero_bits);
            }
        }
    }

    #[test]
    fn gate4_noise_advances_only_on_accepted_ticks_and_is_substep_invariant() {
        let ground_guard = crate::ground::live::Admit::new();
        let weather = Weather {
            wind_direction: 270.0,
            wind_speed: 6.0,
            gust: 6.0,
            turbulence: 2.0 / 3.0,
            ..standard_weather()
        };

        // 1) Baseline uninterrupted 60-tick run.
        let (mut eng_base, _) = ground_and_wind_engine(weather, 4242);
        for t in 1..=60u64 {
            eng_base.step().unwrap();
            let wm = eng_base.state.flight_model.as_ref().unwrap().wind.unwrap();
            assert_eq!(wm.noise_counter, t);
            assert_eq!(eng_base.ticks() as u64, t);
        }

        // 2) Failed tick (injected ground solve fault at tick 15) + retry matches uninterrupted run to the bit.
        let (mut eng_retry, _) = ground_and_wind_engine(weather, 4242);
        for _ in 0..15 {
            eng_retry.step().unwrap();
        }
        let state_before_fault = eng_retry.state.clone();
        ground_guard.fault_at_substep(Some(2));
        eng_retry.step().unwrap();
        assert!(eng_retry.paused);
        assert!(matches!(
            eng_retry.pause_reason,
            Some(PauseReason::GroundSolveFailed { tick: 15, substep: 2, .. })
        ));
        assert_eq!(eng_retry.ticks(), 15);
        assert_eq!(
            serde_json::to_vec(&eng_retry.state).unwrap(),
            serde_json::to_vec(&state_before_fault).unwrap(),
            "failed tick must commit nothing (state and noise_counter unchanged)"
        );
        ground_guard.fault_at_substep(None);
        eng_retry.paused = false;
        while eng_retry.ticks() < 60 {
            eng_retry.step().unwrap();
        }
        assert_eq!(
            serde_json::to_vec(&eng_retry.state).unwrap(),
            serde_json::to_vec(&eng_base.state).unwrap(),
            "failed tick + retry must match uninterrupted flight to the bit"
        );

        // 3) Paused for 20 steps after tick 20, then resumed -> matches uninterrupted run to the bit.
        let (mut eng_pause, _) = ground_and_wind_engine(weather, 4242);
        for _ in 0..20 {
            eng_pause.step().unwrap();
        }
        eng_pause.paused = true;
        for _ in 0..20 {
            eng_pause.step().unwrap();
            assert_eq!(eng_pause.ticks(), 20);
            assert_eq!(eng_pause.state.flight_model.as_ref().unwrap().wind.unwrap().noise_counter, 20);
        }
        eng_pause.paused = false;
        while eng_pause.ticks() < 60 {
            eng_pause.step().unwrap();
        }
        assert_eq!(
            serde_json::to_vec(&eng_pause.state).unwrap(),
            serde_json::to_vec(&eng_base.state).unwrap(),
            "paused + resumed flight must match uninterrupted flight to the bit"
        );

        // 4) 4 vs 8 contact substeps draw the exact same noise at every tick (0..30).
        let (mut eng_4, _) = ground_and_wind_engine(weather, 9001);
        let (mut eng_8, _) = ground_and_wind_engine(weather, 9001);
        let mut counters_4 = Vec::with_capacity(30);
        let mut counters_8 = Vec::with_capacity(30);
        ground_guard.set_contact_substeps(4);
        for _ in 0..30 {
            let c_before = eng_4.state.flight_model.as_ref().unwrap().wind.unwrap().noise_counter;
            eng_4.step().unwrap();
            counters_4.push((c_before, white_noise_quad(9001, c_before, PHYSICS_DT).map(f64::to_bits)));
        }
        ground_guard.set_contact_substeps(8);
        for _ in 0..30 {
            let c_before = eng_8.state.flight_model.as_ref().unwrap().wind.unwrap().noise_counter;
            eng_8.step().unwrap();
            counters_8.push((c_before, white_noise_quad(9001, c_before, PHYSICS_DT).map(f64::to_bits)));
        }
        ground_guard.set_contact_substeps(4);
        assert_eq!(counters_4, counters_8, "4 and 8 contact substeps must draw identical noise every tick");
        assert_eq!(eng_4.state.flight_model.as_ref().unwrap().wind.unwrap().noise_counter, 30);
        assert_eq!(eng_8.state.flight_model.as_ref().unwrap().wind.unwrap().noise_counter, 30);
    }

    #[test]
    fn gate5_no_double_counting_and_pitot_reads_field_at_pitot() {
        let lat = 40.0 * DEG;
        let lon = -75.0 * DEG;
        let weather = Weather { wind_speed: 0.0, gust: 0.0, turbulence: 0.0, ..standard_weather() };
        let env = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(lat, lon, 0.0)),
            weather,
            utc: 1_793_545_200_000.0,
            turbulence_seed: 172,
        };
        let ic = InitialCondition {
            lat,
            lon,
            altitude_msl: 1000.0,
            airspeed: 50.0,
            heading: 0.0,
            ..Default::default()
        };
        let a = trainer();
        let state = create_state(&a, &env, &ic, 0.0).unwrap();
        let controls = Controls::default();
        let geo = from_ecef(state.position);
        let down_0 = ned_basis(geo.lat, geo.lon)[2];
        let cg = mass_properties(&a, state.fuel).cg;
        let base_force = evaluate_forces(&state, &controls, &env, &a).unwrap();

        // Helper: evaluate aerodynamic moment with ONLY a single surface modified by an equivalent
        // linear air velocity at that surface (verifying zero extra rate-perturbation path).
        let eval_with_single_rotary = |rot: [f64; 3]| -> [f64; 3] {
            let field = TickAirField::synthetic(
                weather,
                state.attitude,
                down_0,
                DrydenOutput { linear_body_mps: [0.0; 3], rotary_body_rad_s: rot },
                0.0,
                0.0,
                [0.0; 3],
            );
            with_active_field(&field, || evaluate_forces(&state, &controls, &env, &a).unwrap().moment)
        };

        // Helper: compute exact expected moment from a single surface with shifted linear air
        // velocity by summing single-surface differences on 1-surface aircraft clones? Better:
        // evaluate an aircraft with each surface's local velocity perturbed by -J*r directly via
        // linear gust g_surf = J*r on a 1-surface delta against base!
        let expected_moment_from_linear_gusts = |rot: [f64; 3]| -> [f64; 3] {
            let [pg, qg, rg] = rot;
            let mut total_delta = [0.0f64; 3];
            for (idx, surf) in a.surfaces.iter().enumerate() {
                let r = sub(surf.position, cg);
                let g_surf = [0.0, -rg * r[0], qg * r[0] + pg * r[1]];
                // Isolate this surface alone by zeroing other surfaces' areas.
                let mut single = a.clone();
                for (j, s_j) in single.surfaces.iter_mut().enumerate() {
                    if j != idx {
                        s_j.area = 0.0;
                    }
                }
                let f0 = evaluate_forces(&state, &controls, &env, &single).unwrap().moment;
                // Apply g_surf as a pure linear gust (rotary = 0) to that surface.
                // Note: for the tail, downwash depends on CG alpha (which stays unchanged when
                // only rotary gradients act, since g_cg == 0). For wings and fin, downwash is unused.
                // For the tail, applying pure linear gust at CG would ALSO alter CG alpha (downwash),
                // so we test tail via direct surface local-velocity formula below and wings/fin via
                // linear gust!
                if surf.kind != vfs_core::types::SurfaceKind::Tail {
                    let field_lin = TickAirField::synthetic(
                        weather,
                        state.attitude,
                        down_0,
                        DrydenOutput { linear_body_mps: g_surf, rotary_body_rad_s: [0.0; 3] },
                        0.0,
                        0.0,
                        [0.0; 3],
                    );
                    let f1 = with_active_field(&field_lin, || {
                        evaluate_forces(&state, &controls, &env, &single).unwrap().moment
                    });
                    for k in 0..3 {
                        total_delta[k] += f1[k] - f0[k];
                    }
                }
            }
            add(base_force.moment, total_delta)
        };

        // 1) p_g alone (only affects wings, since tail and fin have r_y == 0).
        let m_p = eval_with_single_rotary([0.15, 0.0, 0.0]);
        let exp_p = expected_moment_from_linear_gusts([0.15, 0.0, 0.0]);
        assert!(m_p[0] - base_force.moment[0] > 100.0, "positive p_g must roll right wing down (+L)");
        let rel_p = (m_p[0] - exp_p[0]).abs() / (m_p[0] - base_force.moment[0]).abs();
        assert!(
            rel_p < 1e-12,
            "Gate 5 p_g double-count check failed: got={} exp={} rel={rel_p:.3e}",
            m_p[0],
            exp_p[0]
        );

        // 2) r_g alone (only affects fin; use gliding state rpm = 0 so applying linear v_g at CG
        // does not perturb propeller advance ratio / propwash on the fin).
        let mut s_glide = state.clone();
        s_glide.rpm = 0.0;
        let base_glide = evaluate_forces(&s_glide, &controls, &env, &a).unwrap();
        let field_r = TickAirField::synthetic(
            weather,
            s_glide.attitude,
            down_0,
            DrydenOutput { linear_body_mps: [0.0; 3], rotary_body_rad_s: [0.0, 0.0, 0.10] },
            0.0,
            0.0,
            [0.0; 3],
        );
        let m_r =
            with_active_field(&field_r, || evaluate_forces(&s_glide, &controls, &env, &a).unwrap().moment);
        let rx_fin = a.surfaces[3].position[0] - cg[0];
        let mut fin_only = a.clone();
        for (j, s_j) in fin_only.surfaces.iter_mut().enumerate() {
            if j != 3 {
                s_j.area = 0.0;
            }
        }
        let f_fin0 = evaluate_forces(&s_glide, &controls, &env, &fin_only).unwrap().moment;
        let field_r_lin = TickAirField::synthetic(
            weather,
            s_glide.attitude,
            down_0,
            DrydenOutput { linear_body_mps: [0.0, -0.10 * rx_fin, 0.0], rotary_body_rad_s: [0.0; 3] },
            0.0,
            0.0,
            [0.0; 3],
        );
        let f_fin1 = with_active_field(&field_r_lin, || {
            evaluate_forces(&s_glide, &controls, &env, &fin_only).unwrap().moment
        });
        let exp_r_z = base_glide.moment[2] + (f_fin1[2] - f_fin0[2]);
        let rel_r = (m_r[2] - exp_r_z).abs() / (m_r[2] - base_glide.moment[2]).abs();
        assert!(
            rel_r < 1e-12,
            "Gate 5 r_g double-count check failed: got={} exp={exp_r_z} rel={rel_r:.3e}",
            m_r[2]
        );

        // 3) q_g alone: on wings-only (rpm = 0 so CG tas does not perturb thrust/propwash),
        // both wing halves share r_x = 0.12 - cg_x, so q_g matches a uniform linear w_g = q_g * rx_wing
        // to machine precision.
        let mut wings_only = a.clone();
        wings_only.surfaces.retain(|s| s.kind == vfs_core::types::SurfaceKind::Wing);
        let f_w_base = evaluate_forces(&s_glide, &controls, &env, &wings_only).unwrap().moment;
        let field_q = TickAirField::synthetic(
            weather,
            s_glide.attitude,
            down_0,
            DrydenOutput { linear_body_mps: [0.0; 3], rotary_body_rad_s: [0.0, 0.10, 0.0] },
            0.0,
            0.0,
            [0.0; 3],
        );
        let m_q_w = with_active_field(&field_q, || {
            evaluate_forces(&s_glide, &controls, &env, &wings_only).unwrap().moment
        });
        let rx_wing = a.surfaces[0].position[0] - cg[0];
        let field_q_wing_lin = TickAirField::synthetic(
            weather,
            s_glide.attitude,
            down_0,
            DrydenOutput { linear_body_mps: [0.0, 0.0, 0.10 * rx_wing], rotary_body_rad_s: [0.0; 3] },
            0.0,
            0.0,
            [0.0; 3],
        );
        let m_q_w_exp = with_active_field(&field_q_wing_lin, || {
            evaluate_forces(&s_glide, &controls, &env, &wings_only).unwrap().moment
        });
        let rel_q_w = (m_q_w[1] - m_q_w_exp[1]).abs() / (m_q_w[1] - f_w_base[1]).abs().max(1.0);
        assert!(rel_q_w < 1e-12, "Gate 5 q_g wing check failed: rel={rel_q_w:.3e}");

        // Full aircraft with tail: positive q_g pitches nose down (-M), and isolated tail matches
        // equivalent tail vertical velocity shift to < 1e-11 (no double counting).
        let m_q_full =
            with_active_field(&field_q, || evaluate_forces(&s_glide, &controls, &env, &a).unwrap().moment);
        let tail_moment_delta_q = (m_q_full[1] - base_glide.moment[1]) - (m_q_w[1] - f_w_base[1]);
        assert!(
            tail_moment_delta_q < -100.0,
            "positive q_g (downward gust ramping up -> less downward air at tail -> more tail lift) must pitch nose down (-M): {tail_moment_delta_q}"
        );
        // Check exact sign and magnitude by shifting omega[1] on a tail-only check? Better:
        // at tail (r_y = 0, r_z ~= 0), (omega_y * r_x) produces local[2] = -omega_y * r_x!
        // With q_g > 0, local[2] -= q_g * r_x, which is IDENTICAL to adding +q_g to omega_y ONLY at
        // the tail's velocity (without prop gyroscopic coupling cross(omega, J_prop))!
        // Zeroing prop_inertia isolates pure aerodynamic tail velocity:
        let mut tail_only = a.clone();
        tail_only.prop_inertia = 1e-15; // negligible gyro term
        for s_i in &mut tail_only.surfaces {
            if s_i.kind != vfs_core::types::SurfaceKind::Tail {
                s_i.area = 0.0;
            }
        }
        let m_tail_q = with_active_field(&field_q, || {
            evaluate_forces(&state, &controls, &env, &tail_only).unwrap().moment
        });
        // Check against shifting omega[1] += 0.10 (note tail r_z = 0.05 - cg_z != 0 gives tiny
        // local[0] shift; zero tail r_z to match exact vertical-only shift!):
        tail_only.surfaces[2].position[2] = cg[2];
        let m_tail_q_flat = with_active_field(&field_q, || {
            evaluate_forces(&state, &controls, &env, &tail_only).unwrap().moment
        });
        let mut s_omega_q = state.clone();
        s_omega_q.omega[1] += 0.10;
        let m_tail_omega_flat = evaluate_forces(&s_omega_q, &controls, &env, &tail_only).unwrap().moment;
        let rel_tail_q = (m_tail_q_flat[1] - m_tail_omega_flat[1]).abs() / m_tail_q[1].abs().max(1.0);
        assert!(
            rel_tail_q < 1e-11,
            "Gate 5 q_g tail no-double-count check failed: q_field={} equiv_omega={} rel={rel_tail_q:.3e}",
            m_tail_q_flat[1],
            m_tail_omega_flat[1]
        );

        // 4) Pitot airspeed reads the field at the pitot position (not CG).
        let sys_a = trainer_with_systems();
        let (sys_s, sys_c) =
            create_state_with_systems(&sys_a, &env, &ic, 0.0, SystemsInitialCondition::Running).unwrap();
        let pitot_offset = sub([0.12, -2.65, -0.75], mass_properties(&sys_a, sys_s.fuel).cg);
        let field_pitot = TickAirField::synthetic(
            weather,
            sys_s.attitude,
            down_0,
            DrydenOutput { linear_body_mps: [3.0, 0.0, 0.0], rotary_body_rad_s: [0.50, -0.25, 0.20] },
            0.0,
            0.0,
            pitot_offset,
        );
        let mut out_s = sys_s.clone();
        out_s.time += PHYSICS_DT;
        with_active_field(&field_pitot, || {
            crate::systems::finish(&sys_s, &mut out_s, &sys_c, &env, &sys_a, PHYSICS_DT, false).unwrap();
        });
        let p_got = out_s.systems.as_ref().unwrap().pitot_static.unwrap().pitot_pressure_pa;
        let p_old = sys_s.systems.as_ref().unwrap().pitot_static.unwrap().pitot_pressure_pa;
        let air_pitot = field_pitot.air_at_pitot(out_s.position);
        let air_cg = field_pitot.air_at_cg(out_s.position);
        let speed_pitot = norm(sub(out_s.velocity, air_pitot));
        let speed_cg = norm(sub(out_s.velocity, air_cg));
        assert!((speed_pitot - speed_cg).abs() > 0.01, "pitot and CG airspeeds must differ under gradient");

        let msl = geo.altitude - env.terrain.geoid(geo.lat, geo.lon);
        let atm = crate::atmosphere::isa_with_qnh(msl, env.weather.temperature_delta, env.weather.qnh);
        let impact = |spd: f64| {
            let mach = spd / atm.sound_speed;
            atm.pressure * (fdlibm::pow(1.0 + 0.2 * mach * mach, 3.5) - 1.0)
        };
        let tau = sys_a.systems.as_ref().unwrap().pitot_static.unwrap().line_response_time_s;
        let k_lag = 1.0 - fdlibm::exp(-PHYSICS_DT / tau);
        let p_exp_pitot = p_old + (atm.pressure + impact(speed_pitot) - p_old) * k_lag;
        let p_exp_cg = p_old + (atm.pressure + impact(speed_cg) - p_old) * k_lag;
        assert!(
            (p_got - p_exp_pitot).abs() / p_exp_pitot < 1e-12,
            "Gate 5 pitot pressure mismatch: got={p_got} exp_pitot={p_exp_pitot}"
        );
        assert!(
            (p_got - p_exp_cg).abs() > 1e-3,
            "Gate 5 pitot pressure should differ from CG pressure: got={p_got} cg={p_exp_cg}"
        );
    }

    #[test]
    fn gate6_convection_floor_and_60s_parked_on_brakes_in_moderate_turbulence() {
        let calm = Weather {
            wind_direction: 270.0,
            wind_speed: 0.0,
            gust: 0.0,
            turbulence: 0.0,
            ..standard_weather()
        };
        let (mut engine, _) = ground_and_wind_engine(calm, 172);

        // Settle onto struts at rest in calm air (2 s = 240 ticks) so the 60 s Gate 6 window
        // starts genuinely parked on brakes (not mid-drop from START_HEIGHT_M).
        for _ in 0..240 {
            engine.step().unwrap();
            assert!(!engine.paused && !engine.state.crashed);
        }
        {
            let gm = engine.state.flight_model.as_ref().unwrap().ground.as_ref().unwrap();
            for w in &gm.wheels {
                if w.gear_id != "nose" {
                    assert!(w.tire_sticking && w.brake_holding, "settled parked state must hold brakes");
                }
            }
        }

        // Enable moderate turbulence (W20 = 30 kt) in calm mean air and verify V_min = 5.0 m/s.
        engine.environment.weather.turbulence = 2.0 / 3.0;
        let wp = engine.aircraft.flight_model.as_ref().unwrap().wind.as_ref().unwrap();
        let ws = engine.state.flight_model.as_ref().unwrap().wind.as_ref().unwrap();
        let (field0, _, _) =
            TickAirField::prepare(wp, ws, &engine.state, &engine.environment, &engine.aircraft, PHYSICS_DT)
                .unwrap();
        assert_eq!(field0.v_conv_mps, 5.0);

        let start_counter = ws.noise_counter;
        let p_start = engine.state.position;
        let geo0 = from_ecef(p_start);
        let [n0, e0, _d0] = ned_basis(geo0.lat, geo0.lon);

        let mut max_drift_m = 0.0f64;
        let mut max_speed_mps = 0.0f64;
        let mut tire_slid_ticks = 0usize;
        let mut brake_slid_ticks = 0usize;
        let total_ticks = 60 * 120; // 60 s at 120 Hz = 7,200 ticks

        for tick in 1..=total_ticks {
            engine.step().unwrap();
            assert!(
                !engine.paused,
                "Gate 6: solver failed / paused at tick {tick}: {:?}",
                engine.pause_reason
            );
            assert!(!engine.state.crashed, "Gate 6: aircraft crashed at tick {tick}");
            let fm = engine.state.flight_model.as_ref().unwrap();
            assert_eq!(fm.wind.unwrap().noise_counter, start_counter + tick as u64);

            let offset = sub(engine.state.position, p_start);
            let drift = (dot(offset, n0).powi(2) + dot(offset, e0).powi(2)).sqrt();
            let speed = norm(engine.state.velocity);
            max_drift_m = max_drift_m.max(drift);
            max_speed_mps = max_speed_mps.max(speed);

            let gm = fm.ground.as_ref().unwrap();
            for w in &gm.wheels {
                if w.gear_id != "nose" {
                    if !w.tire_sticking {
                        tire_slid_ticks += 1;
                    }
                    if !w.brake_holding {
                        brake_slid_ticks += 1;
                    }
                }
            }
        }
        eprintln!(
            "Gate 6 PASS (60 s parked on brakes at idle in moderate turbulence, V_min=5 m/s): \
             7200/7200 solves converged, tire_slid={tire_slid_ticks}, brake_slid={brake_slid_ticks}, \
             max_cg_drift={max_drift_m:.5} m, max_cg_speed={max_speed_mps:.5} m/s"
        );
        assert_eq!(tire_slid_ticks, 0, "Gate 6: braked main tire slid on {tire_slid_ticks} wheel-ticks");
        assert_eq!(brake_slid_ticks, 0, "Gate 6: brake slipped on {brake_slid_ticks} wheel-ticks");
    }

    /// Step 3 review R1: airborne at 300 m AGL with ridge installed and one downwind stencil probe
    /// unready -> engine pauses with `PauseReason::TerrainUnavailable`, leaving state and
    /// `noise_counter` unchanged; marking the tile ready and resuming matches an uninterrupted
    /// flight to the exact bit.
    #[test]
    fn gate7_engine_missing_ridge_tile_pauses_and_resumes_to_the_bit() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use vfs_core::{
            geodesy::to_ecef,
            types::{TerrainSample, TerrainSampler},
        };

        #[derive(Debug)]
        struct SplitRidgeTerrain {
            base: AnalyticTerrain,
            origin: Vec3,
            east: Vec3,
            east_ready: AtomicBool,
        }
        impl TerrainSampler for SplitRidgeTerrain {
            fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
                let mut s = self.base.sample(lat, lon);
                let x = dot(sub(to_ecef(lat, lon, 0.0), self.origin), self.east);
                s.tile_key = if x > 200.0 { "downwind-ridge-tile".into() } else { "aircraft-tile".into() };
                s
            }
            fn ready(&self, lat: f64, lon: f64) -> bool {
                let x = dot(sub(to_ecef(lat, lon, 0.0), self.origin), self.east);
                if x > 200.0 { self.east_ready.load(Ordering::SeqCst) } else { true }
            }
            fn geoid(&self, lat: f64, lon: f64) -> f64 {
                self.base.geoid(lat, lon)
            }
            fn replay_identity(&self, lat: f64, lon: f64) -> Option<String> {
                self.base.replay_identity(lat, lon)
            }
        }

        let lat = 40.0 * DEG;
        let lon = -75.0 * DEG;
        let [_n, e, _d] = ned_basis(lat, lon);
        let origin = to_ecef(lat, lon, 0.0);
        let weather = Weather {
            wind_direction: 270.0,
            wind_speed: 12.0,
            gust: 16.0,
            turbulence: 2.0 / 3.0,
            ..standard_weather()
        };
        let make = || {
            let terrain = Arc::new(SplitRidgeTerrain {
                base: AnalyticTerrain::sloped(lat, lon, 0.0, 0.0, 0.15),
                origin,
                east: e,
                east_ready: AtomicBool::new(true),
            });
            let env = EnvironmentSnapshot {
                terrain: terrain.clone(),
                weather,
                utc: 1_793_545_200_000.0,
                turbulence_seed: 172,
            };
            let ic = InitialCondition {
                lat,
                lon,
                altitude_msl: 300.0,
                airspeed: 45.0,
                heading: 90.0 * DEG,
                fuel: Some(144.0),
                ..Default::default()
            };
            let sys = trainer_with_systems();
            let (mut st, mut ctrl) =
                create_state_with_systems(&sys, &env, &ic, 0.03, SystemsInitialCondition::Running).unwrap();
            ctrl.throttle = 0.7;
            st.flight_model = Some(FlightModelState {
                ground: None,
                wind: Some(WindDisturbanceState::default()),
                strips: None,
            });
            let mut eng = SimulationEngine::from_state(env, st, ctrl, wind_only_aircraft(false)).unwrap();
            eng.paused = false;
            (eng, terrain)
        };

        let (mut ref_eng, _) = make();
        for _ in 0..40 {
            ref_eng.step().unwrap();
        }

        let (mut test_eng, terrain) = make();
        for tick in 0..40 {
            if tick == 10 {
                terrain.east_ready.store(false, Ordering::SeqCst);
                let before_bits = state_bits(&test_eng.state);
                let before_wind = test_eng.state.flight_model.as_ref().unwrap().wind.unwrap();
                let snap = test_eng.step().unwrap();
                assert!(snap.paused, "must pause when downwind stencil probe is unready");
                assert_eq!(
                    test_eng.pause_reason,
                    Some(PauseReason::TerrainUnavailable { tile_key: "downwind-ridge-tile".into() })
                );
                assert_eq!(test_eng.ticks(), 10);
                assert_eq!(state_bits(&test_eng.state), before_bits);
                assert_eq!(test_eng.state.flight_model.as_ref().unwrap().wind.unwrap(), before_wind);
                terrain.east_ready.store(true, Ordering::SeqCst);
                test_eng.paused = false;
            }
            test_eng.step().unwrap();
        }
        assert_eq!(state_bits(&test_eng.state), state_bits(&ref_eng.state));
        assert_eq!(test_eng.state.flight_model, ref_eng.state.flight_model);
    }

    /// Step 3 review R2 & N3: under a wind installation (BOTH wind-only and ground+wind arms),
    /// `SimulationEngine::sensors` reads the next-tick `TickAirField` (Option a) rather than legacy
    /// `aerodynamics::wind_at`; and public `evaluate_forces` continues to refuse wind installations.
    #[test]
    fn gate5_sensors_read_tick_field_not_legacy_wind_for_wind_and_ground_wind() {
        let lat = 40.0 * DEG;
        let lon = -75.0 * DEG;
        // High turbulence + gust spread where legacy `wind_at` (gust swell + 3 m/s sine wave)
        // differs sharply from `TickAirField`.
        let weather = Weather {
            wind_direction: 270.0,
            wind_speed: 10.0,
            gust: 18.0,
            turbulence: 2.0 / 3.0,
            ..standard_weather()
        };

        for (label, with_ground) in [("wind-only", false), ("ground+wind", true)] {
            let terrain = Arc::new(AnalyticTerrain::new(lat, lon, 0.0));
            let env = EnvironmentSnapshot {
                terrain: terrain.clone(),
                weather,
                utc: 1_793_545_200_000.0,
                turbulence_seed: 172,
            };
            let ic = InitialCondition {
                lat,
                lon,
                altitude_msl: 800.0,
                airspeed: 48.0,
                heading: 45.0 * DEG,
                fuel: Some(144.0),
                ..Default::default()
            };
            let sys = trainer_with_systems();
            let (mut st, mut ctrl) =
                create_state_with_systems(&sys, &env, &ic, 0.03, SystemsInitialCondition::Running).unwrap();
            ctrl.throttle = 0.7;
            let aircraft = if with_ground { ground_and_wind_aircraft() } else { wind_only_aircraft(false) };
            let ground_mem = with_ground.then(|| {
                let gp = ground_profile();
                let steering = gp.steering.as_ref().unwrap();
                GroundHandlingState {
                    wheels: aircraft
                        .gear
                        .iter()
                        .map(|g| WheelGroundState {
                            gear_id: g.id.clone(),
                            tire_sticking: false,
                            brake_holding: false,
                        })
                        .collect(),
                    steering: Some(NoseSteeringState {
                        gear_id: steering.gear_id.clone(),
                        linkage_angle_rad: 0.0,
                        caster_angle_rad: 0.0,
                        caster_rate_rad_s: 0.0,
                    }),
                    roughness_chart: None,
                }
            });
            st.flight_model = Some(FlightModelState {
                ground: ground_mem,
                wind: Some(WindDisturbanceState::default()),
                strips: None,
            });

            // Public evaluate_forces must refuse wind installations (fail closed).
            assert!(
                evaluate_forces(&st, &ctrl, &env, &aircraft).is_err(),
                "{label}: public evaluate_forces must refuse wind installation"
            );

            let mut eng = SimulationEngine::from_state(env, st, ctrl, aircraft.clone()).unwrap();
            eng.paused = false;
            // Advance 15 ticks (~0.125 s) so both Dryden states and legacy sine/swell are non-trivial.
            for _ in 0..15 {
                eng.step().unwrap();
            }
            let snap = eng.snapshot().unwrap();
            let wind_def = aircraft.flight_model.as_ref().unwrap().wind.as_ref().unwrap();
            let expected_field = TickAirField::prepare_for_sensors(
                wind_def,
                &eng.state,
                &eng.environment,
                terrain.as_ref(),
                &aircraft,
                None,
                None,
            )
            .unwrap();
            let expected_tas = norm(sub(eng.state.velocity, expected_field.air_at_cg(eng.state.position)));
            let legacy_wind =
                crate::aerodynamics::wind_at(&eng.environment, eng.state.time, eng.state.position);
            let legacy_tas = norm(sub(eng.state.velocity, legacy_wind));

            let err = (snap.sensors.tas - expected_tas).abs();
            let legacy_diff = (snap.sensors.tas - legacy_tas).abs();
            assert!(
                err < 1e-12,
                "{label}: sensors.tas ({}) must match TickAirField ({expected_tas}), err={err:.3e}",
                snap.sensors.tas
            );
            assert!(
                legacy_diff > 0.1,
                "{label}: sensors.tas ({}) must differ from legacy wind_at ({legacy_tas}), diff={legacy_diff:.3e}",
                snap.sensors.tas
            );
        }
    }

    /// Note (f) on step 7a: with the ground in the definition, both wind advances refuse a tick
    /// that the ground model can't take, instead of running it on the legacy view without the
    /// ground; with the ground admitted, both advance (the control).
    #[test]
    fn a_ground_definition_without_its_ground_is_refused_not_run_without_it() {
        let (engine, controls) = ground_and_wind_engine(standard_weather(), 7);
        let (a, env) = (&engine.aircraft, &engine.environment);
        let wind = installed(a, &engine.state).unwrap();
        let profile = crate::ground::live::installed(a, &engine.state).unwrap();
        let terrain = env.terrain.as_ref();
        let sensed = |s: &SimulationState, ground| {
            advance_sensed_with_wind(
                s, &controls, env, terrain, a, ground, wind, PHYSICS_DT, false, None, None,
            )
        };

        assert!(advance_with_wind(&engine.state, &controls, env, a, wind, PHYSICS_DT, false).is_ok());
        assert!(matches!(sensed(&engine.state, Some(profile)), Ok(WindStep::Advanced { .. })));

        let mut stripped = engine.state.clone();
        stripped.flight_model.as_mut().unwrap().ground = None;
        assert!(crate::ground::live::installed(a, &stripped).is_none());
        let refused =
            |r: Result<(), SimError>| matches!(r, Err(SimError::InvalidInput("ground installation")));
        assert!(refused(
            advance_with_wind(&stripped, &controls, env, a, wind, PHYSICS_DT, false).map(|_| ())
        ));
        assert!(refused(sensed(&engine.state, None).map(|_| ())));
    }
}
