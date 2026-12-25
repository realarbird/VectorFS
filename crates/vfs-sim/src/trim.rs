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
    /// Along the nose, relative to the air. At exactly 0 the airplane stands on the ground, at rest
    /// over it, whatever the wind.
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
#[cfg(test)]
thread_local! {
    /// For tests: a start at airspeed 0 moves with the wind again, as every start did before
    /// docs/design/m8-runway-start-in-wind.md.
    static DRIFTING_START: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// `f` with its starts at airspeed 0 moving with the wind, for a test that's held to a flight recorded
/// before they stood still.
#[cfg(test)]
pub(crate) fn drifting<T>(f: impl FnOnce() -> T) -> T {
    DRIFTING_START.with(|d| d.set(true));
    let out = f();
    DRIFTING_START.with(|d| d.set(false));
    out
}
/// The wind that a start at `airspeed` moves with over the ground: none at 0, where the airplane
/// stands on it (docs/design/m8-runway-start-in-wind.md).
pub(crate) fn start_wind(env: &EnvironmentSnapshot, airspeed: f64, position: Vec3) -> Vec3 {
    #[cfg(test)]
    let airspeed = if DRIFTING_START.with(std::cell::Cell::get) { f64::NAN } else { airspeed };
    if airspeed == 0.0 { [0.0; 3] } else { wind_at(env, 0.0, position) }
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
            start_wind(env, p.airspeed, position),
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
/// How long [`stood`] stands an airplane in still air, s: its gear has all but stopped moving by then.
const STANDS_S: f64 = 3.0;
/// `start`, a start on its wheels and its brakes, as it is once it has stood in still air for
/// [`STANDS_S`]: at rest, with its weight on its wheels, so that a wind finds tires that grip
/// (docs/design/m8-runway-start-in-wind.md). Only how it stands comes from that time. Its clock, fuel,
/// engine, systems and air are the start's own. Where the time can't be flown, because the ground
/// hasn't arrived or its solve pauses, it's `start`.
pub fn stood(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    start: &SimulationState,
    controls: &Controls,
) -> SimulationState {
    let calm = EnvironmentSnapshot {
        weather: Weather { wind_speed: 0.0, gust: 0.0, turbulence: 0.0, ..env.weather },
        ..env.clone()
    };
    let stand = || -> Option<SimulationState> {
        let mut stands = start.clone();
        for _ in 0..(STANDS_S / crate::dynamics::PHYSICS_DT).round() as u32 {
            stands = tick_standing(a, &calm, &stands, controls).filter(|s| !s.crashed)?;
        }
        let mut state = SimulationState {
            position: stands.position,
            attitude: stands.attitude,
            friction: stands.friction,
            contact_mode: stands.contact_mode,
            velocity: [0.0; 3],
            omega: unrotate(stands.attitude, EARTH_RATE),
            wheels: [0.0; 3],
            ..start.clone()
        };
        if let (Some(to), Some(from)) = (&mut state.flight_model, &stands.flight_model) {
            to.ground = from.ground.clone();
        }
        settle_strips(a, env, &mut state, controls).ok()?;
        Some(state)
    };
    stand().unwrap_or_else(|| start.clone())
}
/// The engine's own tick, from the same functions, without its autopilot, its recorder and its
/// snapshot, none of which [`stood`] needs: together they cost more than the flying. None where the
/// engine would pause.
fn tick_standing(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    s: &SimulationState,
    c: &Controls,
) -> Option<SimulationState> {
    use crate::dynamics::PHYSICS_DT;
    use crate::wind::field::{WindStep, advance_sensed_with_wind};
    let geo = from_ecef(s.position);
    if !env.terrain.ready(geo.lat, geo.lon) {
        return None;
    }
    let ground = crate::ground::live::installed(a, s);
    if let Some(wind) = crate::wind::field::installed(a, s) {
        let span = crate::wind::dryden::cached_span_factor(wind.dryden.wing_span_m);
        let terrain = env.terrain.as_ref();
        let step = advance_sensed_with_wind(
            s,
            c,
            env,
            terrain,
            a,
            ground,
            wind,
            PHYSICS_DT,
            false,
            Some((geo, ned_basis(geo.lat, geo.lon))),
            Some(span),
        );
        return match step.ok()? {
            WindStep::Advanced { state, .. } => Some(state),
            WindStep::TerrainUnavailable { .. } => None,
        };
    }
    match ground {
        Some(profile) => {
            crate::ground::live::advance_sensed_at_geo(s, c, env, a, profile, PHYSICS_DT, false, Some(geo))
                .ok()
                .map(|(state, _)| state)
        }
        None => crate::dynamics::advance_with_autopilot(s, c, env, a, PHYSICS_DT, false).ok(),
    }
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
        let tas = norm(sub(initial.velocity, start_wind(&calm, p.airspeed, initial.position)));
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

/// Gates W1 and W3 to W6 of docs/design/m8-runway-start-in-wind.md. W2 flies the app's own starts, in
/// vfs-app's flight.rs.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::aircraft::{trainer_m7_ground, trainer_m7_ground_wind, trainer_with_systems};
    use crate::engine::{ReplayProgress, SimulationEngine};
    use crate::recording::Recording;
    use std::sync::Arc;
    use vfs_core::{KNOT, systems::SystemsInitialCondition};

    const DIRECTIONS: [f64; 8] = [0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0];
    const CONDITIONS: [SystemsInitialCondition; 2] =
        [SystemsInitialCondition::Running, SystemsInitialCondition::ColdAndDark];

    /// Level ground at sea level under a wind of `kt` from `from`, that gusts and is rough where `rough`.
    fn windy(kt: f64, from: f64, rough: bool) -> EnvironmentSnapshot {
        let wind_speed = kt * KNOT;
        let (gust, turbulence) = if rough { (wind_speed + 5.0, 0.5) } else { (wind_speed, 0.0) };
        EnvironmentSnapshot {
            terrain: Arc::new(crate::terrain::AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
            weather: Weather { wind_direction: from, wind_speed, gust, turbulence, ..Weather::default() },
            utc: 1793545200000.0,
            turbulence_seed: 172,
        }
    }

    fn at(airspeed: f64) -> InitialCondition {
        let altitude_msl = if airspeed == 0.0 { 1.32 } else { 1000.0 };
        InitialCondition {
            lat: 40.0 * DEG,
            lon: -75.0 * DEG,
            altitude_msl,
            heading: 0.7,
            airspeed,
            ..Default::default()
        }
    }

    fn start(
        a: &AircraftDefinition,
        env: &EnvironmentSnapshot,
        p: &InitialCondition,
        condition: SystemsInitialCondition,
    ) -> (SimulationState, Controls) {
        create_state_with_systems(a, env, p, 0.0, condition).expect("a start")
    }

    #[test]
    fn w1_a_start_at_airspeed_0_is_at_rest() {
        let mut drifted = 0;
        for a in [trainer_with_systems(), trainer_m7_ground(), trainer_m7_ground_wind()] {
            for kt in [5.0, 10.0, 25.0, 40.0] {
                for from in DIRECTIONS {
                    for (rough, condition) in
                        [false, true].into_iter().flat_map(|r| CONDITIONS.map(|c| (r, c)))
                    {
                        let env = windy(kt, from, rough);
                        let (s, _) = start(&a, &env, &at(0.0), condition);
                        assert_eq!(s.velocity, [0.0; 3], "{kt} kt from {from}, {rough}, {condition:?}");
                        let plain = create_state(&a, &env, &at(0.0), 0.0).expect("a start");
                        assert_eq!(plain.velocity, [0.0; 3], "{kt} kt from {from}, {rough}");
                        // W8: the same start as it was moves.
                        let (s, _) = drifting(|| start(&a, &env, &at(0.0), condition));
                        drifted += usize::from(norm(s.velocity) > 0.9 * kt * KNOT);
                    }
                }
            }
        }
        assert_eq!(drifted, 3 * 4 * 8 * 4, "every one of them moved before the rule");
    }

    #[test]
    fn w3_a_calm_start_keeps_its_bits() {
        for a in [trainer_with_systems(), trainer_m7_ground(), trainer_m7_ground_wind()] {
            for (from, condition) in DIRECTIONS.into_iter().flat_map(|d| CONDITIONS.map(|c| (d, c))) {
                let env = windy(0.0, from, false);
                let (now, then) =
                    (start(&a, &env, &at(0.0), condition), drifting(|| start(&a, &env, &at(0.0), condition)));
                // Debug tells -0 from 0, and prints every other value to its last bit.
                assert_eq!(format!("{now:?}"), format!("{then:?}"), "calm, from {from}, {condition:?}");
            }
        }
    }

    #[test]
    fn w4_a_flying_start_keeps_its_bits() {
        let a = trainer_with_systems();
        for (kt, from) in [5.0, 10.0, 25.0, 40.0].into_iter().flat_map(|kt| DIRECTIONS.map(|d| (kt, d))) {
            for (rough, knots) in [false, true].into_iter().flat_map(|r| [45.0, 60.0, 85.0].map(|v| (r, v))) {
                let (env, p, alpha) = (windy(kt, from, rough), at(knots * KNOT), 0.05);
                let s = create_state(&a, &env, &p, alpha).expect("a start");
                let isa = isa_with_qnh(p.altitude_msl, env.weather.temperature_delta, env.weather.qnh);
                let tas = true_airspeed(p.airspeed, &isa);
                let nose = [tas * fdlibm::cos(alpha), 0.0, tas * fdlibm::sin(alpha)];
                let want = add(rotate(s.attitude, nose), wind_at(&env, 0.0, s.position));
                assert_eq!(
                    s.velocity.map(f64::to_bits),
                    want.map(f64::to_bits),
                    "{knots} kt in {kt} from {from}"
                );
            }
        }
    }

    #[test]
    fn w5_a_trim_at_airspeed_0_keeps_its_answer() {
        let a = trainer_with_systems();
        // The strips' solver on the legacy's rates, which is enough to read its airspeed back.
        let strips = |env: &EnvironmentSnapshot| {
            let rates =
                |s: &SimulationState, c: &Controls, env: &EnvironmentSnapshot| derivatives(s, c, env, &a);
            format!("{:?}", crate::strips::trim::trim_with(&a, env, &at(0.0), 0.0, rates))
        };
        for from in [0.0, 90.0, 200.0] {
            let env = windy(10.0, from, false);
            let old = |p: &InitialCondition| format!("{:?}", trim_aircraft(&a, &env, p));
            let now = old(&at(0.0));
            assert_eq!(now, drifting(|| old(&at(0.0))), "the legacy's, from {from}");
            assert_eq!(strips(&env), drifting(|| strips(&env)), "the strips', from {from}");
        }
    }

    #[test]
    fn w6_a_recording_from_before_the_rule_replays_exactly() {
        let a = trainer_with_systems();
        let env = windy(10.0, 90.0, true);
        let engine = |(s, c): (SimulationState, Controls)| {
            let mut e = SimulationEngine::from_state(env.clone(), s, c, a.clone()).expect("an engine");
            e.paused = false;
            e
        };
        let condition = SystemsInitialCondition::Running;
        let mut flown = drifting(|| engine(start(&a, &env, &at(0.0), condition)));
        assert!(norm(flown.state.velocity) > 5.0, "it starts with the wind");
        for _ in 0..240 {
            flown.step().expect("a step");
        }
        let bytes = flown.recording().expect("a recording").to_bytes().expect("its bytes");
        let recording = Recording::from_bytes(&bytes, &a).expect("read back");
        let mut other = engine(start(&a, &env, &at(0.0), condition));
        let mut session = other.begin_replay(recording).expect("a replay");
        loop {
            match session.advance(&mut other, 60).expect("it replays") {
                ReplayProgress::Advanced { .. } => {}
                ReplayProgress::Complete(_) => break,
                ReplayProgress::WaitingForTerrain { tick, .. } => panic!("waiting at {tick}"),
            }
        }
        assert_eq!(format!("{:?}", other.state), format!("{:?}", flown.state));
    }

    /// Gate V5: with no ground under the airplane yet, or a solve that pauses, the start is used as it is.
    #[test]
    fn v5_a_start_that_cannot_stand_is_as_it_was() {
        #[derive(Debug)]
        struct Late(crate::terrain::AnalyticTerrain);
        impl TerrainSampler for Late {
            fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
                self.0.sample(lat, lon)
            }
            fn geoid(&self, lat: f64, lon: f64) -> f64 {
                self.0.geoid(lat, lon)
            }
            fn ready(&self, _: f64, _: f64) -> bool {
                false
            }
        }
        let a = trainer_with_systems();
        let env = windy(15.0, 60.0, false);
        let (s, c) = start(&a, &env, &at(0.0), SystemsInitialCondition::ColdAndDark);
        let there = stood(&a, &env, &s, &c);
        assert_ne!(format!("{there:?}"), format!("{s:?}"), "it stands where the ground is");
        let ground = crate::terrain::AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0);
        let late = EnvironmentSnapshot { terrain: Arc::new(Late(ground)), ..env };
        assert_eq!(format!("{:?}", stood(&a, &late, &s, &c)), format!("{s:?}"));
    }

    /// Gate V9: `stood` flies the engine's own ticks.
    #[test]
    fn v9_it_stands_as_the_engine_would() {
        for a in [trainer_with_systems(), trainer_m7_ground(), trainer_m7_ground_wind()] {
            for condition in CONDITIONS {
                let env = windy(12.0, 70.0, true);
                let (mut s, mut c) = start(&a, &env, &at(0.0), condition);
                if condition == SystemsInitialCondition::Running {
                    s.rpm = 650.0;
                    crate::systems::initialize(&mut s, &mut c, &a, &env, condition).unwrap();
                    c.systems.as_mut().unwrap().parking_brake = true;
                }
                let calm = windy(0.0, 70.0, false);
                let mut engine = SimulationEngine::from_state(calm, s.clone(), c, a.clone()).unwrap();
                engine.paused = false;
                for _ in 0..(STANDS_S / crate::dynamics::PHYSICS_DT).round() as u32 {
                    assert!(!engine.step().unwrap().paused, "{condition:?}");
                }
                let (there, e) = (stood(&a, &env, &s, &c), &engine.state);
                let taken = |s: &SimulationState| {
                    let ground = s.flight_model.as_ref().map(|m| m.ground.clone());
                    format!(
                        "{:?} {:?} {:?} {} {ground:?}",
                        s.position, s.attitude, s.friction, s.contact_mode
                    )
                };
                assert_eq!(taken(&there), taken(e), "{condition:?}");
                assert_ne!(taken(&there), taken(&s), "{condition:?}: it has moved on");
            }
        }
    }
}
