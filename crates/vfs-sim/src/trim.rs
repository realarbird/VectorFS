//! Source-compatible damped nonlinear trim, without external state changes.
use crate::{
    aerodynamics::wind_at,
    atmosphere::{isa_with_qnh, true_airspeed},
    dynamics::derivatives,
    error::SimError,
    types::*,
};
use vfs_core::{fdlibm::oracle as fdlibm, geodesy::*, math::*};
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitialCondition {
    pub lat: f64,
    pub lon: f64,
    pub altitude_msl: f64,
    pub heading: f64,
    pub airspeed: f64,
    pub fuel: Option<f64>,
    pub flight_path: Option<f64>,
}
#[derive(Debug, Clone)]
pub struct TrimResult {
    pub state: SimulationState,
    pub controls: Controls,
    pub residual: f64,
    pub iterations: u32,
}
/// A state at `p`, at 2,400 RPM, with its flight model's memory. A caller that then changes the state
/// or its engine on an aircraft with the strips calls [`settle_strips`] last.
pub fn create_state(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
    alpha: f64,
) -> Result<SimulationState, SimError> {
    let mut state = unsettled_state(a, env, p, alpha)?;
    settle_strips(a, env, &mut state, &neutral_controls())?;
    Ok(state)
}
/// Gives `state` its first strip memory: what an airplane that has been there for a while, in the
/// steady mean wind, would have. Made last, from the finished state, since it holds the
/// propeller's wash (m7-strip-step7.md, item 4). Without the strips it does nothing. If the strips'
/// solve fails there, it returns that error and leaves the state as it was.
pub fn settle_strips(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    state: &mut SimulationState,
    controls: &Controls,
) -> Result<(), SimError> {
    let Some(memory) = crate::strips::live::first_memory(a, env, state, controls)? else {
        return Ok(());
    };
    let model = state.flight_model.as_mut().ok_or(SimError::InvalidInput("strip memory"))?;
    model.strips = Some(memory);
    Ok(())
}
/// [`create_state`] without the strips' memory, which its callers make once the state is finished.
fn unsettled_state(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
    alpha: f64,
) -> Result<SimulationState, SimError> {
    // M7's one installation starts with its parked ground memory (adapter step 4, item 3);
    // every other flight model is refused as before. So is the strip group, but for its released
    // pair, which `checked_installation` refuses until it's admitted (m7-strip-step7.md).
    let ground = match &a.flight_model {
        None => None,
        Some(m) if m.strips.is_some() && m.model_id != crate::strips::live::GROUND_WIND_MODEL_ID => {
            return Err(SimError::InvalidInput("flight model evaluator unavailable"));
        }
        Some(_) => Some(
            crate::ground::live::checked_installation(a)
                .map_err(|_| SimError::InvalidInput("flight model evaluator unavailable"))?,
        ),
    };
    if ![
        p.lat,
        p.lon,
        p.altitude_msl,
        p.heading,
        p.airspeed,
        alpha,
        p.flight_path.unwrap_or(0.0),
        p.fuel.unwrap_or(a.fuel_capacity),
    ]
    .iter()
    .all(|v| v.is_finite())
        || fdlibm::fabs(p.lat) > std::f64::consts::FRAC_PI_2
        || p.airspeed < 0.0
        || p.fuel.is_some_and(|v| v < 0.0 || v > a.fuel_capacity)
    {
        return Err(SimError::InvalidInput("initial condition"));
    }
    let attitude =
        qmul(ned_quaternion(p.lat, p.lon)?, q_euler(0.0, alpha + p.flight_path.unwrap_or(0.0), p.heading));
    let position = to_ecef(p.lat, p.lon, p.altitude_msl + env.terrain.geoid(p.lat, p.lon));
    let tas = true_airspeed(
        p.airspeed,
        &isa_with_qnh(p.altitude_msl, env.weather.temperature_delta, env.weather.qnh),
    );
    let mut state = SimulationState {
        time: 0.0,
        position,
        velocity: add(
            rotate(attitude, [tas * fdlibm::cos(alpha), 0.0, tas * fdlibm::sin(alpha)]),
            wind_at(env, 0.0, position),
        ),
        attitude,
        omega: unrotate(attitude, EARTH_RATE),
        fuel: p.fuel.unwrap_or(a.fuel_capacity),
        rpm: 2400.0,
        surfaces: [0.0; 4],
        wheels: [0.0; 3],
        friction: [0.0; 3],
        contact_mode: false,
        rng: env.turbulence_seed,
        crashed: false,
        systems: None,
        flight_model: None,
    };
    if !crate::dynamics::pack(&state).iter().all(|v| v.is_finite()) {
        return Err(SimError::NonFinite("initial state"));
    }
    if a.systems.is_some() {
        crate::systems::initialize(&mut state, &mut neutral_controls(), a, env, Default::default())?;
    }
    if let Some(profile) = ground {
        let ground = crate::ground::live::parked_memory(a, profile)?;
        let wind = a
            .flight_model
            .as_ref()
            .and_then(|f| f.wind.as_ref())
            .map(|_| vfs_core::flight_model::WindDisturbanceState::default());
        state.flight_model =
            Some(vfs_core::flight_model::FlightModelState { ground: Some(ground), wind, strips: None });
    }
    Ok(state)
}
/// Explicit systems spawn. Running is the default create_state behavior; cold-and-dark stops the
/// shaft and initializes ambient systems memory without attempting an airborne trim solution.
pub fn create_state_with_systems(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
    alpha: f64,
    condition: vfs_core::systems::SystemsInitialCondition,
) -> Result<(SimulationState, Controls), SimError> {
    let mut state = unsettled_state(a, env, p, alpha)?;
    let mut controls = neutral_controls();
    crate::systems::initialize(&mut state, &mut controls, a, env, condition)?;
    settle_strips(a, env, &mut state, &controls)?;
    Ok((state, controls))
}
pub fn trim_aircraft(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
) -> Result<TrimResult, SimError> {
    let calm = EnvironmentSnapshot {
        weather: Weather { turbulence: 0.0, gust: env.weather.wind_speed, ..env.weather },
        ..env.clone()
    };
    let initial = create_state(a, &calm, p, 0.0)?;
    let make = |x: &[f64; 7]| -> Result<(SimulationState, Controls), SimError> {
        let controls =
            Controls { elevator: x[1], throttle: x[2], aileron: x[3], rudder: x[4], ..neutral_controls() };
        let mut state = create_state(a, &calm, p, x[0])?;
        state.rpm = x[6];
        state.surfaces = [x[1] * a.limits.elevator, x[3] * a.limits.aileron, x[4] * a.limits.rudder, 0.0];
        let tas = norm(sub(initial.velocity, wind_at(&calm, 0.0, initial.position)));
        state.velocity = add(
            rotate(
                state.attitude,
                [
                    tas * fdlibm::cos(x[0]) * fdlibm::cos(x[5]),
                    tas * fdlibm::sin(x[5]),
                    tas * fdlibm::sin(x[0]) * fdlibm::cos(x[5]),
                ],
            ),
            wind_at(&calm, 0.0, state.position),
        );
        Ok((state, controls))
    };
    let residual = |x: &[f64; 7]| -> Result<[f64; 7], SimError> {
        let (state, controls) = make(x)?;
        let d = derivatives(&state, &controls, &calm, a)?;
        let acc = unrotate(state.attitude, [d[3], d[4], d[5]]);
        Ok([acc[0], acc[1], acc[2], d[10], d[11], d[12], d[14] / 200.0])
    };
    let bounds = |x: [f64; 7]| {
        std::array::from_fn(|i| {
            clamp(
                x[i],
                [-8.0 * DEG, -0.98, 0.001, -0.8, -0.8, -0.2, 700.0][i],
                [20.0 * DEG, 0.98, 1.0, 0.8, 0.8, 0.2, 3300.0][i],
            )
        })
    };
    let mut x = [3.0 * DEG, -0.05, 0.65, 0.02, 0.01, 0.0, 2500.0];
    let mut r = residual(&x)?;
    let mut error = hypot(&r);
    let mut iteration = 0;
    while iteration < 60 && error > 1e-5 {
        let eps = [1e-5, 1e-5, 1e-5, 1e-5, 1e-5, 1e-5, 0.1];
        let mut columns = [[0.0; 7]; 7];
        for j in 0..7 {
            let mut xx = x;
            xx[j] += eps[j];
            let rr = residual(&xx)?;
            for i in 0..7 {
                columns[j][i] = (rr[i] - r[i]) / eps[j];
            }
        }
        let mut normal: Vec<Vec<f64>> = columns
            .iter()
            .map(|row| {
                columns
                    .iter()
                    .map(|col| row.iter().enumerate().fold(0.0, |sum, (k, v)| sum + v * col[k]))
                    .collect()
            })
            .collect();
        let rhs: Vec<f64> = columns
            .iter()
            .map(|row| -row.iter().enumerate().fold(0.0, |sum, (k, v)| sum + v * r[k]))
            .collect();
        for (j, row) in normal.iter_mut().enumerate() {
            row[j] += 1e-9;
        }
        let delta = match solve(&normal, &rhs) {
            Ok(value) => value,
            Err(_) => break,
        };
        let mut improved = false;
        let mut fraction = 1.0;
        while fraction >= 1.0 / 128.0 {
            let trial = bounds(std::array::from_fn(|i| x[i] + delta[i] * fraction));
            let rr = residual(&trial)?;
            let ee = hypot(&rr);
            if ee < error {
                x = trial;
                r = rr;
                error = ee;
                improved = true;
                break;
            }
            fraction /= 2.0;
        }
        if !improved {
            break;
        }
        if !columns.iter().flatten().all(|v| v.is_finite()) {
            return Err(SimError::NonFinite("trim Jacobian"));
        }
        iteration += 1;
    }
    if error > 1e-3 || !error.is_finite() {
        return Err(SimError::TrimFailed { residual: error });
    }
    let (mut state, mut controls) = make(&x)?;
    if a.systems.is_some() {
        crate::systems::initialize(&mut state, &mut controls, a, env, Default::default())?;
    }
    Ok(TrimResult { state, controls, residual: error, iterations: iteration })
}
/// The running start's trim (adapter step 6, C; m7-adapter-step6.md, "Open before code";
/// extended in M7 Slice 3 step 7b, m7-wind-admission.md Section 3.1). Without a flight model it is
/// [`trim_aircraft`], unchanged. M7's admitted ground-only (`GROUND_PHYSICS_MODEL_ID`) and
/// ground+wind (`GROUND_WIND_MODEL_ID`) installations are trimmed on their legacy view, the
/// systems trainer, and given the parked ground memory (plus zeroed wind memory when wind is
/// installed): at zero disturbance intensity they fly airborne bit for bit as that view, and with
/// wind active the trim is the steady-mean-wind legacy trim. Every other flight model is refused.
///
/// The legacy-view trim is scoped strictly to these two model IDs (bus `effed86b`, `5de37aca`).
/// The strips' released model never trims on the legacy wing: it has its own trim, on its own rates
/// (m7-strip-step7.md, item 3), and is refused until it's admitted.
pub fn trim_installed(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
) -> Result<TrimResult, SimError> {
    let Some(fm) = &a.flight_model else {
        return trim_aircraft(a, env, p);
    };
    let (has_wind, has_strips) = match fm.model_id.as_str() {
        crate::recording::GROUND_PHYSICS_MODEL_ID => (false, false),
        crate::wind::field::GROUND_WIND_MODEL_ID => (true, false),
        crate::strips::live::GROUND_WIND_MODEL_ID => (true, true),
        _ => return Err(SimError::InvalidInput("flight model evaluator unavailable")),
    };
    let profile = crate::ground::live::checked_installation(a)
        .map_err(|_| SimError::InvalidInput("flight model evaluator unavailable"))?;
    let mut trimmed = if has_strips {
        crate::strips::trim::trim(a, env, p)?
    } else {
        let legacy = AircraftDefinition { flight_model: None, ..a.clone() };
        trim_aircraft(&legacy, env, p)?
    };
    let ground = crate::ground::live::parked_memory(a, profile)?;
    let wind = has_wind.then(vfs_core::flight_model::WindDisturbanceState::default);
    trimmed.state.flight_model =
        Some(vfs_core::flight_model::FlightModelState { ground: Some(ground), wind, strips: None });
    settle_strips(a, env, &mut trimmed.state, &trimmed.controls)?;
    Ok(trimmed)
}
pub fn rotational_acceleration(inertia: Mat3, omega: Vec3, moment: Vec3) -> Result<Vec3, SimError> {
    let h = mat_vec(inertia, omega);
    Ok(mat_vec(
        inverse(inertia)?,
        [
            moment[0] - (omega[1] * h[2] - omega[2] * h[1]),
            moment[1] - (omega[2] * h[0] - omega[0] * h[2]),
            moment[2] - (omega[0] * h[1] - omega[1] * h[0]),
        ],
    ))
}
