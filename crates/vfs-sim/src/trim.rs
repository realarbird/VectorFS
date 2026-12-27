//! Source-compatible damped nonlinear trim, without external state changes.
use crate::{
    aerodynamics::{mass_properties, wind_at},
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
    /// The climb's angle over the level, which pitches the airplane with it. At exactly 0 airspeed
    /// there's no path: it's the pitch the airplane stands at (see [`standing`]).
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
/// `p` with the height and the pitch at which `a` stands still on its wheels there, wings level: where
/// its struts' loads carry its weight and balance about its CG, with the ground read under each wheel
/// (docs/design/m8-runway-start-attitude.md). `None` where any of that ground isn't known, or where a
/// strut would be unloaded or past its travel.
pub fn standing(
    a: &AircraftDefinition,
    terrain: &dyn TerrainSampler,
    p: &InitialCondition,
) -> Option<InitialCondition> {
    let here = terrain.ellipsoid_height(p.lat, p.lon)?;
    let mass = mass_properties(a, p.fuel.unwrap_or(a.fuel_capacity));
    let weight = mass.mass * normal_gravity(p.lat, here);
    let level = ned_quaternion(p.lat, p.lon).ok()?;
    let reach = a.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
    let (mut altitude, mut pitch) = (here + reach, 0.0);
    // Newton's method on the struts' loads less the weight, and on their moment about the CG. It's there
    // in 5 steps or so.
    for _ in 0..20 {
        let attitude = qmul(level, q_euler(0.0, pitch, p.heading));
        let position = to_ecef(p.lat, p.lon, altitude);
        let (s, c) = (fdlibm::sin(pitch), fdlibm::cos(pitch));
        let (mut load, mut moment, mut carried) = (-weight, 0.0, true);
        // How the load and the moment change with the height, and the moment with the pitch.
        let (mut by_height, mut across, mut by_pitch) = (0.0, 0.0, 0.0);
        for g in &a.gear {
            let r = sub(g.position, mass.cg);
            let wheel = from_ecef(add(position, rotate(attitude, r)));
            let depth = g.radius - (wheel.altitude - terrain.ellipsoid_height(wheel.lat, wheel.lon)?);
            carried &= depth > 0.0 && depth <= g.max_travel;
            let (ahead, below) = (r[0] * c + r[2] * s, r[2] * c - r[0] * s);
            let force = g.stiffness * depth;
            load += force;
            moment += force * ahead;
            by_height -= g.stiffness;
            across -= g.stiffness * ahead;
            by_pitch += force * below - g.stiffness * ahead * ahead;
        }
        let determinant = by_height * by_pitch - across * across;
        let up = (moment * across - load * by_pitch) / determinant;
        let nose_up = (load * across - moment * by_height) / determinant;
        altitude += up;
        pitch += nose_up;
        if !(altitude.is_finite() && pitch.is_finite()) {
            return None;
        }
        if fdlibm::fabs(up) < 1e-6 && fdlibm::fabs(nose_up) < 1e-6 {
            let altitude_msl = altitude - terrain.geoid(p.lat, p.lon);
            return carried.then_some(InitialCondition { altitude_msl, flight_path: Some(pitch), ..*p });
        }
    }
    None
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
    #[cfg(test)]
    let p = &crate::stance::begun(a, env, p, alpha);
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

    /// Level ground, or a slope of `north`, with no ground known within 0.3 m of `hole`.
    #[derive(Debug)]
    struct Ground(crate::terrain::AnalyticTerrain, Option<[f64; 2]>);
    impl Ground {
        fn new(north: f64, hole: Option<[f64; 2]>) -> Self {
            let mut plane = crate::terrain::AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0);
            plane.slope_north = north;
            Self(plane, hole)
        }
    }
    impl TerrainSampler for Ground {
        fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
            let mut sample = self.0.sample(lat, lon);
            let at = |lat: f64, lon: f64| to_ecef(lat, lon, 0.0);
            if self.1.is_some_and(|h| norm(sub(at(h[0], h[1]), at(lat, lon))) < 0.3) {
                sample.quality = TerrainQuality::Stale;
            }
            sample
        }
        fn geoid(&self, lat: f64, lon: f64) -> f64 {
            self.0.geoid(lat, lon)
        }
        fn ready(&self, lat: f64, lon: f64) -> bool {
            self.0.ready(lat, lon)
        }
    }

    /// A start's pitch, degrees, and height, m, over 2 s left alone, cold: the furthest from where it began.
    fn moved(a: &AircraftDefinition, env: &EnvironmentSnapshot, p: &InitialCondition) -> [f64; 2] {
        let (s, c) = start(a, env, p, SystemsInitialCondition::ColdAndDark);
        let mut e = SimulationEngine::from_state(env.clone(), s, c, a.clone()).expect("an engine");
        e.paused = false;
        let [_, _, down] = ned_basis(p.lat, p.lon);
        let stance = |s: &SimulationState| {
            let nose = rotate(s.attitude, [1.0, 0.0, 0.0]);
            [(-dot(nose, down)).asin() / DEG, from_ecef(s.position).altitude]
        };
        let (first, mut most) = (stance(&e.state), [0.0f64; 2]);
        for _ in 0..240 {
            assert!(!e.step().expect("a step").paused, "{:?}", e.pause_reason);
            let now = stance(&e.state);
            most = [0, 1].map(|i| most[i].max((now[i] - first[i]).abs()));
        }
        most
    }

    /// Gate S3 of docs/design/m8-runway-start-attitude.md: a start that stands is in balance on level
    /// ground before any tick, at any fuel. On a slope only the brakes' push is missing, which begins at
    /// nothing in every start, so there it's held to gate S1's limits over 2 s. Level, it's past both.
    #[test]
    fn s3_a_standing_start_is_in_balance() {
        let a = trainer_with_systems();
        for (north, fuel) in [0.0, 0.006, -0.006].into_iter().flat_map(|n| [5.0, 72.0, 144.0].map(|f| (n, f)))
        {
            let env =
                EnvironmentSnapshot { terrain: Arc::new(Ground::new(north, None)), ..windy(0.0, 0.0, false) };
            let off_balance = |p: &InitialCondition| {
                let (s, c) = start(&a, &env, p, SystemsInitialCondition::ColdAndDark);
                let d = crate::dynamics::derivatives(&s, &c, &env, &a).expect("derivatives");
                let [_, _, down] = ned_basis(p.lat, p.lon);
                [dot([d[3], d[4], d[5]], down).abs(), d[11].abs()]
            };
            let level = InitialCondition { heading: 0.0, fuel: Some(fuel), ..at(0.0) };
            let stands = standing(&a, &*env.terrain, &level).expect("it stands");
            let [down, pitching] = off_balance(&stands);
            assert!(down < 0.02, "{north}, {fuel} kg: {down} m/s2");
            assert!(north != 0.0 || pitching < 0.02, "{fuel} kg: {pitching} rad/s2");
            let [pitch, height] = moved(&a, &env, &stands);
            assert!(pitch < 0.2 && height < 0.002, "{north}, {fuel} kg: {pitch} degrees, {height} m");
            let unpitched = InitialCondition { flight_path: None, ..stands };
            assert!(
                off_balance(&unpitched)[1] > 0.02 && moved(&a, &env, &unpitched)[0] > 0.2,
                "{north}, {fuel} kg"
            );
        }
    }

    /// Gate S8's first half: no answer without the ground under the CG and under each wheel, nor for a
    /// strut past its travel.
    #[test]
    fn s8_without_a_wheel_s_ground_there_is_no_standing() {
        let mut a = trainer_with_systems();
        let start = at(0.0);
        let level = ned_quaternion(start.lat, start.lon).expect("an attitude");
        let position = to_ecef(start.lat, start.lon, 0.0);
        let mut under = vec![[start.lat, start.lon]];
        under.extend(a.gear.iter().map(|g| {
            let wheel =
                from_ecef(add(position, rotate(qmul(level, q_euler(0.0, 0.0, start.heading)), g.position)));
            [wheel.lat, wheel.lon]
        }));
        assert!(standing(&a, &Ground::new(0.0, None), &start).is_some());
        for hole in under {
            assert!(standing(&a, &Ground::new(0.0, Some(hole)), &start).is_none(), "{hole:?}");
        }
        a.gear[0].max_travel = 0.02;
        assert!(standing(&a, &Ground::new(0.0, None), &start).is_none());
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
}
