//! The strips' trim (docs/design/m7-strip-step7.md, item 3): `trim_aircraft`'s solver on the
//! strips' own rates, with the systems running, and never on the legacy wing.
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::math::{DEG, add, clamp, hypot, norm, rotate, solve, sub, unrotate};
use vfs_core::types::{
    AircraftDefinition, Controls, EnvironmentSnapshot, SimulationState, Weather, neutral_controls,
};

use super::live::{Fault, Strips, fault_at, settled};
use crate::aerodynamics::wind_at;
use crate::dynamics::{PackedState, derivatives_from};
use crate::error::SimError;
use crate::trim::{InitialCondition, TrimResult, create_state, start_wind};

/// `a`'s trim on its strips, flaps up, in the steady mean wind: at every trial the memory is at its
/// targets there. The caller has checked the installation, and gives the state its flight model's
/// memory.
pub(crate) fn trim(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
) -> Result<TrimResult, SimError> {
    // Without its flight model, so that building a trial doesn't work out a memory of its own.
    let bare = AircraftDefinition { flight_model: None, ..a.clone() };
    let mut evaluation = 0;
    let t = trim_with(&bare, env, p, 0.0, |s, c, env| {
        evaluation += 1;
        fault_at(Fault::Trim(evaluation))?;
        let memory = settled(a, s, c, env)?;
        let strips = Strips::with(a, &memory)?;
        derivatives_from(s, c, a, &strips.forces(s, c, env, a)?)
    })?;
    Ok(TrimResult { state: t.state, controls: t.controls, residual: t.residual, iterations: t.iterations })
}

/// A trim: the state and controls, the residual, the iterations and the seven unknowns (α, the
/// elevator, throttle, aileron and rudder, β and the RPM).
#[derive(Debug, Clone)]
pub(crate) struct Trimmed {
    pub(crate) state: SimulationState,
    pub(crate) controls: Controls,
    pub(crate) residual: f64,
    pub(crate) iterations: u32,
    pub(crate) x: [f64; 7],
}

/// Whether an error is the strips' own solve failing.
pub(crate) trait FailedSolve {
    fn failed_solve(&self) -> bool;
}
impl FailedSolve for SimError {
    fn failed_solve(&self) -> bool {
        matches!(self, SimError::AeroSolve { .. })
    }
}

/// `trim_aircraft`'s statements in its order (trim.rs), generic over a derivatives function
/// from a state, controls and the calm environment to the packed rates, with the flaps a fixed
/// input: `controls.flaps = flaps` and `surfaces[3] = flaps × limits.flaps` (item 5, finding 3).
/// At flaps 0 on the legacy's `derivatives` it is `trim_aircraft` (gate H item 9).
///
/// It differs where the rates can fail, which the legacy's don't: a trial of the line search whose
/// solve fails is no improvement, and the step is halved. Any other error, and a failure at the
/// first guess or in the Jacobian, ends the trim with its own error (m7-strip-step7.md, item 3).
pub(crate) fn trim_with<E: From<SimError> + FailedSolve>(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
    flaps: f64,
    mut derivatives: impl FnMut(&SimulationState, &Controls, &EnvironmentSnapshot) -> Result<PackedState, E>,
) -> Result<Trimmed, E> {
    let calm = EnvironmentSnapshot {
        weather: Weather { turbulence: 0.0, gust: env.weather.wind_speed, ..env.weather },
        ..env.clone()
    };
    let initial = create_state(a, &calm, p, 0.0)?;
    let make = |x: &[f64; 7]| -> Result<(SimulationState, Controls), SimError> {
        let controls = Controls {
            elevator: x[1],
            throttle: x[2],
            aileron: x[3],
            rudder: x[4],
            flaps,
            ..neutral_controls()
        };
        let mut state = create_state(a, &calm, p, x[0])?;
        state.rpm = x[6];
        state.surfaces = [
            x[1] * a.limits.elevator,
            x[3] * a.limits.aileron,
            x[4] * a.limits.rudder,
            flaps * a.limits.flaps,
        ];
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
    let mut residual = |x: &[f64; 7]| -> Result<[f64; 7], E> {
        let (state, controls) = make(x)?;
        let d = derivatives(&state, &controls, &calm)?;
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
            match residual(&trial) {
                Ok(rr) => {
                    let ee = hypot(&rr);
                    if ee < error {
                        x = trial;
                        r = rr;
                        error = ee;
                        improved = true;
                        break;
                    }
                }
                Err(e) if e.failed_solve() => {}
                Err(e) => return Err(e),
            }
            fraction /= 2.0;
        }
        if !improved {
            break;
        }
        if !columns.iter().flatten().all(|v| v.is_finite()) {
            return Err(SimError::NonFinite("trim Jacobian").into());
        }
        iteration += 1;
    }
    if error > 1e-3 || !error.is_finite() {
        return Err(SimError::TrimFailed { residual: error }.into());
    }
    let (mut state, mut controls) = make(&x)?;
    if a.systems.is_some() {
        crate::systems::initialize(&mut state, &mut controls, a, env, Default::default())?;
    }
    Ok(Trimmed { state, controls, residual: error, iterations: iteration, x })
}
